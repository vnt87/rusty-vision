//! The interface in the original's four languages. Strings are written in
//! English in the code and looked up in `lang.txt`.

use std::{
    collections::HashMap,
    fmt::Display,
    fs,
    path::Path,
    sync::{
        OnceLock,
        atomic::{AtomicU8, Ordering},
    },
};

const TABLE: &str = include_str!("../lang.txt");

/// What can be chosen in Settings: the stored code and the name shown.
pub const CHOICES: [(&str, &str); 5] = [
    ("system", "System"),
    ("en", "English"),
    ("zh", "简体中文"),
    ("ja", "日本語"),
    ("ko", "한국어"),
];

/// 0 is English; 1 to 3 are the table's columns.
static CURRENT: AtomicU8 = AtomicU8::new(0);

fn table() -> &'static HashMap<&'static str, [&'static str; 3]> {
    static PARSED: OnceLock<HashMap<&str, [&str; 3]>> = OnceLock::new();
    PARSED.get_or_init(|| {
        TABLE
            .lines()
            .filter_map(|line| {
                let mut columns = line.split('|');
                let key = columns.next()?;
                Some((key, [columns.next()?, columns.next()?, columns.next()?]))
            })
            .collect()
    })
}

fn column(code: &str) -> u8 {
    match code.split(['-', '_']).next() {
        Some("zh") => 1,
        Some("ja") => 2,
        Some("ko") => 3,
        _ => 0,
    }
}

/// Switches to a choice from [`CHOICES`].
pub fn choose(choice: &str) {
    let code = if choice == "system" {
        sys_locale::get_locale().unwrap_or_default()
    } else {
        choice.to_owned()
    };
    CURRENT.store(column(&code), Ordering::Relaxed);
}

/// The stored choice, or `system`.
pub fn saved(folder: &Path) -> String {
    let stored = fs::read_to_string(folder.join("language")).unwrap_or_default();
    CHOICES
        .iter()
        .map(|choice| choice.0)
        .find(|code| *code == stored.trim())
        .unwrap_or("system")
        .to_owned()
}

pub fn save(folder: &Path, choice: &str) -> std::io::Result<()> {
    choose(choice);
    fs::create_dir_all(folder)?;
    fs::write(folder.join("language"), choice)
}

/// The translation of `english`, if there is one and it is wanted.
pub fn find(english: &str) -> Option<&'static str> {
    let current = usize::from(CURRENT.load(Ordering::Relaxed)).checked_sub(1)?;
    Some(table().get(english)?[current])
}

pub fn t(english: &'static str) -> &'static str {
    find(english).unwrap_or(english)
}

/// [`t`] for a sentence with `{}` holes, filled in order.
pub fn tf(english: &'static str, values: &[&dyn Display]) -> String {
    fill(t(english), values)
}

fn fill(pattern: &str, values: &[&dyn Display]) -> String {
    let mut parts = pattern.split("{}");
    let mut out = parts.next().unwrap_or_default().to_owned();
    let mut values = values.iter();
    for part in parts {
        if let Some(value) = values.next() {
            out.push_str(&value.to_string());
        }
        out.push_str(part);
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_row_is_complete_and_keeps_its_holes() {
        let rows: Vec<&str> = TABLE.lines().collect();
        assert_eq!(table().len(), rows.len(), "a key is repeated or short");
        for line in rows {
            let columns: Vec<&str> = line.split('|').collect();
            assert_eq!(columns.len(), 4, "{line}");
            let holes = columns[0].matches("{}").count();
            for text in &columns[1..] {
                assert!(!text.is_empty(), "{line}");
                assert_eq!(text.matches("{}").count(), holes, "{line}");
            }
        }
    }

    #[test]
    fn every_translated_string_in_the_code_is_in_the_table() {
        fn visit(folder: &Path, missing: &mut Vec<String>) {
            for entry in fs::read_dir(folder).unwrap() {
                let path = entry.unwrap().path();
                if path.is_dir() {
                    visit(&path, missing);
                    continue;
                }
                let source = fs::read_to_string(&path).unwrap();
                for call in ["t(\"", "tf(\""] {
                    for (at, _) in source.match_indices(call) {
                        // Not the end of a longer name, such as `format(`.
                        let before = source[..at].chars().next_back();
                        if before.is_some_and(|c| c.is_alphanumeric() || c == '_') {
                            continue;
                        }
                        let rest = &source[at + call.len()..];
                        let key = &rest[..rest.find('"').unwrap()];
                        if !key.contains('\\') && !table().contains_key(key) {
                            missing.push(key.to_owned());
                        }
                    }
                }
            }
        }
        let mut missing = Vec::new();
        visit(
            &Path::new(env!("CARGO_MANIFEST_DIR")).join("src/ui"),
            &mut missing,
        );
        assert!(missing.is_empty(), "{missing:#?}");
    }

    #[test]
    fn choices_pick_a_column_and_holes_fill_in_order() {
        assert_eq!(column("zh-CN"), 1);
        assert_eq!(column("ko_KR"), 3);
        assert_eq!(column("de-DE"), 0);
        assert_eq!(fill("{} of {}", &[&1, &"two"]), "1 of two");
    }
}
