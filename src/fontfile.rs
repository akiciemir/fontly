//! What a font file contains: faces, names, weight, characters.

use serde::{Deserialize, Serialize};

pub const TURKISH: &str = "çğıİöşüÇĞÖŞÜ";

#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
pub struct Face {
    pub index: u32,
    pub family: String,
    pub subfamily: String,
    pub full_name: String,
    pub weight: u16,
    pub italic: bool,
    pub wght_axis: Option<(f32, f32)>,
}

fn name(face: &ttf_parser::Face, id: u16) -> Option<String> {
    let mut found = None;
    for n in face.names() {
        if n.name_id != id || !n.is_unicode() {
            continue;
        }
        if let Some(s) = n.to_string() {
            // Prefer US English, otherwise keep the first readable one.
            if n.language_id == 0x0409 {
                return Some(s);
            }
            found.get_or_insert(s);
        }
    }
    found
}

fn read_face(data: &[u8], index: u32) -> Result<Face, String> {
    use ttf_parser::name_id;
    let face = ttf_parser::Face::parse(data, index).map_err(|e| e.to_string())?;
    let family = name(&face, name_id::TYPOGRAPHIC_FAMILY)
        .or_else(|| name(&face, name_id::FAMILY))
        .ok_or("font has no family name")?;
    let subfamily = name(&face, name_id::TYPOGRAPHIC_SUBFAMILY)
        .or_else(|| name(&face, name_id::SUBFAMILY))
        .unwrap_or_else(|| "Regular".into());
    let full_name =
        name(&face, name_id::FULL_NAME).unwrap_or_else(|| format!("{family} {subfamily}"));
    let wght = ttf_parser::Tag::from_bytes(b"wght");
    let wght_axis = face
        .variation_axes()
        .into_iter()
        .find(|a| a.tag == wght)
        .map(|a| (a.min_value, a.max_value));
    Ok(Face {
        index,
        family,
        subfamily,
        full_name,
        weight: face.weight().to_number(),
        italic: face.is_italic(),
        wght_axis,
    })
}

/// Every face in the file; a collection (TTC) gives one per member.
pub fn read_faces(data: &[u8]) -> Result<Vec<Face>, String> {
    let count = ttf_parser::fonts_in_collection(data).unwrap_or(1);
    (0..count).map(|i| read_face(data, i)).collect()
}

pub fn chars(data: &[u8], index: u32) -> Vec<char> {
    let Ok(face) = ttf_parser::Face::parse(data, index) else {
        return Vec::new();
    };
    let mut out = Vec::new();
    if let Some(cmap) = face.tables().cmap {
        for sub in cmap.subtables.into_iter().filter(|s| s.is_unicode()) {
            sub.codepoints(|cp| {
                if let Some(c) = char::from_u32(cp)
                    && face.glyph_index(c).is_some()
                {
                    out.push(c);
                }
            });
        }
    }
    out.sort_unstable();
    out.dedup();
    out
}

pub fn covers(data: &[u8], index: u32, text: &str) -> bool {
    ttf_parser::Face::parse(data, index)
        .map(|f| text.chars().all(|c| f.glyph_index(c).is_some()))
        .unwrap_or(false)
}

pub fn registry_value_name(full_name: &str) -> String {
    format!("{full_name} (TrueType)")
}

pub fn is_font(data: &[u8]) -> bool {
    read_faces(data).is_ok_and(|f| !f.is_empty())
}

#[cfg(test)]
mod tests {
    use super::*;

    const SAMPLE: &[u8] = include_bytes!("../tests/fixtures/sample.ttf");

    #[test]
    fn reads_sample_family() {
        let faces = read_faces(SAMPLE).unwrap();
        assert_eq!(faces.len(), 1);
        assert_eq!(faces[0].family, "JetBrains Mono");
        assert_eq!(faces[0].wght_axis, Some((100.0, 800.0)));
        assert!(!faces[0].italic);
        assert!(!faces[0].full_name.is_empty());
    }

    #[test]
    fn sample_covers_turkish() {
        assert!(covers(SAMPLE, 0, TURKISH));
        assert!(!covers(SAMPLE, 0, "\u{10FFFD}"));
        let cs = chars(SAMPLE, 0);
        assert!(cs.contains(&'ğ'));
        assert!(cs.windows(2).all(|w| w[0] < w[1]));
    }

    #[test]
    fn garbage_is_not_font() {
        assert!(!is_font(b"<html></html>"));
        assert!(!is_font(&SAMPLE[..100]));
        assert!(is_font(SAMPLE));
        assert!(read_faces(b"nope").is_err());
    }

    #[test]
    fn value_name_format() {
        assert_eq!(
            registry_value_name("JetBrains Mono Bold"),
            "JetBrains Mono Bold (TrueType)"
        );
    }
}
