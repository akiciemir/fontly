//! Per-user font install: no admin rights, files in `%LOCALAPPDATA%\Microsoft\Windows\Fonts`.

use std::fs;
use std::path::{Path, PathBuf};
use std::sync::atomic::AtomicBool;

use crate::catalog::{self, CatalogFont, Source};
use crate::paths::Paths;
use crate::reg::{Reg, SYSTEM_FONTS, USER_FONTS, wide};
use crate::store::{self, FontlyInstalls, InstallRecord};
use crate::{fontfile, net};

#[derive(Debug, PartialEq)]
pub enum InstallError {
    /// These registry names already exist; ask before replacing them.
    Conflict(Vec<String>),
    Other(String),
}

impl From<String> for InstallError {
    fn from(e: String) -> Self {
        Self::Other(e)
    }
}

pub fn user_fonts_dir() -> PathBuf {
    std::env::var_os("LOCALAPPDATA")
        .map(PathBuf::from)
        .unwrap_or_default()
        .join("Microsoft")
        .join("Windows")
        .join("Fonts")
}

/// Copies the files into `fonts_dir` and writes one HKCU value per face.
/// Nothing changes when a name already exists and `overwrite` is false.
/// System entries with the same name are never touched.
pub fn register(
    files: &[PathBuf],
    fonts_dir: &Path,
    reg: &mut dyn Reg,
    overwrite: bool,
) -> Result<Vec<PathBuf>, InstallError> {
    let mut plan = Vec::new();
    for src in files {
        let data = fs::read(src).map_err(|e| format!("{}: {e}", src.display()))?;
        let faces = fontfile::read_faces(&data)?;
        let name = src
            .file_name()
            .ok_or_else(|| format!("{}: no file name", src.display()))?;
        let names: Vec<String> = faces
            .iter()
            .map(|f| fontfile::registry_value_name(&f.full_name))
            .collect();
        plan.push((src, fonts_dir.join(name), names));
    }
    let mut conflicts: Vec<String> = plan
        .iter()
        .flat_map(|(_, _, names)| names)
        .filter(|n| reg.get(USER_FONTS, n).is_some() || reg.get(SYSTEM_FONTS, n).is_some())
        .cloned()
        .collect();
    // A file of the same name would be overwritten even when no registry name matches.
    conflicts.extend(
        plan.iter()
            .filter(|(_, dest, _)| dest.exists())
            .map(|(_, dest, _)| dest.display().to_string()),
    );
    if !conflicts.is_empty() && !overwrite {
        return Err(InstallError::Conflict(conflicts));
    }
    fs::create_dir_all(fonts_dir).map_err(|e| format!("{}: {e}", fonts_dir.display()))?;
    let mut out = Vec::new();
    for (src, dest, names) in plan {
        fs::copy(src, &dest).map_err(|e| format!("{}: {e}", dest.display()))?;
        let value = dest.to_string_lossy();
        for n in names {
            reg.set(USER_FONTS, &n, &value)?;
        }
        out.push(dest);
    }
    Ok(out)
}

/// Removes the HKCU values and the files. Returns files that are in use and will go after a restart.
/// Whether `path` sits directly in `dir`; Windows paths compare without case.
pub fn in_dir(path: &Path, dir: &Path) -> bool {
    path.parent().is_some_and(|p| {
        p.to_string_lossy().trim_end_matches('\\').to_lowercase()
            == dir.to_string_lossy().trim_end_matches('\\').to_lowercase()
    })
}

/// The distinct files among `paths` that live in the per-user fonts folder `dir`.
pub fn user_files<'a>(paths: impl Iterator<Item = &'a Path>, dir: &Path) -> Vec<PathBuf> {
    let mut out: Vec<PathBuf> = Vec::new();
    for p in paths.filter(|p| in_dir(p, dir)) {
        let key = p.to_string_lossy().to_lowercase();
        if !out
            .iter()
            .any(|o| o.to_string_lossy().to_lowercase() == key)
        {
            out.push(p.to_path_buf());
        }
    }
    out
}

pub fn unregister(
    files: &[PathBuf],
    fonts_dir: &Path,
    reg: &mut dyn Reg,
) -> Result<Vec<PathBuf>, String> {
    if let Some(f) = files.iter().find(|f| !in_dir(f, fonts_dir)) {
        return Err(format!("{} is not a per-user font", f.display()));
    }
    let mut delayed = Vec::new();
    for file in files {
        let value = file.to_string_lossy();
        for (name, data) in reg.values(USER_FONTS) {
            if data.eq_ignore_ascii_case(&value) {
                reg.delete(USER_FONTS, &name)?;
            }
        }
        if fs::remove_file(file).is_err() && file.exists() {
            delete_after_restart(file)?;
            delayed.push(file.clone());
        }
    }
    Ok(delayed)
}

pub(crate) fn delete_after_restart(file: &Path) -> Result<(), String> {
    use windows_sys::Win32::Storage::FileSystem::{MOVEFILE_DELAY_UNTIL_REBOOT, MoveFileExW};
    let w = wide(&file.to_string_lossy());
    if unsafe { MoveFileExW(w.as_ptr(), std::ptr::null(), MOVEFILE_DELAY_UNTIL_REBOOT) } == 0 {
        return Err(format!(
            "{} is in use and could not be removed",
            file.display()
        ));
    }
    Ok(())
}

pub(crate) fn broadcast_font_change() {
    use windows_sys::Win32::UI::WindowsAndMessaging::{
        HWND_BROADCAST, SMTO_ABORTIFHUNG, SendMessageTimeoutW, WM_FONTCHANGE,
    };
    let mut result = 0;
    unsafe {
        SendMessageTimeoutW(
            HWND_BROADCAST,
            WM_FONTCHANGE,
            0,
            0,
            SMTO_ABORTIFHUNG,
            1000,
            &mut result,
        )
    };
}

/// Makes the fonts usable now, without signing out.
pub fn activate(paths: &[PathBuf]) {
    use windows_sys::Win32::Graphics::Gdi::AddFontResourceW;
    for p in paths {
        let w = wide(&p.to_string_lossy());
        unsafe { AddFontResourceW(w.as_ptr()) };
    }
    broadcast_font_change();
}

/// Call before `unregister` so running apps let go of the files.
pub fn deactivate(paths: &[PathBuf]) {
    use windows_sys::Win32::Graphics::Gdi::RemoveFontResourceW;
    for p in paths {
        let w = wide(&p.to_string_lossy());
        unsafe { RemoveFontResourceW(w.as_ptr()) };
    }
    broadcast_font_change();
}

fn download_google(
    font: &CatalogFont,
    dl: &Path,
    progress: &dyn Fn(u64, Option<u64>),
    cancel: &AtomicBool,
) -> Result<Vec<PathBuf>, String> {
    let folder = catalog::google_folder(&font.family);
    let mut found = None;
    for dir in catalog::LICENSE_DIRS {
        match net::get_text(&catalog::metadata_url(dir, &folder)) {
            Ok(pb) => {
                found = Some((dir, pb));
                break;
            }
            // Only a 404 means "try the next licence folder"; anything else (offline, timeout) is the real error.
            Err(e) if net::is_not_found(&e) => {}
            Err(e) => return Err(e),
        }
    }
    let (dir, pb) =
        found.ok_or_else(|| format!("{} was not found in google/fonts", font.family))?;
    let names = catalog::metadata_files(&pb);
    if names.is_empty() {
        return Err(format!("{} lists no font files", font.family));
    }
    let mut files = Vec::new();
    for n in names {
        let dest = dl.join(&n);
        net::download(
            &catalog::file_url(dir, &folder, &n),
            &dest,
            fontfile::is_font,
            progress,
            cancel,
        )?;
        files.push(dest);
    }
    Ok(files)
}

fn download_nerd(
    font: &CatalogFont,
    zip_url: &str,
    dl: &Path,
    progress: &dyn Fn(u64, Option<u64>),
    cancel: &AtomicBool,
) -> Result<Vec<PathBuf>, String> {
    let zip_path = dl.with_extension("zip");
    net::download(zip_url, &zip_path, net::is_zip, progress, cancel)?;
    let file = fs::File::open(&zip_path).map_err(|e| e.to_string())?;
    let mut archive = zip::ZipArchive::new(file).map_err(|e| e.to_string())?;
    fs::create_dir_all(dl).map_err(|e| e.to_string())?;
    let mut files = Vec::new();
    for i in 0..archive.len() {
        let mut entry = archive.by_index(i).map_err(|e| e.to_string())?;
        let Ok(name) = entry.name().map(|n| n.to_string()) else {
            continue;
        };
        if !catalog::nerd_zip_wanted(&name) {
            continue;
        }
        // Only the file name is used, so a crafted path cannot escape the folder.
        let Some(base) = Path::new(&name).file_name() else {
            continue;
        };
        let mut data = Vec::new();
        std::io::Read::read_to_end(&mut entry, &mut data).map_err(|e| e.to_string())?;
        if !fontfile::is_font(&data) {
            continue;
        }
        let dest = dl.join(base);
        fs::write(&dest, &data).map_err(|e| e.to_string())?;
        files.push(dest);
    }
    let _ = fs::remove_file(&zip_path);
    if files.is_empty() {
        return Err(format!("{} has no installable files", font.family));
    }
    Ok(files)
}

pub fn install_catalog_font(
    font: &CatalogFont,
    paths: &Paths,
    reg: &mut dyn Reg,
    overwrite: bool,
    progress: &dyn Fn(u64, Option<u64>),
    cancel: &AtomicBool,
) -> Result<InstallRecord, InstallError> {
    let dl = paths
        .cache
        .join("downloads")
        .join(catalog::google_folder(&font.family));
    let (files, source) = match &font.source {
        Source::Other => {
            return Err(InstallError::Other(format!(
                "{} cannot be installed by Fontly",
                font.family
            )));
        }
        Source::Google => (download_google(font, &dl, progress, cancel), "google"),
        Source::Nerd { zip_url } => (
            download_nerd(font, zip_url, &dl, progress, cancel),
            "nerd-fonts",
        ),
    };
    let result = files
        .map_err(InstallError::Other)
        .and_then(|files| register(&files, &user_fonts_dir(), reg, overwrite));
    // Downloads are only a staging area: drop them on success, failure and cancel alike.
    let _ = fs::remove_dir_all(&dl);
    let _ = fs::remove_file(dl.with_extension("zip"));
    let installed = result?;
    activate(&installed);
    let record = InstallRecord {
        family: font.family.clone(),
        files: installed,
        source: source.into(),
        date: store::now(),
    };
    store::update_json(&paths.installed_by_fontly, |all: &mut FontlyInstalls| {
        all.fonts.retain(|r| r.family != record.family);
        all.fonts.push(record.clone());
    })?;
    Ok(record)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::reg::MemReg;
    use std::fs;

    const SAMPLE: &[u8] = include_bytes!("../tests/fixtures/sample.ttf");

    fn setup(dir: &Path) -> (PathBuf, PathBuf) {
        let src = dir.join("dl").join("JetBrainsMono[wght].ttf");
        fs::create_dir_all(src.parent().unwrap()).unwrap();
        fs::write(&src, SAMPLE).unwrap();
        (src, dir.join("Fonts"))
    }

    fn value_name() -> String {
        let face = &crate::fontfile::read_faces(SAMPLE).unwrap()[0];
        crate::fontfile::registry_value_name(&face.full_name)
    }

    #[test]
    fn register_writes_value_and_copies() {
        let tmp = tempfile::tempdir().unwrap();
        let (src, fonts) = setup(tmp.path());
        let mut reg = MemReg::default();
        let out = register(&[src], &fonts, &mut reg, false).unwrap();
        let dest = fonts.join("JetBrainsMono[wght].ttf");
        assert_eq!(out, vec![dest.clone()]);
        assert_eq!(fs::read(&dest).unwrap(), SAMPLE);
        assert_eq!(
            reg.get(USER_FONTS, &value_name()).unwrap(),
            dest.to_str().unwrap()
        );
    }

    #[test]
    fn existing_name_reports_conflict() {
        let tmp = tempfile::tempdir().unwrap();
        let (src, fonts) = setup(tmp.path());
        let mut reg = MemReg::default();
        reg.set(SYSTEM_FONTS, &value_name(), "jbm.ttf").unwrap();
        let before = reg.clone();
        assert_eq!(
            register(std::slice::from_ref(&src), &fonts, &mut reg, false),
            Err(InstallError::Conflict(vec![value_name()]))
        );
        assert_eq!(reg, before);
        assert!(!fonts.exists());

        register(&[src], &fonts, &mut reg, true).unwrap();
        assert_eq!(reg.get(SYSTEM_FONTS, &value_name()).unwrap(), "jbm.ttf");
        assert!(reg.get(USER_FONTS, &value_name()).is_some());
    }

    #[test]
    fn same_named_file_reports_conflict() {
        let tmp = tempfile::tempdir().unwrap();
        let (src, fonts) = setup(tmp.path());
        let dest = fonts.join("JetBrainsMono[wght].ttf");
        fs::create_dir_all(&fonts).unwrap();
        fs::write(&dest, b"theirs").unwrap();
        let mut reg = MemReg::default();
        assert_eq!(
            register(std::slice::from_ref(&src), &fonts, &mut reg, false),
            Err(InstallError::Conflict(vec![dest.display().to_string()]))
        );
        assert_eq!(fs::read(&dest).unwrap(), b"theirs");
        assert!(reg.0.is_empty());
    }

    #[test]
    fn user_files_match_case_insensitively() {
        let dir = Path::new(r"C:\Users\x\AppData\Local\Microsoft\Windows\Fonts");
        let faces = [
            PathBuf::from(r"c:\users\X\appdata\local\microsoft\windows\fonts\a.ttf"),
            PathBuf::from(r"C:\Users\x\AppData\Local\Microsoft\Windows\Fonts\a.ttf"),
            PathBuf::from(r"C:\Windows\Fonts\arial.ttf"),
        ];
        let files = user_files(faces.iter().map(PathBuf::as_path), dir);
        assert_eq!(files.len(), 1);
        assert!(in_dir(&faces[0], dir));
        assert!(!in_dir(&faces[2], dir));
    }

    #[test]
    fn unregister_refuses_outside_user_dir() {
        let tmp = tempfile::tempdir().unwrap();
        let (src, fonts) = setup(tmp.path());
        let mut reg = MemReg::default();
        assert!(unregister(std::slice::from_ref(&src), &fonts, &mut reg).is_err());
        assert!(src.exists());
    }

    #[test]
    fn unregister_removes_value_and_file() {
        let tmp = tempfile::tempdir().unwrap();
        let (src, fonts) = setup(tmp.path());
        let mut reg = MemReg::default();
        reg.set(USER_FONTS, "Other (TrueType)", r"C:\x\other.ttf")
            .unwrap();
        let out = register(&[src], &fonts, &mut reg, false).unwrap();
        let delayed = unregister(&out, &fonts, &mut reg).unwrap();
        assert!(delayed.is_empty());
        assert!(!out[0].exists());
        assert_eq!(
            reg.values(USER_FONTS),
            [(
                "Other (TrueType)".to_string(),
                r"C:\x\other.ttf".to_string()
            )]
        );
    }

    #[test]
    fn unicode_path_roundtrip() {
        let tmp = tempfile::tempdir().unwrap();
        let base = tmp.path().join("Ömer Çağ");
        let (src, fonts) = setup(&base);
        let mut reg = MemReg::default();
        let out = register(&[src], &fonts, &mut reg, false).unwrap();
        assert!(out[0].to_str().unwrap().contains("Ömer Çağ"));
        assert_eq!(
            reg.get(USER_FONTS, &value_name()).unwrap(),
            out[0].to_str().unwrap()
        );
        unregister(&out, &fonts, &mut reg).unwrap();
        assert!(reg.values(USER_FONTS).is_empty());
    }
}
