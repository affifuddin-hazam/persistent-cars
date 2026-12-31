//! The game's own lamps under your cars on the parking bays, while Set parking slots here is picked: real light on the ground and
//! on what is near, asked for again every picture. Where they hang and their colours: [`crate::bays::lamps`]. How bright
//! follows the time of day, times a step of your own (the left key; one for daylight, one for the dark), kept in
//! `parking-light.txt`. Step 0: no lamps, the light is painted.
//!
//! A lamp that is not asked for in a picture is out in it, so nothing here waits for the camera or for the list of the vehicles
//! around: only for your cars and their bays. (Until 2026-12-30 it did, and the lamps blinked and jumped; they also hung
//! under any car on a saved spot, whoever's it was.)

use super::natives::{self, Guid, Vec3, native};
use super::{read_u32, sound};
use crate::bays::{self, Bay, Lamp};
use std::time::{Duration, Instant};

/// The brightest step. The middle one is what we think is right; each is three times the one before.
pub(super) const MOST: usize = 5;
const MIDDLE: usize = 3;

/// Light on the ground just beside a car, in the numbers DRAW_LIGHT_WITH_RANGE takes (its strength, over the distance in metres
/// squared): in the dark (500 at some two or three metres is dim and 5,000 is well lit, as others found in the game), by day in
/// the open, by day under a roof.
const DARK: f64 = 500.0;
const DAY: f64 = 5_000.0;
const ROOF: f64 = 1_000.0;

/// So many lamps in all: the game has room for 384, its own and ours together. A car gets all of its lamps or none.
const LAMPS: usize = 180;
/// A car this near to you is lit, and stays lit until it is this far.
const NEAR: [f32; 2] = [44.0, 48.0];
/// A car that cannot be read for a moment keeps its lamps this long.
const HOLD: Duration = Duration::from_millis(400);

/// The renderer's list of lamps (build 1.0.2.1), only read, for the log: how many are in the one being made, which of the two that
/// is, and how many each had when it was done.
const LIST: usize = 0x88C_D814;
const WHICH: usize = 0x88C_D820;
const DONE: usize = 0x88C_D824;
const ROOM: u32 = 384;

/// How much light there should be beside a car.
fn wanted(day: bool, roof: bool) -> f64 {
    match (day, roof) {
        (false, _) => DARK,
        (true, false) => DAY,
        (true, true) => ROOF,
    }
}

fn path() -> std::path::PathBuf {
    crate::data_dir().join("parking-light.txt")
}

/// The steps kept in the file: in daylight, in the dark.
fn steps_of(text: &str) -> [usize; 2] {
    ["day", "dark"].map(|name| {
        let line = text.lines().filter_map(|l| l.split_once('=')).find(|(n, _)| n.trim().eq_ignore_ascii_case(name));
        line.and_then(|(_, v)| v.trim().parse().ok()).filter(|s| *s <= MOST).unwrap_or(MIDDLE)
    })
}

/// A car of yours and where it is now: its middle and its corners (as in [`bays::Solid::Car`]). `None`: it cannot be read.
pub(super) type Mine = (Guid, Option<(Vec3, Vec<bays::V3>)>);

/// One of your cars with its lamps on.
struct Lit {
    car: Guid,
    /// The middle of the bay it stands on.
    bay: bays::V3,
    lamps: Vec<Lamp>,
    /// How far from you, and when it was last read.
    far: f32,
    read: Instant,
}

/// What happened since the row was picked, for the log: whether the lamps were ever out or moved while nothing else did.
#[derive(Default)]
struct Tally {
    since: Option<Instant>,
    last: Option<Instant>,
    /// Pictures; those in which the lamps were not as in the one before; those with a car on its bay that got none; those in
    /// which a car could not be read and kept its lamps.
    pictures: u32,
    changed: u32,
    out: u32,
    held: u32,
    /// The longest time from one picture to the next; how long all of our own work for the bays and lamps took, and at most.
    longest: Duration,
    work: Duration,
    most_work: Duration,
    /// Our turns that came in the same picture of the renderer as the one before, or a whole one later.
    skipped: u32,
    which: Option<u32>,
    /// How many of our lamps the renderer took: the least and the most; pictures in which it took fewer than asked.
    took: Option<[u32; 2]>,
    refused: u32,
    /// The most lamps its list had before ours, and when it was done; pictures in which it was full.
    before: u32,
    done: u32,
    full: u32,
    was: Vec<Lamp>,
}

#[derive(Default)]
pub(super) struct Lamps {
    /// The steps: in daylight, in the dark. `None`: not read yet.
    steps: Option<[usize; 2]>,
    /// What the world was like when the row was picked: the hour (if it can be read), and whether a roof is above you. Not
    /// looked at again until the next time: the lamps must not change because you walk under something.
    world: Option<(Option<i32>, bool)>,
    lit: Vec<Lit>,
    told: bool,
    tally: Tally,
}

impl Lamps {
    /// The row is not picked (any more).
    pub(super) fn close(&mut self) {
        // Read again the next time: the file may be changed while the game runs.
        (self.steps, self.world, self.told) = (None, None, false);
        self.lit.clear();
        let t = std::mem::take(&mut self.tally);
        if let (Some(since), Some(last)) = (t.since, t.last) {
            let secs = (last - since).as_secs_f64();
            tracing::info!(
                pictures = t.pictures, secs, a_second = f64::from(t.pictures.saturating_sub(1)) / secs.max(0.001), longest_ms = t.longest.as_millis() as u64,
                work_ms = t.work.as_secs_f64() * 1000.0 / f64::from(t.pictures.max(1)), most_work_ms = t.most_work.as_secs_f64() * 1000.0, changed = t.changed, out = t.out,
                held = t.held, skipped = t.skipped, took = ?t.took, refused = t.refused, before = t.before, done = t.done, full = t.full, "parking lamps: put out"
            );
        }
    }

    /// Looks how light it is around `me`, once each time the row is picked.
    fn look(&mut self, me: Vec3) -> (Option<i32>, bool) {
        *self.world.get_or_insert_with(|| {
            let hour = natives::has(natives::GET_CLOCK_HOURS).then(|| native!(natives::GET_CLOCK_HOURS)).filter(|h| (0..24).contains(h));
            // The highest ground up to 40 m above you: a roof, or what you stand on.
            let roof = super::lot::ground_at(Vec3 { z: me.z + 40.0, ..me }).is_some_and(|z| z > me.z + 2.0 && z < me.z + 40.0);
            (hour, roof)
        })
    }

    /// The bays and the lamps of one picture took us this long.
    pub(super) fn worked(&mut self, long: Duration) {
        self.tally.work += long;
        self.tally.most_work = self.tally.most_work.max(long);
    }

    fn day(&self) -> bool {
        self.world.and_then(|w| w.0).is_none_or(|h| (7..19).contains(&h))
    }

    /// Which of the two steps counts now: 0 in daylight, 1 in the dark (also under a roof).
    fn which(&self) -> usize {
        usize::from(!self.day() || self.world.is_some_and(|w| w.1))
    }

    fn steps(&mut self) -> &mut [usize; 2] {
        self.steps.get_or_insert_with(|| steps_of(&std::fs::read_to_string(path()).unwrap_or_default()))
    }

    /// The step that counts now; `None`: the game's lamps cannot be used.
    pub(super) fn step(&mut self) -> Option<usize> {
        let which = self.which();
        natives::has(natives::DRAW_LIGHT_WITH_RANGE).then(|| self.steps()[which])
    }

    /// One step brighter; after the brightest the painted light, then the weakest.
    pub(super) fn next(&mut self) {
        let which = self.which();
        let steps = self.steps();
        steps[which] = (steps[which] + 1) % (MOST + 1);
        let text = format!(
            "; How bright the lamps under your parked cars are: 1 to {MOST}, 0 for the painted light. The left key changes it in the menu.\r\nday = {}\r\ndark = {}\r\n",
            steps[0], steps[1]
        );
        if let Err(e) = std::fs::write(path(), text) {
            tracing::warn!(%e, "parking lamps: the step could not be kept");
        }
        self.told = false;
        sound("move");
    }

    /// Lights the lamps under your cars (`mine`) that stand on one of the `bays`, for this picture; you are at `me`.
    pub(super) fn shine(&mut self, me: Vec3, bays: &mut [Bay], mine: &[Mine], now: Instant) {
        let (hour, roof) = self.look(me);
        let step = self.step().unwrap_or(0);
        if step == 0 {
            self.lit.clear();
            self.tally.was.clear();
            if !self.told {
                self.told = true;
                tracing::info!(command = natives::has(natives::DRAW_LIGHT_WITH_RANGE), hour, roof, "parking lamps: none, the light is painted");
            }
            return;
        }
        let bright = wanted(self.day(), roof) * 3f64.powi(step as i32 - MIDDLE as i32);
        let on = lit_now(&mut self.lit, me, bays, mine, bright, now);
        let count = |at: usize| read_u32(natives::base() + at).unwrap_or(0);
        let before = count(LIST);
        for l in self.lit.iter().flat_map(|l| &l.lamps) {
            let at = Vec3::new(l.at[0] as f32, l.at[1] as f32, l.at[2] as f32);
            let () = native!(natives::DRAW_LIGHT_WITH_RANGE, at, l.rgb[0], l.rgb[1], l.rgb[2], l.reach as f32, l.strong as f32);
        }
        let which = count(WHICH) & 1;
        self.tally.add(&self.lit, on, now, which, [before, count(LIST), count(DONE + 4 * (which ^ 1) as usize)]);
        if !self.told && !self.lit.is_empty() && self.tally.pictures > 10 {
            self.told = true;
            let lamps: usize = self.lit.iter().map(|l| l.lamps.len()).sum();
            tracing::info!(cars = self.lit.len(), lamps, on, yours = mine.len(), bays = bays.len(), step, bright, hour, roof, first = ?self.lit[0].lamps[0], "parking lamps: lit");
        }
    }
}

/// Brings `lit` up to date and marks the bays the game lights. How many of your cars stand on a bay near enough.
fn lit_now(lit: &mut Vec<Lit>, me: Vec3, bays: &mut [Bay], mine: &[Mine], bright: f64, now: Instant) -> usize {
    let mut next: Vec<Lit> = Vec::with_capacity(mine.len());
    for (car, there) in mine {
        let was = lit.iter().position(|l| l.car == *car).map(|i| lit.swap_remove(i));
        match there {
            Some((at, points)) => {
                let far = at.far(me);
                if far < NEAR[usize::from(was.is_some())]
                    && let Some((bay, lamps)) = bays.iter().find_map(|b| Some((b.at, bays::lamps(b, points, bright)?)))
                {
                    // The ones already lit first, so two as far away do not take turns.
                    next.push(Lit { car: *car, bay, lamps, far: if was.is_some() { far - 4.0 } else { far }, read: now });
                }
            }
            None => next.extend(was.filter(|w| now - w.read < HOLD)),
        }
    }
    let on = next.len();
    next.sort_by(|a, b| a.far.total_cmp(&b.far));
    let mut room = LAMPS;
    next.retain(|l| {
        let fits = l.lamps.len() <= room;
        room -= if fits { l.lamps.len() } else { 0 };
        fits
    });
    // Always in the same order.
    next.sort_by_key(|l| (l.car.low, l.car.high));
    for b in bays {
        b.lit = next.iter().any(|l| l.bay == b.at);
    }
    *lit = next;
    on
}

impl Tally {
    fn add(&mut self, lit: &[Lit], on: usize, now: Instant, which: u32, [before, after, done]: [u32; 3]) {
        self.since.get_or_insert(now);
        self.longest = self.longest.max(self.last.map_or(Duration::ZERO, |l| now - l));
        self.last = Some(now);
        self.pictures += 1;
        self.skipped += u32::from(self.which == Some(which));
        self.which = Some(which);
        self.held += u32::from(lit.iter().any(|l| l.read != now));
        self.out += u32::from(on > lit.len());
        let asked: usize = lit.iter().map(|l| l.lamps.len()).sum();
        let all = || lit.iter().flat_map(|l| &l.lamps);
        let same = asked == self.was.len() && all().zip(&self.was).all(|(a, b)| (0..3).all(|i| (a.at[i] - b.at[i]).abs() < 0.02) && a.rgb == b.rgb && (a.strong / b.strong - 1.0).abs() < 0.02);
        if !same {
            if self.changed > 0 && self.changed < 12 {
                tracing::info!(picture = self.pictures, cars = lit.len(), lamps = asked, before = self.was.len(), "parking lamps: not as in the picture before");
            }
            self.changed += 1;
            self.was = all().cloned().collect();
        }
        if asked > 0 {
            let took = after.saturating_sub(before);
            let [least, most] = self.took.unwrap_or([took; 2]);
            self.took = Some([least.min(took), most.max(took)]);
            self.refused += u32::from((took as usize) < asked);
        }
        (self.before, self.done) = (self.before.max(before), self.done.max(done));
        self.full += u32::from(after >= ROOM || done >= ROOM);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::bays::{Solid, car_shape};

    #[test]
    fn as_bright_as_the_day() {
        assert_eq!([wanted(false, false), wanted(false, true), wanted(true, false), wanted(true, true)], [500.0, 500.0, 5_000.0, 1_000.0]);
    }

    #[test]
    fn the_steps_in_the_file() {
        assert_eq!(steps_of(""), [3, 3]);
        assert_eq!(steps_of("; words\r\nday = 5\r\nDARK=0\r\n"), [5, 0]);
        assert_eq!(steps_of("day = 9\nday\ndark = x"), [3, 3]);
    }

    const ME: Vec3 = Vec3 { x: 0.0, y: 0.0, z: 1.0, w: 0.0 };

    fn car(n: u64, x: f64, y: f64) -> Mine {
        let Solid::Car { points, .. } = car_shape([x, y, 0.62], 0.3, [-0.95, -2.3, -0.6], [0.95, 2.3, 0.7]) else { unreachable!() };
        (Guid { low: n, high: 7 }, Some((Vec3::new(x as f32, y as f32, 0.62), points)))
    }
    fn bay(x: f64, y: f64, number: usize) -> Bay {
        Bay::new([x, y, 0.0], 0.3, [0.0; 2], 5.0, 2.4, number)
    }
    fn places(lit: &[Lit]) -> Vec<(u64, Vec<Lamp>)> {
        lit.iter().map(|l| (l.car.low, l.lamps.clone())).collect()
    }

    #[test]
    fn a_parked_car_keeps_its_lamps() {
        let mut bays = vec![bay(5.0, 0.0, 1), bay(9.0, 0.0, 0), bay(13.0, 0.0, 2)];
        let (mut mine, start) = (vec![car(1, 5.0, 0.1), car(2, 13.1, 0.0)], Instant::now());
        let mut lit = Vec::new();
        assert_eq!(lit_now(&mut lit, ME, &mut bays, &mine, 500.0, start), 2);
        let first = places(&lit);
        assert!(first.iter().all(|l| l.1.len() >= 8));
        assert_eq!(bays.iter().map(|b| b.lit).collect::<Vec<_>>(), [true, false, true]);
        // You walk about, your cars are listed the other way around, one cannot be read for a moment: nothing changes.
        let gone = |n: u64| (Guid { low: n, high: 7 }, None);
        for i in 1..60u64 {
            mine.reverse();
            let mut now = mine.clone();
            if i % 20 < 4 {
                now[0] = gone(now[0].0.low);
            }
            let me = Vec3 { x: i as f32 * 0.4 - 12.0, ..ME };
            assert_eq!(lit_now(&mut lit, me, &mut bays, &now, 500.0, start + Duration::from_millis(40 * i)), 2, "{i}");
            assert_eq!(places(&lit), first, "{i}");
            assert_eq!(bays.iter().map(|b| b.lit).collect::<Vec<_>>(), [true, false, true]);
        }
        // Gone for good: out after a moment. Driven off its bay: out at once.
        lit_now(&mut lit, ME, &mut bays, &[gone(1), car(2, 13.1, 6.0)], 500.0, start + Duration::from_secs(4));
        assert!(lit.is_empty() && bays.iter().all(|b| !b.lit));
    }

    #[test]
    fn far_cars_do_not_take_turns() {
        // More than there is room for: whole cars, the nearest, and always the same ones though you sway.
        let mut bays: Vec<Bay> = (0..20).map(|i| bay(4.0 * f64::from(i % 10) - 18.0, 8.0 + 12.0 * f64::from(i / 10), 1)).collect();
        let mine: Vec<Mine> = bays.iter().zip(1..).map(|(b, n)| car(n, b.at[0], b.at[1])).collect();
        let (mut lit, now) = (Vec::new(), Instant::now());
        assert_eq!(lit_now(&mut lit, ME, &mut bays, &mine, 500.0, now), 20);
        let first = places(&lit);
        let all: usize = first.iter().map(|l| l.1.len()).sum();
        println!("{} of 20 cars, {all} lamps", first.len());
        assert!(all <= LAMPS && all > LAMPS - 16 && bays.iter().filter(|b| b.lit).count() == lit.len());
        for i in 0..50 {
            let me = Vec3 { x: (i as f32 * 1.7).sin() * 0.8, ..ME };
            lit_now(&mut lit, me, &mut bays, &mine, 500.0, now);
            assert_eq!(places(&lit), first, "{i}");
        }
        // At the end of its reach a car does not blink either.
        let (mut bays, mine) = (vec![bay(45.0, 0.0, 1)], [car(1, 45.0, 0.0)]);
        let mut lit = Vec::new();
        let on: Vec<usize> = [0.0, 0.9, 1.6, 0.9, 0.0, -2.0, -4.0, 0.0].map(|x| { lit_now(&mut lit, Vec3 { x, ..ME }, &mut bays, &mine, 500.0, now); lit.len() }).to_vec();
        assert_eq!(on, [0, 0, 1, 1, 1, 1, 0, 0]);
    }

    #[test]
    fn the_tally_sees_a_change() {
        let (mut bays, mut lit, now) = (vec![bay(5.0, 0.0, 1)], Vec::new(), Instant::now());
        let mut t = Tally::default();
        for (i, y) in [0.0, 0.001, 0.0, 0.3].into_iter().enumerate() {
            let on = lit_now(&mut lit, ME, &mut bays, &[car(1, 5.0, y)], 500.0, now);
            t.add(&lit, on, now, i as u32 & 1, [10, 10 + lit[0].lamps.len() as u32 - u32::from(i == 2), if i == 1 { 384 } else { 90 }]);
        }
        t.add(&[], 1, now, 1, [10, 10, 90]);
        assert_eq!((t.pictures, t.changed, t.out, t.refused, t.full, t.skipped, t.done), (5, 3, 1, 1, 1, 1, 384));
    }
}
