//! Kept cars, as GTA V's persistent-car mods do it: the cars you keep are written to `GhostMenu\kept-cars.tsv`
//! beside the plugin (model; the spot columns are kept from the first build but not used). Every time you load in
//! (at the safehouse), they are parked in a row beside where you start, as the game parks your last car, made yours
//! and their trackers taken off; this script holds them, so the game's cleanup leaves them be. A kept car is
//! brought once per run.

use std::io::Write;
use std::path::PathBuf;
use std::time::{Duration, Instant};

use super::natives::{self, Guid, Vec3, native};
use super::{exists, make_yours, place_of, requests, say};

/// The most cars kept.
pub(super) const MOST: usize = 12;
/// How far around its spot a kept car is looked for (it may land a little off, or on a roof).
const SEARCH: f32 = 25.0;
/// How long after you are first in the game before the cars come (the world around you loads first).
/// Another car of a kept model this near its spot is a copy made by an earlier run: deleted.
const DUPLICATE: f32 = 3.0;
/// How far from its spot Remove extra copies (and a found kept car) looks for copies of a kept model.
const COPY_RANGE: f32 = 60.0;
/// How near its spot you must be for a kept car to be brought (the world around you is loaded).
const NEAR: f32 = 180.0;
/// How near you a car the game brought must stand to become a kept car (your safehouse, not traffic far away).
const ADOPT_RANGE: f32 = 150.0;
const SETTLE: Duration = Duration::from_secs(12);
/// A spot with another car standing within this of it (centre to centre) is taken: a kept car goes elsewhere.
const BLOCKED: f32 = 2.5;
/// A car you get into this near a missing kept car's own spot is the game's copy of it; anywhere else it is
/// somebody else's (2026-12-22: a stranger's car of a kept model got the kept car's mods).
const OWN_SPOT: f32 = 6.0;

/// Whether the car you just got into is the missing kept car of its model: the very same vehicle (its unique id), or
/// one that stood on that kept car's own spot (`metres` from it; none: no spot was set).
fn is_the_kept_one(same_vehicle: bool, metres: Option<f32>) -> bool {
    same_vehicle || metres.is_some_and(|m| m < OWN_SPOT)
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
    /// Vehicles of no kept model standing still near the spots (seen in the same place 3 s apart): spots they are
    /// on are taken, so a kept car parks on another one (2026-12-09: the game parks your Ganado on a kept spot).
    strangers: Vec<Vec3>,
    /// Kept cars taken this run and when: looked at for 20 s, set upright if they end up on a side or roof.
    settling: Vec<(Guid, Instant, bool)>,
    /// The last look at those vehicles, and when the next one is due.
    last_look: Vec<Vec3>,
    next_look: Option<Instant>,
    /// Since when you have been near the safehouse spots (parking waits a few seconds: the game's own cars there
    /// stream in after you arrive, 2026-12-09).
    near_since: Option<Instant>,
    coming: Option<Coming>,
    /// Cars that could not come this run (not left to retry for ever).
    failed: Vec<usize>,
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
    /// Cars you got into that are not kept ones: never taken for one, wherever you leave them (Keep still keeps them).
    others: Vec<Guid>,
}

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
fn is_bike(model: u64) -> bool {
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

fn load() -> Vec<KeptCar> {
    let Ok(text) = std::fs::read_to_string(file()) else { return Vec::new() };
    text.lines()
        .filter_map(|line| {
            let p: Vec<&str> = line.split('\t').collect();
            let model = u64::from_str_radix(p.first()?.trim_start_matches("0x"), 16).ok()?;
            let n = |i: usize| p.get(i).and_then(|v| v.trim().parse::<f32>().ok());
            let parts = p
                .get(5)
                .map(|v| v.split(',').filter_map(|h| u32::from_str_radix(h.trim(), 16).ok()).collect())
                .unwrap_or_default();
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
            })
        })
        .take(MOST)
        .collect()
}

fn save(cars: &[KeptCar]) {
    let path = file();
    let _ = std::fs::create_dir_all(path.parent().unwrap_or(&path));
    let Ok(mut out) = std::fs::File::create(&path) else {
        tracing::warn!(path = %path.display(), "mod menu: kept cars: cannot write");
        return;
    };
    for c in cars {
        let parts: Vec<String> = c.parts.iter().map(|k| format!("{k:08x}")).collect();
        let _ = writeln!(
            out,
            "0x{:016X}\t{:.2}\t{:.2}\t{:.2}\t{:.2}\t{}{}",
            c.model,
            c.at.x,
            c.at.y,
            c.at.z,
            c.heading,
            parts.join(","),
            c.last.map_or(String::new(), |(p, h)| format!("\t{:.2}\t{:.2}\t{:.2}\t{:.3}", p.x, p.y, p.z, h))
        );
    }
}

fn distance(a: Vec3, b: Vec3) -> f32 {
    ((a.x - b.x).powi(2) + (a.y - b.y).powi(2) + (a.z - b.z).powi(2)).sqrt()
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
        // A registered car belongs to the game's garage, which moves it itself: keeping it too would make the two
        // fight over it. The game's register sets bool tag 97028177 on it (2026-12-17, Futo, Blazer, Akane).
        if natives::has(natives::DECOR_GET_BOOL) {
            let registered: bool = native!(natives::DECOR_GET_BOOL, car, 97_028_177i32);
            if registered {
                return Err("This car is registered: the game keeps it in its garage".into());
            }
        }
        let model: u64 = native!(natives::GET_ENTITY_MODEL, car);
        let (at, heading) = place_of(car).ok_or("Could not read where the car is")?;
        let parts = requests::parts(car).unwrap_or_default();
        let cars = self.cars();
        if let Some(c) = cars.iter_mut().find(|c| c.car == Some(car)) {
            (c.at, c.heading, c.parts) = (at, heading, parts);
        } else {
            if cars.len() >= MOST {
                return Err(format!("You keep {MOST} cars already: forget one first"));
            }
            cars.push(KeptCar { model, at, heading, car: Some(car), seen: true, parts, last: None, ridden: false });
        }
        let count = cars.len();
        save(cars);
        self.others.retain(|o| *o != car);
        // Known by its unique id from now on (after a mod reload it is found by that, not by its model).
        if let Some(i) = self.cars().iter().position(|c| c.car == Some(car)) {
            self.remember_id(i, car);
        }
        make_yours(car);
        Ok(format!("Kept: it comes back right here every time you load in ({count} kept)"))
    }

    /// Makes the spots of the cars and bikes within `radius` of `me` the kept cars' parking slots (found with the
    /// game's closest-vehicle lookup on a grid; one well above you, on a roof, is left out). The vehicles themselves
    /// are not kept: kept car 1 goes to slot 1, and so on, nearest to you first.
    pub(super) fn slots_from_around(&mut self, me: Guid, radius: f32) -> Result<String, String> {
        let (at, _) = place_of(me).ok_or("Could not read where you are")?;
        // Every vehicle within `radius` of you, from the game's vehicle pool (the closest-vehicle lookup this used
        // found nothing, so no slots were ever saved: 2026-12-08). Not one parked on a roof (3 m above you or more).
        let found: Vec<Guid> = super::seen::pool_vehicles()
            .into_iter()
            .filter(|(_, vat, _)| distance(*vat, at) <= radius && vat.z < at.z + 3.0)
            .filter_map(|(_, _, object)| requests::guid_of(object))
            .collect();
        tracing::info!(found = found.len(), "mod menu: parking slots: vehicles around you");
        // Every kept car standing here: where it stands is its spot from now on (the one button saves them all).
        let mut set = 0;
        for v in &found {
            let model: u64 = native!(natives::GET_ENTITY_MODEL, *v);
            let Some((p, h)) = place_of(*v) else { continue };
            // The kept car itself; else (it is not out) one of its model, each kept car taken once. Matching by model
            // alone (2026-12-20) tied a second car of a kept model to the kept one, so it could never be kept itself.
            let parked = self.parked.clone();
            let others = self.others.clone();
            let cars = self.cars();
            let own = (0..cars.len()).find(|&i| cars[i].car == Some(*v));
            if own.is_none() && others.contains(v) {
                continue;
            }
            let Some(i) = own.or_else(|| {
                (0..cars.len()).find(|&i| {
                    let k = &cars[i];
                    k.model == model && !parked.contains(&i) && k.car.is_none_or(|c| !exists(c))
                })
            }) else {
                continue;
            };
            if own.is_none() && found.iter().any(|w| self.cars()[i].car == Some(*w)) {
                continue;
            }
            let k = &mut self.cars()[i];
            (k.at, k.heading, k.car) = (p, h, Some(*v));
            self.parked.push(i);
            self.remember_id(i, *v);
            set += 1;
        }
        if set > 0 {
            let cars = self.cars().clone();
            save(&cars);
        }
        tracing::info!(set, "mod menu: parking slots: kept cars here keep these spots");
        let mut slots: Vec<Slot> = found
            .into_iter()
            .filter_map(|v| {
                let model: u64 = native!(natives::GET_ENTITY_MODEL, v);
                place_of(v).map(|(p, h)| Slot { at: p, heading: h, bike: is_bike(model) })
            })
            .collect();
        slots.sort_by(|a, b| distance(a.at, at).total_cmp(&distance(b.at, at)));
        slots.truncate(MOST);
        if slots.is_empty() {
            return Err("No vehicles around you to take the spots of".into());
        }
        let path = slots_file();
        let _ = std::fs::create_dir_all(path.parent().unwrap_or(&path));
        let text: String = slots
            .iter()
            .map(|s| format!("{:.2} {:.2} {:.2} {:.3} {}
", s.at.x, s.at.y, s.at.z, s.heading, if s.bike { "bike" } else { "car" }))
            .collect();
        std::fs::write(&path, text).map_err(|_| "Could not save the slots".to_owned())?;
        let bikes = slots.iter().filter(|s| s.bike).count();
        let cars = slots.len() - bikes;
        self.slots = Some(slots);
        Ok(format!("Spots saved: {set} kept cars on their spots, {cars} car and {bikes} bike slots"))
    }

    /// Forgets the car you are in (by its handle this run, or the kept car of its model nearest to it).
    pub(super) fn forget(&mut self, car: Guid) -> Result<String, String> {
        let model: u64 = native!(natives::GET_ENTITY_MODEL, car);
        let here = place_of(car).map(|(at, _)| at);
        let cars = self.cars();
        let at = cars.iter().position(|c| c.car == Some(car)).or_else(|| {
            let here = here?;
            cars.iter()
                .enumerate()
                .filter(|(_, c)| c.model == model && distance(c.at, here) < 15.0)
                .min_by(|a, b| distance(a.1.at, here).total_cmp(&distance(b.1.at, here)))
                .map(|(i, _)| i)
        });
        let at = at.ok_or("This car is not one you keep")?;
        cars.remove(at);
        save(cars);
        // The lists that go by place in the list follow (a later car would answer to the wrong id).
        self.parked = self.parked.iter().filter_map(|i| moved_up(*i, at)).collect();
        let live = self.live_ids();
        *live = live.iter().filter_map(|(i, id)| moved_up(*i, at).map(|i| (i, *id))).collect();
        self.save_live();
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

    /// Kept car `i` beside you (`at`, `heading`: 5 m to your right): the one out is moved, else it is made there.
    /// Its parking spot stays as it is.
    pub(super) fn bring_here(&mut self, i: usize, at: Vec3, heading: f32) -> Result<String, String> {
        if i >= self.cars().len() {
            return Err("No such kept car".into());
        }
        let side = heading - std::f32::consts::FRAC_PI_2;
        let spot = Vec3 { x: at.x - side.sin() * 5.0, y: at.y + side.cos() * 5.0, z: at.z + 0.5, w: 0.0 };
        if let Some(car) = self.cars()[i].car.filter(|c| exists(*c)) {
            super::put(car, spot, heading);
            let _placed: bool = native!(natives::PLACE_ENTITY_ON_GROUND_PROPERLY, car, false);
            let () = native!(natives::ACTIVATE_PHYSICS, car);
            if !self.parked.contains(&i) {
                self.parked.push(i);
            }
            return Ok("It's here".into());
        }
        if self.coming.is_some() {
            return Err("Wait: a car is on its way".into());
        }
        self.summon = Some((i, spot, heading));
        self.failed.retain(|&f| f != i);
        Ok("Bringing it: a moment".into())
    }

    /// How many parking slots are saved.
    pub(super) fn slot_count(&self) -> usize {
        self.slots.as_ref().map_or(0, Vec::len)
    }

    /// Every kept car: a stable key (model and kept spot) and its car in the world, if out. For the trunks.
    pub(super) fn trunk_cars(&mut self) -> Vec<(String, Option<Guid>)> {
        self.cars().iter().map(|k| (format!("{:016x}@{:.0},{:.0}", k.model, k.at.x, k.at.y), k.car)).collect()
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
        self.follow_parts(me, now);
        let mine = place_of(me).map(|(at, _)| at);
        self.bring(now, mine);
    }

    /// Every 3 s: the vehicles of no kept model standing in the same place as 3 s before.
    fn look_for_strangers(&mut self, now: Instant) {
        if self.next_look.is_some_and(|t| now < t) {
            return;
        }
        self.next_look = Some(now + Duration::from_secs(3));
        let models: Vec<u64> = self.cars().iter().map(|k| k.model).collect();
        let here: Vec<Vec3> = super::seen::pool_vehicles()
            .into_iter()
            .filter(|(m, _, _)| !models.contains(m))
            .map(|(_, at, _)| at)
            .collect();
        let still: Vec<Vec3> =
            here.iter().copied().filter(|a| self.last_look.iter().any(|b| distance(*a, *b) < 0.3)).collect();
        if still.len() != self.strangers.len() {
            tracing::debug!(count = still.len(), "mod menu: kept cars: other vehicles standing still");
        }
        self.strangers = still;
        self.last_look = here;
    }

    /// Whether another vehicle (not a kept model) stands on `spot`.
    fn taken_by_stranger(&self, spot: Vec3) -> bool {
        self.strangers.iter().any(|s| distance(*s, spot) < BLOCKED)
    }

    /// Every 2 s: a car of a kept model standing near you that the game brought itself (its own saved car, loaded
    /// without our mods) becomes the kept one, with the saved parts fitted, so you never have to sit in it first.
    /// Found in the game's vehicle pool (memory reads), then picked up with the closest-vehicle lookup for that model.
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
        // A kept car standing on its own spot that another car (one the game brought late) now stands on: parked
        // again, which takes it to a free slot.
        let blocked: Vec<usize> = self
            .cars()
            .clone()
            .iter()
            .enumerate()
            .filter(|(i, k)| {
                self.parked.contains(i)
                    && k.car.is_some_and(|c| place_of(c).is_some_and(|(p, _)| distance(p, k.at) < 2.0))
                    && self.taken_by_stranger(k.at)
            })
            .map(|(i, _)| i)
            .collect();
        for i in blocked {
            // Only when parking again would take it somewhere else: with no other free slot it came back to the same
            // spot, so it was un-parked and parked again every 2 s (2026-12-20, a car beside it within BLOCKED).
            let here = self.cars()[i].car.and_then(place_of).map(|(p, _)| p);
            let moves = self.set_spot(i).zip(here).is_some_and(|((s, _), p)| distance(s, p) > 2.0);
            if !moves {
                continue;
            }
            tracing::info!(at = i, "mod menu: kept car: another car stands on its spot: moved to a free slot");
            self.parked.retain(|p| *p != i);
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
        let Some((mine, _)) = place_of(me) else { return };
        let missing: Vec<usize> = (0..self.cars().len())
            .filter(|&i| Some(i) != coming && self.cars()[i].car.is_none_or(|k| !exists(k)))
            .collect();
        if missing.is_empty() {
            return;
        }
        let around = super::seen::pool_vehicles();
        for at in missing {
            let model = self.cars()[at].model;
            // Its own car first, by its unique id.
            if let Some(car) = self.by_id(at) {
                self.take(at, car);
                continue;
            }
            // Asked for beside you: it is being made there, a parked car of its model there is somebody else's.
            if self.summon.is_some_and(|(s, _, _)| s == at) {
                continue;
            }
            let out = self.not_these();
            let range = self.search_range(at);
            // Only a car standing still on (or by) this kept car's own parking spot: the game's own copy of it. Never
            // traffic of the same model passing you (2026-12-17: a driven Jugular became the kept one, its marker and
            // distance followed a stranger's car).
            let Some((home, _)) = self.slot(at).filter(|(h, _)| distance(*h, mine) < ADOPT_RANGE) else { continue };
            for (_, _, object) in around.iter().filter(|(m, spot, _)| *m == model && distance(*spot, home) < range) {
                let Some(car) = requests::guid_of(*object).filter(|c| !out.contains(c)) else { continue };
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
                self.remember_id(at, car);
                self.park(at, car);
                tracing::info!(at, fitted, "mod menu: kept car: the game brought one of its model, it is the kept one now");
                break;
            }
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
        let missing: Vec<usize> = (0..self.cars().len())
            .filter(|&i| {
                let c = &self.cars()[i];
                c.model == model && Some(i) != coming && c.car.is_none_or(|k| !exists(k))
            })
            .collect();
        let here = place_of(car).map(|(p, _)| p);
        let by_id = missing.iter().copied().find(|&i| self.by_id(i) == Some(car));
        let from_spot = |k: &Kept, i: usize| {
            let asked = k.summon.is_some_and(|(s, _, _)| s == i);
            k.set_spot(i).filter(|_| !asked).zip(here).map(|((s, _), h)| distance(s, h))
        };
        let found = by_id.or_else(|| missing.iter().copied().find(|&i| is_the_kept_one(false, from_spot(self, i))));
        let Some(at) = found else {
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
        self.remember_id(at, car);
        tracing::info!(at, by_id = by_id.is_some(), "mod menu: kept car: you are in it");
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
        let mut changed = false;
        let riding: Guid = native!(natives::GET_VEHICLE_PED_IS_IN, me, false);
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
            if c.ridden
                && let Some(parts) = requests::parts(car)
                && !parts.is_empty()
                && parts != c.parts
            {
                tracing::info!(was = c.parts.len(), now = parts.len(), "mod menu: kept car: parts changed, saved");
                c.parts = parts;
                changed = true;
            }
        }
        if changed {
            let cars = self.cars().clone();
            save(&cars);
        }
    }

    /// Where kept car `i` parks on load: its safehouse parking slot (Set parking slots here), else its own kept spot
    /// if that is at the safehouse, else the row beside the game's parked car there. Never a spot away from the
    /// safehouse (the user's design, 2026-12-08). A car kept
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
        // 1. Its slot at the safehouse, when free (the user's rule, 2026-12-17): the saved slot it was set on, else a
        //    free slot handed out in order to the cars without one. Another car standing on a slot makes it taken.
        if let Some(slots) = self.slots.as_ref() {
            let bike = is_bike(me.model);
            let on = |k: &KeptCar| slots.iter().find(|s| distance(s.at, k.at) < 2.0).map(|s| s.at);
            if let Some(s) = slots.iter().find(|s| s.bike == bike && distance(s.at, me.at) < 2.0) {
                if !self.taken_by_stranger(s.at) {
                    return Some(up(s.at, s.heading));
                }
            } else {
                let owned: Vec<Vec3> = cars.iter().filter_map(on).collect();
                let free: Vec<&Slot> = slots
                    .iter()
                    .filter(|s| s.bike == bike && owned.iter().all(|o| distance(*o, s.at) > 2.0) && !self.taken_by_stranger(s.at))
                    .collect();
                let nth = cars[..i].iter().filter(|k| is_bike(k.model) == bike && on(k).is_none()).count();
                if let Some(slot) = free.get(nth) {
                    return Some(up(slot.at, slot.heading));
                }
            }
        }
        // 2. No free slot for it: where you last left it, if you drove it.
        if let Some((at, heading)) = me.last {
            return Some(up(at, heading));
        }
        // 2b. Where it was kept, if nothing else stands there.
        if let Some((at, heading)) = own(me).filter(|(at, _)| !self.taken_by_stranger(*at)) {
            return Some(up(at, heading));
        }
        // 3. The row beside the game's parked car (only used to spawn a missing car, never to move one).
        let (at, heading) = self.home?;
        let side = heading + std::f32::consts::FRAC_PI_2;
        let far = 4.0 * (i + 1) as f32;
        Some((Vec3 { x: at.x - side.sin() * far, y: at.y + side.cos() * far, z: at.z + 0.5, w: 0.0 }, heading))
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
                // SAFETY: the script thread, the model loaded; the function was checked at start.
                match unsafe { requests::vehicle(kept.model, spot, heading) } {
                    1 => {}
                    5 => self.coming = Some(Coming { at, asked: now, made: true }),
                    _ => self.give_up(at, "could not spawn"),
                }
                return;
            }
            let range = self.search_range(at);
            if let Some(car) = self.standing(kept.model, spot, range) {
                self.take(at, car);
                let () = native!(natives::RELEASE_MODEL, kept.model);
                self.coming = None;
            } else if now - asked > Duration::from_secs(15) {
                // Asked once and never seen: not asked again this run (a second request makes a second car).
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
        let cars = self.cars();
        let next = (0..count).find(|&i| cars[i].car.is_none() && !failed.contains(&i) && near[i]);
        if let Some(at) = next {
            let model = self.cars()[at].model;
            // Its own car, by its unique id (still out after a reload): taken back, never a second one made, and
            // any other copy of it on the spot deleted.
            if let Some(car) = self.by_id(at) {
                self.take(at, car);
                if let Some((spot, _)) = self.slot(at) {
                    self.delete_copies(model, spot, car);
                }
                return;
            }
            // One of that model already standing there (the game's own, a new game process): taken over.
            // (Not when asked for beside you: a car of its model there is somebody else's.)
            let range = self.search_range(at);
            if self.summon.is_none_or(|(s, _, _)| s != at)
                && let Some((spot, _)) = self.slot(at)
                && let Some(car) = self.standing(model, spot, range)
            {
                self.take(at, car);
                return;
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
        let Some((spot, heading)) = self.set_spot(at) else {
            self.parked.push(at);
            return;
        };
        let me = super::player();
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
        // On its wheels on the ground: a car put 0.3 m up stayed hanging there (2026-12-09, "floating").
        let placed: bool = native!(natives::PLACE_ENTITY_ON_GROUND_PROPERLY, car, false);
        let () = native!(natives::ACTIVATE_PHYSICS, car);
        upright(car);
        let z = place_of(car).map_or(0.0, |(p, _)| p.z);
        tracing::info!(at, placed, z, "mod menu: kept car: set on the ground");
        self.parked.push(at);
    }

    /// Every other vehicle of `model` within 30 m of `spot` but `keep`: deleted.
    fn delete_copies(&mut self, model: u64, spot: Vec3, keep: Guid) {
        // Never another kept car of the same model (two kept cars may share a model).
        let kept = self.not_these();
        let others: Vec<Guid> = super::seen::pool_vehicles()
            .into_iter()
            .filter(|(m, at, _)| *m == model && distance(*at, spot) < COPY_RANGE)
            .filter_map(|(_, _, object)| requests::guid_of(object))
            .filter(|g| *g != keep && !kept.contains(g))
            .collect();
        let gone = others.iter().filter(|c| super::delete_vehicle(**c)).count();
        if !others.is_empty() {
            tracing::info!(found = others.len(), gone, "mod menu: kept car: copies of it deleted");
        }
    }

    /// A vehicle of `model` within `range` of `spot` that isn't another kept car's, nearest first, found in the
    /// game's vehicle pool (the closest-vehicle native never found these cars). Copies of it right on the spot
    /// (duplicates from earlier runs) are deleted.
    fn standing(&mut self, model: u64, spot: Vec3, range: f32) -> Option<Guid> {
        let out = self.not_these();
        let mut here: Vec<(f32, Guid)> = super::seen::pool_vehicles()
            .into_iter()
            .filter(|(m, at, _)| *m == model && distance(*at, spot) < range)
            .filter_map(|(_, at, object)| requests::guid_of(object).map(|g| (distance(at, spot), g)))
            .filter(|(_, g)| !out.contains(g))
            .collect();
        here.sort_by(|a, b| a.0.total_cmp(&b.0));
        let (_, car) = *here.first()?;
        let extra: Vec<Guid> = here.iter().skip(1).filter(|(d, _)| *d < DUPLICATE).map(|(_, g)| *g).collect();
        for copy in &extra {
            super::delete_vehicle(*copy);
        }
        if !extra.is_empty() {
            tracing::info!(deleted = extra.len(), "mod menu: kept car: copies on its spot deleted");
        }
        Some(car)
    }

    /// Deletes every vehicle of a kept model within 60 m of its spot or of you but the kept one and the one you're in;
    /// how many went, and how many the game kept. Each step is logged.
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
            // With no kept one out, the one on its spot stays as the kept car; none there: which of them is a copy
            // and which somebody else's can't be told, so they are left alone.
            if keep.is_none() {
                let range = self.search_range(i);
                match copies.iter().position(|(d, g)| *d < range && !self.others.contains(g)) {
                    Some(n) => {
                        let (_, first) = copies.remove(n);
                        self.take(i, first);
                    }
                    None => continue,
                }
            }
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
        let id = super::seen::pool_vehicles_with_ids()
            .into_iter()
            .find(|(_, _, object, _)| requests::guid_of(*object) == Some(car))
            .map(|(_, _, _, id)| id);
        if let Some(id) = id {
            let live = self.live_ids();
            live.retain(|(i, _)| *i != at);
            live.push((at, id));
            self.save_live();
        }
    }

    /// `car` becomes kept car `at`: made yours, its saved parts fitted, and (once per load) moved onto its parking
    /// slot unless you're in it.
    fn take(&mut self, at: usize, car: Guid) {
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
        tracing::info!(at, fitted, "mod menu: kept car: found on its spot, it is the kept one");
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
        // Somebody else's car of the same model, far from the kept car's spot, or with no spot set.
        assert!(!is_the_kept_one(false, Some(2800.0)));
        assert!(!is_the_kept_one(false, Some(15.0)));
        assert!(!is_the_kept_one(false, None));
        // The kept car itself, wherever it is; the game's copy on its spot.
        assert!(is_the_kept_one(true, None));
        assert!(is_the_kept_one(true, Some(2800.0)));
        assert!(is_the_kept_one(false, Some(1.0)));
    }

    #[test]
    fn forgetting_a_car_moves_the_later_ones_up() {
        assert_eq!([0, 1, 2, 3].map(|i| moved_up(i, 1)), [Some(0), None, Some(1), Some(2)]);
    }
}
