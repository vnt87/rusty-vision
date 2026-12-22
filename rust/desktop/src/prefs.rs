//! Choices that only this app keeps, in `preferences.json` beside its data.

use std::{
    collections::BTreeMap,
    fs, io,
    path::{Path, PathBuf},
    sync::Mutex,
};

#[derive(Default)]
struct Store {
    file: PathBuf,
    values: BTreeMap<String, String>,
}

static STORE: Mutex<Option<Store>> = Mutex::new(None);

/// Reads the choices kept in `folder`. A missing or broken file means none.
pub fn load(folder: &Path) {
    let file = folder.join("preferences.json");
    let values = fs::read(&file)
        .ok()
        .and_then(|bytes| serde_json::from_slice(&bytes).ok())
        .unwrap_or_default();
    if let Ok(mut store) = STORE.lock() {
        *store = Some(Store { file, values });
    }
}

/// The choice made for `key`, or `otherwise`.
pub fn get(key: &str, otherwise: &str) -> String {
    STORE
        .lock()
        .ok()
        .and_then(|store| store.as_ref()?.values.get(key).cloned())
        .unwrap_or_else(|| otherwise.to_owned())
}

pub fn set(key: &str, value: &str) -> io::Result<()> {
    let mut store = STORE
        .lock()
        .map_err(|_| io::Error::other("lock poisoned"))?;
    let store = store.get_or_insert_with(Store::default);
    store.values.insert(key.to_owned(), value.to_owned());
    if let Some(folder) = store.file.parent() {
        fs::create_dir_all(folder)?;
    }
    fs::write(&store.file, serde_json::to_vec_pretty(&store.values)?)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_choice_is_kept_across_loads() -> io::Result<()> {
        let folder = std::env::temp_dir().join(format!("rustyvision-prefs-{}", std::process::id()));
        load(&folder);
        assert_eq!(get("follow-up", "steer"), "steer");
        set("follow-up", "queue")?;
        load(&folder);
        assert_eq!(get("follow-up", "steer"), "queue");
        fs::remove_dir_all(folder)
    }
}
