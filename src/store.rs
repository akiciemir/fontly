//! JSON files in the data folder.

use std::fs;
use std::io;
use std::path::{Path, PathBuf};
use std::time::{SystemTime, UNIX_EPOCH};

use serde::de::DeserializeOwned;
use serde::{Deserialize, Serialize};

pub const PANGRAM: &str = "Pijamalı hasta yağız şoföre çabucak güvendi.";

#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
#[serde(default)]
pub struct Settings {
    pub preview_text: String,
    pub preview_size: f32,
    pub last_tab: String,
}

impl Default for Settings {
    fn default() -> Self {
        Self {
            preview_text: PANGRAM.to_string(),
            preview_size: 32.0,
            last_tab: "discover".to_string(),
        }
    }
}

#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
pub struct InstallRecord {
    pub family: String,
    pub files: Vec<PathBuf>,
    pub source: String,
    pub date: u64,
}

#[derive(Serialize, Deserialize, Clone, Debug, Default, PartialEq)]
#[serde(default)]
pub struct FontlyInstalls {
    pub fonts: Vec<InstallRecord>,
}

/// A missing file is the default value; a broken one is an error and is left untouched.
pub fn load_json<T: DeserializeOwned + Default>(path: &Path) -> Result<T, String> {
    match fs::read_to_string(path) {
        Ok(text) => serde_json::from_str(text.trim_start_matches('\u{feff}'))
            .map_err(|e| format!("{}: {e}", path.display())),
        Err(e) if e.kind() == io::ErrorKind::NotFound => Ok(T::default()),
        Err(e) => Err(format!("{}: {e}", path.display())),
    }
}

/// Writes next to the target and renames, so a crash never leaves half a file.
pub fn save_json<T: Serialize>(path: &Path, value: &T) -> io::Result<()> {
    let text = serde_json::to_string_pretty(value).map_err(io::Error::other)?;
    write_atomic(path, text.as_bytes())
}

/// Load, change and save under one process-wide lock, so two background jobs never lose each other's write.
pub fn update_json<T: Serialize + DeserializeOwned + Default>(
    path: &Path,
    f: impl FnOnce(&mut T),
) -> Result<(), String> {
    static LOCK: std::sync::Mutex<()> = std::sync::Mutex::new(());
    let _guard = LOCK.lock().unwrap_or_else(|e| e.into_inner());
    let mut value: T = load_json(path)?;
    f(&mut value);
    save_json(path, &value).map_err(|e| format!("{}: {e}", path.display()))
}

/// Writes next to the target and renames, so a crash never leaves half a file.
pub fn write_atomic(path: &Path, data: &[u8]) -> io::Result<()> {
    if let Some(dir) = path.parent() {
        fs::create_dir_all(dir)?;
    }
    let mut tmp = path.as_os_str().to_owned();
    tmp.push(".tmp");
    let tmp = PathBuf::from(tmp);
    fs::write(&tmp, data)?;
    fs::rename(&tmp, path).inspect_err(|_| {
        let _ = fs::remove_file(&tmp);
    })
}

pub fn now() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_secs())
        .unwrap_or(0)
}

/// `YYYY-MM-DD HH:MM` in UTC.
pub fn format_date(secs: u64) -> String {
    let days = (secs / 86_400) as i64;
    let rem = secs % 86_400;
    // Howard Hinnant's civil_from_days.
    let z = days + 719_468;
    let era = z.div_euclid(146_097);
    let doe = z - era * 146_097;
    let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let d = doy - (153 * mp + 2) / 5 + 1;
    let m = if mp < 10 { mp + 3 } else { mp - 9 };
    let y = yoe + era * 400 + i64::from(m <= 2);
    format!(
        "{y:04}-{m:02}-{d:02} {:02}:{:02}",
        rem / 3600,
        rem % 3600 / 60
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn missing_file_is_default() {
        let tmp = tempfile::tempdir().unwrap();
        let s: Settings = load_json(&tmp.path().join("none.json")).unwrap();
        assert_eq!(s, Settings::default());
        assert_eq!(
            s.preview_text,
            "Pijamalı hasta yağız şoföre çabucak güvendi."
        );
        assert_eq!(s.preview_size, 32.0);
    }

    #[test]
    fn broken_file_is_error_and_untouched() {
        let tmp = tempfile::tempdir().unwrap();
        let p = tmp.path().join("settings.json");
        fs::write(&p, "{").unwrap();
        assert!(load_json::<Settings>(&p).is_err());
        assert_eq!(fs::read_to_string(&p).unwrap(), "{");
    }

    #[test]
    fn roundtrip_with_bom() {
        let tmp = tempfile::tempdir().unwrap();
        let p = tmp.path().join("sub").join("settings.json");
        fs::create_dir_all(p.parent().unwrap()).unwrap();
        fs::write(&p, "\u{feff}{\"preview_size\": 20}").unwrap();
        let s: Settings = load_json(&p).unwrap();
        assert_eq!(s.preview_size, 20.0);
        assert_eq!(s.last_tab, "discover");

        let p2 = tmp.path().join("new").join("x.json");
        save_json(&p2, &s).unwrap();
        assert_eq!(load_json::<Settings>(&p2).unwrap(), s);
        assert!(!p2.with_extension("json.tmp").exists());
        assert_eq!(fs::read_dir(p2.parent().unwrap()).unwrap().count(), 1);
    }

    #[test]
    fn format_date_known_value() {
        assert_eq!(format_date(1_765_800_000), "2025-12-15 12:00");
        assert_eq!(format_date(0), "1970-01-01 00:00");
        assert_eq!(format_date(951_782_400), "2000-02-29 00:00");
    }
}
