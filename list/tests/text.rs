// SPDX-License-Identifier: GPL-3.0-only

//! The parts that only work on text. Nothing on the PC is opened, so these run anywhere.
use shimatsu_list::{classic::{date, shared}, clean, command::{guid, packed}, used::turn};

#[test]
fn dates() {
    assert_eq!(date("20251203"), Some((2025, 12, 3)));
    assert_eq!(date(" 2024-02-29 "), Some((2024, 2, 29)));
    assert_eq!(date("2024/03/12"), Some((2024, 3, 12)));
    for bad in ["20230229", "19000101", "20991231", "3/12/2024", "12.03.2024", "2024-03/12", "2024-13-01", "20240100", "", "２０２４０３１２", "1710201600", "2024031", "202403120"] {
        assert_eq!(date(bad), None, "{bad}");
    }
}

#[test]
fn names() {
    assert_eq!(clean("  Mado\u{202e}exe.\r\n\tNice\u{200b}  "), "Madoexe. Nice");
    assert_eq!(clean("\u{200b}\u{202e}\u{2066}\u{feff}"), "");
    assert_eq!(clean("窓 ünï (x64)"), "窓 ünï (x64)");
    assert_eq!(clean("a\u{e0041}b\u{ad}c"), "abc");
    let long = clean(&"Mado Long ".repeat(500));
    assert!(long.chars().count() == 200 && long.ends_with('…'));
    let long = clean(&"窓".repeat(3000));
    assert_eq!(long.chars().count(), 200);
}

#[test]
fn numbers() {
    assert_eq!(guid("MsiExec.exe /X{6e1b7c52-0b7b-4c57-9b3b-5a1d0c000001} /qn"), Some("{6E1B7C52-0B7B-4C57-9B3B-5A1D0C000001}".into()));
    assert_eq!(guid("{6E1B7C52-0B7B-4C57-9B3B-5A1D0C00000}"), None);
    assert_eq!(guid("{{{{"), None);
    assert_eq!(guid("é{6E1B7C52-0B7B-4C57-9B3B-5A1D0C0000é1}"), None);
    // What Windows' installer itself writes for this product.
    assert_eq!(packed("{6E1B7C52-0B7B-4C57-9B3B-5A1D0C000001}"), "25C7B1E6B7B075C4B9B3A5D1C0000010");
    assert_eq!(packed("{90160000-008C-0000-1000-0000000FF1CE}"), "00006109C80000000100000000F01FEC");
}

#[test]
fn notes() {
    assert_eq!(turn("{6Q809377-6NS0-444O-8957-N3773S02200R}\\Znqb Bar\\bar.rkr"), "{6D809377-6AF0-444B-8957-A3773F02200E}\\Mado One\\one.exe");
    assert_eq!(turn(&turn("Ünï 窓 0-9 !")), "Ünï 窓 0-9 !");
}

#[test]
fn others_need_it() {
    assert!(shared("Microsoft Visual C++ 2015-2022 Redistributable (x64) - 14.40.33810", "Microsoft Corporation"));
    assert!(shared("Microsoft Windows Desktop Runtime - 8.0.11 (x64)", "Microsoft Corporation"));
    assert!(shared("Microsoft Edge WebView2 Runtime", ""));
    assert!(shared("Java(TM) SE Runtime Environment 8", "Oracle"));
    assert!(!shared("Visual Studio Code", "Microsoft Corporation"));
    assert!(!shared("Microsoft Visual C++ 2022 Redistributable", "Mado Soft"));
    assert!(!shared("Mado DirectX Game", "Mado Soft"));
}
