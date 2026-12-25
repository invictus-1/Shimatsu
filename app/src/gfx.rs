// SPDX-License-Identifier: GPL-3.0-only
// Copyright (c) 2026 invictus-1. Taken from Saihai, with Shimatsu's own fonts.

//! Drawing without the GPU: a 32-bit bitmap in memory, GDI for text (which brings font fallback),
//! and our own anti-aliased shapes. Starting a GPU device costs ~200 ms here; this costs almost nothing.
use crate::{access::Role, icons, ui::speak::Heard, wide};
use std::{collections::HashMap, ptr::null_mut};
use windows_sys::Win32::{Foundation::*, Graphics::Gdi::*};

#[derive(Clone, Copy, Default, Debug, PartialEq)]
pub struct R { pub x: i32, pub y: i32, pub w: i32, pub h: i32 }
impl R {
    pub fn new(x: i32, y: i32, w: i32, h: i32) -> R { R { x, y, w, h } }
    pub fn has(&self, x: i32, y: i32) -> bool { x >= self.x && y >= self.y && x < self.x + self.w && y < self.y + self.h }
    pub fn right(&self) -> i32 { self.x + self.w }
    pub fn bottom(&self) -> i32 { self.y + self.h }
    pub fn inset(&self, d: i32) -> R { R::new(self.x + d, self.y + d, self.w - 2 * d, self.h - 2 * d) }
    pub fn and(&self, o: R) -> R { let (x, y) = (self.x.max(o.x), self.y.max(o.y)); R::new(x, y, (self.right().min(o.right()) - x).max(0), (self.bottom().min(o.bottom()) - y).max(0)) }
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum F {
    /// 14, the text everywhere.
    Body, Semi, Bold,
    /// 13: column heads. 12: the rail, and its page.
    Small, Rail, RailOn, Tag,
    /// Numbers and paths.
    Num, NumBold, Code,
    /// 21, 18, and the sentence about a leftover.
    Title, H2, Say,
    /// The letter in a program's square, small and large.
    Letter, LetterBig,
    /// 始末 in the corner.
    Mark,
}

pub struct Icon { pub size: i32, pub px: Vec<u32> } // straight-alpha ARGB

pub struct Canvas {
    pub w: i32, pub h: i32, pub dc: HDC, bmp: HBITMAP, bits: *mut u32,
    pub scale: f32, fonts: Vec<HFONT>, clip: R, pending: bool, masks: HashMap<(*const u8, i32), Vec<u8>>,
    /// A screen reader looks: what is drawn is also kept as words. Not while `hush` is above 0.
    pub listen: bool, pub hush: u32, pub heard: Vec<Heard>,
}

impl Drop for Canvas {
    // The DC first: what is chosen into it can't be freed.
    fn drop(&mut self) {
        unsafe {
            DeleteDC(self.dc);
            if !self.bmp.is_null() { DeleteObject(self.bmp); }
            for f in self.fonts.drain(..) { DeleteObject(f); }
        }
    }
}

/// Chinese and Japanese letters and their marks. Korean puts spaces between words, so its lines end there.
fn wide_letter(c: u16) -> bool { matches!(c, 0x3000..=0x30ff | 0x3400..=0x9fff | 0xf900..=0xfaff | 0xff00..=0xff60) }
fn closes(c: u16) -> bool { char::from_u32(c as u32).is_some_and(|c| "、。，．・：；！？）］｝」』】〉》〕…ーぁぃぅぇぉっゃゅょァィゥェォッャュョ,.:;!?)]}”’%".contains(c)) }
fn opens(c: u16) -> bool { char::from_u32(c as u32).is_some_and(|c| "（［｛「『【〈《〔([{“‘".contains(c)) }
fn cref(c: u32) -> COLORREF { (c >> 16 & 255) | (c & 0xff00) | (c & 255) << 16 }
pub fn blend(a: u32, b: u32, t: u32) -> u32 { // t 0..=255, share of a
    let u = 255 - t;
    let f = |s: u32| ((a >> s & 255) * t + (b >> s & 255) * u + 127) / 255;
    f(16) << 16 | f(8) << 8 | f(0)
}

// What didn't fit where it was drawn, and where each text stands, for the tests of the room.
#[cfg(test)]
thread_local! {
    pub static CUT: std::cell::RefCell<Vec<String>> = const { std::cell::RefCell::new(Vec::new()) };
    pub static DRAWN: std::cell::RefCell<Vec<(R, String)>> = const { std::cell::RefCell::new(Vec::new()) };
}
/// Both lists begin anew. What was drawn before this is given back: the texts that were cut, and pairs that stand on each other.
#[cfg(test)]
pub fn drawn() -> (Vec<String>, Vec<(String, String)>) {
    let cut = CUT.with(|c| std::mem::take(&mut *c.borrow_mut()));
    let all = DRAWN.with(|c| std::mem::take(&mut *c.borrow_mut()));
    let mut on = vec![];
    for (i, (a, s)) in all.iter().enumerate() {
        for (b, o) in &all[i + 1..] { let c = a.and(*b); if c.w > 2 && c.h > 5 { on.push((s.clone(), o.clone())); } }
    }
    (cut, on)
}

impl Canvas {
    pub fn new(scale: f32) -> Canvas {
        let dc = unsafe { CreateCompatibleDC(null_mut()) };
        unsafe { SetBkMode(dc, TRANSPARENT as i32); }
        let mut c = Canvas { w: 0, h: 0, dc, bmp: null_mut(), bits: null_mut(), scale, fonts: vec![], clip: R::default(), pending: false, masks: HashMap::new(), listen: false, hush: 0, heard: vec![] };
        c.set_scale(scale);
        c
    }
    pub fn set_scale(&mut self, scale: f32) {
        unsafe {
            self.scale = scale; self.masks.clear();
            SelectObject(self.dc, GetStockObject(SYSTEM_FONT));
            for f in self.fonts.drain(..) { DeleteObject(f); }
            let text = crate::words::face(); let mono = "Cascadia Mono";
            for (face, px, weight) in [(text, 14.0, 400), (text, 14.0, 600), (text, 14.0, 600), (text, 13.0, 400), (text, 12.0, 400), (text, 12.0, 600), (text, 12.5, 400), (mono, 13.0, 400), (mono, 13.0, 700), (mono, 12.5, 400),
                (text, 21.0, 600), (text, 18.0, 600), (text, 15.5, 400), (text, 13.0, 700), (text, 23.0, 700), ("Yu Mincho", 25.0, 600)] {
                self.fonts.push(CreateFontW(-(px * scale).round() as i32, 0, 0, 0, weight, 0, 0, 0, DEFAULT_CHARSET as u32, 0, 0, 6 /* CLEARTYPE_NATURAL_QUALITY */, 0, wide(face).as_ptr()));
            }
        }
    }
    pub fn resize(&mut self, w: i32, h: i32) {
        if (w, h) == (self.w, self.h) || w <= 0 || h <= 0 { return; }
        unsafe {
            let mut bi: BITMAPINFO = std::mem::zeroed();
            bi.bmiHeader = BITMAPINFOHEADER { biSize: 40, biWidth: w, biHeight: -h, biPlanes: 1, biBitCount: 32, ..std::mem::zeroed() };
            let mut bits = null_mut();
            let bmp = CreateDIBSection(self.dc, &bi, DIB_RGB_COLORS, &mut bits, null_mut(), 0);
            if bmp.is_null() { return; }
            SelectObject(self.dc, bmp);
            if !self.bmp.is_null() { DeleteObject(self.bmp); }
            self.bmp = bmp; self.bits = bits as *mut u32; self.w = w; self.h = h; self.clip = R::new(0, 0, w, h);
        }
    }
    pub fn px(&self, v: f32) -> i32 { (v * self.scale).round() as i32 }
    pub fn full(&self) -> R { R::new(0, 0, self.w, self.h) }
    /// Limits drawing to `r`; pass the returned rect to `unclip`.
    pub fn clip(&mut self, r: R) -> R { let old = self.clip; self.clip = old.and(r); old }
    pub fn unclip(&mut self, old: R) { self.clip = old; }
    pub fn clip_rect(&self) -> R { self.clip }
    pub fn pixels(&mut self) -> &mut [u32] {
        if self.pending { unsafe { GdiFlush(); } self.pending = false; }
        if self.bits.is_null() { return &mut []; }
        unsafe { std::slice::from_raw_parts_mut(self.bits, (self.w * self.h) as usize) }
    }
    pub fn fill(&mut self, r: R, c: u32) {
        let (r, w) = (r.and(self.clip), self.w);
        let p = self.pixels();
        for y in r.y..r.bottom() { p[(y * w + r.x) as usize..(y * w + r.right()) as usize].fill(c); }
    }
    /// What is at `r` now, for `veil` to fade back to.
    pub fn grab(&mut self, r: R) -> (R, Vec<u32>) {
        let (r, w) = (r.and(self.full()), self.w);
        let p = self.pixels();
        (r, (r.y..r.bottom()).flat_map(|y| p[(y * w + r.x) as usize..(y * w + r.right()) as usize].iter().copied()).collect())
    }
    /// Shows what was drawn since `grab` only this much, 0 to 255.
    pub fn veil(&mut self, (r, old): (R, Vec<u32>), t: u32) {
        let w = self.w;
        let p = self.pixels();
        for (i, o) in old.into_iter().enumerate() { let i = i as i32; let at = ((r.y + i / r.w) * w + r.x + i % r.w) as usize; p[at] = blend(p[at], o, t); }
    }
    pub fn dim(&mut self, c: u32, t: u32) { for p in self.pixels() { *p = blend(c, *p, t); } }
    pub fn round(&mut self, r: R, rad: i32, c: u32) { self.rounded(r, rad, c, None) }
    /// Rounded box with an edge.
    pub fn boxed(&mut self, r: R, rad: i32, fill: u32, edge: u32) { let e = self.px(1.0).max(1); self.rounded(r, rad, fill, Some((edge, e as f32))) }
    fn rounded(&mut self, r: R, rad: i32, c: u32, edge: Option<(u32, f32)>) {
        let (v, w) = (r.and(self.clip), self.w);
        let rad = rad.min(r.w / 2).min(r.h / 2).max(0) as f32;
        let (cx, cy) = (r.x as f32 + r.w as f32 / 2.0, r.y as f32 + r.h as f32 / 2.0);
        let (hx, hy) = (r.w as f32 / 2.0 - rad, r.h as f32 / 2.0 - rad);
        let band = rad.max(edge.map_or(0.0, |e| e.1)) as i32 + 1;
        let p = self.pixels();
        for y in v.y..v.bottom() {
            let mid = y >= r.y + band && y < r.bottom() - band;
            let mut x = v.x;
            while x < v.right() {
                // Straight interior: no corner and no edge to consider.
                if x >= r.x + band && x < r.right() - band && (mid || edge.is_none()) {
                    let end = (r.right() - band).min(v.right());
                    p[(y * w + x) as usize..(y * w + end) as usize].fill(c); x = end; continue;
                }
                let (qx, qy) = ((x as f32 + 0.5 - cx).abs() - hx, (y as f32 + 0.5 - cy).abs() - hy);
                let d = if rad > 0.0 { (qx.max(0.0).powi(2) + qy.max(0.0).powi(2)).sqrt() + qx.max(qy).min(0.0) - rad } else { qx.max(qy) };
                let cov = (0.5 - d).clamp(0.0, 1.0);
                if cov > 0.0 {
                    let i = (y * w + x) as usize;
                    let col = edge.map_or(c, |(e, t)| blend(e, c, ((d + t + 0.5).clamp(0.0, 1.0) * 255.0) as u32));
                    p[i] = blend(col, p[i], (cov * 255.0) as u32);
                }
                x += 1;
            }
        }
    }
    pub fn icon(&mut self, path: &'static str, x: i32, y: i32, size: i32, c: u32) { self.icon_w(path, x, y, size, c, 1.75) }
    /// With its own line width, on the 24 grid.
    pub fn icon_w(&mut self, path: &'static str, x: i32, y: i32, size: i32, c: u32, stroke: f32) {
        let key = (path.as_ptr(), size * 100 + (stroke * 10.0) as i32);
        let m = self.masks.remove(&key).unwrap_or_else(|| icons::mask(path, size, stroke));
        let (v, w) = (R::new(x, y, size, size).and(self.clip), self.w);
        let p = self.pixels();
        for yy in v.y..v.bottom() { for xx in v.x..v.right() {
            let a = m[((yy - y) * size + xx - x) as usize] as u32;
            if a > 0 { let i = (yy * w + xx) as usize; p[i] = blend(c, p[i], a); }
        } }
        self.masks.insert(key, m);
    }
    pub fn image(&mut self, im: &Icon, x: i32, y: i32) {
        let (v, w) = (R::new(x, y, im.size, im.size).and(self.clip), self.w);
        let p = self.pixels();
        for yy in v.y..v.bottom() { for xx in v.x..v.right() {
            let s = im.px[((yy - y) * im.size + xx - x) as usize];
            if s >> 24 > 0 { let i = (yy * w + xx) as usize; p[i] = blend(s, p[i], s >> 24); }
        } }
    }
    /// Puts pixels in place, row by row.
    pub fn paste(&mut self, r: R, px: &[u32]) {
        let (v, w) = (r.and(self.clip), self.w);
        if px.len() < (r.w * r.h) as usize { return; }
        let p = self.pixels();
        for y in v.y..v.bottom() { let from = ((y - r.y) * r.w + v.x - r.x) as usize; p[(y * w + v.x) as usize..(y * w + v.right()) as usize].copy_from_slice(&px[from..from + v.w as usize]); }
    }
    /// Its line shines as far as `glow`. A line graph, with a tinted area below it if asked, newest sample at the right edge.
    pub fn graph(&mut self, r: R, data: &[f32], slots: usize, max: f32, c: u32, area: bool, glow: f32) {
        if data.len() < 2 { return; }
        let (v, w) = (r.and(self.clip), self.w);
        let step = r.w as f32 / (slots - 1) as f32;
        let x0 = r.right() as f32 - step * (data.len() - 1) as f32;
        let at = |i: usize| r.bottom() as f32 - 1.0 - (data[i] / max).clamp(0.0, 1.0) * (r.h - 3) as f32;
        let half = 0.75 * self.scale;
        let p = self.pixels();
        for x in v.x..v.right() {
            let f = (x as f32 + 0.5 - x0) / step;
            if f < 0.0 { continue; }
            let i = (f as usize).min(data.len() - 2);
            let (a, b) = (at(i), at(i + 1));
            let ly = a + (b - a) * (f - i as f32).min(1.0);
            let t = half * (1.0 + ((b - a) / step).powi(2)).sqrt(); // keeps steep lines as thick as flat ones
            let (from, to) = ((ly - t - 1.0 - glow) as i32, if area { v.bottom() } else { (ly + t + 2.0 + glow) as i32 });
            for y in from.max(v.y)..to.min(v.bottom()) {
                let d = y as f32 + 0.5 - ly;
                let k = (y * w + x) as usize;
                if area && d > 0.0 { p[k] = blend(c, p[k], 46); }
                if glow > 0.0 { let g = 1.0 - (d.abs() - t).max(0.0) / glow; if g > 0.0 { p[k] = blend(c, p[k], (g * g * 90.0) as u32); } }
                let cov = (t + 0.5 - d.abs()).clamp(0.0, 1.0);
                if cov > 0.0 { p[k] = blend(c, p[k], (cov * 255.0) as u32); }
            }
        }
    }
    fn font(&self, f: F) { unsafe { SelectObject(self.dc, self.fonts[f as usize]); } }
    pub fn width(&self, f: F, s: &str) -> i32 {
        self.font(f);
        let u: Vec<u16> = s.encode_utf16().collect();
        let mut z = SIZE::default();
        unsafe { GetTextExtentPoint32W(self.dc, u.as_ptr(), u.len() as i32, &mut z); }
        z.cx
    }
    /// Keeps words for a reader, whole, however they are broken into lines or shortened when drawn.
    pub fn aloud(&mut self, r: R, role: Role, s: &str) { if self.listen && self.hush == 0 && !s.is_empty() { self.heard.push(Heard::Text(r, role, s.to_string())); } }
    /// What follows belongs together, until `end`.
    pub fn open(&mut self, role: Role, name: &str) { if self.listen { self.heard.push(Heard::Open(role, name.to_string())); } }
    pub fn end(&mut self) { if self.listen { self.heard.push(Heard::End); } }
    /// How many UTF-16 units of `u` fit in `w`.
    fn fit(&self, u: &[u16], w: i32) -> usize {
        let (mut n, mut z) = (0, SIZE::default());
        unsafe { GetTextExtentExPointW(self.dc, u.as_ptr(), u.len() as i32, w.max(0), &mut n, std::ptr::null_mut(), &mut z); }
        n as usize
    }
    /// Left-aligned, vertically centred, cut with an ellipsis. Returns the width used.
    pub fn text(&mut self, f: F, r: R, c: u32, s: &str) -> i32 { self.put(f, r, c, s, false) }
    pub fn text_r(&mut self, f: F, r: R, c: u32, s: &str) -> i32 { self.put(f, r, c, s, true) }
    pub fn text_c(&mut self, f: F, r: R, c: u32, s: &str) { let w = self.width(f, s).min(r.w); self.put(f, R::new(r.x + (r.w - w) / 2, r.y, w + 1, r.h), c, s, false); }
    fn put(&mut self, f: F, r: R, c: u32, s: &str, right: bool) -> i32 {
        let v = r.and(self.clip);
        if s.is_empty() || r.w <= 0 { return 0; }
        self.font(f);
        let mut u: Vec<u16> = s.encode_utf16().take(2048).collect();
        let n = self.fit(&u, r.w);
        if n < u.len() {
            #[cfg(test)]
            CUT.with(|c| c.borrow_mut().push(s.to_string()));
            let dots = self.width(f, "…");
            let mut n = self.fit(&u, r.w - dots);
            if n > 0 && (0xD800..0xDC00).contains(&u[n - 1]) { n -= 1; }
            u.truncate(n); u.push(0x2026);
        }
        let mut z = SIZE::default();
        unsafe {
            GetTextExtentPoint32W(self.dc, u.as_ptr(), u.len() as i32, &mut z);
            // The mark and the letters in a square are pictures.
            if self.listen && !matches!(f, F::Mark | F::Letter | F::LetterBig) {
                let role = match f { F::Title => Role::Heading(1), F::H2 => Role::Heading(2), F::Bold if !right => Role::Heading(3), _ => Role::Text };
                self.aloud(R::new(if right { r.right() - z.cx } else { r.x }, r.y, z.cx, r.h), role, s);
            }
            #[cfg(test)]
            DRAWN.with(|c| c.borrow_mut().push((R::new(if right { r.right() - z.cx } else { r.x }, r.y + (r.h - z.cy) / 2, z.cx, z.cy).and(v), String::from_utf16_lossy(&u))));
            // Where the line is lower than the letters, the tails of g and p still belong to them.
            let v = if z.cy > r.h { R::new(r.x, r.y + (r.h - z.cy) / 2, r.w, z.cy).and(self.clip) } else { v };
            if v.w > 0 && v.h > 0 {
                SetTextColor(self.dc, cref(c));
                let rc = RECT { left: v.x, top: v.y, right: v.right(), bottom: v.bottom() };
                ExtTextOutW(self.dc, if right { r.right() - z.cx } else { r.x }, r.y + (r.h - z.cy) / 2, ETO_CLIPPED, &rc, u.as_ptr(), u.len() as u32, std::ptr::null());
                self.pending = true;
            }
        }
        z.cx
    }
    /// Shortens a path by dropping folders after the first, because its end says the most.
    pub fn short(&self, f: F, s: &str, w: i32) -> String {
        if self.width(f, s) <= w { return s.to_string(); }
        let Some((head, mut rest)) = s.split_once('\\') else { return s.to_string() };
        while let Some((_, r)) = rest.split_once('\\') {
            rest = r;
            let t = format!("{head}\\…\\{rest}");
            if self.width(f, &t) <= w { return t; }
        }
        format!("…\\{rest}")
    }
    /// Breaks text into lines that fit `w`, at spaces and backslashes where it can.
    pub fn wrap(&self, f: F, s: &str, w: i32, max: usize) -> Vec<String> {
        self.font(f);
        let u: Vec<u16> = s.encode_utf16().take(4096).collect();
        let (mut i, mut out) = (0, Vec::new());
        while i < u.len() && out.len() < max {
            let rest = &u[i..];
            let mut n = self.fit(rest, w).max(1);
            if n < rest.len() {
                // Chinese and Japanese have no spaces: a line may end between any two of their letters, but none begins
                // with a mark that closes something, and none ends with one that opens it.
                let most = n;
                let ends = |k: usize| matches!(rest[k - 1], 32 | 92) || (wide_letter(rest[k - 1]) || wide_letter(rest[k])) && !closes(rest[k]) && !opens(rest[k - 1]) && rest[k] != 32;
                if let Some(k) = (1..=n).rev().find(|&k| ends(k)) { if k > n / 3 { n = k; } }
                if n == most && n > 1 && (0xDC00..0xE000).contains(&rest[n]) { n -= 1; }
            }
            let mut l = String::from_utf16_lossy(&rest[..n]);
            i += n;
            if out.len() + 1 == max && i < u.len() {
                #[cfg(test)]
                CUT.with(|c| c.borrow_mut().push(s.to_string()));
                l.push('…');
            }
            out.push(l.trim().to_string());
        }
        out
    }
    /// Writes the canvas as a PNG (stored, not compressed) for self-tests.
    pub fn png(&mut self, path: &std::path::Path) {
        let (w, h) = (self.w as usize, self.h as usize);
        let mut raw = Vec::with_capacity(h * (w * 3 + 1));
        for row in self.pixels().chunks(w) { raw.push(0); for p in row { raw.extend([(p >> 16) as u8, (p >> 8) as u8, *p as u8]); } }
        let (mut a, mut b) = (1u32, 0u32);
        for x in &raw { a = (a + *x as u32) % 65521; b = (b + a) % 65521; }
        let mut z = vec![0x78, 1];
        let n = raw.chunks(65535).count();
        for (i, c) in raw.chunks(65535).enumerate() { z.push((i + 1 == n) as u8); z.extend((c.len() as u16).to_le_bytes()); z.extend((!(c.len() as u16)).to_le_bytes()); z.extend(c); }
        z.extend((b << 16 | a).to_be_bytes());
        let table: Vec<u32> = (0..256u32).map(|n| (0..8).fold(n, |c, _| if c & 1 == 1 { 0xEDB88320 ^ (c >> 1) } else { c >> 1 })).collect();
        let mut out = b"\x89PNG\r\n\x1a\n".to_vec();
        let mut chunk = |t: &[u8], d: &[u8]| {
            out.extend((d.len() as u32).to_be_bytes());
            let s = out.len(); out.extend(t); out.extend(d);
            let crc = !out[s..].iter().fold(!0u32, |c, x| table[((c ^ *x as u32) & 255) as usize] ^ (c >> 8));
            out.extend(crc.to_be_bytes());
        };
        let mut hd = Vec::new(); hd.extend((w as u32).to_be_bytes()); hd.extend((h as u32).to_be_bytes()); hd.extend([8, 2, 0, 0, 0]);
        chunk(b"IHDR", &hd); chunk(b"IDAT", &z); chunk(b"IEND", &[]);
        let _ = std::fs::write(path, out);
    }
}
