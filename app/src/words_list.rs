// SPDX-License-Identifier: GPL-3.0-only

//! Finds every text in the code that a person reads, and holds the files in `lang` against them. A new or changed text
//! needs its translation in each of the six files, and a counted one its two English forms in `en.json`.

use crate::words::{parse, Lang, Said, Table};
use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

/// Where a text is, and whether it's a counted one.
#[derive(Default)]
struct Use {
    counted: bool,
    at: String,
}

fn src() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("src")
}

fn sources() -> Vec<PathBuf> {
    let mut all: Vec<PathBuf> = std::fs::read_dir(src()).unwrap().map(|e| e.unwrap().path()).collect();
    all.sort();
    // The files with only tests have made-up texts.
    all.retain(|p| p.file_name().is_some_and(|n| { let n = n.to_string_lossy(); n.ends_with(".rs") && !["_test.rs", "_tests.rs", "words_list.rs"].iter().any(|e| n.ends_with(e)) }));
    all
}

fn read(path: &Path) -> String {
    std::fs::read_to_string(path).unwrap_or_else(|e| panic!("{}: {e}", path.display())).replace("\r\n", "\n")
}

/// A quoted text at the start of `s`, and how long it is there.
pub(crate) fn quoted(s: &str) -> Option<(String, usize)> {
    let mut signs = s.strip_prefix('"')?.char_indices().peekable();
    let mut out = String::new();
    while let Some((at, c)) = signs.next() {
        match c {
            '"' => return Some((out, at + 2)),
            '\\' => match signs.next()?.1 {
                'n' => out.push('\n'),
                // The text goes on after the spaces of the next line.
                '\n' => while signs.next_if(|(_, c)| c.is_whitespace()).is_some() {},
                c => out.push(c),
            },
            c => out.push(c),
        }
    }
    None
}

/// The texts given to `tr`, `fill`, `key` and `count`. A text that gets there by another way is marked with `key`.
fn calls(code: &str, mut found: impl FnMut(String, bool, usize)) {
    for name in ["tr", "fill", "key", "count", "counted"] {
        let call = format!("{name}(");
        for (at, _) in code.match_indices(&call) {
            let line = &code[code[..at].rfind('\n').map_or(0, |n| n + 1)..at];
            // Another function that only ends like it, or something's own.
            let other = code[..at].chars().next_back().is_some_and(|c| c.is_alphanumeric() || "_.".contains(c));
            if other || line.trim_start().starts_with("//") {
                continue;
            }
            if let Some((text, _)) = quoted(code[at + call.len()..].trim_start()) {
                found(text, name.starts_with("count"), at);
            }
        }
    }
}

fn used() -> BTreeMap<String, Use> {
    let mut all: BTreeMap<String, Use> = BTreeMap::new();
    let mut add = |text: String, counted: bool, path: &Path, before: &str| {
        let u = all.entry(text).or_default();
        u.counted |= counted;
        u.at = format!("{}:{}", path.strip_prefix(src()).unwrap().display(), before.matches('\n').count() + 1);
    };
    for path in sources() {
        let whole = read(&path);
        // The tests of a file stand at its end, with made-up texts.
        let code = whole.split("\n#[cfg(test)]\nmod tests").next().unwrap();
        calls(code, |text, counted, at| add(text, counted, &path, &code[..at]));
    }
    // Every app has this list in the same form, so it stands there without a call.
    let path = src().join("problem_list.rs");
    let whole = read(&path);
    let mut at = whole.find("problems! {").unwrap();
    let end = at + whole[at..].find("\n}").unwrap();
    while let Some(next) = whole[at..end].find('"') {
        let (text, len) = quoted(&whole[at + next..]).unwrap();
        add(text, false, &path, &whole[..at]);
        at += next + len;
    }
    all
}

/// `{n}` and the like, in order.
fn places(text: &str) -> Vec<&str> {
    let mut all: Vec<_> = text.split('{').skip(1).filter_map(|p| p.split_once('}')).map(|p| p.0).collect();
    all.sort_unstable();
    all
}

/// What is wrong in one language's file.
fn faults(l: Lang, table: &Table, used: &BTreeMap<String, Use>) -> Vec<String> {
    let mut wrong = Vec::new();
    for (key, said) in table {
        let mut say = |what: &str| wrong.push(format!("{}: {key:?} {what}", l.tag()));
        let Some(u) = used.get(key) else {
            say("isn't used anywhere");
            continue;
        };
        let forms: Vec<&String> = match said {
            Said::One(text) if !u.counted => vec![text],
            Said::Counted(forms) if u.counted && forms.len() == l.forms() => forms.iter().collect(),
            _ => {
                say(&format!("needs {}", if u.counted { l.forms() } else { 1 }));
                continue;
            }
        };
        for f in forms {
            if f.trim().is_empty() {
                say("is empty");
            }
            if places(key) != places(f) {
                say(&format!("has other places in {f:?}"));
            }
            if f.contains("||") {
                say("still has the hint");
            }
        }
    }
    wrong
}

/// The keys in the order of the file, which a table forgets.
fn sorted(file: &str) -> bool {
    let keys: Vec<_> = file.lines().filter_map(|l| quoted(l.strip_prefix("  ")?)).map(|k| k.0).collect();
    keys.is_sorted_by(|a, b| a < b)
}

#[test]
fn translations_fit_what_is_used() {
    let used = used();
    assert!(used.len() > 500, "only {} texts found", used.len());
    let mut wrong = Vec::new();
    for l in Lang::ALL {
        wrong.extend(faults(l, &parse(l.file()), &used));
        if !sorted(l.file()) {
            wrong.push(format!("{}: not sorted by key, or one is there twice", l.tag()));
        }
    }
    let english = parse(Lang::En.file());
    let counted = used.iter().filter(|(k, u)| u.counted && !english.contains_key(*k));
    wrong.extend(counted.map(|(k, u)| format!("en: {k:?} is counted in {} and has no forms", u.at)));
    assert!(wrong.is_empty(), "{}", wrong.join("\n"));
}

#[test]
fn nothing_is_left_in_english() {
    let used = used();
    let mut left = Vec::new();
    for l in Lang::ALL.into_iter().filter(|l| *l != Lang::En) {
        let table = parse(l.file());
        let missing = used.iter().filter(|(k, _)| !table.contains_key(*k));
        left.extend(missing.map(|(k, u)| format!("{}: {k:?} ({})", l.tag(), u.at)));
    }
    assert!(left.is_empty(), "{} left\n{}", left.len(), left.join("\n"));
}

#[test]
fn faults_are_seen() {
    let made = |(text, counted): (&str, bool)| (text.to_owned(), Use { counted, at: String::new() });
    let used = [("Save {file}", false), ("{n} pages", true), ("Open", false)].map(made).into();
    let count = |l, file: &str| faults(l, &parse(file), &used).len();
    let good = r#"{ "Open": "Öffnen", "Save {file}": "{file} speichern", "{n} pages": ["{n} Seite", "{n} Seiten"] }"#;
    assert_eq!(count(Lang::De, good), 0);
    let bad = r#"{ "Open": "", "Save {file}": "{name} speichern", "{n} pages": ["{n} Seiten"], "Gone": "Weg" }"#;
    assert_eq!(count(Lang::De, bad), 4);
    assert_eq!(count(Lang::Ru, r#"{ "{n} pages": ["{n} a", "{n} b", "{n} c"] }"#), 0);
    assert_eq!(count(Lang::Ja, r#"{ "{n} pages": ["{n} a"], "Open": "Open||hint" }"#), 1);
    assert!(sorted("{\n  \"a\": \"1\",\n  \"b\": \"2\"\n}") && !sorted("{\n  \"b\": \"1\",\n  \"a\": \"2\"\n}"));
}

#[test]
fn calls_are_found() {
    let mut got = Vec::new();
    let code = "tr(\"One\") x.tr(\"No\") str(\"No\") words::fill(\n  \"Two \\\"{a}\\\" \\\n   goes on\", x) tr(name)\n// tr(\"No\")\n\
                count(\"{n} files\", 3, &[])";
    calls(code, |text, counted, _| got.push((text, counted)));
    let want = [("One", false), ("Two \"{a}\" goes on", false), ("{n} files", true)];
    assert_eq!(got, want.map(|(t, c)| (t.to_owned(), c)));
}

/// Not a test: writes down every text for whoever translates, with the place it's used and its hint.
/// `SHIMATSU_TEXTS` says where to.
#[test]
#[ignore]
fn write_down_every_text() {
    let Some(to) = std::env::var_os("SHIMATSU_TEXTS") else { return };
    let all: String = used().iter().map(|(k, u)| format!("{}\t{}\t{k:?}\n", if u.counted { "counted" } else { "one" }, u.at)).collect();
    std::fs::write(to, all).unwrap();
}
