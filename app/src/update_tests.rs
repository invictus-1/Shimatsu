// SPDX-License-Identifier: GPL-3.0-only

//! Made-up releases only. Nothing here goes online.
use super::*;

fn answer(tag: &str, assets: &[(&str, &str)]) -> String {
    let a: Vec<String> = assets.iter().map(|(n, u)| format!(r#"{{"name":"{n}","browser_download_url":"{u}","size":4000000,"uploader":{{"login":"x"}}}}"#)).collect();
    format!(r###"{{"tag_name":"{tag}","name":"Shimatsu {tag}","draft":false,"prerelease":false,"id":12,"html_url":"https://github.com/invictus-1/Shimatsu/releases/tag/{tag}","body":"## What's new\r\n- The list is there at once — \"quick\"\r\n- 始末 😀","assets":[{}]}}"###, a.join(","))
}
const DL: &str = "https://github.com/invictus-1/Shimatsu/releases/download";

#[test]
fn a_made_up_release_is_read() {
    let t = answer("v9.0.0", &[("Shimatsu-Setup-9.0.0.exe", &format!("{DL}/v9.0.0/Shimatsu-Setup-9.0.0.exe")), ("Shimatsu-Setup-9.0.0.exe.sig", &format!("{DL}/v9.0.0/Shimatsu-Setup-9.0.0.exe.sig")), ("Shimatsu-Portable-9.0.0.exe", &format!("{DL}/v9.0.0/Shimatsu-Portable-9.0.0.exe"))]);
    let r = release_of(t.as_bytes()).unwrap();
    assert_eq!(r.version, "9.0.0");
    assert!(r.newer());
    assert_eq!(r.notes, "## What's new\n- The list is there at once — \"quick\"\n- 始末 😀");
    assert_eq!(r.setup.as_ref().unwrap().0, "Shimatsu-Setup-9.0.0.exe");
    assert!(r.sig.as_ref().unwrap().ends_with(".exe.sig"));
    assert_eq!(r.page, "https://github.com/invictus-1/Shimatsu/releases/tag/v9.0.0");
    // This version itself, and an older one, are nothing new.
    assert!(!release_of(answer(&format!("v{}", crate::setup::VERSION), &[]).as_bytes()).unwrap().newer());
    assert!(!release_of(answer("v1.0.0", &[]).as_bytes()).unwrap().newer());
}
/// A setup from anywhere but Shimatsu's own releases is left out, and a page elsewhere isn't opened.
#[test]
fn downloads_only_from_shimatsus_own_releases() {
    for bad in ["https://evil.example/invictus-1/Shimatsu/releases/download/v9/Shimatsu-Setup-9.0.0.exe", "http://github.com/invictus-1/Shimatsu/releases/download/v9/Shimatsu-Setup-9.0.0.exe",
        "https://github.com/someone/Shimatsu/releases/download/v9/Shimatsu-Setup-9.0.0.exe", "https://github.com/invictus-1/Shimatsu/releases/download/v9/../../x/Shimatsu-Setup-9.0.0.exe",
        "https://github.com:8443/invictus-1/Shimatsu/releases/download/v9/Shimatsu-Setup-9.0.0.exe", "https://user@github.com/invictus-1/Shimatsu/releases/download/v9/Shimatsu-Setup-9.0.0.exe",
        "https://github.com/invictus-1/Shimatsu/releases/download/v9/%2e%2e/Shimatsu-Setup-9.0.0.exe", "https://github.com.evil.example/invictus-1/Shimatsu/releases/download/v9/Shimatsu-Setup-9.0.0.exe"] {
        assert!(!download_ok(bad), "{bad}");
        let r = release_of(answer("v9.0.0", &[("Shimatsu-Setup-9.0.0.exe", bad)]).as_bytes()).unwrap();
        assert!(r.setup.is_none(), "{bad}");
    }
    assert!(download_ok(&format!("{DL}/v9.0.0/Shimatsu-Setup-9.0.0.exe")));
    let t = answer("v9.0.0", &[]).replace("https://github.com/invictus-1/Shimatsu/releases/tag/v9.0.0", "https://evil.example/");
    assert_eq!(release_of(t.as_bytes()).unwrap().page, "https://github.com/invictus-1/Shimatsu/releases/latest");
    for hop in ["https://objects.githubusercontent.com/x", "https://release-assets.githubusercontent.com/x?y=1", "https://api.github.com/repos"] { assert!(hop_ok(hop), "{hop}"); }
    for hop in ["http://objects.githubusercontent.com/x", "https://githubusercontent.com.evil.example/x", "https://evil.example/github.com", "https://xgithub.com/"] { assert!(!hop_ok(hop), "{hop}"); }
}
#[test]
fn odd_answers_are_no_release() {
    for t in ["", "{", "[]", r#"{"tag_name":5}"#, r#"{"tag_name":"v1","body":"\x"}"#, "{\"tag_name\":\"v1\",\"body\":\"a\nb\"}", r#"{"tag_name":"v1"} x"#] { assert!(release_of(t.as_bytes()).is_none(), "{t}"); }
    let deep = "[".repeat(10_000);
    assert!(json(deep.as_bytes()).is_none());
    assert_eq!(release_of(br#"{"tag_name":"v2.0.0","assets":null,"body":null}"#).unwrap().version, "2.0.0");
}
#[test]
fn versions_compare_as_numbers() {
    assert!(parse("v1.10.0") > parse("1.9.9"));
    assert_eq!(parse("1.2.0-beta"), (1, 2, 0));
    assert_eq!(parse("nonsense"), (0, 0, 0));
    assert!(newer_setup("Shimatsu-Setup-99.0.0.exe"));
    for n in ["99.extra", "99.0.0.1", r"99.0.0-\part", "99.0.0:other", "99.0.0/other"] {
        assert!(!newer_setup(&format!("Shimatsu-Setup-{n}.exe")));
    }
    for n in ["Shimatsu-Setup-1.0.0.exe", &format!("Shimatsu-Setup-{}.exe", crate::setup::VERSION), "Shimatsu-Portable-99.0.0.exe", "Gazou-Setup-99.0.0.exe", "Shimatsu-Setup-99.0.0.exe.sig"] { assert!(!newer_setup(n), "{n}"); }
}
/// The real Shimatsu 1.0.0 setup and its signature by the suite's key, if they lie in `dist`: it is accepted as signed,
/// but refused as not newer. One byte changed, and it isn't signed at all.
#[test]
fn the_suites_signature_is_checked() {
    assert_eq!(base64("aGVsbG8=").unwrap(), b"hello");
    assert_eq!(base64("aGVsbG8hIQ==").unwrap(), b"hello!!");
    assert!(base64("a$==").is_none());
    let dist = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join(r"..\dist");
    let (Ok(mut setup), Ok(sig)) = (std::fs::read(dist.join("Shimatsu-Setup-1.0.0.exe")), std::fs::read(dist.join("Shimatsu-Setup-1.0.0.exe.sig"))) else { eprintln!("no 1.0.0 setup in dist: skipped"); return };
    let name = signed(&setup, &sig).unwrap();
    assert_eq!(name, "Shimatsu-Setup-1.0.0.exe");
    assert!(!newer_setup(&name));
    let n = setup.len() / 2;
    setup[n] ^= 1;
    assert!(signed(&setup, &sig).is_none());
    setup[n] ^= 1;
    assert!(signed(&setup, b"bm9uc2Vuc2U=").is_none());
    assert!(signed(&setup, &sig[..sig.len() - 8]).is_none());
}
#[test]
fn once_a_day_at_most() {
    let day = 24 * 3600;
    assert!(due(true, 0, 1_800_000_000));
    assert!(!due(true, 1_800_000_000, 1_800_000_000 + day - 1));
    assert!(due(true, 1_800_000_000, 1_800_000_000 + day));
    assert!(!due(false, 0, 1_800_000_000));
    // The clock went back: asked again rather than never.
    assert!(due(true, 1_900_000_000, 1_800_000_000));
}
