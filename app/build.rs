// SPDX-License-Identifier: GPL-3.0-only
// Embeds the manifest (sharp text at any scaling, long paths, no administrator prompt), the icon and the version.
use std::{env, fs, path::Path};

fn main() {
    println!("cargo:rerun-if-changed=shimatsu.manifest");
    let dir = std::env::var("CARGO_MANIFEST_DIR").unwrap();
    println!("cargo:rustc-link-arg-bins=/MANIFEST:EMBED");
    println!("cargo:rustc-link-arg-bins=/MANIFESTUAC:NO");
    println!("cargo:rustc-link-arg-bins=/MANIFESTINPUT:{dir}\\shimatsu.manifest");
    println!("cargo:rerun-if-changed=assets/shimatsu.ico");
    let res = Path::new(&env::var("OUT_DIR").unwrap()).join("shimatsu.res");
    fs::write(&res, resources(&fs::read("assets/shimatsu.ico").unwrap())).unwrap();
    println!("cargo:rustc-link-arg-bins={}", res.display());
    // Look for DLLs in System32 only, never beside the exe.
    println!("cargo:rustc-link-arg-bins=/DEPENDENTLOADFLAG:0x800");
    if !std::env::var("CARGO_CFG_TARGET_FEATURE").unwrap_or_default().split(',').any(|f| f == "crt-static") { panic!("build with -C target-feature=+crt-static, as .cargo/config.toml does"); }
}

fn pad(b: &mut Vec<u8>) { while b.len() % 4 != 0 { b.push(0); } }
/// One resource, as rc.exe would write it: a numbered type and name, in US English.
fn resource(out: &mut Vec<u8>, ty: u16, id: u16, data: &[u8]) {
    for v in [data.len() as u32, 32, 0xffff | (ty as u32) << 16, 0xffff | (id as u32) << 16, 0, 0x0409_0000, 0, 0] { out.extend(v.to_le_bytes()); }
    out.extend(data);
    pad(out);
}
/// The icon's pictures, the list that names them, and the version. Writing them here saves needing rc.exe.
fn resources(ico: &[u8]) -> Vec<u8> {
    let mut out = vec![];
    resource(&mut out, 0, 0, &[]);
    let mut group = ico[..6].to_vec();
    for i in 0..u16::from_le_bytes([ico[4], ico[5]]) {
        let e = &ico[6 + i as usize * 16..][..16];
        let n = |i: usize| u32::from_le_bytes(e[i..i + 4].try_into().unwrap()) as usize;
        resource(&mut out, 3, i + 1, &ico[n(12)..n(12) + n(8)]);
        group.extend(&e[..12]);
        group.extend((i + 1).to_le_bytes());
    }
    resource(&mut out, 14, 1, &group);
    let version = env::var("CARGO_PKG_VERSION").unwrap();
    let v: Vec<u32> = version.split('.').map(|n| n.parse().unwrap()).collect();
    let (hi, lo) = (v[0] << 16 | v[1], v[2] << 16);
    let fixed: Vec<u8> = [0xfeef_04bd, 0x10000, hi, lo, hi, lo, 0x3f, 0, 0x40004, 1, 0, 0, 0].iter().flat_map(|v: &u32| v.to_le_bytes()).collect();
    let text = |k: &str, s: &str| node(k, 1, s.encode_utf16().chain([0]).flat_map(|c| c.to_le_bytes()).collect(), &[]);
    let strings = [text("CompanyName", "invictus-1"), text("FileDescription", "Shimatsu, App Uninstaller"), text("FileVersion", &version), text("LegalCopyright", "GPL-3.0-only"), text("OriginalFilename", "shimatsu.exe"), text("ProductName", "Shimatsu"), text("ProductVersion", &version)];
    let table = node("StringFileInfo", 1, vec![], &[node("040904b0", 1, vec![], &strings)]);
    let lang = node("VarFileInfo", 1, vec![], &[node("Translation", 0, vec![0x09, 0x04, 0xb0, 0x04], &[])]);
    resource(&mut out, 16, 1, &node("VS_VERSION_INFO", 0, fixed, &[table, lang]));
    out
}
/// One node of a version resource. Text lengths count characters, others bytes.
fn node(key: &str, text: u16, value: Vec<u8>, kids: &[Vec<u8>]) -> Vec<u8> {
    let mut b = vec![0; 6];
    b.extend(key.encode_utf16().chain([0]).flat_map(|c| c.to_le_bytes()));
    pad(&mut b);
    b.extend(&value);
    for k in kids { pad(&mut b); b.extend(k); }
    let (all, len) = (b.len() as u16, value.len() as u16 / if text == 1 { 2 } else { 1 });
    b[..2].copy_from_slice(&all.to_le_bytes());
    b[2..4].copy_from_slice(&len.to_le_bytes());
    b[4..6].copy_from_slice(&text.to_le_bytes());
    b
}
