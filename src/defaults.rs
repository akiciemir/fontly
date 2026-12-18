//! defaults.json: what each target had before Fontly, what Fontly last wrote, and value-level undo.

use std::collections::BTreeMap;
use std::fs;
use std::path::PathBuf;

use serde::{Deserialize, Serialize};

use crate::paths::Paths;
use crate::store;
use crate::targets::{self, Kind, Target, vscode};

pub const KEEP_BACKUPS: usize = 10;

#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
pub struct Record {
    /// `None` means the setting did not exist before Fontly.
    pub original: Option<String>,
    /// A non-string value (`null`, a number) that was there before, kept as raw JSON text.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub original_raw: Option<String>,
    pub last_written: String,
    pub date: u64,
}

#[derive(Serialize, Deserialize, Clone, Debug, Default, PartialEq)]
#[serde(default)]
pub struct Defaults {
    pub targets: BTreeMap<String, Record>,
    /// Files Fontly copied into `C:\Windows\Fonts`.
    pub system_files: Vec<PathBuf>,
}

#[derive(Debug, PartialEq)]
pub enum Undo {
    Done,
    /// The value was changed outside Fontly since it last wrote it.
    Changed {
        current: Option<String>,
    },
}

fn save(paths: &Paths, d: &Defaults) -> Result<(), String> {
    store::save_json(&paths.defaults, d).map_err(|e| format!("{}: {e}", paths.defaults.display()))
}

pub fn apply(paths: &Paths, t: &Target, family: &str) -> Result<(), String> {
    let mut d: Defaults = store::load_json(&paths.defaults)?;
    backup(paths, t)?;
    let current = targets::read(t)?;
    let raw = targets::read_raw(t)?;
    let value = match t.kind {
        Kind::VsCode | Kind::VsCodeTerminal => {
            vscode::prepend(current.as_deref().unwrap_or_default(), family)
        }
        _ => family.to_string(),
    };
    targets::write(t, &value)?;
    let rec = d.targets.entry(t.id.clone()).or_insert(Record {
        original: current,
        original_raw: raw,
        last_written: String::new(),
        date: 0,
    });
    rec.last_written = value;
    rec.date = store::now();
    save(paths, &d)
}

/// Puts back only the font value Fontly replaced; the rest of the file stays as it is.
pub fn undo(paths: &Paths, t: &Target, force: bool) -> Result<Undo, String> {
    let mut d: Defaults = store::load_json(&paths.defaults)?;
    let rec = d
        .targets
        .get(&t.id)
        .ok_or_else(|| format!("Fontly has not changed {}", t.label))?;
    let current = targets::read(t)?;
    if current.as_deref() != Some(rec.last_written.as_str()) && !force {
        return Ok(Undo::Changed { current });
    }
    backup(paths, t)?;
    match (&rec.original, &rec.original_raw) {
        (Some(v), _) => targets::write(t, v)?,
        (None, Some(raw)) => targets::write_raw(t, raw)?,
        (None, None) => targets::clear(t)?,
    }
    d.targets.remove(&t.id);
    save(paths, &d)?;
    Ok(Undo::Done)
}

fn stamp(secs: u64) -> String {
    let d: String = store::format_date(secs)
        .chars()
        .filter(char::is_ascii_digit)
        .collect();
    format!("{}-{}{:02}", &d[..8], &d[8..], secs % 60)
}

/// Emergency copy of the whole file before each write; the newest `KEEP_BACKUPS` per target stay.
pub fn backup(paths: &Paths, t: &Target) -> Result<(), String> {
    if !t.file.exists() {
        return Ok(());
    }
    let id = t.id.replace(':', "_");
    let stamp = stamp(store::now());
    let mut n = 0;
    let dir = loop {
        let dir = paths.backups.join(format!("{stamp}-{n:03}-{id}"));
        if !dir.exists() {
            break dir;
        }
        n += 1;
    };
    fs::create_dir_all(&dir).map_err(|e| e.to_string())?;
    let name = t.file.file_name().ok_or("bad target file")?;
    fs::copy(&t.file, dir.join(name))
        .map_err(|e| format!("backup of {}: {e}", t.file.display()))?;

    let mut mine: Vec<PathBuf> = fs::read_dir(&paths.backups)
        .map_err(|e| e.to_string())?
        .flatten()
        .map(|e| e.path())
        .filter(|p| {
            p.file_name()
                .and_then(|n| n.to_str())
                .and_then(|n| n.splitn(4, '-').nth(3))
                .is_some_and(|i| i == id)
        })
        .collect();
    mine.sort();
    let extra = mine.len().saturating_sub(KEEP_BACKUPS);
    for old in &mine[..extra] {
        let _ = fs::remove_dir_all(old);
    }
    Ok(())
}

/// Targets whose current Fontly value names this family (a whole entry of the font list, not a substring).
pub fn uses_family(d: &Defaults, family: &str) -> Vec<String> {
    d.targets
        .iter()
        .filter(|(_, r)| {
            r.last_written
                .split(',')
                .map(|n| n.trim().trim_matches(['\'', '"']).trim())
                .any(|n| n.eq_ignore_ascii_case(family))
        })
        .map(|(id, _)| id.clone())
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    use crate::targets;
    use std::fs;

    const SETTINGS: &str = "{\n    // mine\n    \"editor.fontSize\": 14,\n    \"editor.fontFamily\": \"Consolas, monospace\",\n    \"files.autoSave\": \"off\"\n}\n";

    fn setup(text: Option<&str>) -> (tempfile::TempDir, Paths, Target) {
        let tmp = tempfile::tempdir().unwrap();
        let paths = Paths::new(tmp.path().join(".fontly"));
        let file = tmp.path().join("settings.json");
        if let Some(t) = text {
            fs::write(&file, t).unwrap();
        }
        let t = Target {
            id: "vscode".into(),
            label: "VS Code".into(),
            file,
            kind: Kind::VsCode,
        };
        (tmp, paths, t)
    }

    #[test]
    fn undo_restores_original_value() {
        let (_tmp, paths, t) = setup(Some(SETTINGS));
        apply(&paths, &t, "JetBrains Mono").unwrap();
        assert_eq!(
            targets::read(&t).unwrap().as_deref(),
            Some("'JetBrains Mono', Consolas, monospace")
        );
        apply(&paths, &t, "Fira Code").unwrap();
        let d: Defaults = store::load_json(&paths.defaults).unwrap();
        assert_eq!(
            d.targets["vscode"].original.as_deref(),
            Some("Consolas, monospace")
        );
        assert_eq!(undo(&paths, &t, false).unwrap(), Undo::Done);
        assert_eq!(fs::read_to_string(&t.file).unwrap(), SETTINGS);
        let d: Defaults = store::load_json(&paths.defaults).unwrap();
        assert!(d.targets.is_empty());
    }

    #[test]
    fn undo_removes_key_that_was_absent() {
        let text = "{\n    \"editor.fontSize\": 14\n}\n";
        let (_tmp, paths, t) = setup(Some(text));
        apply(&paths, &t, "JetBrains Mono").unwrap();
        undo(&paths, &t, false).unwrap();
        assert_eq!(fs::read_to_string(&t.file).unwrap(), text);
    }

    #[test]
    fn undo_detects_manual_change() {
        let (_tmp, paths, t) = setup(Some(SETTINGS));
        apply(&paths, &t, "JetBrains Mono").unwrap();
        targets::write(&t, "Hack").unwrap();
        let changed = fs::read_to_string(&t.file).unwrap();
        assert_eq!(
            undo(&paths, &t, false).unwrap(),
            Undo::Changed {
                current: Some("Hack".into())
            }
        );
        assert_eq!(fs::read_to_string(&t.file).unwrap(), changed);
        assert_eq!(undo(&paths, &t, true).unwrap(), Undo::Done);
        assert_eq!(fs::read_to_string(&t.file).unwrap(), SETTINGS);
    }

    #[test]
    fn undo_without_record_is_error() {
        let (_tmp, paths, t) = setup(Some(SETTINGS));
        assert!(undo(&paths, &t, false).is_err());
    }

    #[test]
    fn backup_keeps_last_ten() {
        let (_tmp, paths, t) = setup(Some(SETTINGS));
        for _ in 0..12 {
            apply(&paths, &t, "JetBrains Mono").unwrap();
        }
        let dirs: Vec<_> = fs::read_dir(&paths.backups).unwrap().collect();
        assert_eq!(dirs.len(), KEEP_BACKUPS);
        let first = fs::read_dir(&paths.backups)
            .unwrap()
            .next()
            .unwrap()
            .unwrap()
            .path();
        assert!(first.join("settings.json").exists());
    }

    #[test]
    fn apply_to_missing_file_creates_it() {
        let (_tmp, paths, t) = setup(None);
        apply(&paths, &t, "JetBrains Mono").unwrap();
        assert_eq!(
            targets::read(&t).unwrap().as_deref(),
            Some("'JetBrains Mono'")
        );
        undo(&paths, &t, false).unwrap();
        assert_eq!(targets::read(&t).unwrap(), None);
    }

    #[test]
    fn uses_family_finds_target() {
        let mut d = Defaults::default();
        d.targets.insert(
            "vscode".into(),
            Record {
                original: None,
                original_raw: None,
                last_written: "'JetBrains Mono', Consolas".into(),
                date: 0,
            },
        );
        d.targets.insert(
            "terminal".into(),
            Record {
                original: None,
                original_raw: None,
                last_written: "JetBrainsMono Nerd Font Mono".into(),
                date: 0,
            },
        );
        assert_eq!(uses_family(&d, "jetbrains mono"), ["vscode"]);
        assert_eq!(
            uses_family(&d, "JetBrainsMono Nerd Font Mono"),
            ["terminal"]
        );
        assert!(uses_family(&d, "JetBrainsMono Nerd Font").is_empty());
        assert!(uses_family(&d, "Fira Code").is_empty());
    }

    #[test]
    fn undo_restores_non_string_value() {
        for raw in ["null", "14"] {
            let text =
                format!("{{\n    \"editor.fontFamily\": {raw},\n    \"editor.fontSize\": 14\n}}\n");
            let (_tmp, paths, t) = setup(Some(&text));
            apply(&paths, &t, "JetBrains Mono").unwrap();
            assert_eq!(
                targets::read(&t).unwrap().as_deref(),
                Some("'JetBrains Mono'")
            );
            assert_eq!(undo(&paths, &t, false).unwrap(), Undo::Done);
            assert_eq!(fs::read_to_string(&t.file).unwrap(), text, "{raw}");
        }
    }
}
