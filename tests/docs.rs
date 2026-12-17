//! The READMEs name the real data files and link to each other.

#[test]
fn readmes_match_the_code() {
    for (readme, other) in [
        (include_str!("../README.md"), "README.tr.md"),
        (include_str!("../README.tr.md"), "README.md"),
    ] {
        assert!(readme.contains(&format!("\"{other}\"")), "{other}");
        for file in [
            "settings.json",
            "installed-by-fontly.json",
            "defaults.json",
            "cache\\",
            "backups\\",
        ] {
            assert!(
                readme.contains(&format!("%USERPROFILE%\\.config\\aea\\.fontly\\{file}")),
                "{file}"
            );
        }
        #[cfg(feature = "system-font")]
        assert!(readme.contains(fontly::sysfont::REG_FILE));
        assert!(readme.contains(fontly::store::PANGRAM));
    }
}

#[test]
fn license_is_gpl3() {
    let license = include_str!("../LICENSE.md");
    assert!(license.contains("GNU GENERAL PUBLIC LICENSE"));
    assert!(license.contains("Version 3, 29 June 2007"));
    assert!(include_str!("../CONTRIBUTING.md").contains("GPL-3.0"));
}
