//! Windows UI font swap through FontSubstitutes. Unsupported by Microsoft, so every step is undoable,
//! also without Fontly via the `.reg` file written next to the backup.

use std::fs;
use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};

use crate::defaults::Defaults;
use crate::paths::Paths;
use crate::reg::{Reg, SYSTEM_FONTS, USER_FONTS, wide};
use crate::{fontfile, install, store};

pub const SUBSTITUTES: &str = r"HKLM\SOFTWARE\Microsoft\Windows NT\CurrentVersion\FontSubstitutes";
pub const SUBSTITUTED: [&str; 2] = ["Segoe UI", "Segoe UI Variable"];
pub const REG_FILE: &str = "fontly-restore-system-font.reg";

#[derive(Serialize, Deserialize, Clone, Debug, Default, PartialEq)]
pub struct Backup {
    pub fonts: Vec<(String, String)>,
    pub substitutes: Vec<(String, Option<String>)>,
    pub copied: Vec<PathBuf>,
}

pub fn backup_path(paths: &Paths) -> PathBuf {
    paths.backups.join("system-font.json")
}

/// Segoe UI faces that are emptied; emoji and symbol fonts stay so icons keep working.
pub fn touched(name: &str) -> bool {
    name.starts_with("Segoe UI")
        && !["Emoji", "Symbol", "Historic"]
            .iter()
            .any(|w| name.contains(w))
}

/// The values `mutate` will change, read before anything changes.
pub fn snapshot(reg: &dyn Reg, copied: Vec<PathBuf>) -> Backup {
    let fonts: Vec<(String, String)> = reg
        .values(SYSTEM_FONTS)
        .into_iter()
        .filter(|(n, _)| touched(n))
        .collect();
    let substitutes: Vec<(String, Option<String>)> = SUBSTITUTED
        .iter()
        .map(|n| (n.to_string(), reg.get(SUBSTITUTES, n)))
        .collect();
    Backup {
        fonts,
        substitutes,
        copied,
    }
}

/// Empties the Segoe UI values and points the substitutes at `family`; on any failure puts `b` back.
pub fn mutate(reg: &mut dyn Reg, b: &Backup, family: &str) -> Result<(), String> {
    let result = (|| {
        for (n, _) in &b.fonts {
            reg.set(SYSTEM_FONTS, n, "")?;
        }
        for (n, _) in &b.substitutes {
            reg.set(SUBSTITUTES, n, family)?;
        }
        Ok::<(), String>(())
    })();
    if let Err(e) = result {
        restore(reg, b).map_err(|r| format!("{e}; undo also failed: {r}"))?;
        return Err(e);
    }
    Ok(())
}

pub fn apply(reg: &mut dyn Reg, family: &str, copied: Vec<PathBuf>) -> Result<Backup, String> {
    let b = snapshot(reg, copied);
    mutate(reg, &b, family)?;
    Ok(b)
}

pub fn restore(reg: &mut dyn Reg, b: &Backup) -> Result<(), String> {
    for (n, v) in &b.fonts {
        reg.set(SYSTEM_FONTS, n, v)?;
    }
    for (n, v) in &b.substitutes {
        match v {
            Some(v) => reg.set(SUBSTITUTES, n, v)?,
            None => reg.delete(SUBSTITUTES, n)?,
        }
    }
    Ok(())
}

fn reg_key(key: &str) -> String {
    key.replacen("HKLM\\", "HKEY_LOCAL_MACHINE\\", 1)
}

fn reg_string(s: &str) -> String {
    format!("\"{}\"", s.replace('\\', "\\\\").replace('"', "\\\""))
}

/// A regedit file that undoes `apply`; UTF-16LE with BOM and CRLF, as regedit expects.
pub fn reg_file(b: &Backup) -> Vec<u8> {
    let mut t = String::from("Windows Registry Editor Version 5.00\r\n\r\n");
    t += &format!("[{}]\r\n", reg_key(SYSTEM_FONTS));
    for (n, v) in &b.fonts {
        t += &format!("{}={}\r\n", reg_string(n), reg_string(v));
    }
    t += &format!("\r\n[{}]\r\n", reg_key(SUBSTITUTES));
    for (n, v) in &b.substitutes {
        match v {
            Some(v) => t += &format!("{}={}\r\n", reg_string(n), reg_string(v)),
            None => t += &format!("{}=-\r\n", reg_string(n)),
        }
    }
    let mut out = vec![0xFF, 0xFE];
    out.extend(t.encode_utf16().flat_map(u16::to_le_bytes));
    out
}

/// Copies into `<windir>\Fonts` and registers in HKLM. Refuses if any target file already exists.
pub fn copy_to_windows(
    files: &[PathBuf],
    reg: &mut dyn Reg,
    windir: &Path,
) -> Result<Vec<PathBuf>, String> {
    let dir = windir.join("Fonts");
    let mut plan = Vec::new();
    for src in files {
        let name = src.file_name().ok_or("bad file name")?;
        let dest = dir.join(name);
        if dest.exists() {
            return Err(format!(
                "{} already exists; Fontly does not replace Windows font files",
                dest.display()
            ));
        }
        let faces = fontfile::read_faces(&fs::read(src).map_err(|e| e.to_string())?)?;
        plan.push((src, dest, name.to_string_lossy().into_owned(), faces));
    }
    let mut out = Vec::new();
    for (src, dest, name, faces) in plan {
        fs::copy(src, &dest).map_err(|e| format!("{}: {e}", dest.display()))?;
        for f in faces {
            reg.set(
                SYSTEM_FONTS,
                &fontfile::registry_value_name(&f.full_name),
                &name,
            )?;
        }
        out.push(dest);
    }
    Ok(out)
}

fn has_family(path: &Path, family: &str) -> bool {
    fs::read(path).is_ok_and(|data| {
        fontfile::read_faces(&data)
            .is_ok_and(|faces| faces.iter().any(|f| f.family.eq_ignore_ascii_case(family)))
    })
}

/// The current user's per-user font files of `family`, from HKCU.
/// Call it in the normal process: the elevated one may run as another account with another HKCU.
pub fn user_files(reg: &dyn Reg, family: &str) -> Vec<PathBuf> {
    let mut out: Vec<PathBuf> = Vec::new();
    for (_, value) in reg.values(USER_FONTS) {
        let path = PathBuf::from(value);
        if has_family(&path, family) && !out.contains(&path) {
            out.push(path);
        }
    }
    out
}

/// True when a font file registered in HKLM really belongs to `family` (not just a name prefix).
pub(crate) fn in_system(reg: &dyn Reg, windir: &Path, family: &str) -> bool {
    let want = family.to_lowercase();
    reg.values(SYSTEM_FONTS)
        .iter()
        .filter(|(n, _)| n.to_lowercase().starts_with(&want))
        .any(|(_, v)| {
            fs::read(crate::installed::resolve(v, windir))
                .ok()
                .and_then(|d| fontfile::read_faces(&d).ok())
                .is_some_and(|faces| faces.iter().any(|f| f.family.eq_ignore_ascii_case(family)))
        })
}

/// What `fontly.exe --system-font apply <family> ...` does in the elevated process.
/// `files` are the user's font files, found by the normal process (see `user_files`).
pub fn apply_cli(
    paths: &Paths,
    reg: &mut dyn Reg,
    windir: &Path,
    family: &str,
    files: &[PathBuf],
    desktop: Option<&Path>,
) -> Result<(), String> {
    if backup_path(paths).exists() {
        return Err("A system font change is already active. Undo it first.".into());
    }
    if touched(family) {
        return Err(format!(
            "{family} is the Windows UI font itself; pick another font."
        ));
    }
    let copied = if in_system(reg, windir, family) {
        Vec::new()
    } else {
        // Only files that really hold this family; the elevated copy trusts nothing else it is given.
        let files: Vec<PathBuf> = files
            .iter()
            .filter(|f| has_family(f, family))
            .cloned()
            .collect();
        if files.is_empty() {
            return Err(format!("{family} is not installed"));
        }
        copy_to_windows(&files, reg, windir)?
    };
    // Every undo record is on disk before the first registry value changes.
    let b = snapshot(reg, copied.clone());
    let mut d: Defaults = store::load_json(&paths.defaults)?;
    d.system_files.extend(copied);
    store::save_json(&paths.defaults, &d).map_err(|e| e.to_string())?;
    store::save_json(&backup_path(paths), &b).map_err(|e| e.to_string())?;
    let file = reg_file(&b);
    fs::write(paths.backups.join(REG_FILE), &file).map_err(|e| e.to_string())?;
    if let Some(desk) = desktop {
        let _ = fs::write(desk.join(REG_FILE), &file);
    }
    if let Err(e) = mutate(reg, &b, family) {
        // mutate put the values back, so the undo records would only mislead.
        let _ = fs::remove_file(backup_path(paths));
        let _ = fs::remove_file(paths.backups.join(REG_FILE));
        if let Some(desk) = desktop {
            let _ = fs::remove_file(desk.join(REG_FILE));
        }
        return Err(e);
    }
    Ok(())
}

/// What `fontly.exe --system-font restore [--remove-copied]` does in the elevated process.
pub fn restore_cli(paths: &Paths, reg: &mut dyn Reg, remove_copied: bool) -> Result<(), String> {
    let path = backup_path(paths);
    if !path.exists() {
        return Err("There is no system font change to undo.".into());
    }
    let b: Backup = store::load_json(&path)?;
    restore(reg, &b)?;
    if remove_copied {
        let mut d: Defaults = store::load_json(&paths.defaults)?;
        for file in b.copied.iter().filter(|f| d.system_files.contains(f)) {
            let name = file
                .file_name()
                .map(|n| n.to_string_lossy().into_owned())
                .unwrap_or_default();
            for (n, v) in reg.values(SYSTEM_FONTS) {
                if v.eq_ignore_ascii_case(&name) || v.eq_ignore_ascii_case(&file.to_string_lossy())
                {
                    reg.delete(SYSTEM_FONTS, &n)?;
                }
            }
            if fs::remove_file(file).is_err() && file.exists() {
                install::delete_after_restart(file)?;
            }
        }
        d.system_files.retain(|f| !b.copied.contains(f));
        store::save_json(&paths.defaults, &d).map_err(|e| e.to_string())?;
    }
    let _ = fs::remove_file(paths.backups.join(REG_FILE));
    fs::remove_file(&path).map_err(|e| e.to_string())
}

/// Starts this exe elevated with `args`, waits, and returns its exit code.
pub fn run_elevated(args: &[&str]) -> Result<i32, String> {
    use windows_sys::Win32::Foundation::{CloseHandle, ERROR_CANCELLED, GetLastError};
    use windows_sys::Win32::System::Threading::{
        GetExitCodeProcess, INFINITE, WaitForSingleObject,
    };
    use windows_sys::Win32::UI::Shell::{
        SEE_MASK_NOCLOSEPROCESS, SHELLEXECUTEINFOW, ShellExecuteExW,
    };
    use windows_sys::Win32::UI::WindowsAndMessaging::SW_HIDE;

    let exe = std::env::current_exe().map_err(|e| e.to_string())?;
    let params = args
        .iter()
        .map(|a| {
            let a = a.replace('"', "");
            // Trailing backslashes would escape the closing quote; doubling them keeps them literal.
            let tail = a.len() - a.trim_end_matches('\\').len();
            format!("\"{a}{}\"", "\\".repeat(tail))
        })
        .collect::<Vec<_>>()
        .join(" ");
    let verb = wide("runas");
    let file = wide(&exe.to_string_lossy());
    let params = wide(&params);
    let mut info: SHELLEXECUTEINFOW = unsafe { std::mem::zeroed() };
    info.cbSize = std::mem::size_of::<SHELLEXECUTEINFOW>() as u32;
    info.fMask = SEE_MASK_NOCLOSEPROCESS;
    info.lpVerb = verb.as_ptr();
    info.lpFile = file.as_ptr();
    info.lpParameters = params.as_ptr();
    info.nShow = SW_HIDE;
    if unsafe { ShellExecuteExW(&mut info) } == 0 {
        return Err(if unsafe { GetLastError() } == ERROR_CANCELLED {
            "cancelled".into()
        } else {
            "could not start the elevated helper".into()
        });
    }
    let mut code = 1u32;
    unsafe {
        WaitForSingleObject(info.hProcess, INFINITE);
        GetExitCodeProcess(info.hProcess, &mut code);
        CloseHandle(info.hProcess);
    }
    Ok(code as i32)
}

#[derive(Debug, PartialEq)]
pub enum Cmd {
    Apply {
        family: String,
        home: PathBuf,
        files: Vec<PathBuf>,
    },
    Restore {
        home: PathBuf,
        remove_copied: bool,
    },
}

const USAGE: &str = "usage: --system-font apply <family> --home <dir> [--file <path>]... | restore --home <dir> [--remove-copied]";

/// The arguments the normal process passes, so the elevated one uses that user's folders.
pub fn cli_args(cmd: &Cmd) -> Vec<String> {
    let mut a = vec!["--system-font".to_string()];
    match cmd {
        Cmd::Apply {
            family,
            home,
            files,
        } => {
            a.extend(["apply".into(), family.clone()]);
            a.extend(["--home".into(), home.to_string_lossy().into_owned()]);
            for f in files {
                a.extend(["--file".into(), f.to_string_lossy().into_owned()]);
            }
        }
        Cmd::Restore {
            home,
            remove_copied,
        } => {
            a.extend(["restore".into(), "--home".into()]);
            a.push(home.to_string_lossy().into_owned());
            if *remove_copied {
                a.push("--remove-copied".into());
            }
        }
    }
    a
}

/// Parses the arguments after `--system-font`. `--home` is required: the elevated process may run
/// as an administrator account whose `%USERPROFILE%` and HKCU are not the user's.
pub fn parse_cli(args: &[String]) -> Result<Cmd, String> {
    let mut home = None;
    let mut files = Vec::new();
    let mut remove_copied = false;
    let mut rest = Vec::new();
    let mut it = args.iter();
    while let Some(a) = it.next() {
        match a.as_str() {
            "--home" => home = Some(PathBuf::from(it.next().ok_or(USAGE)?)),
            "--file" => files.push(PathBuf::from(it.next().ok_or(USAGE)?)),
            "--remove-copied" => remove_copied = true,
            _ => rest.push(a.as_str()),
        }
    }
    let home = home.ok_or(USAGE)?;
    match rest.as_slice() {
        ["apply", family] => Ok(Cmd::Apply {
            family: family.to_string(),
            home,
            files,
        }),
        ["restore"] => Ok(Cmd::Restore {
            home,
            remove_copied,
        }),
        _ => Err(USAGE.into()),
    }
}

/// Entry for `fontly.exe --system-font ...`; returns the process exit code.
pub fn run_cli(args: &[String]) -> i32 {
    let cmd = parse_cli(args);
    // Errors go where the normal process reads them; without --home that is this account's folder.
    let home = match &cmd {
        Ok(Cmd::Apply { home, .. } | Cmd::Restore { home, .. }) => home.clone(),
        Err(_) => crate::paths::home(),
    };
    let paths = Paths::under_home(&home);
    let mut reg = crate::reg::WinReg;
    let desktop = home.join("Desktop");
    let result = cmd.and_then(|cmd| match cmd {
        Cmd::Apply { family, files, .. } => apply_cli(
            &paths,
            &mut reg,
            &crate::installed::windir(),
            &family,
            &files,
            Some(desktop.as_path()).filter(|d| d.is_dir()),
        ),
        Cmd::Restore { remove_copied, .. } => restore_cli(&paths, &mut reg, remove_copied),
    });
    match result {
        Ok(()) => {
            crate::install::broadcast_font_change();
            0
        }
        Err(e) => {
            let _ = fs::create_dir_all(&paths.backups);
            let _ = fs::write(paths.backups.join("system-font-error.txt"), e);
            1
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    use crate::reg::MemReg;

    const SAMPLE: &[u8] = include_bytes!("../tests/fixtures/sample.ttf");

    fn windows_reg() -> MemReg {
        let mut reg = MemReg::default();
        for (n, v) in [
            ("Segoe UI (TrueType)", "segoeui.ttf"),
            ("Segoe UI Bold (TrueType)", "segoeuib.ttf"),
            ("Segoe UI Variable (TrueType)", "SegUIVar.ttf"),
            ("Segoe UI Emoji (TrueType)", "seguiemj.ttf"),
            ("Segoe UI Symbol (TrueType)", "seguisym.ttf"),
            ("Arial (TrueType)", "arial.ttf"),
        ] {
            reg.set(SYSTEM_FONTS, n, v).unwrap();
        }
        reg.set(SUBSTITUTES, "Segoe UI Variable", "Old Value")
            .unwrap();
        reg
    }

    #[test]
    fn touched_names() {
        assert!(touched("Segoe UI (TrueType)"));
        assert!(touched("Segoe UI Variable (TrueType)"));
        assert!(!touched("Segoe UI Emoji (TrueType)"));
        assert!(!touched("Segoe UI Symbol (TrueType)"));
        assert!(!touched("Segoe UI Historic (TrueType)"));
        assert!(!touched("Arial (TrueType)"));
    }

    #[test]
    fn apply_restore_roundtrip() {
        let mut reg = windows_reg();
        let before = reg.clone();
        let b = apply(&mut reg, "JetBrains Mono", vec![]).unwrap();
        assert_eq!(reg.get(SYSTEM_FONTS, "Segoe UI (TrueType)").unwrap(), "");
        assert_eq!(
            reg.get(SYSTEM_FONTS, "Segoe UI Bold (TrueType)").unwrap(),
            ""
        );
        assert_eq!(
            reg.get(SYSTEM_FONTS, "Segoe UI Emoji (TrueType)").unwrap(),
            "seguiemj.ttf"
        );
        assert_eq!(reg.get(SUBSTITUTES, "Segoe UI").unwrap(), "JetBrains Mono");
        assert_eq!(
            reg.get(SUBSTITUTES, "Segoe UI Variable").unwrap(),
            "JetBrains Mono"
        );
        restore(&mut reg, &b).unwrap();
        assert_eq!(reg, before);
    }

    #[test]
    fn absent_substitute_is_deleted_on_restore() {
        let mut reg = windows_reg();
        let b = apply(&mut reg, "X", vec![]).unwrap();
        assert!(b.substitutes.contains(&("Segoe UI".to_string(), None)));
        restore(&mut reg, &b).unwrap();
        assert_eq!(reg.get(SUBSTITUTES, "Segoe UI"), None);
    }

    #[test]
    fn reg_file_escapes_and_unicode() {
        let b = Backup {
            fonts: vec![(
                "Segoe UI (TrueType)".into(),
                r#"C:\Windows\Fonts\Ömer "x".ttf"#.into(),
            )],
            substitutes: vec![
                ("Segoe UI".into(), None),
                ("Segoe UI Variable".into(), Some("Old".into())),
            ],
            copied: vec![],
        };
        let bytes = reg_file(&b);
        assert_eq!(&bytes[..2], &[0xFF, 0xFE]);
        let units: Vec<u16> = bytes[2..]
            .chunks(2)
            .map(|c| u16::from_le_bytes([c[0], c[1]]))
            .collect();
        let text = String::from_utf16(&units).unwrap();
        assert!(text.starts_with("Windows Registry Editor Version 5.00\r\n"));
        assert!(text.contains(r#""Segoe UI (TrueType)"="C:\\Windows\\Fonts\\Ömer \"x\".ttf""#));
        assert!(text.contains(
            r"[HKEY_LOCAL_MACHINE\SOFTWARE\Microsoft\Windows NT\CurrentVersion\FontSubstitutes]"
        ));
        assert!(text.contains("\"Segoe UI\"=-\r\n"));
        assert!(text.contains("\"Segoe UI Variable\"=\"Old\"\r\n"));
        assert!(!text.replace("\r\n", "").contains('\n'));
    }

    #[test]
    fn copy_refuses_existing_file() {
        let tmp = tempfile::tempdir().unwrap();
        let windir = tmp.path().join("win");
        fs::create_dir_all(windir.join("Fonts")).unwrap();
        let src = tmp.path().join("jbm.ttf");
        fs::write(&src, SAMPLE).unwrap();
        fs::write(windir.join("Fonts").join("jbm.ttf"), b"theirs").unwrap();
        let mut reg = MemReg::default();
        assert!(copy_to_windows(&[src], &mut reg, &windir).is_err());
        assert_eq!(
            fs::read(windir.join("Fonts").join("jbm.ttf")).unwrap(),
            b"theirs"
        );
        assert!(reg.0.is_empty());
    }

    #[test]
    fn cli_apply_restore_roundtrip() {
        let tmp = tempfile::tempdir().unwrap();
        let paths = Paths::new(tmp.path().join(".fontly"));
        let windir = tmp.path().join("win");
        fs::create_dir_all(windir.join("Fonts")).unwrap();
        let desktop = tmp.path().join("Desktop");
        fs::create_dir_all(&desktop).unwrap();
        let user_font = tmp.path().join("user").join("JetBrainsMono[wght].ttf");
        fs::create_dir_all(user_font.parent().unwrap()).unwrap();
        fs::write(&user_font, SAMPLE).unwrap();
        let mut reg = windows_reg();
        reg.set(
            USER_FONTS,
            "JetBrains Mono (TrueType)",
            user_font.to_str().unwrap(),
        )
        .unwrap();
        let before = reg.clone();
        let files = user_files(&reg, "JetBrains Mono");
        assert_eq!(files, vec![user_font.clone()]);

        apply_cli(
            &paths,
            &mut reg,
            &windir,
            "JetBrains Mono",
            &files,
            Some(&desktop),
        )
        .unwrap();
        let copied = windir.join("Fonts").join("JetBrainsMono[wght].ttf");
        assert!(copied.exists());
        assert_eq!(reg.get(SUBSTITUTES, "Segoe UI").unwrap(), "JetBrains Mono");
        assert!(desktop.join(REG_FILE).exists());
        assert!(paths.backups.join(REG_FILE).exists());
        let d: Defaults = store::load_json(&paths.defaults).unwrap();
        assert_eq!(d.system_files, vec![copied.clone()]);

        assert!(apply_cli(&paths, &mut reg, &windir, "JetBrains Mono", &files, None).is_err());

        restore_cli(&paths, &mut reg, true).unwrap();
        assert_eq!(reg, before);
        assert!(!copied.exists());
        assert!(!backup_path(&paths).exists());
        let d: Defaults = store::load_json(&paths.defaults).unwrap();
        assert!(d.system_files.is_empty());
    }

    #[test]
    fn cli_apply_needs_installed_font() {
        let tmp = tempfile::tempdir().unwrap();
        let paths = Paths::new(tmp.path().join(".fontly"));
        let mut reg = windows_reg();
        let before = reg.clone();
        assert!(apply_cli(&paths, &mut reg, tmp.path(), "Nope Sans", &[], None).is_err());
        assert_eq!(reg, before);
    }

    #[test]
    fn cli_apply_ignores_files_of_other_families() {
        let tmp = tempfile::tempdir().unwrap();
        let paths = Paths::new(tmp.path().join(".fontly"));
        let windir = tmp.path().join("win");
        fs::create_dir_all(windir.join("Fonts")).unwrap();
        let font = tmp.path().join("jbm.ttf");
        fs::write(&font, SAMPLE).unwrap();
        let mut reg = windows_reg();
        let before = reg.clone();
        assert!(apply_cli(&paths, &mut reg, &windir, "Nope Sans", &[font], None).is_err());
        assert_eq!(reg, before);
        assert!(!windir.join("Fonts").join("jbm.ttf").exists());
    }

    #[test]
    fn cli_args_roundtrip_and_need_home() {
        let s = |v: &[&str]| v.iter().map(|a| a.to_string()).collect::<Vec<_>>();
        let apply = Cmd::Apply {
            family: "JetBrains Mono".into(),
            home: PathBuf::from(r"C:\Users\std"),
            files: vec![PathBuf::from(r"C:\Users\std\a.ttf")],
        };
        let restore = Cmd::Restore {
            home: PathBuf::from(r"C:\Users\std"),
            remove_copied: true,
        };
        for cmd in [apply, restore] {
            let args = cli_args(&cmd);
            assert_eq!(args[0], "--system-font");
            assert_eq!(parse_cli(&args[1..]).unwrap(), cmd);
        }
        assert!(parse_cli(&s(&["apply", "X"])).is_err());
        assert!(parse_cli(&s(&["restore"])).is_err());
        assert!(parse_cli(&s(&["apply", "X", "--home"])).is_err());
        assert!(parse_cli(&s(&["apply", "--home", "C:\\h"])).is_err());
    }

    /// A MemReg whose Nth `set` call fails once (0-based), like a single access-denied value.
    struct FailReg(MemReg, usize);

    impl Reg for FailReg {
        fn values(&self, key: &str) -> Vec<(String, String)> {
            self.0.values(key)
        }
        fn get(&self, key: &str, name: &str) -> Option<String> {
            self.0.get(key, name)
        }
        fn set(&mut self, key: &str, name: &str, value: &str) -> Result<(), String> {
            let n = self.1;
            self.1 = self.1.wrapping_sub(1);
            if n == 0 {
                return Err("access denied".into());
            }
            self.0.set(key, name, value)
        }
        fn delete(&mut self, key: &str, name: &str) -> Result<(), String> {
            self.0.delete(key, name)
        }
    }

    /// Windows with JetBrains Mono already installed system-wide.
    fn system_jbm(tmp: &Path) -> (PathBuf, MemReg) {
        let windir = tmp.join("win");
        fs::create_dir_all(windir.join("Fonts")).unwrap();
        fs::write(windir.join("Fonts").join("jbm.ttf"), SAMPLE).unwrap();
        let mut reg = windows_reg();
        reg.set(SYSTEM_FONTS, "JetBrains Mono (TrueType)", "jbm.ttf")
            .unwrap();
        (windir, reg)
    }

    #[test]
    fn apply_rolls_back_when_registry_write_fails() {
        let tmp = tempfile::tempdir().unwrap();
        let paths = Paths::new(tmp.path().join(".fontly"));
        let (windir, reg) = system_jbm(tmp.path());
        let before = reg.clone();
        let mut failing = FailReg(reg, 2);
        assert!(apply_cli(&paths, &mut failing, &windir, "JetBrains Mono", &[], None).is_err());
        assert_eq!(failing.0, before);
        assert!(!backup_path(&paths).exists());
        assert!(!paths.backups.join(REG_FILE).exists());
    }

    #[test]
    fn segoe_family_is_refused() {
        let tmp = tempfile::tempdir().unwrap();
        let paths = Paths::new(tmp.path().join(".fontly"));
        let (windir, mut reg) = system_jbm(tmp.path());
        let before = reg.clone();
        assert!(apply_cli(&paths, &mut reg, &windir, "Segoe UI Variable", &[], None).is_err());
        assert_eq!(reg, before);
    }

    #[test]
    fn in_system_matches_family_not_prefix() {
        let tmp = tempfile::tempdir().unwrap();
        let (windir, reg) = system_jbm(tmp.path());
        assert!(in_system(&reg, &windir, "JetBrains Mono"));
        assert!(in_system(&reg, &windir, "jetbrains mono"));
        assert!(!in_system(&reg, &windir, "JetBrains"));
    }
}
