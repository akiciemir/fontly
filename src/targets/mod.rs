//! Places a font can be made the default: VS Code, Windows Terminal, JetBrains IDEs.

pub mod jetbrains;
pub mod terminal;
pub mod vscode;

use std::path::PathBuf;

#[derive(Clone, Debug)]
pub struct Env {
    pub appdata: PathBuf,
    pub localappdata: PathBuf,
}

impl Env {
    pub fn from_env() -> Self {
        let var = |k| std::env::var_os(k).map(PathBuf::from).unwrap_or_default();
        Self {
            appdata: var("APPDATA"),
            localappdata: var("LOCALAPPDATA"),
        }
    }
}

#[derive(Clone, Debug, PartialEq)]
pub enum Kind {
    VsCode,
    VsCodeTerminal,
    Terminal,
    JetBrains { product: String },
}

#[derive(Clone, Debug, PartialEq)]
pub struct Target {
    pub id: String,
    pub label: String,
    pub file: PathBuf,
    pub kind: Kind,
}

/// `PyCharm2025.3` style folder names: a product name, then `YYYY.N`.
fn jetbrains_version(name: &str) -> Option<(&str, &str)> {
    if !name.chars().next()?.is_ascii_alphabetic() {
        return None;
    }
    let at = name.find(|c: char| c.is_ascii_digit())?;
    let (product, ver) = name.split_at(at);
    let (year, minor) = ver.split_once('.')?;
    let ok = year.len() == 4
        && year.chars().all(|c| c.is_ascii_digit())
        && !minor.is_empty()
        && minor.chars().all(|c| c.is_ascii_digit());
    ok.then_some((product, ver))
}

/// Only targets whose app is on this PC.
pub fn discover(env: &Env) -> Vec<Target> {
    let mut out = Vec::new();
    for (dir, id, label) in [
        ("Code", "vscode", "VS Code"),
        ("Code - Insiders", "vscode-insiders", "VS Code Insiders"),
    ] {
        let file = env.appdata.join(dir).join("User").join("settings.json");
        if file.exists() {
            out.push(Target {
                id: id.into(),
                label: label.into(),
                file: file.clone(),
                kind: Kind::VsCode,
            });
            out.push(Target {
                id: format!("{id}:terminal"),
                label: format!("{label} terminal"),
                file,
                kind: Kind::VsCodeTerminal,
            });
        }
    }
    let packages = env.localappdata.join("Packages");
    let terminal = [
        packages
            .join("Microsoft.WindowsTerminal_8wekyb3d8bbwe")
            .join("LocalState")
            .join("settings.json"),
        packages
            .join("Microsoft.WindowsTerminalPreview_8wekyb3d8bbwe")
            .join("LocalState")
            .join("settings.json"),
        env.localappdata
            .join("Microsoft")
            .join("Windows Terminal")
            .join("settings.json"),
    ];
    if let Some(file) = terminal.into_iter().find(|f| f.exists()) {
        out.push(Target {
            id: "terminal".into(),
            label: "Windows Terminal".into(),
            file,
            kind: Kind::Terminal,
        });
    }
    let jb = env.appdata.join("JetBrains");
    let mut names: Vec<String> = std::fs::read_dir(&jb)
        .map(|rd| {
            rd.flatten()
                .filter(|e| e.path().is_dir())
                .map(|e| e.file_name().to_string_lossy().into_owned())
                .collect()
        })
        .unwrap_or_default();
    names.sort();
    for name in names {
        if let Some((product, ver)) = jetbrains_version(&name) {
            out.push(Target {
                id: format!("jetbrains:{name}"),
                label: format!("{product} {ver}"),
                file: jb.join(&name).join("options").join("editor-font.xml"),
                kind: Kind::JetBrains {
                    product: name.clone(),
                },
            });
        }
    }
    out
}

fn read_file(t: &Target) -> Result<Option<String>, String> {
    match std::fs::read_to_string(&t.file) {
        Ok(s) => Ok(Some(s)),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(None),
        Err(e) => Err(format!("{}: {e}", t.file.display())),
    }
}

fn write_file(t: &Target, text: &str) -> Result<(), String> {
    crate::store::write_atomic(&t.file, text.as_bytes())
        .map_err(|e| format!("{}: {e}", t.file.display()))
}

fn json_path(kind: &Kind) -> Option<&'static [&'static str]> {
    match kind {
        Kind::VsCode => Some(&[vscode::EDITOR_KEY]),
        Kind::VsCodeTerminal => Some(&[vscode::TERMINAL_KEY]),
        Kind::Terminal => Some(&terminal::PATH),
        Kind::JetBrains { .. } => None,
    }
}

pub fn read(t: &Target) -> Result<Option<String>, String> {
    let Some(text) = read_file(t)? else {
        return Ok(None);
    };
    Ok(match json_path(&t.kind) {
        Some(path) => crate::jsonc::get_string(&text, path),
        None => jetbrains::get_family(&text),
    })
}

/// The raw JSON text of a font setting that exists but is not a string (`null`, a number).
pub fn read_raw(t: &Target) -> Result<Option<String>, String> {
    let (Some(text), Some(path)) = (read_file(t)?, json_path(&t.kind)) else {
        return Ok(None);
    };
    Ok(crate::jsonc::get(&text, path)
        .map(|r| text[r].to_string())
        .filter(|v| !v.starts_with('"')))
}

/// Puts back a value read by `read_raw`, in place of whatever the setting holds now.
pub fn write_raw(t: &Target, raw: &str) -> Result<(), String> {
    let path = json_path(&t.kind).ok_or("not a JSON settings file")?;
    let text = read_file(t)?.unwrap_or_else(|| "{}".into());
    let new = match crate::jsonc::get(&text, path) {
        Some(r) => format!("{}{raw}{}", &text[..r.start], &text[r.end..]),
        // The key is gone: restore it as a string first, then swap in the raw value.
        None => {
            let with = crate::jsonc::set_string(&text, path, "")
                .map_err(|e| format!("{}: {e}", t.file.display()))?;
            let r = crate::jsonc::get(&with, path).ok_or("setting not found")?;
            format!("{}{raw}{}", &with[..r.start], &with[r.end..])
        }
    };
    write_file(t, &new)
}

pub fn write(t: &Target, value: &str) -> Result<(), String> {
    let text = read_file(t)?;
    let new = match json_path(&t.kind) {
        Some(path) => {
            let text = text.unwrap_or_else(|| "{}".into());
            if t.kind == Kind::Terminal {
                terminal::check_format(&text)?;
            }
            crate::jsonc::set_string(&text, path, value)
                .map_err(|e| format!("{}: {e}", t.file.display()))?
        }
        None => jetbrains::set_family(text.as_deref(), value)
            .map_err(|e| format!("{}: {e}", t.file.display()))?,
    };
    write_file(t, &new)
}

/// Removes the setting so the app falls back to its own default.
pub fn clear(t: &Target) -> Result<(), String> {
    let Some(text) = read_file(t)? else {
        return Ok(());
    };
    let new = match json_path(&t.kind) {
        Some(path) => crate::jsonc::remove(&text, path)?,
        None => jetbrains::remove_family(&text),
    };
    write_file(t, &new)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::fs;

    #[test]
    fn discover_only_existing() {
        let tmp = tempfile::tempdir().unwrap();
        let env = Env {
            appdata: tmp.path().join("Roaming"),
            localappdata: tmp.path().join("Local"),
        };
        assert!(discover(&env).is_empty());
        fs::create_dir_all(env.appdata.join("Code").join("User")).unwrap();
        fs::write(
            env.appdata.join("Code").join("User").join("settings.json"),
            "{}",
        )
        .unwrap();
        fs::create_dir_all(env.appdata.join("JetBrains").join("PyCharm2025.3")).unwrap();
        fs::create_dir_all(env.appdata.join("JetBrains").join("consentOptions")).unwrap();
        let ids: Vec<String> = discover(&env).into_iter().map(|t| t.id).collect();
        assert_eq!(
            ids,
            ["vscode", "vscode:terminal", "jetbrains:PyCharm2025.3"]
        );

        let wt = env.localappdata.join("Microsoft").join("Windows Terminal");
        fs::create_dir_all(&wt).unwrap();
        fs::write(wt.join("settings.json"), "{}").unwrap();
        let t = discover(&env)
            .into_iter()
            .find(|t| t.id == "terminal")
            .unwrap();
        assert_eq!(t.file, wt.join("settings.json"));
    }

    #[test]
    fn read_write_clear_each_kind() {
        let tmp = tempfile::tempdir().unwrap();
        let mk = |id: &str, file: &str, kind: Kind| Target {
            id: id.into(),
            label: id.into(),
            file: tmp.path().join(file),
            kind,
        };
        let targets = [
            mk("vscode", "code.json", Kind::VsCode),
            mk("vscode:terminal", "code.json", Kind::VsCodeTerminal),
            mk("terminal", "wt.json", Kind::Terminal),
            mk(
                "jetbrains:X2025.1",
                "editor-font.xml",
                Kind::JetBrains {
                    product: "X2025.1".into(),
                },
            ),
        ];
        for t in &targets {
            assert_eq!(read(t).unwrap(), None, "{}", t.id);
            write(t, "Fira Code").unwrap();
            assert_eq!(read(t).unwrap().as_deref(), Some("Fira Code"), "{}", t.id);
        }
        clear(&targets[0]).unwrap();
        assert_eq!(read(&targets[0]).unwrap(), None);
        assert_eq!(read(&targets[1]).unwrap().as_deref(), Some("Fira Code"));
        clear(&targets[3]).unwrap();
        assert_eq!(read(&targets[3]).unwrap(), None);
    }

    #[test]
    fn terminal_old_format_write_is_error() {
        let tmp = tempfile::tempdir().unwrap();
        let file = tmp.path().join("wt.json");
        fs::write(&file, "{\"profiles\": []}").unwrap();
        let t = Target {
            id: "terminal".into(),
            label: "t".into(),
            file: file.clone(),
            kind: Kind::Terminal,
        };
        assert!(write(&t, "X").is_err());
        assert_eq!(fs::read_to_string(&file).unwrap(), "{\"profiles\": []}");
    }
}
