//! Your own licence plates: the text you gave a car is put on it, saved with it, and put back whenever the game has made the
//! car anew (it despawned, you loaded in, the game brought its own copy).
//!
//! A car's plate text is 8 characters in its render record; a flag beside them makes the game draw the plate again (read out
//! of the game 2026-12-31: 0x3D45840, its own "new random plate", sets both; 0x52E5220 draws). Where the text lies was found by
//! ViceHook (MIT License, `docs/research/plates.md`). The menu for it is GhostMenu's: it asks through [`Link`].

use std::io::Write;
use std::path::PathBuf;
use std::sync::atomic::{AtomicU32, AtomicU64, AtomicUsize, Ordering};
use std::time::{Duration, Instant};

use super::kept::{Kept, wears};
use super::natives::{self, Guid, native};
use super::{exists, requests, vehicle_of};

/// A plate's text: always 8 characters, A to Z, 0 to 9 and space.
pub(super) type Text = [u8; 8];

/// The text of `words`, small letters made capitals, spaces after it up to 8; `None`: something else in it, too long, or nothing.
pub(super) fn text(words: &[u8]) -> Option<Text> {
    let mut out = [b' '; 8];
    if words.len() > 8 {
        return None;
    }
    for (to, c) in out.iter_mut().zip(words) {
        *to = c.to_ascii_uppercase();
    }
    let fine = |c: &u8| c.is_ascii_uppercase() || c.is_ascii_digit() || *c == b' ';
    (out.iter().all(fine) && out != [b' '; 8]).then_some(out)
}

/// As it is written in a file: `_` for a space (an editor takes spaces off the end of a line).
pub(super) fn written(plate: Text) -> String {
    plate.iter().map(|c| if *c == b' ' { '_' } else { char::from(*c) }).collect()
}

pub(super) fn read(words: &str) -> Option<Text> {
    text(words.trim().replace('_', " ").as_bytes())
}

fn shown(plate: Text) -> String {
    String::from_utf8_lossy(&plate).trim_end().to_owned()
}

/// A plate as the game makes them: `AH3  76Y` (nothing under the logo in the middle).
fn random(mut n: u64) -> Text {
    let mut one = |of: &[u8]| {
        // xorshift64*
        n ^= n >> 12;
        n ^= n << 25;
        n ^= n >> 27;
        of[(n.wrapping_mul(0x2545_F491_4F6C_DD1D) >> 33) as usize % of.len()]
    };
    let (letters, digits) = (b"ABCDEFGHJKLMNPRSTUVWXYZ".as_slice(), b"0123456789".as_slice());
    [one(letters), one(letters), one(digits), b' ', b' ', one(digits), one(digits), one(letters)]
}

/// A plate on a car the game keeps itself (registered): such a car is no kept car, so it is known by its model and its parts.
#[derive(Clone, Debug, PartialEq)]
struct Own {
    model: u64,
    plate: Text,
    parts: Vec<u32>,
    car: Option<Guid>,
}

/// Whether the parts `on` a car the game calls yours are those `saved` with a plate. Some have few parts: then all must be there.
fn same(saved: &[u32], on: &[u32]) -> bool {
    wears(saved, on) || (!saved.is_empty() && saved.len() < 40 && saved.len() == on.len() && saved.iter().all(|p| on.contains(p)))
}

fn parse(line: &str) -> Option<Own> {
    let p: Vec<&str> = line.split('\t').collect();
    let model = u64::from_str_radix(p.first()?.trim_start_matches("0x"), 16).ok()?;
    let parts = p.get(2)?.split(',').filter_map(|h| u32::from_str_radix(h.trim(), 16).ok()).collect();
    Some(Own { model, plate: read(p.get(1)?)?, parts, car: None })
}

fn line(o: &Own) -> String {
    let parts: Vec<String> = o.parts.iter().map(|k| format!("{k:08x}")).collect();
    format!("0x{:016X}\t{}\t{}", o.model, written(o.plate), parts.join(","))
}

fn file() -> PathBuf {
    crate::data_dir().join("plates.tsv")
}

/// A car whose plate was put on this run.
struct Watch {
    car: Guid,
    plate: Text,
    since: Instant,
    /// How many of [`AGAIN`] were done.
    again: usize,
    /// How often it was put on.
    times: u32,
}

/// The game's first drawing of a new car's plate runs on another thread: begun before our text was there and done after it, it
/// takes our flag away with the old text on the plate. So the flag is set again this long after.
const AGAIN: [Duration; 2] = [Duration::from_secs(2), Duration::from_secs(6)];
/// Something else changes the plate as often as this: it is left to that.
const MOST_TIMES: u32 = 30;
/// The most plates kept for registered cars.
const MOST_OWN: usize = 60;

#[derive(Default)]
pub(super) struct Plates {
    own: Vec<Own>,
    watched: Vec<Watch>,
    next: Option<Instant>,
    next_look: Option<Instant>,
}

impl Plates {
    /// The plates as the file has them; nothing is done without the game functions they need.
    pub(super) fn from_file() -> Plates {
        let own = std::fs::read_to_string(file()).map(|t| t.lines().filter_map(parse).take(MOST_OWN).collect()).unwrap_or_default();
        open_link();
        Plates { own, ..Plates::default() }
    }

    fn save(&self) -> bool {
        let done = std::fs::create_dir_all(crate::data_dir()).and_then(|()| {
            let mut out = std::fs::File::create(file())?;
            self.own.iter().try_for_each(|o| writeln!(out, "{}", line(o)))
        });
        if let Err(e) = &done {
            tracing::warn!(%e, "persistent cars: plates: cannot write");
        }
        done.is_ok()
    }

    /// One frame: what GhostMenu asks for, and twice a second every car that has a plate of yours. `gained`: a car kept now.
    pub(super) fn tick(&mut self, kept: &mut Kept, me: Guid, now: Instant) -> Option<Guid> {
        let gained = self.answer(kept, now);
        if !requests::plates_work() || self.next.is_some_and(|t| now < t) {
            return gained;
        }
        self.next = Some(now + Duration::from_millis(500));
        self.look_for_own(me, now);
        self.watched.retain(|w| exists(w.car));
        let of_kept = kept.plates();
        for &(car, plate) in &of_kept {
            if let Some(part) = self.see_to(car, plate, now) {
                kept.without_part(car, part);
            }
        }
        // (Registered once and a kept car now: the plate saved with the kept car is the one, never both in turn.)
        for (car, plate) in self.own.iter().filter_map(|o| Some((o.car?, o.plate))).filter(|(c, _)| !of_kept.iter().any(|(k, _)| k == c)).collect::<Vec<_>>() {
            if let Some(part) = self.see_to(car, plate, now) {
                self.own.iter_mut().filter(|o| o.car == Some(car)).for_each(|o| o.parts.retain(|p| *p != part));
                self.save();
            }
        }
        gained
    }

    /// `car` has `plate` on it, or gets it. A part of the car that says what its plate reads (the game's own special plates)
    /// goes before the text, so it comes off: its key, for it not to be put back.
    fn see_to(&mut self, car: Guid, plate: Text, now: Instant) -> Option<u32> {
        if !exists(car) {
            return None;
        }
        let (on, part) = requests::plate(car)?;
        let at = self.watched.iter().position(|w| w.car == car);
        if on == plate && part.is_none() {
            // Ours is there. (Not watched: it was there already, as after a reload of the mod.)
            let w = &mut self.watched[at?];
            if let Some(wait) = AGAIN.get(w.again).filter(|t| now - w.since >= **t) {
                let drawn = requests::draw_plate_again(car);
                w.again += 1;
                tracing::info!(plate = %shown(plate), after_s = wait.as_secs(), drawn_since = ?drawn, "persistent cars: plate: drawn again to be sure");
            }
            return None;
        }
        let fresh = |times| Watch { car, plate, since: now, again: 0, times };
        let times = at.map_or(0, |i| if self.watched[i].plate == plate { self.watched[i].times } else { 0 });
        if times > MOST_TIMES {
            return None;
        }
        let gone = requests::set_plate(car, plate, part);
        tracing::info!(was = %String::from_utf8_lossy(&on), plate = %shown(plate), part = ?part.map(|p| format!("{p:08x}")), done = gone, times = times + 1, "persistent cars: plate: put on");
        if times == MOST_TIMES {
            tracing::warn!(plate = %shown(plate), "persistent cars: plate: something keeps changing it: left alone from now on");
        }
        match at {
            Some(i) => self.watched[i] = fresh(times + 1),
            None => self.watched.push(fresh(times + 1)),
        }
        part.filter(|_| gone)
    }

    /// The registered cars with a plate of yours: found again (every 3 s) by what the game says, their model and their parts,
    /// and their parts followed while you are in one (a mod shop).
    fn look_for_own(&mut self, me: Guid, now: Instant) {
        if self.own.is_empty() || self.next_look.is_some_and(|t| now < t) {
            return;
        }
        self.next_look = Some(now + Duration::from_secs(3));
        for o in &mut self.own {
            o.car = o.car.filter(|c| exists(*c));
        }
        let riding = vehicle_of(me);
        let mut changed = false;
        for o in self.own.iter_mut().filter(|o| o.car.is_some() && o.car == riding) {
            let Some(car) = o.car else { continue };
            if let Some(parts) = requests::parts(car).filter(|p| !p.is_empty() && *p != o.parts)
                && requests::parts_waiting(car) == (0, 0)
            {
                o.parts = parts;
                changed = true;
            }
        }
        if changed {
            self.save();
        }
        if self.own.iter().all(|o| o.car.is_some()) {
            return;
        }
        for (model, _, object, _) in super::seen::pool_vehicles_with_ids() {
            if !self.own.iter().any(|o| o.car.is_none() && o.model == model) {
                continue;
            }
            let Some(car) = requests::guid_of(object).filter(|c| exists(*c) && !self.own.iter().any(|o| o.car == Some(*c))) else { continue };
            if !super::kept::owned(car) {
                continue;
            }
            let Some(on) = requests::parts(car) else { continue };
            if let Some(o) = self.own.iter_mut().find(|o| o.car.is_none() && o.model == model && same(&o.parts, &on)) {
                o.car = Some(car);
                tracing::info!(model = format_args!("{model:#x}"), plate = %shown(o.plate), "persistent cars: plate: your registered car is here");
            }
        }
    }

    /// What GhostMenu asked for, done and answered; the car that is kept now because of it.
    fn answer(&mut self, kept: &mut Kept, now: Instant) -> Option<Guid> {
        let link = link()?;
        let asked = link.asked.load(Ordering::Acquire);
        if asked == link.done.load(Ordering::Relaxed) {
            return None;
        }
        let car = Guid { low: link.car[0].load(Ordering::Relaxed), high: link.car[1].load(Ordering::Relaxed) };
        let (what, wanted) = (link.what.load(Ordering::Relaxed), link.text.load(Ordering::Relaxed).to_le_bytes());
        let (words, gained) = match self.do_it(kept, car, what, wanted, now) {
            Ok((plate, words, gained)) => {
                link.text.store(u64::from_le_bytes(plate), Ordering::Relaxed);
                link.fine.store(1, Ordering::Relaxed);
                (words, gained)
            }
            Err(words) => {
                link.fine.store(0, Ordering::Relaxed);
                (words, None)
            }
        };
        tracing::info!(what, asked_for = %String::from_utf8_lossy(&wanted), answer = %words, "persistent cars: plate: asked for in GhostMenu");
        link.say(&words);
        link.done.store(asked, Ordering::Release);
        gained
    }

    fn do_it(&mut self, kept: &mut Kept, car: Guid, what: u32, wanted: Text, now: Instant) -> Result<(Text, String, Option<Guid>), String> {
        if !requests::plates_work() {
            return Err("Plates: not in this version of the game".into());
        }
        if !exists(car) {
            return Err("That car is gone".into());
        }
        let (on, _) = requests::plate(car).ok_or("Could not read this car's plate")?;
        match what {
            READ => Ok((kept.plate_of(car).or_else(|| self.own_plate(car)).unwrap_or(on), String::new(), None)),
            SET => {
                let plate = text(&wanted).ok_or("Choose at least one letter or number")?;
                self.watched.retain(|w| w.car != car);
                let (saved, gained) = self.remember(kept, car, plate);
                if let Some(part) = self.see_to(car, plate, now) {
                    kept.without_part(car, part);
                    self.own.iter_mut().filter(|o| o.car == Some(car)).for_each(|o| o.parts.retain(|p| *p != part));
                    self.save();
                }
                Ok((plate, format!("Plate {}: {saved}", shown(plate)), gained.then_some(car)))
            }
            RANDOM => {
                kept.set_plate(car, None);
                if self.own.iter().any(|o| o.car == Some(car)) {
                    self.own.retain(|o| o.car != Some(car));
                    self.save();
                }
                self.watched.retain(|w| w.car != car);
                let seed = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(1, |d| d.as_nanos() as u64) | 1;
                let plate = random(seed);
                let _ = self.see_to(car, plate, now);
                Ok((plate, format!("Plate {}: a random one, not saved", shown(plate)), None))
            }
            _ => Err("GhostMenu and Persistent Cars are of different versions".into()),
        }
    }

    fn own_plate(&self, car: Guid) -> Option<Text> {
        self.own.iter().find(|o| o.car == Some(car)).map(|o| o.plate)
    }

    /// Saves `plate` for `car`: with the kept car it is, for a registered one in a file of its own, and any other car becomes a
    /// kept one. What was done, and whether it is a kept one only now.
    fn remember(&mut self, kept: &mut Kept, car: Guid, plate: Text) -> (String, bool) {
        if kept.set_plate(car, Some(plate)) {
            if self.own_plate(car).is_some() {
                self.own.retain(|o| o.car != Some(car));
                self.save();
            }
            return ("saved with this car".into(), false);
        }
        if super::kept::owned(car) {
            let model: u64 = native!(natives::GET_ENTITY_MODEL, car);
            let parts = requests::parts(car).unwrap_or_default();
            let at = self.own.iter().position(|o| o.car == Some(car)).or_else(|| self.own.iter().position(|o| o.car.is_none() && o.model == model && same(&o.parts, &parts)));
            let known = !parts.is_empty();
            let o = Own { model, plate, parts, car: Some(car) };
            match at {
                Some(i) => self.own[i] = o,
                None if self.own.len() >= MOST_OWN => return ("on, but not saved: too many plates".into(), false),
                None => self.own.push(o),
            }
            let written = self.save();
            return (if written && known { "saved with your registered car" } else { "on, but it could not be saved" }.into(), false);
        }
        match kept.keep(car) {
            Ok(_) => {
                kept.set_plate(car, Some(plate));
                ("saved, and this car is kept now (it comes back here)".into(), true)
            }
            Err(why) => (format!("on, but not saved. {why}"), false),
        }
    }
}

/// Asked: what does the plate read; put this text on; a random one, not saved.
const READ: u32 = 1;
const SET: u32 = 2;
const RANDOM: u32 = 3;

/// The memory GhostMenu asks through (its `src/mods/plate.rs` has the same): it fills in `car`, `what` and `text`, then counts
/// `asked` up; the answer is there once `done` is the same number.
#[repr(C)]
struct Link {
    /// [`HERE`] while Persistent Cars is there to answer.
    here: AtomicU32,
    asked: AtomicU32,
    done: AtomicU32,
    what: AtomicU32,
    car: [AtomicU64; 2],
    text: AtomicU64,
    fine: AtomicU32,
    length: AtomicU32,
    words: [AtomicU64; 32],
}

const HERE: u32 = 0x3154_4C50; // "PLT1"

static LINK: AtomicUsize = AtomicUsize::new(0);

fn link() -> Option<&'static Link> {
    let at = LINK.load(Ordering::Acquire);
    // SAFETY: our own mapping of this size, never taken away; every field is an atomic.
    (at != 0).then(|| unsafe { &*(at as *const Link) })
}

impl Link {
    fn say(&self, words: &str) {
        let end = (0..=words.len().min(256)).rev().find(|n| words.is_char_boundary(*n)).unwrap_or(0);
        for (to, from) in self.words.iter().zip(words.as_bytes()[..end].chunks(8)) {
            let mut b = [0; 8];
            b[..from.len()].copy_from_slice(from);
            to.store(u64::from_le_bytes(b), Ordering::Relaxed);
        }
        self.length.store(end as u32, Ordering::Relaxed);
    }
}

/// A block of memory with a name of this process: any copy of either mod finds it, whatever its file is called.
fn open_link() {
    use windows_sys::Win32::Foundation::INVALID_HANDLE_VALUE;
    use windows_sys::Win32::System::Memory::{CreateFileMappingW, FILE_MAP_ALL_ACCESS, MapViewOfFile, PAGE_READWRITE};
    if LINK.load(Ordering::Acquire) == 0 {
        let name: Vec<u16> = format!("Local\\PersistentCars-plates-{}", std::process::id()).encode_utf16().chain([0]).collect();
        // SAFETY: a NUL-terminated name; the mapping and its view are kept for the run.
        let at = unsafe {
            let map = CreateFileMappingW(INVALID_HANDLE_VALUE, std::ptr::null(), PAGE_READWRITE, 0, size_of::<Link>() as u32, name.as_ptr());
            if map.is_null() { 0 } else { MapViewOfFile(map, FILE_MAP_ALL_ACCESS, 0, 0, size_of::<Link>()).Value as usize }
        };
        LINK.store(at, Ordering::Release);
    }
    match link() {
        Some(l) => {
            // What was asked of a copy before this one is not answered now.
            l.done.store(l.asked.load(Ordering::Acquire), Ordering::Relaxed);
            l.here.store(HERE, Ordering::Release);
        }
        None => tracing::warn!("persistent cars: plates: no memory to talk with GhostMenu through"),
    }
}

/// Nobody answers any more (an unload).
pub(super) fn close_link() {
    if let Some(l) = link() {
        l.here.store(0, Ordering::Release);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_plate_is_eight_capitals_digits_and_spaces() {
        assert_eq!(text(b"yaph"), Some(*b"YAPH    "));
        assert_eq!(text(b"KT7  42Z"), Some(*b"KT7  42Z"));
        assert_eq!(text(b"  A"), Some(*b"  A     "));
        for bad in [b"".as_slice(), b"        ", b"TOO LONG1", b"A-1", b"A\0", "\u{e9}".as_bytes()] {
            assert_eq!(text(bad), None, "{bad:?}");
        }
    }

    #[test]
    fn a_plate_is_written_and_read() {
        for p in [*b"KT7  42Z", *b" A      ", *b"ABCDEFGH"] {
            assert_eq!(read(&written(p)), Some(p));
            assert!(!written(p).contains(' '));
        }
        let o = Own { model: 0xC5DF_EB18_0225_A12A, plate: *b"MY   CAR", parts: vec![1, 0xFFFF_FFFF], car: None };
        assert_eq!(parse(&line(&o)), Some(o));
        assert_eq!(parse("0xC5DFEB180225A12A\t\t1,2"), None);
        assert_eq!(parse("nonsense"), None);
    }

    #[test]
    fn a_random_plate_looks_like_the_games() {
        for n in 1..500u64 {
            let p = random(n * 7919);
            assert_eq!(text(&p), Some(p));
            assert_eq!(&p[3..5], b"  ");
        }
        assert_ne!(random(12345), random(54321));
    }

    #[test]
    fn a_registered_car_is_known_by_its_parts() {
        let many: Vec<u32> = (0..100).collect();
        assert!(same(&many, &many) && same(&many, &many[1..]) && !same(&many, &many[10..]));
        assert!(same(&[1, 2, 3], &[3, 2, 1]) && !same(&[1, 2, 3], &[1, 2]) && !same(&[1, 2], &[1, 2, 3]) && !same(&[], &[]));
    }

    #[test]
    fn the_link_is_laid_out_as_ghostmenus() {
        use std::mem::offset_of;
        let at = [offset_of!(Link, what), offset_of!(Link, car), offset_of!(Link, text), offset_of!(Link, fine), offset_of!(Link, length), offset_of!(Link, words), size_of::<Link>()];
        assert_eq!(at, [12, 16, 32, 40, 44, 48, 304]);
    }
}
