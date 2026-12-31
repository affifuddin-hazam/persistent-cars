//! The title's own script functions ("natives"), called in its process: each
//! by its 64-bit hash and where its handler is in `game_scarlett_master.exe`
//! 1.0.2.1. The hash is read out of the handler's code before the first call,
//! so a handler that is not the one meant is never called.
//!
//! The hashes, the call's layout and what the natives do are from gta6master
//! (MIT License, Copyright (c) 2026 gta6master contributors); the density
//! natives were found in the title's code here (2026-12-05).

use std::sync::OnceLock;

/// A native: its hash, and its handler's offset in the image.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) struct Native(pub(super) u64, pub(super) usize);

macro_rules! natives {
    ($($name:ident = $hash:literal, $at:literal;)*) => {
        $(pub(super) const $name: Native = Native($hash, $at);)*
        pub(super) const ALL: &[(&str, Native)] = &[$((stringify!($name), $name)),*];
    };
}

natives! {
    GET_PLAYER_PED = 0x2DFE46C8D8A0DAA1, 0x45013E0;
    DOES_ENTITY_EXIST = 0xD1F0E9882BD42914, 0x3C07510;
    GET_VEHICLE_PED_IS_IN = 0xE5D157829F6B52FE, 0x4BF5050;
    SET_ENTITY_AS_MISSION_ENTITY = 0xF7D1A79123E63D77, 0x3C12F00;
    DELETE_VEHICLE = 0x73B58F071DF56F62, 0x4A80530;
    DELETE_ENTITY = 0x42E65B68B32C7387, 0x3C06FF0;
    DISABLE_CONTROL_ACTION = 0xF863094301664992, 0x4BC94F0;
    PLACE_ENTITY_ON_GROUND_PROPERLY = 0x6188D2D66A786EC4, 0x3C0FBB0;
    ACTIVATE_PHYSICS = 0x0F1DF8CF8EFCEE52, 0x44FBB70;
    GET_ENTITY_SPEED = 0x5ACC207E04945AEF, 0x3C0A900;
    GET_PED_IN_VEHICLE_SEAT = 0x8F49AC9944BF22DD, 0x4A85110;
    IS_ENTITY_DEAD = 0x18AFB44582A4E077, 0x3C0DDB0;
    GET_ENTITY_COORDS = 0x6C660BB25792A0F9, 0x3C09D00;
    GET_ENTITY_HEADING = 0x91D0AAF83DCF226A, 0x3C09ED0;
    SET_ENTITY_COORDS_AND_HEADING = 0xA3DF0FC3F6E71CA9, 0x3C135B0;
    GET_IS_LOADING_SCREEN_ACTIVE = 0x6F9A64F38E2B40A7, 0x3CCE040;
    IS_SCREEN_FADED_IN = 0x0430B50DC8065BD9, 0x3CD48C0;
    IS_PLAYER_PLAYING = 0x93551A734004CA67, 0x4503310;
    FREEZE_ENTITY = 0x294E68AB82610485, 0x3C08A00;
    SET_FOCUS = 0x99BABF1DDA091077, 0x446A220;
    CLEAR_FOCUS = 0x1B6C104179335083, 0x445C750;
    REQUEST_COLLISION = 0xAF2E76B07C5728E9, 0x445C680;
    IS_COLLISION_READY = 0xEC63BA54940423B9, 0x3C0CEC0;
    GET_MODEL_DIMENSIONS = 0x2FAB58182347222A, 0x3E867B0;
    GET_GROUND_Z = 0x9CE61954D5D63565, 0x3E85910;
    SHAPE_TEST_LOS = 0x5CE1AA79C886F927, 0x4462E00;
    GET_SHAPE_TEST_RESULT = 0xAEF704E212175383, 0x445F390;
    IS_MODEL_VALID = 0xF848F103C6D37271, 0x445F9B0;
    REQUEST_MODEL = 0x9DB903CF05D701C5, 0x4461060;
    HAS_MODEL_LOADED = 0x622A2E49ED7C4747, 0x44695E0;
    RELEASE_MODEL = 0xD742B065B5269106, 0x4460770;
    SET_VEHICLE_HAS_BEEN_OWNED_BY_PLAYER = 0x12C6863A44A5C057, 0x4A935A0;
    SET_VEHICLE_IS_STOLEN = 0x200DA36593CD037E, 0x4A93AF0;
    IS_VEHICLE_STOLEN = 0x14E9193CDDCCA2CF, 0x4A8A8A0;
    SET_VEHICLE_INFLUENCES_WANTED_LEVEL = 0x02AFE25D3E7BD0BF, 0x4A93970;
    DECOR_REMOVE = 0x85F775E2D4580A78, 0x3CDA720;
    DECOR_GET_BOOL = 0x8E544E68210C0E4F, 0x3CDA3D0;
    DECOR_GET_INT = 0x889D0264BB249D8D, 0x3CDA430;
    GET_ENTITY_MODEL = 0x6DEF2C9A2589560C, 0x3C0A460;
    GET_PLAYERS_LAST_VEHICLE = 0xF4F4E615D069188D, 0x4501530;
    // Trunk (2026-12-19 traces of the game's trunk script): a car's inventory, its root, the trunk container, items.
    VEHICLE_INVENTORY = 0xE4281958371DFEEC, 0x3E8A330;
    INVENTORY_ROOT = 0x3A4F8A203A40DC55, 0x3E8A080;
    ITEM_IN_SLOT = 0x4DA0A53541FEDA8E, 0x3E8A130;
    ITEM_CHILD = 0xD4C7C4BB3265B7A0, 0x3E8A3F0;
    ITEM_COUNT_WITH_GUID = 0xFDC7DDEE3681F2DC, 0x3E8A760;
    PED_INVENTORY = 0x5C09919CEC2DCB5D, 0x3E8A2D0;
    MOVE_ITEM = 0x7145869C1D7EF209, 0x3E8B650;
    MOVE_REQUEST = 0x6B17F62D4AAF7658, 0x3E8AFA0;
    ADD_REQUEST = 0xD164F9540BA81328, 0x3E89B20;
    // Makes a car's inventory (the trunk script calls it when you stow on foot into a car that has none yet).
    MAKE_VEHICLE_INVENTORY = 0x3BA6786D32DAC86E, 0x3E89390;
    SET_VEHICLE_INDICATOR_LIGHTS = 0x1561A233A564614A, 0x4A938A0;
    GET_ENTITY_ROTATION = 0x3CD34B701F635079, 0x3C0A7B0;
    SET_ENTITY_ROTATION = 0x0121BBE16337CEB2, 0x3C14D00;
    // A car's config flags (49 and 77: LOADOUT at its trunk, see loadout.rs; 2026-12-27).
    GET_TRANSPORT_CONFIG_FLAG = 0x33E332430C7D36D3, 0x4BF4F60;
    SET_TRANSPORT_CONFIG_FLAG = 0xD9CCAFF54577E7DE, 0x4BF95F0;
    // The camera the picture is taken with, and where a place is on the screen (lot.rs; read in the handlers 2026-12-29:
    // a place in, two f32 of 0 to 1 out, false and -1 when it is not on the screen).
    RENDERED_CAM_COORD = 0x13D4BE90ACAD1FDA, 0x3CD2F10;
    RENDERED_CAM_ROT = 0x7A22D9359FD97A42, 0x3CD3090;
    RENDERED_CAM_FOV = 0xE1AF7095FB508868, 0x3CD2FD0;
    SCREEN_COORD_FROM_WORLD = 0x3374F13934AF2850, 0x3C0C570;
    // Who stands before the ground, and how (lot.rs): the people around you, and where a joint of theirs is.
    GET_PED_NEARBY_PEDS = 0x8173B594DC070A03, 0x4BCB640;
    GET_ENTITY_BONE_INDEX_BY_NAME = 0x3893EDB145357016, 0x3C09B00;
    GET_WORLD_POSITION_OF_ENTITY_BONE = 0xCB97E35A7D305AF1, 0x3C0CCF0;
    // A lamp for one picture (lamps.rs; read in the handler 2026-12-29): where, red, green, blue (0 to 255), how far it
    // reaches, how strong. And the hour of the day.
    DRAW_LIGHT_WITH_RANGE = 0xF206D80B2D261FB3, 0x3C07A90;
    GET_CLOCK_HOURS = 0x3D4E6E6637D30DF7, 0x3CD0E10;
}


/// What names an entity to the scripts; zero: none.
#[repr(C, align(16))]
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub(super) struct Guid {
    pub(super) low: u64,
    pub(super) high: u64,
}

impl Guid {
    pub(super) fn some(self) -> Option<Guid> {
        (self != Guid::default()).then_some(self)
    }
}

#[repr(C, align(16))]
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub(super) struct Vec3 {
    pub(super) x: f32,
    pub(super) y: f32,
    pub(super) z: f32,
    pub(super) w: f32,
}

impl Vec3 {
    pub(super) fn new(x: f32, y: f32, z: f32) -> Vec3 {
        Vec3 { x, y, z, w: 0.0 }
    }

    pub(super) fn finite(self) -> bool {
        self.x.is_finite() && self.y.is_finite() && self.z.is_finite()
    }

    pub(super) fn far(self, o: Vec3) -> f32 {
        ((self.x - o.x).powi(2) + (self.y - o.y).powi(2) + (self.z - o.z).powi(2)).sqrt()
    }
}

/// A 4-cell script struct the inventory natives read and write (an item reference: flag, GUID, item hash, ...).
#[repr(C, align(16))]
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(super) struct Cells(pub(super) [u64; 4]);

/// The trunk script's move request (a script object of type 0x9D558BEDBAF47087, caught 2026-12-20):
/// +0 type record*, +8 op, +0x0C reason (u64), +0x14 item GUID struct, +0x24 target container GUID struct,
/// +0x34 slot hash, +0x38 count.
#[repr(C, align(16))]
#[derive(Clone, Copy, Debug)]
pub(super) struct Request(pub(super) [u32; 128]);

impl Default for Request {
    fn default() -> Request {
        Request([0; 128])
    }
}

const ARGUMENTS: usize = 32;

/// What a handler is called with.
#[repr(C, align(16))]
pub(super) struct Call {
    arguments: *mut u64,
    result: *mut u64,
    count: i32,
    reserved: u32,
    aligned: u64,
    slots: [u64; ARGUMENTS],
    out: [u64; 4],
}

/// An argument: the 8-byte slots it takes (the rest of a slot is zero).
pub(super) trait Argument {
    fn put(self, to: &mut Vec<u64>);
}

macro_rules! one_slot {
    ($($t:ty => |$v:ident| $as:expr;)*) => {
        $(impl Argument for $t {
            fn put(self, to: &mut Vec<u64>) {
                let $v = self;
                to.push($as);
            }
        })*
    };
}
one_slot! {
    bool => |v| u64::from(v);
    i32 => |v| u64::from(v as u32);
    u32 => |v| u64::from(v);
    u64 => |v| v;
    f32 => |v| u64::from(v.to_bits());
    *mut f32 => |v| v as u64;
    *mut u32 => |v| v as u64;
    *mut Vec3 => |v| v as u64;
    *mut Guid => |v| v as u64;
    *mut u64 => |v| v as u64;
    *mut Cells => |v| v as u64;
    *mut Request => |v| v as u64;
}
impl Argument for Guid {
    fn put(self, to: &mut Vec<u64>) {
        to.extend([self.low, self.high]);
    }
}
impl Argument for Vec3 {
    fn put(self, to: &mut Vec<u64>) {
        let pair = |a: f32, b: f32| u64::from(a.to_bits()) | u64::from(b.to_bits()) << 32;
        to.extend([pair(self.x, self.y), pair(self.z, 0.0)]);
    }
}

/// A result: read from the slots a handler wrote.
pub(super) trait Answer {
    fn take(out: &[u64; 4]) -> Self;
}
impl Answer for () {
    fn take(_: &[u64; 4]) {}
}
impl Answer for bool {
    fn take(out: &[u64; 4]) -> bool {
        out[0] & 0xFF != 0
    }
}
impl Answer for i32 {
    fn take(out: &[u64; 4]) -> i32 {
        out[0] as u32 as i32
    }
}
impl Answer for u32 {
    fn take(out: &[u64; 4]) -> u32 {
        out[0] as u32
    }
}
impl Answer for u64 {
    fn take(out: &[u64; 4]) -> u64 {
        out[0]
    }
}
impl Answer for f32 {
    fn take(out: &[u64; 4]) -> f32 {
        f32::from_bits(out[0] as u32)
    }
}
impl Answer for Guid {
    fn take(out: &[u64; 4]) -> Guid {
        Guid { low: out[0], high: out[1] }
    }
}
impl Answer for Vec3 {
    fn take(out: &[u64; 4]) -> Vec3 {
        let half = |v: u64, high: bool| f32::from_bits(if high { (v >> 32) as u32 } else { v as u32 });
        Vec3::new(half(out[0], false), half(out[0], true), half(out[1], false))
    }
}

/// The hash a handler is for, out of its code (`code` from its first byte):
/// `cmp dword [rcx+10h], 0; js far`, and at `far` a `mov r64, hash`. `None`
/// where that is not what is there.
fn hash_of(code: &[u8]) -> Option<u64> {
    let at = code.get(..64)?.windows(4).position(|w| w == [0x83, 0x79, 0x10, 0x00])?;
    let far = (at + 4..at + 16).find_map(|i| match *code.get(i..i + 6)? {
        [0x78, by, ..] => Some(i as i64 + 2 + i64::from(by as i8)),
        [0x0F, 0x88, a, b, c, d] => Some(i as i64 + 6 + i64::from(i32::from_le_bytes([a, b, c, d]))),
        _ => None,
    })?;
    let far = code.get(usize::try_from(far).ok()?..)?;
    let mov = far.windows(10).take(16).find(|w| w[0] == 0x48 && (0xB8..=0xBF).contains(&w[1]))?;
    Some(u64::from_le_bytes(mov[2..].try_into().ok()?))
}

/// The image's base, and the natives whose handlers are what they should be.
struct Found {
    base: usize,
    handlers: Vec<Native>,
}
static FOUND: OnceLock<Found> = OnceLock::new();

/// Whether the code at `native`'s place in the image at `base` is its handler.
///
/// # Safety
/// `base` is the title's mapped image, of 1.0.2.1.
pub(super) unsafe fn there(base: usize, native: Native) -> bool {
    // SAFETY: the caller's image; every offset is far inside its `.text`.
    hash_of(unsafe { std::slice::from_raw_parts((base + native.1) as *const u8, 512) }) == Some(native.0)
}

/// Looks at every handler of [`ALL`] in the image at `base`; the names of those that are not what they should be.
///
/// # Safety
/// `base` is the title's mapped image, of 1.0.2.1.
pub(super) unsafe fn find(base: usize) -> Vec<&'static str> {
    // SAFETY: the caller's image.
    let (handlers, bad): (Vec<_>, Vec<_>) = ALL.iter().partition(|(_, n)| unsafe { there(base, *n) });
    let _ = FOUND.set(Found { base, handlers: handlers.into_iter().map(|&(_, n)| n).collect() });
    bad.into_iter().map(|&(name, _)| name).collect()
}

/// Where the image is (0: [`find`] was not called).
pub(super) fn base() -> usize {
    FOUND.get().map_or(0, |f| f.base)
}

pub(super) fn has(native: Native) -> bool {
    FOUND.get().is_some_and(|f| f.handlers.contains(&native))
}

fn packed(put: impl FnOnce(&mut Vec<u64>)) -> Call {
    let mut slots = Vec::with_capacity(ARGUMENTS);
    put(&mut slots);
    let mut call = Call {
        arguments: std::ptr::null_mut(),
        result: std::ptr::null_mut(),
        count: slots.len() as i32,
        reserved: 0,
        aligned: 0,
        slots: [0; ARGUMENTS],
        out: [0; 4],
    };
    call.slots[..slots.len()].copy_from_slice(&slots);
    call
}

/// Calls `native`; nothing (and zero) if its handler was not found.
///
/// # Safety
/// On the title's script thread, with the arguments the native takes.
pub(super) unsafe fn call<R: Answer>(native: Native, put: impl FnOnce(&mut Vec<u64>)) -> R {
    let mut call = packed(put);
    let me: *mut Call = &mut call;
    // SAFETY: our own `Call`, alive through the handler; the handler's address was checked ([`has`]).
    unsafe {
        (*me).arguments = (&raw mut (*me).slots).cast();
        (*me).result = (&raw mut (*me).out).cast();
        if has(native) {
            let handler: unsafe extern "C" fn(*mut Call) = std::mem::transmute(base() + native.1);
            handler(me);
        }
        R::take(&(*me).out)
    }
}

/// `native!(NAME, argument, ...)`: calls it with the arguments packed in order.
macro_rules! native {
    ($native:expr $(, $argument:expr)*) => {{
        // SAFETY: only the script thread's tick calls this, with the arguments gta6master established.
        unsafe { $crate::mods::natives::call($native, |_to| { $($crate::mods::natives::Argument::put($argument, _to);)* }) }
    }};
}
pub(super) use native;

#[cfg(test)]
mod tests {
    use std::mem::offset_of;

    use super::*;

    #[test]
    fn a_call_is_laid_out_as_the_handlers_read_it() {
        assert_eq!(offset_of!(Call, arguments), 0);
        assert_eq!(offset_of!(Call, result), 8);
        assert_eq!(offset_of!(Call, count), 0x10);
        assert_eq!(offset_of!(Call, slots), 0x20);
        assert_eq!(offset_of!(Call, out), 0x120);
        assert_eq!((size_of::<Guid>(), align_of::<Guid>(), size_of::<Vec3>()), (16, 16, 16));
    }

    #[test]
    fn arguments_take_the_slots_the_title_gives_them() {
        let call = packed(|to| {
            Guid { low: 1, high: 2 }.put(to);
            Vec3::new(1.0, 2.0, 3.0).put(to);
            true.put(to);
            (-1i32).put(to);
            0.5f32.put(to);
        });
        assert_eq!(call.count, 7);
        assert_eq!(call.slots[..2], [1, 2]);
        assert_eq!(call.slots[2], 0x4000_0000_3F80_0000);
        assert_eq!(call.slots[3], 0x4040_0000);
        assert_eq!(call.slots[4..7], [1, 0xFFFF_FFFF, 0x3F00_0000]);
        assert_eq!(Vec3::take(&[call.slots[2], call.slots[3], 0, 0]), Vec3::new(1.0, 2.0, 3.0));
        assert!(!bool::take(&[0xFF00, 0, 0, 0]), "a bool is one byte");
    }

    /// GET_ENTITY-like stub as the title has them.
    fn stub(hash: u64, long: bool) -> Vec<u8> {
        let mut c = vec![0x56, 0x57, 0x48, 0x83, 0xEC, 0x38, 0x83, 0x79, 0x10, 0x00, 0x48, 0x89, 0xCE];
        if long {
            c.extend([0x0F, 0x88, 0x40, 0, 0, 0]);
        } else {
            c.extend([0x78, 0x40]);
        }
        c.resize(c.len() + 0x40, 0x90);
        c.extend([0x48, 0x8B, 0x06, 0x48, 0xB9]);
        c.extend(hash.to_le_bytes());
        c.resize(512, 0xCC);
        c
    }

    #[test]
    fn a_handler_says_its_hash_and_other_code_does_not() {
        assert_eq!(hash_of(&stub(GET_PLAYER_PED.0, false)), Some(GET_PLAYER_PED.0));
        assert_eq!(hash_of(&stub(GET_PLAYER_PED.0, true)), Some(GET_PLAYER_PED.0));
        assert_eq!(hash_of(&[0x90; 512]), None);
        assert_eq!(hash_of(&[]), None);
        let mut cut = stub(7, false);
        cut.truncate(70);
        assert_eq!(hash_of(&cut), None);
    }

    #[test]
    fn without_the_title_a_native_is_not_called() {
        assert!(!has(GET_PLAYER_PED));
        let ped: Guid = native!(GET_PLAYER_PED, 0i32);
        assert_eq!(ped, Guid::default());
    }

    #[test]
    fn no_native_is_listed_twice() {
        for (i, (name, n)) in ALL.iter().enumerate() {
            assert!(ALL[i + 1..].iter().all(|(_, o)| o.0 != n.0 && o.1 != n.1), "{name}");
        }
    }
}
