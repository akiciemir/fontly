use std::path::PathBuf;

#[derive(Clone, Debug)]
pub struct Paths {
    pub dir: PathBuf,
    pub settings: PathBuf,
    pub installed_by_fontly: PathBuf,
    pub defaults: PathBuf,
    pub cache: PathBuf,
    pub previews: PathBuf,
    pub backups: PathBuf,
}

impl Paths {
    pub fn new(dir: PathBuf) -> Self {
        let cache = dir.join("cache");
        Self {
            settings: dir.join("settings.json"),
            installed_by_fontly: dir.join("installed-by-fontly.json"),
            defaults: dir.join("defaults.json"),
            previews: cache.join("previews"),
            backups: dir.join("backups"),
            cache,
            dir,
        }
    }

    /// `%USERPROFILE%\.config\aea\.fontly`
    pub fn from_env() -> Self {
        Self::under_home(&home())
    }

    /// The data folder of the user whose profile is `home`.
    pub fn under_home(home: &std::path::Path) -> Self {
        Self::new(home.join(".config").join("aea").join(".fontly"))
    }
}

/// `%USERPROFILE%` of the user running this process.
pub fn home() -> PathBuf {
    std::env::var_os("USERPROFILE")
        .map(PathBuf::from)
        .unwrap_or_default()
}
