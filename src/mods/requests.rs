//! The things asked of the title without a native: a vehicle, a delete, a car's parts. Each function's first bytes
//! are looked at before the mod starts. Layouts from gta6master (MIT License, Copyright (c) 2026 gta6master
//! contributors; `analysis/vehicle-spawn-scarlett.md`).

use super::natives::{self, Guid, Vec3};
use super::read_u32;

/// A function of the title's, and its first bytes.
pub(super) struct Direct(pub(super) usize, pub(super) [u8; 20]);

/// Asks for a vehicle: (request, callbacks, status) to the request's number.
const CREATE_VEHICLE: Direct = Direct(
    0x4AB_E250,
    [0x41, 0x56, 0x56, 0x57, 0x53, 0x48, 0x81, 0xEC, 0x68, 8, 0, 0, 0xC5, 0x78, 0x29, 0xBC, 0x24, 0x50, 8, 0],
);
/// Whether every function used here starts as it should.
///
/// # Safety
/// `base` is the title's mapped image, of 1.0.2.1.
pub(super) unsafe fn there(base: usize) -> bool {
    let directs = [
        ("CREATE_VEHICLE", CREATE_VEHICLE),
        ("MAKE_REF", MAKE_REF),
        ("VEHICLE_OF", VEHICLE_OF),
        ("DELETE_PREPARE", DELETE_PREPARE),
        ("DELETE_DESTROY", DELETE_DESTROY),
        ("PART_HOLDER", PART_HOLDER),
        ("ADD_PART", ADD_PART),
        ("REMOVE_PART", REMOVE_PART),
    ];
    let mut ok = true;
    for (name, d) in directs {
        // SAFETY: offsets in the mapped image's `.text`.
        let now = unsafe { std::slice::from_raw_parts((base + d.0) as *const u8, d.1.len()) };
        match starts_as(now, &d.1) {
            Start::Same => {}
            Start::Hooked(n) => {
                // Another mod's hook on its first bytes (up to v1.1.0: "the game's code is not what it should be" with other
                // mods in): the rest is the game's, and a call goes through that hook as the game's own calls do.
                tracing::info!(name, hook_bytes = n, first = ?&now[..n.min(now.len())], "persistent cars: a game function is hooked by another mod: used through its hook");
            }
            Start::Other => {
                tracing::warn!(name, found = ?now, "persistent cars: a game function is not what it should be");
                ok = false;
            }
        }
    }
    ok
}

/// How a function's first bytes compare with the game's own.
#[derive(Debug, PartialEq, Eq)]
enum Start {
    Same,
    /// Another mod's jump over its first `n` bytes, the rest the game's.
    Hooked(usize),
    Other,
}

fn starts_as(now: &[u8], game: &[u8]) -> Start {
    if now == game {
        return Start::Same;
    }
    // The jumps hooks put there: jmp rel32 (5), jmp [rip+0] + address (14), mov rax, imm64; jmp rax (12).
    let hook = match now {
        [0xE9, ..] => Some(5),
        [0xFF, 0x25, 0, 0, 0, 0, ..] => Some(14),
        [0x48, 0xB8, _, _, _, _, _, _, _, _, 0xFF, 0xE0, ..] => Some(12),
        _ => None,
    };
    match hook {
        // At least 4 of the game's own bytes left after it, all as they should be (a hook may leave the instruction it
        // cut through as int3 / nop: those bytes are skipped up to the next 4 that match).
        Some(n) if n + 4 <= game.len() => {
            let rest_ok = (n..game.len() - 3).any(|from| now[from..] == game[from..]);
            if rest_ok { Start::Hooked(n) } else { Start::Other }
        }
        _ => Start::Other,
    }
}

#[cfg(test)]
mod start_tests {
    use super::*;

    #[test]
    fn a_car_is_asked_for_by_its_model_or_by_a_version_of_the_games() {
        let at = Vec3 { x: 1.0, y: 2.0, z: 3.0, w: 0.0 };
        let plain = VehicleRequest::new(0xC5DF_EB18_0225_A12A, None, at, 0.5).0;
        let own = VehicleRequest::new(0xC5DF_EB18_0225_A12A, Some(0x1F50_0350), at, 0.5).0;
        assert_eq!((&plain[..8], plain[0x46]), (&0xC5DF_EB18_0225_A12Au64.to_le_bytes()[..], 0));
        assert_eq!((&own[..8], own[0x46]), (&0x1F50_0350u64.to_le_bytes()[..], 1));
        // Nothing else differs; the byte before and the one behind mean other things.
        assert!((8..0xC0).filter(|i| *i != 0x46).all(|i| plain[i] == own[i]) && own[0x47] == 0);
    }

    #[test]
    fn a_hook_over_the_first_bytes_is_told_apart() {
        let game = CREATE_VEHICLE.1;
        assert_eq!(starts_as(&game, &game), Start::Same);
        let mut jmp = game;
        jmp[..5].copy_from_slice(&[0xE9, 1, 2, 3, 4]);
        assert_eq!(starts_as(&jmp, &game), Start::Hooked(5));
        let mut abs = game;
        abs[..14].copy_from_slice(&[0xFF, 0x25, 0, 0, 0, 0, 1, 2, 3, 4, 5, 6, 7, 8]);
        assert_eq!(starts_as(&abs, &game), Start::Hooked(14));
        let mut far = game;
        far[..12].copy_from_slice(&[0x48, 0xB8, 1, 2, 3, 4, 5, 6, 7, 8, 0xFF, 0xE0]);
        assert_eq!(starts_as(&far, &game), Start::Hooked(12));
        // The rest of the instruction the jump cut through left as int3.
        let mut cut = jmp;
        cut[5..8].fill(0xCC);
        assert_eq!(starts_as(&cut, &game), Start::Hooked(5));
        let mut other = game;
        other[15] ^= 0xFF;
        assert_eq!(starts_as(&other, &game), Start::Other);
        // A jump, but not in this function: the end is not the game's.
        let mut elsewhere = jmp;
        elsewhere[19] ^= 0xFF;
        assert_eq!(starts_as(&elsewhere, &game), Start::Other);
    }
}

/// What [`CREATE_VEHICLE`] is given (0xC0 bytes; only what is not zero is named).
///
/// It begins with the model; or, with the byte at 0x46 set, with the number of one of the game's own versions of a car (a preset):
/// the game finds kit and model there, puts its parts on before the car is there, and refuses one it does not know with status 3
/// (read out of it 2026-12-31: 4AB91F0, 4AB8C31, 10F83F0).
#[repr(C, align(16))]
struct VehicleRequest([u8; 0xC0]);

impl VehicleRequest {
    fn new(model: u64, preset: Option<u32>, at: Vec3, heading: f32) -> VehicleRequest {
        let mut r = [0u8; 0xC0];
        let mut put = |at: usize, b: &[u8]| r[at..at + b.len()].copy_from_slice(b);
        match preset {
            None => put(0x00, &model.to_le_bytes()),
            Some(preset) => {
                put(0x00, &u64::from(preset).to_le_bytes());
                put(0x46, &[1]);
            }
        }
        put(0x1C, &(-1i32).to_le_bytes());
        put(0x20, &at.x.to_le_bytes());
        put(0x24, &at.y.to_le_bytes());
        put(0x28, &at.z.to_le_bytes());
        put(0x30, &heading.to_le_bytes());
        // As the game's own script calls fill it (ViceHook's spawnVehicle: flags 0x10100 at +0x38, -1.0 at +0x54).
        // The older fill (+0x3A and +0x45 set, 3.0 at +0x54) made a motorcycle whose light never came on (2026-12-20:
        // a bike from ViceHook's spawn lit with the same parts and the same kept-car natives).
        put(0x39, &[1]);
        put(0x3A, &[1]);
        put(0x54, &(-1.0f32).to_le_bytes());
        // Room for nine parts, none in it; where they are (0x68) is set once the request stays where it is.
        put(0x60, &9u32.to_le_bytes());
        put(0xB4, &(-1i32).to_le_bytes());
        VehicleRequest(r)
    }
}

/// Nothing to call back (all its functions are optional).
#[repr(C, align(16))]
struct NoCallbacks([u64; 14]);

/// Asks the title for a vehicle, as its own version `preset` if there is one; its status (5: taken, 1: its queue is full, 3: it does
/// not know it).
///
/// # Safety
/// On the script thread, the model loaded, in the image in which the function was [`there`].
pub(super) unsafe fn vehicle(model: u64, preset: Option<u32>, at: Vec3, heading: f32) -> i32 {
    let mut request = VehicleRequest::new(model, preset, at, heading);
    let me = (&raw mut request).cast::<u8>();
    let callbacks = NoCallbacks([0; 14]);
    let mut status = 0i32;
    // SAFETY: the request points at its own room for parts; the title copies all it wants before it returns.
    let number = unsafe {
        me.add(0x68).cast::<u64>().write(me as u64 + 0x70);
        let create: unsafe extern "C" fn(*mut u8, *const NoCallbacks, *mut i32) -> u32 =
            std::mem::transmute(natives::base() + CREATE_VEHICLE.0);
        create(me, &callbacks, &mut status)
    };
    tracing::info!(model = format_args!("{model:#x}"), version = format_args!("{:08x}", preset.unwrap_or(0)), number, status, "mod menu: vehicle asked for");
    status
}

/// A script reference (the 16 bytes natives take) from an entity object: (object, out, 2), as ScriptHook VI's pool
/// listing calls it (`entity_make_ref`, 0x1402A6520).
const MAKE_REF: Direct = Direct(
    0x2A_6520,
    [0x41, 0x56, 0x56, 0x57, 0x53, 0x48, 0x83, 0xEC, 0x38, 0xC5, 0xF8, 0x57, 0xC0, 0x48, 0x89, 0xD6, 0x48, 0x89, 0xCF, 0xC5],
);

/// The two steps DELETE_VEHICLE's worker (0x141D291E0) takes once it has checked that the calling script owns the
/// car: (vehicle object) then (vehicle object, 0). Cars made with [`CREATE_VEHICLE`] belong to no script, so the
/// native refuses them; these are called on them directly.
const DELETE_PREPARE: Direct = Direct(
    0xB8_2DB0,
    [0x56, 0x57, 0x48, 0x81, 0xEC, 0xD8, 0, 0, 0, 0x48, 0x8B, 0x01, 0x48, 0x89, 0xCE, 0xFF, 0x90, 0x90, 0x03, 0],
);
const DELETE_DESTROY: Direct = Direct(
    0x9E_A7E0,
    [0x56, 0x48, 0x83, 0xEC, 0x20, 0x48, 0x89, 0xCE, 0x8B, 0x89, 0x9C, 0, 0, 0, 0xE8, 0x4D, 0xBB, 0x3C, 0x04, 0x48],
);

/// Deletes a vehicle the game's own way, without the script-ownership check; whether there was one to delete.
pub(super) fn force_delete(car: Guid) -> bool {
    let base = natives::base();
    // SAFETY: the functions were [`there`]; the object is the car's, as DELETE_VEHICLE resolves it.
    unsafe {
        let vehicle_of: unsafe extern "C" fn(*const Guid) -> usize = std::mem::transmute(base + VEHICLE_OF.0);
        let object = vehicle_of(&car);
        if object == 0 {
            return false;
        }
        let prepare: unsafe extern "C" fn(usize) = std::mem::transmute(base + DELETE_PREPARE.0);
        let destroy: unsafe extern "C" fn(usize, u8) = std::mem::transmute(base + DELETE_DESTROY.0);
        prepare(object);
        destroy(object, 0);
    }
    true
}

/// The script reference of a vehicle object from the pool ([`super::seen::pool_vehicles`]).
pub(super) fn guid_of(object: usize) -> Option<Guid> {
    if object == 0 {
        return None;
    }
    let mut out = Guid::default();
    // SAFETY: the function was [`there`]; `object` is a live pool item read this frame.
    unsafe {
        let make: unsafe extern "C" fn(usize, *mut Guid, i32) = std::mem::transmute(natives::base() + MAKE_REF.0);
        make(object, &mut out, 2);
    }
    out.some()
}

/// The part list of an entity's number (what the game's own "item in slot" native reads): 0 when none. The list is
/// at +0x308 (pointers to catalog entries, each with its key at +0x20), its length at +0x304.
const PART_HOLDER: Direct = Direct(
    0x4E6_81D0,
    [0xB8, 0x11, 0x05, 0, 0, 0x48, 0x8D, 0x15, 0xD4, 0x71, 0xD5, 0x05, 0xC4, 0xE2, 0x78, 0xF7, 0xC1, 0x4C, 0x69, 0xC0],
);

/// The vehicle of a guid (what the game's own vehicle natives use; [`ENTITY_OF`] gives none for a car).
const VEHICLE_OF: Direct = Direct(
    0xD3_5050,
    [0x56, 0x48, 0x83, 0xEC, 0x20, 0xE8, 0x76, 0x22, 0x70, 0xFF, 0x48, 0x85, 0xC0, 0x74, 0x1E, 0x48, 0x89, 0xC6, 0x48, 0x8B],
);

/// The tracker parts a car can carry (the game's own names: joaat).
pub(super) const TRACKERS: [(u32, &str); 5] = [
    (0x3A40_2C7E, "integrated tracker"),
    (0x8C57_0222, "tracker"),
    (0xBCD8_A25F, "advanced tracker"),
    (0x6CFD_DD3E, "military tracker"),
    (0x499D_EBEC, "aircraft tracker"),
];

/// The car's part keys, and the place of its list: (holder, list), or why not.
fn parts_of(car: Guid) -> Result<(usize, usize, Vec<u32>), &'static str> {
    // Never a handle the game no longer has: its number would point the part lookup at nothing (a fault).
    let alive: bool = super::natives::native!(super::natives::DOES_ENTITY_EXIST, car);
    if !alive {
        return Err("No such car");
    }
    let base = natives::base();
    // SAFETY: the functions were [`there`]; what they return is looked at before it is used.
    let holder = unsafe {
        let vehicle_of: unsafe extern "C" fn(*const Guid) -> usize = std::mem::transmute(base + VEHICLE_OF.0);
        let entity = vehicle_of(&car);
        let number = (entity != 0).then(|| read_u32(entity + 0x9C)).flatten().ok_or("No such car")?;
        let holder_of: unsafe extern "C" fn(u32) -> usize = std::mem::transmute(base + PART_HOLDER.0);
        holder_of(number)
    };
    if holder == 0 {
        return Err("This car has no part list");
    }
    let count = read_u32(holder + 0x304).ok_or("Could not read the parts")?.min(256) as usize;
    let list = super::read_u64(holder + 0x308).ok_or("Could not read the parts")? as usize;
    if count > 0 && list == 0 {
        return Err("Could not read the parts");
    }
    let keys = (0..count)
        .map(|i| super::read_u64(list + i * 8).and_then(|e| read_u32(e as usize + 0x20)).unwrap_or(0))
        .collect();
    Ok((holder, list, keys))
}

/// The game's own "take this part off" (holder, part, 0): it does its own bookkeeping (cutting the part out of
/// the list by hand, as a first build did, left a car invisible after a mod shop). It acts only when the holder's
/// owner is of kind 2 (`[[holder + 8] & !15] + 0x30`).
const REMOVE_PART: Direct = Direct(
    0x3D1_E200,
    [0x41, 0x57, 0x41, 0x56, 0x56, 0x57, 0x55, 0x53, 0x48, 0x83, 0xEC, 0x68, 0x48, 0x89, 0xCE, 0x48, 0x8B, 0x49, 0x08, 0x44],
);

/// The game's own "put this part on" (holder, part): it looks the part up in the parts catalog and fits it, doing
/// its own bookkeeping (as [`REMOVE_PART`] does for taking off).
const ADD_PART: Direct = Direct(
    0x3D1_E490,
    [0x56, 0x57, 0x48, 0x8B, 0x05, 0x1F, 0x5A, 0xE6, 0x06, 0x48, 0x85, 0xC0, 0x41, 0x0F, 0x94, 0xC0, 0x85, 0xD2, 0x41, 0x0F],
);

/// `car`'s parts (their keys), trackers left out; `None` when the list cannot be read.
pub(super) fn parts(car: Guid) -> Option<Vec<u32>> {
    let (_, _, keys) = parts_of(car).ok()?;
    Some(keys.into_iter().filter(|k| *k != 0 && !TRACKERS.iter().any(|(t, _)| t == k)).collect())
}

/// Fills in the question "the part that says what the plate reads" (48 bytes and a hash); no more than that.
const PLATE_PART_ASKED: Direct = Direct(
    0x550_9850,
    [0x48, 0x89, 0xC8, 0x31, 0xC9, 0xC5, 0xF8, 0x57, 0xC0, 0x48, 0x8D, 0x15, 0xC0, 0x87, 0xED, 0x00, 0x48, 0x89, 0x48, 0x08],
);
/// Whether a part answering a question is on: (holder, question); the part is at +0x18 of the question then.
const PART_ON: Direct = Direct(
    0x4E6_8240,
    [0x41, 0x56, 0x56, 0x57, 0x53, 0x48, 0x83, 0xEC, 0x28, 0x48, 0x89, 0xD6, 0x8B, 0x52, 0x10, 0x48, 0x89, 0xCF, 0x83, 0xFA],
);
/// Where a car's plate text is in its holder (8 characters, no end mark), and the flags after it: bit 0 has the game draw the
/// plate again, and it takes the bit away then (0x52E5220). While the first character is 0 the game has not made one up yet.
const PLATE_TEXT: usize = 0x508;
const PLATE_FLAGS: usize = 0x510;

static PLATES: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);

/// Whether the plates can be read and changed ([`look_at_plates`] found the game's code as it should be).
pub(super) fn plates_work() -> bool {
    PLATES.load(std::sync::atomic::Ordering::Relaxed)
}

/// Looks at the game code only the plates need; without it the rest of the mod goes on.
///
/// # Safety
/// `base` is the title's mapped image, of 1.0.2.1.
pub(super) unsafe fn look_at_plates(base: usize) {
    // SAFETY: offsets in the mapped image's `.text`.
    let fine = |d: &Direct| starts_as(unsafe { std::slice::from_raw_parts((base + d.0) as *const u8, d.1.len()) }, &d.1) != Start::Other;
    let there = fine(&PLATE_PART_ASKED) && fine(&PART_ON);
    if !there {
        tracing::warn!("persistent cars: plates: off: the game's code is not what it should be");
    }
    PLATES.store(there, std::sync::atomic::Ordering::Relaxed);
}

/// The holder of `car`, when it is a vehicle's and there.
fn holder_with_plate(car: Guid) -> Option<usize> {
    let (holder, _, _) = parts_of(car).ok().filter(|_| plates_work())?;
    let owner = super::read_u64(holder + 8).map(|o| o as usize & !15).filter(|o| *o != 0)?;
    (super::read::<1>(owner + 0x30) == Some([2])).then_some(holder)
}

/// What the plate of `car` reads in its record, and the key of a part that says something else (that one is drawn then).
pub(super) fn plate(car: Guid) -> Option<([u8; 8], Option<u32>)> {
    #[repr(C, align(16))]
    struct Question([u8; 0x80]);
    let holder = holder_with_plate(car)?;
    let text = super::read::<8>(holder + PLATE_TEXT)?;
    let mut q = Question([0; 0x80]);
    let me = (&raw mut q).cast::<u8>();
    // SAFETY: both functions were looked at; the question has more room than they use, the holder is the car's.
    let on = unsafe {
        let ask: unsafe extern "C" fn(*mut u8) -> usize = std::mem::transmute(natives::base() + PLATE_PART_ASKED.0);
        let is_on: unsafe extern "C" fn(usize, *mut u8) -> u8 = std::mem::transmute(natives::base() + PART_ON.0);
        ask(me);
        is_on(holder, me) != 0
    };
    let part = u64::from_le_bytes(q.0[0x18..0x20].try_into().unwrap_or_default()) as usize;
    Some((text, on.then(|| read_u32(part + 0x20)).flatten().filter(|k| *k != 0)))
}

/// Has the plate of `car` read `text` and drawn again; `part`: the part that says otherwise, taken off first. Whether it was done.
pub(super) fn set_plate(car: Guid, text: [u8; 8], part: Option<u32>) -> bool {
    use std::sync::atomic::{AtomicU8, AtomicU64, Ordering};
    let Some(holder) = holder_with_plate(car) else { return false };
    if let Some(key) = part {
        // SAFETY: the function was [`there`]; the holder is a vehicle's ([`holder_with_plate`]).
        unsafe {
            let remove: unsafe extern "C" fn(usize, u32, u32) = std::mem::transmute(natives::base() + REMOVE_PART.0);
            remove(holder, key, 0);
        }
    }
    if super::read::<9>(holder + PLATE_TEXT).is_none() {
        return false;
    }
    // SAFETY: just read; 8 bytes at a multiple of 8, as the game itself writes them, then its flag.
    unsafe {
        AtomicU64::from_ptr((holder + PLATE_TEXT) as *mut u64).store(u64::from_le_bytes(text), Ordering::Release);
        AtomicU8::from_ptr((holder + PLATE_FLAGS) as *mut u8).fetch_or(1, Ordering::Release);
    }
    true
}

/// Has the game draw the plate of `car` again; whether it had drawn it since it was asked last (`None`: no such car).
pub(super) fn draw_plate_again(car: Guid) -> Option<bool> {
    use std::sync::atomic::{AtomicU8, Ordering};
    let holder = holder_with_plate(car)?;
    super::read::<1>(holder + PLATE_FLAGS)?;
    // SAFETY: as in [`set_plate`].
    let was = unsafe { AtomicU8::from_ptr((holder + PLATE_FLAGS) as *mut u8).fetch_or(1, Ordering::AcqRel) };
    Some(was & 1 == 0)
}

/// How many parts the game still has to put on `car` and to take off it: it does so once their files are there (its lists at
/// +0x288 and +0x290 of the holder, each with its length at +0xC and room for 256).
pub(super) fn parts_waiting(car: Guid) -> (u32, u32) {
    let Ok((holder, _, _)) = parts_of(car) else { return (0, 0) };
    let count = |at: usize| {
        let list = super::read_u64(holder + at).unwrap_or(0) as usize;
        if list == 0 { 0 } else { read_u32(list + 0xC).filter(|n| *n <= 256).unwrap_or(0) }
    };
    (count(0x288), count(0x290))
}

/// Puts on `car` each of `wanted` it lacks, through the game's own function; how many were put on.
pub(super) fn fit_parts(car: Guid, wanted: &[u32]) -> usize {
    let Ok((holder, _, have)) = parts_of(car) else { return 0 };
    let owner = super::read_u64(holder + 8).map(|o| o as usize & !15).unwrap_or(0);
    if (owner != 0).then(|| super::read::<1>(owner + 0x30)).flatten() != Some([2]) {
        return 0;
    }
    if wanted.is_empty() {
        return 0;
    }
    // The stock parts the kept car did not have come off first, so a fitted part never sits beside the stock one.
    // (Leaving them on, 2026-12-19, put a stock livery under the custom one and re-added trunk loot every load.)
    for &key in have.iter().filter(|k| **k != 0 && !wanted.contains(k)) {
        // SAFETY: as below.
        unsafe {
            let remove: unsafe extern "C" fn(usize, u32, u32) = std::mem::transmute(natives::base() + REMOVE_PART.0);
            remove(holder, key, 0);
        }
    }
    let mut fitted = 0;
    for &key in wanted.iter().filter(|k| !have.contains(k)) {
        // SAFETY: the function was [`there`]; the holder is the car's, as the game's own reader finds it.
        unsafe {
            let add: unsafe extern "C" fn(usize, u32) = std::mem::transmute(natives::base() + ADD_PART.0);
            add(holder, key);
        }
        fitted += 1;
    }
    // What is on it now: every saved part, and nothing else (bar trackers)?
    let after = parts_of(car).map(|(_, _, k)| k).unwrap_or_default();
    let on = wanted.iter().filter(|k| after.contains(k)).count();
    let missing: Vec<String> = wanted.iter().filter(|k| !after.contains(k)).map(|k| format!("{k:08x}")).collect();
    let extra = after.iter().filter(|k| **k != 0 && !wanted.contains(k) && !TRACKERS.iter().any(|(t, _)| t == *k)).count();
    tracing::info!(
        wanted = wanted.len(),
        added = fitted,
        on,
        extra,
        missing = %missing.join(","),
        "mod menu: kept car: parts fitted"
    );
    fitted
}

/// Takes the tracker part off `car` through the game's own function; its name, or why not.
pub(super) fn remove_tracker(car: Guid) -> Result<&'static str, &'static str> {
    let (holder, _, keys) = parts_of(car)?;
    let Some(&(key, name)) = TRACKERS.iter().find(|(t, _)| keys.contains(t)) else {
        return Err("No tracker on this car");
    };
    let owner = super::read_u64(holder + 8).map(|o| o as usize & !15).unwrap_or(0);
    let kind = (owner != 0).then(|| super::read::<1>(owner + 0x30)).flatten().map(|[k]| k);
    if kind != Some(2) {
        tracing::info!(?kind, "mod menu: tracker: the game's remove refuses this holder");
        return Err("The game would not take the tracker off");
    }
    // SAFETY: the function was [`there`]; the holder is the car's, as the game's own reader finds it.
    unsafe {
        let remove: unsafe extern "C" fn(usize, u32, u32) = std::mem::transmute(natives::base() + REMOVE_PART.0);
        remove(holder, key, 0);
    }
    let (_, _, after) = parts_of(car)?;
    if after.contains(&key) {
        return Err("The tracker is still on");
    }
    tracing::info!(name, "mod menu: tracker removed");
    Ok(name)
}

/// The game's own rebuild of a car's light component from its parts (0x3D40780; the game runs it when a part
/// changes). A car made with [`vehicle`] sometimes came out with that component empty: no lights, no blinkers
/// (2026-12-21); this fills it. Whether it ran.
pub(super) fn rebuild_lights(car: Guid) -> bool {
    const REBUILD: Direct = Direct(
        0x3D4_0780,
        [0x41, 0x56, 0x56, 0x57, 0x53, 0x48, 0x83, 0xEC, 0x28, 0x48, 0x8B, 0x41, 0x08, 0x48, 0x89, 0xCE, 0x48, 0x83, 0xE0, 0xF0],
    );
    let alive: bool = super::natives::native!(super::natives::DOES_ENTITY_EXIST, car);
    if !alive {
        return false;
    }
    let base = natives::base();
    // SAFETY: offsets in the mapped image.
    let there = unsafe { std::slice::from_raw_parts((base + REBUILD.0) as *const u8, 20) } == REBUILD.1;
    if !there {
        return false;
    }
    // SAFETY: the game's own functions (VEHICLE_OF was checked at start; the getter is the blinker native's).
    unsafe {
        let vehicle_of: unsafe extern "C" fn(*const Guid) -> usize = std::mem::transmute(base + VEHICLE_OF.0);
        let r = vehicle_of(&car);
        let number = if r == 0 { 0 } else { read_u32(r + 0x9C).unwrap_or(0) };
        if number == 0 {
            return false;
        }
        let get: unsafe extern "C" fn(u32) -> usize = std::mem::transmute(base + 0x4E9_DBE0);
        let comp = get(number);
        if comp == 0 {
            return false;
        }
        let f: unsafe extern "C" fn(usize) = std::mem::transmute(base + REBUILD.0);
        f(comp);
    }
    true
}
