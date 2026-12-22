//! The interface in English and Vietnamese. Strings are written in English in
//! the code and looked up in `lang.txt`.

use std::{
    collections::HashMap,
    fmt::Display,
    fs,
    path::Path,
    sync::{
        OnceLock,
        atomic::{AtomicBool, Ordering},
    },
};

const TABLE: &str = include_str!("../lang.txt");

/// What can be chosen in Settings: the stored code and the name shown.
pub const CHOICES: [(&str, &str); 3] = [
    ("system", "System"),
    ("vi", "Tiếng Việt"),
    ("en", "English"),
];

static VIETNAMESE: AtomicBool = AtomicBool::new(false);

fn table() -> &'static HashMap<&'static str, &'static str> {
    static PARSED: OnceLock<HashMap<&str, &str>> = OnceLock::new();
    PARSED.get_or_init(|| {
        TABLE
            .lines()
            .filter_map(|line| line.split_once('|'))
            .collect()
    })
}

fn is_vietnamese(code: &str) -> bool {
    code.split(['-', '_']).next() == Some("vi")
}

/// Switches to a choice from [`CHOICES`].
pub fn choose(choice: &str) {
    let code = if choice == "system" {
        sys_locale::get_locale().unwrap_or_default()
    } else {
        choice.to_owned()
    };
    VIETNAMESE.store(is_vietnamese(&code), Ordering::Relaxed);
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

/// The language tag to ask the server for.
pub fn locale() -> &'static str {
    if VIETNAMESE.load(Ordering::Relaxed) {
        "vi-VN"
    } else {
        "en-US"
    }
}

/// The translation of `english`, if there is one and it is wanted.
pub fn find(english: &str) -> Option<&'static str> {
    if !VIETNAMESE.load(Ordering::Relaxed) {
        return None;
    }
    table().get(english).copied()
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
            assert_eq!(columns.len(), 2, "{line}");
            assert!(!columns[1].is_empty(), "{line}");
            let holes = columns[0].matches("{}").count();
            assert_eq!(columns[1].matches("{}").count(), holes, "{line}");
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
    fn choices_pick_a_language_and_holes_fill_in_order() {
        assert!(is_vietnamese("vi-VN"));
        assert!(is_vietnamese("vi_VN"));
        assert!(!is_vietnamese("de-DE"));
        assert_eq!(fill("{} of {}", &[&1, &"two"]), "1 of two");
    }
}
