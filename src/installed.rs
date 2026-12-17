//! Fonts already on this PC, read from the registry and cached by path and modified time.

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};

use crate::fontfile::{self, Face};
use crate::reg::{Reg, SYSTEM_FONTS, USER_FONTS};
use crate::store::{self, InstallRecord};

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum Scope {
    System,
    User,
    Fontly,
}

#[derive(Clone, Debug)]
pub struct Family {
    pub name: String,
    pub scope: Scope,
    pub faces: Vec<(PathBuf, Face)>,
}

#[derive(Serialize, Deserialize, Default)]
struct CacheEntry {
    mtime: u64,
    faces: Vec<Face>,
}

/// Relative registry values live in `<windir>\Fonts`.
pub fn resolve(value: &str, windir: &Path) -> PathBuf {
    let p = Path::new(value);
    if p.is_absolute() {
        p.to_path_buf()
    } else {
        windir.join("Fonts").join(value)
    }
}

pub fn windir() -> PathBuf {
    std::env::var_os("WINDIR").map_or_else(|| PathBuf::from(r"C:\Windows"), PathBuf::from)
}

fn mtime(path: &Path) -> Option<u64> {
    let t = std::fs::metadata(path).ok()?.modified().ok()?;
    Some(t.duration_since(std::time::UNIX_EPOCH).ok()?.as_nanos() as u64)
}

pub fn scan(reg: &dyn Reg, windir: &Path, cache: &Path, fontly: &[InstallRecord]) -> Vec<Family> {
    let old: BTreeMap<String, CacheEntry> = store::load_json(cache).unwrap_or_default();
    let mut new = BTreeMap::new();
    let mut fams: BTreeMap<String, Family> = BTreeMap::new();
    for (key, scope) in [(SYSTEM_FONTS, Scope::System), (USER_FONTS, Scope::User)] {
        for (_, value) in reg.values(key) {
            let path = resolve(&value, windir);
            let id = path.to_string_lossy().to_lowercase();
            if new.contains_key(&id) {
                continue;
            }
            let Some(mtime) = mtime(&path) else { continue };
            let faces = match old.get(&id) {
                Some(e) if e.mtime == mtime => e.faces.clone(),
                _ => match std::fs::read(&path)
                    .ok()
                    .and_then(|d| fontfile::read_faces(&d).ok())
                {
                    Some(f) => f,
                    None => continue,
                },
            };
            let scope = if fontly.iter().any(|r| r.files.iter().any(|f| f == &path)) {
                Scope::Fontly
            } else {
                scope
            };
            for face in &faces {
                let fam = fams.entry(face.family.clone()).or_insert_with(|| Family {
                    name: face.family.clone(),
                    scope,
                    faces: Vec::new(),
                });
                fam.scope = fam.scope.max(scope);
                fam.faces.push((path.clone(), face.clone()));
            }
            new.insert(id, CacheEntry { mtime, faces });
        }
    }
    let _ = store::save_json(cache, &new);
    fams.into_values().collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::reg::MemReg;
    use std::fs;
    use std::time::SystemTime;

    const SAMPLE: &[u8] = include_bytes!("../tests/fixtures/sample.ttf");

    #[test]
    fn relative_value_resolves_to_windir() {
        let w = Path::new(r"C:\Windows");
        assert_eq!(
            resolve("arial.ttf", w),
            PathBuf::from(r"C:\Windows\Fonts\arial.ttf")
        );
        assert_eq!(resolve(r"D:\x\a.ttf", w), PathBuf::from(r"D:\x\a.ttf"));
    }

    fn setup() -> (tempfile::TempDir, PathBuf, MemReg) {
        let tmp = tempfile::tempdir().unwrap();
        let windir = tmp.path().join("win");
        fs::create_dir_all(windir.join("Fonts")).unwrap();
        fs::write(windir.join("Fonts").join("sys.ttf"), SAMPLE).unwrap();
        let user = tmp.path().join("user.ttf");
        fs::write(&user, SAMPLE).unwrap();
        let mut reg = MemReg::default();
        reg.set(SYSTEM_FONTS, "Sys (TrueType)", "sys.ttf").unwrap();
        reg.set(USER_FONTS, "User (TrueType)", user.to_str().unwrap())
            .unwrap();
        (tmp, windir, reg)
    }

    #[test]
    fn scan_groups_and_tags_scope() {
        let (tmp, windir, reg) = setup();
        let cache = tmp.path().join("installed.json");
        let fams = scan(&reg, &windir, &cache, &[]);
        assert_eq!(fams.len(), 1);
        assert_eq!(fams[0].name, "JetBrains Mono");
        assert_eq!(fams[0].scope, Scope::User);
        assert_eq!(fams[0].faces.len(), 2);

        let rec = InstallRecord {
            family: "JetBrains Mono".into(),
            files: vec![tmp.path().join("user.ttf")],
            source: "google".into(),
            date: 0,
        };
        let fams = scan(&reg, &windir, &cache, &[rec]);
        assert_eq!(fams[0].scope, Scope::Fontly);
    }

    #[test]
    fn cache_skips_unchanged_file() {
        let (tmp, windir, reg) = setup();
        let cache = tmp.path().join("installed.json");
        scan(&reg, &windir, &cache, &[]);
        let user = tmp.path().join("user.ttf");
        let mtime = fs::metadata(&user).unwrap().modified().unwrap();
        fs::write(&user, b"garbage").unwrap();
        fs::File::options()
            .write(true)
            .open(&user)
            .unwrap()
            .set_modified(mtime)
            .unwrap();
        let fams = scan(&reg, &windir, &cache, &[]);
        assert_eq!(fams[0].faces.len(), 2);

        fs::File::options()
            .write(true)
            .open(&user)
            .unwrap()
            .set_modified(SystemTime::now())
            .unwrap();
        let fams = scan(&reg, &windir, &cache, &[]);
        assert_eq!(fams[0].faces.len(), 1);
    }

    #[test]
    fn unreadable_file_skipped() {
        let (tmp, windir, mut reg) = setup();
        reg.set(SYSTEM_FONTS, "Gone (TrueType)", "missing.ttf")
            .unwrap();
        fs::write(windir.join("Fonts").join("bad.fon"), b"MZ").unwrap();
        reg.set(SYSTEM_FONTS, "Bad", "bad.fon").unwrap();
        let fams = scan(&reg, &windir, &tmp.path().join("c.json"), &[]);
        assert_eq!(fams.len(), 1);
        assert_eq!(fams[0].faces.len(), 2);
    }
}
