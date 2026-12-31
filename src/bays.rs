//! Parking bays painted on the ground while Set parking slots here is picked (style A of the mockups, 2026-12-29): a
//! glowing outline in the menu's colours with arrows to the front; a free spot is white and its outline broken.
//!
//! ViceHook (0.10) draws upright rectangles and upright pictures only, both smooth at parts of a pixel. So a line is cut in
//! thin slices along it whose ends lie on parts of a pixel, and its light is a row of soft round spots (a picture,
//! stretched to what a circle on the ground looks like) that overlap. What stands in front hides the ground with a soft
//! edge; the light of what is still seen shines past it (2026-12-29; bars a few pixels high before, see bays.rs.before-smooth).
//! The car on a bay does not cut the bay's light off: it stands in it, as with neon under it. The colour of the ground goes
//! on up its lower edge and is gone a hand above it, and a band of light follows the edges you see.
//! This file is only the maths: where the ground is on the screen, what hides it, and the pieces.

/// A place or a direction: x, y, z (up), in metres.
pub type V3 = [f64; 3];
/// A place on the screen, in pixels.
pub type P2 = [f64; 2];

fn sub(a: V3, b: V3) -> V3 {
    [a[0] - b[0], a[1] - b[1], a[2] - b[2]]
}
fn dot(a: V3, b: V3) -> f64 {
    a[0] * b[0] + a[1] * b[1] + a[2] * b[2]
}
fn cross(a: V3, b: V3) -> V3 {
    [a[1] * b[2] - a[2] * b[1], a[2] * b[0] - a[0] * b[2], a[0] * b[1] - a[1] * b[0]]
}
/// `o` + `a` x `s` + `b` x `t`.
fn along(o: V3, a: V3, s: f64, b: V3, t: f64) -> V3 {
    [o[0] + a[0] * s + b[0] * t, o[1] + a[1] * s + b[1] * t, o[2] + a[2] * s + b[2] * t]
}
fn unit(a: V3) -> V3 {
    let n = dot(a, a).sqrt().max(1e-9);
    [a[0] / n, a[1] / n, a[2] / n]
}

/// The camera as the game tells it: its place, its turn (radians: up, roll, around), its lens (degrees, up and down),
/// and where the game itself puts the four [`Eye::tests`] on the screen (0 to 1).
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Eye {
    pub at: V3,
    pub turn: V3,
    pub lens: f64,
    pub seen: Option<[P2; 4]>,
}

impl Eye {
    /// Right, up and ahead of the camera.
    fn axes(&self) -> [V3; 3] {
        let ((sx, cx), (sy, cy), (sz, cz)) = (self.turn[0].sin_cos(), self.turn[1].sin_cos(), self.turn[2].sin_cos());
        let ahead = [-sz * cx, cz * cx, sx];
        let level = [cz, sz, 0.0];
        let over = cross(level, ahead);
        // Rolled around the way it looks.
        (0..3).fold([[0.0; 3], [0.0; 3], ahead], |mut a, i| {
            a[0][i] = level[i] * cy - over[i] * sy;
            a[1][i] = level[i] * sy + over[i] * cy;
            a
        })
    }

    /// Four places well inside the picture, to ask the game where they are on the screen.
    pub fn tests(&self) -> [V3; 4] {
        let [right, up, ahead] = self.axes();
        let far = 12.0;
        let side = far * (self.lens.to_radians() / 2.0).tan() * 0.6;
        let mid = along(self.at, ahead, far, ahead, 0.0);
        [(-1.0, 1.0), (1.0, 1.0), (1.0, -1.0), (-1.0, -1.0)].map(|(x, y)| along(mid, right, side * x, up, side * y))
    }

    /// Whether it can be drawn with at all.
    pub fn sane(&self) -> bool {
        self.at.iter().chain(&self.turn).all(|v| v.is_finite()) && self.lens > 1.0 && self.lens < 170.0
    }
}

/// Things nearer than this in front of the camera are cut off.
const NEAR: f64 = 0.15;

/// The way from the world to the pixels of a `w` x `h` window.
#[derive(Clone, Debug)]
pub struct View {
    at: V3,
    /// A direction from the camera to (x times depth, y times depth, depth).
    m: [V3; 3],
    w: f64,
    h: f64,
    /// The pixels a metre takes a metre away.
    zoom: f64,
    /// How far the game's own screen places are from ours, in pixels (the worst of the four).
    pub off: f64,
}

/// The 3 x 3 that takes the four points `from` to `to`.
fn between(from: [P2; 4], to: [P2; 4]) -> Option<[V3; 3]> {
    let mut a = [[0.0f64; 9]; 8];
    for i in 0..4 {
        let ([x, y], [u, v]) = (from[i], to[i]);
        a[2 * i] = [x, y, 1.0, 0.0, 0.0, 0.0, -u * x, -u * y, u];
        a[2 * i + 1] = [0.0, 0.0, 0.0, x, y, 1.0, -v * x, -v * y, v];
    }
    for c in 0..8 {
        let p = (c..8).max_by(|&i, &j| a[i][c].abs().total_cmp(&a[j][c].abs()))?;
        if a[p][c].abs() < 1e-12 {
            return None;
        }
        a.swap(c, p);
        for r in 0..8 {
            if r != c {
                let k = a[r][c] / a[c][c];
                for j in c..9 {
                    a[r][j] -= k * a[c][j];
                }
            }
        }
    }
    let x: Vec<f64> = (0..8).map(|i| a[i][8] / a[i][i]).collect();
    Some([[x[0], x[1], x[2]], [x[3], x[4], x[5]], [x[6], x[7], 1.0]])
}

fn times(a: [V3; 3], b: [V3; 3]) -> [V3; 3] {
    [0, 1, 2].map(|r| [0, 1, 2].map(|c| (0..3).map(|k| a[r][k] * b[k][c]).sum()))
}

fn inverse(m: [V3; 3]) -> Option<[V3; 3]> {
    let c = [cross(m[1], m[2]), cross(m[2], m[0]), cross(m[0], m[1])];
    let d = dot(m[0], c[0]);
    if d.abs() < 1e-9 {
        return None;
    }
    Some([0, 1, 2].map(|r| [0, 1, 2].map(|k| c[k][r] / d)))
}

impl View {
    /// Without the game's word for its four points what the camera says counts alone (in the game the two were never more than
    /// 0.03 pixels apart, 2026-12-30). `None`: the game says something else entirely.
    pub fn of(eye: &Eye, w: f64, h: f64) -> Option<View> {
        if !eye.sane() || w < 1.0 || h < 1.0 {
            return None;
        }
        let [right, up, ahead] = eye.axes();
        let k = h / 2.0 / (eye.lens.to_radians() / 2.0).tan();
        let row = |a: V3, k: f64, half: f64| [0, 1, 2].map(|i| a[i] * k + ahead[i] * half);
        let mut view = View { at: eye.at, m: [row(right, k, w / 2.0), row(up, -k, h / 2.0), ahead], w, h, zoom: k, off: 0.0 };
        // The game's own places for the four points put right whatever our reading of its camera has wrong.
        let Some(seen) = eye.seen else { return Some(view) };
        let seen = seen.map(|[x, y]| [x * w, y * h]);
        let mut ours = [[0.0; 2]; 4];
        for (o, t) in ours.iter_mut().zip(eye.tests()) {
            *o = view.place(t)?;
        }
        view.off = ours.iter().zip(&seen).map(|(a, b)| (a[0] - b[0]).hypot(a[1] - b[1])).fold(0.0, f64::max);
        if !(view.off < h * 0.25) {
            return None;
        }
        view.m = times(between(ours, seen)?, view.m);
        Some(view)
    }

    fn raw(&self, p: V3) -> V3 {
        let d = sub(p, self.at);
        [dot(self.m[0], d), dot(self.m[1], d), dot(self.m[2], d)]
    }

    /// Where `p` is on the screen; `None` behind the camera (or against it).
    pub fn place(&self, p: V3) -> Option<P2> {
        let [x, y, d] = self.raw(p);
        (d > NEAR).then(|| [x / d, y / d])
    }

    /// The outline of a solid shape with the corners `points`, on the screen; empty when it is behind the camera.
    pub fn outline(&self, points: &[V3]) -> Vec<P2> {
        let raw: Vec<V3> = points.iter().map(|p| self.raw(*p)).collect();
        let mut on: Vec<P2> = raw.iter().filter(|r| r[2] > NEAR).map(|r| [r[0] / r[2], r[1] / r[2]]).collect();
        // Where it goes through the plane just before the camera.
        for a in raw.iter().filter(|r| r[2] > NEAR) {
            for b in raw.iter().filter(|r| r[2] <= NEAR) {
                let t = (a[2] - NEAR) / (a[2] - b[2]);
                on.push([(a[0] + (b[0] - a[0]) * t) / NEAR, (a[1] + (b[1] - a[1]) * t) / NEAR]);
            }
        }
        hull(on)
    }
}

/// The convex outline around `p`.
fn hull(mut p: Vec<P2>) -> Vec<P2> {
    p.retain(|q| q[0].is_finite() && q[1].is_finite());
    p.sort_by(|a, b| a[0].total_cmp(&b[0]).then(a[1].total_cmp(&b[1])));
    p.dedup();
    if p.len() < 3 {
        return Vec::new();
    }
    let turn = |o: P2, a: P2, b: P2| (a[0] - o[0]) * (b[1] - o[1]) - (a[1] - o[1]) * (b[0] - o[0]);
    let mut out: Vec<P2> = Vec::new();
    for back in [false, true] {
        let from = out.len();
        let mut each = |q: P2| {
            while out.len() >= from + 2 && turn(out[out.len() - 2], out[out.len() - 1], q) <= 0.0 {
                out.pop();
            }
            out.push(q);
        };
        if back { p.iter().rev().for_each(|q| each(*q)) } else { p.iter().for_each(|q| each(*q)) }
        out.pop();
    }
    out
}

/// One parking spot on the ground.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Bay {
    /// Its middle, on the ground.
    pub at: V3,
    /// Which way a car on it faces, and its right side (both lie on the ground).
    pub front: V3,
    pub right: V3,
    pub long: f64,
    pub wide: f64,
    /// The kept car that parks here (as in MY CARS), 0: free.
    pub number: usize,
    /// The game's own lamps shine under the car on it ([`lamps`]): only the outline and its glow are painted.
    pub lit: bool,
}

impl Bay {
    /// `heading` as the game's; `slope`: how much the ground rises per metre to the front and to the right.
    pub fn new(at: V3, heading: f64, slope: [f64; 2], long: f64, wide: f64, number: usize) -> Bay {
        let (s, c) = heading.sin_cos();
        Bay { at, front: unit([-s, c, slope[0]]), right: unit([c, s, slope[1]]), long, wide, number, lit: false }
    }

    fn spot(&self, right: f64, front: f64) -> V3 {
        along(self.at, self.right, right, self.front, front)
    }
}

/// What everything looks like now: enough to draw the bays.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Lot {
    pub eye: Eye,
    pub bays: Vec<Bay>,
    /// What stands on the ground and hides it.
    pub solids: Vec<Solid>,
}

/// Something that hides the ground behind it.
#[derive(Clone, Debug, PartialEq)]
pub enum Solid {
    /// The corners of a car's shape: its lowest eight first, around it to the left as seen from above. Whether it is `yours`
    /// (a kept one, the one you sit in or drove last), and whether the camera is `within` it (it hides nothing then).
    Car { points: Vec<V3>, yours: bool, within: bool },
    /// A part of a body: from one place to another, and how thick it is at each (metres from its middle line).
    Limb([V3; 2], [f64; 2]),
}

/// A car's shape, for hiding the ground behind it: `low` and `high` are its box's corners as the game has them (x right,
/// y front, z up, from its middle at `at`). One of yours, until [`Solid::whose`] says otherwise.
pub fn car_shape(at: V3, heading: f64, low: V3, high: V3) -> Solid {
    let (s, c) = heading.sin_cos();
    let (front, right) = ([-s, c, 0.0], [c, s, 0.0]);
    let (mid, half) = ([(low[0] + high[0]) / 2.0, (low[1] + high[1]) / 2.0], [(high[0] - low[0]) / 2.0, (high[1] - low[1]) / 2.0]);
    let tall = high[2] - low[2];
    // A car is narrower and shorter at its roof; a van or a truck is not. A little air under it.
    let roof = if tall > 1.75 { [0.95, 0.92] } else { [0.72, 0.5] };
    let mut out = Vec::with_capacity(24);
    for (up, [w, l]) in [(0.10, [0.96, 0.97]), (0.55, [1.0, 1.0]), (1.0, roof)] {
        let base = [at[0], at[1], at[2] + low[2] + tall * up];
        // Seen from above its corners are round.
        for (x, y) in [(-0.72, -1.0), (0.72, -1.0), (1.0, -0.84), (1.0, 0.84), (0.72, 1.0), (-0.72, 1.0), (-1.0, 0.84), (-1.0, -0.84)] {
            out.push(along(base, right, mid[0] + half[0] * w * x, front, mid[1] + half[1] * l * y));
        }
    }
    Solid::Car { points: out, yours: true, within: false }
}

impl Solid {
    /// The same car, `yours` or somebody else's, the camera `within` it or not.
    pub fn whose(mut self, is_yours: bool, is_within: bool) -> Solid {
        if let Solid::Car { yours, within, .. } = &mut self {
            (*yours, *within) = (is_yours, is_within);
        }
        self
    }
}

/// Who stands on a bay.
#[derive(Clone, Copy, Debug, PartialEq)]
enum On {
    Nobody,
    You,
    Stranger,
}
impl On {
    fn of(b: &Bay, solids: &[Solid]) -> On {
        let mut on = solids.iter().filter_map(|s| match s {
            Solid::Car { points, yours, .. } => standing(b, points).map(|_| *yours),
            Solid::Limb(..) => None,
        });
        match on.next() {
            None => On::Nobody,
            Some(first) => if first || on.any(|yours| yours) { On::You } else { On::Stranger },
        }
    }
}

/// A standing person as parts of a body (`at`: the middle, a metre above the feet), for one whose joints are not known.
pub fn person_shape(at: V3) -> Vec<Solid> {
    let up = |z: f64| [at[0], at[1], at[2] + z];
    vec![Solid::Limb([up(-0.92), up(0.0)], [0.15, 0.17]), Solid::Limb([up(0.0), up(0.42)], [0.17, 0.19]), Solid::Limb([up(0.62), up(0.72)], [0.11, 0.11])]
}

/// The joints [`person_of`] wants, by the game's names, in its order.
pub const JOINTS: [&str; 15] = [
    "skel_pelvis",
    "skel_neck1",
    "skel_head",
    "skel_l_upperarm",
    "skel_l_forearm",
    "skel_l_hand",
    "skel_r_upperarm",
    "skel_r_forearm",
    "skel_r_hand",
    "skel_l_thigh",
    "skel_l_calf",
    "skel_l_foot",
    "skel_r_thigh",
    "skel_r_calf",
    "skel_r_foot",
];

/// A person as they stand now, from where their [`JOINTS`] are.
pub fn person_of(j: &[V3; 15]) -> Vec<Solid> {
    // Two joints, and how thick the body is at each, clothes and all.
    const PARTS: [(usize, usize, f64, f64); 13] = [
        (0, 1, 0.19, 0.17),
        (1, 2, 0.08, 0.10),
        (3, 6, 0.09, 0.09),
        (3, 4, 0.08, 0.06),
        (4, 5, 0.07, 0.08),
        (6, 7, 0.08, 0.06),
        (7, 8, 0.07, 0.08),
        (9, 10, 0.12, 0.085),
        (10, 11, 0.075, 0.06),
        (12, 13, 0.12, 0.085),
        (13, 14, 0.075, 0.06),
        // The feet: from the ankle down to the sole.
        (11, 15, 0.06, 0.05),
        (14, 16, 0.06, 0.05),
    ];
    let down = |a: V3| [a[0], a[1], a[2] - 0.05];
    let at = |i: usize| match i {
        15 => down(j[11]),
        16 => down(j[14]),
        i => j[i],
    };
    let mut out: Vec<Solid> = PARTS.iter().map(|&(a, b, ra, rb)| Solid::Limb([at(a), at(b)], [ra, rb])).collect();
    // The head goes on above its joint.
    let (neck, head) = (j[1], j[2]);
    let on = unit(sub(head, neck));
    out.push(Solid::Limb([head, along(head, on, 0.13, on, 0.0)], [0.10, 0.10]));
    out
}

/// One thing drawn on the screen: its place in pixels (left, top, width, height; parts of a pixel make a soft edge).
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Piece {
    /// One colour, as ViceHook takes it.
    Bar { at: [f32; 4], rgba: u32 },
    /// A soft round spot of light: a picture that is bright in the middle and gone at its edge. `tone`: its colour, 0 to
    /// [`TONES`]; `strong`: 0 to 1.
    Spot { at: [f32; 4], tone: u8, strong: f32 },
}

/// The bays as drawn: the pieces, in their order, and where each kept car's number goes and how strong it is.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Painted {
    pub pieces: Vec<Piece>,
    pub numbers: Vec<(usize, P2, f32)>,
    pub off: f64,
}

type Rgb = [f64; 3];
const ORANGE: Rgb = [255.0, 150.0, 90.0];
const PINK: Rgb = [246.0, 112.0, 210.0];
const PURPLE: Rgb = [140.0, 90.0, 255.0];
const ICE: Rgb = [190.0, 225.0, 255.0];
const WHITE: Rgb = [250.0, 250.0, 252.0];

/// The colours start and end this far past the outline (metres).
const MARGIN: f64 = 0.5;
/// The outline and the arrows look like neon tubes (one thick flat line looked like a picture stuck on the ground, seen in game
/// 2026-12-30): a thin core, this thick, that is almost white, in the middle of a room for the tube of `LINE`; the colour is all
/// in the light around it.
const LINE: f64 = 0.10;
const CORE: f64 = 0.046;
const ARROW: f64 = 0.06;
/// The light of a line: three bells, how wide (metres) and how strong (of 1) each is at its middle: the tube, the glow close by,
/// the light on the ground. Each is made of round spots along the line, `APART` of its width from each other (closer changes
/// nothing), whose picture ends at `SPOT` of its width (tools/light_art.py).
const BELLS: [(f64, f64); 3] = [(0.05, 0.85), (0.13, 0.42), (0.34, 0.20)];
const APART: f64 = 1.9;
const SPOT: f64 = 2.4;
/// The light goes this far from the outline at most.
const REACH: f64 = BELLS[2].0 * SPOT;
/// The colours of the spots: so many from the back to the front of a kept car's bay, then a free one's.
pub const TONES: usize = 24;
/// The fill ends under the outline; where that is open it fades out over this far.
const FADE: f64 = 0.14;
/// The light under a car on its bay: how far up the car the colour of the ground goes (metres).
const CLIMB: f64 = 0.17;
/// On the ground along the car's edge: how wide the bell is, and how strong.
const POOL: (f64, f64) = (0.34, 0.50);
/// On the edge itself: how high its middle is, how wide the bell is up and along, and how strong.
const SILL: (f64, f64, f64, f64) = (0.015, 0.06, 0.16, 0.66);
/// No bay is drawn farther than this.
const FAR: f64 = 60.0;

fn mix(a: Rgb, b: Rgb, t: f64) -> Rgb {
    [0, 1, 2].map(|i| a[i] + (b[i] - a[i]) * t)
}

/// The colour of a kept car's bay, `t` from its back (0) to its front (1).
fn colour(t: f64) -> Rgb {
    if t < 0.5 { mix(PURPLE, PINK, t * 2.0) } else { mix(PINK, ORANGE, t * 2.0 - 1.0) }
}

/// From 0 to 1, softly at both ends.
fn smooth(t: f64) -> f64 {
    let t = t.clamp(0.0, 1.0);
    t * t * (3.0 - 2.0 * t)
}

/// What hides the ground, on the screen.
enum Cover {
    /// Within all of these: each a direction outwards (length 1) and how far its side is.
    Sides(Vec<V3>),
    /// From `a` to `b`, `ra` and `rb` thick.
    Limb { a: P2, b: P2, ra: f64, rb: f64 },
}
struct Hide {
    cover: Cover,
    /// Its edge is this many pixels soft.
    soft: f64,
    /// Left, top, right, bottom, with the soft edge.
    around: [f64; 4],
}

impl Hide {
    fn of(view: &View, solid: &Solid) -> Option<Hide> {
        let bounds = |p: &[P2], more: f64| {
            let f = |i: usize, first: f64, pick: fn(f64, f64) -> f64| p.iter().map(|q| q[i]).fold(first, pick);
            [f(0, f64::MAX, f64::min) - more, f(1, f64::MAX, f64::min) - more, f(0, f64::MIN, f64::max) + more, f(1, f64::MIN, f64::max) + more]
        };
        let soft = |deep: f64| (0.07 * view.zoom / deep.max(0.5)).clamp(2.0, 14.0);
        match solid {
            Solid::Car { points, .. } => {
                let line = view.outline(points);
                if line.is_empty() {
                    return None;
                }
                let sides = line.iter().enumerate().filter_map(|(i, a)| {
                    let b = line[(i + 1) % line.len()];
                    let (x, y) = (b[1] - a[1], a[0] - b[0]);
                    let n = x.hypot(y);
                    (n > 1e-6).then(|| [x / n, y / n, (x * a[0] + y * a[1]) / n])
                });
                let nearest = points.iter().map(|p| view.raw(*p)[2]).fold(f64::MAX, f64::min);
                let soft = soft(nearest);
                Some(Hide { cover: Cover::Sides(sides.collect()), soft, around: bounds(&line, soft) })
            }
            Solid::Limb([a, b], [ra, rb]) => {
                let (pa, pb) = (view.place(*a)?, view.place(*b)?);
                let deep = [view.raw(*a)[2], view.raw(*b)[2]];
                let (ra, rb) = (ra * view.zoom / deep[0], rb * view.zoom / deep[1]);
                let soft = soft(deep[0].min(deep[1])) * 0.7;
                Some(Hide { cover: Cover::Limb { a: pa, b: pb, ra, rb }, soft, around: bounds(&[pa, pb], ra.max(rb) + soft) })
            }
        }
    }

    /// How much of the ground is seen at `p`: 0 behind it, 1 clear of it.
    fn seen(&self, p: P2) -> f64 {
        let [l, t, r, b] = self.around;
        if p[0] < l || p[0] > r || p[1] < t || p[1] > b {
            return 1.0;
        }
        let away = match &self.cover {
            Cover::Sides(sides) => sides.iter().map(|s| s[0] * p[0] + s[1] * p[1] - s[2]).fold(f64::MIN, f64::max),
            Cover::Limb { a, b, ra, rb } => {
                let (d, q) = ([b[0] - a[0], b[1] - a[1]], [p[0] - a[0], p[1] - a[1]]);
                let t = ((d[0] * q[0] + d[1] * q[1]) / (d[0] * d[0] + d[1] * d[1]).max(1e-9)).clamp(0.0, 1.0);
                (q[0] - d[0] * t).hypot(q[1] - d[1] * t) - (ra + (rb - ra) * t)
            }
        };
        smooth(away / self.soft + 0.3)
    }
}

/// The lowest corners of a car (a [`Solid::Car`]'s) as the bay `b` sees them: metres to its right and front, and up from its
/// ground. `None`: it does not stand on this bay. Also what turns any place into that.
fn standing(b: &Bay, points: &[V3]) -> Option<([V3; 8], impl Fn(V3) -> V3)> {
    let b = *b;
    let over = b.right[0] * b.front[1] - b.right[1] * b.front[0];
    let to = move |p: V3| {
        let d = sub(p, b.at);
        let (x, y) = ((d[0] * b.front[1] - d[1] * b.front[0]) / over, (b.right[0] * d[1] - b.right[1] * d[0]) / over);
        [x, y, d[2] - b.right[2] * x - b.front[2] * y]
    };
    if over.abs() < 0.1 || points.len() < 8 {
        return None;
    }
    let low: [V3; 8] = std::array::from_fn(|i| to(points[i]));
    let mid = low.iter().fold([0.0; 3], |m, p| along(m, *p, 0.125, *p, 0.0));
    (mid[0].abs() <= b.wide / 2.0 && mid[1].abs() <= b.long / 2.0 && mid[2].abs() <= 1.2).then_some((low, to))
}

/// A lamp of the game's: where, its colour (0 to 255, as light adds up, not as a screen shows it), how far it reaches
/// (metres) and how strong it is.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Lamp {
    pub at: V3,
    pub rgb: [i32; 3],
    pub reach: f64,
    pub strong: f64,
}

/// A lamp hangs this high above the ground, this far inside the car's side and ends (the game's box has the mirrors in it),
/// and reaches this far.
const HANG: f64 = 0.2;
const INSIDE: (f64, f64) = (0.28, 0.25);
const LAMP_REACH: f64 = 2.2;
/// How bright the lamps are is told as the light on the ground this far out from the middle of the car's side.
const OUT: f64 = 0.3;
/// One row's lamps are this far apart at most.
const STEP: f64 = 1.05;

/// A colour of the screen as light: twice as much of it is twice the number.
fn as_light(c: Rgb) -> [i32; 3] {
    c.map(|v| {
        let v = v / 255.0;
        ((if v <= 0.04045 { v / 12.92 } else { ((v + 0.055) / 1.055).powf(2.4) }) * 255.0).round() as i32
    })
}

/// Where the lamps of a car hang, `half` as wide and long: to its right and front from its middle. Down both sides (one row for
/// something as narrow as a bike), one in the middle of each end.
fn under_a_car(half: P2) -> Vec<P2> {
    let (x, y) = ((half[0] - INSIDE.0).max(0.0), (half[1] - INSIDE.1).max(0.0));
    let n = (2.0 * y / STEP).ceil().max(1.0) as usize;
    let mut out = Vec::with_capacity(2 * n + 4);
    for k in 0..=n {
        let v = -y + 2.0 * y * k as f64 / n as f64;
        if x < 0.25 { out.push([0.0, v]) } else { out.extend([[-x, v], [x, v]]) }
    }
    if x > 0.45 {
        out.extend([[0.0, -y], [0.0, y]]);
    }
    out
}

/// The lamps under a car that stands on the bay `b` (its `points` as in [`Solid::Car`]): `bright` light on the ground just beside
/// it. The game's lamps throw no shadows and nothing stops their light, so they hang low, below its floor. Nothing but the car
/// and the bay counts, so a parked car's lamps are the same in every picture, wherever you look from (until 2026-12-30 they
/// moved with the camera, and that was seen). `None`: it does not stand there.
pub fn lamps(b: &Bay, points: &[V3], bright: f64) -> Option<Vec<Lamp>> {
    let (low, _) = standing(b, points)?;
    // From the middle of its back to the middle of its front, and from its left to its right.
    let half = |a: usize, b: usize, c: usize, d: usize| [0, 1].map(|k| (low[c][k] + low[d][k] - low[a][k] - low[b][k]) / 4.0);
    let (front, right) = (half(0, 1, 4, 5), half(6, 7, 2, 3));
    let (l, w) = (front[0].hypot(front[1]), right[0].hypot(right[1]));
    let mid = [0, 1].map(|k| low.iter().map(|p| p[k]).sum::<f64>() / 8.0);
    let (front, right) = (front.map(|v| v / l.max(1e-9)), right.map(|v| v / w.max(1e-9)));
    let places = under_a_car([w, l]);
    // What a lamp of 1 gives on the ground `d` away from under it, and all of them on the way along the car's side.
    let gives = |d: f64| HANG / (HANG * HANG + d * d).powf(1.5);
    let there = |p: P2| places.iter().map(|q| gives((p[0] - q[0]).hypot(p[1] - q[1]))).sum::<f64>();
    let (side, y) = (w + OUT, l - INSIDE.1);
    let beside = (0..=8).map(|k| there([side, y * (f64::from(k) / 8.0 - 0.5)])).sum::<f64>() / 9.0;
    let hung = places.iter().map(|p| {
        let on = [0, 1].map(|k| mid[k] + right[k] * p[0] + front[k] * p[1]);
        let mut at = b.spot(on[0], on[1]);
        at[2] += HANG;
        let c = if b.number > 0 { colour(((on[1] + b.long / 2.0 + MARGIN) / (b.long + 2.0 * MARGIN)).clamp(0.0, 1.0)) } else { ICE };
        Lamp { at, rgb: as_light(c), reach: LAMP_REACH, strong: bright / beside.max(1e-6) }
    });
    Some(hung.collect())
}

/// The car that stands on a bay, as the bay sees it (metres to its right and front).
struct Under {
    /// The car's edge on the ground: corners, and for the side after each a direction outwards (length 1) and how far it is.
    foot: [P2; 8],
    sides: [V3; 8],
    /// The camera: right, front, and how high.
    eye: V3,
}

impl Under {
    fn of(b: &Bay, eye: V3, points: &[V3]) -> Option<Under> {
        let (low, to) = standing(b, points)?;
        let foot = low.map(|p| [p[0], p[1]]);
        let sides = std::array::from_fn(|i| {
            let (a, c) = (foot[i], foot[(i + 1) % 8]);
            let (x, y) = (c[1] - a[1], a[0] - c[0]);
            let n = x.hypot(y).max(1e-9);
            [x / n, y / n, (x * a[0] + y * a[1]) / n]
        });
        Some(Under { foot, sides, eye: to(eye) })
    }

    /// How much of the ground's colour shows at the place on the ground `g`: all of it before the car and at its edge, less
    /// and less up the car's side, which hides `g` from the camera.
    fn shows(&self, g: P2) -> f64 {
        let (mut into, mut out) = (0.0f64, 1.0f64);
        for s in &self.sides {
            let (e, g) = (s[0] * self.eye[0] + s[1] * self.eye[1] - s[2], s[0] * g[0] + s[1] * g[1] - s[2]);
            match (e > 0.0, g > 0.0) {
                (true, false) => into = into.max(e / (e - g)),
                (false, true) => out = out.min(e / (e - g)),
                (true, true) if g < e => into = 1.0,
                (true, true) => out = 0.0,
                (false, false) => {}
            }
        }
        // Past the car: how high the look is where it comes nearest to it.
        let t = if into <= out { into } else { (into + out) / 2.0 };
        1.0 - smooth((self.eye[2] * (1.0 - t) - 0.03) / CLIMB)
    }
}

/// Where the line at `q` (of the pixels counted by `i`: 0 from the left, 1 from the top) goes in and out of the shape `p`.
#[derive(Clone, Copy, Default)]
struct Cuts {
    at: [f64; 8],
    n: usize,
}
impl Cuts {
    fn of(p: &[P2], i: usize, q: f64) -> Cuts {
        let mut c = Cuts::default();
        for (k, a) in p.iter().enumerate() {
            let b = p[(k + 1) % p.len()];
            if (a[i] <= q) != (b[i] <= q) && c.n < 8 {
                c.at[c.n] = a[1 - i] + (b[1 - i] - a[1 - i]) * (q - a[i]) / (b[i] - a[i]);
                c.n += 1;
            }
        }
        c.at[..c.n].sort_by(f64::total_cmp);
        c
    }
    fn spans(&self) -> impl Iterator<Item = (f64, f64)> + '_ {
        self.at[..self.n].chunks_exact(2).map(|s| (s[0], s[1]))
    }
    /// How much of `from`..`to` is inside.
    fn covers(&self, from: f64, to: f64) -> f64 {
        self.spans().map(|(a, b)| (b.min(to) - a.max(from)).max(0.0)).sum::<f64>() / (to - from)
    }
}

/// How a shape is filled: the widest slice, how far its edges may move within one, and how much its strength may change
/// from one bar to the next. Where the strength is not `plain`, or something may stand before it, a slice of such a shape is
/// two pixels wide at most.
struct Care<'a> {
    wide: f64,
    even: f64,
    step: f64,
    plain: Option<&'a dyn Fn(P2) -> bool>,
    /// The bay's own car does not cut this off: it goes on up its edge.
    climbs: bool,
}

/// Draws on one bay's ground.
struct Brush<'a> {
    w: f64,
    h: f64,
    /// The ground (to the right, to the front, 1) to the screen, and back.
    m: [V3; 3],
    back: [V3; 3],
    /// What a metre up adds to a place's way to the screen.
    up: V3,
    hides: Vec<&'a Hide>,
    /// The car on this bay, and what it hides; it is one of `hides` too.
    under: Option<(Under, &'a Hide)>,
    /// Who stands on it, and whether only the outline and its glow are painted: the game lights it, or the car is not yours.
    on: On,
    bare: bool,
    cards: &'a [[f64; 4]],
    out: &'a mut Vec<Piece>,
    /// Room for `run` to work in, kept so it is not asked for again thousands of times a frame.
    bars: Vec<Part>,
    todo: Vec<(f64, f64, f64, f64)>,
}

/// A part of a slice: from, to, the colour, the strength of its first bit, and of all of it times how long.
type Part = (f64, f64, Rgb, f64, f64);

impl Brush<'_> {
    fn seen(&self, p: P2) -> f64 {
        if self.cards.iter().any(|c| p[0] > c[0] && p[0] < c[2] && p[1] > c[1] && p[1] < c[3]) {
            return 0.0;
        }
        self.hides.iter().map(|h| h.seen(p)).fold(1.0, f64::min)
    }

    /// As `seen`, but as if the car on this bay hid nothing.
    fn clear(&self, p: P2) -> f64 {
        let Some((_, own)) = &self.under else { return self.seen(p) };
        if self.cards.iter().any(|c| p[0] > c[0] && p[0] < c[2] && p[1] > c[1] && p[1] < c[3]) {
            return 0.0;
        }
        self.hides.iter().filter(|h| !std::ptr::eq(**h, *own)).map(|h| h.seen(p)).fold(1.0, f64::min)
    }

    /// How much is seen at `p` of something that `climbs` or does not.
    fn shown(&self, p: P2, climbs: bool) -> f64 {
        match &self.under {
            Some((under, own)) if climbs => {
                let clear = self.clear(p);
                if clear <= 0.0 { 0.0 } else { clear * own.seen(p).max(under.shows(self.ground(p))) }
            }
            _ => self.seen(p),
        }
    }

    /// The place on the ground at a place on the screen.
    fn ground(&self, p: P2) -> P2 {
        let q = self.back.map(|r| r[0] * p[0] + r[1] * p[1] + r[2]);
        [q[0] / q[2], q[1] / q[2]]
    }

    /// The shape with the corners `points` (on the ground) on the screen, without what is behind the camera.
    fn on_screen(&self, points: &[P2]) -> Vec<P2> {
        let raw: Vec<V3> = points.iter().map(|p| self.m.map(|r| r[0] * p[0] + r[1] * p[1] + r[2])).collect();
        let mut out = Vec::with_capacity(raw.len() + 2);
        for (i, a) in raw.iter().enumerate() {
            let b = raw[(i + 1) % raw.len()];
            if a[2] > NEAR {
                out.push([a[0] / a[2], a[1] / a[2]]);
            }
            if (a[2] > NEAR) != (b[2] > NEAR) {
                let t = (a[2] - NEAR) / (a[2] - b[2]);
                out.push([(a[0] + (b[0] - a[0]) * t) / NEAR, (a[1] + (b[1] - a[1]) * t) / NEAR]);
            }
        }
        out
    }

    /// Fills the shape with the corners `points` in upright slices, or in flat ones. `look`: the colour (0 to 255) and the
    /// strength at a place on the ground.
    fn fill(&mut self, points: &[P2], upright: bool, care: &Care, look: &dyn Fn(P2) -> (Rgb, f64)) {
        let p = self.on_screen(points);
        if p.len() < 3 {
            return;
        }
        let i = usize::from(!upright);
        let (most_i, most_j) = if upright { (self.w, self.h) } else { (self.h, self.w) };
        let from = p.iter().map(|a| a[i]).fold(f64::MAX, f64::min).max(0.0).floor();
        let to = p.iter().map(|a| a[i]).fold(f64::MIN, f64::max).min(most_i).ceil();
        let at = |q: f64, j: f64| if upright { [q, j] } else { [j, q] };
        let (mut q, mut wide) = (from, 1.0);
        while q < to {
            let mut w = (wide * 2.0f64).min(care.wide).min(to - q);
            let (a, b) = loop {
                let (a, b) = (Cuts::of(&p, i, q + 0.02), Cuts::of(&p, i, q + w - 0.02));
                let even = if w <= 1.0 { care.even.max(1.2) } else { care.even };
                let even = a.n == b.n && a.at[..a.n].iter().zip(&b.at[..b.n]).all(|(a, b)| (a - b).abs() <= even);
                let same = || {
                    a.spans().zip(b.spans()).all(|(s, t)| (self.shown(at(q, (s.0 + s.1) / 2.0), care.climbs) - self.shown(at(q + w, (t.0 + t.1) / 2.0), care.climbs)).abs() < 0.12)
                };
                if w <= 1.0 {
                    break (a, if even { b } else { Cuts { n: 9, ..b } });
                }
                let plain = |c: &Cuts, q: f64| {
                    care.plain.is_none_or(|plain| {
                        let clear = |s: f64, t: f64| self.hides.iter().all(|h| h.around[i] > q + 0.5 || h.around[i + 2] < q - 0.5 || h.around[1 - i] > t || h.around[3 - i] < s);
                        c.spans().all(|(s, t)| clear(s, t) && [0.0, 0.25, 0.5, 0.75, 1.0].iter().all(|k| plain(self.ground(at(q, s + (t - s) * k)))))
                    })
                };
                if even && same() && (w <= 2.0 || plain(&a, q) && plain(&b, q + w)) {
                    break (a, b);
                }
                w = (w / 2.0).floor().max(1.0);
            };
            if b.n <= 8 {
                for (s, t) in a.spans().zip(b.spans()) {
                    self.run(upright, q, w, (s.0 + t.0) / 2.0, (s.1 + t.1) / 2.0, 1.0, care, look);
                }
            } else {
                // The edge runs along this slice, or a corner is in it: how much of each pixel is inside.
                let parts: [Cuts; 8] = std::array::from_fn(|k| Cuts::of(&p, i, q + (k as f64 + 0.5) / 8.0));
                let first = parts.iter().filter(|c| c.n > 0).map(|c| c.at[0]).fold(f64::MAX, f64::min).max(0.0).floor();
                let last = parts.iter().filter(|c| c.n > 0).map(|c| c.at[c.n - 1]).fold(f64::MIN, f64::max).min(most_j).ceil();
                let cover = |j: f64| parts.iter().map(|c| c.covers(j, j + 1.0)).sum::<f64>() / 8.0;
                let mut j = first;
                while j < last {
                    // Pixels covered about as much go together, whole ones only with whole ones.
                    let c = cover(j);
                    let (mut end, mut all) = (j + 1.0, c);
                    while end < last {
                        let next = cover(end);
                        if (next - c).abs() > if c > 0.99 || next > 0.99 { 0.01 } else { 0.1 } {
                            break;
                        }
                        all += next;
                        end += 1.0;
                    }
                    if c > 0.03 {
                        self.run(upright, q, 1.0, j, end, all / (end - j), care, look);
                    }
                    j = end;
                }
            }
            wide = w;
            q += w;
        }
    }

    /// One slice, `w` pixels wide at `q`, from `from` to `to`: a bar for each step of its strength.
    #[allow(clippy::too_many_arguments)]
    fn run(&mut self, upright: bool, q: f64, w: f64, from: f64, to: f64, part: f64, care: &Care, look: &dyn Fn(P2) -> (Rgb, f64)) {
        let to = to.min(if upright { self.h } else { self.w });
        let from = from.max(0.0);
        if to - from < 0.004 {
            return;
        }
        let (mut bars, mut todo) = (std::mem::take(&mut self.bars), std::mem::take(&mut self.todo));
        let see = |j: f64| {
            let p = if upright { [q + w / 2.0, j] } else { [j, q + w / 2.0] };
            let (c, a) = look(self.ground(p));
            (c, if a > 0.0 { a * part * self.shown(p, care.climbs) } else { 0.0 })
        };
        // A pixel, or the end of one: nothing in it to look for.
        if to - from <= 1.5 {
            let (c, strong) = see((from + to) / 2.0);
            (self.bars, self.todo) = (bars, todo);
            self.bar(upright, q, w, (from, to, c, strong, strong * (to - from)));
            return;
        }
        // The parts still to look at, the last first; none is longer than 40 pixels, so nothing thin is missed.
        let n = ((to - from) / 40.0).ceil().max(1.0);
        let cut = |k: f64| if k <= 0.0 { from } else if k >= n { to } else { (from + (to - from) * k / n).round() };
        let mut last = (to, see(to).1);
        for k in (0..n as usize).rev() {
            let first = cut(k as f64);
            let much = see(first).1;
            todo.push((first, last.0, much, last.1));
            last = (first, much);
        }
        while let Some((a, b, fa, fb)) = todo.pop() {
            let mid = (a + b) / 2.0;
            let (c, fm) = see(mid);
            let split = mid.round();
            if b - a > 1.5 && split > a && split < b && ((fa - fb).abs() > care.step || (fm - (fa + fb) / 2.0).abs() > care.step / 2.0) {
                let fs = see(split).1;
                todo.push((split, b, fs, fb));
                todo.push((a, split, fa, fs));
                continue;
            }
            let strong = (fa + fb + 2.0 * fm) / 4.0;
            // As good as the same again: one longer bar. The fainter it is, the less a colour a little off shows.
            let near = (1.8 / strong.max(0.01)).clamp(2.0, 12.0);
            match bars.last_mut() {
                Some(l) if l.1 == a && (l.3 - strong).abs() < care.step * 0.8 && l.2.iter().zip(&c).all(|(x, y)| (x - y).abs() < near) => {
                    l.1 = b;
                    l.4 += strong * (b - a);
                }
                _ => bars.push((a, b, c, strong, strong * (b - a))),
            }
        }
        for part in bars.drain(..) {
            self.bar(upright, q, w, part);
        }
        (self.bars, self.todo) = (bars, todo);
    }

    fn bar(&mut self, upright: bool, q: f64, w: f64, (a, b, c, _, all): Part) {
        let byte = |v: f64| v.clamp(0.0, 255.0).round() as u32;
        let alpha = byte(all / (b - a) * 255.0);
        if alpha > 0 {
            let rgba = byte(c[0]) << 24 | byte(c[1]) << 16 | byte(c[2]) << 8 | alpha;
            let at = if upright { [q, a, w, b - a] } else { [a, q, b - a, w] };
            self.out.push(Piece::Bar { at: at.map(|v| v as f32), rgba });
        }
    }

    /// The light of the line from `a` to `b` (on the ground). It is there where the line is seen: what stands in front of
    /// the line is not cut out of the light, which shines past it.
    fn light(&mut self, a: P2, b: P2, strong: f64, tone: &dyn Fn(P2) -> u8) {
        let long = (b[0] - a[0]).hypot(b[1] - a[1]);
        for (wide, much) in BELLS.into_iter().rev() {
            let n = (long / (wide * APART)).ceil().max(1.0);
            // So many of them together are `much` strong on the line.
            let each = strong * much * long / n / (wide * std::f64::consts::TAU.sqrt());
            for k in 0..n as usize {
                let t = (k as f64 + 0.5) / n;
                let on = [a[0] + (b[0] - a[0]) * t, a[1] + (b[1] - a[1]) * t];
                let [x, y, deep] = self.m.map(|r| r[0] * on[0] + r[1] * on[1] + r[2]);
                if deep <= NEAR {
                    continue;
                }
                let at = [x / deep, y / deep];
                // How wide the bell is on the screen, to the side and down. Never thinner than the pixels can show, but
                // weaker for it.
                let bell = [0, 1].map(|i| ((self.m[i][0] - at[i] * self.m[2][0]) / deep).hypot((self.m[i][1] - at[i] * self.m[2][1]) / deep) * wide);
                let shown = bell.map(|b| b.max(0.7));
                let [hx, hy] = shown.map(|b| b * SPOT);
                if at[0] + hx <= 0.0 || at[0] - hx >= self.w || at[1] + hy <= 0.0 || at[1] - hy >= self.h || hx > 2.0 * self.w {
                    continue;
                }
                let strong = each * bell[0] * bell[1] / (shown[0] * shown[1]) * self.seen(at);
                if strong > 0.003 {
                    self.out.push(Piece::Spot { at: [at[0] - hx, at[1] - hy, hx * 2.0, hy * 2.0].map(|v| v as f32), tone: tone(on), strong: strong as f32 });
                }
            }
        }
    }

    /// The light under the car on this bay: on the ground along the edges of it that you see, and on those edges.
    fn neon(&mut self, strong: f64, tone: &dyn Fn(P2) -> u8) {
        let Some((under, _)) = &self.under else { return };
        let (foot, sides, eye) = (under.foot, under.sides, under.eye);
        let root = std::f64::consts::TAU.sqrt();
        for (i, s) in sides.iter().enumerate() {
            let (a, b) = (foot[i], foot[(i + 1) % 8]);
            let long = (b[0] - a[0]).hypot(b[1] - a[1]);
            let far = (eye[0] - (a[0] + b[0]) / 2.0).hypot(eye[1] - (a[1] + b[1]) / 2.0).max(0.1);
            // A side that turns away from you goes out softly.
            let faces = smooth((s[0] * eye[0] + s[1] * eye[1] - s[2]) / far / 0.15);
            if long < 0.02 || faces <= 0.0 {
                continue;
            }
            let way = [(b[0] - a[0]) / long, (b[1] - a[1]) / long];
            // (how high, the bell up, along and across, how strong)
            for (z, high, wide, deep, much) in [(0.0, 0.0, POOL.0, POOL.0, POOL.1), (SILL.0, SILL.1, SILL.2, 0.05, SILL.3)] {
                let n = (long / (wide * APART)).ceil().max(1.0);
                let each = strong * faces * much * long / n / (wide * root);
                for k in 0..n as usize {
                    let t = long * (k as f64 + 0.5) / n;
                    let on = [a[0] + way[0] * t, a[1] + way[1] * t];
                    let raw = [0, 1, 2].map(|r| self.m[r][0] * on[0] + self.m[r][1] * on[1] + self.m[r][2] + self.up[r] * z);
                    if raw[2] <= 2.0 * NEAR {
                        continue;
                    }
                    let at = [raw[0] / raw[2], raw[1] / raw[2]];
                    // How far a metre along, across and up goes on the screen, to the side and down.
                    let mut own = 0.0f64;
                    let bell = [0, 1].map(|i| {
                        let go = |d: V3| (0..3).map(|j| d[j] * ([self.m[i][0], self.m[i][1], self.up[i]][j] - at[i] * [self.m[2][0], self.m[2][1], self.up[2]][j])).sum::<f64>() / raw[2];
                        let next = (go([way[0], way[1], 0.0]) * wide).abs();
                        let all = next.hypot(go([s[0], s[1], 0.0]) * deep).hypot(go([0.0, 0.0, 1.0]) * high);
                        own = own.max(next / all.max(1e-9));
                        all
                    });
                    let shown = bell.map(|b| b.max(0.7));
                    let [hx, hy] = shown.map(|b| b * SPOT);
                    if at[0] + hx <= 0.0 || at[0] - hx >= self.w || at[1] + hy <= 0.0 || at[1] - hy >= self.h || hx > 2.0 * self.w {
                        continue;
                    }
                    // Seen from its end the spots of an edge lie on each other: no brighter for it.
                    let strong = own * each * bell[0] * bell[1] / (shown[0] * shown[1]) * self.clear(at);
                    if strong > 0.003 {
                        self.out.push(Piece::Spot { at: [at[0] - hx, at[1] - hy, hx * 2.0, hy * 2.0].map(|v| v as f32), tone: tone(on), strong: strong.min(1.0) as f32 });
                    }
                }
            }
        }
    }

    /// Whether what goes from `a` to `b` (on the ground) is better cut in upright slices: it lies flat on the screen.
    fn flat(&self, a: P2, b: P2) -> bool {
        let p = self.on_screen(&[a, b, b]);
        p.len() < 2 || (p[1][0] - p[0][0]).abs() >= (p[1][1] - p[0][1]).abs()
    }

    fn bay(&mut self, b: &Bay) {
        let kept = b.number > 0;
        let (hw, hl) = (b.wide / 2.0, b.long / 2.0);
        let round = 0.38f64.min(hw * 0.6);
        let part = move |u: f64| ((u + hl + MARGIN) / (2.0 * (hl + MARGIN))).clamp(0.0, 1.0);
        let tone = move |p: P2| if kept { ((part(p[1]) * TONES as f64) as usize).min(TONES - 1) as u8 } else { TONES as u8 };
        let core = move |p: P2| if kept { mix(colour(part(p[1])), [255.0; 3], 0.86) } else { WHITE };
        // A place `r` from the middle of the round corner to the right and front, `turn` from the right to the front.
        let corner = move |turn: f64, r: f64| [hw - round + r * turn.cos(), hl - round + r * turn.sin()];
        let quarter = std::f64::consts::FRAC_PI_2;

        // The fill: stronger to the front.
        let edge = LINE * 0.6;
        let gap = if kept { [-0.01, -0.01] } else { [0.145 * b.wide, (0.11 * b.long).min(0.55)] };
        // How much of the fill is there: less towards an open part of the outline.
        let open = move |p: P2| {
            let one = |along: f64, gap: f64, inside: f64| 1.0 - (1.0 - smooth((along.abs() - gap) / 0.15)) * (1.0 - smooth(inside / FADE));
            one(p[1], gap[1], hw - edge - p[0].abs()) * one(p[0], gap[0], hl - edge - p[1].abs())
        };
        let plain = |p: P2| kept || open(p) > 0.97;
        let mut shape = Vec::with_capacity(24);
        for (k, (x, y)) in [(1.0, 1.0), (-1.0, 1.0), (-1.0, -1.0), (1.0, -1.0)].into_iter().enumerate() {
            for n in 0..6 {
                let turn = quarter * f64::from(n) / 5.0;
                let p = corner(if k % 2 == 0 { turn } else { quarter - turn }, round - edge);
                shape.push([p[0] * x, p[1] * y]);
            }
        }
        let fill = move |p: P2| {
            let t = part(p[1]);
            let much = if t < 0.5 { 18.0 + 22.0 * t * 2.0 } else { 40.0 + 65.0 * (t * 2.0 - 1.0) };
            if kept {
                return (colour(t), much / 255.0);
            }
            (ICE, much / 255.0 * 0.45 * open(p))
        };
        let on = self.on_screen(&shape);
        let tall = |i: usize| on.iter().map(|p| p[i]).fold(f64::MIN, f64::max) - on.iter().map(|p| p[i]).fold(f64::MAX, f64::min);
        if on.len() < 3 {
            return;
        }
        // Along the lines where the fill is the same everywhere.
        let upright = !self.flat([-hw, 0.0], [hw, 0.0]);
        let thick = (tall(usize::from(!upright)).min(if upright { self.w } else { self.h }) / 130.0).ceil().clamp(1.0, 6.0);
        if !self.bare {
            self.fill(&shape, upright, &Care { wide: thick, even: 1e9, step: if kept { 0.025 } else { 0.014 }, plain: Some(&plain), climbs: true }, &fill);
            self.neon(if kept { 1.0 } else { 0.6 }, &tone);
        }

        // The outline: straight pieces and round corners along the middle of the line; a free bay's is open in the middle
        // of each side.
        let mid = round - LINE / 2.0;
        let strong = if kept { 1.0 } else { 0.7 };
        let (side, end) = (hw - LINE / 2.0, hl - LINE / 2.0);
        for (x, y) in [(1.0, 1.0), (-1.0, 1.0), (-1.0, -1.0), (1.0, -1.0)] {
            let to = |p: P2| [p[0] * x, p[1] * y];
            let mut bits = vec![(to([side, gap[1]]), to([side, hl - round])), (to([gap[0], end]), to([hw - round, end]))];
            // One light for the whole side of a kept car's bay, not two halves.
            if kept {
                bits = match (x > 0.0, y > 0.0) {
                    (true, true) => vec![([side, round - hl], [side, hl - round])],
                    (false, true) => vec![([round - hw, end], [hw - round, end])],
                    (false, false) => vec![([-side, round - hl], [-side, hl - round])],
                    (true, false) => vec![([round - hw, -end], [hw - round, -end])],
                };
            }
            bits.retain(|(a, b)| (a[0] - b[0]).hypot(a[1] - b[1]) > 0.02);
            for (a, b) in bits {
                self.light(a, b, strong, &tone);
            }
            for k in 0..3 {
                let at = |n: u32| to(corner(quarter * f64::from(n) / 3.0, mid));
                self.light(at(k), at(k + 1), strong, &tone);
            }
        }
        // Three arrows to the front, the first the brightest. None under a car: only shreds of them would show.
        let (first, step, arm) = if b.long < 3.2 { (0.4, 0.32, 0.30) } else { (0.55, 0.55, 0.62) };
        let arrows = [1.0, 0.65, 0.37].into_iter().enumerate().map(|(k, much)| (hl - first - step * k as f64, much * if kept { 1.0 } else { 0.8 })).filter(|_| self.on == On::Nobody);
        let arrows: Vec<(f64, f64)> = arrows.collect();
        for &(tip, much) in &arrows {
            for x in [-arm, arm] {
                self.light([0.0, tip], [x, tip - 0.7 * arm], much * strong, &tone);
            }
        }
        // The lines over their light.
        let line = Care { wide: 32.0, even: 0.5, step: 0.05, plain: None, climbs: false };
        let near = (LINE - CORE) / 2.0;
        let (hw, hl, round) = (hw - near, hl - near, round - near);
        let corner = move |turn: f64, r: f64| [hw - round + r * turn.cos(), hl - round + r * turn.sin()];
        for (x, y) in [(1.0, 1.0), (-1.0, 1.0), (-1.0, -1.0), (1.0, -1.0)] {
            let to = |p: P2| [p[0] * x, p[1] * y];
            let look = |p: P2| (core(p), 1.0);
            // A little into the round corner, so no thin gap shows.
            let over = 0.01;
            for quad in [
                [[hw - CORE, gap[1]], [hw, gap[1]], [hw, hl - round + over], [hw - CORE, hl - round + over]],
                [[gap[0], hl - CORE], [gap[0], hl], [hw - round + over, hl], [hw - round + over, hl - CORE]],
            ] {
                let quad = quad.map(to);
                let upright = self.flat(quad[0], quad[3]);
                self.fill(&quad, upright, &line, &look);
            }
            // As many straight bits as it takes to look round.
            let ends = self.on_screen(&[to(corner(0.0, round)), to(corner(quarter, round)), to(corner(quarter, round))]);
            let size = ends.first().zip(ends.get(1)).map_or(120.0, |(a, b)| (a[0] - b[0]).hypot(a[1] - b[1]));
            let bits = (size / 10.0).ceil().clamp(4.0, 12.0) as u32;
            let ring: Vec<P2> = (0..=bits).map(|n| to(corner(quarter * f64::from(n) / f64::from(bits), round))).collect();
            let inner = (0..=bits).rev().map(|n| to(corner(quarter * f64::from(n) / f64::from(bits), round - CORE)));
            let upright = self.flat(ring[0], ring[bits as usize]);
            let ring: Vec<P2> = ring.into_iter().chain(inner).collect();
            self.fill(&ring, upright, &line, &look);
        }
        for (tip, much) in arrows {
            let (o, back) = (ARROW / 2.0 * 1.2207, tip - 0.7 * arm);
            let v = [[0.0, tip + o], [arm, back + o], [arm, back - o], [0.0, tip - o], [-arm, back - o], [-arm, back + o]];
            let upright = self.flat([-arm, back], [arm, back]);
            self.fill(&v, upright, &Care { step: 0.04, ..line }, &|p| (core(p), much));
        }
    }
}

/// The bays of `lot` on a `w` x `h` window. Nothing but light is drawn on the `cards` (left, top, right, bottom).
/// `None`: the camera is not known, or it is inside a car.
pub fn paint(lot: &Lot, w: f64, h: f64, cards: &[[f64; 4]]) -> Option<Painted> {
    let view = View::of(&lot.eye, w, h)?;
    let hides = |s: &&Solid| !matches!(s, Solid::Car { within: true, .. });
    let (hiding, whose): (Vec<Hide>, Vec<&Solid>) = lot.solids.iter().filter(hides).filter_map(|s| Some((Hide::of(&view, s)?, s))).unzip();
    let mut out = Painted { off: view.off, ..Painted::default() };
    let away = |b: &Bay| dot(sub(b.at, view.at), sub(b.at, view.at)).sqrt();
    let mut bays: Vec<&Bay> = lot.bays.iter().filter(|b| away(b) < FAR).collect();
    bays.sort_by(|a, b| away(b).total_cmp(&away(a)));
    for b in bays {
        if dot(sub(view.at, b.at), cross(b.right, b.front)) < 0.05 {
            continue; // seen from below
        }
        let on = On::of(b, &lot.solids);
        if on == On::Stranger && b.number == 0 {
            continue; // free, but not now
        }
        let o = sub(b.at, view.at);
        let m = [0, 1, 2].map(|r| [dot(view.m[r], b.right), dot(view.m[r], b.front), dot(view.m[r], o)]);
        let Some(back) = inverse(m) else { continue };
        let (hw, hl) = (b.wide / 2.0 + REACH, b.long / 2.0 + REACH);
        let shape = view.outline(&[b.spot(-hw, -hl), b.spot(hw, -hl), b.spot(hw, hl), b.spot(-hw, hl)]);
        let [l, t, r, d] = shape.iter().fold([f64::MAX, f64::MAX, f64::MIN, f64::MIN], |[l, t, r, d], p| [l.min(p[0]), t.min(p[1]), r.max(p[0]), d.max(p[1])]);
        if shape.is_empty() || r < 0.0 || d < 0.0 || l > w || t > h {
            continue;
        }
        let hides: Vec<&Hide> = hiding.iter().filter(|s| s.around[0] < r && s.around[2] > l && s.around[1] < d && s.around[3] > t).collect();
        let under = hiding.iter().zip(&whose).find_map(|(h, s)| match s {
            Solid::Car { points, .. } => Some((Under::of(b, view.at, points)?, h)),
            Solid::Limb(..) => None,
        });
        let up = [0, 1, 2].map(|r| view.m[r][2]);
        let mut brush = Brush { w, h, m, back, up, hides, under, on, bare: b.lit || on == On::Stranger, cards, out: &mut out.pieces, bars: Vec::new(), todo: Vec::new() };
        brush.bay(b);
        if b.number > 0
            && let Some((at, strong)) = number_at(&view, b, &hiding, cards)
        {
            out.numbers.push((b.number, at, strong));
        }
    }
    Some(out)
}

/// Where a bay's number goes: beside the end or side nearest to you that no car hides; and how strong it is. People only
/// make it fainter: they move all the time, and it must not jump from one end to the other with every step.
fn number_at(view: &View, b: &Bay, hiding: &[Hide], cards: &[[f64; 4]]) -> Option<(P2, f32)> {
    let (hw, hl) = (b.wide / 2.0 + 0.3, b.long / 2.0 + 0.3);
    let mut ends = [b.spot(0.0, hl), b.spot(0.0, -hl), b.spot(hw, 0.0), b.spot(-hw, 0.0)];
    let far = |p: &V3| dot(sub(*p, view.at), sub(*p, view.at));
    ends.sort_by(|a, b| far(a).total_cmp(&far(b)));
    let edge = view.h * 0.02;
    let on: Vec<P2> = ends
        .iter()
        .filter_map(|p| view.place(*p))
        .filter(|p| p[0] > edge && p[0] < view.w - edge && p[1] > edge && p[1] < view.h - edge)
        .filter(|p| !cards.iter().any(|c| p[0] > c[0] - edge && p[0] < c[2] + edge && p[1] > c[1] - edge && p[1] < c[3] + edge))
        .collect();
    let car = |s: &Hide| matches!(s.cover, Cover::Sides(_));
    let hidden = |p: &P2| hiding.iter().any(|s| car(s) && s.seen(*p) < 0.5);
    let at = on.iter().copied().find(|p| !hidden(p)).or(on.first().copied())?;
    let clear = hiding.iter().filter(|s| !car(s)).map(|s| s.seen(at)).fold(1.0, f64::min);
    Some((at, (0.25 + 0.75 * clear) as f32))
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A camera of the kind the game has, and what the game would say about its four points (`wrong`: its lens is
    /// really this much longer than it says).
    fn eye(at: V3, turn: V3, lens: f64, wrong: f64) -> Eye {
        let mut e = Eye { at, turn, lens, seen: None };
        let [right, up, ahead] = e.axes();
        let k = 0.5 / (lens.to_radians() / 2.0).tan() * wrong;
        e.seen = Some(e.tests().map(|p| {
            let d = sub(p, at);
            let deep = dot(d, ahead);
            [0.5 + dot(d, right) / deep * k * 9.0 / 16.0, 0.5 - dot(d, up) / deep * k]
        }));
        e
    }
    fn bay(x: f64, y: f64, heading: f64, number: usize) -> Bay {
        Bay::new([x, y, 0.0], heading, [0.0; 2], 5.0, 2.4, number)
    }
    fn lot(eye: Eye, bays: Vec<Bay>) -> Lot {
        Lot { eye, bays, solids: Vec::new() }
    }
    fn right_bars(p: &Painted, w: i32, h: i32) {
        for b in &p.pieces {
            let (Piece::Bar { at, .. } | Piece::Spot { at, .. }) = b;
            assert!(at.iter().all(|v| v.is_finite()) && at[2] > 0.0 && at[3] > 0.0, "{b:?}");
            assert!(at[0] < w as f32 && at[1] < h as f32 && at[0] + at[2] > 0.0 && at[1] + at[3] > 0.0, "{b:?}");
            if let Piece::Bar { rgba, .. } = b {
                assert!(at[0] >= 0.0 && at[1] >= 0.0 && at[0] + at[2] <= w as f32 && at[1] + at[3] <= h as f32 && rgba & 255 > 0, "{b:?}");
            }
        }
        for (_, at, _) in &p.numbers {
            assert!(at[0] >= 0.0 && at[1] >= 0.0 && at[0] <= f64::from(w) && at[1] <= f64::from(h), "{at:?}");
        }
    }

    #[test]
    fn what_is_ahead_is_in_the_middle() {
        // Looking north (heading 0), then west, level.
        for (z, p) in [(0.0, [100.0, 210.0, 5.0]), (std::f64::consts::FRAC_PI_2, [90.0, 200.0, 5.0])] {
            let v = View::of(&eye([100.0, 200.0, 5.0], [0.0, 0.0, z], 50.0, 1.0), 1920.0, 1080.0).unwrap();
            let at = v.place(p).unwrap();
            assert!((at[0] - 960.0).abs() < 1e-6 && (at[1] - 540.0).abs() < 1e-6 && v.off < 1e-6, "{at:?}");
        }
        // Right is right, up is up.
        let v = View::of(&eye([0.0; 3], [0.0; 3], 50.0, 1.0), 1920.0, 1080.0).unwrap();
        let at = v.place([1.0, 10.0, 1.0]).unwrap();
        assert!(at[0] > 960.0 && at[1] < 540.0);
        assert_eq!(v.place([0.0, -10.0, 0.0]), None, "behind you");
    }

    #[test]
    fn the_games_own_places_win() {
        // The lens is really longer than the camera says: the four points put it right.
        let v = View::of(&eye([0.0, 0.0, 2.0], [-0.2, 0.0, 0.4], 50.0, 1.1), 1920.0, 1080.0).unwrap();
        let truth = View::of(&eye([0.0, 0.0, 2.0], [-0.2, 0.0, 0.4], (((25.0f64).to_radians().tan()) / 1.1).atan().to_degrees() * 2.0, 1.0), 1920.0, 1080.0).unwrap();
        for p in [[-3.0, 9.0, 0.0], [2.0, 6.0, 0.0], [-9.0, 14.0, 0.5]] {
            let (a, b) = (v.place(p).unwrap(), truth.place(p).unwrap());
            assert!((a[0] - b[0]).hypot(a[1] - b[1]) < 0.01, "{a:?} {b:?}");
        }
        assert!(v.off > 5.0);
        let mut none = eye([0.0; 3], [0.0; 3], 50.0, 1.0);
        none.seen = None;
        let v = View::of(&none, 1920.0, 1080.0).expect("the game has no word for one of them now: what the camera says is enough");
        assert!((v.place([0.0, 10.0, 0.0]).unwrap()[0] - 960.0).abs() < 1e-6);
        assert!(View::of(&eye([0.0; 3], [0.0; 3], 50.0, 9.0), 1920.0, 1080.0).is_none(), "far off: nothing is drawn");
        assert!(View::of(&eye([f64::NAN; 3], [0.0; 3], 50.0, 1.0), 1920.0, 1080.0).is_none());
    }

    #[test]
    fn a_rolled_camera_rolls_the_picture() {
        let v = View::of(&eye([0.0; 3], [0.0, 0.3, 0.0], 50.0, 1.0), 1920.0, 1080.0).unwrap();
        let [right, up, ahead] = Eye { turn: [0.3, 0.3, 1.0], ..Eye::default() }.axes();
        assert!(dot(right, up).abs() < 1e-9 && dot(right, ahead).abs() < 1e-9 && dot(up, ahead).abs() < 1e-9);
        assert!((v.place([0.0, 5.0, 0.0]).unwrap()[0] - 960.0).abs() < 1e-6);
    }

    #[test]
    fn bays_from_anywhere() {
        let bays = vec![bay(0.0, 12.0, 3.0, 1), bay(3.0, 12.0, 3.0, 0), bay(0.0, 0.5, 1.0, 2), bay(-20.0, 30.0, 0.2, 3), bay(0.0, -9.0, 0.0, 4)];
        // Ahead, standing in one, down at your feet, at the sky, behind, along the ground.
        for (turn, height) in [([-0.15, 0.0, 0.0], 2.0), ([-0.6, 0.0, 0.7], 1.6), ([-1.5, 0.0, 0.0], 2.2), ([1.2, 0.0, 0.0], 2.0), ([-0.1, 0.05, 3.1], 1.0), ([0.0, 0.0, 0.0], 0.08)] {
            for (w, h) in [(1920, 1080), (2560, 1080), (1280, 1024)] {
                let mut e = eye([0.0, 0.0, height], turn, 50.0, 1.0);
                // The game's points for this window's shape.
                e.seen = e.seen.map(|s| s.map(|[x, y]| [0.5 + (x - 0.5) * 16.0 / 9.0 * f64::from(h) / f64::from(w), y]));
                let p = paint(&lot(e, bays.clone()), f64::from(w), f64::from(h), &[[48.0, 44.0, 488.0, 574.0]]).unwrap();
                right_bars(&p, w, h);
                println!("{turn:?} {height} {w}: {}", told(&p));
                assert!(p.pieces.len() < 14_000, "{turn:?} {height}: {}", p.pieces.len());
                let under = |x: f32, y: f32| x > 56.0 && x < 480.0 && y > 52.0 && y < 566.0;
                assert!(!p.pieces.iter().any(|b| matches!(b, Piece::Bar { at, rgba } if rgba & 255 > 8 && under(at[0] + at[2] / 2.0, at[1] + at[3] / 2.0))), "no line under the menu");
                assert_eq!(p.pieces.is_empty(), turn[0] > 1.0, "{turn:?}");
            }
        }
    }

    #[test]
    fn a_car_hides_the_ground_behind_it() {
        let e = eye([0.0, 0.0, 2.0], [-0.12, 0.0, 0.0], 40.0, 1.0);
        let one = lot(e, vec![bay(0.0, 14.0, std::f64::consts::PI, 1)]);
        let open = paint(&one, 1920.0, 1080.0, &[]).unwrap();
        let mut parked = one.clone();
        parked.solids.push(car_shape([0.0, 14.0, 0.6], std::f64::consts::PI, [-0.95, -2.3, -0.6], [0.95, 2.3, 0.7]));
        let shut = paint(&parked, 1920.0, 1080.0, &[]).unwrap();
        let area = |p: &Painted| p.pieces.iter().map(|b| if let Piece::Bar { at, rgba } = b { at[2] * at[3] * (rgba & 255) as f32 } else { 0.0 }).sum::<f32>();
        assert!(area(&shut) < area(&open) * 0.7 && area(&shut) > 0.0, "{} {}", area(&shut), area(&open));
        let v = View::of(&e, 1920.0, 1080.0).unwrap();
        // The front line, nearer to you than the car, stays; the back line is gone.
        let row = |y: f64| v.place([0.0, y, 0.0]).unwrap()[1] as i32;
        let at_middle = |p: &Painted, y: i32| {
            let y = y as f32;
            p.pieces.iter().any(|b| matches!(b, Piece::Bar { at, rgba } if rgba & 255 > 60 && at[1] <= y + 1.0 && at[1] + at[3] > y - 1.0 && at[0] <= 960.0 && at[0] + at[2] > 960.0))
        };
        assert!(at_middle(&shut, row(11.55)) && !at_middle(&shut, row(16.4)) && at_middle(&open, row(16.4)));
        // Its number is in front of it.
        assert!(shut.numbers[0].1[1] > v.place([0.0, 11.5, 0.0]).unwrap()[1]);
    }

    #[test]
    fn a_whole_lot_is_quick() {
        let e = eye([0.0, 0.0, 2.6], [-0.15, 0.0, 0.0], 50.0, 1.0);
        let mut l = lot(e, (0..12).map(|i| bay(f64::from(i % 6) * 3.0 - 7.5, 6.0 + f64::from(i / 6) * 7.0, 3.1, i as usize % 4)).collect());
        l.solids = (0..20).map(|i| car_shape([f64::from(i) * 3.0 - 30.0, 24.0, 0.6], 0.0, [-0.95, -2.3, -0.6], [0.95, 2.3, 0.7])).collect();
        // The mockup's garage: five cars on their spots, three free ones.
        let spots = [(1, -3.6, 20.4, -88.0, 5.0, 2.4), (2, -6.75, 14.5, -40.0, 4.9, 2.4), (3, 5.2, 14.25, 86.0, 2.6, 1.3), (4, 4.25, 23.4, 28.0, 4.9, 2.2), (5, 7.05, 23.7, 12.0, 5.2, 2.3), (0, -0.75, 10.7, 30.0, 5.0, 2.4), (0, 2.2, 9.9, 30.0, 5.0, 2.4), (0, 0.75, 18.4, 10.0, 5.0, 2.3)];
        let mut garage = lot(eye([0.0, 0.0, 1.96], [-(80.0f64 / 1200.0).atan(), 0.0, 0.0], 33.4, 1.0), Vec::new());
        for (n, x, y, deg, long, wide) in spots {
            let heading = std::f64::consts::PI - f64::to_radians(deg);
            garage.bays.push(Bay::new([x, y, 0.0], heading, [0.0; 2], long, wide, n));
            if n > 0 {
                garage.solids.push(car_shape([x, y, 0.6], heading, [0.25 - wide / 2.0, 0.1 - long / 2.0, -0.6], [wide / 2.0 - 0.25, long / 2.0 - 0.1, 0.65]));
            }
        }
        for (name, l) in [("12 bays close by", l), ("the mockup's garage", garage)] {
            let mut best = f64::MAX;
            let mut n = 0;
            for _ in 0..30 {
                let t = std::time::Instant::now();
                n = paint(&l, 1920.0, 1080.0, &[[48.0, 44.0, 488.0, 574.0]]).unwrap().pieces.len();
                best = best.min(t.elapsed().as_secs_f64() * 1000.0);
            }
            let mut lines = l.clone();
            lines.bays.iter_mut().for_each(|b| b.lit = true);
            println!("{name}: {n} pieces, {best:.2} ms; the lines and their glow alone {}", told(&paint(&lines, 1920.0, 1080.0, &[[48.0, 44.0, 488.0, 574.0]]).unwrap()));
            assert!(n < 14_000);
        }
    }

    /// How many bars and spots, for the eye.
    fn told(p: &Painted) -> String {
        let spots = p.pieces.iter().filter(|p| matches!(p, Piece::Spot { .. })).count();
        format!("{} bars, {spots} spots", p.pieces.len() - spots)
    }

    /// The strength at each pixel of a 960 x 540 window when only what `pick` takes is drawn: a pixel partly under a piece gets
    /// that part of it, as Direct2D does it.
    fn strength(p: &Painted, pick: fn(&Piece) -> bool) -> Vec<f64> {
        const W: usize = 960;
        const H: usize = 540;
        let mut out = vec![0.0f64; W * H];
        for piece in p.pieces.iter().filter(|p| pick(p)) {
            let (Piece::Bar { at, .. } | Piece::Spot { at, .. }) = piece;
            let [x, y, w, h] = at.map(f64::from);
            for j in y.max(0.0) as usize..(y + h).ceil().min(H as f64).max(0.0) as usize {
                for i in x.max(0.0) as usize..(x + w).ceil().min(W as f64).max(0.0) as usize {
                    let (l, t) = (i as f64, j as f64);
                    let part = ((x + w).min(l + 1.0) - x.max(l)).max(0.0) * ((y + h).min(t + 1.0) - y.max(t)).max(0.0);
                    let a = match piece {
                        Piece::Bar { rgba, .. } => f64::from(rgba & 255) / 255.0,
                        Piece::Spot { strong, .. } => {
                            let d = [(l + 0.5 - x) / w, (t + 0.5 - y) / h].map(|d| (d * 2.0 - 1.0) * SPOT);
                            let bell = |r: f64| (-r / 2.0).exp();
                            f64::from(*strong) * ((bell(d[0] * d[0] + d[1] * d[1]) - bell(SPOT * SPOT)) / (1.0 - bell(SPOT * SPOT))).max(0.0)
                        }
                    } * part;
                    let o = &mut out[j * W + i];
                    *o += (1.0 - *o) * a;
                }
            }
        }
        out
    }

    /// Free and taken bays from close by, with a car on one and a person before them.
    fn close_by(turned: f64) -> Lot {
        let mut l = lot(eye([0.0, 0.0, 2.4], [-0.45, 0.0, 0.0], 50.0, 1.0), vec![bay(-2.0, 6.0, turned, 0), bay(1.6, 5.5, turned + 0.2, 1)]);
        l.solids.push(car_shape([1.6, 5.5, 0.6], turned + 0.2, [-0.95, -2.3, -0.6], [0.95, 2.3, 0.7]));
        l.solids.extend(person_shape([-0.9, 4.0, 1.0]));
        l
    }

    #[test]
    fn the_light_is_never_cut() {
        for turned in [0.0, 0.4, 0.9, 1.57, 2.6] {
            let p = paint(&close_by(turned), 960.0, 540.0, &[]).unwrap();
            // The light on the ground, and all of it with the bright tube, whose own light changes fast from one pixel to the next.
            let most = |light: &[f64], by: usize| (0..light.len() - by).filter(|i| by != 1 || i % 960 != 959).map(|i| (light[i] - light[i + by]).abs()).fold(0.0, f64::max);
            let wide = strength(&p, |p| matches!(p, Piece::Spot { at, .. } if at[3] > 14.0));
            let all = strength(&p, |p| matches!(p, Piece::Spot { .. }));
            let top = |light: &[f64]| light.iter().copied().fold(0.0, f64::max);
            println!("turned {turned}: {}, brightest {:.2} and {:.2}, largest step to the side {:.3} and {:.3}, down {:.3} and {:.3}", told(&p), top(&wide), top(&all), most(&wide, 1), most(&all, 1), most(&wide, 960), most(&all, 960));
            assert!(top(&wide) > 0.3 && most(&wide, 1) < 0.1 && most(&wide, 960) < 0.1, "{turned}");
            assert!(top(&all) > 0.7 && most(&all, 1) < 0.2 && most(&all, 960) < 0.4, "{turned}");
        }
    }

    #[test]
    fn the_light_goes_on_under_the_car() {
        const W: usize = 960;
        for turned in [0.0, 0.5, 1.57, 2.4, std::f64::consts::PI] {
            let e = eye([0.0, 0.0, 2.2], [-0.2, 0.0, 0.0], 40.0, 1.0);
            let mut l = lot(e, vec![bay(0.0, 9.0, turned, 1)]);
            l.solids.push(car_shape([0.0, 9.0, 0.62], turned, [-0.95, -2.3, -0.6], [0.95, 2.3, 0.7]));
            let (p, v) = (paint(&l, 960.0, 540.0, &[]).unwrap(), View::of(&e, 960.0, 540.0).unwrap());
            let all = strength(&p, |_| true);
            // The place nearest to you on the car's edge, and up its side from there.
            let Solid::Car { points, .. } = &l.solids[0] else { unreachable!() };
            let near = points[..8].iter().zip(points[..8].iter().cycle().skip(1)).map(|(a, b)| along([0.0; 3], *a, 0.5, *b, 0.5)).min_by(|a, b| a[1].hypot(a[0]).total_cmp(&b[1].hypot(b[0]))).unwrap();
            let at = |z: f64| {
                let [x, y] = v.place([near[0], near[1], 0.02 + z]).unwrap();
                all[y as usize * W + x as usize]
            };
            let up: Vec<f64> = (0..=20).map(|i| at(f64::from(i) * 0.05)).collect();
            println!("turned {turned}: {}", up.iter().map(|a| format!("{a:.2} ")).collect::<String>());
            assert!(up[0] > 0.45 && up[1] > 0.3, "strongest at the car's edge: {up:?}");
            assert!(up.windows(2).all(|w| w[1] <= w[0] + 0.03 && w[0] - w[1] < 0.4), "less and less up its side: {up:?}");
            assert!(up[8..].iter().all(|a| *a < 0.03), "none on its body: {up:?}");
            // No darker between the outline and the car than at the car: that looked cut off.
            let ahead = (0..12).map(|i| v.place([near[0] * (1.0 - f64::from(i) * 0.002), near[1] - f64::from(i) * 0.012, 0.02]).unwrap()).map(|q| all[q[1] as usize * W + q[0] as usize]).fold(1.0, f64::min);
            assert!(ahead > up[0] * 0.7, "{ahead} before it, {} at it", up[0]);
            // A car in front of it hides that light too, whoever's it is.
            let mut two = l.clone();
            two.solids.push(car_shape([near[0], near[1] - 2.4, 0.62], 1.57, [-0.95, -2.3, -0.6], [0.95, 2.3, 0.7]));
            let behind = strength(&paint(&two, 960.0, 540.0, &[]).unwrap(), |_| true);
            let [x, y] = v.place([near[0], near[1], 0.05]).unwrap();
            assert!(behind[y as usize * W + x as usize] < 0.12, "{turned}: {}", behind[y as usize * W + x as usize]);
        }
    }

    /// What the lamps put on the ground at `p` (its height counts), as light adds up: red, green and blue together.
    fn on_the_ground(lamps: &[Lamp], p: V3) -> f64 {
        lamps.iter().map(|l| { let d = sub(p, l.at); let far = dot(d, d).sqrt(); if far < l.reach { l.strong * -d[2] / far.powi(3) } else { 0.0 } }).sum()
    }

    fn corners(s: &Solid) -> &[V3] {
        let Solid::Car { points, .. } = s else { unreachable!() };
        points
    }

    #[test]
    fn lamps_hang_under_the_cars() {
        for (turned, slope) in [(0.0, [0.0; 2]), (0.5, [0.05, -0.03]), (1.57, [0.1, 0.0]), (3.9, [0.0, 0.1])] {
            let kept = Bay::new([0.0, 9.0, 0.0], turned, slope, 5.2, 2.6, 3);
            let car = car_shape([0.1, 9.1, 0.62], turned, [-1.05, -2.4, -0.6], [1.05, 2.4, 0.7]);
            assert!(lamps(&bay(8.0, 9.0, 0.0, 0), corners(&car), 500.0).is_none(), "not on that one");
            let lamps = lamps(&kept, corners(&car), 500.0).unwrap();
            assert!((8..=14).contains(&lamps.len()), "{}", lamps.len());
            let (s, c) = turned.sin_cos();
            for lamp in &lamps {
                // Under the car, and as high above its sloping ground as they should be.
                let d = sub(lamp.at, [0.1, 9.1, 0.0]);
                let (right, front) = (d[0] * c + d[1] * s, d[1] * c - d[0] * s);
                assert!(right.abs() < 0.9 && front.abs() < 2.25, "{right} {front}");
                let ground = dot(sub(kept.at, lamp.at), cross(kept.right, kept.front)) / cross(kept.right, kept.front)[2];
                assert!((-ground - HANG).abs() < 0.01, "{ground}");
                assert!(lamp.rgb.iter().all(|v| (0..=255).contains(v)) && lamp.strong > 0.0 && lamp.strong < 2000.0, "{lamp:?}");
            }
            // As much light as was asked for all along the car's side, no dark gaps between the lamps.
            if slope == [0.0; 2] {
                let along: Vec<f64> = (-20..=20).map(|i| on_the_ground(&lamps, [0.1 + 1.01 + OUT, 9.1 + f64::from(i) * 0.1, 0.0])).collect();
                let (least, most) = along.iter().fold((f64::MAX, 0.0f64), |(a, b), v| (a.min(*v), b.max(*v)));
                println!("{} lamps: beside the car {least:.0} to {most:.0}; 1 m out {:.0}", lamps.len(), on_the_ground(&lamps, [0.1 + 2.0, 9.1, 0.0]));
                assert!(least > 280.0 && most < 800.0, "{least} {most}");
                let ends: Vec<f64> = (-8..=8).map(|i| on_the_ground(&lamps, [0.1 + f64::from(i) * 0.1, 9.1 + 2.33 + OUT, 0.0])).collect();
                println!("before it {ends:.0?}");
                assert!(ends.iter().all(|v| *v > 200.0 && *v < 1000.0), "{ends:?}");
            }
        }
        // A bike has one row; a bus gets as many as its length needs.
        let bike = car_shape([0.0, 9.0, 0.5], 0.0, [-0.45, -1.05, -0.5], [0.45, 1.05, 0.6]);
        let bike = lamps(&bay(0.0, 9.0, 0.0, 1), corners(&bike), 500.0).unwrap();
        assert!((2..=5).contains(&bike.len()) && bike.iter().all(|l| l.at[0].abs() < 0.01), "{bike:?}");
        let bus = car_shape([0.0, 9.0, 1.4], 0.0, [-1.3, -6.0, -1.4], [1.3, 6.0, 1.6]);
        let bus = lamps(&Bay::new([0.0, 9.0, 0.0], 0.0, [0.0; 2], 12.4, 3.0, 1), corners(&bus), 500.0).unwrap();
        assert!((24..=32).contains(&bus.len()), "{}", bus.len());
    }

    /// Bars, spots, numbers.
    fn count(l: &Lot) -> [usize; 3] {
        let p = paint(l, 1920.0, 1080.0, &[]).unwrap();
        let spots = p.pieces.iter().filter(|p| matches!(p, Piece::Spot { .. })).count();
        [p.pieces.len() - spots, spots, p.numbers.len()]
    }

    #[test]
    fn a_lit_bay_keeps_its_glowing_outline() {
        let e = eye([0.0, 0.0, 2.2], [-0.2, 0.0, 0.0], 40.0, 1.0);
        let mut l = lot(e, vec![bay(0.0, 9.0, 0.4, 1)]);
        l.solids.push(car_shape([0.0, 9.0, 0.62], 0.4, [-0.95, -2.3, -0.6], [0.95, 2.3, 0.7]));
        let painted = count(&l);
        l.bays[0].lit = true;
        let lit = count(&l);
        println!("painted {painted:?}, lit by the game {lit:?}");
        assert!(lit[0] > 20 && lit[1] > 20 && lit[0] < painted[0] && lit[1] < painted[1] && lit[2] == painted[2]);
    }

    #[test]
    fn nothing_under_somebody_elses_car() {
        let e = eye([0.0, 0.0, 2.2], [-0.2, 0.0, 0.0], 40.0, 1.0);
        let car = car_shape([0.0, 9.0, 0.62], 0.4, [-0.95, -2.3, -0.6], [0.95, 2.3, 0.7]);
        let on = |number: usize, cars: &[Solid]| Lot { solids: cars.to_vec(), ..lot(e, vec![bay(0.0, 9.0, 0.4, number)]) };
        let theirs = car.clone().whose(false, false);
        assert_eq!(count(&on(0, &[theirs.clone()])), [0; 3], "a free spot with their car on it is not shown");
        // On the spot of a kept car: its outline and number, as when the game lights it, but no light under the car.
        let mut lit = on(1, &[car.clone()]);
        lit.bays[0].lit = true;
        assert_eq!(paint(&on(1, &[theirs.clone()]), 1920.0, 1080.0, &[]), paint(&lit, 1920.0, 1080.0, &[]));
        // Theirs beside it changes nothing; yours on it counts whoever else touches it.
        let beside = car_shape([5.0, 12.0, 0.62], 0.4, [-0.95, -2.3, -0.6], [0.95, 2.3, 0.7]).whose(false, false);
        assert!(count(&on(0, &[beside]))[0] > 100);
        assert!(count(&on(0, &[theirs, car.clone()]))[1] > 20);
        // The camera goes through a car: it hides nothing for that long, but the bay stays what it is.
        let through = car.clone().whose(true, true);
        assert_eq!(On::of(&bay(0.0, 9.0, 0.4, 0), &[through.clone()]), On::You);
        assert!(count(&on(1, &[through]))[0] >= count(&on(1, &[car]))[0]);
    }

    #[test]
    fn arrows_only_where_no_car_stands() {
        let e = eye([0.0, 0.0, 2.6], [-0.25, 0.0, 0.0], 50.0, 1.0);
        let away = lot(e, vec![bay(0.0, 9.0, 0.0, 1)]);
        let mut there = away.clone();
        there.solids.push(car_shape([0.0, 9.0, 0.62], 0.0, [-0.95, -2.3, -0.6], [0.95, 2.3, 0.7]));
        // A car beside the bay, or on the floor above it, is not on it.
        let mut beside = away.clone();
        beside.solids.push(car_shape([-6.0, 12.0, 0.62], 0.0, [-0.95, -2.3, -0.6], [0.95, 2.3, 0.7]));
        beside.solids.push(car_shape([0.0, 9.0, 4.0], 0.0, [-0.95, -2.3, -0.6], [0.95, 2.3, 0.7]));
        let v = View::of(&e, 960.0, 540.0).unwrap();
        // The first arrow's tip is 0.55 m behind the bay's front.
        let [x, y] = v.place([0.0, 9.0 + 2.5 - 0.55, 0.0]).unwrap();
        let tip = |l: &Lot| strength(&paint(l, 960.0, 540.0, &[]).unwrap(), |_| true)[y as usize * 960 + x as usize];
        assert!(tip(&away) > 0.8 && tip(&beside) > 0.8 && tip(&there) < 0.05, "{} {} {}", tip(&away), tip(&beside), tip(&there));
    }

    #[test]
    fn a_shape_is_filled_whole() {
        // However it lies, the bars cover as much as the shape has, once.
        for turned in 0..16 {
            let b = bay(0.3, 6.0, f64::from(turned) * 0.41, 1);
            let view = View::of(&eye([0.0, 0.0, 2.4], [-0.4, 0.03, 0.0], 50.0, 1.0), 1920.0, 1080.0).unwrap();
            let o = sub(b.at, view.at);
            let m = [0, 1, 2].map(|r| [dot(view.m[r], b.right), dot(view.m[r], b.front), dot(view.m[r], o)]);
            for shape in [vec![[0.0, 0.6], [0.6, 0.2], [0.6, 0.1], [0.0, 0.5], [-0.6, 0.1], [-0.6, 0.2]], vec![[1.1, 0.0], [1.2, 0.0], [1.2, 2.0], [1.1, 2.0]], vec![[-1.0, -1.0], [1.0, -1.0], [1.0, 1.0], [-1.0, 1.0]]] {
                for upright in [false, true] {
                    let mut pieces = Vec::new();
                    let mut brush = Brush { w: 1920.0, h: 1080.0, m, back: inverse(m).unwrap(), up: [0.0; 3], hides: Vec::new(), under: None, on: On::Nobody, bare: false, cards: &[], out: &mut pieces, bars: Vec::new(), todo: Vec::new() };
                    let p = brush.on_screen(&shape);
                    let area = p.iter().zip(p.iter().cycle().skip(1)).map(|(a, b)| a[0] * b[1] - a[1] * b[0]).sum::<f64>().abs() / 2.0;
                    brush.fill(&shape, upright, &Care { wide: 32.0, even: 0.6, step: 0.05, plain: None, climbs: false }, &|_| (WHITE, 1.0));
                    let drawn: f64 = pieces.iter().map(|p| if let Piece::Bar { at, rgba } = p { f64::from(at[2] * at[3]) * f64::from(rgba & 255) / 255.0 } else { 0.0 }).sum();
                    assert!((drawn / area - 1.0).abs() < 0.02, "{turned} {upright} {}: {drawn} of {area}", shape.len());
                }
            }
        }
    }

    #[test]
    fn a_number_stays_where_it_is_when_people_move() {
        let e = eye([0.0, 0.0, 2.0], [-0.2, 0.0, 0.0], 50.0, 1.0);
        let free = lot(e, vec![bay(0.0, 9.0, 1.57, 1)]);
        let at = |l: &Lot| paint(l, 1920.0, 1080.0, &[]).unwrap().numbers[0];
        let (_, place, strong) = at(&free);
        assert_eq!(strong, 1.0);
        // Somebody walks past before it, a few centimetres at a time.
        let seen: Vec<f32> = (-40..40)
            .map(|i| {
                let mut l = free.clone();
                l.solids.extend(person_shape([f64::from(i) * 0.04, 5.0, 1.0]));
                let (_, p, strong) = at(&l);
                assert_eq!(p, place, "{i}");
                strong
            })
            .collect();
        assert!(seen.iter().any(|s| *s < 0.3) && seen[0] == 1.0 && seen[79] == 1.0, "{seen:?}");
        // A car before it does move it.
        let mut l = free.clone();
        l.solids.push(car_shape([0.0, 9.0, 0.6], 1.57, [-1.6, -2.9, -0.6], [1.6, 2.9, 0.7]));
        l.solids.push(car_shape([0.0, 6.5, 0.6], 1.57, [-0.95, -2.3, -0.6], [0.95, 2.3, 0.7]));
        assert!(at(&l).2 == 1.0);
    }

    #[test]
    fn a_person_hides_the_ground() {
        let v = View::of(&eye([0.0, 0.0, 1.8], [-0.1, 0.0, 0.0], 50.0, 1.0), 1920.0, 1080.0).unwrap();
        // Standing still, arms down.
        let j = [[0.0, 5.0, 0.95], [0.0, 5.0, 1.5], [0.0, 5.0, 1.62], [-0.18, 5.0, 1.45], [-0.25, 5.0, 1.15], [-0.27, 5.0, 0.9], [0.18, 5.0, 1.45], [0.25, 5.0, 1.15], [0.27, 5.0, 0.9], [-0.1, 5.0, 0.9], [-0.1, 5.0, 0.5], [-0.1, 5.0, 0.1], [0.1, 5.0, 0.9], [0.1, 5.0, 0.5], [0.1, 5.0, 0.1]];
        for body in [person_of(&j), person_shape([0.0, 5.0, 1.0])] {
            let hides: Vec<Hide> = body.iter().map(|s| Hide::of(&v, s).unwrap()).collect();
            let seen = |x: f64, z: f64| hides.iter().map(|h| h.seen(v.place([x, 5.0, z]).unwrap())).fold(1.0, f64::min);
            assert!(seen(0.0, 1.2) < 0.01 && seen(0.1, 0.5) < 0.01 && seen(0.0, 1.7) < 0.01, "behind them");
            assert!(seen(0.7, 1.0) > 0.99 && seen(-0.5, 0.2) > 0.99 && seen(0.0, 2.2) > 0.99, "beside them");
        }
        // Between the legs the ground is seen.
        let legs: Vec<Hide> = person_of(&j.map(|p| [if p[2] < 0.6 { p[0] * 2.5 } else { p[0] }, p[1], p[2]])).iter().map(|s| Hide::of(&v, s).unwrap()).collect();
        assert!(legs.iter().map(|h| h.seen(v.place([0.0, 5.0, 0.12]).unwrap())).fold(1.0, f64::min) > 0.9);
    }
}
