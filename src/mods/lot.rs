//! What the parking bays on the ground ([`crate::bays`]) need from the game: the camera, the saved spots around you, how
//! big each car is, where the ground is, and what stands in front of it. Only asked while Set parking slots here is
//! picked. Everything here is optional: without one of these commands nothing is drawn on the ground.

use std::collections::HashMap;
use std::time::{Duration, Instant};

use super::kept::{Kept, Spot};
use super::lamps::{Lamps, Mine};
use super::natives::{self, Guid, Vec3, native};
use super::{exists, joaat, place_of, read, requests, seen, vehicle_of};
use crate::bays::{Bay, Eye, JOINTS, Lot, Solid, V3, car_shape, person_of, person_shape};

/// Spots nearer to you than this are shown.
const AROUND: f32 = 50.0;
/// Vehicles nearer to you than this hide the ground behind them.
const HIDING: f32 = 60.0;
/// People nearer to you than this hide it too, this many at most.
const PEOPLE_NEAR: f32 = 25.0;
const PEOPLE: usize = 10;
/// How often the vehicles and people around are listed again (where they are is asked every time).
const LIST: Duration = Duration::from_millis(500);
/// While the camera cannot be read the picture is drawn as seen from where it was, this long at most.
const HOLD: Duration = Duration::from_millis(250);
/// Spots whose ground is looked for in one frame.
const AT_ONCE: usize = 3;

/// The low and the high corner of a model's box, from its middle: x right, y front, z up.
type Size = [Vec3; 2];

pub(super) fn usual(bike: bool) -> Size {
    if bike {
        [Vec3::new(-0.35, -1.05, -0.5), Vec3::new(0.35, 1.05, 0.6)]
    } else {
        [Vec3::new(-0.97, -2.4, -0.6), Vec3::new(0.97, 2.4, 0.75)]
    }
}

fn wide(v: Vec3) -> V3 {
    [f64::from(v.x), f64::from(v.y), f64::from(v.z)]
}

/// Where the ground of a spot is, and how it rises to the front and to the right.
#[derive(Clone, Copy, Debug, PartialEq)]
struct Ground {
    z: f32,
    slope: [f64; 2],
}

/// The ground under a spot whose car's middle was at height `z`, from the heights found at its middle, front, back,
/// right and left (`long` and `wide` apart). A height that cannot be this spot's floor (a roof, a floor below, a car) does not
/// count; with none that does, the floor is where the car's own box ends.
fn floor(z: f32, low: f32, found: [Option<f32>; 5], long: f32, wide: f32) -> (Ground, bool) {
    let good = found.map(|f| f.filter(|f| f.is_finite() && (z - 1.8..z - 0.1).contains(f)));
    let guess = z + low.clamp(-1.3, -0.25);
    let Some(mid) = good[0].or_else(|| good.iter().flatten().copied().reduce(f32::min)) else {
        return (Ground { z: guess, slope: [0.0; 2] }, false);
    };
    // Steeper than a ramp: a kerb or a step under one end, not a slope.
    let rise = |a: Option<f32>, b: Option<f32>, far: f32| match (a, b) {
        (Some(a), Some(b)) if (a - b).abs() < 0.3 * far => f64::from((a - b) / far),
        _ => 0.0,
    };
    (Ground { z: mid, slope: [rise(good[1], good[2], long), rise(good[3], good[4], wide)] }, true)
}

pub(super) fn ground_at(at: Vec3) -> Option<f32> {
    let (mut z, mut up) = (0f32, Vec3::default());
    let found: bool = native!(natives::GET_GROUND_Z, at, &raw mut z, &raw mut up);
    found.then_some(z)
}

/// Why there is no word from the game about the camera, or not all of it.
#[derive(Clone, Copy, Debug, PartialEq)]
enum Blind {
    /// The commands are not there.
    Commands,
    /// What it says about the camera makes no sense.
    Camera,
}

/// The camera, with the game's own word for where four places are on the screen (`seen`: `None` when it has none for one of them).
fn eye() -> Result<Eye, Blind> {
    let have = [natives::RENDERED_CAM_COORD, natives::RENDERED_CAM_ROT, natives::RENDERED_CAM_FOV, natives::SCREEN_COORD_FROM_WORLD];
    if !have.into_iter().all(natives::has) {
        return Err(Blind::Commands);
    }
    let at: Vec3 = native!(natives::RENDERED_CAM_COORD);
    let turn: Vec3 = native!(natives::RENDERED_CAM_ROT, 2i32);
    let lens: f32 = native!(natives::RENDERED_CAM_FOV);
    let mut eye = Eye { at: wide(at), turn: wide(turn), lens: f64::from(lens), seen: None };
    if !eye.sane() {
        return Err(Blind::Camera);
    }
    let mut seen = [[0.0; 2]; 4];
    for (s, t) in seen.iter_mut().zip(eye.tests()) {
        // Room for more than one number: the game may write past the first.
        let (mut x, mut y) = ([0f32; 4], [0f32; 4]);
        let place = Vec3::new(t[0] as f32, t[1] as f32, t[2] as f32);
        let on: bool = native!(natives::SCREEN_COORD_FROM_WORLD, place, x.as_mut_ptr(), y.as_mut_ptr());
        if !on {
            return Ok(eye);
        }
        *s = [f64::from(x[0]), f64::from(y[0])];
    }
    eye.seen = Some(seen);
    Ok(eye)
}

/// The people the game knows are around `me`: GET_PED_NEARBY_PEDS writes a pointer to its own array ({type, ?, count, ?,
/// element type}, then 16-byte references; as Persistent Bodyguard reads it, in game since 2026-12-02).
fn people_near(me: Guid) -> Vec<Guid> {
    if !natives::has(natives::GET_PED_NEARBY_PEDS) {
        return Vec::new();
    }
    let mut buf = [0u64; 8];
    let () = native!(natives::GET_PED_NEARBY_PEDS, me, buf.as_mut_ptr(), -1i32);
    let array = buf[0] as usize;
    let word = |b: &[u8]| u64::from_le_bytes([b[0], b[1], b[2], b[3], b[4], b[5], b[6], b[7]]);
    let Some(count) = (array != 0).then(|| super::read_u64(array + 16)).flatten().filter(|n| *n <= 512) else { return Vec::new() };
    (0..count as usize)
        .filter_map(|i| read::<16>(array + 0x28 + i * 16))
        .filter_map(|b| Guid { low: word(&b[..8]), high: word(&b[8..]) }.some())
        .collect()
}

/// Somebody who may stand before the ground: the numbers of their joints, once they are known.
struct Somebody {
    ped: Guid,
    joints: Option<[i32; JOINTS.len()]>,
}

impl Somebody {
    fn of(ped: Guid) -> Somebody {
        let have = natives::has(natives::GET_ENTITY_BONE_INDEX_BY_NAME) && natives::has(natives::GET_WORLD_POSITION_OF_ENTITY_BONE);
        let joints = have.then(|| JOINTS.map(|name| -> i32 { native!(natives::GET_ENTITY_BONE_INDEX_BY_NAME, ped, joaat(name)) }));
        Somebody { ped, joints: joints.filter(|j| j.iter().all(|i| *i >= 0)) }
    }

    /// Their body as it is now, at `at`.
    fn body(&self, at: Vec3) -> Vec<Solid> {
        let joints = self.joints.map(|j| j.map(|i| -> Vec3 { native!(natives::GET_WORLD_POSITION_OF_ENTITY_BONE, self.ped, i) }));
        match joints.filter(|j| j.iter().all(|p| p.finite() && p.far(at) < 3.0)) {
            Some(j) => person_of(&j.map(wide)),
            None => person_shape(wide(at)),
        }
    }
}

#[derive(Default)]
pub(super) struct Lots {
    /// The vehicles around you, and the box of each.
    cars: Vec<(Guid, Size)>,
    /// The people around you who are on foot, and you.
    people: Vec<Somebody>,
    listed: Option<Instant>,
    sizes: HashMap<u64, Size>,
    /// The ground of each spot seen since the row was picked, by where the spot is.
    ground: Vec<(Vec3, Ground)>,
    /// The camera when the game last had a word for all four places, or when it was last read; whether it ever had one.
    last: Option<(Eye, Instant)>,
    checked: bool,
    /// Pictures since the row was picked with no word for a place, and with no camera at all.
    blind: [u32; 2],
    /// Whether there are bays around you.
    here: bool,
    /// The game's lamps under your cars on the bays.
    pub(super) lamps: Lamps,
}

impl Lots {
    /// The row is not picked (any more): the ground is looked for again the next time.
    pub(super) fn close(&mut self) {
        self.ground.clear();
        self.cars.clear();
        self.people.clear();
        self.listed = None;
        if self.blind != [0; 2] {
            tracing::info!(no_word = self.blind[0], no_camera = self.blind[1], "parking bays: pictures in which the camera could not be read in full");
        }
        (self.last, self.blind, self.here) = (None, [0; 2], false);
        self.lamps.close();
    }

    /// Whether there were bays around you when they were last looked for.
    pub(super) fn here(&self) -> bool {
        self.here
    }

    /// Your cars: where each is now, and its corners. The box of a model is known from the list of the vehicles around.
    fn mine(&self, cars: Vec<Guid>) -> Vec<Mine> {
        let one = |car: Guid| {
            let (at, heading) = place_of(car).filter(|_| exists(car))?;
            let model: u64 = native!(natives::GET_ENTITY_MODEL, car);
            let [low, high] = self.sizes.get(&model).copied().unwrap_or_else(|| usual(super::kept::is_bike(model)));
            let Solid::Car { points, .. } = car_shape(wide(at), f64::from(heading), wide(low), wide(high)) else { return None };
            Some((at, points))
        };
        cars.into_iter().map(|car| (car, one(car))).collect()
    }

    /// The camera for this picture. A picture without it, or without the game's word for where things are on the screen, must
    /// not blink: in the game that happened for one to four pictures at a time (2026-12-30).
    fn eye(&mut self, now: Instant) -> Option<Eye> {
        let read = eye();
        let bad = match &read {
            Ok(e) if e.seen.is_some() => {
                self.checked = true;
                self.last = Some((*e, now));
                return Some(*e);
            }
            Ok(_) => 0,
            Err(_) => 1,
        };
        self.blind[bad] += 1;
        if self.blind[bad] <= 3 {
            tracing::info!(?read, held = ?self.last.map(|(_, t)| now - t), "parking bays: the camera could not be read in full");
        }
        match read {
            // The game's word only makes our own reckoning exact.
            Ok(e) if self.checked => Some(e),
            Err(Blind::Commands) => None,
            _ => self.last.filter(|(_, t)| now - *t < HOLD).map(|(e, _)| e),
        }
    }

    /// Lights your cars on the bays around you. The bays as they look now; `None`: nothing to paint.
    pub(super) fn look(&mut self, ped: Guid, kept: &Kept, now: Instant) -> Option<Lot> {
        let place = place_of(ped);
        let spots = place.map(|(me, _)| kept.spots(me, AROUND)).unwrap_or_default();
        self.here = !spots.is_empty();
        let (me, _) = place.filter(|_| self.here)?;
        if self.listed.is_none_or(|t| now - t > LIST) {
            self.listed = Some(now);
            self.list(ped, me);
        }
        let mut looked = 0;
        let mut bays: Vec<Bay> = spots.iter().filter_map(|s| self.bay(s, &mut looked)).collect();
        // The lamps first: they need neither the camera nor the other cars.
        let riding = vehicle_of(ped);
        let mine = self.mine(kept.yours(riding));
        self.lamps.shine(me, &mut bays, &mine, now);

        let eye = self.eye(now)?;
        let mut solids = Vec::with_capacity(self.cars.len() + 1);
        for (car, [low, high]) in &self.cars {
            let Some((at, heading)) = place_of(*car).filter(|_| exists(*car)) else { continue };
            let within = inside(eye.at, at, heading, low, high);
            // You look out of it: everything would be drawn over its inside.
            if within && riding == Some(*car) {
                return None;
            }
            let yours = mine.iter().any(|(m, _)| m == car);
            solids.push(car_shape(wide(at), f64::from(heading), wide(*low), wide(*high)).whose(yours, within));
        }
        for one in &self.people {
            let Some((at, _)) = place_of(one.ped).filter(|_| exists(one.ped)) else { continue };
            // Not one you look out of.
            if (eye.at[0] - f64::from(at.x)).hypot(eye.at[1] - f64::from(at.y)) > 0.6 {
                solids.extend(one.body(at));
            }
        }
        Some(Lot { eye, bays, solids })
    }

    /// The vehicles around `me` and how big they are, and the people on foot.
    fn list(&mut self, ped: Guid, me: Vec3) {
        let mut near: Vec<(f32, Guid)> = people_near(ped)
            .into_iter()
            .filter(|p| *p != ped && exists(*p))
            .filter_map(|p| Some((place_of(p)?.0.far(me), p)))
            .filter(|(far, _)| *far < PEOPLE_NEAR)
            .collect();
        near.sort_by(|a, b| a.0.total_cmp(&b.0));
        near.truncate(PEOPLE);
        self.people = std::iter::once(ped).chain(near.into_iter().map(|(_, p)| p)).filter(|p| vehicle_of(*p).is_none()).map(Somebody::of).collect();
        self.cars.clear();
        for v in seen::pool_vehicles_and_sizes() {
            if let Some(size) = v.size {
                self.sizes.insert(v.model, size);
            }
            if v.at.far(me) < HIDING
                && let Some(car) = requests::guid_of(v.object)
            {
                self.cars.push((car, v.size.unwrap_or_else(|| usual(super::kept::is_bike(v.model)))));
            }
        }
    }

    fn bay(&mut self, s: &Spot, looked: &mut usize) -> Option<Bay> {
        let known = s.model.and_then(|m| self.sizes.get(&m)).copied();
        let [low, high] = known.unwrap_or_else(|| usual(s.bike));
        let (long, wide_) = if s.model.is_some() {
            ((high.y - low.y + 0.35).clamp(2.2, 14.0), (high.x - low.x + 0.45).clamp(1.1, 4.0))
        } else if s.bike {
            (2.6, 1.3)
        } else {
            (5.0, 2.4)
        };
        let (sin, cos) = s.heading.sin_cos();
        let ahead = |far: f32, side: f32| Vec3::new(s.at.x - sin * far + cos * side, s.at.y + cos * far + sin * side, s.at.z);
        let have = self.ground.iter().find(|(at, _)| at.far(s.at) < 0.05).map(|(_, g)| *g);
        let ground = match have {
            Some(g) => g,
            None if *looked >= AT_ONCE => return None,
            None => {
                *looked += 1;
                let (l, w) = (long * 0.8, wide_ * 0.8);
                let from = |p: Vec3| Vec3 { z: p.z + 0.7, ..p };
                let found = [(0.0, 0.0), (l / 2.0, 0.0), (-l / 2.0, 0.0), (0.0, w / 2.0), (0.0, -w / 2.0)].map(|(f, r)| ground_at(from(ahead(f, r))));
                let (g, real) = floor(s.at.z, low.z, found, l, w);
                tracing::info!(number = s.number, x = s.at.x, y = s.at.y, z = s.at.z, ground = g.z, real, found = ?found, slope = ?g.slope, long, wide = wide_, size_known = known.is_some(), "parking bays: a spot");
                self.ground.push((s.at, g));
                g
            }
        };
        // The box's middle is not always the car's.
        let mid = if known.is_some() { ahead((low.y + high.y) / 2.0, (low.x + high.x) / 2.0) } else { s.at };
        // A finger above the ground, as paint is.
        let at = [f64::from(mid.x), f64::from(mid.y), f64::from(ground.z) + 0.02];
        Some(Bay::new(at, f64::from(s.heading), ground.slope, f64::from(long), f64::from(wide_), s.number))
    }
}

/// Whether `eye` is inside the box of a car at `at`.
fn inside(eye: V3, at: Vec3, heading: f32, low: &Vec3, high: &Vec3) -> bool {
    let (x, y, z) = (eye[0] as f32 - at.x, eye[1] as f32 - at.y, eye[2] as f32 - at.z);
    let (sin, cos) = heading.sin_cos();
    let (right, front) = (x * cos + y * sin, y * cos - x * sin);
    (low.x..high.x).contains(&right) && (low.y..high.y).contains(&front) && (low.z..high.z).contains(&z)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_floor_of_a_spot() {
        let level = [Some(3.1); 5];
        assert_eq!(floor(3.7, -0.6, level, 4.0, 2.0), (Ground { z: 3.1, slope: [0.0; 2] }, true));
        // A ramp: up to the front.
        let (g, real) = floor(3.7, -0.6, [Some(3.1), Some(3.3), Some(2.9), Some(3.1), Some(3.1)], 4.0, 2.0);
        assert!(real && (g.slope[0] - 0.1).abs() < 1e-6 && g.slope[1] == 0.0);
        // The roof of the garage, the floor below, nothing at all: where the car's own box ends.
        for bad in [Some(9.0), Some(-1.0), Some(f32::NAN), None, Some(3.75)] {
            assert_eq!(floor(3.7, -0.6, [bad; 5], 4.0, 2.0), (Ground { z: 3.1, slope: [0.0; 2] }, false), "{bad:?}");
        }
        // A kerb under the front is not a slope; a middle not found is taken from the others.
        let (g, _) = floor(3.7, -0.6, [None, Some(3.5), Some(2.1), Some(3.1), None], 4.0, 2.0);
        assert_eq!((g.slope, g.z), ([0.0; 2], 2.1));
    }

    #[test]
    fn in_and_out_of_a_car() {
        let [low, high] = usual(false);
        let at = Vec3::new(100.0, 50.0, 1.0);
        let west = std::f32::consts::FRAC_PI_2;
        assert!(inside([98.0, 50.0, 1.3], at, west, &low, &high), "in its front, it faces west");
        assert!(!inside([98.0, 50.0, 1.3], at, 0.0, &low, &high), "beside it, it faces north");
        assert!(!inside([100.0, 50.0, 3.0], at, west, &low, &high), "above it");
    }
}
