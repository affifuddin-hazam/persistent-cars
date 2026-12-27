//! LOADOUT at a kept car's trunk (the weapon wheel with every gun you own, as at a personal car's trunk).
//!
//! Two of the car's transport config flags make it work, and the game sets both on its own personal cars. Here they are
//! set on the kept ones, which are not registered:
//! - 49: the LOADOUT button is there at all. Of all the buttons at a car it is the only one that asks for it (the rules of
//!   the button, 0xE7298C29 in data.rpf/a9b703374090dbe0.zmt: 49 on, 50 and 57 off). With only 77 set
//!   there was no LOADOUT in the game (2026-12-27); with both there is (2026-12-28).
//! - 77: the wheel it opens has every gun you own, not only those you carry (the trunk script, 17ca1d94:26d161).

use std::time::{Duration, Instant};

use super::natives::{self, Guid, native};

/// The transport config flags of a personal car's trunk: the button, and all your guns in its wheel.
const FLAGS: [(i32, &str); 2] = [(49, "the button"), (77, "all your guns")];
/// With one of these on there is no LOADOUT whatever the others say (none was on in the game on 2026-12-27).
const IN_THE_WAY: [i32; 2] = [50, 57];
/// How often a kept car's flag is looked at.
const EVERY: Duration = Duration::from_secs(2);
/// A flag that reads off right after it is set, this many times in a row, is left alone for that car.
const TRIES: u8 = 5;

/// One kept car whose flag is looked after.
#[derive(Clone, Copy, Debug)]
struct Car {
    car: Guid,
    /// We set it (then it comes off again when the car is forgotten); else it was on already.
    ours: bool,
    on: bool,
    /// How many times in a row it did not stay.
    tries: u8,
}

/// What happened to a car's flag (for the log).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Event {
    AlreadyOn,
    TurnedOn,
    /// It was on, went off, and is on again.
    BackOn,
    /// Set, but it reads off.
    DidNotStay,
    /// The last of those: LOADOUT will not work on this car this run.
    GaveUp,
    TurnedOff,
}

/// One flag, on every kept car.
#[derive(Default)]
struct Flag {
    cars: Vec<Car>,
}

#[derive(Default)]
pub(super) struct Loadouts {
    flags: [Flag; FLAGS.len()],
    next: Option<Instant>,
}

impl Loadouts {
    /// Keeps the flags on for the kept cars that are `out`, and takes them off one that was forgotten.
    pub(super) fn tick(&mut self, out: &[Guid], now: Instant) {
        if !natives::has(natives::GET_TRANSPORT_CONFIG_FLAG) || !natives::has(natives::SET_TRANSPORT_CONFIG_FLAG) {
            return;
        }
        let new = out.iter().any(|c| self.flags.iter().any(|f| f.cars.iter().all(|k| k.car != *c)));
        if self.next.is_some_and(|t| now < t) && !new {
            return;
        }
        self.next = Some(now + EVERY);
        for (kept, (flag, gives)) in self.flags.iter_mut().zip(FLAGS) {
            let events = kept.look(
                out,
                super::exists,
                |car| native!(natives::GET_TRANSPORT_CONFIG_FLAG, car, flag),
                |car, on| native!(natives::SET_TRANSPORT_CONFIG_FLAG, car, flag, on),
            );
            for (car, event) in events {
                let model: u64 = native!(natives::GET_ENTITY_MODEL, car);
                let in_the_way: Vec<i32> = IN_THE_WAY.into_iter().filter(|f| native!(natives::GET_TRANSPORT_CONFIG_FLAG, car, *f)).collect();
                tracing::info!(model = format_args!("{model:016x}"), flag, gives, ?event, ?in_the_way, "loadout: kept car's trunk flag");
            }
        }
    }
}

impl Flag {
    /// One look, with the game's calls passed in: is the car there, read its flag, set its flag.
    fn look(
        &mut self,
        out: &[Guid],
        there: impl Fn(Guid) -> bool,
        mut read: impl FnMut(Guid) -> bool,
        mut set: impl FnMut(Guid, bool),
    ) -> Vec<(Guid, Event)> {
        let mut events = Vec::new();
        self.cars.retain(|k| {
            let here = there(k.car);
            let kept = out.contains(&k.car);
            if here && !kept && k.ours && k.on {
                set(k.car, false);
                events.push((k.car, Event::TurnedOff));
            }
            here && kept
        });
        for &car in out {
            if !there(car) {
                continue;
            }
            let on = read(car);
            let i = match self.cars.iter().position(|k| k.car == car) {
                Some(i) => i,
                None => {
                    self.cars.push(Car { car, ours: false, on, tries: 0 });
                    if on {
                        events.push((car, Event::AlreadyOn));
                    }
                    self.cars.len() - 1
                }
            };
            let k = &mut self.cars[i];
            if on {
                (k.on, k.tries) = (true, 0);
                continue;
            }
            if k.tries >= TRIES {
                k.on = false;
                continue;
            }
            let was = k.on;
            set(car, true);
            k.ours = true;
            k.on = read(car);
            k.tries = if k.on { 0 } else { k.tries + 1 };
            let event = match (k.on, was) {
                (true, true) => Event::BackOn,
                (true, false) => Event::TurnedOn,
                (false, _) if k.tries >= TRIES => Event::GaveUp,
                (false, _) => Event::DidNotStay,
            };
            events.push((car, event));
        }
        events
    }
}

#[cfg(test)]
mod tests {
    use std::cell::RefCell;
    use std::collections::HashMap;

    use super::*;

    /// Cars by number: there, flag on, and whether setting it works.
    #[derive(Default)]
    struct Game {
        cars: RefCell<HashMap<u64, bool>>,
        stuck: bool,
        sets: RefCell<Vec<(u64, bool)>>,
    }

    fn id(n: u64) -> Guid {
        Guid { low: n, high: 1 }
    }

    impl Game {
        fn with(cars: &[(u64, bool)]) -> Game {
            Game { cars: RefCell::new(cars.iter().copied().collect()), ..Game::default() }
        }
        fn look(&self, l: &mut Flag, out: &[u64]) -> Vec<(u64, Event)> {
            let out: Vec<Guid> = out.iter().map(|n| id(*n)).collect();
            l.look(
                &out,
                |c| self.cars.borrow().contains_key(&c.low),
                |c| self.cars.borrow()[&c.low],
                |c, on| {
                    self.sets.borrow_mut().push((c.low, on));
                    if !self.stuck {
                        self.cars.borrow_mut().insert(c.low, on);
                    }
                },
            )
            .into_iter()
            .map(|(c, e)| (c.low, e))
            .collect()
        }
    }

    #[test]
    fn a_kept_car_gets_the_flag_once() {
        let (g, mut l) = (Game::with(&[(1, false), (2, false)]), Flag::default());
        assert_eq!(g.look(&mut l, &[1, 2]), [(1, Event::TurnedOn), (2, Event::TurnedOn)]);
        assert_eq!(g.look(&mut l, &[1, 2]), []);
        assert_eq!(*g.sets.borrow(), [(1, true), (2, true)]);
    }

    #[test]
    fn a_flag_that_was_on_is_left_alone_even_when_forgotten() {
        let (g, mut l) = (Game::with(&[(1, true)]), Flag::default());
        assert_eq!(g.look(&mut l, &[1]), [(1, Event::AlreadyOn)]);
        assert_eq!(g.look(&mut l, &[]), []);
        assert!(g.sets.borrow().is_empty());
    }

    #[test]
    fn a_flag_that_went_off_is_put_back() {
        let (g, mut l) = (Game::with(&[(1, false)]), Flag::default());
        g.look(&mut l, &[1]);
        g.cars.borrow_mut().insert(1, false);
        assert_eq!(g.look(&mut l, &[1]), [(1, Event::BackOn)]);
    }

    #[test]
    fn a_flag_that_never_stays_is_given_up_on() {
        let g = Game { stuck: true, ..Game::with(&[(1, false)]) };
        let mut l = Flag::default();
        let said: Vec<_> = (0..20).flat_map(|_| g.look(&mut l, &[1])).map(|(_, e)| e).collect();
        assert_eq!(g.sets.borrow().len(), usize::from(TRIES));
        assert_eq!(said.iter().filter(|e| **e == Event::GaveUp).count(), 1);
        assert_eq!(said.last(), Some(&Event::GaveUp));
    }

    #[test]
    fn a_flag_that_keeps_going_off_is_always_put_back() {
        let (g, mut l) = (Game::with(&[(1, false)]), Flag::default());
        g.look(&mut l, &[1]);
        for _ in 0..usize::from(TRIES) * 3 {
            g.cars.borrow_mut().insert(1, false);
            assert_eq!(g.look(&mut l, &[1]), [(1, Event::BackOn)]);
        }
    }

    #[test]
    fn a_forgotten_car_loses_it_and_a_gone_one_is_not_touched() {
        let (g, mut l) = (Game::with(&[(1, false), (2, false)]), Flag::default());
        g.look(&mut l, &[1, 2]);
        g.cars.borrow_mut().remove(&2);
        assert_eq!(g.look(&mut l, &[]), [(1, Event::TurnedOff)]);
        assert_eq!(*g.sets.borrow(), [(1, true), (2, true), (1, false)]);
        assert_eq!(g.look(&mut l, &[]), []);
    }

    #[test]
    fn a_kept_car_that_is_away_is_skipped() {
        let (g, mut l) = (Game::with(&[]), Flag::default());
        assert_eq!(g.look(&mut l, &[1]), []);
        assert!(l.cars.is_empty());
    }

    #[test]
    fn without_the_game_nothing_is_called() {
        let mut l = Loadouts::default();
        l.tick(&[id(1)], Instant::now());
        assert!(l.flags.iter().all(|f| f.cars.is_empty()));
    }

    #[test]
    fn the_button_and_the_guns_have_a_flag_each() {
        // As the game's own personal cars have them (08d17348:7923d6), and nothing that takes the button away.
        assert_eq!(FLAGS.map(|f| f.0), [49, 77]);
        assert!(FLAGS.iter().all(|f| !IN_THE_WAY.contains(&f.0)));
    }
}
