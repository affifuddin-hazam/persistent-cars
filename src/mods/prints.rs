//! The ground a vehicle covers: whether two of them stand in each other.
//!
//! Until 2027-01-01 a spot was taken when another car's middle was within 2.5 m of it. In a row parked nose to tail a car
//! 4.8 m long, 3 or 4 m further on, stands in yours and was not seen: kept cars came out inside street cars.

use std::collections::HashMap;
use std::sync::Mutex;

use super::natives::{self, Vec3, native};

/// The low and the high corner of a vehicle's box, from its middle (x right, y front, z up).
pub(super) type Size = [Vec3; 2];

/// How big a vehicle of `model` is: the game's own word, else that of a usual one.
pub(super) fn size_of(model: u64) -> Size {
    static KNOWN: Mutex<Option<HashMap<u64, Size>>> = Mutex::new(None);
    let mut known = KNOWN.lock().unwrap_or_else(|e| e.into_inner());
    *known.get_or_insert_default().entry(model).or_insert_with(|| {
        let mut size = [Vec3::default(); 2];
        if natives::has(natives::GET_MODEL_DIMENSIONS) {
            let [low, high] = &mut size;
            let () = native!(natives::GET_MODEL_DIMENSIONS, model, &raw mut *low, &raw mut *high);
        }
        super::seen::a_vehicles_box(size).unwrap_or_else(|| super::lot::usual(super::kept::is_bike(model)))
    })
}

/// What a vehicle covers of the ground.
#[derive(Clone, Copy, Debug)]
pub(super) struct Print {
    mid: [f32; 2],
    z: f32,
    /// Half its width and half its length.
    half: [f32; 2],
    right: [f32; 2],
    front: [f32; 2],
}

impl Print {
    pub(super) fn new(at: Vec3, heading: f32, size: &Size) -> Print {
        let (s, c) = heading.sin_cos();
        let (right, front) = ([c, s], [-s, c]);
        let [low, high] = size;
        // The box is not quite around the middle.
        let (x, y) = ((low.x + high.x) / 2.0, (low.y + high.y) / 2.0);
        let mid = [at.x + right[0] * x + front[0] * y, at.y + right[1] * x + front[1] * y];
        Print { mid, z: at.z, half: [(high.x - low.x) / 2.0, (high.y - low.y) / 2.0], right, front }
    }

    /// Whether the two stand in each other, each made bigger by `grow` on every side (below 0: smaller).
    pub(super) fn hits(&self, other: &Print, grow: f32) -> bool {
        // (A floor above or below.)
        if (self.z - other.z).abs() > 2.0 {
            return false;
        }
        let dot = |a: [f32; 2], b: [f32; 2]| a[0] * b[0] + a[1] * b[1];
        let apart = [other.mid[0] - self.mid[0], other.mid[1] - self.mid[1]];
        let reach = |p: &Print, axis: [f32; 2]| (p.half[0] + grow).max(0.05) * dot(p.right, axis).abs() + (p.half[1] + grow).max(0.05) * dot(p.front, axis).abs();
        // Apart along one of the four sides' directions: they do not touch.
        [self.right, self.front, other.right, other.front].into_iter().all(|axis| dot(apart, axis).abs() < reach(self, axis) + reach(other, axis))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn car(x: f32, y: f32, heading: f32) -> Print {
        Print::new(Vec3::new(x, y, 3.0), heading, &super::super::lot::usual(false))
    }

    #[test]
    fn nose_to_tail_and_side_by_side() {
        let row = 4.69;
        let own = car(1970.02, 1538.9, row);
        // The next spots of a real row, 6.4 m on, are free; a car 3 or 4.5 m on stands in yours (2.5 m was the old rule).
        assert!(!own.hits(&car(1976.59, 1538.92, row), 0.15) && !own.hits(&car(1964.37, 1538.81, row), 0.15));
        assert!([0.0, 2.4, 3.0, 4.5].iter().all(|d| own.hits(&car(1970.02 + d, 1538.9, row), 0.15)));
        // Side by side 2.4 m apart is parked well; across the row is not.
        assert!(!own.hits(&car(1970.02, 1541.3, row), 0.15) && own.hits(&car(1970.02, 1541.3, row + 1.57), 0.15));
        assert!(!own.hits(&Print { z: 6.0, ..own }, 0.15), "a floor above");
        // Bumper to bumper touches, but is not one in the other.
        assert!(own.hits(&car(1974.7, 1538.9, row), 0.15) && !own.hits(&car(1974.7, 1538.9, row), -0.2));
    }

    #[test]
    fn turned_ones() {
        // The corners of the boxes around them cross, the cars do not.
        assert!(!car(0.0, 0.0, 0.785).hits(&car(2.6, 2.0, 0.785), 0.0) && car(0.0, 0.0, 0.785).hits(&car(1.2, 1.2, 0.785), 0.0));
        // Facing the other way is the same ground.
        assert_eq!(car(0.0, 0.0, 0.3).hits(&car(1.0, 3.0, 0.3), 0.0), car(0.0, 0.0, 0.3 + 3.14159).hits(&car(1.0, 3.0, 0.3), 0.0));
    }
}
