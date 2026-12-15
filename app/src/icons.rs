// SPDX-License-Identifier: GPL-3.0-only
// Copyright (c) 2026 invictus-1. Taken from Saihai.

//! The design system's line icons (24 grid, 1.75 stroke), rasterised to alpha masks on demand.

pub const SEARCH: &str = "M11 4a7 7 0 1 0 0 14 7 7 0 0 0 0-14zM20 20l-4-4";
pub const MIN: &str = "M5 12h14";
pub const MAX: &str = "M5 5h14v14H5z";
pub const RESTORE: &str = "M8 8h11v11H8zM5 16V5h11";
pub const CLOSE: &str = "M6 6l12 12M18 6 6 18";
pub const CHECK: &str = "M5 12.5l4.5 4.5L19 7.5";
pub const DASH: &str = "M6 12h12";
pub const RIGHT: &str = "M9 6l6 6-6 6";
pub const LEFT: &str = "M15 6l-6 6 6 6";
pub const DOWN: &str = "M6 9l6 6 6-6";
pub const GRID: &str = "M4 4h7v7H4zM13 4h7v7h-7zM4 13h7v7H4zM13 13h7v7h-7z";
pub const BROOM: &str = "M20 3l-8 8M8.5 9.5l6 6M8.5 9.5C5.5 11 4 15 3 20c5 1 10-1 11.5-4.5M7 20.3l2.5-4.3M11 19l1.5-2.5";
pub const EYE: &str = "M2.5 12c5-8 14-8 19 0-5 8-14 8-19 0zM12 9a3 3 0 1 0 0 6 3 3 0 0 0 0-6z";
pub const HISTORY: &str = "M12 7v5l3 2M4 12a8 8 0 1 0 2.5-5.8L4 8.5M4 4v4.5h4.5";
pub const POWER: &str = "M12 3v9M6.3 6.3a8 8 0 1 0 11.4 0";
pub const SETTINGS: &str = "M4 7h10M18 7h2M4 17h2M10 17h10M16 5v4M8 15v4";
pub const LOCK: &str = "M6 11h12v9H6zM8.5 11V8a3.5 3.5 0 0 1 7 0v3";
pub const FOLDER: &str = "M3 6h6l2 2h10v11H3z";
pub const WARN: &str = "M12 4 2.5 20h19zM12 10v5M12 17.5v.1";
pub const TRASH: &str = "M4 7h16M9 7V4h6v3M6.5 7l1 13h9l1-13M10 11v5M14 11v5";
pub const SAVE: &str = "M12 4v11M7 10.5l5 5 5-5M4 20h16";
pub const UNDO: &str = "M4 9h10a5.5 5.5 0 0 1 0 11H8M8 5 4 9l4 4";

pub type Seg = [f32; 4];

/// Flattens an SVG path (M L H V A C S Z, both cases) into line segments.
pub fn flatten(d: &str) -> Vec<Seg> {
    let b = d.as_bytes();
    let mut i = 0;
    let mut out = Vec::new();
    let (mut x, mut y, mut sx, mut sy) = (0f32, 0f32, 0f32, 0f32);
    let mut ctrl: Option<(f32, f32)> = None;
    let mut cmd = b'M';
    let num = |i: &mut usize| -> f32 {
        while *i < b.len() && (b[*i] == b' ' || b[*i] == b',') { *i += 1; }
        let s = *i;
        if *i < b.len() && b[*i] == b'-' { *i += 1; }
        let mut dot = false;
        while *i < b.len() && (b[*i].is_ascii_digit() || (b[*i] == b'.' && !dot)) { dot |= b[*i] == b'.'; *i += 1; }
        d[s..*i].parse().unwrap_or(0.0)
    };
    loop {
        while i < b.len() && b[i] == b' ' { i += 1; }
        if i >= b.len() { break; }
        if b[i].is_ascii_alphabetic() { cmd = b[i]; i += 1; }
        let rel = cmd.is_ascii_lowercase();
        let (ox, oy) = if rel { (x, y) } else { (0.0, 0.0) };
        let mut keep = None;
        match cmd.to_ascii_uppercase() {
            b'M' => { x = ox + num(&mut i); y = oy + num(&mut i); sx = x; sy = y; cmd = if rel { b'l' } else { b'L' }; }
            b'L' => { let (a, c) = (ox + num(&mut i), oy + num(&mut i)); out.push([x, y, a, c]); x = a; y = c; }
            b'H' => { let a = ox + num(&mut i); out.push([x, y, a, y]); x = a; }
            b'V' => { let c = oy + num(&mut i); out.push([x, y, x, c]); y = c; }
            b'Z' => { out.push([x, y, sx, sy]); x = sx; y = sy; }
            k @ (b'C' | b'S') => {
                let (x1, y1) = if k == b'C' { (ox + num(&mut i), oy + num(&mut i)) } else { ctrl.map_or((x, y), |(a, c)| (2.0 * x - a, 2.0 * y - c)) };
                let (x2, y2) = (ox + num(&mut i), oy + num(&mut i));
                let (x3, y3) = (ox + num(&mut i), oy + num(&mut i));
                let (mut px, mut py) = (x, y);
                for s in 1..=12 {
                    let t = s as f32 / 12.0; let u = 1.0 - t;
                    let f = |a: f32, b: f32, c: f32, d: f32| u * u * u * a + 3.0 * u * u * t * b + 3.0 * u * t * t * c + t * t * t * d;
                    let (qx, qy) = (f(x, x1, x2, x3), f(y, y1, y2, y3));
                    out.push([px, py, qx, qy]); px = qx; py = qy;
                }
                keep = Some((x2, y2)); x = x3; y = y3;
            }
            b'A' => {
                // Circular arcs only (rx == ry, no rotation), which is all the icon set uses.
                let mut r = num(&mut i); num(&mut i); num(&mut i);
                let (large, sweep) = (num(&mut i) != 0.0, num(&mut i) != 0.0);
                let (ex, ey) = (ox + num(&mut i), oy + num(&mut i));
                let (dx, dy) = (ex - x, ey - y);
                let len = (dx * dx + dy * dy).sqrt().max(1e-4);
                r = r.max(len / 2.0);
                let h = (r * r - len * len / 4.0).max(0.0).sqrt() * if large == sweep { -1.0 } else { 1.0 };
                let (cx, cy) = ((x + ex) / 2.0 - dy / len * h, (y + ey) / 2.0 + dx / len * h);
                let a0 = (y - cy).atan2(x - cx);
                let mut da = (ey - cy).atan2(ex - cx) - a0;
                let tau = std::f32::consts::TAU;
                if sweep && da <= 0.0 { da += tau } else if !sweep && da >= 0.0 { da -= tau }
                let (mut px, mut py) = (x, y);
                for s in 1..=20 {
                    let a = a0 + da * s as f32 / 20.0;
                    let (qx, qy) = (cx + r * a.cos(), cy + r * a.sin());
                    out.push([px, py, qx, qy]); px = qx; py = qy;
                }
                x = ex; y = ey;
            }
            _ => break,
        }
        ctrl = keep;
    }
    out
}

pub fn dist(px: f32, py: f32, s: &Seg) -> f32 {
    let (dx, dy) = (s[2] - s[0], s[3] - s[1]);
    let l = dx * dx + dy * dy;
    let t = if l > 0.0 { (((px - s[0]) * dx + (py - s[1]) * dy) / l).clamp(0.0, 1.0) } else { 0.0 };
    let (ex, ey) = (px - s[0] - t * dx, py - s[1] - t * dy);
    (ex * ex + ey * ey).sqrt()
}

/// `stroke` is the line's width on the 24 grid: 1.75 for most.
pub fn mask(path: &str, size: i32, stroke: f32) -> Vec<u8> {
    let k = size as f32 / 24.0;
    let segs: Vec<Seg> = flatten(path).iter().map(|s| [s[0] * k, s[1] * k, s[2] * k, s[3] * k]).collect();
    let half = (stroke * k / 2.0).max(0.6);
    let mut m = vec![0u8; (size * size) as usize];
    for y in 0..size { for x in 0..size {
        let d = segs.iter().map(|s| dist(x as f32 + 0.5, y as f32 + 0.5, s)).fold(f32::MAX, f32::min);
        m[(y * size + x) as usize] = ((half + 0.5 - d).clamp(0.0, 1.0) * 255.0) as u8;
    } }
    m
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn circle_closes_and_stays_on_radius() {
        let s = flatten("M11 4a7 7 0 1 0 0 14 7 7 0 0 0 0-14z");
        for g in &s { let r = ((g[2] - 11.0).powi(2) + (g[3] - 11.0).powi(2)).sqrt(); assert!((r - 7.0).abs() < 0.02, "{g:?}"); }
        assert!(s.iter().any(|g| g[2] > 17.5) && s.iter().any(|g| g[2] < 4.5));
    }
    #[test]
    fn compact_numbers() { assert_eq!(flatten("M7.5 11h.01"), vec![[7.5, 11.0, 7.51, 11.0]]); }
}
