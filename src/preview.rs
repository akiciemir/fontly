//! Preview lines are drawn on the CPU with ab_glyph and handed to egui as textures,
//! so preview fonts never enter egui's own font atlas.

use std::collections::HashMap;
use std::hash::Hash;
use std::path::{Path, PathBuf};
use std::sync::mpsc::{Receiver, Sender, channel};
use std::sync::{Arc, Mutex};

pub const MAX_WIDTH: usize = 4096;
pub const TEXTURE_CAP: usize = 200;
pub const FONT_FILE_CAP: usize = 32;
/// CJK fonts reach tens of MB each, so the file cache is also capped by size.
pub const FONT_FILE_BYTES: usize = 128 * 1024 * 1024;

#[derive(Clone, Debug, PartialEq)]
pub struct Line {
    pub width: usize,
    pub height: usize,
    pub rgba: Vec<u8>,
}

#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub struct Key {
    pub font: String,
    pub index: u32,
    pub text: String,
    pub px_bits: u32,
    pub wght_bits: u32,
}

impl Key {
    pub fn new(font: &str, index: u32, text: &str, px: f32, wght: Option<f32>) -> Self {
        Self {
            font: font.to_string(),
            index,
            text: text.to_string(),
            px_bits: px.to_bits(),
            wght_bits: wght.map_or(0, f32::to_bits),
        }
    }
}

/// One line, glyph by glyph (no shaping). Each character comes from the first font in `fonts`
/// that has it; a character none of them has is drawn as a hollow box.
pub fn render(
    fonts: &[(&[u8], u32)],
    text: &str,
    px: f32,
    wght: Option<f32>,
    color: [u8; 4],
) -> Result<Line, String> {
    use ab_glyph::{Font, FontRef, GlyphId, PxScale, ScaleFont, VariableFont, point};
    let mut parsed = Vec::new();
    for (data, index) in fonts {
        let mut f = FontRef::try_from_slice_and_index(data, *index).map_err(|e| e.to_string())?;
        if let Some(w) = wght {
            f.set_variation(b"wght", w);
        }
        parsed.push(f);
    }
    let first = parsed.first().ok_or("no font")?;
    let scale = PxScale::from(px);
    let ascent = first.as_scaled(scale).ascent();
    let height = (ascent - first.as_scaled(scale).descent()).ceil().max(1.0) as usize;
    let mut glyphs = Vec::new();
    let mut boxes = Vec::new();
    let mut x = 0.0f32;
    for c in text.chars() {
        let found = parsed.iter().enumerate().find_map(|(n, f)| {
            let id = f.glyph_id(c);
            (id != GlyphId(0)).then_some((n, id))
        });
        match found {
            Some((n, id)) => {
                glyphs.push((n, id.with_scale_and_position(scale, point(x, ascent))));
                x += parsed[n].as_scaled(scale).h_advance(id);
            }
            None if c.is_whitespace() => x += first.as_scaled(scale).h_advance(first.glyph_id(' ')),
            None => {
                let adv = first.as_scaled(scale).h_advance(GlyphId(0)).max(px * 0.5);
                boxes.push((x, adv));
                x += adv;
            }
        }
    }
    let width = (x.ceil() as usize).clamp(1, MAX_WIDTH);
    let mut alpha = vec![0f32; width * height];
    let mut plot = |px: i32, py: i32, a: f32| {
        if px >= 0 && py >= 0 && (px as usize) < width && (py as usize) < height {
            let cell = &mut alpha[py as usize * width + px as usize];
            *cell = cell.max(a);
        }
    };
    for (n, g) in glyphs {
        if let Some(og) = parsed[n].outline_glyph(g) {
            let b = og.px_bounds();
            og.draw(|gx, gy, a| plot(b.min.x as i32 + gx as i32, b.min.y as i32 + gy as i32, a));
        }
    }
    for (bx, adv) in boxes {
        let (l, r) = (bx.round() as i32 + 1, (bx + adv).round() as i32 - 2);
        let (t, btm) = (
            (ascent - px * 0.7).round() as i32,
            ascent.round() as i32 - 1,
        );
        for xx in l..=r {
            plot(xx, t, 1.0);
            plot(xx, btm, 1.0);
        }
        for yy in t..=btm {
            plot(l, yy, 1.0);
            plot(r, yy, 1.0);
        }
    }
    let mut rgba = Vec::with_capacity(width * height * 4);
    for a in alpha {
        let a = (a.clamp(0.0, 1.0) * f32::from(color[3])).round() as u8;
        rgba.extend_from_slice(&[color[0], color[1], color[2], a]);
    }
    Ok(Line {
        width,
        height,
        rgba,
    })
}

pub struct Lru<K, V> {
    cap: usize,
    tick: u64,
    map: HashMap<K, (V, u64)>,
}

impl<K: Hash + Eq + Clone, V> Lru<K, V> {
    pub fn new(cap: usize) -> Self {
        Self {
            cap: cap.max(1),
            tick: 0,
            map: HashMap::new(),
        }
    }

    pub fn get(&mut self, k: &K) -> Option<&V> {
        self.tick += 1;
        let tick = self.tick;
        self.map.get_mut(k).map(|(v, t)| {
            *t = tick;
            &*v
        })
    }

    pub fn put(&mut self, k: K, v: V) {
        self.tick += 1;
        self.map.insert(k, (v, self.tick));
        while self.map.len() > self.cap && self.pop_oldest() {}
    }

    /// Drops the least recently used entry; false when empty.
    fn pop_oldest(&mut self) -> bool {
        let oldest = self
            .map
            .iter()
            .min_by_key(|(_, (_, t))| *t)
            .map(|(k, _)| k.clone());
        oldest.is_some_and(|o| self.map.remove(&o).is_some())
    }

    pub fn len(&self) -> usize {
        self.map.len()
    }

    pub fn is_empty(&self) -> bool {
        self.map.is_empty()
    }
}

/// Font files read on demand; only the most recently used stay in memory, capped by count and size.
pub struct FontFiles {
    lru: Lru<PathBuf, Arc<[u8]>>,
    max_bytes: usize,
}

impl Default for FontFiles {
    fn default() -> Self {
        Self::new(FONT_FILE_CAP, FONT_FILE_BYTES)
    }
}

impl FontFiles {
    pub fn new(cap: usize, max_bytes: usize) -> Self {
        Self {
            lru: Lru::new(cap),
            max_bytes,
        }
    }

    pub fn load(&mut self, path: &Path) -> std::io::Result<Arc<[u8]>> {
        if let Some(d) = self.lru.get(&path.to_path_buf()) {
            return Ok(d.clone());
        }
        let data: Arc<[u8]> = std::fs::read(path)?.into();
        self.lru.put(path.to_path_buf(), data.clone());
        // The newest file always stays, even when it alone is over the limit.
        while self.lru.len() > 1 && self.bytes() > self.max_bytes && self.lru.pop_oldest() {}
        Ok(data)
    }

    fn bytes(&self) -> usize {
        self.lru.map.values().map(|(d, _)| d.len()).sum()
    }
}

type Done = Arc<Mutex<Vec<(Key, Result<Line, String>)>>>;
type Job = (Key, Vec<(PathBuf, u32)>, Option<f32>, [u8; 4]);

/// One background thread that draws preview lines; results are collected with `poll`.
pub struct Worker {
    tx: Sender<Job>,
    done: Done,
}

impl Worker {
    pub fn spawn(ctx: egui::Context) -> Self {
        let (tx, rx): (Sender<Job>, Receiver<Job>) = channel();
        let done = Arc::new(Mutex::new(Vec::new()));
        let out = done.clone();
        std::thread::spawn(move || {
            // Files are read here, never on the UI thread.
            let mut files = FontFiles::default();
            while let Ok((key, paths, wght, color)) = rx.recv() {
                let px = f32::from_bits(key.px_bits);
                let line = paths
                    .iter()
                    .map(|(p, i)| files.load(p).map(|d| (d, *i)))
                    .collect::<std::io::Result<Vec<_>>>()
                    .map_err(|e| e.to_string())
                    .and_then(|fonts| {
                        let refs: Vec<(&[u8], u32)> =
                            fonts.iter().map(|(d, i)| (&d[..], *i)).collect();
                        render(&refs, &key.text, px, wght, color)
                    });
                if let Ok(mut v) = out.lock() {
                    v.push((key, line));
                }
                ctx.request_repaint();
            }
        });
        Self { tx, done }
    }

    /// `fonts` is a fallback chain: each character comes from the first font that has it.
    pub fn request(&self, key: Key, fonts: Vec<(PathBuf, u32)>, wght: Option<f32>, color: [u8; 4]) {
        let _ = self.tx.send((key, fonts, wght, color));
    }

    pub fn poll(&self) -> Vec<(Key, Result<Line, String>)> {
        self.done
            .lock()
            .map(|mut v| std::mem::take(&mut *v))
            .unwrap_or_default()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const SAMPLE: &[u8] = include_bytes!("../tests/fixtures/sample.ttf");
    const EXT: &[u8] = include_bytes!("../tests/fixtures/latin-ext.ttf");
    const WHITE: [u8; 4] = [255, 255, 255, 255];

    fn alpha(l: &Line, x: usize, y: usize) -> u8 {
        l.rgba[(y * l.width + x) * 4 + 3]
    }

    fn ink(l: &Line) -> u64 {
        l.rgba.chunks(4).map(|p| u64::from(p[3])).sum()
    }

    #[test]
    fn renders_nonempty() {
        let l = render(&[(SAMPLE, 0)], "Ağ", 32.0, None, WHITE).unwrap();
        assert!(l.width > 0 && l.height > 0);
        assert_eq!(l.rgba.len(), l.width * l.height * 4);
        assert!(ink(&l) > 0);
        assert!(render(&[(b"nope", 0)], "A", 32.0, None, WHITE).is_err());
    }

    #[test]
    fn missing_glyph_draws_box() {
        let l = render(&[(SAMPLE, 0)], "\u{10FFFD}", 40.0, None, WHITE).unwrap();
        let mid = l.height * 2 / 3;
        assert!(alpha(&l, 1, mid) > 0, "left edge of the box");
        assert_eq!(alpha(&l, l.width / 2, mid), 0, "box is hollow");
    }

    #[test]
    fn wght_changes_ink() {
        let thin = render(&[(SAMPLE, 0)], "Hamburgefonts", 32.0, Some(100.0), WHITE).unwrap();
        let bold = render(&[(SAMPLE, 0)], "Hamburgefonts", 32.0, Some(800.0), WHITE).unwrap();
        assert!(
            ink(&bold) > ink(&thin) * 3 / 2,
            "thin {} bold {}",
            ink(&thin),
            ink(&bold)
        );
    }

    #[test]
    fn width_is_capped() {
        let long = "W".repeat(2000);
        let l = render(&[(SAMPLE, 0)], &long, 48.0, None, WHITE).unwrap();
        assert_eq!(l.width, MAX_WIDTH);
    }

    #[test]
    fn falls_back_to_next_font() {
        assert!(!crate::fontfile::covers(EXT, 0, "a"));
        assert!(crate::fontfile::covers(EXT, 0, "ğ"));
        let ext_only = render(&[(EXT, 0)], "aaağ", 40.0, None, WHITE).unwrap();
        let both = render(&[(EXT, 0), (SAMPLE, 0)], "aaağ", 40.0, None, WHITE).unwrap();
        let full = render(&[(SAMPLE, 0)], "aaağ", 40.0, None, WHITE).unwrap();
        // Without the fallback the "a"s are boxes; with it the line matches the complete font.
        assert_ne!(ext_only.rgba, both.rgba);
        let (b, f) = (ink(&both) as f64, ink(&full) as f64);
        assert!(
            (b - f).abs() / f < 0.05,
            "both {b} full {f} ext {}",
            ink(&ext_only)
        );
    }

    #[test]
    fn font_files_capped_by_bytes() {
        let tmp = tempfile::tempdir().unwrap();
        let p: Vec<PathBuf> = (0..3)
            .map(|i| tmp.path().join(format!("{i}.ttf")))
            .collect();
        for f in &p {
            std::fs::write(f, [0u8; 100]).unwrap();
        }
        let mut files = FontFiles::new(10, 250);
        for f in &p {
            files.load(f).unwrap();
        }
        assert_eq!(files.lru.len(), 2);
        assert!(files.bytes() <= 250);
        let mut tiny = FontFiles::new(10, 50);
        tiny.load(&p[0]).unwrap();
        assert_eq!(tiny.lru.len(), 1, "newest stays even when over the limit");
    }

    #[test]
    fn lru_evicts_oldest() {
        let mut lru = Lru::new(2);
        lru.put(1, "a");
        lru.put(2, "b");
        assert_eq!(lru.get(&1), Some(&"a"));
        lru.put(3, "c");
        assert_eq!(lru.get(&2), None);
        assert_eq!(lru.get(&1), Some(&"a"));
        assert_eq!(lru.get(&3), Some(&"c"));
        assert_eq!(lru.len(), 2);
    }
}
