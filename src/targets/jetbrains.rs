//! JetBrains IDEs: `options\editor-font.xml`, only the FONT_FAMILY option is touched.

const OPTION: &str = "name=\"FONT_FAMILY\"";

fn escape(s: &str) -> String {
    s.replace('&', "&amp;")
        .replace('"', "&quot;")
        .replace('<', "&lt;")
        .replace('>', "&gt;")
}

fn unescape(s: &str) -> String {
    s.replace("&quot;", "\"")
        .replace("&apos;", "'")
        .replace("&lt;", "<")
        .replace("&gt;", ">")
        .replace("&amp;", "&")
}

/// Byte range of the FONT_FAMILY `<option .../>` element.
fn option_range(xml: &str) -> Option<std::ops::Range<usize>> {
    let at = xml.find(OPTION)?;
    let start = xml[..at].rfind("<option")?;
    let end = at + xml[at..].find("/>")? + 2;
    Some(start..end)
}

/// Byte range of the text inside `value="..."` of that element.
fn value_range(xml: &str) -> Option<std::ops::Range<usize>> {
    let opt = option_range(xml)?;
    let v = opt.start + xml[opt.clone()].find("value=\"")? + 7;
    let end = v + xml[v..opt.end].find('"')?;
    Some(v..end)
}

fn newline(xml: &str) -> &'static str {
    if xml.contains("\r\n") { "\r\n" } else { "\n" }
}

pub fn get_family(xml: &str) -> Option<String> {
    value_range(xml).map(|r| unescape(&xml[r]))
}

/// Refuses a non-empty file it cannot place the option in, so the user's settings are never replaced.
pub fn set_family(xml: Option<&str>, family: &str) -> Result<String, String> {
    let value = escape(family);
    let xml = xml.unwrap_or_default();
    if let Some(r) = value_range(xml) {
        return Ok(format!("{}{value}{}", &xml[..r.start], &xml[r.end..]));
    }
    let nl = newline(xml);
    let line = format!("<option name=\"FONT_FAMILY\" value=\"{value}\" />");
    let component = "<component name=\"DefaultFont\">";
    if let Some(at) = xml.find(component) {
        let at = at + component.len();
        return Ok(format!("{}{nl}    {line}{}", &xml[..at], &xml[at..]));
    }
    let block = format!("  {component}{nl}    {line}{nl}  </component>{nl}");
    if let Some(at) = xml.find("</application>") {
        return Ok(format!("{}{block}{}", &xml[..at], &xml[at..]));
    }
    if !xml.trim().is_empty() {
        return Err("editor-font.xml has an unexpected format; Fontly left it unchanged".into());
    }
    Ok(format!("<application>{nl}{block}</application>{nl}"))
}

pub fn remove_family(xml: &str) -> String {
    let Some(r) = option_range(xml) else {
        return xml.to_string();
    };
    let line_start = xml[..r.start].rfind('\n').map_or(0, |n| n + 1);
    let only_ws_before = xml[line_start..r.start].trim().is_empty();
    let after = &xml[r.end..];
    let rest_len = after.find('\n').map_or(after.len(), |n| n + 1);
    if only_ws_before && after[..rest_len].trim().is_empty() {
        format!("{}{}", &xml[..line_start], &xml[r.end + rest_len..])
    } else {
        format!("{}{}", &xml[..r.start], &xml[r.end..])
    }
}

const EXES: [(&str, &str); 11] = [
    ("intellijidea", "idea64.exe"),
    ("idea", "idea64.exe"),
    ("pycharm", "pycharm64.exe"),
    ("webstorm", "webstorm64.exe"),
    ("rider", "rider64.exe"),
    ("clion", "clion64.exe"),
    ("goland", "goland64.exe"),
    ("phpstorm", "phpstorm64.exe"),
    ("rubymine", "rubymine64.exe"),
    ("datagrip", "datagrip64.exe"),
    ("rustrover", "rustrover64.exe"),
];

pub fn exe_for(product: &str) -> Option<&'static str> {
    let p = product.to_lowercase();
    EXES.iter()
        .find(|(prefix, _)| p.starts_with(prefix))
        .map(|(_, exe)| *exe)
}

/// The IDE writes this file on exit, so it must be closed first.
pub fn ide_running(product: &str) -> bool {
    use windows_sys::Win32::Foundation::{CloseHandle, INVALID_HANDLE_VALUE};
    use windows_sys::Win32::System::Diagnostics::ToolHelp::{
        CreateToolhelp32Snapshot, PROCESSENTRY32W, Process32FirstW, Process32NextW,
        TH32CS_SNAPPROCESS,
    };
    let Some(exe) = exe_for(product) else {
        return false;
    };
    let snap = unsafe { CreateToolhelp32Snapshot(TH32CS_SNAPPROCESS, 0) };
    if snap == INVALID_HANDLE_VALUE {
        return false;
    }
    let mut entry: PROCESSENTRY32W = unsafe { std::mem::zeroed() };
    entry.dwSize = std::mem::size_of::<PROCESSENTRY32W>() as u32;
    let mut found = false;
    let mut ok = unsafe { Process32FirstW(snap, &mut entry) } != 0;
    while ok {
        let len = entry
            .szExeFile
            .iter()
            .position(|&c| c == 0)
            .unwrap_or(entry.szExeFile.len());
        if String::from_utf16_lossy(&entry.szExeFile[..len]).eq_ignore_ascii_case(exe) {
            found = true;
            break;
        }
        ok = unsafe { Process32NextW(snap, &mut entry) } != 0;
    }
    unsafe { CloseHandle(snap) };
    found
}

#[cfg(test)]
mod tests {
    use super::*;

    const XML: &str = include_str!("../../tests/fixtures/editor-font.xml");

    #[test]
    fn fixture_roundtrip() {
        assert_eq!(get_family(XML).as_deref(), Some("Consolas"));
        let out = set_family(Some(XML), "Fira Code").unwrap();
        assert_eq!(get_family(&out).as_deref(), Some("Fira Code"));
        assert_eq!(
            out,
            XML.replace("value=\"Consolas\"", "value=\"Fira Code\"")
        );
        assert!(out.contains("SECONDARY_FONT_FAMILY\" value=\"JetBrains Mono\""));
    }

    #[test]
    fn create_when_missing() {
        let out = set_family(None, "X").unwrap();
        assert_eq!(get_family(&out).as_deref(), Some("X"));
        assert!(out.contains("<component name=\"DefaultFont\">"));
        let no_option = "<application>\n  <component name=\"DefaultFont\">\n    <option name=\"FONT_SIZE\" value=\"14\" />\n  </component>\n</application>\n";
        let out = set_family(Some(no_option), "X").unwrap();
        assert_eq!(get_family(&out).as_deref(), Some("X"));
        assert_eq!(remove_family(&out), no_option);
        assert!(set_family(Some("  \n"), "X").is_ok());
    }

    #[test]
    fn unknown_format_is_refused() {
        assert!(set_family(Some("<application"), "X").is_err());
        assert!(set_family(Some("<other>\n</other>\n"), "X").is_err());
    }

    #[test]
    fn remove_restores_fixture_without_option() {
        let out = remove_family(XML);
        assert_eq!(get_family(&out), None);
        assert!(!out.contains("value=\"Consolas\""));
        assert!(out.contains("SECONDARY_FONT_FAMILY"));
    }

    #[test]
    fn escapes_ampersand() {
        let out = set_family(None, "A & \"B\"").unwrap();
        assert!(out.contains("value=\"A &amp; &quot;B&quot;\""));
        assert_eq!(get_family(&out).as_deref(), Some("A & \"B\""));
    }

    #[test]
    fn exe_names() {
        assert_eq!(exe_for("PyCharm2025.3"), Some("pycharm64.exe"));
        assert_eq!(exe_for("PyCharmCE2025.3"), Some("pycharm64.exe"));
        assert_eq!(exe_for("IntelliJIdea2025.3"), Some("idea64.exe"));
        assert_eq!(exe_for("Rider2026.3"), Some("rider64.exe"));
        assert_eq!(exe_for("Toolbox"), None);
    }
}
