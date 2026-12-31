//! Persistent Cars: the cars you keep come back to your safehouse parking slots (or where you last left them) every
//! time you load in, with their mods, made yours and their trackers off; an F2 menu keeps and forgets them, saves the
//! slots, finds copies, and shows where every kept car is (Show on map, Teleport there, Bring it here).
//!
//! The natives, the requests made without one and their layouts are from gta6master (MIT License, Copyright (c) 2026
//! gta6master contributors) and Kerosene (MIT License); the rest is this mod's own.

use std::sync::{Mutex, TryLockError};
use std::time::{Duration, Instant};

pub(crate) mod natives;
mod kept;
mod kits;
mod lamps;
mod loadout;
mod lot;
mod plates;
mod prints;
mod requests;
mod seen;
mod trunk;

use natives::{Guid, Vec3, native};

/// What the mod looks after: the kept cars, the cars made yours, the menu's keys, a teleport on its way.
#[derive(Default)]
struct Cars {
    kept_cars: kept::Kept,
    yours: Vec<Guid>,
    yours_at: Option<Instant>,
    hot_keys: [bool; 7],
    /// Blinkers: the car they were set on, left and right on, and the two keys held last frame.
    blink: (Guid, [bool; 2], [bool; 2]),
    travel: Option<Travel>,
    trunks: trunk::Trunks,
    loadouts: loadout::Loadouts,
    lots: lot::Lots,
    plates: plates::Plates,
}

static STATE: Mutex<Option<Cars>> = Mutex::new(None);

/// Checks the game at `base` and readies the mod; false (logged) when this is not the game version it knows.
///
/// # Safety
/// `base` is the game's mapped image (ViceHook's `getGameBase`).
pub unsafe fn start(base: usize) -> bool {
    if base == 0 {
        tracing::warn!("persistent cars: ViceHook found no game");
        return false;
    }
    // SAFETY: the caller's image.
    let size = unsafe { image_size(base) };
    // SAFETY: the caller's image.
    if let Err(found) = unsafe { version(base, size) } {
        tracing::warn!("persistent cars: off: this exe is {found:x?} (time, size), 1.0.2.1 is {VERSION:x?}");
        return false;
    }
    // SAFETY: the caller's image, large enough for every offset here.
    let bad = unsafe { natives::find(base) };
    // SAFETY: the caller's image.
    let direct = unsafe { requests::there(base) };
    // Every native but these few (each used only when found) must be there.
    const OPTIONAL: [&str; 36] = [
        "SHAPE_TEST_LOS",
        "GET_SHAPE_TEST_RESULT",
        "DRAW_LIGHT_WITH_RANGE",
        "GET_CLOCK_HOURS",
        "GET_PED_NEARBY_PEDS",
        "GET_ENTITY_BONE_INDEX_BY_NAME",
        "GET_WORLD_POSITION_OF_ENTITY_BONE",
        "GET_TRANSPORT_CONFIG_FLAG",
        "SET_TRANSPORT_CONFIG_FLAG",
        "GET_ENTITY_ROTATION",
        "SET_ENTITY_ROTATION",
        "SET_VEHICLE_INDICATOR_LIGHTS",
        "MAKE_VEHICLE_INVENTORY",
        "ADD_REQUEST",
        "MOVE_REQUEST",
        "PED_INVENTORY",
        "MOVE_ITEM",
        "VEHICLE_INVENTORY",
        "INVENTORY_ROOT",
        "ITEM_IN_SLOT",
        "ITEM_CHILD",
        "ITEM_COUNT_WITH_GUID",
        "DECOR_GET_BOOL",
        "DECOR_GET_INT",
        "DECOR_REMOVE",
        "SET_VEHICLE_HAS_BEEN_OWNED_BY_PLAYER",
        "SET_VEHICLE_INFLUENCES_WANTED_LEVEL",
        "SET_VEHICLE_IS_STOLEN",
        "IS_VEHICLE_STOLEN",
        "GET_PLAYERS_LAST_VEHICLE",
        "RENDERED_CAM_COORD",
        "RENDERED_CAM_ROT",
        "RENDERED_CAM_FOV",
        "SCREEN_COORD_FROM_WORLD",
        "GET_PED_IN_VEHICLE_SEAT",
        "IS_ENTITY_DEAD",
    ];
    let needed: Vec<_> = natives::ALL.iter().filter(|(name, n)| !natives::has(*n) && !OPTIONAL.contains(name)).map(|(name, _)| *name).collect();
    if !direct || !needed.is_empty() {
        tracing::warn!(direct, ?needed, "persistent cars: off: the game's code is not what it should be");
        return false;
    }
    // SAFETY: the caller's image.
    unsafe { requests::look_at_plates(base) };
    *STATE.lock().unwrap_or_else(|e| e.into_inner()) = Some(Cars { kept_cars: kept::Kept::from_file(), plates: plates::Plates::from_file(), ..Cars::default() });
    // SAFETY: the caller's image, checked above.
    unsafe { trunk::hook(base) };
    tracing::info!(base = format_args!("{base:#x}"), not_found = ?bad, "persistent cars: ready");
    true
}

/// Takes the trunk hook off (before an unload).
pub fn unhook() {
    plates::close_link();
    trunk::unhook();
}

/// One frame of Persistent Cars, on ViceHook's script fiber.
pub fn tick() {
    let ran = std::panic::catch_unwind(|| {
        let mut state = match STATE.try_lock() {
            Ok(state) => state,
            Err(TryLockError::Poisoned(e)) => e.into_inner(),
            Err(TryLockError::WouldBlock) => return,
        };
        if let Some(cars) = &mut *state {
            cars.cars(Instant::now());
        }
    });
    if ran.is_err() {
        *STATE.lock().unwrap_or_else(|e| e.into_inner()) = None;
        plates::close_link();
        tracing::error!("persistent cars: failed; off for this run");
    }
}

/// The local player's entity, while there is one.
const LOCAL_PLAYER: usize = 0xAB5_6E38;

/// The time and the size in the headers of `game_scarlett_master.exe` 1.0.2.1 (every offset used here is in that size).
const VERSION: (u32, u32) = (0x6AF7_83D4, 0x0B06_D000);

/// Whether the image at `base` is [`VERSION`], or that with more after it; what it is otherwise.
///
/// # Safety
/// `size` bytes are mapped at `base`, the headers first.
unsafe fn version(base: usize, size: usize) -> Result<(), (u32, u32)> {
    // SAFETY: the caller's image: its headers are on its first page.
    let head = unsafe { std::slice::from_raw_parts(base as *const u8, size.min(0x1000)) };
    let u32_at = |at: usize| head.get(at..at + 4).map_or(0, |b| u32::from_le_bytes([b[0], b[1], b[2], b[3]]));
    let pe = (u32_at(0x3C) as usize).min(0xF00);
    let found = (u32_at(pe + 8), u32_at(pe + 24 + 56));
    // Tequila runs the game from its own exe: the game with sections added after its last one. The build time stays,
    // the size grows, and the game's part is where it was. (The natives' own code is checked next, by `natives::find`.)
    if found.0 == VERSION.0 && found.1 >= VERSION.1 && size >= VERSION.1 as usize { Ok(()) } else { Err(found) }
}

/// The size the image at `base` says it has.
///
/// # Safety
/// `base` is a mapped image, its headers on its first page.
unsafe fn image_size(base: usize) -> usize {
    let at = |off: usize| read_u32(base + off).unwrap_or(0) as usize;
    let pe = at(0x3C).min(0xF00);
    at(pe + 24 + 56)
}

/// A short notice and when it was said (Persistent Bodyguard draws it; GhostMenu shows notes in its menu).
static NOTICE: Mutex<Option<(String, Instant)>> = Mutex::new(None);

pub fn notice() -> Option<String> {
    let notice = NOTICE.lock().unwrap_or_else(|e| e.into_inner());
    notice.as_ref().filter(|(_, at)| at.elapsed() < std::time::Duration::from_secs(4)).map(|(w, _)| w.clone())
}

/// When the player was first in the game this run (the load banner's clock).
static SHOWN: Mutex<Option<Instant>> = Mutex::new(None);

pub fn shown_since() -> Option<Instant> {
    *SHOWN.lock().unwrap_or_else(|e| e.into_inner())
}

/// The game's controls kept from it while the menu is open (ScriptHook VI's list for its own menu, names checked against
/// the hash scripts pass for INPUT_MOVE_LR, plus jump, sprint and duck): under larp the menu's keys also reach the game
/// as the pad (Enter is A: 2026-12-09, choosing a row made you jump), and ViceHook can't keep them from it.
const MENU_CONTROLS: [&str; 18] = [
    "INPUT_FRONTEND_UP",
    "INPUT_FRONTEND_DOWN",
    "INPUT_FRONTEND_LEFT",
    "INPUT_FRONTEND_RIGHT",
    "INPUT_FRONTEND_ACCEPT",
    "INPUT_FRONTEND_CANCEL",
    "INPUT_FRONTEND_RDOWN",
    "INPUT_FRONTEND_RRIGHT",
    "INPUT_PHONE",
    "INPUT_CHARACTER_WHEEL",
    "INPUT_SELECT_WEAPON_UNARMED",
    "INPUT_ATTACK",
    "INPUT_AIM",
    "INPUT_MELEE_ATTACK",
    "INPUT_JUMP",
    "INPUT_SPRINT",
    "INPUT_DUCK",
    "INPUT_ENTER",
];

/// A sound of `<NAME>/sounds` (`open` when the menu opens, `move` for each step and choice; own sounds,
/// 2026-12-10), played without waiting. Read once; nothing when the file isn't there (GhostMenu has none).
fn sound(name: &'static str) {
    use std::collections::HashMap;
    use windows_sys::Win32::Media::Audio::{PlaySoundW, SND_ASYNC, SND_MEMORY, SND_NODEFAULT};
    static SOUNDS: Mutex<Option<HashMap<&'static str, &'static [u8]>>> = Mutex::new(None);
    let mut sounds = SOUNDS.lock().unwrap_or_else(|e| e.into_inner());
    let bytes = *sounds.get_or_insert_with(HashMap::new).entry(name).or_insert_with(|| {
        let file = crate::data_dir().join("sounds").join(format!("{name}.wav"));
        // Kept for the run: PlaySound reads it while it plays.
        Box::leak(std::fs::read(file).unwrap_or_default().into_boxed_slice())
    });
    if !bytes.is_empty() {
        // SAFETY: a whole WAV file in memory that lives for the run.
        unsafe { PlaySoundW(bytes.as_ptr().cast(), std::ptr::null_mut(), SND_MEMORY | SND_ASYNC | SND_NODEFAULT) };
    }
}

/// Persistent Cars' menu when open: which card, row, car and button are picked, and what it shows.
#[derive(Clone, Default, Debug)]
pub struct CarsView {
    /// 0: the CARS card (its rows), 1: MY CARS (the picked car's buttons).
    pub card: usize,
    pub row: usize,
    pub pick: usize,
    pub action: usize,
    pub kept: usize,
    pub slots: usize,
    /// The car you are in: its model, and its slot when it is a kept car.
    pub riding: Option<(u64, Option<usize>)>,
    pub cars: Vec<CarLine>,
    /// The parking spots around you, drawn on the ground while Set parking slots here is picked.
    pub lot: Option<std::sync::Arc<crate::bays::Lot>>,
    /// How bright the lamps under the cars are (1 to [`lamps::MOST`], 0: the light is painted); `None`: there are no lamps here.
    pub light: Option<usize>,
}

/// One kept car in MY CARS.
#[derive(Clone, Debug)]
pub struct CarLine {
    pub model: u64,
    pub slot: usize,
    /// 0 you are in it, 1 parked, 2 out, 3 away.
    pub state: u8,
    /// How far, and which way ("3.4 KM NE").
    pub far: Option<String>,
}

static CAR_MENU: Mutex<Option<CarsView>> = Mutex::new(None);

/// The brightest step of the lamps under the cars.
pub const MOST_LIGHT: usize = lamps::MOST;

pub fn car_menu() -> Option<CarsView> {
    CAR_MENU.lock().unwrap_or_else(|e| e.into_inner()).clone()
}

/// The map marker Show on map put on a kept car: (marker, the car).
static CAR_MARKER: Mutex<Option<(i32, Guid)>> = Mutex::new(None);

/// How far `to` is from `from`, and which way ("3.4 KM NE").
fn far_text(from: Vec3, to: Vec3) -> String {
    let (dx, dy) = (to.x - from.x, to.y - from.y);
    let d = (dx * dx + dy * dy + (to.z - from.z).powi(2)).sqrt();
    let bearing = dx.atan2(dy).to_degrees();
    let way = ["N", "NE", "E", "SE", "S", "SW", "W", "NW"][(((bearing + 360.0 + 22.5) / 45.0) as usize) % 8];
    if d < 1000.0 { format!("{:.0} M {way}", d) } else { format!("{:.1} KM {way}", d / 1000.0) }
}

/// `N` bytes at `at`, if they can be read.
fn read<const N: usize>(at: usize) -> Option<[u8; N]> {
    use windows_sys::Win32::System::Diagnostics::Debug::ReadProcessMemory;
    use windows_sys::Win32::System::Threading::GetCurrentProcess;
    let mut out = [0u8; N];
    let mut got = 0;
    // SAFETY: the kernel copies at most `N` bytes into `out`, and fails where there is nothing to read.
    let ok = unsafe { ReadProcessMemory(GetCurrentProcess(), at as *const _, out.as_mut_ptr().cast(), N, &mut got) };
    (at != 0 && ok != 0 && got == N).then_some(out)
}

fn read_u32(at: usize) -> Option<u32> {
    read(at).map(u32::from_le_bytes)
}

fn read_u64(at: usize) -> Option<u64> {
    read(at).map(u64::from_le_bytes)
}

/// The player, there now.
fn player() -> Option<Guid> {
    let ped: Guid = native!(natives::GET_PLAYER_PED, 0i32);
    ped.some().filter(|p| exists(*p))
}

/// Whether the world is up and you are in it: no loading screen, the screen faded in, you playing.
fn world_ready() -> bool {
    let have = |n| natives::has(n);
    if !(have(natives::GET_IS_LOADING_SCREEN_ACTIVE) && have(natives::IS_SCREEN_FADED_IN) && have(natives::IS_PLAYER_PLAYING)) {
        return false;
    }
    let loading: bool = native!(natives::GET_IS_LOADING_SCREEN_ACTIVE);
    let faded_in: bool = native!(natives::IS_SCREEN_FADED_IN);
    let playing: bool = native!(natives::IS_PLAYER_PLAYING, 0i32);
    !loading && faded_in && playing
}

fn exists(entity: Guid) -> bool {
    native!(natives::DOES_ENTITY_EXIST, entity)
}

fn vehicle_of(ped: Guid) -> Option<Guid> {
    let vehicle: Guid = native!(natives::GET_VEHICLE_PED_IS_IN, ped, false);
    vehicle.some()
}

/// Where an entity is, and its heading in radians.
fn place_of(entity: Guid) -> Option<(Vec3, f32)> {
    let at: Vec3 = native!(natives::GET_ENTITY_COORDS, entity, true);
    let heading: f32 = native!(natives::GET_ENTITY_HEADING, entity);
    (at.finite() && heading.is_finite()).then_some((at, heading))
}

fn put(entity: Guid, at: Vec3, heading: f32) {
    native!(natives::SET_ENTITY_COORDS_AND_HEADING, entity, at, heading, false, 0i32, 0.0f32)
}

const fn joaat(name: &str) -> u32 {
    let (name, mut i, mut h) = (name.as_bytes(), 0, 0u32);
    while i < name.len() {
        h = h.wrapping_add(name[i] as u32);
        h = h.wrapping_add(h << 10);
        h ^= h >> 6;
        i += 1;
    }
    h = h.wrapping_add(h << 3);
    h ^= h >> 11;
    h.wrapping_add(h << 15)
}

/// On the way somewhere far: the ground there has to load first.
struct Travel {
    ped: Guid,
    entity: Guid,
    to: Vec3,
    heading: f32,
    /// Find the ground at `to` (a waypoint has no height).
    ground: bool,
    began: Instant,
    ready: u32,
    put: Option<Instant>,
    /// Held high and still over the waypoint while its ground loads (the game loads an area only once you're there).
    lifted: bool,
}

/// Whether key `vk` is held now: from Windows, or from ViceHook's key feed. Windows misses keys while ViceHook keeps
/// them from the game (an open menu: 2026-12-09, the menu took no keys at all); the feed misses keys larp doesn't map
/// to the pad (T, G, Y). Either one is enough.
fn key_down(vk: usize) -> bool {
    // SAFETY: a plain key-state query.
    let windows = (unsafe { windows_sys::Win32::UI::Input::KeyboardAndMouse::GetAsyncKeyState(vk as i32) } as u16) & 0x8000 != 0;
    windows || crate::key_held(vk)
}

impl Cars {
    /// The blinker keys (U and O by default) turn the left and right blinker of the car you sit in on and off.
    fn blinkers(&mut self, ped: Guid) {
        let k = crate::keys::get();
        let held = [key_down(usize::from(k.blink_left)), key_down(usize::from(k.blink_right))];
        let (car, mut on, was) = self.blink;
        self.blink.2 = held;
        if !natives::has(natives::SET_VEHICLE_INDICATOR_LIGHTS) || car_menu().is_some() {
            return;
        }
        let riding: Guid = native!(natives::GET_VEHICLE_PED_IS_IN, ped, false);
        if !exists(riding) {
            return;
        }
        if riding != car {
            on = [false; 2];
        }
        for side in 0..2 {
            if held[side] && !was[side] {
                on[side] = !on[side];
                // The game's sides: 1 left, 0 right.
                let _: () = native!(natives::SET_VEHICLE_INDICATOR_LIGHTS, riding, if side == 0 { 1i32 } else { 0i32 }, on[side]);
            }
        }
        self.blink = (riding, on, held);
    }
}

/// How high you are held over a waypoint while its ground loads.
const LIFT_HEIGHT: f32 = 600.0;

fn say(words: impl Into<String>) {
    let words = words.into();
    tracing::info!(words, "mod menu");
    *NOTICE.lock().unwrap_or_else(|e| e.into_inner()) = Some((words.clone(), Instant::now()));
}

/// A script tag the mod shop reads (its name is not known). Set, the shop "won't service" the car (tried on
/// 2026-12-08 with a car it serviced): an earlier build set it by mistake, so it is taken off again here.
const NO_SERVICE_TAG: i32 = 1_263_317_045;

/// Marks `car` as the player's, not stolen, and not one that brings the police, and takes its tracker off
/// (so mod shops service it: tried in game on 2026-12-08).
/// Deletes a vehicle the menu spawned (never one the player is in): taken as the script's, then deleted; true when gone.
fn delete_vehicle(car: Guid) -> bool {
    if player().is_some_and(|me| vehicle_of(me) == Some(car)) {
        return false;
    }
    let () = native!(natives::SET_ENTITY_AS_MISSION_ENTITY, car, true, true);
    // The delete natives take the address of the reference and clear it.
    let mut handle = car;
    let () = native!(natives::DELETE_VEHICLE, &raw mut handle);
    if exists(car) {
        let mut handle = car;
        let () = native!(natives::DELETE_ENTITY, &raw mut handle);
    }
    // A car no script owns (made by the game's create function, as the menu makes them) is refused by the natives:
    // deleted the way they would after their ownership check.
    // The game removes it a moment later (it still "exists" right after), so a direct delete counts as done.
    if exists(car) && requests::force_delete(car) {
        tracing::info!("mod menu: a car no script owns, deleted directly");
        return true;
    }
    !exists(car)
}

fn make_yours(car: Guid) {
    let _ = requests::remove_tracker(car);
    own_it(car);
}

/// Not stolen, no police, the mod shop's no-service mark off.
fn own_it(car: Guid) {
    if natives::has(natives::DECOR_REMOVE) {
        let _: bool = native!(natives::DECOR_REMOVE, car, NO_SERVICE_TAG);
    }
    if natives::has(natives::SET_VEHICLE_INFLUENCES_WANTED_LEVEL) {
        let () = native!(natives::SET_VEHICLE_INFLUENCES_WANTED_LEVEL, car, false);
    }
    if natives::has(natives::SET_VEHICLE_HAS_BEEN_OWNED_BY_PLAYER) {
        let () = native!(natives::SET_VEHICLE_HAS_BEEN_OWNED_BY_PLAYER, car, true);
    }
    if natives::has(natives::SET_VEHICLE_IS_STOLEN) {
        let () = native!(natives::SET_VEHICLE_IS_STOLEN, car, false);
    }
}


impl Cars {
    /// One frame of Persistent Cars: the kept cars, and its menu (F2: the CARS card with Keep, Forget, slots and
    /// copies; MY CARS with every kept car and Show on map, Teleport there, Bring it here).
    fn cars(&mut self, now: Instant) {
        let Some(ped) = read_u64(natives::base() + LOCAL_PLAYER).filter(|p| *p != 0).and_then(|_| player()) else { return };
        if world_ready() {
            // The load banner's clock: from when you are first in the world.
            SHOWN.lock().unwrap_or_else(|e| e.into_inner()).get_or_insert(now);
            self.kept_cars.tick(ped, now);
            // Before the trunks are renamed and looked at below: the spot a car is saved under may change here.
            if let Some(Ok(w) | Err(w)) = self.kept_cars.parked_by_you(ped, now) {
                say(w);
            }
            for car in self.kept_cars.out() {
                if !self.yours.contains(&car) {
                    self.keep_yours(car);
                }
            }
            if let Some(car) = self.plates.tick(&mut self.kept_cars, ped, now) {
                self.keep_yours(car);
            }
            self.hold_yours(now);
            let moved = self.kept_cars.moved_trunks();
            if !moved.is_empty() {
                self.trunks.rename(&moved);
            }
            let cars = self.kept_cars.trunk_cars();
            self.trunks.tick(&cars, now);
            let out = self.kept_cars.out();
            self.loadouts.tick(&out, now);
        } else {
            self.kept_cars.not_driving();
        }
        self.travel(ped, now);
        self.blinkers(ped);
        let k = crate::keys::get();
        let keys = [k.menu, k.up, k.down, k.left, k.right, k.choose, k.back].map(|vk| key_down(usize::from(vk)));
        let hot = self.hot_keys;
        let pressed = |i: usize| keys[i] && !hot[i];
        let rows = crate::draw::CAR_ROWS.len();
        let mut view = car_menu();
        let before = view.as_ref().map(|v| (v.card, v.row, v.pick, v.action));
        let mut words: Option<Result<String, String>> = None;
        if pressed(0) {
            view = if view.is_some() { None } else { Some(CarsView::default()) };
            if view.is_some() {
                sound("open");
            }
        } else if let Some(v) = view.as_mut() {
            let n = v.cars.len();
            if pressed(6) {
                view = None;
            } else if v.card == 0 {
                if pressed(1) {
                    v.row = (v.row + rows - 1) % rows;
                } else if pressed(2) {
                    v.row = (v.row + 1) % rows;
                } else if pressed(4) && n > 0 {
                    (v.card, v.action) = (1, 0);
                } else if pressed(3) && v.light.is_some() {
                    self.lots.lamps.next();
                } else if pressed(5) {
                    let car = vehicle_of(ped).filter(|c| exists(*c)).ok_or_else(|| "Get into a car first".to_owned());
                    words = Some(match v.row {
                        0 => car.and_then(|c| {
                            let w = self.kept_cars.keep(c);
                            self.keep_yours(c);
                            w
                        }),
                        1 => car.and_then(|c| self.kept_cars.forget(c)),
                        2 => self.kept_cars.slots_from_around(ped, 30.0),
                        _ => {
                            let (gone, stayed) = self.kept_cars.remove_copies(ped);
                            Ok(match (gone, stayed) {
                                (0, 0) => "No extra copies".into(),
                                (g, 0) => format!("{g} copies removed"),
                                (g, s) => format!("{g} removed, {s} the game kept"),
                            })
                        }
                    });
                }
            } else if n == 0 {
                v.card = 0;
            } else if pressed(1) {
                v.pick = (v.pick + n - 1) % n;
            } else if pressed(2) {
                v.pick = (v.pick + 1) % n;
            } else if pressed(3) {
                if v.action == 0 { v.card = 0 } else { v.action -= 1 }
            } else if pressed(4) {
                v.action = (v.action + 1).min(2);
            } else if pressed(5) {
                words = Some(self.car_action(ped, v.pick, v.action, now));
            }
        }
        // What the menu shows (natives: a few per kept car).
        if let Some(v) = view.as_mut() {
            let riding = vehicle_of(ped).filter(|c| exists(*c));
            let me = place_of(ped).map(|(p, _)| p);
            let views = self.kept_cars.views(riding);
            v.kept = views.len();
            v.slots = self.kept_cars.slot_count();
            v.riding = riding.map(|c| {
                let model: u64 = native!(natives::GET_ENTITY_MODEL, c);
                (model, views.iter().find(|x| x.car == Some(c)).map(|x| x.slot))
            });
            v.cars = views
                .iter()
                .map(|x| CarLine {
                    model: x.model,
                    slot: x.slot,
                    state: match x.state {
                        kept::Where::Here => 0,
                        kept::Where::Parked => 1,
                        kept::Where::Out => 2,
                        kept::Where::Away => 3,
                    },
                    far: (x.state != kept::Where::Here).then(|| me.zip(x.at).map(|(m, a)| far_text(m, a))).flatten(),
                })
                .collect();
            v.pick = v.pick.min(v.cars.len().saturating_sub(1));
            if v.cars.is_empty() {
                v.card = 0;
            }
            (v.lot, v.light) = (None, None);
        }
        match view.as_mut().filter(|v| v.card == 0 && crate::draw::CAR_ROWS[v.row] == "slots") {
            Some(v) => {
                let from = Instant::now();
                v.lot = self.lots.look(ped, &self.kept_cars, now).map(std::sync::Arc::new);
                self.lots.lamps.worked(from.elapsed());
                v.light = self.lots.here().then(|| self.lots.lamps.step()).flatten();
            }
            None => self.lots.close(),
        }
        let after = view.as_ref().map(|v| (v.card, v.row, v.pick, v.action));
        if before.is_some() && after.is_some() && (after != before || pressed(5)) {
            sound("move");
        }
        if view.is_some() {
            for control in MENU_CONTROLS {
                let () = native!(natives::DISABLE_CONTROL_ACTION, 0i32, joaat(control), false);
            }
        }
        *CAR_MENU.lock().unwrap_or_else(|e| e.into_inner()) = view;
        self.hot_keys = keys;
        if let Some(Ok(w) | Err(w)) = words {
            say(w);
        }
    }

    /// MY CARS: the picked car's button `action` (0 Show on map, 1 Teleport there, 2 Bring it here).
    fn car_action(&mut self, ped: Guid, pick: usize, action: usize, now: Instant) -> Result<String, String> {
        let riding = vehicle_of(ped).filter(|c| exists(*c));
        let views = self.kept_cars.views(riding);
        let car = *views.get(pick).ok_or("No such kept car")?;
        if car.state == kept::Where::Here {
            return Err("You are in it".into());
        }
        match action {
            0 => {
                let hook = crate::vh::get();
                let mut marker = CAR_MARKER.lock().unwrap_or_else(|e| e.into_inner());
                if let Some((old, on)) = marker.take() {
                    if let Some(remove) = hook.and_then(|h| h.marker_remove) {
                        remove(old);
                    }
                    if Some(on) == car.car {
                        return Ok("Taken off the map".into());
                    }
                }
                let target = car.car.ok_or("It isn't out yet: Teleport there or Bring it here")?;
                let add = hook.and_then(|h| h.marker_add).ok_or("This ViceHook has no map markers (0.10.0 or newer)")?;
                let entity = crate::vh::Entity { a: target.low, b: target.high };
                // The game's personal-vehicle marker, else its objective marker.
                let mut id = add(entity, joaat("blip_style_personal_vehicle"));
                if id <= 0 {
                    id = add(entity, 0x1857_A152);
                }
                tracing::info!(id, "persistent cars: map marker");
                if id <= 0 {
                    return Err("Could not put it on the map".into());
                }
                *marker = Some((id, target));
                Ok("On your map".into())
            }
            1 => {
                let at = car.at.ok_or("Don't know where it is")?;
                let to = Vec3::new(at.x + 3.5, at.y, at.z + 0.5);
                let heading = place_of(riding.unwrap_or(ped)).map_or(0.0, |(_, h)| h);
                self.set_out(ped, to, heading, false, now)
            }
            _ => {
                let (at, heading) = place_of(riding.unwrap_or(ped)).ok_or("Could not read where you are")?;
                self.kept_cars.bring_here(pick, at, heading)
            }
        }
    }

    fn set_out(&mut self, ped: Guid, to: Vec3, heading: f32, ground: bool, now: Instant) -> Result<String, String> {
        if self.travel.is_some() {
            return Err("Wait: you are on your way".into());
        }
        let entity = vehicle_of(ped).unwrap_or(ped);
        let () = native!(natives::SET_FOCUS, to, Vec3::default());
        let () = native!(natives::REQUEST_COLLISION, to);
        // A waypoint: you (and your vehicle) go there at once, held high and still, and are set down once the ground
        // there has loaded (Kerosene's way: the area loads only when you are in it).
        let lifted = ground;
        if lifted {
            let () = native!(natives::FREEZE_ENTITY, entity, true);
            put(entity, Vec3::new(to.x, to.y, LIFT_HEIGHT), heading);
        }
        self.travel = Some(Travel { ped, entity, to, heading, ground, began: now, ready: 0, put: None, lifted });
        Ok("On the way: loading the place".into())
    }

    fn travel(&mut self, ped: Guid, now: Instant) {
        let Some(t) = &mut self.travel else { return };
        let words = if ped != t.ped || vehicle_of(ped).unwrap_or(ped) != t.entity {
            "Stopped: you changed vehicle"
        } else if let Some(put) = t.put {
            if now - put < Duration::from_millis(100) {
                return;
            }
            let there = place_of(t.entity).is_some_and(|(at, _)| at.far(t.to) < 5.0);
            if there { "You are there" } else { "The game put you elsewhere" }
        } else if t.lifted && now - t.began > Duration::from_secs(10) {
            // The ground lookup never answered (2026-12-09: "the place did not load" every time): set down just above
            // the waypoint's own height, as a plain move there works (the game loads the ground under you).
            let at = Vec3::new(t.to.x, t.to.y, t.to.z + 3.0);
            tracing::info!(x = at.x, y = at.y, z = at.z, "mod menu: travel: no ground found, set down at the waypoint's height");
            put(t.entity, at, t.heading);
            let () = native!(natives::FREEZE_ENTITY, t.entity, false);
            t.to = at;
            t.put = Some(now);
            return;
        } else if now - t.began > Duration::from_secs(12) {
            "Gave up: the place did not load"
        } else {
            let () = native!(natives::REQUEST_COLLISION, t.to);
            if t.ground {
                let (mut z, mut up) = (0f32, Vec3::default());
                let from = Vec3::new(t.to.x, t.to.y, t.to.z.max(1000.0));
                let found: bool = native!(natives::GET_GROUND_Z, from, &raw mut z, &raw mut up);
                if !found || !z.is_finite() {
                    if t.ready == 0 {
                        tracing::debug!(found, z, "mod menu: travel: no ground yet");
                    }
                    return;
                }
                t.to.z = z + if t.entity == ped { 0.5 } else { 1.0 };
            }
            let ready: bool = native!(natives::IS_COLLISION_READY, t.to);
            if ready != (t.ready > 0) {
                tracing::info!(z = t.to.z, ready, "mod menu: travel: ground found");
            }
            t.ready = if ready { t.ready + 1 } else { 0 };
            if t.ready >= 3 && now - t.began > Duration::from_millis(200) {
                put(t.entity, t.to, t.heading);
                if t.lifted {
                    let () = native!(natives::FREEZE_ENTITY, t.entity, false);
                }
                t.put = Some(now);
            }
            return;
        };
        let () = native!(natives::CLEAR_FOCUS);
        self.travel = None;
        say(words);
    }

    /// Remembers `car` as yours, the last eight.
    fn keep_yours(&mut self, car: Guid) {
        self.yours.retain(|c| *c != car);
        self.yours.push(car);
        if self.yours.len() > 8 {
            self.yours.remove(0);
        }
    }

    /// Keeps the cars made yours yours: the game marks a car stolen again when you get in, and more.
    fn hold_yours(&mut self, now: Instant) {
        if self.yours.is_empty() || self.yours_at.is_some_and(|t| now - t < Duration::from_secs(2)) {
            return;
        }
        self.yours_at = Some(now);
        self.yours.retain(|c| exists(*c));
        for &car in &self.yours {
            let was_stolen = natives::has(natives::IS_VEHICLE_STOLEN) && {
                let stolen: bool = native!(natives::IS_VEHICLE_STOLEN, car);
                stolen
            };
            if was_stolen {
                tracing::info!(?car, "mod menu: a car made yours was marked stolen again: put back");
            }
            make_yours(car);
        }
    }
}

#[cfg(test)]
mod version_tests {
    use super::*;

    /// The first page of an exe with this build time and size.
    fn head(time: u32, size: u32) -> Vec<u8> {
        let mut page = vec![0u8; 0x1000];
        page[0x3C..0x40].copy_from_slice(&0x180u32.to_le_bytes());
        page[0x188..0x18C].copy_from_slice(&time.to_le_bytes());
        page[0x1D0..0x1D4].copy_from_slice(&size.to_le_bytes());
        page
    }

    fn check(time: u32, size: u32) -> Result<(), (u32, u32)> {
        let page = head(time, size);
        // SAFETY: a page of our own; only the headers are read.
        unsafe { version(page.as_ptr() as usize, size as usize) }
    }

    #[test]
    fn the_game_is_known_alone_and_with_sections_added() {
        assert_eq!(check(VERSION.0, VERSION.1), Ok(()));
        assert_eq!(check(VERSION.0, 0x0B07_3000), Ok(()), "tequila.exe");
    }

    #[test]
    fn another_build_or_a_shorter_exe_is_not() {
        assert_eq!(check(VERSION.0 + 1, VERSION.1), Err((VERSION.0 + 1, VERSION.1)));
        assert_eq!(check(VERSION.0 + 1, 0x0B07_3000), Err((VERSION.0 + 1, 0x0B07_3000)));
        assert_eq!(check(VERSION.0, VERSION.1 - 0x1000), Err((VERSION.0, VERSION.1 - 0x1000)));
    }
}
