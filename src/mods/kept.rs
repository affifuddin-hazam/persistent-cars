//! Kept cars, as GTA V's persistent-car mods do it: the cars you keep are written to `GhostMenu\kept-cars.tsv`
//! beside the plugin (model; the spot columns are kept from the first build but not used). Every time you load in
//! (at the safehouse), they are parked in a row beside where you start, as the game parks your last car, made yours
//! and their trackers taken off; this script holds them, so the game's cleanup leaves them be. A kept car is
//! brought once per run.

use std::io::Write;
use std::path::PathBuf;
use std::time::{Duration, Instant};

use super::natives::{self, Guid, Vec3, native};
use super::prints::{Print, size_of};
use super::{exists, make_yours, place_of, plates, requests, say};

/// The most cars kept.
pub(super) const MOST: usize = 12;
/// How far around its spot the game's own copy of a kept car is looked for.
const SEARCH: f32 = 25.0;
/// How far from its spot Remove extra copies (and a found kept car) looks for copies of a kept model.
const COPY_RANGE: f32 = 60.0;
/// How near its spot you must be for a kept car to be brought (the world around you is loaded).
const NEAR: f32 = 180.0;
/// How near you a car the game brought must stand to become a kept car (your safehouse, not traffic far away).
const ADOPT_RANGE: f32 = 150.0;
/// How long after you are first in the game before the cars come (the world around you loads first).
const SETTLE: Duration = Duration::from_secs(12);
/// A parked car of a kept car's model by its spot gets this long to show the game's owner tags before one is made.
const DOUBT: Duration = Duration::from_secs(7);
/// A car asked of the game is still ours when it turns up this much later (2026-12-20: after half a minute).
const LATE: Duration = Duration::from_secs(180);
/// Two slots nearer than this (centre to centre) are one and the same.
const BLOCKED: f32 = 2.5;
/// A spot is taken when another vehicle would stand in the kept car, each this much (m) bigger all around.
const ASIDE: f32 = 0.15;
/// The same for a place that is the car's own: only a car that really would stand in it counts, not a tightly parked neighbour.
const TOUCH: f32 = -0.05;
/// Two standing cars are in each other when they still are with each this much smaller: the game keeps cars that only bump apart.
const INSIDE: f32 = -0.2;
/// You just got near a kept car's spot: the game's own cars there show up first (2027-01-01: ours were made 180 m ahead of
/// you, and a few seconds later the street's stood on the same spots).
const ARRIVE: Duration = Duration::from_secs(4);
/// How long after it was set down a kept car pushed off its spot (a car came up in it) is set down again, how far off (m), and how often.
const PUSHED: Duration = Duration::from_secs(30);
const PUSHED_OFF: f32 = 1.2;
const PUSHED_TIMES: u8 = 3;
/// Something keeps driving over the spot: another kept car first.
const WAIT_FOR_ROOM: Duration = Duration::from_secs(12);
/// A car we asked for is looked for this near where it was asked; the game's copy you get into, this near its spot.
const OWN_SPOT: f32 = 6.0;
/// How near (m) to the place asked for a new car has to be to be the one we asked for: the next parking slot is 3 m on,
/// and a street car can turn up there in the same moment. Ours came out within 2 m each of the 12 times this was logged
/// (2026-12-19 and 12-20, at the very height asked for).
const MADE_SPOT: f32 = 2.0;
/// How near (m) to the place it was left a car wearing its saved parts has to stand ([`Proof::Parts`]).
const AS_LEFT: f32 = 2.0;

/// Why a vehicle is a kept car. Its model and where it stands are never enough: that took strangers' parked cars of the
/// same model for a missing kept one (2026-12-17, 2026-12-22, 2026-12-30).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Proof {
    /// The very vehicle remembered for it in this game process (its unique id).
    Id,
    /// We asked the game for it, and it was not there before.
    Made,
    /// The game says it is yours (registered, or owned): its own copy of the car, brought from its records.
    Owned,
    /// It stands where it was left, with the parts saved for it. The game brings a car back without any tag of its own too:
    /// a Pegassi 0.4 m from its spot, 185 of its 185 parts on, was left alone and made a second time (2026-12-30).
    Parts,
}

/// Whether the parts `on` a car are those `saved` for a kept one. New ones of the same model had 26 to 64 of 100 (2026-12-30);
/// the game's own copy lacks one now and then (1 of 152). With few parts saved there is nothing to tell them by.
pub(super) fn wears(saved: &[u32], on: &[u32]) -> bool {
    let missing = saved.iter().filter(|p| !on.contains(p)).count();
    saved.len() >= 40 && missing * 50 <= saved.len()
}

/// Whether the parts `on` a car are the `saved` ones, as good as all: what is on it may be saved over them later.
fn complete(saved: &[u32], on: &[u32]) -> bool {
    saved.iter().filter(|p| !on.contains(p)).count() * 50 <= saved.len()
}

/// How much room (m) a car put on a place made up for it has all around, half of it here and half around the other one.
const APART: f32 = 0.25;

/// A place for a kept car (its box `size`) whose lot is full, near its own spot `own`: in its row, then the row in front and
/// the one behind, the nearest first, clear of everything in `others`, and only where `good` finds level, empty ground.
fn near_own(own: Vec3, heading: f32, size: &super::prints::Size, others: &[Print], good: impl Fn(Vec3) -> bool) -> Option<Vec3> {
    let (s, c) = heading.sin_cos();
    let mut places = Vec::new();
    for row in [0.0, 6.5, -6.5f32] {
        for n in -6..=6 {
            let side = 3.2 * n as f32;
            places.push(Vec3 { x: own.x - s * row + c * side, y: own.y + c * row + s * side, ..own });
        }
    }
    places.sort_by(|a, b| distance(*a, own).total_cmp(&distance(*b, own)));
    let clear = |p: Vec3| {
        let mine = Print::new(p, heading, size);
        !others.iter().any(|o| mine.hits(o, APART))
    };
    places.into_iter().skip(1).filter(|p| clear(*p)).find(|p| good(*p))
}

/// Whether a car can stand at `at` (its middle): the ground under its middle and its corners is there, level, and at the
/// height of the spot beside it, and nothing (a tree, a wall, a pole) crosses the box it would fill. Two cars once came out
/// 2.7 m too high, in the trees, where nobody had looked for ground (2026-12-31).
fn room(at: Vec3, heading: f32) -> bool {
    let (s, c) = heading.sin_cos();
    let to = |front: f32, right: f32, z: f32| Vec3 { x: at.x - s * front + c * right, y: at.y + c * front + s * right, z, w: 0.0 };
    let under = |front: f32, right: f32| super::lot::ground_at(to(front, right, at.z + 1.2)).filter(|z| z.is_finite());
    let corners = [(0.0, 0.0), (2.3, 0.95), (2.3, -0.95), (-2.3, 0.95), (-2.3, -0.95)];
    let ground: Option<Vec<f32>> = corners.iter().map(|&(f, r)| under(f, r)).collect();
    let Some(ground) = ground else { return false };
    let (low, high) = ground.iter().fold((f32::MAX, f32::MIN), |(l, h), z| (l.min(*z), h.max(*z)));
    if high - low > 0.25 || !(at.z - 1.5..at.z - 0.1).contains(&ground[0]) {
        return false;
    }
    if !natives::has(natives::SHAPE_TEST_LOS) || !natives::has(natives::GET_SHAPE_TEST_RESULT) {
        return true;
    }
    let z = high + 0.6;
    let me = super::player().unwrap_or_default();
    let clear = |a: (f32, f32), b: (f32, f32)| {
        let test: i32 = native!(natives::SHAPE_TEST_LOS, to(a.0, a.1, z), to(b.0, b.1, z), -1i32, me, 7i32);
        let (mut hit, mut end, mut normal, mut entity) = (Guid::default(), Vec3::default(), Vec3::default(), Guid::default());
        let status: u32 = native!(natives::GET_SHAPE_TEST_RESULT, test, &raw mut hit, &raw mut end, &raw mut normal, &raw mut entity, false);
        status == 2 && hit.low & 0xFF == 0
    };
    let [_, fr, fl, br, bl] = corners;
    [(fr, fl), (br, bl), (fr, br), (fl, bl), (fr, bl), (fl, br), ((2.3, 0.0), (-2.3, 0.0)), ((0.0, 0.95), (0.0, -0.95))].into_iter().all(|(a, b)| clear(a, b))
}

/// A kept car taken this run whose saved parts are still looked after: the game puts parts on a while after it is asked to.
struct Dressing {
    at: usize,
    car: Guid,
    next: Instant,
    looks: u8,
}

/// How long after its parts were fitted a car is looked at, and how often.
const DRESSED: Duration = Duration::from_secs(6);
const LOOKS: u8 = 5;

/// A vehicle that is no kept car, standing still near the spots.
#[derive(Clone, Copy)]
struct Stand {
    at: Vec3,
    print: Print,
    model: u64,
    /// It may be the game's own copy of a missing kept car of its model: in the way of the others only.
    maybe: bool,
}

/// Whose a vehicle in the pool is.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Whose {
    /// A kept car: out, remembered by its id, or on its way.
    Kept,
    /// The game's copy of a kept car that is missing.
    Maybe,
    Other,
}

/// A kept car set down by us: looked at until you drive it, so that it does not stay inside another car.
struct Stood {
    at: usize,
    place: Vec3,
    since: Instant,
    next: Instant,
    pushed: u8,
    told: bool,
}

/// A kept car asked of the game: where, when, and which vehicles of its model were there already.
struct Asked {
    at: usize,
    spot: Vec3,
    when: Instant,
    before: Vec<u32>,
}

impl Asked {
    /// Whether the vehicle `id` of its model, at `place`, is the one asked for.
    fn is_it(&self, id: u32, place: Vec3, now: Instant) -> bool {
        // Up and down there is more room: it may have dropped to the ground by the time it is seen.
        let near = (place.x - self.spot.x).hypot(place.y - self.spot.y) < MADE_SPOT && (place.z - self.spot.z).abs() < 3.0;
        !self.before.contains(&id) && near && now.saturating_duration_since(self.when) < LATE
    }
}

/// Whether the car you just got into is a missing kept one, `metres` from that one's own spot (none: no spot was set).
fn is_the_kept_one(proof: Option<Proof>, metres: Option<f32>) -> bool {
    match proof {
        Some(Proof::Id | Proof::Made | Proof::Parts) => true,
        // The game may own another car of that model of yours.
        Some(Proof::Owned) => metres.is_some_and(|m| m < OWN_SPOT),
        None => false,
    }
}

/// The game's own tags on a car: registered, and its owner (0: none). Street cars have neither, a car fresh from the
/// register has the first, the cars it brings from your save have the owner too (read 2026-12-08, 12-17 and 12-19).
fn owner_tags(car: Guid) -> (bool, i32) {
    let registered = natives::has(natives::DECOR_GET_BOOL) && native!(natives::DECOR_GET_BOOL, car, 97_028_177i32);
    let owner = if natives::has(natives::DECOR_GET_INT) { native!(natives::DECOR_GET_INT, car, -1_989_749_903i32) } else { 0 };
    (registered, owner)
}

/// Whether the game counts `car` as yours. (The owner is the same number on every car of yours.)
pub(super) fn owned(car: Guid) -> bool {
    let (registered, owner) = owner_tags(car);
    registered || owner == 866_347_625
}

/// Kept car `gone` was forgotten: the ones after it move up one.
fn moved_up(i: usize, gone: usize) -> Option<usize> {
    match i.cmp(&gone) {
        std::cmp::Ordering::Less => Some(i),
        std::cmp::Ordering::Equal => None,
        std::cmp::Ordering::Greater => Some(i - 1),
    }
}

#[derive(Clone, Debug)]
pub(super) struct KeptCar {
    pub(super) model: u64,
    pub(super) at: Vec3,
    pub(super) heading: f32,
    /// The car in the world, once spawned (or the one you kept, this run).
    pub(super) car: Option<Guid>,
    /// Whether it was out this run: then, gone, it comes back only out of your sight.
    pub(super) seen: bool,
    /// Its parts (mods, paint where the game keeps it as a part), trackers left out: put back when it comes.
    pub(super) parts: Vec<u32>,
    /// Where you last left it after driving it: it comes back there when no safehouse slot is free for it.
    pub(super) last: Option<(Vec3, f32)>,
    /// Driven this run (its last place is followed once you leave it).
    pub(super) ridden: bool,
    /// It had no slot when a lot was saved somewhere else: it stays where you left it, and gets no free slot there.
    pub(super) stays: bool,
    /// The licence plate you gave it ([`plates`]).
    pub(super) plate: Option<plates::Text>,
}

/// Where a kept car is now (Persistent Cars' My Cars list).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Where {
    /// You are in it.
    Here,
    /// Out, on (or near) its parking spot.
    Parked,
    /// Out somewhere else.
    Out,
    /// Not out this run: it comes when you get near its spot.
    Away,
}

/// One kept car as the My Cars list shows it.
#[derive(Clone, Copy, Debug)]
pub(super) struct CarView {
    pub(super) model: u64,
    /// Its place in the list (1 first).
    pub(super) slot: usize,
    pub(super) state: Where,
    /// Where it is (out), or where it parks (away).
    pub(super) at: Option<Vec3>,
    pub(super) car: Option<Guid>,
}

/// One kept car on its way: its place in the list, and where its request is.
#[derive(Clone, Copy)]
struct Coming {
    at: usize,
    asked: Instant,
    made: bool,
}

#[derive(Default)]
pub(super) struct Kept {
    cars: Option<Vec<KeptCar>>,
    first_seen: Option<Instant>,
    /// Vehicles that are no kept car standing still near the spots (seen in the same place 1.5 s apart): spots they are
    /// on are taken, so a kept car parks on another one (2026-12-09: the game parks your Ganado on a kept spot).
    strangers: Vec<Stand>,
    /// Kept cars taken this run and when: looked at for 20 s, set upright if they end up on a side or roof.
    settling: Vec<(Guid, Instant, bool)>,
    /// The last look at those vehicles, and when the next one is due.
    last_look: Vec<(u32, Vec3)>,
    next_look: Option<Instant>,
    /// Since when you have been near the safehouse spots (parking waits a few seconds: the game's own cars there
    /// stream in after you arrive, 2026-12-09).
    near_since: Option<Instant>,
    coming: Option<Coming>,
    /// The kept cars asked of the game and not seen yet, those given up too (they may turn up late).
    asked: Vec<Asked>,
    /// Kept cars just made on no spot of their own: still to be set down on the ground.
    loose: Vec<Guid>,
    /// Kept cars with another car of their model by their spot, and since when: [`DOUBT`].
    doubt: Vec<(usize, Instant)>,
    /// Cars of a kept model left alone (kept car, unique id), told in the log once each.
    refused: Vec<(usize, u32)>,
    /// Cars that could not come this run (not left to retry for ever).
    failed: Vec<usize>,
    /// Cars whose version the game would not make: asked for as plain ones.
    plain: Vec<usize>,
    /// Where the row starts and its heading: beside the car the game parked for you, else your parking spot.
    home: Option<(Vec3, f32)>,
    /// Whether the row starts beside a car (the game's own), one gap out.
    beside: bool,
    /// When the kept cars' parts are next looked at.
    next_parts: Option<Instant>,
    /// The parking slots, read when the mods start.
    slots: Option<Vec<Slot>>,
    /// When the game's own parked cars are next looked at for kept models.
    next_adopt: Option<Instant>,
    /// The unique ids (entity numbers) of the kept cars out in this game process: (kept car, id).
    live: Option<Vec<(usize, u32)>>,
    /// The kept cars already put on their slots this load.
    parked: Vec<usize>,
    /// A kept car asked for with Bring it here (Persistent Cars): it is made beside you, not on its slot.
    summon: Option<(usize, Vec3, f32)>,
    /// Trunks saved under another name now (was, now): their kept cars' spots changed.
    moved: Vec<(String, String)>,
    /// Cars you got into that are not kept ones: never taken for one, wherever you leave them (Keep still keeps them).
    others: Vec<Guid>,
    /// The car you are in.
    ride: Option<Ride>,
    /// The car you drove and left: since when, and since when it stands still.
    left: Option<(Guid, Instant, Option<Instant>)>,
    /// The last car you drove and left, not saved since: back in it to put it right, any small move counts.
    driven: Option<Guid>,
    /// The places found for cars whose lot is full (kept car, when, the place if there is one), looked for every 2 s.
    made_up: std::cell::RefCell<Vec<(usize, Instant, Option<Vec3>)>>,
    /// The kept cars that wait for a free place: since when, and whether you were told.
    waiting: Vec<(usize, Instant, bool)>,
    /// Since when you have been near each kept car's place ([`ARRIVE`]); `None` before the first look.
    arrived: Option<Vec<(usize, Instant)>>,
    /// Kept cars whose place something was driving over: until when the others go first.
    later: Vec<(usize, Instant)>,
    /// The kept cars set down by us.
    stood: Vec<Stood>,
    /// The kept cars whose parts are being looked after.
    dressing: Vec<Dressing>,
    /// The kept cars seen with their saved parts on this run: only what these wear is saved.
    whole: Vec<Guid>,
}

/// The car you are in, to save it when you park it on a free spot.
#[derive(Clone, Copy)]
struct Ride {
    car: Guid,
    /// Where it stood when you first drove it, and whether it was farther than [`DRIVEN`] from there since, you driving.
    from: Option<Vec3>,
    moved: bool,
}

/// A car driven this far (m) and left on a free spot is saved there: not one you only sat in.
const DRIVEN: f32 = 3.0;
/// How near (m) to the middle of a spot a car's middle is when it is parked on it.
const ON_SPOT: f32 = 2.0;
/// It must stand still this long, within the time after you left it.
const STILL: Duration = Duration::from_secs(1);
const ROLLING: Duration = Duration::from_secs(20);

/// Which vehicle is each kept car, in this game process: "pid<TAB>kept car<TAB>entity number" lines.
fn live_file() -> PathBuf {
    crate::data_dir().join("kept-live.txt")
}

fn file() -> PathBuf {
    crate::data_dir().join("kept-cars.tsv")
}

/// The parking slots (one `x y z heading` per line), set with "Use vehicles around me as slots".
fn slots_file() -> PathBuf {
    crate::data_dir().join("kept-slots.txt")
}

/// A parking slot: where, the heading, and whether a bike stood there (bikes go to bike slots).
#[derive(Clone, Copy)]
struct Slot {
    at: Vec3,
    heading: f32,
    bike: bool,
}

/// Whether a model is a motorcycle or a bicycle (the spawner's classes say).
pub(super) fn is_bike(model: u64) -> bool {
    crate::catalog::VEHICLES
        .iter()
        .filter(|c| c.name == "Motorcycles" || c.name == "Bicycles")
        .any(|c| c.keys.contains(&model))
}

fn load_slots() -> Vec<Slot> {
    let Ok(text) = std::fs::read_to_string(slots_file()) else { return Vec::new() };
    text.lines()
        .filter_map(|l| {
            let w: Vec<&str> = l.split_whitespace().collect();
            let v: Vec<f32> = w.iter().take(4).filter_map(|x| x.parse().ok()).collect();
            (v.len() == 4).then(|| Slot {
                at: Vec3 { x: v[0], y: v[1], z: v[2], w: 0.0 },
                heading: v[3],
                bike: w.get(4) == Some(&"bike"),
            })
        })
        .collect()
}

/// Where kept cars park (x y z heading), set with "Park kept cars here".
fn parking_file() -> PathBuf {
    crate::data_dir().join("kept-parking.txt")
}

fn load_parking() -> Option<(Vec3, f32)> {
    let text = std::fs::read_to_string(parking_file()).ok()?;
    let v: Vec<f32> = text.split_whitespace().filter_map(|w| w.parse().ok()).collect();
    (v.len() >= 4).then(|| (Vec3 { x: v[0], y: v[1], z: v[2], w: 0.0 }, v[3]))
}

/// One line of `kept-cars.tsv`: model, spot, heading, parts, and where it was last left; `stays`, and at the end the
/// plate you gave it (`plate=MY___CAR`).
fn parse(line: &str) -> Option<KeptCar> {
    let p: Vec<&str> = line.split('\t').collect();
    let model = u64::from_str_radix(p.first()?.trim_start_matches("0x"), 16).ok()?;
    let n = |i: usize| p.get(i).and_then(|v| v.trim().parse::<f32>().ok());
    let parts =
        p.get(5).map(|v| v.split(',').filter_map(|h| u32::from_str_radix(h.trim(), 16).ok()).collect()).unwrap_or_default();
    let last = match (n(6), n(7), n(8), n(9)) {
        (Some(x), Some(y), Some(z), Some(h)) => Some((Vec3 { x, y, z, w: 0.0 }, h)),
        _ => None,
    };
    Some(KeptCar {
        model,
        at: Vec3 { x: n(1)?, y: n(2)?, z: n(3)?, w: 0.0 },
        heading: n(4)?,
        car: None,
        seen: false,
        parts,
        last,
        ridden: false,
        stays: p.get(10).is_some_and(|w| w.trim() == "stays"),
        plate: p.iter().skip(11).find_map(|w| plates::read(w.trim().strip_prefix("plate=")?)),
    })
}

fn line(c: &KeptCar) -> String {
    let parts: Vec<String> = c.parts.iter().map(|k| format!("{k:08x}")).collect();
    let last = c.last.map(|(p, h)| format!("\t{:.2}\t{:.2}\t{:.2}\t{:.3}", p.x, p.y, p.z, h));
    let last = last.unwrap_or_else(|| if c.stays || c.plate.is_some() { "\t\t\t\t".into() } else { String::new() });
    let stays = if c.stays { "\tstays" } else if c.plate.is_some() { "\t" } else { "" };
    let plate = c.plate.map(|p| format!("\tplate={}", plates::written(p))).unwrap_or_default();
    format!("0x{:016X}\t{:.2}\t{:.2}\t{:.2}\t{:.2}\t{}{last}{stays}{plate}", c.model, c.at.x, c.at.y, c.at.z, c.heading, parts.join(","))
}

fn load() -> Vec<KeptCar> {
    let Ok(text) = std::fs::read_to_string(file()) else { return Vec::new() };
    text.lines().filter_map(parse).take(MOST).collect()
}

fn save(cars: &[KeptCar]) {
    let path = file();
    let _ = std::fs::create_dir_all(path.parent().unwrap_or(&path));
    let Ok(mut out) = std::fs::File::create(&path) else {
        tracing::warn!(path = %path.display(), "mod menu: kept cars: cannot write");
        return;
    };
    for c in cars {
        let _ = writeln!(out, "{}", line(c));
    }
}

fn distance(a: Vec3, b: Vec3) -> f32 {
    ((a.x - b.x).powi(2) + (a.y - b.y).powi(2) + (a.z - b.z).powi(2)).sqrt()
}

/// Which of `slots` kept car `i` parks on: the one it was set on (each slot has one owner, the kept car nearest to it),
/// else a free one, handed out in order to the cars without one (not to those that stay where they are). `taken`:
/// whether another vehicle stands there.
fn slot_of(cars: &[KeptCar], slots: &[Slot], i: usize, taken: impl Fn(&Slot) -> bool) -> Option<usize> {
    let bikes: Vec<bool> = cars.iter().map(|k| is_bike(k.model)).collect();
    let owners = owners(cars, slots);
    if let Some(n) = owners.iter().position(|o| *o == Some(i)) {
        return (!taken(&slots[n])).then_some(n);
    }
    if cars.get(i)?.stays {
        return None;
    }
    let owned: Vec<Vec3> = slots.iter().zip(&owners).filter(|(_, o)| o.is_some()).map(|(s, _)| s.at).collect();
    let nth = (0..i).filter(|&k| bikes[k] == bikes[i] && !cars[k].stays && !owners.contains(&Some(k))).count();
    (0..slots.len())
        .filter(|&n| slots[n].bike == bikes[i] && owners[n].is_none())
        .filter(|&n| owned.iter().all(|o| distance(*o, slots[n].at) > 2.0) && !taken(&slots[n]))
        .nth(nth)
}

/// The kept car each slot was set for, if any.
fn owners(cars: &[KeptCar], slots: &[Slot]) -> Vec<Option<usize>> {
    let of = |s: &Slot| {
        let near = |k: usize| distance(s.at, cars[k].at);
        (0..cars.len()).filter(|&k| is_bike(cars[k].model) == s.bike && near(k) < 2.0).min_by(|&a, &b| near(a).total_cmp(&near(b)))
    };
    slots.iter().map(of).collect()
}

/// Kept car `i` is to be made and somebody stands on its own slot: the nearest slot of that lot that is nobody's and
/// free (`busy`: something stands there), leaving those the other kept cars are given.
fn spare_slot(cars: &[KeptCar], slots: &[Slot], i: usize, busy: impl Fn(&Slot) -> bool) -> Option<usize> {
    let owners = owners(cars, slots);
    let own = slots[owners.iter().position(|o| *o == Some(i))?];
    let given: Vec<usize> = (0..cars.len()).filter_map(|k| slot_of(cars, slots, k, &busy)).collect();
    let far = |n: usize| distance(slots[n].at, own.at);
    (0..slots.len())
        .filter(|&n| slots[n].bike == own.bike && owners[n].is_none() && !given.contains(&n))
        .filter(|&n| (BLOCKED..SAME_LOT).contains(&far(n)) && !busy(&slots[n]))
        .min_by(|&a, &b| far(a).total_cmp(&far(b)))
}

/// Slots this near each other (m) are one lot.
const SAME_LOT: f32 = 60.0;

/// The slots after Set parking slots here, and the kept cars that keep the slot they had. `standing`: the vehicles
/// around you (`me`), each with its kept car if it is one; `had`: the slot each kept car had until now. The kept cars
/// standing here get their spots first, then the other vehicles' spots, nearest first, [`MOST`] in all. A kept car
/// that is not here keeps its slot, wherever that is, unless another kept car stands on it now (2026-12-29: a new lot
/// took every kept car along): then the slot that one left is a free slot of this lot.
fn new_slots(standing: &[(Option<usize>, Slot)], me: Vec3, had: &[Option<Slot>]) -> (Vec<Slot>, Vec<usize>) {
    let by_distance = |v: &mut Vec<Slot>| v.sort_by(|a, b| distance(a.at, me).total_cmp(&distance(b.at, me)));
    let clear = |of: &[Slot], at: Vec3| of.iter().all(|s| distance(s.at, at) > 2.0);
    let mut slots: Vec<Slot> = standing.iter().filter(|(k, _)| k.is_some()).map(|(_, s)| *s).collect();
    by_distance(&mut slots);
    let (stay, theirs): (Vec<usize>, Vec<Slot>) = had
        .iter()
        .enumerate()
        .filter(|(i, _)| standing.iter().all(|(k, _)| *k != Some(*i)))
        .filter_map(|(i, s)| s.filter(|s| clear(&slots, s.at)).map(|s| (i, s)))
        .unzip();
    for (i, lost) in had.iter().enumerate().filter_map(|(i, s)| s.map(|s| (i, s))) {
        if stay.contains(&i) || standing.iter().any(|(k, _)| *k == Some(i)) {
            continue;
        }
        let left = standing.iter().filter_map(|(k, _)| k.and_then(|k| had.get(k).copied().flatten()));
        let left = left.filter(|s| s.bike == lost.bike && distance(s.at, me) < SAME_LOT && clear(&slots, s.at) && clear(&theirs, s.at));
        if let Some(s) = left.min_by(|a, b| distance(a.at, lost.at).total_cmp(&distance(b.at, lost.at))) {
            slots.push(s);
        }
    }
    let street = standing.iter().filter(|(k, s)| k.is_none() && clear(&theirs, s.at) && clear(&slots, s.at));
    let mut street: Vec<Slot> = street.map(|(_, s)| *s).collect();
    by_distance(&mut street);
    slots.extend(street);
    slots.truncate(MOST);
    slots.extend(theirs);
    (slots, stay)
}

/// A parking spot to show on the ground.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(super) struct Spot {
    pub(super) at: Vec3,
    pub(super) heading: f32,
    pub(super) bike: bool,
    /// The kept car that parks here (as numbered in MY CARS) and its model; 0: free.
    pub(super) number: usize,
    pub(super) model: Option<u64>,
}

fn spots(cars: &[KeptCar], slots: &[Slot], me: Vec3, radius: f32) -> Vec<Spot> {
    let parks: Vec<Option<usize>> = (0..cars.len()).map(|i| slot_of(cars, slots, i, |_| false)).collect();
    let mut all: Vec<Spot> = slots
        .iter()
        .enumerate()
        .map(|(n, s)| {
            let owner = parks.iter().position(|p| *p == Some(n));
            Spot { at: s.at, heading: s.heading, bike: s.bike, number: owner.map_or(0, |i| i + 1), model: owner.map(|i| cars[i].model) }
        })
        .collect();
    for (i, k) in cars.iter().enumerate().filter(|(i, _)| parks[*i].is_none()) {
        // As `Kept::slot`: where you last left it, else where it was kept.
        let own = (k.at.x != 0.0 || k.at.y != 0.0).then_some((k.at, k.heading));
        if let Some((at, heading)) = k.last.or(own) {
            all.push(Spot { at, heading, bike: is_bike(k.model), number: i + 1, model: Some(k.model) });
        }
    }
    all.retain(|s| distance(s.at, me) < radius);
    all
}

/// The free slot a vehicle left at `at` is parked on, as the bays on the ground show it: the nearest spot is a slot no kept
/// car parks on. `own`: the vehicle is this kept car; then also the slot it is only given at the next load (its number is on
/// it), which is its own from now on.
fn free_slot(cars: &[KeptCar], slots: &[Slot], own: Option<usize>, at: Vec3) -> Option<usize> {
    let mut cars = cars.to_vec();
    if let Some(i) = own {
        // Where it was left last is where it stands: not a spot in the way.
        cars[i].last = None;
    }
    let flat = |s: &Spot| (s.at.x - at.x).hypot(s.at.y - at.y);
    let near = spots(&cars, slots, at, 8.0).into_iter().filter(|s| (s.at.z - at.z).abs() < 2.0 && flat(s) < ON_SPOT);
    let spot = near.min_by(|a, b| flat(a).total_cmp(&flat(b)))?;
    let given = own.is_some_and(|i| spot.number == i + 1 && distance(cars[i].at, spot.at) >= 2.0);
    if spot.number != 0 && !given {
        return None;
    }
    slots.iter().position(|s| distance(s.at, spot.at) < 0.01)
}

/// Slot `n` is where a vehicle stands now (`at`, `heading`): it comes back as it was parked. Too near another slot, the
/// slot stays where it was. The other kept cars keep the slot they park on: one with no slot of its own was given the
/// first free one, which may be another one now. `own`: the vehicle, when it is a kept car already. The slot's place.
fn park_on(cars: &mut [KeptCar], slots: &mut [Slot], n: usize, own: Option<usize>, at: Vec3, heading: f32, bike: bool) -> Vec3 {
    let had: Vec<Option<Slot>> = (0..cars.len()).map(|i| slot_of(cars, slots, i, |_| false).map(|n| slots[n])).collect();
    for (i, s) in had.iter().enumerate().filter(|(i, _)| Some(*i) != own) {
        if let Some(s) = s.filter(|s| distance(s.at, cars[i].at) >= 2.0) {
            (cars[i].at, cars[i].heading) = (s.at, s.heading);
        }
    }
    let clear = slots.iter().enumerate().all(|(k, s)| k == n || distance(s.at, at) > 2.0);
    slots[n] = Slot { at: if clear { at } else { slots[n].at }, heading, bike };
    slots[n].at
}

fn save_slots(slots: &[Slot]) -> std::io::Result<()> {
    let path = slots_file();
    let _ = std::fs::create_dir_all(path.parent().unwrap_or(&path));
    let text: String = slots
        .iter()
        .map(|s| format!("{:.2} {:.2} {:.2} {:.3} {}\n", s.at.x, s.at.y, s.at.z, s.heading, if s.bike { "bike" } else { "car" }))
        .collect();
    std::fs::write(&path, text)
}

/// `placed` (kept cars) were just saved where they stand. Another kept car whose spot that is parks elsewhere from now on:
/// on the nearest free slot of that lot, else beside it. Two on one spot came back inside each other, and two of one model
/// shared one trunk.
fn make_room(cars: &mut [KeptCar], placed: &[usize], slots: &[Slot]) {
    for i in (0..cars.len()).filter(|i| !placed.contains(i)) {
        let (was, heading) = (cars[i].at, cars[i].heading);
        if placed.iter().all(|&p| distance(cars[p].at, was) > 2.0) {
            continue;
        }
        let others: Vec<Vec3> = cars.iter().enumerate().filter(|(k, _)| *k != i).map(|(_, c)| c.at).collect();
        let free = |at: Vec3| others.iter().all(|o| distance(*o, at) > 2.0);
        let bike = is_bike(cars[i].model);
        let slot = slots
            .iter()
            .filter(|s| s.bike == bike && distance(s.at, was) < SAME_LOT && free(s.at))
            .min_by(|a, b| distance(a.at, was).total_cmp(&distance(b.at, was)));
        let k = &mut cars[i];
        if let Some(s) = slot {
            (k.at, k.heading) = (s.at, s.heading);
            continue;
        }
        let side = heading + std::f32::consts::FRAC_PI_2;
        let beside = |n: usize| Vec3 { x: was.x - side.sin() * 4.0 * n as f32, y: was.y + side.cos() * 4.0 * n as f32, ..was };
        // It has no slot: not one of another lot either.
        (k.at, k.stays) = ((1..=MOST).map(beside).find(|p| free(*p)).unwrap_or(was), true);
    }
}

impl Kept {
    fn cars(&mut self) -> &mut Vec<KeptCar> {
        self.cars.get_or_insert_with(load)
    }

    /// The kept cars as the file has them (read when the mods start).
    pub(super) fn from_file() -> Kept {
        Kept { cars: Some(load()), slots: Some(load_slots()), ..Kept::default() }
    }


    /// Keeps the car you are in: a new entry, or the same car's spot brought up to date.
    pub(super) fn keep(&mut self, car: Guid) -> Result<String, String> {
        let count = self.keep_at(car, None)?;
        // It stays where it stands now, also with you beside it: put on a free slot at once it was gone from under your eyes.
        if let Some(i) = self.cars().iter().position(|c| c.car == Some(car)).filter(|i| !self.parked.contains(i)) {
            self.parked.push(i);
        }
        // (Nor is it a stranger's car on its own spot, as it was until now.)
        if let Some((at, _)) = place_of(car) {
            self.strangers.retain(|s| distance(s.at, at) > ON_SPOT + 0.5);
        }
        Ok(format!("Kept: it comes back right here every time you load in ({count} kept)"))
    }

    /// Nobody drives now (a loading screen, the end of the game): what you left before is not looked at any more.
    pub(super) fn not_driving(&mut self) {
        (self.ride, self.left, self.driven) = (None, None, None);
    }

    /// One frame: a car you drove onto a free spot and left there is kept, on that spot. A kept car moves to it, any other car becomes a kept one. What to tell, once.
    pub(super) fn parked_by_you(&mut self, me: Guid, now: Instant) -> Option<Result<String, String>> {
        if !natives::has(natives::GET_PED_IN_VEHICLE_SEAT) || self.slots.as_ref().is_none_or(Vec::is_empty) {
            return None;
        }
        let riding = super::vehicle_of(me);
        // Out of the car (or straight into another one).
        if let Some(r) = self.ride.filter(|r| Some(r.car) != riding) {
            self.ride = None;
            if r.moved {
                self.left = Some((r.car, now, None));
                self.driven = Some(r.car);
            }
        }
        if let Some(car) = riding {
            let moved = self.driven == Some(car);
            let r = self.ride.get_or_insert(Ride { car, from: None, moved });
            let driver: Guid = native!(natives::GET_PED_IN_VEHICLE_SEAT, car, -1i32);
            if !r.moved
                && driver == me
                && let Some((at, _)) = place_of(car)
            {
                r.moved = distance(*r.from.get_or_insert(at), at) > DRIVEN;
            }
        }
        let (car, since, still) = self.left?;
        if riding == Some(car) || !exists(car) || now - since > ROLLING {
            self.left = None;
            return None;
        }
        let speed: f32 = native!(natives::GET_ENTITY_SPEED, car);
        if speed > 0.2 {
            self.left = Some((car, since, None));
            return None;
        }
        let from = still.unwrap_or(now);
        self.left = Some((car, since, Some(from)));
        if now - from < STILL {
            return None;
        }
        self.left = None;
        let wreck = natives::has(natives::IS_ENTITY_DEAD) && {
            let dead: bool = native!(natives::IS_ENTITY_DEAD, car);
            dead
        };
        let (at, _) = place_of(car).filter(|_| !wreck)?;
        let own = self.cars().iter().position(|c| c.car == Some(car));
        let slots = self.slots.clone().unwrap_or_default();
        let n = free_slot(self.cars(), &slots, own, at)?;
        let kept = self.keep_at(car, Some(n));
        if kept.is_ok() {
            self.driven = None;
        }
        tracing::info!(slot = n, own = ?own, x = at.x, y = at.y, ?kept, "mod menu: parked by you on a free spot");
        Some(kept.map(|count| match own {
            Some(_) => "Saved: this is its parking spot now".into(),
            None => format!("Saved: it comes back on this spot ({count} kept)"),
        }))
    }

    /// Keeps `car` where it stands, or as parked on slot `onto`. How many cars are kept.
    fn keep_at(&mut self, car: Guid, onto: Option<usize>) -> Result<usize, String> {
        // A registered car belongs to the game's garage, which moves it itself: keeping it too would make the two
        // fight over it. The game's register sets bool tag 97028177 on it (2026-12-17, Futo, Blazer, Akane).
        if natives::has(natives::DECOR_GET_BOOL) {
            let registered: bool = native!(natives::DECOR_GET_BOOL, car, 97_028_177i32);
            if registered {
                return Err("This car is registered: the game keeps it in its garage".into());
            }
        }
        let model: u64 = native!(natives::GET_ENTITY_MODEL, car);
        let (mut at, heading) = place_of(car).ok_or("Could not read where the car is")?;
        let parts = requests::parts(car).unwrap_or_default();
        let keys = self.trunk_keys();
        let mut slots = self.slots.clone().unwrap_or_default();
        let cars = self.cars();
        let own = cars.iter().position(|c| c.car == Some(car));
        if own.is_none() && cars.len() >= MOST {
            return Err(format!("You keep {MOST} cars already: forget one first"));
        }
        if let Some(n) = onto.filter(|n| *n < slots.len()) {
            at = park_on(cars, &mut slots, n, own, at, heading, is_bike(model));
        }
        if let Some(i) = own {
            let c = &mut cars[i];
            (c.at, c.heading, c.stays) = (at, heading, false);
            // Parked, not asked for: its parts are followed as you drive it, one look that fails must not lose them.
            if onto.is_none() {
                c.parts = parts;
            }
        } else {
            let ridden = onto.is_some();
            cars.push(KeptCar { model, at, heading, car: Some(car), seen: true, parts, last: None, ridden, stays: false, plate: None });
        }
        let count = cars.len();
        let placed = cars.iter().position(|c| c.car == Some(car));
        make_room(cars, placed.as_slice(), &slots);
        save(cars);
        if onto.is_some() {
            if let Err(e) = save_slots(&slots) {
                tracing::warn!(%e, "mod menu: parking slots: cannot write");
            }
            self.slots = Some(slots);
            // It stands where it belongs: not set down again, and not a stranger's car on its own spot.
            self.strangers.retain(|s| distance(s.at, at) > ON_SPOT + 0.5);
            self.parked.extend(placed.filter(|i| !self.parked.contains(i)));
        }
        self.trunks_follow(keys);
        self.others.retain(|o| *o != car);
        // Known by its unique id from now on (after a mod reload it is found by that, not by its model).
        if let Some(i) = self.cars().iter().position(|c| c.car == Some(car)) {
            self.remember_id(i, car);
        }
        make_yours(car);
        Ok(count)
    }

    /// Makes the spots of the cars and bikes within `radius` of `me` the kept cars' parking slots (found with the
    /// game's vehicle pool; one well above you, on a roof, is left out). Only the kept cars standing here move to them:
    /// the others keep the slots they had ([`new_slots`]). The other vehicles are not kept, their spots are free slots.
    pub(super) fn slots_from_around(&mut self, me: Guid, radius: f32) -> Result<String, String> {
        let (at, _) = place_of(me).ok_or("Could not read where you are")?;
        // Every vehicle within `radius` of you, from the game's vehicle pool (the closest-vehicle lookup this used
        // found nothing, so no slots were ever saved: 2026-12-08). Not one parked on a roof (3 m above you or more).
        let found: Vec<(Guid, u32)> = super::seen::pool_vehicles_with_ids()
            .into_iter()
            .filter(|(_, vat, _, _)| distance(*vat, at) <= radius && vat.z < at.z + 3.0)
            .filter_map(|(_, _, object, id)| requests::guid_of(object).map(|g| (g, id)))
            .collect();
        tracing::info!(found = found.len(), "mod menu: parking slots: vehicles around you");
        // Until now: each kept car's slot, where it is looked for, and what its trunk is saved under.
        let old: Vec<Slot> = self.slots.clone().unwrap_or_default();
        let cars = self.cars().clone();
        let had: Vec<Option<Slot>> = (0..cars.len()).map(|i| slot_of(&cars, &old, i, |_| false).map(|n| old[n])).collect();
        let places: Vec<Option<(Vec3, f32)>> = (0..cars.len())
            .map(|i| {
                let asked = self.summon.is_some_and(|(s, _, _)| s == i);
                self.slot(i).filter(|_| !asked).map(|(p, _)| (p, self.search_range(i)))
            })
            .collect();
        let keys = self.trunk_keys();
        // Every kept car standing here: where it stands is its spot from now on (the one button saves them all).
        let mut standing: Vec<(Option<usize>, Slot)> = Vec::new();
        for (v, id) in &found {
            let model: u64 = native!(natives::GET_ENTITY_MODEL, *v);
            let Some((p, h)) = place_of(*v) else { continue };
            // The kept car itself; else (it is not out) one standing where it parks that is proven to be it, each kept
            // car taken once. Matching by model (2026-12-20) tied a second car of a kept model to the kept one, so it
            // could never be kept itself.
            let own = self.cars().iter().position(|c| c.car == Some(*v));
            let kept = own.or_else(|| {
                (0..self.cars().len()).filter(|_| !self.others.contains(v)).collect::<Vec<_>>().into_iter().find(|&i| {
                    let k = &self.cars()[i];
                    let missing = k.model == model && k.car.is_none_or(|c| !exists(c));
                    missing
                        && !self.parked.contains(&i)
                        && places[i].is_some_and(|(at, range)| distance(at, p) < range)
                        && self.proof(i, *id, p, *v).is_some()
                })
            });
            let cars = self.cars();
            let kept = kept.filter(|&i| own.is_some() || !found.iter().any(|(w, _)| cars[i].car == Some(*w)));
            if let Some(i) = kept {
                let k = &mut self.cars()[i];
                (k.at, k.heading, k.car, k.stays) = (p, h, Some(*v), false);
                self.parked.push(i);
                self.remember_id(i, *v);
            }
            standing.push((kept, Slot { at: p, heading: h, bike: is_bike(model) }));
        }
        if standing.is_empty() {
            return Err("No vehicles around you to take the spots of".into());
        }
        let set = standing.iter().filter(|(k, _)| k.is_some()).count();
        let (slots, stay) = new_slots(&standing, at, &had);
        // Another lot than the one before: the kept cars with no slot of their own don't come to it either.
        let elsewhere = !old.is_empty() && old.iter().all(|s| distance(s.at, at) > SAME_LOT);
        for (i, k) in self.cars().iter_mut().enumerate() {
            if standing.iter().any(|(s, _)| *s == Some(i)) {
                continue;
            }
            match had[i].filter(|_| stay.contains(&i)) {
                Some(s) => (k.at, k.heading) = (s.at, s.heading),
                None => k.stays |= elsewhere,
            }
        }
        let placed: Vec<usize> = standing.iter().filter_map(|(k, _)| *k).collect();
        make_room(self.cars(), &placed, &slots);
        save_slots(&slots).map_err(|_| "Could not save the slots".to_owned())?;
        let cars = self.cars().clone();
        save(&cars);
        self.trunks_follow(keys);
        let away = cars.len() - set;
        let here = slots.len() - stay.len();
        let bikes = slots[..here].iter().filter(|s| s.bike).count();
        tracing::info!(set, stay = ?stay, away, here, elsewhere, x = at.x, y = at.y, "mod menu: parking slots saved");
        self.slots = Some(slots);
        let staying = if elsewhere { away } else { stay.len() };
        if staying > 0 {
            let words = if staying == 1 { "1 stays where it parks".into() } else { format!("{staying} stay where they park") };
            return Ok(format!("Spots saved: {set} kept here, {words}"));
        }
        Ok(format!("Spots saved: {set} kept cars on their spots, {} car and {bikes} bike slots", here - bikes))
    }

    /// What each kept car's trunk is saved under (model and kept spot).
    fn trunk_keys(&mut self) -> Vec<String> {
        self.trunk_cars().into_iter().map(|(key, _)| key).collect()
    }

    /// Kept spots changed since `before` ([`Kept::trunk_keys`]): the trunks saved under them go along.
    fn trunks_follow(&mut self, before: Vec<String>) {
        let now = self.trunk_keys();
        self.moved.extend(before.into_iter().zip(now).filter(|(a, b)| a != b));
    }

    /// The trunks to save under another name: (was, now), each told once.
    pub(super) fn moved_trunks(&mut self) -> Vec<(String, String)> {
        std::mem::take(&mut self.moved)
    }

    /// Forgets the car you are in (by its handle this run, or the kept car of its model nearest to it).
    /// The kept cars that are out and have a plate of yours.
    pub(super) fn plates(&mut self) -> Vec<(Guid, plates::Text)> {
        self.cars().iter().filter_map(|c| Some((c.car?, c.plate?))).collect()
    }

    pub(super) fn plate_of(&mut self, car: Guid) -> Option<plates::Text> {
        self.cars().iter().find(|c| c.car == Some(car))?.plate
    }

    /// Saves `plate` with the kept car `car` is (its spot stays as it is); whether it is one.
    pub(super) fn set_plate(&mut self, car: Guid, plate: Option<plates::Text>) -> bool {
        let Some(c) = self.cars().iter_mut().find(|c| c.car == Some(car)) else { return false };
        if c.plate != plate {
            c.plate = plate;
            save(self.cars());
        }
        true
    }

    /// `part` was taken off kept car `car`: it is not put back.
    pub(super) fn without_part(&mut self, car: Guid, part: u32) {
        if let Some(c) = self.cars().iter_mut().find(|c| c.car == Some(car) && c.parts.contains(&part)) {
            c.parts.retain(|p| *p != part);
            save(self.cars());
        }
    }

    pub(super) fn forget(&mut self, car: Guid) -> Result<String, String> {
        let model: u64 = native!(natives::GET_ENTITY_MODEL, car);
        let own = self.cars().iter().position(|c| c.car == Some(car));
        // Not out as far as we know: only when it is proven to be this one, never another car of its model near its spot.
        let at = own.or_else(|| {
            let (id, here) = (id_of(car)?, place_of(car)?.0);
            let missing = |k: &KeptCar| k.model == model && k.car.is_none_or(|c| !exists(c)) && distance(k.at, here) < 15.0;
            let all: Vec<usize> = self.cars().iter().enumerate().filter(|(_, k)| missing(k)).map(|(i, _)| i).collect();
            all.into_iter().find(|&i| self.proof(i, id, here, car).is_some())
        });
        let at = at.ok_or("This car is not one you keep")?;
        self.cars().remove(at);
        // Getting out of it now does not keep it again: only driving it onto a free spot.
        self.not_driving();
        let cars = self.cars();
        save(cars);
        // The lists that go by place in the list follow (a later car would answer to the wrong id).
        self.parked = self.parked.iter().filter_map(|i| moved_up(*i, at)).collect();
        let live = self.live_ids();
        *live = live.iter().filter_map(|(i, id)| moved_up(*i, at).map(|i| (i, *id))).collect();
        self.save_live();
        self.asked = std::mem::take(&mut self.asked).into_iter().filter_map(|a| moved_up(a.at, at).map(|i| Asked { at: i, ..a })).collect();
        self.doubt.clear();
        self.refused.clear();
        self.later.clear();
        self.stood = std::mem::take(&mut self.stood).into_iter().filter_map(|s| moved_up(s.at, at).map(|i| Stood { at: i, ..s })).collect();
        self.arrived = self.arrived.take().map(|a| a.into_iter().filter_map(|(i, t)| moved_up(i, at).map(|i| (i, t))).collect());
        self.summon = None;
        self.failed.clear();
        self.coming = None;
        Ok("Forgotten: it won't come back".into())
    }


    /// Every kept car, where it is and in what state (`riding`: the car you are in).
    pub(super) fn views(&mut self, riding: Option<Guid>) -> Vec<CarView> {
        let n = self.cars().len();
        (0..n)
            .map(|i| {
                let k = self.cars()[i].clone();
                let live = k.car.filter(|c| exists(*c));
                let home = self.set_spot(i).or_else(|| self.slot(i)).map(|(p, _)| p);
                let at = live.and_then(|c| place_of(c).map(|(p, _)| p)).or(home);
                let state = match live {
                    Some(c) if Some(c) == riding => Where::Here,
                    Some(_) if at.zip(home).is_some_and(|(p, h)| distance(p, h) < 8.0) => Where::Parked,
                    Some(_) => Where::Out,
                    None => Where::Away,
                };
                CarView { model: k.model, slot: i + 1, state, at, car: live }
            })
            .collect()
    }

    /// Where kept car `i` goes when it is brought to you: 5 m to your right, or the nearest place around you with no other
    /// vehicle on it when one stands there.
    fn beside(&mut self, i: usize, at: Vec3, heading: f32) -> Vec3 {
        let (s, c) = heading.sin_cos();
        let place = |right: f32, front: f32| Vec3 { x: at.x + c * right - s * front, y: at.y + s * right + c * front, z: at.z + 0.5, w: 0.0 };
        let size = size_of(self.cars()[i].model);
        let own = self.cars()[i].car.and_then(id_of);
        let all: Vec<Print> = super::seen::pool_vehicles_and_sizes().iter().filter(|v| Some(v.id) != own && distance(v.at, at) < 40.0).filter_map(print_of).collect();
        let clear = |p: &Vec3| {
            let mine = Print::new(*p, heading, &size);
            !all.iter().any(|o| mine.hits(o, ASIDE))
        };
        let first = place(5.0, 0.0);
        if clear(&first) {
            return first;
        }
        let around = [(-5.0, 0.0), (0.0, 7.0), (0.0, -7.0), (5.0, 7.0), (-5.0, 7.0), (5.0, -7.0), (-5.0, -7.0), (8.5, 0.0), (-8.5, 0.0), (0.0, 13.0), (0.0, -13.0)];
        let free: Vec<Vec3> = around.iter().map(|&(r, f)| place(r, f)).filter(|p| clear(p)).collect();
        let to = free.into_iter().find(|p| room(Vec3 { z: at.z, ..*p }, heading)).unwrap_or(first);
        tracing::info!(at = i, x = to.x, y = to.y, "mod menu: kept car: a car stands to your right: brought to another side");
        to
    }

    /// Kept car `i` beside you (`at`, `heading`: 5 m to your right): the one out is moved, else it is made there.
    /// Its parking spot stays as it is.
    pub(super) fn bring_here(&mut self, i: usize, at: Vec3, heading: f32) -> Result<String, String> {
        if i >= self.cars().len() {
            return Err("No such kept car".into());
        }
        let spot = self.beside(i, at, heading);
        if let Some(car) = self.cars()[i].car.filter(|c| exists(*c)) {
            // (It stands where you want it now: no longer sent back to its spot.)
            self.stood.retain(|s| s.at != i);
            super::put(car, spot, heading);
            let _placed: bool = native!(natives::PLACE_ENTITY_ON_GROUND_PROPERLY, car, false);
            let () = native!(natives::ACTIVATE_PHYSICS, car);
            if !self.parked.contains(&i) {
                self.parked.push(i);
            }
            tracing::info!(at = i, "mod menu: kept car: brought beside you");
            return Ok("It's here".into());
        }
        if self.coming.is_some() {
            return Err("Wait: a car is on its way".into());
        }
        self.summon = Some((i, spot, heading));
        self.failed.retain(|&f| f != i);
        Ok("Bringing it: a moment".into())
    }

    /// The parking spots nearer to `me` than `radius`, for the menu to show on the ground: every saved slot with the kept
    /// car that parks on it when you load in, and the kept cars that park on no slot.
    pub(super) fn spots(&self, me: Vec3, radius: f32) -> Vec<Spot> {
        let (Some(cars), Some(slots)) = (self.cars.as_ref(), self.slots.as_ref()) else { return Vec::new() };
        spots(cars, slots, me, radius)
    }

    /// How many parking slots are saved.
    pub(super) fn slot_count(&self) -> usize {
        self.slots.as_ref().map_or(0, Vec::len)
    }

    /// Every kept car: a stable key (model and kept spot) and its car in the world, if out. For the trunks.
    pub(super) fn trunk_cars(&mut self) -> Vec<(String, Option<Guid>)> {
        self.cars().iter().map(|k| (format!("{:016x}@{:.0},{:.0}", k.model, k.at.x, k.at.y), k.car)).collect()
    }

    /// The cars that are yours: the kept ones that are out, the one you sit in (`riding`), and the one you drove last (left on a
    /// free spot it is kept a moment later).
    pub(super) fn yours(&self, riding: Option<Guid>) -> Vec<Guid> {
        let mut all: Vec<Guid> = self.cars.iter().flatten().filter_map(|c| c.car).collect();
        for car in riding.into_iter().chain(self.driven) {
            if !all.contains(&car) {
                all.push(car);
            }
        }
        all
    }

    pub(super) fn out(&mut self) -> Vec<Guid> {
        self.cars().iter().filter_map(|c| c.car).collect()
    }

    /// One frame: brings the missing cars, one at a time, and follows the spots of those out.
    pub(super) fn tick(&mut self, me: Guid, now: Instant) {
        if self.cars().is_empty() {
            return;
        }
        let first = *self.first_seen.get_or_insert(now);
        self.look_for_strangers(now);
        if now - first < SETTLE {
            return;
        }
        if self.home.is_none() {
            // The game's own spot first: where it parked your last car, if it did (near you).
            let last: Guid = if natives::has(natives::GET_PLAYERS_LAST_VEHICLE) {
                native!(natives::GET_PLAYERS_LAST_VEHICLE)
            } else {
                Guid::default()
            };
            let mine = place_of(me);
            let game_spot = last.some().and_then(place_of).filter(|(at, _)| mine.is_none_or(|(m, _)| distance(*at, m) < 150.0));
            self.beside = game_spot.is_some();
            self.home = game_spot.or_else(load_parking).or(mine);
            tracing::info!(game_spot = self.beside, "mod menu: kept cars: where they park this run");
        }
        self.ride(me);
        self.adopt_parked(me, now);
        self.look_after_parts(me, now);
        self.follow_parts(me, now);
        let mine = place_of(me).map(|(at, _)| at);
        self.bring(now, mine);
    }

    /// Every 1.5 s: the vehicles that are no kept car standing in the same place as before.
    fn look_for_strangers(&mut self, now: Instant) {
        if self.next_look.is_some_and(|t| now < t) {
            return;
        }
        self.next_look = Some(now + Duration::from_millis(1500));
        let mut spots: Vec<Vec3> = self.slots.iter().flatten().map(|s| s.at).collect();
        spots.extend(self.cars().iter().flat_map(|c| [Some(c.at), c.last.map(|(l, _)| l)]).flatten());
        let (mut still, mut here) = (Vec::new(), Vec::new());
        for v in super::seen::pool_vehicles_and_sizes() {
            if spots.iter().all(|s| distance(*s, v.at) > 60.0) {
                continue;
            }
            here.push((v.id, v.at));
            if !self.last_look.iter().any(|(id, at)| *id == v.id && distance(*at, v.at) < 0.2) {
                continue;
            }
            let whose = self.whose(v.model, v.at, v.object, v.id, now);
            if whose != Whose::Kept
                && let Some(print) = print_of(&v)
            {
                still.push(Stand { at: v.at, print, model: v.model, maybe: whose == Whose::Maybe });
            }
        }
        self.strangers = still;
        self.last_look = here;
    }

    /// Whether a vehicle in the pool is a kept car, or may be one: out already, remembered by its id, on its way; or the
    /// game's copy of one that is missing.
    fn whose(&mut self, model: u64, at: Vec3, object: usize, id: u32, now: Instant) -> Whose {
        let of_it: Vec<usize> = (0..self.cars().len()).filter(|&i| self.cars()[i].model == model).collect();
        if of_it.is_empty() {
            return Whose::Other;
        }
        if self.live_ids().iter().any(|(i, k)| *k == id && of_it.contains(i)) || self.asked.iter().any(|a| of_it.contains(&a.at) && a.is_it(id, at, now)) {
            return Whose::Kept;
        }
        let Some(car) = requests::guid_of(object) else { return Whose::Other };
        let cars = self.cars();
        if cars.iter().any(|c| c.car == Some(car)) {
            return Whose::Kept;
        }
        let missing: Vec<usize> = of_it.into_iter().filter(|&i| cars[i].car.is_none_or(|c| !exists(c))).collect();
        let maybe = !missing.is_empty() && (owned(car) || missing.into_iter().any(|i| self.as_left(i, at, car)));
        if maybe { Whose::Maybe } else { Whose::Other }
    }

    /// Whether `car`, at `place`, stands where kept car `at` was left, with the parts saved for it.
    fn as_left(&mut self, at: usize, place: Vec3, car: Guid) -> bool {
        let Some(k) = self.cars().get(at) else { return false };
        let there = distance(k.at, place) < AS_LEFT || k.last.is_some_and(|(l, _)| distance(l, place) < AS_LEFT);
        there && requests::parts(car).is_some_and(|on| wears(&k.parts, &on))
    }

    /// Why the vehicle `car` (its unique id, its place) of kept car `at`'s model is that kept car, if it is.
    fn proof(&mut self, at: usize, id: u32, place: Vec3, car: Guid) -> Option<Proof> {
        let model = self.cars().get(at)?.model;
        // Remembered: for this one, or for another kept car of the same model.
        if let Some((i, _)) = self.live_ids().iter().find(|(_, k)| *k == id).copied()
            && self.cars().get(i).is_some_and(|k| k.model == model)
        {
            return (i == at).then_some(Proof::Id);
        }
        let now = Instant::now();
        if self.asked.iter().any(|a| a.at == at && a.is_it(id, place, now)) {
            return Some(Proof::Made);
        }
        if owned(car) {
            return Some(Proof::Owned);
        }
        self.as_left(at, place, car).then_some(Proof::Parts)
    }

    /// The vehicle within `range` of `spot` that is proven to be kept car `at` (only one we `made`, if asked so), the
    /// nearest first. Others of its model there are left alone; the log tells why, once each.
    fn proven(&mut self, at: usize, spot: Vec3, range: f32, made: bool) -> Option<(Guid, Proof)> {
        let model = self.cars().get(at)?.model;
        let not = self.not_these();
        let mut near: Vec<(f32, u32, Vec3, Guid)> = super::seen::pool_vehicles_with_ids()
            .into_iter()
            .filter(|(m, p, _, _)| *m == model && distance(*p, spot) < range)
            .filter_map(|(_, p, object, id)| requests::guid_of(object).map(|g| (distance(p, spot), id, p, g)))
            .filter(|(_, _, _, g)| !not.contains(g))
            .collect();
        near.sort_by(|a, b| a.0.total_cmp(&b.0));
        for (metres, id, place, car) in near {
            match self.proof(at, id, place, car) {
                Some(Proof::Owned | Proof::Parts) if made => {}
                Some(proof) => return Some((car, proof)),
                None => self.left_alone(at, id, car, metres),
            }
        }
        None
    }

    fn left_alone(&mut self, at: usize, id: u32, car: Guid, metres: f32) {
        if self.refused.contains(&(at, id)) {
            return;
        }
        if self.refused.len() >= 64 {
            self.refused.clear();
        }
        self.refused.push((at, id));
        let (registered, owner) = owner_tags(car);
        let on = requests::parts(car).unwrap_or_default();
        let saved = &self.cars()[at].parts;
        let (parts, missing) = (saved.len(), saved.iter().filter(|p| !on.contains(p)).count());
        let last = natives::has(natives::GET_PLAYERS_LAST_VEHICLE) && {
            let last: Guid = native!(natives::GET_PLAYERS_LAST_VEHICLE);
            last == car
        };
        tracing::info!(at, id = format_args!("{id:#x}"), metres, registered, owner, parts, missing, last, "mod menu: kept car: another car of its model here, not proven to be it: left alone");
    }

    /// The vehicle (no kept car) that stands where kept car `i` would (`mine`): its model and place.
    fn stranger_on(&self, i: usize, mine: &Print, grow: f32) -> Option<(u64, Vec3)> {
        let model = self.cars.as_ref()?.get(i)?.model;
        self.strangers.iter().filter(|s| !(s.maybe && s.model == model)).find(|s| mine.hits(&s.print, grow)).map(|s| (s.model, s.at))
    }

    /// The same for the other kept cars that are out. `all`: those too that are not on their own spot yet.
    fn kept_on(&self, i: usize, mine: &Print, grow: f32, all: bool) -> Option<(usize, u64, Vec3)> {
        let others = self.cars.iter().flatten().enumerate().filter(|(k, _)| *k != i && (all || self.parked.contains(k)));
        others.filter_map(|(k, c)| c.car.filter(|v| exists(*v)).and_then(place_of).map(|(at, h)| (k, c.model, at, h))).find_map(|(k, model, at, h)| {
            mine.hits(&Print::new(at, h, &size_of(model)), grow).then_some((k, model, at))
        })
    }

    /// What kept car `i` covers when it stands at `at`.
    fn print(&self, i: usize, at: Vec3, heading: f32) -> Print {
        let model = self.cars.as_ref().and_then(|c| c.get(i)).map_or(0, |k| k.model);
        Print::new(at, heading, &size_of(model))
    }

    /// Whether anything at all, moving or not, is where kept car `i` is about to be made.
    fn in_the_way(&mut self, i: usize, mine: &Print, now: Instant) -> bool {
        let model = self.cars()[i].model;
        super::seen::pool_vehicles_and_sizes().into_iter().any(|v| {
            print_of(&v).is_some_and(|p| mine.hits(&p, TOUCH)) && !(v.model == model && self.whose(v.model, v.at, v.object, v.id, now) != Whose::Other)
        })
    }

    /// Kept car `at` was set down by us at `place`.
    fn stands(&mut self, at: usize, place: Vec3) {
        let now = Instant::now();
        let pushed = self.stood.iter().find(|s| s.at == at).map_or(0, |s| s.pushed);
        self.stood.retain(|s| s.at != at);
        self.stood.push(Stood { at, place, since: now, next: now, pushed, told: false });
    }

    /// The kept cars set down by us and not driven since: one that is inside another car (that came up there after it), or
    /// was pushed off its place by one, goes to a free place. The other car is never touched.
    fn out_of_others(&mut self, me: Guid, now: Instant) {
        let riding: Guid = native!(natives::GET_VEHICLE_PED_IS_IN, me, false);
        for mut s in std::mem::take(&mut self.stood) {
            let Some((car, false)) = self.cars().get(s.at).and_then(|k| k.car.map(|c| (c, k.ridden))) else { continue };
            if !exists(car) || car == riding {
                continue;
            }
            let Some((here, heading)) = place_of(car) else { continue };
            if now < s.next {
                self.stood.push(s);
                continue;
            }
            let mine = self.print(s.at, here, heading);
            // Of two kept cars in each other the later one goes.
            let kept = self.kept_on(s.at, &mine, INSIDE, true).filter(|(k, _, _)| *k < s.at).map(|(_, m, p)| (m, p));
            let inside = self.stranger_on(s.at, &mine, INSIDE).or(kept);
            let off = (here.x - s.place.x).hypot(here.y - s.place.y);
            // Thrown off by a car that came up on its place. (One you bumped stays where it is, the place is free then or yours.)
            let place = self.print(s.at, s.place, heading);
            let yours = riding.some().and_then(place_of).is_some_and(|(p, _)| distance(p, s.place) < 6.0);
            let came = !yours && (self.stranger_on(s.at, &place, INSIDE).is_some() || self.kept_on(s.at, &place, INSIDE, true).is_some());
            let pushed = came && now - s.since < PUSHED && off > PUSHED_OFF && s.pushed < PUSHED_TIMES;
            if inside.is_none() && !pushed {
                self.stood.push(s);
                continue;
            }
            s.next = now + Duration::from_secs(6);
            let model = inside.map_or(0, |(m, _)| m);
            let Some((spot, facing)) = self.slot_for(s.at, false) else {
                if !s.told {
                    s.told = true;
                    tracing::info!(at = s.at, inside = inside.is_some(), off, other = format_args!("{model:#018x}"), x = here.x, y = here.y, "mod menu: kept car: another car is in it and there is no free place");
                }
                self.stood.push(s);
                continue;
            };
            super::put(car, spot, facing);
            let placed: bool = native!(natives::PLACE_ENTITY_ON_GROUND_PROPERLY, car, false);
            let () = native!(natives::ACTIVATE_PHYSICS, car);
            upright(car);
            tracing::info!(at = s.at, inside = inside.is_some(), off, other = format_args!("{model:#018x}"), from_x = here.x, from_y = here.y, to_x = spot.x, to_y = spot.y, placed, "mod menu: kept car: another car is on its spot: moved to a free slot");
            if !self.parked.contains(&s.at) {
                self.parked.push(s.at);
            }
            (s.place, s.since, s.pushed) = (spot, now, s.pushed + 1);
            self.stood.push(s);
        }
    }

    /// Every 2 s: a missing kept car that stands near its spot after all ([`Proof`]): the copy of it the game brought from
    /// its own records, or one we asked for that came late. It gets the saved parts, so you never have to sit in it first.
    fn adopt_parked(&mut self, me: Guid, now: Instant) {
        if self.next_adopt.is_some_and(|t| now < t) {
            return;
        }
        self.next_adopt = Some(now + Duration::from_secs(2));
        // A kept car just made that tipped over while it settled (it came out on its roof, 2026-12-21): righted.
        self.settling.retain(|(_, t, _)| now - *t < Duration::from_secs(20));
        for (car, at, lit) in self.settling.iter_mut() {
            if !exists(*car) {
                continue;
            }
            upright(*car);
            // Its lights set up again from its parts once they are on (3 s): a car from our request sometimes had
            // none, no lights or blinkers (2026-12-21); the game's own rebuild fixed one live.
            if !*lit && now - *at > Duration::from_secs(3) {
                *lit = true;
                if let Some(n) = self.loose.iter().position(|c| c == car) {
                    self.loose.swap_remove(n);
                    let riding: Guid = native!(natives::GET_VEHICLE_PED_IS_IN, me, false);
                    if riding != *car {
                        let placed: bool = native!(natives::PLACE_ENTITY_ON_GROUND_PROPERLY, *car, false);
                        let () = native!(natives::ACTIVATE_PHYSICS, *car);
                        let z = place_of(*car).map_or(0.0, |(p, _)| p.z);
                        tracing::info!(placed, z, "mod menu: kept car: made beside its spot, set on the ground");
                    }
                }
                let done = requests::rebuild_lights(*car);
                tracing::info!(done, "mod menu: kept car: lights set up from its parts");
            }
        }
        let coming = self.coming.map(|c| c.at);
        // Cars out but not parked yet (you were far away when they were found): parked once you are near.
        // You away from every kept spot: the wait on arrival starts over.
        let away = place_of(me).is_none_or(|(p, _)| self.cars().iter().all(|k| distance(p, k.at) > 150.0));
        if away {
            self.near_since = None;
        }
        let parked = self.parked.clone();
        let waiting: Vec<(usize, Guid)> = self
            .cars()
            .iter()
            .enumerate()
            .filter(|(i, _)| !parked.contains(i))
            .filter_map(|(i, k)| k.car.filter(|c| exists(*c)).map(|c| (i, c)))
            .collect();
        for (i, car) in waiting {
            self.park(i, car);
        }
        self.out_of_others(me, now);
        let Some((mine, _)) = place_of(me) else { return };
        let missing: Vec<usize> = (0..self.cars().len())
            .filter(|&i| Some(i) != coming && self.cars()[i].car.is_none_or(|k| !exists(k)))
            .collect();
        if missing.is_empty() {
            return;
        }
        for at in missing {
            // Its own car first, by its unique id.
            if let Some(car) = self.by_id(at) {
                self.take(at, car);
                continue;
            }
            // Asked for beside you: it is being made there.
            if self.summon.is_some_and(|(s, _, _)| s == at) {
                continue;
            }
            // One we asked for and gave up on; else the game's own copy, standing still on (or by) this kept car's own
            // parking spot. Never another car of its model there, parked or passing.
            let late = self.asked.iter().find(|a| a.at == at).map(|a| a.spot).and_then(|spot| self.proven(at, spot, OWN_SPOT, true));
            let found = late.or_else(|| {
                let (home, _) = self.slot(at).filter(|(h, _)| distance(*h, mine) < ADOPT_RANGE)?;
                let range = self.search_range(at);
                self.proven(at, home, range, false)
            });
            let Some((car, proof)) = found else { continue };
            let speed: f32 = native!(natives::GET_ENTITY_SPEED, car);
            if speed > 0.5 {
                continue;
            }
            let parts = self.cars()[at].parts.clone();
            let fitted = if parts.is_empty() { 0 } else { requests::fit_parts(car, &parts) };
            make_yours(car);
            let k = &mut self.cars()[at];
            (k.car, k.seen) = (Some(car), true);
            self.failed.retain(|&i| i != at);
            self.asked.retain(|a| a.at != at);
            self.remember_id(at, car);
            self.no_stranger(car);
            self.look_after(at, car);
            // (One that came late may have come up inside a car that stands there by now.)
            if let Some((here, _)) = place_of(car) {
                self.stands(at, here);
            }
            self.park(at, car);
            tracing::info!(at, fitted, ?proof, "mod menu: kept car: it stands here already, it is the kept one now");
        }
    }

    /// The car you are in, when it is a missing kept car (it did not come at load, or its handle was lost): its parts
    /// are followed and saved from now on. Told by the vehicle itself, not its model: any other car of a kept model
    /// is somebody else's and stays as it is. Decided once, when you are first seen in it, so driving somebody
    /// else's car onto a kept spot does not make it the kept one.
    fn ride(&mut self, me: Guid) {
        let car: Guid = native!(natives::GET_VEHICLE_PED_IS_IN, me, false);
        let Some(car) = car.some() else { return };
        if self.others.contains(&car) || self.out().contains(&car) {
            return;
        }
        let model: u64 = native!(natives::GET_ENTITY_MODEL, car);
        let coming = self.coming.map(|c| c.at);
        let here = place_of(car).map(|(p, _)| p);
        let id = id_of(car);
        // The one on its way, a moment before it is taken: nothing to decide.
        let now = Instant::now();
        if let (Some(id), Some(h)) = (id, here)
            && self.asked.iter().any(|a| Some(a.at) == coming && self.cars.as_ref().is_some_and(|c| c.get(a.at).is_some_and(|k| k.model == model)) && a.is_it(id, h, now))
        {
            return;
        }
        let missing: Vec<usize> = (0..self.cars().len())
            .filter(|&i| {
                let c = &self.cars()[i];
                c.model == model && Some(i) != coming && c.car.is_none_or(|k| !exists(k))
            })
            .collect();
        let from_spot = |k: &Kept, i: usize| {
            let asked = k.summon.is_some_and(|(s, _, _)| s == i);
            k.set_spot(i).filter(|_| !asked).zip(here).map(|((s, _), h)| distance(s, h))
        };
        let mut found = None;
        for &i in &missing {
            let proof = id.zip(here).and_then(|(id, h)| self.proof(i, id, h, car));
            // Its own id over the game's word for it (two kept cars of one model).
            if is_the_kept_one(proof, from_spot(self, i)) && (found.is_none() || proof != Some(Proof::Owned)) {
                found = proof.map(|p| (i, p));
            }
        }
        let Some((at, proof)) = found else {
            if !missing.is_empty() {
                tracing::info!(model = format_args!("{model:#018x}"), "mod menu: kept car: you are in another car of its model: left as it is");
            }
            if self.others.len() >= 64 {
                self.others.retain(|c| exists(*c));
            }
            self.others.push(car);
            return;
        };
        let parts = self.cars()[at].parts.clone();
        if !parts.is_empty() {
            requests::fit_parts(car, &parts);
        }
        make_yours(car);
        let k = &mut self.cars()[at];
        (k.car, k.seen) = (Some(car), true);
        self.failed.retain(|&i| i != at);
        self.asked.retain(|a| a.at != at);
        self.remember_id(at, car);
        tracing::info!(at, ?proof, "mod menu: kept car: you are in it");
    }

    /// Vehicles never taken for a missing kept car: the kept ones out, and other people's you got into.
    fn not_these(&mut self) -> Vec<Guid> {
        let mut all = self.out();
        all.extend(&self.others);
        all
    }

    /// How far around kept car `i`'s place the game's copy of it is looked for: near a spot you set, the parking
    /// around it; elsewhere (beside you, by the road where you left it) only that very place.
    fn search_range(&self, i: usize) -> f32 {
        let asked = self.summon.is_some_and(|(s, _, _)| s == i);
        if !asked && self.set_spot(i).is_some() { SEARCH } else { OWN_SPOT }
    }

    /// Every few seconds: the parts of the kept cars that are out, saved when they change (a mod shop, ...).
    fn follow_parts(&mut self, me: Guid, now: Instant) {
        if self.next_parts.is_some_and(|t| now < t) {
            return;
        }
        self.next_parts = Some(now + Duration::from_secs(4));
        self.who_waits(place_of(me).map(|(at, _)| at), now);
        let mut changed = false;
        let riding: Guid = native!(natives::GET_VEHICLE_PED_IS_IN, me, false);
        let mut whole = std::mem::take(&mut self.whole);
        whole.retain(|c| exists(*c));
        for c in self.cars().iter_mut() {
            let Some(car) = c.car else { continue };
            // A car the game let go (streamed out, wrecked and cleared) is read no more: its handle is dead.
            if !exists(car) {
                c.car = None;
                continue;
            }
            // Driven: once you are out of it, where it stands is its last place.
            if riding == car {
                c.ridden = true;
            } else if c.ridden
                && let Some((p, h)) = place_of(car)
                && c.last.is_none_or(|(l, _)| distance(l, p) > 2.0)
            {
                c.last = Some((p, h));
                changed = true;
                tracing::info!(x = p.x, y = p.y, "mod menu: kept car: left here, its last place now");
            }
            // Only a car you drove this run (a mod shop needs you in it): a car the game or a spawn brought stock, whose
            // saved parts did not go on, must never be saved over them (2026-12-17: the Jugular's mods were lost so).
            let Some(parts) = requests::parts(car) else { continue };
            if !whole.contains(&car) && complete(&c.parts, &parts) {
                whole.push(car);
            }
            // Never a car that was not seen whole: its body may be missing, and it would be saved so.
            if c.ridden && !parts.is_empty() && parts != c.parts && whole.contains(&car) && requests::parts_waiting(car) == (0, 0) {
                tracing::info!(was = c.parts.len(), now = parts.len(), "mod menu: kept car: parts changed, saved");
                c.parts = parts;
                changed = true;
            }
        }
        self.whole = whole;
        if changed {
            let cars = self.cars().clone();
            save(&cars);
        }
    }

    /// Where kept car `i` parks on load: its safehouse parking slot (Set parking slots here), else its own kept spot
    /// if that is at the safehouse, else the row beside the game's parked car there. Never a spot away from the
    /// safehouse (2026-12-08). A car kept
    /// with no spot goes in the row beside the game's parked car or your parking spot.
    /// Kept car `i`'s spot when one was set (a saved slot, or its own spot at the safehouse); `None` for the row guess.
    fn set_spot(&self, i: usize) -> Option<(Vec3, f32)> {
        let spot = self.slot(i)?;
        let own = self.cars.as_ref().and_then(|v| v.get(i)).map(|k| k.at);
        let from_slots = self.slots.as_ref().is_some_and(|s| s.iter().any(|x| distance(x.at, spot.0) < 0.6));
        let is_own = own.is_some_and(|o| distance(Vec3 { z: o.z + 0.3, ..o }, spot.0) < 0.1);
        (from_slots || is_own).then_some(spot)
    }

    fn slot(&self, i: usize) -> Option<(Vec3, f32)> {
        let out = self.cars.as_ref()?.get(i)?.car.is_some();
        self.slot_for(i, out)
    }

    /// `out`: it stands somewhere already, and only its own spot will do.
    fn slot_for(&self, i: usize, out: bool) -> Option<(Vec3, f32)> {
        // Asked for with Bring it here: made beside you.
        if let Some((s, at, heading)) = self.summon
            && s == i
        {
            return Some((at, heading));
        }
        let cars = self.cars.as_ref()?;
        let me = cars.get(i)?;
        let up = |at: Vec3, heading: f32| (Vec3 { z: at.z + 0.3, ..at }, heading);
        let own = |k: &KeptCar| (k.at.x != 0.0 || k.at.y != 0.0).then_some((k.at, k.heading));
        let blocked = |at: Vec3, heading: f32, grow: f32| {
            let mine = self.print(i, at, heading);
            self.stranger_on(i, &mine, grow).is_some() || self.kept_on(i, &mine, grow, !out).is_some()
        };
        let taken = |at: Vec3, heading: f32| blocked(at, heading, TOUCH);
        // 1. Its slot at the safehouse, when free (2026-12-17): the saved slot it was set on, else a
        //    free slot handed out in order to the cars without one. Another car standing on a slot makes it taken.
        if let Some(slots) = self.slots.as_ref() {
            let stranger = |s: &Slot| self.stranger_on(i, &self.print(i, s.at, s.heading), TOUCH).is_some();
            if let Some(n) = slot_of(cars, slots, i, stranger).filter(|n| !taken(slots[*n].at, slots[*n].heading)) {
                return Some(up(slots[n].at, slots[n].heading));
            }
            // 1b. Not out yet, and somebody stands on its own: another free one of that lot.
            if !out && let Some(n) = spare_slot(cars, slots, i, |s| blocked(s.at, s.heading, ASIDE)) {
                return Some(up(slots[n].at, slots[n].heading));
            }
        }
        // 2. No free slot for it: where you last left it, if you drove it and nothing else stands there.
        if let Some((at, heading)) = me.last.filter(|(at, h)| !taken(*at, *h)) {
            return Some(up(at, heading));
        }
        // 2b. Where it was kept, if nothing else stands there.
        if let Some((at, heading)) = own(me).filter(|(at, h)| !taken(*at, *h)) {
            return Some(up(at, heading));
        }
        // 3. All of the lot is taken: a place near its own spot with level, empty ground. None: it waits for one. (Until
        // 2026-12-31 a row beside you, at your height: two cars came out in the trees.)
        let (near, heading) = own(me).or(self.home)?;
        self.make_up(i, near, heading).map(|at| up(at, heading))
    }

    /// The place [`near_own`] finds for kept car `i`, looked for again every 2 s.
    fn make_up(&self, i: usize, near: Vec3, heading: f32) -> Option<Vec3> {
        let now = Instant::now();
        let mut found = self.made_up.borrow_mut();
        found.retain(|(_, when, _)| now - *when < Duration::from_secs(2));
        if let Some((_, _, at)) = found.iter().find(|(k, _, _)| *k == i) {
            return *at;
        }
        let mut others: Vec<Print> = super::seen::pool_vehicles_and_sizes().iter().filter(|v| distance(v.at, near) < 60.0).filter_map(print_of).collect();
        others.extend(self.slots.iter().flatten().map(|s| Print::new(s.at, s.heading, &super::lot::usual(s.bike))));
        others.extend(self.cars.iter().flatten().enumerate().filter(|(k, _)| *k != i).map(|(_, c)| Print::new(c.at, c.heading, &size_of(c.model))));
        let model = self.cars.as_ref()?.get(i)?.model;
        let at = near_own(near, heading, &size_of(model), &others, |p| room(p, heading));
        found.push((i, now, at));
        at
    }

    /// Kept cars near you that have no place: told in the log, and to you after 20 s.
    fn who_waits(&mut self, mine: Option<Vec3>, now: Instant) {
        let Some(me) = mine else { return };
        for i in 0..self.cars().len() {
            let k = &self.cars()[i];
            let near = k.car.is_none() && distance(k.at, me) < NEAR;
            if !near || self.failed.contains(&i) || self.slot(i).is_some() {
                self.waiting.retain(|(w, _, _)| *w != i);
                continue;
            }
            match self.waiting.iter_mut().find(|(w, _, _)| *w == i) {
                None => {
                    self.waiting.push((i, now, false));
                    tracing::info!(at = i, "mod menu: kept car: every parking spot is taken and there is no room beside: it waits");
                }
                Some((_, since, told)) if !*told && now - *since > Duration::from_secs(20) => {
                    *told = true;
                    say(format!("Kept car {} waits: its parking spots are taken", i + 1));
                }
                Some(_) => {}
            }
        }
    }

    /// Looks whether the saved parts of the cars just taken are really on, and asks for the missing ones again. (A Tempesta
    /// stood there as four wheels, no body, and nothing had looked: 2026-12-31.)
    fn look_after_parts(&mut self, me: Guid, now: Instant) {
        if self.dressing.iter().all(|d| now < d.next) {
            return;
        }
        let riding: Guid = native!(natives::GET_VEHICLE_PED_IS_IN, me, false);
        for mut d in std::mem::take(&mut self.dressing) {
            if now < d.next {
                self.dressing.push(d);
                continue;
            }
            // (Yours to change once you are in it: a mod shop.)
            let Some(saved) = self.cars().get(d.at).filter(|k| k.car == Some(d.car)).map(|k| k.parts.clone()) else { continue };
            if !exists(d.car) || riding == d.car {
                continue;
            }
            let Some(on) = requests::parts(d.car) else { continue };
            let missing: Vec<String> = saved.iter().filter(|p| !on.contains(p)).map(|p| format!("{p:08x}")).collect();
            let (adding, removing) = requests::parts_waiting(d.car);
            d.looks += 1;
            let at = d.at;
            tracing::info!(at, look = d.looks, saved = saved.len(), on = on.len(), missing = missing.len(), which = %missing.iter().take(12).cloned().collect::<Vec<_>>().join(","), adding, removing, "mod menu: kept car: its parts looked at again");
            if missing.is_empty() && adding == 0 {
                continue;
            }
            if d.looks >= LOOKS {
                tracing::warn!(at, missing = missing.len(), adding, "mod menu: kept car: parts still missing");
                continue;
            }
            if !missing.is_empty() {
                requests::fit_parts(d.car, &saved);
            }
            d.next = now + DRESSED;
            self.dressing.push(d);
        }
    }

    fn look_after(&mut self, at: usize, car: Guid) {
        self.dressing.retain(|d| d.at != at);
        if !self.cars()[at].parts.is_empty() {
            self.dressing.push(Dressing { at, car, next: Instant::now() + DRESSED, looks: 0 });
        }
    }

    fn bring(&mut self, now: Instant, mine: Option<Vec3>) {
        if let Some(Coming { at, asked, made }) = self.coming.as_ref().map(|c| Coming { ..*c }) {
            let (Some(kept), Some((spot, heading))) = (self.cars.as_ref().and_then(|v| v.get(at)).cloned(), self.slot(at)) else {
                self.coming = None;
                return;
            };
            if !made {
                let loaded: bool = native!(natives::HAS_MODEL_LOADED, kept.model);
                if !loaded {
                    if now - asked > Duration::from_secs(20) {
                        self.give_up(at, "did not load");
                    }
                    return;
                }
                // Never into a car that is there now, or drives through. (Beside you: where you asked for it.)
                let beside_you = self.summon.is_some_and(|(s, _, _)| s == at);
                let mine = self.print(at, spot, heading);
                if !beside_you && self.in_the_way(at, &mine, now) {
                    if now - asked > WAIT_FOR_ROOM {
                        tracing::info!(at, x = spot.x, y = spot.y, "mod menu: kept car: something is in the way at its place: later");
                        let () = native!(natives::RELEASE_MODEL, kept.model);
                        self.later.push((at, now + Duration::from_secs(8)));
                        self.coming = None;
                    }
                    return;
                }
                let before: Vec<u32> = super::seen::pool_vehicles_with_ids().into_iter().filter(|v| v.0 == kept.model).map(|v| v.3).collect();
                // A car of another kit (police ...) has to be made as one: its parts are not drawn on a plain one.
                let version = if self.plain.contains(&at) { None } else { super::kits::preset(kept.model, &kept.parts) };
                // SAFETY: the script thread, the model loaded; the function was checked at start.
                match unsafe { requests::vehicle(kept.model, version, spot, heading) } {
                    1 => {}
                    5 => {
                        self.asked.retain(|a| a.at != at && now - a.when < LATE);
                        self.asked.push(Asked { at, spot, when: now, before });
                        self.coming = Some(Coming { at, asked: now, made: true });
                    }
                    status if version.is_some() => {
                        tracing::warn!(at, status, "mod menu: kept car: the game does not make its version: a plain one");
                        self.plain.push(at);
                    }
                    _ => self.give_up(at, "could not spawn"),
                }
                return;
            }
            // Where it was asked: its slot may be another one by now.
            let spot = self.asked.iter().find(|a| a.at == at).map_or(spot, |a| a.spot);
            if let Some((car, _)) = self.proven(at, spot, OWN_SPOT, true) {
                self.take(at, car);
                // Made somewhere else than on a spot set for it: park sets it down only there.
                if self.set_spot(at).is_none() {
                    self.loose.push(car);
                }
                let () = native!(natives::RELEASE_MODEL, kept.model);
                self.coming = None;
            } else if now - asked > Duration::from_secs(15) {
                // Asked once and never seen: not asked again this run (a second request makes a second car). Should it
                // turn up late, adopt_parked takes it.
                let before = self.asked.iter().find(|a| a.at == at).map(|a| a.before.clone()).unwrap_or_default();
                let new: Vec<i32> = super::seen::pool_vehicles_with_ids()
                    .into_iter()
                    .filter(|v| v.0 == kept.model && !before.contains(&v.3))
                    .map(|v| distance(v.1, spot) as i32)
                    .collect();
                tracing::info!(at, ?new, "mod menu: kept car: asked for and not seen; new cars of its model, metres away");
                self.give_up(at, "did not appear");
            }
            return;
        }
        // The next car that is missing whose spot is near you (the game builds nothing where the world isn't loaded:
        // a kept car far away comes when you get there), not waiting out a retry.
        let failed = self.failed.clone();
        let count = self.cars().len();
        let near: Vec<bool> = (0..count)
            .map(|i| match (mine, self.slot(i)) {
                (Some(me), Some((spot, _))) => distance(me, spot) < NEAR,
                _ => false,
            })
            .collect();
        let mut waits: Vec<usize> = self.doubt.iter().filter(|(_, since)| now - *since < DOUBT).map(|(i, _)| *i).collect();
        self.later.retain(|(_, until)| now < *until);
        waits.extend(self.later.iter().map(|(i, _)| *i));
        // You just got here: the street's own cars come first. (Not at load: that wait is over.)
        let first = self.arrived.is_none();
        let arrived = self.arrived.get_or_insert_default();
        arrived.retain(|(i, _)| near.get(*i) == Some(&true));
        for i in (0..count).filter(|&i| near[i]) {
            if !arrived.iter().any(|(k, _)| *k == i) {
                arrived.push((i, if first { now.checked_sub(ARRIVE).unwrap_or(now) } else { now }));
            }
        }
        let beside_you = self.summon.map(|(s, _, _)| s);
        waits.extend(arrived.iter().filter(|(i, since)| now - *since < ARRIVE && Some(*i) != beside_you).map(|(i, _)| *i));
        let cars = self.cars();
        let next = (0..count).find(|&i| cars[i].car.is_none() && !failed.contains(&i) && near[i] && !waits.contains(&i));
        if let Some(at) = next {
            let model = self.cars()[at].model;
            // Its own car, by its unique id (still out after a reload): taken back, never a second one made.
            if let Some(car) = self.by_id(at) {
                self.take(at, car);
                return;
            }
            // The game's own copy of it standing there already: taken over. (Not when asked for beside you.)
            if self.summon.is_none_or(|(s, _, _)| s != at)
                && let Some((spot, _)) = self.slot(at)
            {
                let range = self.search_range(at);
                if let Some((car, proof)) = self.proven(at, spot, range, false) {
                    tracing::info!(at, ?proof, "mod menu: kept car: stands here before one was asked for");
                    self.take(at, car);
                    return;
                }
                // Another car of its model there: it may be that copy, its tags not on yet. A moment, once.
                let not = self.not_these();
                let another = || {
                    let here = super::seen::pool_vehicles().into_iter().filter(|(m, p, _)| *m == model && distance(*p, spot) < range);
                    here.filter_map(|(_, _, object)| requests::guid_of(object)).any(|c| !not.contains(&c))
                };
                if !self.doubt.iter().any(|(i, _)| *i == at) && another() {
                    self.doubt.push((at, now));
                    return;
                }
            }
            let valid: bool = native!(natives::IS_MODEL_VALID, model);
            if !valid {
                self.give_up(at, "not in this game");
                return;
            }
            let () = native!(natives::REQUEST_MODEL, model);
            if let Some((spot, _)) = self.slot(at) {
                let () = native!(natives::REQUEST_COLLISION, spot);
            }
            self.coming = Some(Coming { at, asked: now, made: false });
        }
    }

    /// Puts kept car `at` (the vehicle `car`) on its slot, once per load, unless someone is driving it.
    fn park(&mut self, at: usize, car: Guid) {
        if self.parked.contains(&at) {
            return;
        }
        // Only onto a spot you set (a saved slot, or its own spot at the safehouse): never onto the guessed row.
        let me = super::player();
        let Some((spot, heading)) = self.set_spot(at) else {
            // Its own spot is taken and it was made on another one, 0.3 m up: down on the ground there.
            let made = self.stood.iter().any(|s| s.at == at);
            if made && let Some((here, _)) = place_of(car) {
                if me.and_then(place_of).is_none_or(|(p, _)| distance(p, here) > 150.0) {
                    return;
                }
                let riding = me.is_some_and(|me| {
                    let v: Guid = native!(natives::GET_VEHICLE_PED_IS_IN, me, false);
                    v == car
                });
                if !riding {
                    let placed: bool = native!(natives::PLACE_ENTITY_ON_GROUND_PROPERLY, car, false);
                    let () = native!(natives::ACTIVATE_PHYSICS, car);
                    upright(car);
                    tracing::info!(at, placed, "mod menu: kept car: set on the ground on another spot, its own is taken");
                }
            }
            self.parked.push(at);
            return;
        };
        // Only with you near it (within 150 m): far away, the other cars on its spot have not loaded, so whether it is
        // taken can't be told. Tried again every 2 s until you get there.
        let near = me.and_then(place_of).is_some_and(|(p, _)| distance(p, spot) < 150.0);
        if !near {
            return;
        }
        // Two looks for still cars at least (3 s apart), after you got here.
        let now = Instant::now();
        if now - *self.near_since.get_or_insert(now) < Duration::from_secs(8) {
            return;
        }
        let riding = me.is_some_and(|me| {
            let v: Guid = native!(natives::GET_VEHICLE_PED_IS_IN, me, false);
            v == car
        });
        if riding {
            self.parked.push(at);
            return;
        }
        if let Some((p, _)) = place_of(car).filter(|(p, _)| distance(*p, spot) > 2.0) {
            super::put(car, spot, heading);
            tracing::info!(at, from_x = p.x, from_y = p.y, to_x = spot.x, to_y = spot.y, "mod menu: kept car: moved onto its parking slot");
        }
        self.stands(at, spot);
        // On its wheels on the ground: a car put 0.3 m up stayed hanging there (2026-12-09, "floating").
        let placed: bool = native!(natives::PLACE_ENTITY_ON_GROUND_PROPERLY, car, false);
        let () = native!(natives::ACTIVATE_PHYSICS, car);
        upright(car);
        let z = place_of(car).map_or(0.0, |(p, _)| p.z);
        tracing::info!(at, placed, z, "mod menu: kept car: set on the ground");
        self.parked.push(at);
    }

    /// Deletes every vehicle of a kept model within 60 m of its spot or of you but the kept one and the one you're in;
    /// how many went, and how many the game kept. Never one the game counts as yours. Each step is logged.
    pub(super) fn remove_copies(&mut self, me: Guid) -> (usize, usize) {
        let mine: Guid = native!(natives::GET_VEHICLE_PED_IS_IN, me, false);
        let you = place_of(me).map(|(at, _)| at);
        let pool = super::seen::pool_vehicles();
        // Never another kept car of the same model (two kept cars may share a model).
        let kept = self.out();
        // Each copy once: two kept cars of one model both found the same copy (it was counted twice, 2026-12-21).
        let mut seen: Vec<Guid> = Vec::new();
        let (mut gone, mut stayed) = (0, 0);
        for i in 0..self.cars().len() {
            let Some((spot, _)) = self.slot(i) else { continue };
            let model = self.cars()[i].model;
            let keep = self.cars()[i].car.filter(|c| exists(*c));
            let mut copies: Vec<(f32, Guid)> = pool
                .iter()
                // Around its spot, and around you (a copy left by the road).
                .filter(|(m, at, _)| {
                    *m == model && (distance(*at, spot) < COPY_RANGE || you.is_some_and(|y| distance(*at, y) < COPY_RANGE))
                })
                .filter_map(|(_, at, object)| requests::guid_of(*object).map(|g| (distance(*at, spot), g)))
                .filter(|(_, g)| Some(*g) != keep && *g != mine && !kept.contains(g))
                .collect();
            copies.sort_by(|a, b| a.0.total_cmp(&b.0));
            // With no kept one out, one proven to be it by its spot is; none: which of them is a copy and which somebody
            // else's can't be told, so they are left alone.
            if keep.is_none() {
                let range = self.search_range(i);
                let Some((own, _)) = self.proven(i, spot, range, false) else { continue };
                self.take(i, own);
                copies.retain(|(_, g)| *g != own);
            }
            copies.retain(|(_, g)| !owned(*g));
            for (_, copy) in copies {
                if seen.contains(&copy) {
                    continue;
                }
                seen.push(copy);
                let there = exists(copy);
                let model_now: u64 = native!(natives::GET_ENTITY_MODEL, copy);
                let deleted = super::delete_vehicle(copy);
                tracing::info!(
                    low = format_args!("{:#x}", copy.low),
                    high = format_args!("{:#x}", copy.high),
                    there,
                    same_model = model_now == model,
                    deleted,
                    "mod menu: kept car: copy"
                );
                if deleted { gone += 1 } else { stayed += 1 }
            }
        }
        (gone, stayed)
    }

    /// The unique ids (entity numbers) of the kept cars out in this game process, read from `kept-live.txt`.
    fn live_ids(&mut self) -> &mut Vec<(usize, u32)> {
        self.live.get_or_insert_with(|| {
            let pid = std::process::id().to_string();
            std::fs::read_to_string(live_file())
                .unwrap_or_default()
                .lines()
                .filter_map(|l| {
                    let mut f = l.split('\t');
                    (f.next()? == pid).then_some(())?;
                    Some((f.next()?.parse().ok()?, f.next()?.parse().ok()?))
                })
                .collect()
        })
    }

    fn save_live(&mut self) {
        let pid = std::process::id();
        let text: String = self.live_ids().iter().map(|(i, id)| format!("{pid}\t{i}\t{id}\n")).collect();
        let path = live_file();
        let _ = std::fs::create_dir_all(path.parent().unwrap_or(&path));
        let _ = std::fs::write(path, text);
    }

    /// Kept car `at`'s own vehicle by its unique id, if it is still in the world (this game process).
    fn by_id(&mut self, at: usize) -> Option<Guid> {
        let id = self.live_ids().iter().find(|(i, _)| *i == at).map(|(_, id)| *id)?;
        let model = self.cars().get(at)?.model;
        let found = super::seen::pool_vehicles_with_ids().into_iter().find(|(m, _, _, e)| *e == id && *m == model)?;
        requests::guid_of(found.2)
    }

    /// Remembers `car`'s unique id as kept car `at`'s.
    fn remember_id(&mut self, at: usize, car: Guid) {
        if let Some(id) = id_of(car) {
            let live = self.live_ids();
            live.retain(|(i, _)| *i != at);
            live.push((at, id));
            self.save_live();
        }
    }

    /// `car` becomes kept car `at`: made yours, its saved parts fitted, and (once per load) moved onto its parking
    /// slot unless you're in it.
    fn take(&mut self, at: usize, car: Guid) {
        let asked = self.asked.iter().find(|a| a.at == at).map(|a| a.spot);
        self.asked.retain(|a| a.at != at);
        self.no_stranger(car);
        if self.summon.is_none_or(|(s, _, _)| s != at)
            && let Some(place) = asked.or_else(|| place_of(car).map(|(p, _)| p))
        {
            self.stands(at, place);
        }
        self.park(at, car);
        if self.summon.is_some_and(|(s, _, _)| s == at) {
            self.summon = None;
            if !self.parked.contains(&at) {
                self.parked.push(at);
            }
        }
        make_yours(car);
        let parts = self.cars()[at].parts.clone();
        let fitted = if parts.is_empty() { 0 } else { requests::fit_parts(car, &parts) };
        if let Some(k) = self.cars.as_mut().and_then(|v| v.get_mut(at)) {
            (k.car, k.seen) = (Some(car), true);
        }
        self.failed.retain(|&i| i != at);
        self.remember_id(at, car);
        self.settling.push((car, Instant::now(), false));
        self.look_after(at, car);
        tracing::info!(at, fitted, "mod menu: kept car: found on its spot, it is the kept one");
    }

    /// `car` is a kept one now: its own spot is not taken by it.
    fn no_stranger(&mut self, car: Guid) {
        if let Some((at, _)) = place_of(car) {
            self.strangers.retain(|s| distance(s.at, at) > ON_SPOT + 0.5);
        }
    }

    fn give_up(&mut self, at: usize, why: &str) {
        tracing::warn!(at, why, "mod menu: a kept car could not come");
        if let Some(k) = self.cars.as_ref().and_then(|v| v.get(at)) {
            let () = native!(natives::RELEASE_MODEL, k.model);
        }
        self.failed.push(at);
        self.coming = None;
        if self.summon.is_some_and(|(s, _, _)| s == at) {
            self.summon = None;
        }
        say(format!("A kept car {why}"));
    }
}

/// What a vehicle of the pool covers.
fn print_of(v: &super::seen::Seen) -> Option<Print> {
    let (at, heading) = requests::guid_of(v.object).and_then(place_of)?;
    Some(Print::new(at, heading, &v.size.unwrap_or_else(|| size_of(v.model))))
}

/// The unique id (entity number) of a car in the world.
fn id_of(car: Guid) -> Option<u32> {
    super::seen::pool_vehicles_with_ids().into_iter().find(|(_, _, object, _)| requests::guid_of(*object) == Some(car)).map(|v| v.3)
}

/// Sets `car` back on its wheels when it lies on its side or roof (a car from the create native came out flipped,
/// 2026-12-21), keeping which way it faces.
fn upright(car: Guid) {
    if !natives::has(natives::GET_ENTITY_ROTATION) || !natives::has(natives::SET_ENTITY_ROTATION) {
        return;
    }
    let r: Vec3 = native!(natives::GET_ENTITY_ROTATION, car, 2i32);
    if r.x.abs() < 0.6 && r.y.abs() < 0.6 {
        return;
    }
    let () = native!(natives::SET_ENTITY_ROTATION, car, Vec3::new(0.0, 0.0, r.z), 2i32, true);
    let _: bool = native!(natives::PLACE_ENTITY_ON_GROUND_PROPERLY, car, false);
    tracing::info!(roll = r.y, pitch = r.x, "mod menu: kept car: was on its side or roof, set upright");
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_your_own_car_is_the_kept_one() {
        // Somebody else's car of the same model: never, on the kept car's own spot either.
        for metres in [None, Some(0.0), Some(1.0), Some(15.0), Some(2800.0)] {
            assert!(!is_the_kept_one(None, metres));
            // The kept car itself, wherever it is.
            assert!(is_the_kept_one(Some(Proof::Id), metres) && is_the_kept_one(Some(Proof::Made), metres));
        }
        // The game's copy, on its spot.
        assert!(is_the_kept_one(Some(Proof::Parts), Some(1.0)));
        assert!(is_the_kept_one(Some(Proof::Owned), Some(1.0)));
        assert!(!is_the_kept_one(Some(Proof::Owned), Some(15.0)) && !is_the_kept_one(Some(Proof::Owned), None));
    }

    #[test]
    fn a_car_we_asked_for() {
        let at = |x: f32| Vec3 { x, y: 0.0, z: 3.0, w: 0.0 };
        let when = Instant::now();
        let asked = Asked { at: 0, spot: at(0.0), when, before: vec![7, 9] };
        assert!(asked.is_it(8, at(0.3), when) && asked.is_it(8, at(1.9), when + Duration::from_secs(60)));
        // Dropped to the ground; on the next parking slot (somebody's); on the floor below.
        let z = |x: f32, z: f32| Vec3 { z, ..at(x) };
        assert!(asked.is_it(8, z(0.1, 0.8), when) && !asked.is_it(8, at(2.8), when) && !asked.is_it(8, z(0.1, -0.5), when));
        // There before, too far from where it was asked, or long after.
        assert!(!asked.is_it(7, at(0.3), when) && !asked.is_it(8, at(8.0), when) && !asked.is_it(8, at(0.3), when + Duration::from_secs(181)));
    }

    #[test]
    fn forgetting_a_car_moves_the_later_ones_up() {
        assert_eq!([0, 1, 2, 3].map(|i| moved_up(i, 1)), [Some(0), None, Some(1), Some(2)]);
    }
}

#[cfg(test)]
mod lot_tests {
    use super::*;

    const CAR: u64 = 0xA018_97A6_CC17_886A;

    fn at(x: f32, y: f32) -> Vec3 {
        Vec3 { x, y, z: 3.0, w: 0.0 }
    }
    #[test]
    fn its_saved_parts_tell_it_from_another_of_its_model() {
        let saved: Vec<u32> = (1..=185).collect();
        let with = |own: u32| (1..=own).chain(1000..1000 + 185 - own).collect::<Vec<u32>>();
        assert!(wears(&saved, &with(185)) && wears(&saved, &with(182)));
        // (The closest new one seen: 64 of 100.)
        assert!(!wears(&saved, &with(181)) && !wears(&saved, &with(119)) && !wears(&saved, &[]));
        // Nothing, or next to nothing, was saved for it.
        assert!(!wears(&[], &with(185)) && !wears(&saved[..39], &with(185)));
    }
    #[test]
    fn a_place_near_its_own_spot() {
        let own = Vec3 { z: 3.4, ..at(1976.59, 1538.92) };
        let size = crate::mods::lot::usual(false);
        let taken = [own, at(1982.95, 1538.58), at(1970.02, 1538.9)].map(|p| Print::new(p, 4.69, &size));
        // Beside it, at the height of the spot, never at yours.
        let p = near_own(own, 4.69, &size, &taken, |_| true).unwrap();
        assert!((distance(p, own) - 3.2).abs() < 0.01 && p.z == own.z, "{p:?}");
        // Trees beside the whole row: further along. No good ground anywhere: none.
        let p = near_own(own, 4.69, &size, &taken, |p| (p.x - own.x).abs() > 6.0).unwrap();
        assert!(taken.iter().all(|o| !Print::new(p, 4.69, &size).hits(o, APART)), "{p:?}");
        assert!(near_own(own, 4.69, &size, &taken, |_| false).is_none());
    }

    #[test]
    fn a_car_without_its_body_is_never_saved() {
        let saved: Vec<u32> = (0..185).collect();
        assert!(complete(&saved, &saved) && complete(&saved, &saved[..182]) && complete(&[], &[1]));
        assert!(!complete(&saved, &saved[..90]) && !complete(&[1, 2, 3], &[1, 2]));
    }

    fn slot(x: f32, y: f32) -> Slot {
        Slot { at: at(x, y), heading: 1.0, bike: false }
    }
    fn car(x: f32, y: f32) -> KeptCar {
        KeptCar { model: CAR, at: at(x, y), heading: 1.0, car: None, seen: false, parts: Vec::new(), last: None, ridden: false, stays: false, plate: None }
    }
    fn parks(cars: &[KeptCar], slots: &[Slot]) -> Vec<Option<(f32, f32)>> {
        (0..cars.len()).map(|i| slot_of(cars, slots, i, |_| false).map(|n| (slots[n].at.x, slots[n].at.y))).collect()
    }
    fn had(cars: &[KeptCar], slots: &[Slot]) -> Vec<Option<Slot>> {
        (0..cars.len()).map(|i| slot_of(cars, slots, i, |_| false).map(|n| slots[n])).collect()
    }

    /// A report of 2026-12-29: two kept cars of one model; one brought to a new place, a lot saved there; the
    /// other came along.
    #[test]
    fn a_new_lot_takes_only_the_cars_standing_there() {
        let lot = [slot(0.0, 0.0), slot(5.0, 0.0), slot(10.0, 0.0), slot(15.0, 0.0)];
        // The third was kept elsewhere and parks on a free slot of the lot.
        let mut cars = vec![car(0.0, 0.0), car(5.0, 0.0), car(700.0, 0.0)];
        assert_eq!(parks(&cars, &lot), [Some((0.0, 0.0)), Some((5.0, 0.0)), Some((10.0, 0.0))]);
        let had = had(&cars, &lot);
        let here = [(None, slot(2003.0, 0.0)), (Some(0), slot(2006.0, 0.0)), (None, slot(2009.0, 0.0))];
        let (new, stay) = new_slots(&here, at(2000.0, 0.0), &had);
        assert_eq!(stay, [1, 2]);
        cars[0].at = at(2006.0, 0.0);
        for i in stay {
            cars[i].at = had[i].map(|s| s.at).unwrap_or_default();
        }
        assert_eq!(parks(&cars, &new), [Some((2006.0, 0.0)), Some((5.0, 0.0)), Some((10.0, 0.0))]);
        // One kept later has a free slot of the new lot.
        cars.push(car(2500.0, 0.0));
        assert_eq!(parks(&cars, &new)[3], Some((2003.0, 0.0)));
        // One that had no slot stays out of it.
        cars[3].stays = true;
        assert_eq!(parks(&cars, &new)[3], None);
    }

    #[test]
    fn a_kept_car_never_loses_its_spot_to_a_street_car() {
        let mut here: Vec<_> = (1..=20).map(|n| (None, slot(n as f32 * 3.0, 0.0))).collect();
        here.push((Some(0), slot(-29.0, 0.0)));
        let (new, stay) = new_slots(&here, at(0.0, 0.0), &[None]);
        assert_eq!((new.len(), new[0].at.x, stay.len()), (MOST, -29.0, 0));
    }

    #[test]
    fn a_lot_saved_again() {
        let lot = [slot(0.0, 0.0), slot(5.0, 0.0), slot(10.0, 0.0)];
        // Car 1 now stands on car 2's slot, car 2 is away; a street car stands where car 3 (away too) parks.
        let cars = vec![car(0.0, 0.0), car(5.0, 0.0), car(10.0, 0.0)];
        let here = [(Some(0), slot(5.3, 0.0)), (None, slot(10.4, 0.0)), (None, slot(15.0, 0.0))];
        let (new, stay) = new_slots(&here, at(0.0, 0.0), &had(&cars, &lot));
        assert_eq!(stay, [2]);
        let mut cars = cars;
        cars[0].at = at(5.3, 0.0);
        make_room(&mut cars, &[0], &new);
        // Each its own: car 2 gets the slot car 1 left, never car 1's.
        assert_eq!(parks(&cars, &new), [Some((5.3, 0.0)), Some((0.0, 0.0)), Some((10.0, 0.0))]);
        assert_eq!(cars[1].at.x, 0.0);
        // Nobody lost a slot: the one car 1 left is no slot any more.
        let (new, _) = new_slots(&[(Some(0), slot(20.0, 0.0))], at(20.0, 0.0), &had(&cars[..1], &new));
        assert_eq!(new.len(), 1);
    }

    #[test]
    fn somebody_stands_on_a_kept_cars_spot() {
        // Cars 1 and 2 on slots 0 and 5, car 3 with no slot of its own is given 10; 15 and 20 are free, 2000 is another lot.
        let slots = [0.0, 5.0, 10.0, 15.0, 20.0, 2000.0].map(|x| slot(x, 0.0));
        let cars = [car(0.0, 0.0), car(5.0, 0.0), car(700.0, 0.0)];
        let spare = |i: usize, busy: &[f32]| spare_slot(&cars, &slots, i, |s| busy.iter().any(|x| (s.at.x - x).abs() < BLOCKED)).map(|n| slots[n].at.x);
        assert_eq!((spare(0, &[0.5]), spare(1, &[5.0])), (Some(15.0), Some(15.0)));
        // One stands there by now; the whole lot full: none, never one of another lot.
        assert_eq!((spare(1, &[0.5, 5.0, 15.0]), spare(1, &[0.0, 5.0, 10.0, 15.0, 20.0])), (Some(20.0), None));
        assert_eq!(spare(2, &[]), None, "it has no slot of its own");
    }

    #[test]
    fn a_car_saved_on_another_ones_spot() {
        // Car 1 is saved on car 2's spot. The only free slots are in another lot: car 2 goes beside it, not there.
        let slots = [slot(5.0, 0.0), slot(2000.0, 0.0), slot(2005.0, 0.0)];
        let mut cars = vec![car(5.2, 0.0), car(5.0, 0.0), car(700.0, 0.0)];
        make_room(&mut cars, &[0], &slots);
        assert!((distance(cars[1].at, cars[0].at) - 4.0).abs() < 0.5 && cars[1].stays);
        assert_eq!(parks(&cars, &slots), [Some((5.0, 0.0)), None, Some((2000.0, 0.0))]);
        assert_eq!((cars[2].at.x, cars[2].stays), (700.0, false));
        // With a free slot in the same lot it parks there.
        let slots = [slot(5.0, 0.0), slot(9.0, 0.0), slot(2000.0, 0.0)];
        let mut cars = vec![car(5.2, 0.0), car(5.0, 0.0)];
        make_room(&mut cars, &[0], &slots);
        assert_eq!(parks(&cars, &slots), [Some((5.0, 0.0)), Some((9.0, 0.0))]);
        assert!(!cars[1].stays);
    }

    #[test]
    fn the_spots_to_show() {
        // Two cars, one on its slot, one kept 40 m away with no slot; two slots nobody parks on, one of them in another lot.
        let mut cars = [car(5.0, 0.0), car(40.0, 0.0)];
        cars[1].stays = true;
        let slots = [slot(5.0, 0.0), slot(9.0, 0.0), slot(2000.0, 0.0)];
        let show = |cars: &[KeptCar], r: f32| spots(cars, &slots, at(0.0, 0.0), r).iter().map(|s| (s.number, s.at.x)).collect::<Vec<_>>();
        assert_eq!(show(&cars, 50.0), [(1, 5.0), (0, 9.0), (2, 40.0)]);
        assert_eq!(show(&cars, 20.0), [(1, 5.0), (0, 9.0)]);
        // A car with no spot of its own gets the free one when you load in: it is not free.
        cars[1].stays = false;
        assert_eq!(show(&cars, 50.0), [(1, 5.0), (2, 9.0)]);
        // Left somewhere else since: there.
        cars[1].stays = true;
        cars[1].last = Some((at(30.0, 0.0), 0.0));
        assert_eq!(show(&cars, 50.0), [(1, 5.0), (0, 9.0), (2, 30.0)]);
        assert!(spots(&[], &[], at(0.0, 0.0), 50.0).is_empty());
    }

    #[test]
    fn a_car_left_on_a_free_spot() {
        // Car 1 on slot 5, car 2 with no slot of its own: slot 9 is given to it. Slot 13 is free.
        let cars = [car(5.0, 0.0), car(40.0, 0.0)];
        let slots = [slot(5.0, 0.0), slot(9.0, 0.0), slot(13.0, 0.0)];
        let on = |own: Option<usize>, x: f32, y: f32| free_slot(&cars, &slots, own, at(x, y));
        assert_eq!(on(None, 13.8, 1.0), Some(2), "any car on the free one");
        assert_eq!(on(None, 5.5, 0.0), None, "somebody's spot");
        assert_eq!(on(None, 9.0, 0.0), None, "a spot with a number on it");
        assert_eq!(on(None, 11.0, 0.0), None, "between two");
        assert_eq!(on(None, 13.0, 3.0), None, "beside it");
        assert_eq!(on(Some(0), 13.0, 0.0), Some(2), "a kept car moves");
        assert_eq!(on(Some(0), 5.0, 0.0), None, "on its own spot already");
        assert_eq!(on(Some(1), 9.0, 0.0), Some(1), "the one it was given is its own now");
        assert_eq!(on(None, 13.0, 0.0).and(free_slot(&cars, &slots, None, Vec3 { z: 6.5, ..at(13.0, 0.0) })), None, "a floor above");
        // Left there before (its last place): no spot in its own way.
        let mut left = cars.clone();
        (left[1].stays, left[1].last) = (true, Some((at(13.4, 0.0), 0.0)));
        assert_eq!(free_slot(&left, &slots, Some(1), at(13.4, 0.0)), Some(2));
    }

    #[test]
    fn parking_on_a_free_spot_moves_nobody_else() {
        // Car 2 was given slot 9; car 1 leaves slot 5 for slot 13. Without pinning, car 2 would get slot 5.
        let mut cars = [car(5.0, 0.0), car(40.0, 0.0)];
        let mut slots = [slot(5.0, 0.0), slot(9.0, 0.0), slot(13.0, 0.0)];
        let p = park_on(&mut cars, &mut slots, 2, Some(0), at(13.5, 0.5), 4.0, false);
        (cars[0].at, cars[0].heading) = (p, 4.0);
        assert_eq!(parks(&cars, &slots), [Some((13.5, 0.5)), Some((9.0, 0.0))]);
        assert_eq!((slots[2].heading, slots.len()), (4.0, 3), "backwards, as parked");
        // Slot 5 is free now: a bike takes it, too near slot 9 it stays in the middle.
        let near = park_on(&mut cars, &mut slots, 0, None, at(7.5, 0.0), 1.0, true);
        assert_eq!((near.x, slots[0].bike), (5.0, true));
    }

    #[test]
    fn a_car_that_stays_is_written_and_read() {
        let mut k = car(1.0, 2.0);
        for (last, stays) in [(None, false), (None, true), (Some((at(3.0, 4.0), 1.5)), false), (Some((at(3.0, 4.0), 1.5)), true)] {
            (k.last, k.stays) = (last, stays);
            let r = parse(&line(&k)).unwrap();
            assert_eq!((r.model, r.at.x, r.last.map(|(p, h)| (p.x, h)), r.stays), (CAR, 1.0, last.map(|(p, h)| (p.x, h)), stays));
            assert_eq!((r.plate, line(&r)), (None, line(&k)));
            // With a plate: the columns before it stay where older builds read them.
            let with = KeptCar { plate: Some(*b"MY   CAR"), parts: vec![1, 2], ..k.clone() };
            let words = line(&with);
            let p: Vec<&str> = words.split('\t').collect();
            assert_eq!((p.len(), p[10], p[11]), (12, if stays { "stays" } else { "" }, "plate=MY___CAR"));
            let r = parse(&words).unwrap();
            assert_eq!((r.last.map(|(p, h)| (p.x, h)), r.stays, r.plate, r.parts), (last.map(|(p, h)| (p.x, h)), stays, with.plate, with.parts));
        }
        assert_eq!(parse(&format!("{}\t\t\t\t\t\tplate=no-good", line(&car(1.0, 2.0)))).unwrap().plate, None);
    }
}
