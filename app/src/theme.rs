// SPDX-License-Identifier: GPL-3.0-only
// Made from design/themes.js.

//! The ten themes: colours, the picture in the title bar, and the colours of the kinds of leftovers.

#[derive(Debug)]
pub struct Theme { pub id: &'static str, pub name: &'static str, pub signs: &'static str, pub dark: bool, /** The wooden beam along the top, for the two in a temple: light, dark, shadow. */ pub beam: Option<(u32, u32, u32)>,
    pub bg: u32, pub surface: u32, pub raised: u32, pub sunken: u32, pub line: u32, pub line_strong: u32, pub ink: u32, pub muted: u32, pub accent: u32, pub accent_ink: u32, pub soft: u32, pub on_accent: u32, pub warn: u32, pub ok: u32, }
pub static THEMES: &[Theme] = &[
    Theme { id: "shinobi", name: "Shinobi", signs: "忍", dark: true, beam: None, bg: 0x12121c, surface: 0x191927, raised: 0x252538, sunken: 0x0b0b13, line: 0x313149, line_strong: 0x77779a, ink: 0xe9e8f4, muted: 0xb0afc8, accent: 0xd8384e, accent_ink: 0xff8090, soft: 0x43203a, on_accent: 0xffffff, warn: 0xeec566, ok: 0x80d3bd, },
    Theme { id: "susuharai", name: "Susuharai", signs: "煤払い", dark: false, beam: Some((0x8a5a33, 0x75492a, 0x4d2d16)), bg: 0xe3d0b0, surface: 0xfbf7ec, raised: 0xf3ebd8, sunken: 0xfffdf6, line: 0xd9c8a8, line_strong: 0x84735a, ink: 0x2a2018, muted: 0x5c4e3a, accent: 0x27467c, accent_ink: 0x27467c, soft: 0xcdd6de, on_accent: 0xffffff, warn: 0x7a4800, ok: 0x1d5e48, },
    Theme { id: "joya", name: "Joya", signs: "除夜", dark: true, beam: Some((0x5b3521, 0x4a2a1b, 0x2c170e)), bg: 0x1a100c, surface: 0x241711, raised: 0x33221a, sunken: 0x110a07, line: 0x463026, line_strong: 0x8f7565, ink: 0xf6e9d8, muted: 0xc0a995, accent: 0xe8623a, accent_ink: 0xff9068, soft: 0x532c1d, on_accent: 0x1d0a04, warn: 0xf2c45f, ok: 0x8fcfae, },
    Theme { id: "hinoki", name: "Hinoki", signs: "檜", dark: false, beam: None, bg: 0xf3e7d3, surface: 0xfffaf1, raised: 0xf8efdf, sunken: 0xffffff, line: 0xe6d6bd, line_strong: 0x8c7d68, ink: 0x2b2219, muted: 0x625646, accent: 0x9a4a1c, accent_ink: 0x8e4319, soft: 0xf2d9c0, on_accent: 0xffffff, warn: 0x7a4c00, ok: 0x1f6148, },
    Theme { id: "sumi", name: "Sumi", signs: "墨", dark: true, beam: None, bg: 0x17181a, surface: 0x1e1f22, raised: 0x2a2c30, sunken: 0x101113, line: 0x34363b, line_strong: 0x777b83, ink: 0xeceae4, muted: 0xafb1b6, accent: 0xe4e0d6, accent_ink: 0xe4e0d6, soft: 0x3c3e44, on_accent: 0x17181a, warn: 0xe8c060, ok: 0x84cdb0, },
    Theme { id: "contrast", name: crate::words::key("High contrast"), signs: "", dark: true, beam: None, bg: 0x000000, surface: 0x000000, raised: 0x161616, sunken: 0x000000, line: 0x8a8a8a, line_strong: 0xffffff, ink: 0xffffff, muted: 0xf0f0f0, accent: 0xffe600, accent_ink: 0xffe600, soft: 0x333000, on_accent: 0x000000, warn: 0xffd040, ok: 0x7dffb8, },
    Theme { id: "aizome", name: "Aizome", signs: "藍染", dark: true, beam: None, bg: 0x0f1f42, surface: 0x142a56, raised: 0x1d3768, sunken: 0x0a1630, line: 0x2b4780, line_strong: 0x7f97c4, ink: 0xf2f5fb, muted: 0xb8c6e2, accent: 0xf2f5fb, accent_ink: 0xcfe0ff, soft: 0x31518f, on_accent: 0x12264f, warn: 0xffd479, ok: 0x8fe0c8, },
    Theme { id: "sekitei", name: "Sekitei", signs: "石庭", dark: false, beam: None, bg: 0xd8d7d0, surface: 0xefeee9, raised: 0xe5e4dd, sunken: 0xfaf9f6, line: 0xc8c7be, line_strong: 0x7a7b74, ink: 0x23261f, muted: 0x4b4e45, accent: 0x3f5f2a, accent_ink: 0x35521f, soft: 0xcdd8be, on_accent: 0xffffff, warn: 0x6c4600, ok: 0x1a5344, },
    Theme { id: "sento", name: "Sentō", signs: "銭湯", dark: false, beam: None, bg: 0xbfe3ea, surface: 0xf5fcfd, raised: 0xe2f3f6, sunken: 0xffffff, line: 0xb4d8df, line_strong: 0x5f848d, ink: 0x0f2b36, muted: 0x335560, accent: 0x0b6b8f, accent_ink: 0x075572, soft: 0xfbe08a, on_accent: 0xffffff, warn: 0x7b4700, ok: 0x0c5847, },
    Theme { id: "gomi", name: "Gomi no hi", signs: "ごみの日", dark: false, beam: None, bg: 0xf7d64a, surface: 0xfffdf2, raised: 0xfdf3c4, sunken: 0xffffff, line: 0xead98e, line_strong: 0x857635, ink: 0x24221a, muted: 0x564e2c, accent: 0x1f5fa8, accent_ink: 0x194d88, soft: 0xcfe2f5, on_accent: 0xffffff, warn: 0x7c3800, ok: 0x1a5840, },
];
/// The kinds of leftovers: the program itself, settings, caches, logs, background, Windows' notes, yours, not sure.
pub const KIND_LIGHT: [u32; 8] = [0x2f5fa6, 0xb87408, 0x2d8468, 0x7357b5, 0xc0532c, 0x6d7480, 0xb8407a, 0x918f85];
pub const KIND_DARK: [u32; 8] = [0x6fa8ea, 0xe9b95a, 0x62c4a4, 0xa9a0f0, 0xef8d6a, 0xb9bcc4, 0xf08cb4, 0x8b8e98];
pub fn kinds(t: &Theme) -> &'static [u32; 8] { if t.dark { &KIND_DARK } else { &KIND_LIGHT } }
