//! A shared local library, independent of encrypted account state.
//! Files are small, flat, user-transferable JSON documents.
use super::{Theme, MAX_BYTES};
use crate::{
    http::{Error, Result, STORAGE},
    store,
};
use std::{fs, path::Path};

pub const MAX_THEMES: usize = 32;
const CHANGED: Error = Error("File changed. Refresh Custom themes.");
pub const NAME_TAKEN: Error = Error("That name is taken. Choose another.");

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Entry {
    pub file: String,
    pub theme: Theme,
}

#[derive(Default, Debug)]
pub struct Library {
    pub entries: Vec<Entry>,
    pub skipped: usize,
}
pub enum Request {
    Scan,
    Save(Theme, Option<Entry>),
    Delete(Entry),
}
pub struct Update {
    pub library: Library,
    pub change: Change,
}
pub enum Change {
    Scanned,
    Saved(Theme),
    Deleted(Theme),
}

impl Change {
    /// Apply the same selection to the worker and UI. Only the active
    /// account follows a file edit. Other accounts keep their own colors.
    pub fn select(&self, active: &mut Option<Theme>) -> bool {
        match self {
            Self::Saved(t) => *active = Some(t.clone()),
            Self::Deleted(t) if active.as_ref() == Some(t) => *active = None,
            _ => return false,
        }
        true
    }
}

fn filename(name: &str) -> bool {
    name.strip_prefix("violetsky.")
        .and_then(|s| s.strip_suffix(".theme"))
        .is_some_and(|slug| {
            (1..=32).contains(&slug.len())
                && slug
                    .bytes()
                    .all(|c| c.is_ascii_alphanumeric() || matches!(c, b'-' | b'_'))
        })
}

fn load(dir: &Path, file: &str) -> Result<Theme> {
    if !filename(file) {
        return Err(CHANGED);
    }
    let path = dir.join(file);
    if !fs::symlink_metadata(&path).is_ok_and(|m| m.is_file()) {
        return Err(CHANGED);
    }
    Theme::decode(&store::read(&path, MAX_BYTES)?.ok_or(CHANGED)?)
}

impl Library {
    pub fn scan(dir: &Path) -> Result<Self> {
        let mut library = Self::default();
        for file in fs::read_dir(dir).map_err(|_| STORAGE)? {
            let file = file.map_err(|_| STORAGE)?.file_name();
            let Some(name) = file.to_str() else { continue };
            if !name.starts_with("violetsky.") || !name.ends_with(".theme") {
                continue;
            }
            if library.entries.len() >= MAX_THEMES {
                library.skipped += 1;
                continue;
            }
            match load(dir, name) {
                Ok(theme) => library.entries.push(Entry {
                    file: name.into(),
                    theme,
                }),
                Err(_) => library.skipped += 1,
            }
        }
        library
            .entries
            .sort_by_cached_key(|e| (e.theme.name.to_lowercase(), e.file.clone()));
        Ok(library)
    }

    pub fn taken(&self, name: &str, original: Option<&Entry>) -> bool {
        let key = name.to_lowercase();
        self.entries
            .iter()
            .any(|e| Some(e) != original && e.theme.name.to_lowercase() == key)
    }

    pub fn run(dir: &Path, request: Request) -> Result<Update> {
        let mut library = Self::scan(dir)?;
        let change = match request {
            Request::Scan => Change::Scanned,
            Request::Save(theme, original) => {
                theme.validate()?;
                if library.taken(&theme.name, original.as_ref()) {
                    return Err(NAME_TAKEN);
                }
                let name = if let Some(entry) = original {
                    if load(dir, &entry.file)? != entry.theme {
                        return Err(CHANGED);
                    }
                    entry.file
                } else {
                    if library.entries.len() >= MAX_THEMES {
                        return Err(Error("Remove a theme before adding another."));
                    }
                    // Never derive a filesystem path from a display name.
                    let mut next = None;
                    for i in 1..=MAX_THEMES + 32 {
                        let name = format!("violetsky.local-{i}.theme");
                        if !dir.join(&name).try_exists().map_err(|_| STORAGE)? {
                            next = Some(name);
                            break;
                        }
                    }
                    next.ok_or(STORAGE)?
                };
                let data = serde_json::to_vec_pretty(&theme).map_err(|_| STORAGE)?;
                store::replace(&dir.join(&name), &data).map_err(|_| STORAGE)?;
                library = Self::scan(dir)?;
                if !library
                    .entries
                    .iter()
                    .any(|e| e.file == name && e.theme == theme)
                {
                    return Err(STORAGE);
                }
                Change::Saved(theme)
            }
            Request::Delete(entry) => {
                if load(dir, &entry.file)? != entry.theme {
                    return Err(CHANGED);
                }
                fs::remove_file(dir.join(&entry.file)).map_err(|_| STORAGE)?;
                library.entries.retain(|e| e.file != entry.file);
                Change::Deleted(entry.theme)
            }
        };
        Ok(Update { library, change })
    }
}
