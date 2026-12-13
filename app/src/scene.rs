// SPDX-License-Identifier: GPL-3.0-only

//! What moves in the setup window: a night over the rooftops, where installing writes 末 on the moon stroke by stroke
//! and one cut finishes it, so that Shimatsu's icon is left. Removing takes it apart again and the moon sets.
//! Everything is a function of time, so any moment can be drawn alone.
use crate::{art, gfx::{blend, Canvas, R}, theme::Theme};
use resvg::tiny_skia::Pixmap;

pub fn clamp(x: f32) -> f32 { x.clamp(0.0, 1.0) }
pub fn ease(x: f32) -> f32 { 1.0 - (1.0 - clamp(x)).powi(3) }
pub fn mix(a: f32, b: f32, t: f32) -> f32 { a + (b - a) * t }
/// A number from 0 to 1 that looks like chance, the same every time.
pub fn chance(i: u32) -> f32 { let x = i.wrapping_mul(0x9E37_79B9) ^ 0x5bd1_e995; let x = (x ^ x >> 15).wrapping_mul(0x85eb_ca6b); ((x ^ x >> 13) & 0xffff) as f32 / 65536.0 }

/// How wide the scene is, in points. The words are beside it.
pub const PANE: f32 = 330.0;
/// The moon in the scene, and how its 300 units in the icon's drawing become points.
const MOON: (f32, f32) = (165.0, 186.0);
const UNIT: f32 = 0.30;
/// The middle of the moon and of the cut, in the icon's drawing, and the cut's two ends.
const MID: (f32, f32) = (512.0, 440.0);
const CUT: [(f32, f32); 2] = [(40.0, 800.0), (990.0, 330.0)];
/// The five strokes of 末 in the order they're written: from, to, and how far the brush reaches to each side.
const STROKES: [((f32, f32), (f32, f32), f32); 5] = [((120.0, 331.5), (900.0, 331.5), 36.0), ((170.0, 484.8), (860.0, 484.8), 36.0), ((506.0, 120.0), (506.0, 900.0), 58.0), ((500.0, 520.0), (130.0, 820.0), 96.0), ((520.0, 520.0), (930.0, 770.0), 110.0)];

#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Show {
    /// Only the night: nothing is installed yet.
    Wait,
    /// 末 is written this far, 0 to 1.
    Write(f32),
    /// The cut, and the icon stays.
    Cut,
    /// The whole icon, as it is when Shimatsu is installed.
    Whole,
    /// It's gone and the moon sets.
    Set,
    /// Something went wrong: the moon behind a haze.
    Haze,
}

/// Blends `c` into each pixel of a box, by how much `f` says (0 to 1).
fn paint(cv: &mut Canvas, x0: f32, y0: f32, x1: f32, y1: f32, c: u32, f: impl Fn(f32, f32) -> f32) {
    let w = cv.w;
    let v = R::new(x0.floor() as i32, y0.floor() as i32, (x1 - x0).ceil() as i32 + 1, (y1 - y0).ceil() as i32 + 1).and(cv.clip_rect());
    let p = cv.pixels();
    for y in v.y..v.bottom() { for x in v.x..v.right() {
        let a = f(x as f32 + 0.5, y as f32 + 0.5);
        if a > 0.004 { let i = (y * w + x) as usize; p[i] = blend(c, p[i], (a.min(1.0) * 255.0) as u32); }
    } }
}
pub fn glow(cv: &mut Canvas, x: f32, y: f32, r: f32, c: u32, al: f32) {
    if al <= 0.004 || r <= 0.0 { return; }
    paint(cv, x - r, y - r, x + r, y + r, c, |px, py| { let d = 1.0 - ((px - x).powi(2) + (py - y).powi(2)) / (r * r); if d > 0.0 { d * d * al } else { 0.0 } });
}
fn ring(cv: &mut Canvas, x: f32, y: f32, r: f32, half: f32, c: u32, al: f32) {
    if al <= 0.004 { return; }
    let o = r + half + 1.0;
    paint(cv, x - o, y - o, x + o, y + o, c, |px, py| clamp(half + 0.5 - (((px - x).powi(2) + (py - y).powi(2)).sqrt() - r).abs()) * al);
}
/// How far along the line from `a` to `b` a point is, and how far beside it.
fn along(a: (f32, f32), b: (f32, f32), x: f32, y: f32) -> (f32, f32) {
    let (dx, dy) = (b.0 - a.0, b.1 - a.1);
    let l = (dx * dx + dy * dy).max(1e-4);
    (((x - a.0) * dx + (y - a.1) * dy) / l, ((x - a.0) * dy - (y - a.1) * dx) / l.sqrt())
}
/// A thin blade: widest in the middle, a point at each end, drawn from `from` to `to` of its length.
fn blade(cv: &mut Canvas, a: (f32, f32), b: (f32, f32), half: f32, from: f32, to: f32, c: u32, al: f32) {
    if al <= 0.004 || to <= from { return; }
    paint(cv, a.0.min(b.0) - half, a.1.min(b.1) - half, a.0.max(b.0) + half, a.1.max(b.1) + half, c, |x, y| {
        let (t, d) = along(a, b, x, y);
        if t < from || t > to { return 0.0; }
        let u = (t - from) / (to - from);
        clamp(half * (1.0 - (2.0 * u - 1.0).abs()) + 0.5 - d.abs()) * al
    });
}
/// A petal: a small leaf shape, turned.
fn petal(cv: &mut Canvas, x: f32, y: f32, size: f32, turn: f32, c: u32, al: f32) {
    if al <= 0.004 { return; }
    let (s, o) = turn.sin_cos();
    paint(cv, x - size, y - size, x + size, y + size, c, |px, py| {
        let (dx, dy) = (px - x, py - y);
        let (u, v) = ((dx * o + dy * s) / size, (dy * o - dx * s) / size);
        let half = 0.52 * (1.0 - u * u).max(0.0) * (1.0 - 0.35 * u);
        clamp((half - v.abs()) * size + 0.5) * al
    });
}

/// What the scene's parts are coloured in each theme.
struct Ink { top: u32, low: u32, moon: u32, on: u32, off: u32, cut: u32, petal: u32, roofs: [u32; 3], lamp: u32 }
fn ink(t: &Theme) -> Ink {
    // A theme whose accent is as pale as the moon would lose the cut on it.
    let cut = match t.id { "shinobi" => 0xff4a62, "sumi" | "aizome" => 0xff6a5a, _ => t.accent };
    if t.dark {
        let moon = if t.id == "contrast" { 0xffffff } else { 0xf0e6c8 };
        Ink { top: blend(0x000000, t.bg, 90), low: blend(cut, t.surface, 40), moon, on: blend(0x000000, t.bg, 40), off: moon, cut, petal: blend(cut, 0xffffff, 150), roofs: [blend(t.line, t.surface, 150), blend(t.line, t.bg, 110), blend(0x000000, t.bg, 70)], lamp: 0xffc86a }
    } else {
        Ink { top: blend(t.accent, t.bg, 50), low: blend(0xffffff, t.surface, 120), moon: blend(0xffd98a, t.surface, 190), on: t.ink, off: t.ink, cut, petal: blend(cut, 0xffffff, 170), roofs: [blend(t.accent, t.bg, 70), blend(t.accent, t.bg, 130), blend(t.accent, t.ink, 120)], lamp: 0xffe6a0 }
    }
}

/// 末 as a picture, kept for the size it was last drawn at.
#[derive(Default)]
pub struct Glyph(Option<Pixmap>);
impl Glyph {
    fn get(&mut self, n: i32) -> Option<&Pixmap> {
        if self.0.as_ref().is_none_or(|p| p.width() as i32 != n) { self.0 = art::draw(include_str!("../art/sue.svg"), n, n); }
        self.0.as_ref()
    }
}

/// A row of roofs: `far` 0 is the one at the back. Each is a wide curve with lifted ends, as on a temple.
fn roofs(cv: &mut Canvas, far: usize, c: u32, lamp: u32, dx: f32, t: f32, lit: f32) {
    let k = cv.scale;
    let h = cv.h as f32;
    let base = [132.0, 92.0, 44.0][far] * k;
    let wide = [128.0, 176.0, 250.0][far] * k;
    let tall = [34.0, 46.0, 52.0][far] * k;
    let from = [-30.0, -96.0, -60.0][far] * k + dx;
    for n in 0..4 {
        let x0 = from + n as f32 * wide * 0.98;
        let up = chance(far as u32 * 31 + n) * 16.0 * k;
        let (top, mid) = (h - base - tall - up, x0 + wide / 2.0);
        if x0 > PANE * k || x0 + wide < 0.0 { continue; }
        // How high the roof is here: steep at the ridge, flat at the eaves, and the eaves' tips turn up.
        let edge = |x: f32| { let u = ((x - mid) / (wide / 2.0)).abs(); let s = (u - 0.16).max(0.0) / 0.84; top + tall * (1.0 - (1.0 - s).powi(2)) - (s - 0.82).max(0.0) * 0.9 * tall };
        paint(cv, x0, top - 4.0 * k, x0 + wide, h, c, |x, y| clamp(y - edge(x) + 0.5));
        // The ridge's ends.
        // The walls under the eaves, one behind the other, leave no gap.
        paint(cv, x0 - 2.0 * k, top + tall * 0.94, x0 + wide + 2.0 * k, h, c, |_, _| 1.0);
        for s in [-1.0f32, 1.0] { let rx = mid + s * wide * 0.085; paint(cv, rx - 5.0 * k, top - 5.0 * k, rx + 5.0 * k, top + 3.0 * k, c, |x, y| clamp(4.5 * k - ((x - rx).powi(2) + (y - top).powi(2)).sqrt() + 0.5)); }
        // Windows, lit one after the other.
        for i in 0..3 {
            let id = far as u32 * 100 + n * 10 + i;
            if chance(id + 7) < 0.42 { continue; }
            let on = clamp(lit * 4.0 - chance(id + 3) * 3.0) * (0.86 + 0.14 * (t * (1.3 + chance(id)) + chance(id) * 9.0).sin());
            let (wx, wy, ww, wh) = (mid + (i as f32 - 1.0) * wide * 0.2, top + tall + 13.0 * k, 5.5 * k, 7.5 * k);
            if wy > h { continue; }
            glow(cv, wx, wy, 20.0 * k, lamp, 0.24 * on);
            paint(cv, wx - ww, wy - wh, wx + ww, wy + wh, lamp, |x, y| clamp(ww - (x - wx).abs()) * clamp(wh - (y - wy).abs()) * on * if (x - wx).abs() < 0.6 * k || (y - wy).abs() < 0.6 * k { 0.4 } else { 0.92 });
        }
    }
}

/// Petals in the wind, over the whole of `area`. `al` how strong, `n` how many.
pub fn petals(cv: &mut Canvas, th: &Theme, area: R, t: f32, n: u32, al: f32) {
    let k = cv.scale;
    let c = ink(th).petal;
    let old = cv.clip(area);
    let (w, h) = (area.w as f32 + 60.0 * k, area.h as f32 + 60.0 * k);
    for i in 0..n {
        let (a, b, d) = (chance(i * 3 + 1), chance(i * 3 + 2), chance(i * 3 + 3));
        let fall = (b * h + t * (16.0 + 20.0 * d) * k) % h;
        let drift = (a * w + t * (12.0 + 12.0 * a) * k + (t * (0.6 + d) + a * 6.0).sin() * 16.0 * k) % w;
        petal(cv, area.x as f32 - 30.0 * k + drift, area.y as f32 - 30.0 * k + fall, (3.2 + 3.4 * d) * k, t * (0.5 + b) + a * 6.3, c, al * (0.35 + 0.65 * b));
    }
    cv.unclip(old);
}
/// Petals thrown out from a line, `s` seconds ago, falling and fading.
pub fn burst(cv: &mut Canvas, th: &Theme, a: (f32, f32), b: (f32, f32), s: f32, n: u32) {
    if !(0.0..2.4).contains(&s) { return; }
    let k = cv.scale;
    let c = ink(th);
    for i in 0..n {
        let (p, q, r) = (chance(i * 5 + 11), chance(i * 5 + 12), chance(i * 5 + 13));
        let angle = q * std::f32::consts::TAU;
        let speed = (60.0 + 190.0 * r) * k * (1.0 - (-2.4 * s).exp()) / 2.4;
        let (x, y) = (mix(a.0, b.0, p) + angle.cos() * speed, mix(a.1, b.1, p) + angle.sin() * speed - 14.0 * k * s + 44.0 * k * s * s);
        petal(cv, x, y, (2.4 + 4.2 * p) * k, s * (2.0 + 5.0 * q) + p * 6.0, if i % 4 == 0 { 0xffffff } else if i % 4 == 1 { c.cut } else { c.petal }, (1.0 - s / 2.4).powf(0.8));
    }
}

/// What moves in the program's own title bar, over its picture: stars that twinkle and one that falls now and then, or
/// petals in the wind by day. `r` is the part of the bar that is free.
pub fn bar(cv: &mut Canvas, th: &Theme, r: R, t: f32) {
    if th.id == "contrast" { return; }
    let k = cv.scale;
    let old = cv.clip(r);
    if th.dark {
        for i in 0..26u32 {
            let (x, y) = (r.x as f32 + chance(i * 2 + 700) * r.w as f32, r.y as f32 + (2.0 + chance(i * 2 + 701) * 30.0) * k);
            let a = (0.5 + 0.5 * (t * (0.8 + 1.7 * chance(i + 740)) + i as f32 * 1.7).sin()).powi(2);
            let q = (0.6 + 0.8 * chance(i + 760)) * k;
            paint(cv, x - q - 1.0, y - q - 1.0, x + q + 1.0, y + q + 1.0, 0xffffff, |px, py| clamp(q + 0.3 - ((px - x).powi(2) + (py - y).powi(2)).sqrt()) * a * 0.8);
        }
        let (n, f) = ((t / 11.0).floor(), (t % 11.0) / 1.0);
        if f < 1.0 && n > 0.0 {
            let x = r.x as f32 + (0.1 + 0.6 * chance(n as u32 + 51)) * r.w as f32;
            blade(cv, (x, r.y as f32 + 2.0 * k), (x + 170.0 * k, r.y as f32 + 38.0 * k), 1.3 * k, (f - 0.35).max(0.0), f, 0xffffff, 0.9 * (1.0 - f));
        }
    }
    petals(cv, th, r, t, if th.dark { 5 } else { 9 }, 0.75);
    cv.unclip(old);
}
/// A light that runs along a line while something is being done.
pub fn runner(cv: &mut Canvas, r: R, c: u32, t: f32) {
    let w = r.w as f32;
    let at = r.x as f32 + ((t * 0.62) % 1.35 - 0.17) * w;
    let half = w * 0.16;
    paint(cv, at - half, r.y as f32, at + half, r.bottom() as f32 - 1.0, c, |x, _| (1.0 - ((x - at) / half).abs()).max(0.0).powf(0.7));
}

/// When the blade goes through, after the last step.
const STRIKE: f32 = 0.34;
/// `t`: since the window opened. `s`: since this scene began. `look`: where the mouse is, -1 to 1, for the depth.
pub fn draw(cv: &mut Canvas, th: &Theme, glyph: &mut Glyph, show: Show, t: f32, s: f32, look: (f32, f32)) {
    let k = cv.scale;
    let c = ink(th);
    let pane = R::new(0, 0, (PANE * k).round() as i32, cv.h);
    let old = cv.clip(pane);
    let (pw, h) = (pane.w as f32, cv.h as f32);
    for y in 0..cv.h { cv.fill(R::new(0, y, pane.w, 1), blend(c.low, c.top, ((y as f32 / h).powi(2) * 255.0) as u32)); }
    // Stars twinkle; one falls now and then.
    if th.dark {
        for i in 0..54 {
            let (x, y) = (chance(i * 2 + 400) * pw + look.0 * 2.0 * k, chance(i * 2 + 401).powf(1.3) * h * 0.72 + look.1 * 2.0 * k);
            let a = (0.35 + 0.65 * (0.5 + 0.5 * (t * (0.7 + 1.9 * chance(i + 900)) + i as f32).sin())) * ease(t * 1.4 - chance(i + 70));
            let r = (0.7 + 1.0 * chance(i + 60)) * k;
            paint(cv, x - r - 1.0, y - r - 1.0, x + r + 1.0, y + r + 1.0, 0xffffff, |px, py| clamp(r + 0.3 - ((px - x).powi(2) + (py - y).powi(2)).sqrt()) * a);
        }
        let (n, f) = ((t / 6.5).floor(), (t % 6.5) / 0.9);
        if f < 1.0 && n > 0.0 {
            let x = (0.15 + 0.6 * chance(n as u32 + 33)) * pw;
            let (a, b) = ((x, h * 0.05), (x + 150.0 * k, h * 0.05 + 62.0 * k));
            blade(cv, a, b, 1.5 * k, (f - 0.35).max(0.0), f, 0xffffff, 0.9 * (1.0 - f));
        }
    }
    // The moon comes up over the roofs, and goes down when Shimatsu does.
    let rise = match show { Show::Set => 1.0 - ease((s - 0.1) / 2.2) * 0.93, _ => ease((t - 0.05) / 1.5) };
    let (mx, my) = (MOON.0 * k + look.0 * 4.0 * k, mix(h + 20.0 * k, MOON.1 * k, rise) + look.1 * 4.0 * k);
    let r = 300.0 * UNIT * k;
    let struck = if show == Show::Cut { s - STRIKE } else if show == Show::Whole { 9.0 } else { -1.0 };
    let breath = 0.5 + 0.5 * (t * 0.9).sin();
    let lift = if show == Show::Cut && struck < 0.0 { ease(s / STRIKE) * 0.5 } else if struck >= 0.0 { 0.45 * (-2.2 * struck).exp() } else { 0.0 };
    let haze = if show == Show::Haze { ease(s / 0.8) } else { 0.0 };
    glow(cv, mx, my, r * 2.15, if th.dark { c.moon } else { 0xffffff }, (0.30 + 0.07 * breath + lift * 0.5) * (1.0 - haze * 0.7));
    // The icon's drawing, put on the scene.
    let at = |p: (f32, f32)| (mx + (p.0 - MID.0) * UNIT * k, my + (p.1 - MID.1) * UNIT * k);
    let (a, b) = (at(CUT[0]), at(CUT[1]));
    let n = (1024.0 * UNIT * k).round() as i32;
    // Right after the cut the two halves slide apart along the blade, then come together again.
    let apart = if struck >= 0.0 { 15.0 * k * (-5.0 * struck).exp() * (1.0 - (-60.0 * struck).exp()) } else { 0.0 };
    let shake = if (0.0..0.35).contains(&struck) { (struck * 95.0).sin() * (1.0 - struck / 0.35).powi(2) * 5.0 * k } else { 0.0 };
    let l = ((b.0 - a.0).powi(2) + (b.1 - a.1).powi(2)).sqrt();
    let (ux, uy) = ((b.0 - a.0) / l, (b.1 - a.1) / l);
    let gap = if struck >= 0.0 { 9.0 * k * clamp(struck * 8.0) * 0.42 } else { 0.0 };
    let written = match show { Show::Write(f) => f, Show::Cut | Show::Whole => 1.0, _ => 0.0 };
    let moon = blend(th.muted, c.moon, (haze * 150.0) as u32);
    let pm = if written > 0.0 { glyph.get(n) } else { None };
    for side in [1.0f32, -1.0] {
        let (ox, oy) = (ux * apart * side + shake, uy * apart * side);
        let (cx, cy) = (mx + ox, my + oy);
        // Only this side of the cut; before it, one whole.
        let half = |x: f32, y: f32| if struck < 0.0 { 1.0 } else { let (t, d) = along((a.0 + ox, a.1 + oy), (b.0 + ox, b.1 + oy), x, y); clamp(d * side - gap * (1.0 - (2.0 * t - 1.0).abs()).max(0.0) + 0.5) };
        paint(cv, cx - r - 1.0, cy - r - 1.0, cx + r + 1.0, cy + r + 1.0, moon, |x, y| clamp(r + 0.5 - ((x - cx).powi(2) + (y - cy).powi(2)).sqrt()) * half(x, y));
        for (i, (dx, dy, q)) in [(-0.46, -0.30, 0.13), (0.36, 0.42, 0.18), (0.10, -0.56, 0.08), (-0.30, 0.46, 0.09), (0.55, -0.16, 0.07)].into_iter().enumerate() {
            let (x0, y0, q) = (cx + dx * r, cy + dy * r, q * r);
            paint(cv, x0 - q - 1.0, y0 - q - 1.0, x0 + q + 1.0, y0 + q + 1.0, blend(0x000000, moon, 26 + (i as u32 % 2) * 8), |x, y| clamp(q + 0.5 - ((x - x0).powi(2) + (y - y0).powi(2)).sqrt()) * half(x, y));
        }
        if let Some(pm) = pm {
            let (gx, gy) = (at((0.0, 0.0)).0 + ox, at((0.0, 0.0)).1 + oy);
            let px = pm.data();
            let alpha = |x: i32, y: i32| if x < 0 || y < 0 || x >= n || y >= n { 0.0 } else { px[((y * n + x) * 4 + 3) as usize] as f32 / 255.0 };
            let g = n as f32;
            // Where the brush has been.
            let brushed = |x: f32, y: f32| {
                if written >= 1.0 { return 1.0; }
                let (u, v) = ((x - gx) / (UNIT * k), (y - gy) / (UNIT * k));
                let mut m = 0.0f32;
                for (i, (p, q, wide)) in STROKES.iter().enumerate() {
                    let f = clamp(written * 5.0 - i as f32);
                    if f <= 0.0 { break; }
                    let (t, d) = along(*p, *q, u, v);
                    // The horizontal ones end in a raised tip, the upright one begins with one.
                    let tip = (i < 2 && t > 0.70 && d > 0.0) || (i == 2 && t < 0.20 && d > 0.0);
                    let stem = i < 2 && (u - 495.0).abs() < 125.0;
                    if d.abs() < if tip { 110.0 } else if stem { 20.4 } else { *wide } { m = m.max(clamp((f * 1.12 - t) * 14.0)); }
                }
                m
            };
            for (inside, col) in [(true, blend(th.muted, c.on, (haze * 100.0) as u32)), (false, c.off)] {
                paint(cv, gx, gy, gx + g, gy + g, col, |x, y| {
                    let on = clamp(r + 0.5 - ((x - cx).powi(2) + (y - cy).powi(2)).sqrt());
                    let share = if inside { on } else { 1.0 - on };
                    if share <= 0.0 { return 0.0; }
                    let (fx, fy) = (x - gx - 0.5, y - gy - 0.5);
                    let (ix, iy) = (fx.floor() as i32, fy.floor() as i32);
                    let (dx, dy) = (fx - ix as f32, fy - iy as f32);
                    let al = mix(mix(alpha(ix, iy), alpha(ix + 1, iy), dx), mix(alpha(ix, iy + 1), alpha(ix + 1, iy + 1), dx), dy);
                    if al <= 0.004 { 0.0 } else { al * share * half(x, y) * brushed(x, y) }
                });
            }
        }
        if struck < 0.0 { break; }
    }
    // The brush's wet tip while it writes.
    if let Show::Write(f) = show {
        if f > 0.0 && f < 1.0 {
            let i = ((f * 5.0) as usize).min(4);
            let (p, q, _) = STROKES[i];
            let u = clamp(f * 5.0 - i as f32);
            let (x, y) = at((mix(p.0, q.0, u), mix(p.1, q.1, u)));
            glow(cv, x, y, 26.0 * k, c.cut, 0.8);
            glow(cv, x, y, 9.0 * k, 0xffffff, 0.9);
        }
    }
    // Thin clouds go by, in front of the moon.
    for i in 0..4u32 {
        let w = (90.0 + 90.0 * chance(i + 200)) * k;
        let x = (chance(i + 210) * (pw + w) + t * (5.0 + 6.0 * chance(i + 220)) * k) % (pw + w * 2.0) - w;
        let (y, half) = ((70.0 + 62.0 * i as f32) * k + look.1 * 6.0 * k, (3.5 + 3.5 * chance(i + 230)) * k);
        paint(cv, x - w, y - half * 2.0, x + w, y + half * 2.0, if th.dark { blend(c.low, 0xffffff, 190) } else { 0xffffff }, |px, py| { let u = 1.0 - ((px - x) / w).powi(2); let v = 1.0 - ((py - y) / (half * 2.0)).powi(2); (u.max(0.0) * v.max(0.0)) * (if th.dark { 0.13 } else { 0.6 } + haze * 0.5) });
    }
    if haze > 0.0 { glow(cv, mx, my, r * 2.0, c.top, 0.35 * haze); }
    let lit = match show { Show::Set => 1.0 - clamp(s / 2.0), _ => clamp((t - 0.7) / 1.6) };
    for far in 0..3 { roofs(cv, far, c.roofs[far], c.lamp, look.0 * [6.0, 10.0, 16.0][far] * k, t, lit); }
    petals(cv, th, pane, t, if show == Show::Set { 10 } else { 22 }, (1.0 - haze * 0.8) * clamp(t));
    // The cut itself.
    if struck >= 0.0 {
        let go = ease(struck / 0.13);
        let (a, b) = ((a.0 + shake, a.1), (b.0 + shake, b.1));
        let hot = (-4.0 * struck).exp();
        if hot > 0.02 { blade(cv, a, b, 17.0 * k * hot, 0.0, go, 0xffffff, hot); }
        blade(cv, a, b, 5.1 * k, 0.0, go, blend(0xffffff, c.cut, (hot * 200.0) as u32), 1.0);
        // A glint runs along it now and then.
        let g = (t % 3.6) / 0.7;
        if g < 1.0 && struck > 1.2 { let (x, y) = (mix(a.0, b.0, g), mix(a.1, b.1, g)); glow(cv, x, y, 24.0 * k, 0xffffff, 0.75 * (g * std::f32::consts::PI).sin()); }
        if struck < 2.5 {
            ring(cv, mx, my, r + 190.0 * k * ease(struck / 0.9), 2.2 * k, c.cut, 0.7 * (1.0 - clamp(struck / 0.9)));
            burst(cv, th, a, b, struck, 70);
            let f = 0.55 * (-14.0 * struck).exp();
            if f > 0.01 { paint(cv, 0.0, 0.0, pw, h, 0xffffff, |_, _| f); }
        }
    }
    cv.unclip(old);
}
