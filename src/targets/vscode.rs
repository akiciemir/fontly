//! VS Code keeps a fallback list; the chosen font goes to the front.

pub const EDITOR_KEY: &str = "editor.fontFamily";
pub const TERMINAL_KEY: &str = "terminal.integrated.fontFamily";

pub fn prepend(list: &str, family: &str) -> String {
    let want = family.to_lowercase();
    let rest = list
        .split(',')
        .map(str::trim)
        .filter(|f| !f.is_empty())
        .filter(|f| f.trim_matches(['\'', '"']).trim().to_lowercase() != want);
    std::iter::once(format!("'{family}'"))
        .chain(rest.map(String::from))
        .collect::<Vec<_>>()
        .join(", ")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn prepend_moves_existing_to_front() {
        assert_eq!(
            prepend("Consolas, 'JetBrains Mono', monospace", "JetBrains Mono"),
            "'JetBrains Mono', Consolas, monospace"
        );
        assert_eq!(
            prepend("\"jetbrains mono\",Consolas", "JetBrains Mono"),
            "'JetBrains Mono', Consolas"
        );
    }

    #[test]
    fn prepend_into_empty_list() {
        assert_eq!(prepend("", "JetBrains Mono"), "'JetBrains Mono'");
        assert_eq!(prepend(" , ", "JetBrains Mono"), "'JetBrains Mono'");
    }
}
