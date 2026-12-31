//! A car's trunk, as the game's trunk script reaches it (traced 2026-12-19):
//! the car's own inventory (`VEHICLE_INVENTORY`), its root (`INVENTORY_ROOT`), the trunk container in the root's
//! slot 0x23C538BE (`ITEM_IN_SLOT`), and what is in it (`ITEM_CHILD`, recursively: a weapon, its weaponspec,
//! and the spec's components).
//!
//! Stash bags stowed in a kept car are kept: the game makes each with add requests, which are copied when they go
//! into a kept car's inventory and replayed into the car made again on the next load ([`Trunks`]).

use super::natives::{self, Cells, Guid, native};

/// The root's slot that holds the trunk container.
const TRUNK_SLOT: u32 = 0x23C5_38BE;
fn ready() -> bool {
    [natives::VEHICLE_INVENTORY, natives::INVENTORY_ROOT, natives::ITEM_IN_SLOT, natives::ITEM_CHILD]
        .into_iter()
        .all(natives::has)
}

/// The car's inventory id, root and trunk container.
fn container(car: Guid) -> Result<(i32, Cells), String> {
    if !ready() {
        return Err("trunk natives not found".into());
    }
    let inv: i32 = native!(natives::VEHICLE_INVENTORY, car);
    if inv == 0 || inv == -1 {
        return Err(format!("no inventory ({inv})"));
    }
    let mut root = Cells::default();
    let _: () = native!(natives::INVENTORY_ROOT, inv, &raw mut root);
    if root.0[1] == 0 {
        return Err(format!("inventory {inv:#x}: no root"));
    }
    let mut trunk = Cells::default();
    let found: bool = native!(natives::ITEM_IN_SLOT, inv, &raw mut root, TRUNK_SLOT, 0i32, &raw mut trunk);
    if !found || trunk.0[1] == 0 {
        return Err(format!("inventory {inv:#x}: no trunk container (root {:#x})", root.0[1]));
    }
    Ok((inv, trunk))
}

// ======================================================================================================
// Keeping kept cars' trunks (2026-12-20). When you stow an item into a car, the game sends an "add item" request
// (`ADD_REQUEST`, type 0xC2C570759322BA5B) to that car's inventory; the item is created from it. We copy every such
// request sent to a kept car's inventory (one hook on that native's handler), match it to the new trunk item, and
// replay it into the car's new inventory when the car comes back with an empty trunk. Items taken out drop their
// records. Saved in `kept-trunks.tsv`.
// ======================================================================================================

use std::collections::HashMap;
use std::sync::{Mutex, OnceLock};
use std::time::{Duration, Instant};

use retour::GenericDetour;
use windows_sys::Win32::System::Memory::{MEM_COMMIT, MEMORY_BASIC_INFORMATION, PAGE_GUARD, PAGE_NOACCESS, VirtualQuery};

/// The add request's type hash (the handler refuses any other).
const ADD_TYPE: u64 = 0xC2C5_7075_9322_BA5B;
/// A list's elements are capped (the bag's had 15 and 26, 12 bytes each).
const MAX_ELEMENTS: u32 = 512;
const MAX_STRIDE: u32 = 64;

/// One copied add request: the fields the engine reads (worker 0x143EABFC0 -> 0x141A2C0E0).
#[derive(Clone, Debug, PartialEq)]
struct Add {
    op: u32,
    /// The 8 bytes at +0x0C (reason in the high half).
    reason: u64,
    item: u32,
    /// The two lists: (stride, element bytes).
    a: Option<(u32, Vec<u8>)>,
    b: Option<(u32, Vec<u8>)>,
}

impl Add {
    fn hex(&self) -> String {
        let list = |l: &Option<(u32, Vec<u8>)>| match l {
            Some((s, e)) => format!("{s:x}:{}", e.iter().map(|b| format!("{b:02x}")).collect::<String>()),
            None => "-".into(),
        };
        format!("{:x},{:x},{:x},{},{}", self.op, self.reason, self.item, list(&self.a), list(&self.b))
    }

    fn parse(t: &str) -> Option<Add> {
        let mut f = t.split(',');
        let op = u32::from_str_radix(f.next()?, 16).ok()?;
        let reason = u64::from_str_radix(f.next()?, 16).ok()?;
        let item = u32::from_str_radix(f.next()?, 16).ok()?;
        let list = |s: &str| -> Option<Option<(u32, Vec<u8>)>> {
            if s == "-" {
                return Some(None);
            }
            let (st, hex) = s.split_once(':')?;
            let stride = u32::from_str_radix(st, 16).ok()?;
            let bytes: Option<Vec<u8>> =
                (0..hex.len() / 2).map(|i| u8::from_str_radix(hex.get(i * 2..i * 2 + 2)?, 16).ok()).collect();
            let bytes = bytes?;
            (stride > 0 && stride <= MAX_STRIDE && bytes.len() % stride as usize == 0).then_some(Some((stride, bytes)))
        };
        let a = list(f.next()?)?;
        let b = list(f.next()?)?;
        Some(Add { op, reason, item, a, b })
    }
}

fn readable(p: usize, n: usize) -> bool {
    if p < 0x10000 || p.checked_add(n).is_none() {
        return false;
    }
    let mut q = p & !0xFFF;
    while q < p + n {
        // SAFETY: VirtualQuery only reads page information.
        let mut mi: MEMORY_BASIC_INFORMATION = unsafe { std::mem::zeroed() };
        let ok = unsafe { VirtualQuery(q as *const _, &mut mi, std::mem::size_of::<MEMORY_BASIC_INFORMATION>()) };
        if ok == 0 || mi.State != MEM_COMMIT || mi.Protect & (PAGE_GUARD | PAGE_NOACCESS) != 0 || mi.Protect & 0xEE == 0 {
            return false;
        }
        q += 0x1000;
    }
    true
}
fn rd<T: Copy + Default>(p: usize) -> T {
    // SAFETY: checked readable; unaligned read.
    if readable(p, size_of::<T>()) { unsafe { std::ptr::read_unaligned(p as *const T) } } else { T::default() }
}

/// A list object (count at +8, stride at +0x10, elements from +0x28) read out, or `None` at 0.
fn read_list(l: usize) -> Option<(u32, Vec<u8>)> {
    if l == 0 {
        return None;
    }
    let count: u32 = rd(l + 8);
    let stride: u32 = rd(l + 0x10);
    if count == 0 || count > MAX_ELEMENTS || stride == 0 || stride > MAX_STRIDE {
        return None;
    }
    let n = (count * stride) as usize;
    if !readable(l + 0x28, n) {
        return None;
    }
    // SAFETY: checked readable.
    Some((stride, unsafe { std::slice::from_raw_parts((l + 0x28) as *const u8, n) }.to_vec()))
}

fn read_add(obj: usize) -> Option<Add> {
    let ty: usize = rd(obj);
    if ty == 0 || rd::<u64>(ty + 0x10) != ADD_TYPE {
        return None;
    }
    Some(Add {
        op: rd(obj + 8),
        reason: rd(obj + 0x0C),
        item: rd(obj + 0x14),
        a: read_list(rd(obj + 0x18)),
        b: read_list(rd(obj + 0x20)),
    })
}

type Handler = extern "C" fn(*mut u64);
static HOOK: OnceLock<GenericDetour<Handler>> = OnceLock::new();
/// Add requests seen (inventory, request), drained by the tick.
static SEEN: Mutex<Vec<(i32, Add)>> = Mutex::new(Vec::new());
/// Set while we replay: our own requests are not copied again.
static REPLAYING: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);

extern "C" fn on_add(ctx: *mut u64) {
    // ctx: {args*, result*, argc}; args[0] = inventory id, args[1] = request object.
    let args: usize = rd(ctx as usize);
    if args != 0 && !REPLAYING.load(std::sync::atomic::Ordering::Relaxed) {
        let inv = rd::<u64>(args) as u32 as i32;
        if let Some(add) = read_add(rd(args + 8))
            && let Ok(mut v) = SEEN.try_lock()
            && v.len() < 64
        {
            v.push((inv, add));
        }
    }
    if let Some(d) = HOOK.get() {
        d.call(ctx);
    }
}

/// Hooks the add native's handler (only when its first bytes are the ones of 1.0.2.1).
///
/// # Safety
/// `base` is the game's image, 1.0.2.1.
pub(super) unsafe fn hook(base: usize) {
    if !natives::has(natives::ADD_REQUEST) || HOOK.get().is_some() {
        return;
    }
    let at = base + natives::ADD_REQUEST.1;
    if rd::<u64>(at) != u64::from_le_bytes([0x56, 0x48, 0x83, 0xEC, 0x30, 0x83, 0x79, 0x10]) {
        tracing::warn!("trunks: the add handler is not what it should be: trunks not kept");
        return;
    }
    // SAFETY: the handler of build 1.0.2.1 (checked), detoured with its own signature.
    let d = match unsafe { GenericDetour::<Handler>::new(std::mem::transmute::<usize, Handler>(at), on_add) } {
        Ok(d) => d,
        Err(e) => {
            tracing::warn!(%e, "trunks: hook failed");
            return;
        }
    };
    if HOOK.set(d).is_ok() {
        // SAFETY: enables the detour.
        let ok = unsafe { HOOK.get().map(|d| d.enable()) };
        tracing::info!(?ok, "trunks: add hook on");
    }
}

/// Takes the hook off (before an unload).
pub(super) fn unhook() {
    if let Some(d) = HOOK.get() {
        // SAFETY: restores the handler's bytes.
        let _ = unsafe { d.disable() };
    }
}

/// Replays `add` into inventory `inv`: a request built from the copy (a stand-in type record holding the type hash,
/// which is all the handler checks). The engine creates the item; the id it gives back, or -1.
fn replay(inv: i32, add: &Add) -> i32 {
    if !natives::has(natives::ADD_REQUEST) {
        return -1;
    }
    let ty: [u64; 4] = [0, 0, ADD_TYPE, 0];
    let list = |l: &Option<(u32, Vec<u8>)>| -> Vec<u8> {
        let Some((stride, e)) = l else { return Vec::new() };
        let mut b = vec![0u8; 0x28 + e.len() + 16];
        b[8..12].copy_from_slice(&((e.len() as u32) / stride).to_le_bytes());
        b[0x10..0x14].copy_from_slice(&stride.to_le_bytes());
        b[0x28..0x28 + e.len()].copy_from_slice(e);
        b
    };
    let la = list(&add.a);
    let lb = list(&add.b);
    let mut obj = vec![0u8; 0x100];
    obj[0..8].copy_from_slice(&(ty.as_ptr() as u64).to_le_bytes());
    obj[8..12].copy_from_slice(&add.op.to_le_bytes());
    obj[0x0C..0x14].copy_from_slice(&add.reason.to_le_bytes());
    obj[0x14..0x18].copy_from_slice(&add.item.to_le_bytes());
    let pa = if la.is_empty() { 0u64 } else { la.as_ptr() as u64 };
    let pb = if lb.is_empty() { 0u64 } else { lb.as_ptr() as u64 };
    obj[0x18..0x20].copy_from_slice(&pa.to_le_bytes());
    obj[0x20..0x28].copy_from_slice(&pb.to_le_bytes());
    let p = obj.as_ptr() as u64;
    REPLAYING.store(true, std::sync::atomic::Ordering::Relaxed);
    let id: i32 = native!(natives::ADD_REQUEST, inv, p);
    REPLAYING.store(false, std::sync::atomic::Ordering::Relaxed);
    id
}

/// What one trunk item was made from: its item hash in the trunk and the add requests that made it.
#[derive(Clone, Debug)]
struct Group {
    hash: u32,
    adds: Vec<Add>,
}

/// Adds that come within this long after an item showed up belong to it (a stow sends 2: the bag, then its cash).
const SAME_STOW: Duration = Duration::from_secs(4);

/// One kept car's trunk this run.
#[derive(Default)]
struct Live {
    car: Option<Guid>,
    inv: i32,
    /// Top-level item hashes as last seen.
    last: Option<Vec<u32>>,
    /// Restored (or found not empty) for this car handle.
    settled: bool,
    /// Don't read changes until then (our own replays land).
    quiet_until: Option<Instant>,
    /// "Not there yet" logged.
    told: bool,
}

/// The trunks of the kept cars: saved groups per car key, and what each car's trunk looks like now.
#[derive(Default)]
pub(super) struct Trunks {
    saved: Option<HashMap<String, Vec<Group>>>,
    live: HashMap<String, Live>,
    next: Option<Instant>,
    /// Adds seen whose item has not shown up in the trunk yet (car key, add).
    pending: Vec<(String, Add, Instant)>,
    /// The last item that took adds, per car (its index in the saved list, when), for late adds of the same stow.
    last_group: HashMap<String, (usize, Instant)>,
}

fn trunks_file() -> std::path::PathBuf {
    crate::data_dir().join("kept-trunks.tsv")
}

fn load() -> HashMap<String, Vec<Group>> {
    let mut map: HashMap<String, Vec<Group>> = HashMap::new();
    let Ok(text) = std::fs::read_to_string(trunks_file()) else { return map };
    for line in text.lines() {
        let mut f = line.split('\t');
        let (Some(key), Some(hash)) = (f.next(), f.next()) else { continue };
        let Ok(hash) = u32::from_str_radix(hash, 16) else { continue };
        let adds: Vec<Add> = f.filter_map(Add::parse).collect();
        if !adds.is_empty() {
            map.entry(key.to_string()).or_default().push(Group { hash, adds });
        }
    }
    map
}

fn store(map: &HashMap<String, Vec<Group>>) {
    let mut text = String::new();
    for (key, groups) in map {
        for g in groups {
            text.push_str(&format!("{key}\t{:08x}", g.hash));
            for a in &g.adds {
                text.push('\t');
                text.push_str(&a.hex());
            }
            text.push('\n');
        }
    }
    let _ = std::fs::write(trunks_file(), text);
}

/// The trunk's top-level item hashes, or `None` when it can't be read.
fn top_hashes(car: Guid) -> Option<(i32, Vec<u32>)> {
    let (inv, trunk) = container(car).ok()?;
    let mut out = Vec::new();
    for i in 0..64i32 {
        let mut from = trunk;
        let mut child = Cells::default();
        let there: bool = native!(natives::ITEM_CHILD, inv, &raw mut from, i, &raw mut child);
        if !there || child.0[1] == 0 {
            break;
        }
        out.push(child.0[2] as u32);
    }
    Some((inv, out))
}

/// Hashes in `now` that are not in `before` (as multisets), and the reverse.
fn diff(before: &[u32], now: &[u32]) -> (Vec<u32>, Vec<u32>) {
    let mut left = before.to_vec();
    let mut added = Vec::new();
    for h in now {
        if let Some(i) = left.iter().position(|x| x == h) {
            left.remove(i);
        } else {
            added.push(*h);
        }
    }
    (added, left)
}

/// `map` with the names in `moved` ((was, now)) changed, all at once: two may have swapped.
fn renamed<T>(mut map: HashMap<String, T>, moved: &[(String, String)]) -> HashMap<String, T> {
    let taken: Vec<_> = moved.iter().filter_map(|(was, now)| map.remove(was).map(|v| (now.clone(), v))).collect();
    map.extend(taken);
    map
}

impl Trunks {
    /// Kept cars got other spots: their saved trunks go along ((was, now); they may have swapped spots).
    pub(super) fn rename(&mut self, moved: &[(String, String)]) {
        let to = |key: &str| moved.iter().find(|(was, _)| was == key).map(|(_, now)| now.clone());
        let saved = self.saved.get_or_insert_with(load);
        let with_items = moved.iter().filter(|(was, _)| saved.contains_key(was)).count();
        tracing::info!(cars = moved.len(), with_items, "trunks: kept cars got other spots, their trunks go along");
        *saved = renamed(std::mem::take(saved), moved);
        if with_items > 0 {
            store(saved);
        }
        self.live = renamed(std::mem::take(&mut self.live), moved);
        self.last_group = renamed(std::mem::take(&mut self.last_group), moved);
        for (key, _, _) in &mut self.pending {
            if let Some(now) = to(key) {
                *key = now;
            }
        }
    }

    /// Every 2 s: copies stowed into kept cars are matched to their items, items taken out drop theirs, and a kept
    /// car that came back with an empty trunk gets its items again.
    pub(super) fn tick(&mut self, cars: &[(String, Option<Guid>)], now: Instant) {
        let seen: Vec<(i32, Add)> = SEEN.lock().map(|mut v| std::mem::take(&mut *v)).unwrap_or_default();
        if self.next.is_some_and(|t| now < t) && seen.is_empty() {
            return;
        }
        if self.next.is_none_or(|t| now >= t) {
            self.next = Some(now + Duration::from_secs(2));
        }
        if self.saved.is_none() {
            self.saved = Some(load());
        }
        let mut changed = false;
        // Adds to a kept car's inventory: waiting for their item.
        for (inv, add) in seen {
            if let Some((key, _)) = self.live.iter().find(|(_, l)| l.inv == inv && l.car.is_some()) {
                tracing::info!(car = key.as_str(), item = format_args!("{:08x}", add.item), "trunks: item stowed in a kept car");
                self.pending.push((key.clone(), add, now));
            }
        }
        self.pending.retain(|(_, _, t)| now - *t < Duration::from_secs(20));
        for (key, car) in cars {
            let live = self.live.entry(key.clone()).or_default();
            // Gone, or a new car for this key: its trunk starts over (and is restored again).
            if live.car != *car {
                *live = Live { car: *car, ..Live::default() };
            }
            let Some(car) = *car else { continue };
            if !super::exists(car) {
                continue;
            }
            let saved = self.saved.get_or_insert_with(HashMap::new);
            // A parked car has no inventory until you stow into it or get in. A kept car with saved items gets one
            // now, as the trunk script makes it on a stow, so its trunk is full again on foot.
            if !live.settled
                && natives::has(natives::MAKE_VEHICLE_INVENTORY)
                && saved.get(key).is_some_and(|g| !g.is_empty())
            {
                let inv: i32 = native!(natives::VEHICLE_INVENTORY, car);
                if inv == -1 || inv == 0 {
                    let made: bool = native!(natives::MAKE_VEHICLE_INVENTORY, car);
                    tracing::info!(car = key.as_str(), made, "trunks: made the kept car's inventory");
                }
            }
            let Some((inv, items)) = top_hashes(car) else {
                if !live.settled && !live.told {
                    live.told = true;
                    tracing::info!(car = key.as_str(), why = ?container(car).err(), "trunks: trunk not there yet (made when you get in)");
                }
                continue;
            };
            live.inv = inv;
            if !live.settled {
                // The game fills a new car's trunk with its own junk: every saved item not in it already comes back.
                let groups = saved.get(key).cloned().unwrap_or_default();
                tracing::info!(car = key.as_str(), inv = format_args!("{inv:#x}"), items = ?items, saved = groups.len(), "trunks: kept car's trunk seen");
                let mut there = items.clone();
                let missing: Vec<&Group> = groups
                    .iter()
                    .filter(|g| match there.iter().position(|h| *h == g.hash) {
                        Some(i) => {
                            there.remove(i);
                            false
                        }
                        None => true,
                    })
                    .collect();
                if !missing.is_empty() {
                    let mut made = 0;
                    for g in &missing {
                        for a in &g.adds {
                            if replay(inv, a) >= 0 {
                                made += 1;
                            }
                        }
                    }
                    tracing::info!(car = key.as_str(), items = missing.len(), requests = made, already = items.len(), "trunks: kept car's trunk put back");
                    live.quiet_until = Some(now + Duration::from_secs(6));
                } else if !groups.is_empty() {
                    tracing::info!(car = key.as_str(), items = groups.len(), "trunks: kept car's items already in its trunk");
                }
                live.settled = true;
                live.last = None;
                continue;
            }
            if live.quiet_until.is_some_and(|t| now < t) {
                continue;
            }
            let Some(before) = live.last.replace(items.clone()) else { continue };
            let (added, gone) = diff(&before, &items);
            let groups = saved.entry(key.clone()).or_default();
            // New items: each takes the adds seen for this car (in order).
            for h in added {
                let adds: Vec<Add> = self.pending.iter().filter(|(k, _, _)| k == key).map(|(_, a, _)| a.clone()).collect();
                self.pending.retain(|(k, _, _)| k != key);
                if adds.is_empty() {
                    // Moved in, not made (a gun): nothing to replay, so it is not kept (yet).
                    tracing::info!(car = key.as_str(), item = format_args!("{h:08x}"), "trunks: item in a kept car's trunk with no copy: not kept");
                    continue;
                }
                groups.push(Group { hash: h, adds });
                self.last_group.insert(key.clone(), (groups.len() - 1, now));
                changed = true;
            }
            // Adds left over with no new item, right after one: the rest of that stow.
            if let Some((gi, t)) = self.last_group.get(key).copied()
                && now - t < SAME_STOW
                && let Some(g) = groups.get_mut(gi)
            {
                let late: Vec<Add> = self.pending.iter().filter(|(k, _, _)| k == key).map(|(_, a, _)| a.clone()).collect();
                if !late.is_empty() {
                    self.pending.retain(|(k, _, _)| k != key);
                    tracing::info!(car = key.as_str(), late = late.len(), "trunks: more of the same stow");
                    g.adds.extend(late);
                    changed = true;
                }
            }
            for h in gone {
                if let Some(i) = groups.iter().position(|g| g.hash == h) {
                    groups.remove(i);
                    self.last_group.remove(key);
                    changed = true;
                    tracing::info!(car = key.as_str(), item = format_args!("{h:08x}"), "trunks: item taken out of a kept car");
                }
            }
        }
        if changed && let Some(saved) = &self.saved {
            store(saved);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn an_add_survives_the_file() {
        let a = Add { op: 0x43B7_248B, reason: 0x4940_022D_0000_0000, item: 0x5989_9517, a: Some((12, (0..36).collect())), b: None };
        assert_eq!(Add::parse(&a.hex()), Some(a));
        assert_eq!(Add::parse("1,2,3,c:0102,-"), None, "elements must fill whole strides");
    }

    #[test]
    fn trunk_changes_are_counted_as_multisets() {
        assert_eq!(diff(&[1, 2, 2], &[2, 3]), (vec![3], vec![1, 2]));
        assert_eq!(diff(&[], &[5]), (vec![5], vec![]));
    }
}

#[cfg(test)]
mod rename_tests {
    use super::*;

    #[test]
    fn swapped_spots_swap_trunks() {
        let group = |hash| Group { hash, adds: Vec::new() };
        let saved = HashMap::from([("a".to_string(), vec![group(1)]), ("b".to_string(), vec![group(2)])]);
        let moved = [("a".to_string(), "b".to_string()), ("b".to_string(), "c".to_string())];
        let now = renamed(saved, &moved);
        assert_eq!((now.len(), now["b"][0].hash, now["c"][0].hash), (2, 1, 2));
    }
}
