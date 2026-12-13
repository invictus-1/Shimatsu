// SPDX-License-Identifier: GPL-3.0-only

//! The pictures in the title bar, drawn from the same shapes as the first drawings, and the
//! shapes of the animations. Drawn once for each size and theme, then kept.
use crate::{gfx::{blend, Canvas, R}, theme::Theme};
use resvg::{tiny_skia::{Pixmap, Transform}, usvg};

/// 640 by 60 points, like in the design.
pub const W: f32 = 640.0;
pub const H: f32 = 60.0;

pub fn svg_of(id: &str) -> &'static str {
    match id {
        "shinobi" => include_str!("../art/shinobi.svg"),
        "susuharai" => include_str!("../art/susuharai.svg"),
        "joya" => include_str!("../art/joya.svg"),
        "hinoki" => include_str!("../art/hinoki.svg"),
        "sumi" => include_str!("../art/sumi.svg"),
        "aizome" => include_str!("../art/aizome.svg"),
        "sekitei" => include_str!("../art/sekitei.svg"),
        "sento" => include_str!("../art/sento.svg"),
        "gomi" => include_str!("../art/gomi.svg"),
        _ => include_str!("../art/contrast.svg"),
    }
}

/// Shapes in SVG, drawn into pixels `w` by `h`, scaled from `vw` by `vh`. Premultiplied, as tiny-skia makes them.
pub fn draw(text: &str, w: i32, h: i32) -> Option<Pixmap> {
    let p = shape(text, w, h);
    if p.is_none() { crate::live::trouble(crate::problem_list::Problem::Page); }
    p
}
fn shape(text: &str, w: i32, h: i32) -> Option<Pixmap> {
    let tree = usvg::Tree::from_str(text, &usvg::Options::default()).ok()?;
    let mut pm = Pixmap::new(w.max(1) as u32, h.max(1) as u32)?;
    let size = tree.size();
    resvg::render(&tree, Transform::from_scale(w as f32 / size.width(), h as f32 / size.height()), &mut pm.as_mut());
    Some(pm)
}

/// Puts premultiplied pixels on the canvas at `x`, `y`, `fade` times as strong at each column (0 to 1).
pub fn put(cv: &mut Canvas, pm: &Pixmap, x: i32, y: i32, fade: &dyn Fn(i32) -> f32) {
    let (pw, ph) = (pm.width() as i32, pm.height() as i32);
    let v = R::new(x, y, pw, ph).and(cv.clip_rect());
    let cw = cv.w;
    let src = pm.data();
    let fades: Vec<f32> = (0..pw).map(|i| fade(i).clamp(0.0, 1.0)).collect();
    let p = cv.pixels();
    for yy in v.y..v.bottom() {
        for xx in v.x..v.right() {
            let (sx, sy) = (xx - x, yy - y);
            let k = ((sy * pw + sx) * 4) as usize;
            let f = fades[sx as usize];
            let a = src[k + 3] as f32 * f;
            if a < 0.5 { continue; }
            // Back from premultiplied, then laid over what's there.
            let un = |c: u8| ((c as f32 * 255.0 / src[k + 3] as f32).min(255.0)) as u32;
            let c = un(src[k]) << 16 | un(src[k + 1]) << 8 | un(src[k + 2]);
            let i = (yy * cw + xx) as usize;
            p[i] = blend(c, p[i], a as u32);
        }
    }
}

/// The title bar's picture for a theme at a scale, kept until either changes.
#[derive(Default)]
pub struct Art { key: (usize, u32), pm: Option<Pixmap> }
impl Art {
    pub fn get(&mut self, theme: usize, t: &Theme, scale: f32) -> Option<&Pixmap> {
        let key = (theme, (scale * 1000.0) as u32);
        if self.key != key || self.pm.is_none() {
            self.pm = draw(svg_of(t.id), (W * scale).round() as i32, (H * scale).round() as i32);
            self.key = key;
        }
        self.pm.as_ref()
    }
}
