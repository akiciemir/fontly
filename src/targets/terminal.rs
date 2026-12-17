//! Windows Terminal: `profiles.defaults.font.face`.

pub const PATH: [&str; 4] = ["profiles", "defaults", "font", "face"];

/// Old settings files keep `profiles` as a plain list, which has no `defaults`.
pub fn check_format(text: &str) -> Result<(), String> {
    match crate::jsonc::get(text, &["profiles"]) {
        Some(r) if text[r.clone()].starts_with('[') => Err(
            "Windows Terminal uses an old settings format; open its settings once to update it"
                .into(),
        ),
        _ => Ok(()),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn terminal_old_format_is_error() {
        assert!(check_format("{\"profiles\": [{\"name\": \"x\"}]}").is_err());
        assert!(check_format("{\"profiles\": {\"list\": []}}").is_ok());
        assert!(check_format("{}").is_ok());
    }
}
