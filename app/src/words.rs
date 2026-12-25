// SPDX-License-Identifier: GPL-3.0-only

//! What Shimatsu says, in the language of whoever reads it. The English text is the key; a missing translation
//! stays English. `lang/*.json` hold the rest, `words_list.rs` finds every key in the code and checks them.
//!
//! In a key, `{n}` is a place to fill, `<b>…</b>` is drawn bold, and what follows `||` is a hint for translators that
//! nobody sees. Until `speak` is called everything is English. Only what is drawn is translated: what is looked for,
//! removed, written down or sent to the helper never comes through here (see `words_said.rs`).

use std::collections::HashMap;
use std::fmt::{Display, Write};
use std::sync::OnceLock;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Lang {
    En,
    De,
    Es,
    Ru,
    Zh,
    Ja,
    Ko,
    /// Made up, for tests of the room: every text 40 % longer.
    #[cfg(test)]
    Long,
}

impl Lang {
    /// As Settings lists them.
    pub const ALL: [Self; 7] = [Self::En, Self::De, Self::Es, Self::Ru, Self::Zh, Self::Ja, Self::Ko];

    pub fn tag(self) -> &'static str {
        match self {
            Self::En => "en",
            Self::De => "de",
            Self::Es => "es",
            Self::Ru => "ru",
            Self::Zh => "zh",
            Self::Ja => "ja",
            Self::Ko => "ko",
            #[cfg(test)]
            Self::Long => "long",
        }
    }

    /// Its own name, the same in every language.
    pub fn name(self) -> &'static str {
        match self {
            Self::En => "English",
            Self::De => "Deutsch",
            Self::Es => "Español",
            Self::Ru => "Русский",
            Self::Zh => "中文",
            Self::Ja => "日本語",
            Self::Ko => "한국어",
            #[cfg(test)]
            Self::Long => "Long",
        }
    }

    /// `de`, `de-AT` or `zh_Hans_CN`. None if Shimatsu doesn't speak it.
    pub fn from_tag(tag: &str) -> Option<Self> {
        let first = tag.split(['-', '_', '.']).next().unwrap_or("");
        Self::ALL.into_iter().find(|l| l.tag().eq_ignore_ascii_case(first))
    }

    /// The language Windows itself is shown in.
    pub fn of_the_system() -> Self { Self::from_id(unsafe { windows_sys::Win32::Globalization::GetUserDefaultUILanguage() }) }

    fn from_id(id: u16) -> Self {
        // The lower ten bits are the language, the others where it's spoken.
        match id & 0x3ff {
            0x07 => Self::De,
            0x0a => Self::Es,
            0x19 => Self::Ru,
            0x04 => Self::Zh,
            0x11 => Self::Ja,
            0x12 => Self::Ko,
            _ => Self::En,
        }
    }

    /// The file with its texts, and of English the one with its two forms for counting.
    pub(crate) fn file(self) -> &'static str {
        match self {
            Self::En => include_str!("../lang/en.json"),
            Self::De => include_str!("../lang/de.json"),
            Self::Es => include_str!("../lang/es.json"),
            Self::Ru => include_str!("../lang/ru.json"),
            Self::Zh => include_str!("../lang/zh.json"),
            Self::Ja => include_str!("../lang/ja.json"),
            Self::Ko => include_str!("../lang/ko.json"),
            #[cfg(test)]
            Self::Long => "{}",
        }
    }

    /// How many forms a counted thing has, and which one belongs to `n`.
    #[cfg(test)]
    pub(crate) fn forms(self) -> usize {
        match self {
            Self::Ru => 3,
            Self::Zh | Self::Ja | Self::Ko => 1,
            _ => 2,
        }
    }

    fn form(self, n: u64) -> usize {
        match self {
            Self::Ru if n % 10 == 1 && n % 100 != 11 => 0,
            Self::Ru if (2..=4).contains(&(n % 10)) && !(12..=14).contains(&(n % 100)) => 1,
            Self::Ru => 2,
            Self::Zh | Self::Ja | Self::Ko => 0,
            _ => (n != 1) as usize,
        }
    }
}

#[cfg(not(test))]
mod now {
    use super::Lang;
    use std::sync::atomic::{AtomicU8, Ordering::Relaxed};

    static NOW: AtomicU8 = AtomicU8::new(0);

    pub fn set(l: Lang) {
        NOW.store(l as u8, Relaxed);
    }

    pub fn lang() -> Lang {
        let n = NOW.load(Relaxed);
        Lang::ALL.into_iter().find(|l| *l as u8 == n).unwrap_or(Lang::En)
    }

    pub fn of_the_system() -> Lang {
        Lang::of_the_system()
    }
}

/// The font of the window. Each of these comes with Windows, and has the letters the way that language writes them.
pub fn face() -> &'static str {
    match lang() {
        Lang::Zh => "Microsoft YaHei UI",
        Lang::Ja => "Yu Gothic UI",
        Lang::Ko => "Malgun Gothic",
        _ => "Segoe UI Variable Text",
    }
}

/// Tests run side by side, so each has its own. What this PC speaks is never asked.
#[cfg(test)]
mod now {
    use super::Lang;
    use std::cell::Cell;

    thread_local!(static NOW: Cell<Lang> = const { Cell::new(Lang::En) });

    pub fn set(l: Lang) {
        NOW.set(l);
    }

    pub fn lang() -> Lang {
        NOW.get()
    }

    pub fn of_the_system() -> Lang {
        Lang::En
    }
}

pub use now::{lang, set};

/// The language that was chosen, or else the one of the system.
pub fn speak(chosen: Option<Lang>) {
    set(chosen.unwrap_or_else(now::of_the_system));
}

pub(crate) enum Said {
    One(String),
    Counted(Vec<String>),
}

pub(crate) type Table = HashMap<String, Said>;

/// Each read once, when its language is first used, and then kept.
static TABLES: [OnceLock<Table>; Lang::ALL.len()] = [const { OnceLock::new() }; Lang::ALL.len()];

fn table(l: Lang) -> Option<&'static Table> {
    Some(TABLES.get(l as usize)?.get_or_init(|| parse(l.file())))
}

/// The files are JSON, but only this much of it: one object, with a text or a list of texts for each key.
pub(crate) fn parse(file: &str) -> Table {
    let mut rest = file;
    let mut next = move || -> Option<Result<String, char>> {
        rest = rest.trim_start();
        let mut signs = rest.char_indices();
        let first = signs.next()?.1;
        if first != '"' {
            rest = &rest[first.len_utf8()..];
            return Some(Err(first));
        }
        let mut text = String::new();
        while let Some((at, c)) = signs.next() {
            match c {
                '"' => {
                    rest = &rest[at + 1..];
                    return Some(Ok(text));
                }
                '\\' => text.push(match signs.next()?.1 {
                    'n' => '\n',
                    c => c,
                }),
                c => text.push(c),
            }
        }
        None
    };
    let (mut table, mut key, mut list) = (Table::new(), None::<String>, None::<Vec<String>>);
    while let Some(piece) = next() {
        match (piece, &mut list) {
            (Ok(text), Some(list)) => list.push(text),
            (Ok(text), None) => match key.take() {
                Some(key) => _ = table.insert(key, Said::One(text)),
                None => key = Some(text),
            },
            (Err('['), _) => list = Some(Vec::new()),
            (Err(']'), _) => {
                if let (Some(key), Some(forms)) = (key.take(), list.take()) {
                    table.insert(key, Said::Counted(forms));
                }
            }
            _ => {}
        }
    }
    table
}

/// What is shown of a key in English.
fn plain(key: &str) -> &str {
    key.split_once("||").map_or(key, |(text, _)| text)
}

/// Marks a text that is translated later, where it's shown. So the list of all of them has it.
pub const fn key(text: &'static str) -> &'static str {
    text
}

pub fn tr(key: &'static str) -> &'static str {
    let l = lang();
    #[cfg(test)]
    if l == Lang::Long {
        return long(plain(key));
    }
    if l == Lang::En {
        return plain(key);
    }
    match table(l).and_then(|t| t.get(key)) {
        Some(Said::One(text)) => text,
        _ => plain(key),
    }
}

/// The same for a counted text.
pub const fn counted(text: &'static str) -> &'static str {
    text
}

/// The English forms of a counted text, for one and for more.
pub fn english_forms(key: &'static str) -> Option<&'static [String]> {
    match table(Lang::En)?.get(key)? { Said::Counted(f) => Some(f), Said::One(_) => None }
}

/// `fill("Rename {name}", &[("name", &name)])`
pub fn fill(key: &'static str, with: &[(&str, &dyn Display)]) -> String {
    put(tr(key), with)
}

/// `count("{n} files", 3, &[])`: `{n}` is the number, written as the language does, and the form fits it.
pub fn count(key: &'static str, n: u64, with: &[(&str, &dyn Display)]) -> String {
    let l = lang();
    let from = |l: Lang| match table(l)?.get(key)? {
        Said::Counted(forms) => forms.get(l.form(n)).or(forms.last()).map(String::as_str),
        Said::One(text) => Some(text.as_str()),
    };
    let english = || from(Lang::En).unwrap_or_else(|| plain(key));
    #[cfg(test)]
    let from = |l| if l == Lang::Long { Some(long(english())) } else { from(l) };
    let text = from(l).unwrap_or_else(english);
    let n = number(n);
    let mut all = with.to_vec();
    all.push(("n", &n));
    put(text, &all)
}

/// Fills the places of a text. What is put in is never looked at again, a file may be called `{n}`.
fn put(text: &str, with: &[(&str, &dyn Display)]) -> String {
    let mut out = String::with_capacity(text.len() + 32);
    let mut rest = text;
    while let Some(at) = rest.find('{') {
        out.push_str(&rest[..at]);
        rest = &rest[at..];
        let place = rest.find('}').and_then(|end| Some((end, with.iter().find(|w| w.0 == &rest[1..end])?)));
        match place {
            Some((end, w)) => {
                let _ = write!(out, "{}", w.1);
                rest = &rest[end + 1..];
            }
            None => {
                out.push('{');
                rest = &rest[1..];
            }
        }
    }
    out.push_str(rest);
    out
}

/// `12,345`, `12.345` or `12 345`.
pub fn number(n: u64) -> String {
    let between = match lang() {
        Lang::De | Lang::Es => '.',
        // One that never breaks a line.
        Lang::Ru => '\u{a0}',
        _ => ',',
    };
    let digits = n.to_string();
    let mut out = String::with_capacity(digits.len() + digits.len() / 3);
    for (i, c) in digits.chars().enumerate() {
        if i > 0 && (digits.len() - i).is_multiple_of(3) {
            out.push(between);
        }
        out.push(c);
    }
    out
}

/// `1.5` or `1,5`, with this many digits behind it.
pub fn decimal(n: f64, digits: usize) -> String {
    let text = format!("{n:.digits$}");
    if matches!(lang(), Lang::De | Lang::Es | Lang::Ru) { text.replace('.', ",") } else { text }
}

/// `2026-12-06 14:05` as the language writes it. Anything else stays as it is.
pub fn moment(iso: &str) -> String {
    let cut = |from: usize, to: usize| iso.get(from..to).filter(|p| p.bytes().all(|b| b.is_ascii_digit()));
    let (Some(y), Some(m), Some(d), Some(rest)) = (cut(0, 4), cut(5, 7), cut(8, 10), iso.get(10..)) else {
        return iso.to_owned();
    };
    match lang() {
        Lang::De | Lang::Ru => format!("{d}.{m}.{y}{rest}"),
        Lang::Es => format!("{d}/{m}/{y}{rest}"),
        Lang::Zh | Lang::Ja => format!("{y}/{m}/{d}{rest}"),
        _ => iso.to_owned(),
    }
}

/// The months as they stand in a date.
const MONTHS: [[&str; 12]; 4] = [
    ["January", "February", "March", "April", "May", "June", "July", "August", "September", "October", "November", "December"],
    ["Januar", "Februar", "März", "April", "Mai", "Juni", "Juli", "August", "September", "Oktober", "November", "Dezember"],
    ["enero", "febrero", "marzo", "abril", "mayo", "junio", "julio", "agosto", "septiembre", "octubre", "noviembre", "diciembre"],
    ["января", "февраля", "марта", "апреля", "мая", "июня", "июля", "августа", "сентября", "октября", "ноября", "декабря"],
];

/// "3 December 2026". The month is 1 to 12.
pub fn day_long((y, m, d): (u16, u16, u16)) -> String {
    let month = |l: usize| MONTHS[l][m as usize - 1];
    match lang() {
        Lang::De => format!("{d}. {} {y}", month(1)),
        Lang::Es => format!("{d} de {} de {y}", month(2)),
        Lang::Ru => format!("{d} {} {y} г.", month(3)),
        Lang::Zh | Lang::Ja => format!("{y}年{m}月{d}日"),
        Lang::Ko => format!("{y}년 {m}월 {d}일"),
        _ => format!("{d} {} {y}", month(0)),
    }
}
/// "3 Dec 2026", for a narrow column.
pub fn day_short((y, m, d): (u16, u16, u16)) -> String {
    if matches!(lang(), Lang::En) { return format!("{d} {} {y}", &MONTHS[0][m as usize - 1][..3]); }
    moment(&format!("{y:04}-{m:02}-{d:02}"))
}
/// The day that `day_long` says in English.
pub fn day_of(english: &str) -> Option<(u16, u16, u16)> {
    let mut p = english.split(' ');
    let (d, m, y) = (p.next()?, p.next()?, p.next()?);
    let m = MONTHS[0].iter().position(|x| *x == m)? as u16 + 1;
    if p.next().is_some() { return None; }
    Some((y.parse().ok()?, m, d.parse().ok()?))
}

/// Bytes, kilobytes and so on, as the language writes them.
pub fn unit(u: &str) -> &str {
    match (lang(), u) {
        (Lang::Ru, "B") => "Б",
        (Lang::Ru, "KB") => "КБ",
        (Lang::Ru, "MB") => "МБ",
        (Lang::Ru, "GB") => "ГБ",
        _ => u,
    }
}

/// Whole sentences, one after the other. Those left empty don't count.
pub fn sentences(all: &[&str]) -> String {
    let all: Vec<_> = all.iter().copied().filter(|s| !s.is_empty()).collect();
    all.join(if matches!(lang(), Lang::Zh | Lang::Ja) { "" } else { " " })
}

#[cfg(test)]
pub fn longer(text: &str) -> String { long(Box::leak(text.to_string().into_boxed_str())).into() }

/// Made up: 40 % longer, with the places as they are.
#[cfg(test)]
fn long(text: &'static str) -> &'static str {
    use std::sync::{Mutex, PoisonError};
    static MADE: Mutex<Option<HashMap<&'static str, &'static str>>> = Mutex::new(None);
    let mut made = MADE.lock().unwrap_or_else(PoisonError::into_inner);
    made.get_or_insert_default().entry(text).or_insert_with(|| {
        let more = (text.chars().count() * 2).div_ceil(5);
        // In words of a usual length, and before the last sign, so it still ends like a sentence.
        let tail: String = "xxxxxx ".chars().cycle().take(more).collect();
        let cut = text.trim_end_matches(['.', '?', ':', '!']).len();
        Box::leak(format!("{}{}{}", &text[..cut], tail.trim_end(), &text[cut..]).into_boxed_str())
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn languages_are_found() {
        for (tag, l) in [
            ("de-AT", Some(Lang::De)),
            ("zh-TW", Some(Lang::Zh)),
            ("zh_Hans_CN", Some(Lang::Zh)),
            ("KO", Some(Lang::Ko)),
            ("en-GB", Some(Lang::En)),
            ("pt-BR", None),
            ("", None),
            ("deu", None),
        ] {
            assert_eq!(Lang::from_tag(tag), l, "{tag}");
        }
        // As Windows numbers them: en-US, de-AT, es-MX, ru, zh-CN, zh-TW, ja, ko, pt-BR, fr.
        for (id, l) in [
            (0x0409, Lang::En),
            (0x0c07, Lang::De),
            (0x080a, Lang::Es),
            (0x0419, Lang::Ru),
            (0x0804, Lang::Zh),
            (0x0404, Lang::Zh),
            (0x0411, Lang::Ja),
            (0x0412, Lang::Ko),
            (0x0416, Lang::En),
            (0x040c, Lang::En),
        ] {
            assert_eq!(Lang::from_id(id), l, "{id:x}");
        }
        Lang::of_the_system();
    }

    #[test]
    fn russian_counts_by_the_last_digits() {
        let forms: Vec<_> = [1, 21, 101, 2, 4, 22, 0, 5, 11, 12, 14, 111, 112].map(|n| Lang::Ru.form(n)).into();
        assert_eq!(forms, [0, 0, 0, 1, 1, 1, 2, 2, 2, 2, 2, 2, 2]);
        assert_eq!([0, 1, 2].map(|n| Lang::De.form(n)), [1, 0, 1]);
        assert_eq!([0, 1, 2].map(|n| Lang::Ja.form(n)), [0, 0, 0]);
    }

    #[test]
    fn places_are_filled_once() {
        assert_eq!(put("{a} of {b}, {c}", &[("a", &"{b}"), ("b", &2)]), "{b} of 2, {c}");
        assert_eq!(put("100 { {}", &[]), "100 { {}");
        assert_eq!(put(plain("Open||button"), &[]), "Open");
    }

    #[test]
    fn numbers_and_dates_look_like_the_language() {
        let all = |l| {
            set(l);
            [number(1_234_567), number(999), decimal(1.25, 1), moment("2026-12-06 14:05"), moment("")]
        };
        assert_eq!(all(Lang::En), ["1,234,567", "999", "1.2", "2026-12-06 14:05", ""]);
        assert_eq!(all(Lang::De), ["1.234.567", "999", "1,2", "06.12.2026 14:05", ""]);
        assert_eq!(all(Lang::Es)[3], "06/12/2026 14:05");
        assert_eq!(all(Lang::Ru)[0], "1\u{a0}234\u{a0}567");
        assert_eq!(all(Lang::Ja), ["1,234,567", "999", "1.2", "2026/12/06 14:05", ""]);
        assert_eq!((day_long((2026, 12, 3)), day_short((2026, 12, 3))), ("2026年12月3日".into(), "2026/12/03".into()));
        set(Lang::En);
        assert_eq!((day_long((2026, 12, 3)), day_short((2026, 12, 3))), ("3 December 2026".into(), "3 Dec 2026".into()));
        assert_eq!((day_of("3 December 2026"), day_of("a day"), day_of("3 December 2026 x")), (Some((2026, 12, 3)), None, None));
        set(Lang::Ru);
        assert_eq!((day_long((2026, 12, 3)), unit("MB")), ("3 декабря 2026 г.".into(), "МБ"));
    }

    #[test]
    fn files_are_read() {
        let t = parse("{\n  \"a \\\"b\\\"\\n\": \"c, [d]: {n}\",\n  \"e\": [\"f\", \"g\"]\n}\n");
        assert!(t.len() == 2 && matches!(&t["a \"b\"\n"], Said::One(s) if s == "c, [d]: {n}"));
        assert!(matches!(&t["e"], Said::Counted(f) if f == &["f", "g"]));
        // A damaged one gives what it still has.
        assert!(parse("").is_empty() && parse("{\"a\": \"b\", \"c").len() == 1);
    }

    #[test]
    fn a_long_language_for_tests() {
        set(Lang::Long);
        let text = put(long("Rename {name}."), &[("name", &"a")]);
        assert!(text.starts_with("Rename a") && text.ends_with("x.") && text.len() > 13, "{text}");
    }
}
