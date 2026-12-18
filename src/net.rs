//! Blocking HTTP on worker threads. Downloads land in `.part` and only become real after validation.

use std::fs;
use std::io::{Read, Write};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::Duration;

fn agent(timeout: Option<Duration>) -> ureq::Agent {
    ureq::Agent::config_builder()
        .timeout_global(timeout)
        .timeout_connect(Some(Duration::from_secs(20)))
        // A dropped connection fails here instead of hanging the job (and its Cancel) forever.
        .timeout_per_read(Some(Duration::from_secs(30)))
        .build()
        .into()
}

pub fn get_text(url: &str) -> Result<String, String> {
    agent(Some(Duration::from_secs(20)))
        .get(url)
        .header("User-Agent", "fontly")
        .call()
        .map_err(|e| format!("{url}: {e}"))?
        .body_mut()
        .with_config()
        .limit(16 * 1024 * 1024)
        .read_to_string()
        .map_err(|e| format!("{url}: {e}"))
}

pub fn download(
    url: &str,
    dest: &Path,
    validate: fn(&[u8]) -> bool,
    progress: &dyn Fn(u64, Option<u64>),
    cancel: &AtomicBool,
) -> Result<(), String> {
    let part = part_path(dest);
    if let Some(dir) = dest.parent() {
        fs::create_dir_all(dir).map_err(|e| e.to_string())?;
    }
    let result = (|| {
        let mut resp = agent(None)
            .get(url)
            .header("User-Agent", "fontly")
            .call()
            .map_err(|e| format!("{url}: {e}"))?;
        let total = resp.body().content_length();
        let mut reader = resp.body_mut().with_config().limit(u64::MAX).reader();
        let mut file = fs::File::create(&part).map_err(|e| e.to_string())?;
        let mut buf = vec![0u8; 64 * 1024];
        let mut done = 0u64;
        loop {
            if cancel.load(Ordering::Relaxed) {
                return Err("cancelled".to_string());
            }
            let n = reader.read(&mut buf).map_err(|e| format!("{url}: {e}"))?;
            if n == 0 {
                break;
            }
            file.write_all(&buf[..n]).map_err(|e| e.to_string())?;
            done += n as u64;
            progress(done, total);
        }
        check_length(done, total)
    })();
    if let Err(e) = result {
        let _ = fs::remove_file(&part);
        return Err(e);
    }
    finish_part(&part, dest, validate)
}

/// A body shorter than its Content-Length was cut off, even if it still parses.
pub fn check_length(done: u64, total: Option<u64>) -> Result<(), String> {
    match total {
        Some(t) if done != t => Err(format!("download stopped after {done} of {t} bytes")),
        _ => Ok(()),
    }
}

/// True for an error from `get_text`/`download` that is an HTTP 404, not a network failure.
pub fn is_not_found(err: &str) -> bool {
    // ureq formats a status error as "http status: 404".
    err.ends_with("http status: 404")
}

pub fn part_path(dest: &Path) -> PathBuf {
    let mut p = dest.as_os_str().to_owned();
    p.push(".part");
    PathBuf::from(p)
}

/// A file that fails `validate` is deleted, never renamed, so half a download is never installed.
pub fn finish_part(part: &Path, dest: &Path, validate: fn(&[u8]) -> bool) -> Result<(), String> {
    let ok = fs::read(part).map(|d| validate(&d)).unwrap_or(false);
    if !ok {
        let _ = fs::remove_file(part);
        return Err(format!(
            "{}: download is incomplete or not the expected file",
            dest.display()
        ));
    }
    fs::rename(part, dest).map_err(|e| e.to_string())
}

pub fn is_zip(data: &[u8]) -> bool {
    data.starts_with(b"PK\x03\x04") && zip::ZipArchive::new(std::io::Cursor::new(data)).is_ok()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::fontfile::is_font;
    use std::fs;

    const SAMPLE: &[u8] = include_bytes!("../tests/fixtures/sample.ttf");

    #[test]
    fn not_found_is_only_404() {
        let url = "https://x/METADATA.pb";
        let e404 = format!("{url}: {}", ureq::Error::StatusCode(404));
        assert!(is_not_found(&e404));
        assert!(!is_not_found(&format!(
            "{url}: {}",
            ureq::Error::StatusCode(500)
        )));
        assert!(!is_not_found(&format!(
            "{url}: {}",
            ureq::Error::HostNotFound
        )));
    }

    #[test]
    fn short_body_is_error() {
        assert!(check_length(100, Some(100)).is_ok());
        assert!(check_length(100, None).is_ok());
        assert!(check_length(60, Some(100)).is_err());
    }

    #[test]
    fn good_part_is_renamed() {
        let tmp = tempfile::tempdir().unwrap();
        let dest = tmp.path().join("a.ttf");
        fs::write(part_path(&dest), SAMPLE).unwrap();
        finish_part(&part_path(&dest), &dest, is_font).unwrap();
        assert_eq!(fs::read(&dest).unwrap(), SAMPLE);
        assert!(!part_path(&dest).exists());
    }

    #[test]
    fn bad_part_is_removed_not_renamed() {
        let tmp = tempfile::tempdir().unwrap();
        let dest = tmp.path().join("a.ttf");
        fs::write(part_path(&dest), &SAMPLE[..100]).unwrap();
        assert!(finish_part(&part_path(&dest), &dest, is_font).is_err());
        assert!(!dest.exists());
        assert!(!part_path(&dest).exists());
    }

    #[test]
    fn zip_validator_rejects_html() {
        assert!(!is_zip(b"<html>rate limited</html>"));
        assert!(!is_zip(b"PK\x03\x04broken"));
        let mut buf = std::io::Cursor::new(Vec::new());
        let mut w = zip::ZipWriter::new(&mut buf);
        w.start_file("a.ttf", zip::write::SimpleFileOptions::default())
            .unwrap();
        std::io::Write::write_all(&mut w, b"x").unwrap();
        w.finish().unwrap();
        assert!(is_zip(buf.get_ref()));
    }
}
