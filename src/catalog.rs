//! The online catalog: Fontsource for the list and previews, google/fonts and Nerd Fonts for installs.

use std::path::Path;
use std::time::Duration;

use serde::{Deserialize, Serialize};

use crate::paths::Paths;

pub const FONTSOURCE_LIST: &str = "https://api.fontsource.org/v1/fonts";
pub const NERD_RELEASE: &str = "https://api.github.com/repos/ryanoasis/nerd-fonts/releases/latest";
pub const MAX_AGE: Duration = Duration::from_secs(24 * 60 * 60);
pub const LICENSE_DIRS: [&str; 3] = ["ofl", "apache", "ufl"];

#[derive(Serialize, Deserialize, Clone, Copy, Debug, PartialEq, Eq)]
pub enum Category {
    Sans,
    Serif,
    Mono,
    Display,
    Handwriting,
    Nerd,
    Other,
}

impl Category {
    pub fn from_fontsource(s: &str) -> Self {
        match s {
            "sans-serif" => Self::Sans,
            "serif" => Self::Serif,
            "monospace" => Self::Mono,
            "display" => Self::Display,
            "handwriting" => Self::Handwriting,
            _ => Self::Other,
        }
    }
}

#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
pub enum Source {
    Google,
    Other,
    Nerd { zip_url: String },
}

#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
pub struct CatalogFont {
    pub id: String,
    pub family: String,
    pub category: Category,
    pub weights: Vec<u16>,
    pub styles: Vec<String>,
    pub variable: bool,
    pub license: String,
    pub source: Source,
}

pub fn parse_fontsource(json: &str) -> Result<Vec<CatalogFont>, String> {
    let list: Vec<serde_json::Value> = serde_json::from_str(json).map_err(|e| e.to_string())?;
    Ok(list
        .iter()
        .filter_map(|f| {
            let text = |k: &str| {
                f.get(k)
                    .and_then(|v| v.as_str())
                    .unwrap_or_default()
                    .to_string()
            };
            let id = text("id");
            let family = text("family");
            if id.is_empty() || family.is_empty() {
                return None;
            }
            Some(CatalogFont {
                category: Category::from_fontsource(&text("category")),
                weights: f["weights"]
                    .as_array()
                    .map(|a| {
                        a.iter()
                            .filter_map(|w| w.as_u64())
                            .map(|w| w as u16)
                            .collect()
                    })
                    .unwrap_or_default(),
                styles: f["styles"]
                    .as_array()
                    .map(|a| {
                        a.iter()
                            .filter_map(|s| s.as_str())
                            .map(String::from)
                            .collect()
                    })
                    .unwrap_or_default(),
                variable: f["variable"].as_bool().unwrap_or(false),
                license: text("license"),
                source: if text("type") == "google" {
                    Source::Google
                } else {
                    Source::Other
                },
                id,
                family,
            })
        })
        .collect())
}

pub fn page_url(f: &CatalogFont) -> String {
    format!("https://fontsource.org/fonts/{}", f.id)
}

pub fn detail_url(id: &str) -> String {
    format!("{FONTSOURCE_LIST}/{id}")
}

/// TTF previews for `latin` and `latin-ext`, the subsets Turkish text needs.
pub fn preview_urls(detail_json: &str, weight: u16, style: &str) -> Vec<String> {
    let Ok(d) = serde_json::from_str::<serde_json::Value>(detail_json) else {
        return Vec::new();
    };
    ["latin", "latin-ext"]
        .iter()
        .filter_map(|sub| d["variants"][weight.to_string()][style][sub]["url"]["ttf"].as_str())
        .map(String::from)
        .collect()
}

pub fn google_folder(family: &str) -> String {
    family
        .chars()
        .filter(|c| !c.is_whitespace())
        .collect::<String>()
        .to_lowercase()
}

pub fn metadata_url(dir: &str, folder: &str) -> String {
    file_url(dir, folder, "METADATA.pb")
}

pub fn file_url(dir: &str, folder: &str, file: &str) -> String {
    let file = file
        .replace('[', "%5B")
        .replace(']', "%5D")
        .replace(' ', "%20");
    format!("https://raw.githubusercontent.com/google/fonts/main/{dir}/{folder}/{file}")
}

pub fn metadata_files(pb: &str) -> Vec<String> {
    let mut out: Vec<String> = Vec::new();
    for line in pb.lines() {
        if let Some(rest) = line.trim().strip_prefix("filename:") {
            let name = rest.trim().trim_matches('"').to_string();
            // A bare file name only: the name becomes a local path, so no folders or `..`.
            let bare = std::path::Path::new(&name)
                .file_name()
                .is_some_and(|f| f == name.as_str())
                && !name.contains(['/', '\\', ':']);
            if bare && !out.contains(&name) {
                out.push(name);
            }
        }
    }
    out
}

pub fn parse_nerd_release(json: &str) -> Result<Vec<CatalogFont>, String> {
    let rel: serde_json::Value = serde_json::from_str(json).map_err(|e| e.to_string())?;
    let assets = rel["assets"].as_array().ok_or("release has no assets")?;
    Ok(assets
        .iter()
        .filter_map(|a| {
            let family = a["name"].as_str()?.strip_suffix(".zip")?.to_string();
            let zip_url = a["browser_download_url"].as_str()?.to_string();
            Some(CatalogFont {
                id: format!("nerd-{}", family.to_lowercase()),
                family,
                category: Category::Nerd,
                weights: Vec::new(),
                styles: Vec::new(),
                variable: false,
                license: "MIT/OFL".into(),
                source: Source::Nerd { zip_url },
            })
        })
        .collect())
}

/// Only the plain Nerd Font files; the Mono and Propo variants are skipped.
pub fn nerd_zip_wanted(name: &str) -> bool {
    let file = name.rsplit(['/', '\\']).next().unwrap_or(name);
    file.ends_with(".ttf") && file.contains("NerdFont-")
}

pub fn nerd_base<'a>(nerd_family: &str, all: &'a [CatalogFont]) -> Option<&'a CatalogFont> {
    let want = google_folder(nerd_family);
    all.iter()
        .find(|f| f.category != Category::Nerd && google_folder(&f.family) == want)
}

/// The cached text, and whether it is younger than `max_age`.
pub fn cached(path: &Path, max_age: Duration) -> (Option<String>, bool) {
    let Ok(text) = std::fs::read_to_string(path) else {
        return (None, false);
    };
    let fresh = std::fs::metadata(path)
        .and_then(|m| m.modified())
        .ok()
        .and_then(|t| t.elapsed().ok())
        .is_some_and(|age| age < max_age);
    (Some(text), fresh)
}

/// Fresh cache, else the network (cached only when `valid`), else the stale cache.
fn fetch_cached(
    path: &Path,
    url: &str,
    fetch: &dyn Fn(&str) -> Result<String, String>,
    valid: fn(&str) -> bool,
) -> Option<String> {
    let (text, fresh) = cached(path, MAX_AGE);
    if fresh {
        return text;
    }
    match fetch(url) {
        Ok(new) if valid(&new) => {
            if let Some(dir) = path.parent() {
                let _ = std::fs::create_dir_all(dir);
            }
            let _ = std::fs::write(path, &new);
            Some(new)
        }
        _ => text,
    }
}

pub fn load(
    paths: &Paths,
    fetch: &dyn Fn(&str) -> Result<String, String>,
) -> Result<Vec<CatalogFont>, String> {
    let list = fetch_cached(
        &paths.cache.join("catalog.json"),
        FONTSOURCE_LIST,
        fetch,
        |t| parse_fontsource(t).is_ok(),
    )
    .ok_or("offline")?;
    let mut all = parse_fontsource(&list)?;
    if let Some(nerd) = fetch_cached(
        &paths.cache.join("nerdfonts.json"),
        NERD_RELEASE,
        fetch,
        |t| parse_nerd_release(t).is_ok(),
    ) {
        all.extend(parse_nerd_release(&nerd).unwrap_or_default());
    }
    Ok(all)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::fs;
    use std::time::SystemTime;

    const LIST: &str = include_str!("../tests/fixtures/fontsource-list.json");
    const DETAIL: &str = include_str!("../tests/fixtures/fontsource-jetbrains-mono.json");
    const PB: &str = include_str!("../tests/fixtures/METADATA.pb");
    const NERD: &str = include_str!("../tests/fixtures/nerd-release.json");

    #[test]
    fn fontsource_fixture_parses() {
        let all = parse_fontsource(LIST).unwrap();
        assert_eq!(all.len(), 5);
        let jb = all.iter().find(|f| f.id == "jetbrains-mono").unwrap();
        assert_eq!(jb.family, "JetBrains Mono");
        assert_eq!(jb.category, Category::Mono);
        assert_eq!(jb.source, Source::Google);
        assert!(jb.variable);
        assert_eq!(jb.weights.len(), 8);
        assert_eq!(jb.license, "OFL-1.1");
        let other = all.iter().find(|f| f.id == "0xproto").unwrap();
        assert_eq!(other.source, Source::Other);
        assert_eq!(page_url(other), "https://fontsource.org/fonts/0xproto");
        assert_eq!(Category::from_fontsource("sans-serif"), Category::Sans);
        assert_eq!(
            Category::from_fontsource("handwriting"),
            Category::Handwriting
        );
        assert_eq!(Category::from_fontsource("icons"), Category::Other);
    }

    #[test]
    fn google_folder_jetbrains() {
        assert_eq!(google_folder("JetBrains Mono"), "jetbrainsmono");
        assert_eq!(
            metadata_url("ofl", "jetbrainsmono"),
            "https://raw.githubusercontent.com/google/fonts/main/ofl/jetbrainsmono/METADATA.pb"
        );
        assert_eq!(
            file_url("ofl", "jetbrainsmono", "JetBrainsMono[wght].ttf"),
            "https://raw.githubusercontent.com/google/fonts/main/ofl/jetbrainsmono/JetBrainsMono%5Bwght%5D.ttf"
        );
    }

    #[test]
    fn metadata_files_skips_paths() {
        let pb = "fonts {\n  filename: \"../evil.ttf\"\n}\nfonts {\n  filename: \"a\\\\b.ttf\"\n}\nfonts {\n  filename: \"C:x.ttf\"\n}\nfonts {\n  filename: \"..\"\n}\nfonts {\n  filename: \"Ok.ttf\"\n}\n";
        assert_eq!(metadata_files(pb), ["Ok.ttf"]);
    }

    #[test]
    fn metadata_files_from_fixture() {
        assert_eq!(
            metadata_files(PB),
            ["JetBrainsMono[wght].ttf", "JetBrainsMono-Italic[wght].ttf"]
        );
    }

    #[test]
    fn preview_urls_latin_and_ext() {
        let urls = preview_urls(DETAIL, 400, "normal");
        assert_eq!(
            urls,
            [
                "https://cdn.jsdelivr.net/fontsource/fonts/jetbrains-mono@5.3.1/latin-400-normal.ttf",
                "https://cdn.jsdelivr.net/fontsource/fonts/jetbrains-mono@5.3.1/latin-ext-400-normal.ttf",
            ]
        );
        assert!(preview_urls(DETAIL, 950, "normal").is_empty());
        assert_eq!(
            detail_url("jetbrains-mono"),
            "https://api.fontsource.org/v1/fonts/jetbrains-mono"
        );
    }

    #[test]
    fn nerd_patterns() {
        assert!(nerd_zip_wanted("JetBrainsMonoNerdFont-Bold.ttf"));
        assert!(!nerd_zip_wanted("JetBrainsMonoNerdFontMono-Bold.ttf"));
        assert!(!nerd_zip_wanted("JetBrainsMonoNerdFontPropo-Bold.ttf"));
        assert!(!nerd_zip_wanted("README.md"));
        assert!(!nerd_zip_wanted("fonts/JetBrainsMonoNerdFont-Bold.otf"));
    }

    #[test]
    fn nerd_release_parses_zips_only() {
        let fonts = parse_nerd_release(NERD).unwrap();
        let names: Vec<_> = fonts.iter().map(|f| f.family.as_str()).collect();
        assert!(names.contains(&"JetBrainsMono"));
        assert!(!names.iter().any(|n| n.contains("tar")));
        let jb = fonts.iter().find(|f| f.family == "JetBrainsMono").unwrap();
        assert_eq!(jb.category, Category::Nerd);
        assert!(
            matches!(&jb.source, Source::Nerd { zip_url } if zip_url.ends_with("JetBrainsMono.zip"))
        );
    }

    #[test]
    fn nerd_base_matches() {
        let all = parse_fontsource(LIST).unwrap();
        assert_eq!(
            nerd_base("JetBrainsMono", &all).unwrap().id,
            "jetbrains-mono"
        );
        assert!(nerd_base("Meslo", &all).is_none());
    }

    fn age(path: &Path, secs: u64) {
        let t = SystemTime::now() - Duration::from_secs(secs);
        fs::File::options()
            .write(true)
            .open(path)
            .unwrap()
            .set_modified(t)
            .unwrap();
    }

    #[test]
    fn fresh_cache_skips_network() {
        let tmp = tempfile::tempdir().unwrap();
        let paths = Paths::new(tmp.path().to_path_buf());
        fs::create_dir_all(&paths.cache).unwrap();
        fs::write(paths.cache.join("catalog.json"), LIST).unwrap();
        fs::write(paths.cache.join("nerdfonts.json"), NERD).unwrap();
        let all = load(&paths, &|url| panic!("network used: {url}")).unwrap();
        assert!(all.iter().any(|f| f.id == "jetbrains-mono"));
        assert!(all.iter().any(|f| f.category == Category::Nerd));
    }

    #[test]
    fn network_result_is_cached() {
        let tmp = tempfile::tempdir().unwrap();
        let paths = Paths::new(tmp.path().to_path_buf());
        let all = load(&paths, &|url| {
            Ok(if url == FONTSOURCE_LIST { LIST } else { NERD }.to_string())
        })
        .unwrap();
        assert!(all.len() > 5);
        assert_eq!(
            fs::read_to_string(paths.cache.join("catalog.json")).unwrap(),
            LIST
        );
    }

    #[test]
    fn stale_cache_used_when_offline() {
        let tmp = tempfile::tempdir().unwrap();
        let paths = Paths::new(tmp.path().to_path_buf());
        fs::create_dir_all(&paths.cache).unwrap();
        let p = paths.cache.join("catalog.json");
        fs::write(&p, LIST).unwrap();
        age(&p, 2 * 24 * 3600);
        assert_eq!(cached(&p, MAX_AGE), (Some(LIST.to_string()), false));
        let all = load(&paths, &|_| Err("offline".into())).unwrap();
        assert_eq!(all.len(), 5);
    }

    #[test]
    fn no_cache_offline_is_err() {
        let tmp = tempfile::tempdir().unwrap();
        let paths = Paths::new(tmp.path().to_path_buf());
        assert_eq!(
            load(&paths, &|_| Err("dns".into())),
            Err("offline".to_string())
        );
    }
}
