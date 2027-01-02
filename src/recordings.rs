//! Session recordings on disk: finding, listing and cleaning up the files termshare made.
//! They are asciicast v2: a header line, then one JSON line per piece of output.

use crate::hub::recordings_dir;
use serde::Serialize;
use std::fs::File;
use std::io::{BufRead, BufReader, Read, Seek, SeekFrom};
use std::path::{Path, PathBuf};
use std::time::Duration;

/// Most recordings shown in the list, newest first.
const MOST: usize = 200;

#[derive(Serialize, ts_rs::TS, Clone, Debug, PartialEq)]
#[ts(export)]
pub struct Recording {
    pub file: String,
    pub name: String,
    /// Milliseconds since 1970.
    #[ts(type = "number")]
    pub started: i64,
    pub seconds: f64,
}

#[derive(serde::Deserialize)]
struct Header {
    version: u32,
    timestamp: i64,
    title: String,
}

/// Names look like 20270102-030500-4-web_01.cast. Nothing else is ever listed, read or deleted.
fn named_by_us(file: &str) -> bool {
    let Some(stem) = file.strip_suffix(".cast") else { return false };
    let digits = |s: &str, n: usize| s.len() == n && s.bytes().all(|b| b.is_ascii_digit());
    match stem.splitn(4, '-').collect::<Vec<_>>()[..] {
        [day, time, id, title] => digits(day, 8) && digits(time, 6) && digits(id, id.len().max(1)) && title.chars().all(|c| c.is_alphanumeric() || c == '_'),
        _ => false,
    }
}

fn header(path: &Path) -> Option<Header> {
    if !std::fs::symlink_metadata(path).ok()?.is_file() {
        return None;
    }
    let mut line = String::new();
    BufReader::new(File::open(path).ok()?.take(4096)).read_line(&mut line).ok()?;
    serde_json::from_str(&line).ok().filter(|h: &Header| h.version == 2)
}

/// Path of a recording the page asks for by name.
pub fn path_of(file: &str) -> Option<PathBuf> {
    let path = recordings_dir().join(file);
    (named_by_us(file) && header(&path).is_some()).then_some(path)
}

/// Time of the last event, read from the end of the file.
fn seconds(path: &Path) -> Option<f64> {
    let mut f = File::open(path).ok()?;
    let from = f.metadata().ok()?.len().saturating_sub(64 * 1024);
    f.seek(SeekFrom::Start(from)).ok()?;
    let mut tail = vec![];
    f.read_to_end(&mut tail).ok()?;
    tail.rsplit(|b| *b == b'\n').find_map(|l| serde_json::from_slice::<(f64, String, String)>(l).ok()).map(|e| e.0)
}

fn files(dir: &Path) -> Vec<String> {
    let names = std::fs::read_dir(dir).into_iter().flatten().flatten().filter_map(|e| e.file_name().into_string().ok());
    let mut all: Vec<String> = names.filter(|n| named_by_us(n)).collect();
    all.sort_unstable_by(|a, b| b.cmp(a));
    all
}

pub fn list(dir: &Path) -> Vec<Recording> {
    let one = |file: String| {
        let path = dir.join(&file);
        let h = header(&path)?;
        Some(Recording { name: crate::timeline::plain(&h.title), started: h.timestamp * 1000, seconds: seconds(&path).unwrap_or(0.0), file })
    };
    files(dir).into_iter().filter_map(one).take(MOST).collect()
}

/// Recordings last written to more than `days` days ago, without those still in use.
pub fn old(dir: &Path, days: u32, in_use: &[PathBuf]) -> Vec<PathBuf> {
    let limit = Duration::from_secs(days as u64 * 24 * 60 * 60);
    let is_old = |p: &PathBuf| std::fs::metadata(p).and_then(|m| m.modified()).ok().and_then(|t| t.elapsed().ok()).is_some_and(|age| age > limit);
    files(dir).into_iter().map(|f| dir.join(f)).filter(|p| !in_use.contains(p) && is_old(p) && header(p).is_some()).collect()
}

/// Delete what is older than the days set by the user.
pub fn clean_up(hub: &crate::hub::Hub) {
    let days = hub.settings.lock().unwrap_or_else(|e| e.into_inner()).keep_recordings_days;
    let Some(days) = days.filter(|d| *d > 0) else { return };
    for path in old(&recordings_dir(), days, &hub.recording_now()) {
        if let Err(e) = std::fs::remove_file(&path) {
            crate::settings::log_error(format!("could not delete the old recording {}: {e}", path.display()));
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const HEAD: &str = r#"{"version":2,"width":80,"height":24,"timestamp":1700000000,"title":"web-01"}"#;

    fn folder(name: &str) -> PathBuf {
        let dir = crate::settings::data_dir().join(name);
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        dir
    }
    fn write(dir: &Path, file: &str, text: &str, days_ago: u64) -> PathBuf {
        let path = dir.join(file);
        std::fs::write(&path, text).unwrap();
        let at = std::time::SystemTime::now() - Duration::from_secs(days_ago * 86_400);
        File::options().write(true).open(&path).unwrap().set_modified(at).unwrap();
        path
    }

    #[test]
    fn only_our_own_old_files_are_cleaned_up() {
        let dir = folder("clean");
        let old_one = write(&dir, "20260101-100000-1-web_01.cast", HEAD, 40);
        let in_use = write(&dir, "20260101-100000-2-web_02.cast", HEAD, 40);
        write(&dir, "20260101-100000-3-new.cast", HEAD, 10);
        write(&dir, "holiday.cast", HEAD, 400);
        write(&dir, "20260101-100000-4-notes.cast", "my own notes", 400);
        write(&dir, "20260101-100000-5-x.cast.bak", HEAD, 400);
        std::fs::create_dir(dir.join("20260101-100000-6-folder.cast")).unwrap();
        assert_eq!(old(&dir, 30, &[in_use]), [old_one]);
    }

    #[test]
    fn names_cannot_leave_the_folder() {
        assert!(named_by_us("20260101-100000-12-Größe_1.cast") && named_by_us("20260101-100000-1-.cast"));
        for bad in ["../20260101-100000-1-x.cast", "20260101-100000-1-..\\x.cast", "20260101-100000-1-a:b.cast", "20260101-100000--x.cast", "token", "x.cast"] {
            assert!(!named_by_us(bad), "{bad}");
        }
    }

    #[test]
    fn the_list_is_newest_first_with_lengths() {
        let dir = folder("list");
        write(&dir, "20260101-100000-1-a.cast", &format!("{HEAD}\n[0.5,\"o\",\"hi\"]\n[61.25,\"o\",\"bye\"]\n[99"), 0);
        write(&dir, "20260102-100000-1-b.cast", HEAD, 0);
        let got = list(&dir);
        assert_eq!(got.iter().map(|r| r.seconds).collect::<Vec<_>>(), [0.0, 61.25]);
        assert_eq!((got[1].name.as_str(), got[1].started), ("web-01", 1_700_000_000_000));
    }
}
