//! Persistent Cars on ViceHook's overlay: its load banner, its F2 menu (the CARS card and the MY CARS card) and short
//! notices. Pictures from `PersistentCars\ui` (tools/cars_ui_art.py, sized for a 1013-tall game window) and the car
//! photos from `PersistentCars\cars`; ViceHook takes fractions of the window.

use std::collections::HashMap;
use std::ffi::CString;
use std::time::{Duration, Instant};

use windows_sys::Win32::Foundation::{HWND, LPARAM, RECT};
use windows_sys::Win32::System::Threading::GetCurrentProcessId;
use windows_sys::Win32::UI::WindowsAndMessaging::{
    EnumWindows, GetClassNameW, GetClientRect, GetWindowThreadProcessId, IsWindowVisible,
};

use crate::bays;
use crate::vh::Hook;

const TEXT: u32 = 0xF2F2_F6FF;
/// A letter's width for its height, about, in Segoe UI semibold (for sizing notices).
const LETTER: f32 = 0.56;
/// Where the menu starts (top left), in 1013-tall pixels.
const MENU_AT: (f32, f32) = (48.0, 48.0);

/// The pictures (made when first shown) and the game window's size (looked at again every second).
pub struct Art {
    window: (f32, f32),
    looked: Option<Instant>,
    /// The car photos: model to texture (-1: no photo).
    cars: HashMap<u64, i32>,
    /// The ui pictures: name to texture (-1: none), and their sizes.
    ui: HashMap<String, i32>,
    sizes: Option<HashMap<String, (f32, f32)>>,
    ground: Ground,
    /// The pictures of a spot of light by colour (-1: none); empty: not asked for yet.
    light: Vec<i32>,
}

/// The parking bays as last worked out: the same again as long as nothing moves.
#[derive(Default)]
struct Ground {
    of: Option<(std::sync::Arc<bays::Lot>, (f32, f32))>,
    painted: Option<bays::Painted>,
    /// How often they were worked out since the row was picked, the longest it took (ms) and the most pieces.
    times: u32,
    longest: f64,
    most: usize,
}

/// One of our pictures as ViceHook's texture, by its whole path: a name alone ViceHook looks for beside ViceHook.dll,
/// and a layer may load this plugin from another folder (the menu then opened with nothing in it). -1: no such file.
fn picture(hook: &Hook, file: &str) -> i32 {
    picture_path(&crate::plugin_dir(), file).map_or(-1, |path| (hook.create_texture)(path.as_ptr()))
}

/// Where `file` is under `dir`, for ViceHook (UTF-8); `None` if it is not there.
fn picture_path(dir: &std::path::Path, file: &str) -> Option<CString> {
    let path = dir.join(file);
    if !path.is_file() {
        return None;
    }
    CString::new(path.to_str().unwrap_or(file)).ok()
}

impl Art {
    pub fn load() -> Art {
        Art { window: (1920.0, 1080.0), looked: None, cars: HashMap::new(), ui: HashMap::new(), sizes: None, ground: Ground::default(), light: Vec::new() }
    }

    /// The photo of `model` (`PersistentCars\cars\<model as 16 hex digits>.png`), made the first time it is asked for.
    fn car(&mut self, hook: &Hook, model: u64) -> Option<i32> {
        let texture = *self.cars.entry(model).or_insert_with(|| {
            picture(hook, &format!("{}\\cars\\{model:016X}.png", crate::NAME))
        });
        (texture >= 0).then_some(texture)
    }


    /// A picture of `<NAME>/ui` (tools/ui_art.py) and the size it takes in a 1013-tall game window (its `sizes.txt`),
    /// made the first time it is asked for.
    fn ui(&mut self, hook: &Hook, name: &str) -> Option<(i32, f32, f32)> {
        let sizes = self.sizes.get_or_insert_with(|| {
            std::fs::read_to_string(crate::data_dir().join("ui").join("sizes.txt"))
                .unwrap_or_default()
                .lines()
                .filter_map(|l| {
                    let w: Vec<&str> = l.split_whitespace().collect();
                    Some((w.first()?.to_string(), (w.get(1)?.parse().ok()?, w.get(2)?.parse().ok()?)))
                })
                .collect()
        });
        let (sw, sh) = *sizes.get(name)?;
        let texture = *self.ui.entry(name.to_owned()).or_insert_with(|| {
            picture(hook, &format!("{}\\ui\\{name}.png", crate::NAME))
        });
        (texture >= 0).then_some((texture, sw, sh))
    }

    /// The pictures of a spot of light (`light-<colour>`, tools/light_art.py).
    fn light(&mut self, hook: &Hook) {
        if self.light.is_empty() {
            self.light.extend((0..=bays::TONES).map(|n| picture(hook, &format!("{}\\ui\\light-{n}.png", crate::NAME))));
        }
    }

    fn window(&mut self) -> (f32, f32) {
        let now = Instant::now();
        if self.looked.is_none_or(|t| now - t > Duration::from_secs(1)) {
            self.looked = Some(now);
            if let Some(size) = game_window() {
                self.window = size;
            }
        }
        self.window
    }
}


/// The client size of this process's largest visible window that is not ViceHook's overlay.
fn game_window() -> Option<(f32, f32)> {
    struct Found {
        pid: u32,
        best: (i32, i32),
    }
    unsafe extern "system" fn each(hwnd: HWND, data: LPARAM) -> i32 {
        // SAFETY: `data` is our `Found`, alive through EnumWindows.
        let found = unsafe { &mut *(data as *mut Found) };
        let mut pid = 0;
        // SAFETY: plain queries on a window handle EnumWindows gave.
        unsafe {
            GetWindowThreadProcessId(hwnd, &mut pid);
            if pid != found.pid || IsWindowVisible(hwnd) == 0 {
                return 1;
            }
            let mut class = [0u16; 64];
            let n = GetClassNameW(hwnd, class.as_mut_ptr(), class.len() as i32);
            if String::from_utf16_lossy(&class[..n.max(0) as usize]) == "ViceHookOverlay" {
                return 1;
            }
            let mut r = RECT { left: 0, top: 0, right: 0, bottom: 0 };
            if GetClientRect(hwnd, &mut r) != 0 {
                let size = (r.right - r.left, r.bottom - r.top);
                if size.0 * size.1 > found.best.0 * found.best.1 {
                    found.best = size;
                }
            }
        }
        1
    }
    // SAFETY: a plain query.
    let mut found = Found { pid: unsafe { GetCurrentProcessId() }, best: (0, 0) };
    // SAFETY: the callback only reads windows and writes `found`.
    unsafe { EnumWindows(Some(each), &mut found as *mut Found as LPARAM) };
    (found.best.0 >= 320 && found.best.1 >= 200).then(|| (found.best.0 as f32, found.best.1 as f32))
}

/// Draws in pixels of the window.
struct Pen<'a> {
    hook: &'a Hook,
    w: f32,
    h: f32,
}

impl Pen<'_> {
    fn rect(&self, x: f32, y: f32, w: f32, h: f32, rgba: u32) {
        (self.hook.draw_rect)(x / self.w, y / self.h, w / self.w, h / self.h, rgba);
    }
    /// Text whose middle is at `cy`; `align` 0 left of `x`, 1 centred on it, 2 right of it.
    fn text(&self, text: &str, x: f32, cy: f32, px: f32, rgba: u32, align: i32) {
        let Ok(t) = CString::new(text) else { return };
        // Segoe UI's line is about 1.33 of its size; the box starts at its top.
        let top = cy - px * 0.68;
        (self.hook.draw_text)(t.as_ptr(), x / self.w, top / self.h, px / self.h, rgba, align);
    }
}

/// One picture at (x, y) in window pixels, `scale` window pixels per 1013-tall pixel.
fn put(hook: &Hook, w: f32, h: f32, (texture, sw, sh): (i32, f32, f32), x: f32, y: f32, scale: f32, alpha: f32) {
    (hook.draw_image)(texture, x / w, y / h, sw * scale / w, sh * scale / h, alpha);
}

/// Persistent Cars' menu (mockup v3, 2026-12-17; pictures from tools/cars_ui_art.py, car photos from GhostMenu\cars):
/// the CARS card (the car you are in, the four rows) and the MY CARS card beside it (every kept car, where it is, and
/// the picked car's three buttons). Sizes in 1013-tall pixels, as the art was made.
pub const CAR_ROWS: [&str; 4] = ["keep", "forget", "slots", "copies"];
const CARS_AT: (f32, f32) = (48.0, 44.0);
const CARS_W: f32 = 440.0;
const MY_W: f32 = 450.0;
const HERO: (f32, f32) = (408.0, 230.0);
const CAR_ROW: f32 = 38.0;
const MY_ROW: f32 = 54.0;
const MY_ACT: f32 = 46.0;
const ACTIONS: [&str; 3] = ["map", "there", "here"];

/// One picture at (x, y) in 1013-tall pixels, its own size; the width it took.
fn at(hook: &Hook, art: &mut Art, name: &str, x: f32, y: f32) -> f32 {
    let (w, h) = art.window();
    let u = h / 1013.0;
    let Some(p) = art.ui(hook, name) else { return 0.0 };
    put(hook, w, h, p, x * u, y * u, u, 1.0);
    p.1
}

/// The size of a picture (1013-tall pixels), (0, 0) when there is none.
fn size_of(hook: &Hook, art: &mut Art, name: &str) -> (f32, f32) {
    art.ui(hook, name).map_or((0.0, 0.0), |p| (p.1, p.2))
}

/// A car photo at (x, y), `w` x `h` (16:9), its corners rounded with the panel-coloured corner pictures `c<r>-*`.
fn photo(hook: &Hook, art: &mut Art, model: u64, x: f32, y: f32, w: f32, h: f32, r: u32, dim: bool) -> bool {
    let (ww, wh) = art.window();
    let u = wh / 1013.0;
    let Some(texture) = art.car(hook, model) else { return false };
    (hook.draw_image)(texture, x * u / ww, y * u / wh, w * u / ww, h * u / wh, 1.0);
    if dim {
        (hook.draw_rect)(x * u / ww, y * u / wh, w * u / ww, h * u / wh, 0x100D_1878);
    }
    let rr = r as f32;
    at(hook, art, &format!("c{r}-tl"), x, y);
    at(hook, art, &format!("c{r}-tr"), x + w - rr, y);
    at(hook, art, &format!("c{r}-bl"), x, y + h - rr);
    at(hook, art, &format!("c{r}-br"), x + w - rr, y + h - rr);
    true
}

/// Key caps then a word, from `x` on the line whose middle is `mid`; the x after it.
fn keys_line(hook: &Hook, art: &mut Art, mut x: f32, mid: f32, parts: &[(&[u8], &str)]) {
    for (caps, word) in parts {
        for &key in *caps {
            let name = format!("mcap-{}", crate::keys::label(key));
            let (cw, ch) = size_of(hook, art, &name);
            at(hook, art, &name, x, mid - ch / 2.0);
            x += cw + 4.0;
        }
        let (fw, fh) = size_of(hook, art, word);
        at(hook, art, word, x + 1.0, mid - fh / 2.0);
        x += fw + 18.0;
    }
}

/// The parking spots around you on the ground, under the menu. Whether they could be drawn.
fn parking_bays(hook: &Hook, art: &mut Art, lot: &std::sync::Arc<bays::Lot>) -> bool {
    let (w, h) = art.window();
    let u = h / 1013.0;
    let (x0, y0) = CARS_AT;
    // The lines end a little under the card, whose corners are round.
    let under = 9.0;
    let card = [x0 + under, y0 + under, x0 + CARS_W - under, y0 + cars_card_h(hook, art) - under].map(|v| f64::from(v * u));
    art.light(hook);
    let g = &mut art.ground;
    if g.of.as_ref().is_none_or(|(l, size)| *size != (w, h) || **l != **lot) {
        let from = Instant::now();
        g.painted = bays::paint(lot, f64::from(w), f64::from(h), &[card]);
        g.of = Some((lot.clone(), (w, h)));
        let ms = from.elapsed().as_secs_f64() * 1000.0;
        g.times += 1;
        g.longest = g.longest.max(ms);
        if let Some(p) = &g.painted {
            g.most = g.most.max(p.pieces.len());
        }
        if g.times == 1 {
            let (pieces, off) = g.painted.as_ref().map_or((0, -1.0), |p| (p.pieces.len(), p.off));
            let light = art.light.iter().filter(|t| **t >= 0).count();
            tracing::info!(spots = lot.bays.len(), hiding = lot.solids.len(), pieces, light, ms, off, w, h, eye = ?lot.eye, "parking bays: on the ground");
        }
    }
    let Some(p) = &g.painted else { return false };
    for b in &p.pieces {
        match b {
            bays::Piece::Bar { at: [x, y, bw, bh], rgba } => (hook.draw_rect)(x / w, y / h, bw / w, bh / h, *rgba),
            bays::Piece::Spot { at: [x, y, bw, bh], tone, strong } => {
                let texture = art.light[usize::from(*tone)];
                if texture >= 0 {
                    (hook.draw_image)(texture, x / w, y / h, bw / w, bh / h, *strong);
                }
            }
        }
    }
    let numbers = p.numbers.clone();
    for (n, at, strong) in numbers {
        if let Some(p) = art.ui(hook, &format!("spot-{}", n.min(12))) {
            put(hook, w, h, p, at[0] as f32 - p.1 * u / 2.0, at[1] as f32 - p.2 * u / 2.0, u, strong);
        }
    }
    true
}

/// The bays are not shown (any more): what they took is told once.
pub fn bays_over(art: &mut Art) {
    let g = std::mem::take(&mut art.ground);
    if g.times > 0 {
        tracing::info!(times = g.times, longest_ms = g.longest, most_pieces = g.most, "parking bays: put away");
    }
}

/// The height of the CARS card.
fn cars_card_h(hook: &Hook, art: &mut Art) -> f32 {
    size_of(hook, art, "cars-card").1
}

pub fn cars_menu(hook: &Hook, art: &mut Art, v: &crate::mods::CarsView) {
    let (w, h) = art.window();
    let u = h / 1013.0;
    let pen = Pen { hook, w, h };
    let (x0, y0) = CARS_AT;
    let k = crate::keys::get();
    // The ground first; MY CARS would cover most of it.
    let ground = match &v.lot {
        Some(lot) => parking_bays(hook, art, lot),
        None => {
            bays_over(art);
            false
        }
    };
    // ---- the CARS card
    at(hook, art, "cars-card", x0, y0);
    let count = format!("count-{}", v.kept.min(12));
    let (cw, _) = size_of(hook, art, &count);
    at(hook, art, &count, x0 + CARS_W - 20.0 - cw, y0 + 31.0);
    let (hx, hy) = (x0 + 16.0, y0 + 74.0);
    match v.riding {
        Some((model, slot)) => {
            if !photo(hook, art, model, hx, hy, HERO.0, HERO.1, 14, false) {
                at(hook, art, "hero-empty", hx, hy);
            }
            at(hook, art, "hero-shade", hx, hy);
            at(hook, art, "chip-in", hx + 12.0, hy + 12.0);
            let chip = slot.map_or("chip-notkept".to_owned(), |s| format!("chip-kept-{}", s.min(12)));
            let (chw, _) = size_of(hook, art, &chip);
            at(hook, art, &chip, hx + HERO.0 - 12.0 - chw, hy + 12.0);
            let key = format!("{model:016X}");
            let name = if size_of(hook, art, &format!("hn-{key}")).0 > 0.0 { format!("hn-{key}") } else { "hn-unknown".into() };
            at(hook, art, &format!("hc-{key}"), hx + 12.0, hy + HERO.1 - 54.0);
            at(hook, art, &name, hx + 10.0, hy + HERO.1 - 40.0);
        }
        None => {
            at(hook, art, "hero-empty", hx, hy);
            let (ww, wh) = size_of(hook, art, "hero-walk");
            at(hook, art, "hero-walk", hx + (HERO.0 - ww) / 2.0, hy + (HERO.1 - wh) / 2.0);
        }
    }
    let ry = hy + HERO.1 + 14.0;
    for (i, row) in CAR_ROWS.iter().enumerate() {
        let top = ry + CAR_ROW * i as f32;
        let mid = top + CAR_ROW / 2.0;
        let on = v.card == 0 && v.row == i;
        if on {
            at(hook, art, "pick-row", x0 + 16.0, top + 2.0);
        }
        let label = format!("row-{row}-{}", if on { "on" } else { "off" });
        let (_, lh) = size_of(hook, art, &label);
        at(hook, art, &label, x0 + 28.0, mid - lh / 2.0);
        if *row == "slots" {
            let value = format!("slots-{}-{}", v.slots.min(12), if on { "on" } else { "off" });
            let (vw, vh) = size_of(hook, art, &value);
            at(hook, art, &value, x0 + CARS_W - 28.0 - vw, mid - vh / 2.0);
        }
    }
    // How bright the lamps under the cars are, and the key for it: under the card, where a notice shows for its few seconds.
    if let (true, Some(step), false) = (ground, v.light, crate::mods::notice().is_some()) {
        let key = crate::keys::label(k.left);
        let words = if step == 0 { format!("{key}: painted light") } else { format!("{key}: light {step} of {}", crate::mods::MOST_LIGHT) };
        cars_notice(hook, art, &words, true);
    }
    let foot = y0 + cars_card_h(hook, art) - 24.0;
    keys_line(hook, art, x0 + 22.0, foot, &[(&[k.up, k.down], "f-move"), (&[k.left, k.right], "f-card"), (&[k.menu], "f-close")]);

    if ground {
        return;
    }
    // ---- the MY CARS card
    let cx = x0 + CARS_W + 16.0;
    let n = v.cars.len().min(12);
    let card = format!("mycars-{n}");
    at(hook, art, &card, cx, y0);
    let mut y = y0 + 78.0;
    for (i, c) in v.cars.iter().take(12).enumerate() {
        let picked = i == v.pick;
        let rh = MY_ROW + if picked { MY_ACT } else { 0.0 };
        if picked {
            at(hook, art, if v.card == 1 { "pick-car" } else { "pick-car-idle" }, cx + 12.0, y + 2.0);
        }
        let away = c.state == 3;
        if !photo(hook, art, c.model, cx + 24.0, y + 5.0, 78.0, 43.9, 8, away) {
            pen.rect((cx + 24.0) * u, (y + 5.0) * u, 78.0 * u, 43.9 * u, 0xFFFF_FF14);
        }
        at(hook, art, &format!("badge-{}", c.slot.min(12)), cx + 27.0, y + 8.0);
        let key = format!("{:016X}", c.model);
        let style = if picked && v.card == 1 { "on" } else if away { "dim" } else { "off" };
        let name = format!("ln-{key}-{style}");
        let name = if size_of(hook, art, &name).0 > 0.0 { name } else { format!("ln-unknown-{style}") };
        at(hook, art, &name, cx + 112.0, y + 5.0);
        let dot = ["dot-here", "dot-parked", "dot-out", "dot-away"][usize::from(c.state.min(3))];
        at(hook, art, dot, cx + 115.0, y + 34.0);
        let loc = match c.state {
            0 => "loc-in".to_owned(),
            1 => format!("loc-home-{}", c.slot.min(12)),
            2 => "loc-out".to_owned(),
            _ => "loc-away".to_owned(),
        };
        at(hook, art, &loc, cx + 125.0, y + 27.0);
        if let Some(far) = &c.far {
            pen.text(far, (cx + MY_W - 24.0) * u, (y + 18.0) * u, 15.0 * u, if picked { 0xF670_D2FF } else { 0x9A96_A8FF }, 2);
        }
        if picked {
            let mut ax = cx + 24.0;
            for (j, a) in ACTIONS.iter().enumerate() {
                let name = format!("act-{a}-{}", if v.card == 1 && v.action == j { "on" } else { "off" });
                ax += at(hook, art, &name, ax, y + MY_ROW + 4.0) + 6.0;
            }
        }
        y += rh;
    }
    let my_h = size_of(hook, art, &card).1;
    keys_line(hook, art, cx + 22.0, y0 + my_h - 24.0, &[(&[k.up, k.down], "f-pick"), (&[k.left, k.right], "f-move"), (&[k.choose], "f-do")]);
}

/// Persistent Cars' load banner (ui/banner: the CARS title, MOD BY apizpudin, SPONSORED penipu.my), top left for 5 s
/// then faded out over a second. Under Persistent Bodyguard's own banner (290 x 175 at the same corner) when that mod
/// is beside it, so the two never cover each other.
pub fn cars_banner(hook: &Hook, art: &mut Art, since: Option<Instant>) {
    let Some(since) = since else { return };
    let age = since.elapsed().as_secs_f32();
    if age > 6.0 {
        return;
    }
    static BODYGUARD: std::sync::OnceLock<bool> = std::sync::OnceLock::new();
    let below = *BODYGUARD.get_or_init(|| crate::plugin_dir().join("PersistentBodyguards.asi").is_file());
    let (w, h) = art.window();
    let u = h / 1013.0;
    let alpha = if age < 5.0 { 1.0 } else { 6.0 - age };
    let Some(picture) = art.ui(hook, "banner") else { return };
    let y = MENU_AT.1 + if below { 175.0 + 12.0 } else { 0.0 };
    put(hook, w, h, picture, MENU_AT.0 * u, y * u, u, alpha);
}

/// A short notice for Persistent Cars: under its menu when that is open, else top left.
pub fn cars_notice(hook: &Hook, art: &mut Art, words: &str, menu_open: bool) {
    let (w, h) = art.window();
    let u = h / 1013.0;
    let pen = Pen { hook, w, h };
    let px = 18.0 * u;
    let width = words.chars().count() as f32 * px * LETTER + 40.0 * u;
    let card = cars_card_h(hook, art);
    let mid = if menu_open { CARS_AT.1 + card + 28.0 } else { CARS_AT.1 + 16.0 };
    let x = CARS_AT.0 * u;
    pen.rect(x, (mid - 18.0) * u, width, 36.0 * u, 0x100D_18EE);
    pen.rect(x, (mid - 18.0) * u, 3.0 * u, 36.0 * u, 0x3CDC_BEFF);
    pen.text(words, x + 16.0 * u, mid * u, px, TEXT, 0);
}

#[cfg(test)]
mod picture_tests {
    use super::*;

    #[test]
    fn a_picture_is_named_by_its_whole_path() {
        // A folder name with letters outside ASCII, as in a player's user name.
        let dir = std::env::temp_dir().join(format!("{} \u{e9}\u{416} {}", crate::NAME, std::process::id()));
        std::fs::create_dir_all(dir.join("ui")).unwrap();
        std::fs::write(dir.join("ui").join("logo.png"), b"png").unwrap();
        let found = picture_path(&dir, "ui\\logo.png").map(|p| p.to_str().unwrap().to_owned());
        let missing = picture_path(&dir, "ui\\none.png");
        std::fs::remove_dir_all(&dir).unwrap();
        let found = found.expect("the file is there");
        assert!(std::path::Path::new(&found).is_absolute() && found.ends_with("\\ui\\logo.png"), "{found}");
        assert_eq!(missing, None);
    }
}
