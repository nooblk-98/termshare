//! In-app updates: ask GitHub for the latest release, download the per-user
//! installer, check it and run it. The running app renames its own exe (Windows lets
//! a running exe be renamed), so Setup can write the new `termshare.exe` while
//! the current process keeps running with its live sessions. The new version
//! starts the next time the user opens termshare.
//!
//! HTTP goes through `curl` (bundled with Windows 10 and later), so the app
//! does not need a TLS stack of its own.
//!
//! Debug builds never reach the network and never replace anything, see `rehearsal`.

use sha2::{Digest, Sha256};
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::Duration;

pub const REPO: &str = "nooblk-98/termshare";
pub const CURRENT: &str = env!("CARGO_PKG_VERSION");

/// A newer version and where its installer is.
#[derive(Clone, Debug, PartialEq)]
pub struct Update {
    pub version: String,
    pub url: String,
    pub size: u64,
}

#[cfg(windows)]
const CURL: &str = "curl.exe";
#[cfg(not(windows))]
const CURL: &str = "curl";

#[cfg(windows)]
pub fn hide_console(cmd: &mut Command) {
    use std::os::windows::process::CommandExt;
    const CREATE_NO_WINDOW: u32 = 0x0800_0000;
    cmd.creation_flags(CREATE_NO_WINDOW);
}

#[cfg(not(windows))]
pub fn hide_console(_cmd: &mut Command) {}

/// curl that talks HTTPS only, also after a redirect.
pub(crate) fn curl() -> Command {
    let mut cmd = Command::new(CURL);
    cmd.args(["-sS", "--proto", "=https", "--proto-redir", "=https", "-A"]).arg(format!("termshare/{CURRENT}"));
    hide_console(&mut cmd);
    cmd
}

fn curl_error(out: &std::process::Output) -> String {
    let err = String::from_utf8_lossy(&out.stderr);
    let line = err.lines().rev().find(|l| !l.trim().is_empty()).unwrap_or("network error").trim();
    format!("Network request failed ({line})")
}

/// GET a text URL. Returns (HTTP status, body).
fn http_get(url: &str) -> Result<(u16, Vec<u8>), String> {
    let mut cmd = curl();
    cmd.args(["-L", "--max-time", "30", "-w", "\n%{http_code}"]).arg(url);
    let out = cmd.output().map_err(|e| format!("Could not run curl: {e}"))?;
    if !out.status.success() {
        return Err(curl_error(&out));
    }
    let stdout = out.stdout;
    let text = String::from_utf8_lossy(&stdout);
    let (body, code) = match text.rsplit_once('\n') {
        Some((b, c)) => (b.as_bytes().to_vec(), c.trim().parse::<u16>().unwrap_or(0)),
        None => (stdout, 0),
    };
    Ok((code, body))
}

/// The newest release, if it is newer than this app.
pub fn latest() -> Result<Option<Update>, String> {
    if cfg!(debug_assertions) {
        return rehearsal::latest();
    }
    let url = format!("https://api.github.com/repos/{REPO}/releases/latest");
    let (status, body) = http_get(&url)?;
    match status {
        200 => parse_release(&body, CURRENT),
        404 => Err("GitHub returned 404. The release feed was not found.".into()),
        401 | 403 => Err(format!("GitHub refused the request (HTTP {status}).")),
        other => Err(format!("GitHub returned HTTP {other}.")),
    }
}

#[derive(serde::Deserialize)]
struct Release {
    tag_name: String,
    #[serde(default)]
    draft: bool,
    #[serde(default)]
    prerelease: bool,
    #[serde(default)]
    assets: Vec<Asset>,
}

#[derive(serde::Deserialize)]
struct Asset {
    name: String,
    browser_download_url: String,
    #[serde(default)]
    size: u64,
}

/// Compare the GitHub release with `current`. None when there is nothing newer to install.
fn parse_release(body: &[u8], current: &str) -> Result<Option<Update>, String> {
    let rel: Release = serde_json::from_slice(body).map_err(|e| format!("Unexpected GitHub reply ({e})"))?;
    if rel.draft || rel.prerelease {
        return Ok(None);
    }
    let version = rel.tag_name.trim().trim_start_matches(['v', 'V']).to_string();
    let Some(latest) = parse_semver(&version) else {
        return Err(format!("Unexpected release tag \"{}\"", rel.tag_name));
    };
    let now = parse_semver(current).unwrap_or((0, 0, 0));
    if !is_newer(latest, now) {
        return Ok(None);
    }
    let wanted = format!("termshare-setup-{version}.exe");
    let asset = rel
        .assets
        .iter()
        .find(|a| a.name == wanted)
        .or_else(|| rel.assets.iter().find(|a| a.name.starts_with("termshare-setup-") && a.name.ends_with(".exe")));
    let Some(asset) = asset else {
        return Err("The latest release has no Windows installer.".into());
    };
    if !is_release_asset_url(&asset.browser_download_url) {
        return Err("The release has an unexpected download link.".into());
    }
    Ok(Some(Update { version, url: asset.browser_download_url.clone(), size: asset.size }))
}

fn parse_semver(v: &str) -> Option<(u64, u64, u64)> {
    let core = v.split(['-', '+']).next()?;
    let mut it = core.split('.');
    let a = it.next()?.parse().ok()?;
    let b = it.next()?.parse().ok()?;
    let c = it.next().unwrap_or("0").parse().ok()?;
    if it.next().is_some() {
        return None;
    }
    Some((a, b, c))
}

fn is_newer(latest: (u64, u64, u64), current: (u64, u64, u64)) -> bool {
    latest > current
}

fn is_release_asset_url(url: &str) -> bool {
    url.starts_with(&format!("https://github.com/{REPO}/releases/download/"))
}

/// Download the installer. `progress` hears how many bytes have arrived.
pub fn download(u: &Update, progress: impl Fn(u64)) -> Result<PathBuf, String> {
    if cfg!(debug_assertions) {
        return rehearsal::download(u, progress);
    }
    if parse_semver(&u.version).is_none() || !is_release_asset_url(&u.url) {
        return Err("The release has an unexpected download link.".into());
    }
    let dir = std::env::temp_dir().join("termshare-update");
    std::fs::create_dir_all(&dir).map_err(|e| format!("Could not create the temp folder: {e}"))?;
    let path = dir.join(format!("termshare-setup-{}.exe", u.version));
    let _ = std::fs::remove_file(&path);
    let mut cmd = curl();
    cmd.args(["-fL", "--retry", "2", "--max-time", "600", "-w", "%{http_code}", "-o"]).arg(&path).arg(&u.url);
    let mut child = cmd.stdout(Stdio::piped()).stderr(Stdio::piped()).spawn().map_err(|e| format!("Could not run curl: {e}"))?;
    while let Ok(None) = child.try_wait() {
        progress(std::fs::metadata(&path).map_or(0, |m| m.len()));
        std::thread::sleep(Duration::from_millis(200));
    }
    let out = child.wait_with_output().map_err(|e| format!("Could not run curl: {e}"))?;
    if !out.status.success() {
        return Err(if String::from_utf8_lossy(&out.stdout).trim() == "404" {
            "Download failed (HTTP 404). The release asset was not found.".into()
        } else {
            format!("Download failed: {}", curl_error(&out))
        });
    }
    Ok(path)
}

/// An installer that passed `verify`. Only such a file can be run.
pub struct Installer(PathBuf);

/// Make sure the file is the installer the release lists in its checksums.
pub fn verify(u: &Update, path: PathBuf) -> Result<Installer, String> {
    if cfg!(debug_assertions) {
        return rehearsal::step().map(|()| Installer(path));
    }
    let Some((base, name)) = u.url.rsplit_once('/') else { return Err("The release has an unexpected download link.".into()) };
    match http_get(&format!("{base}/SHA256SUMS.txt"))? {
        (200, sums) => check_file(&path, name, &String::from_utf8_lossy(&sums)).map(|()| Installer(path)),
        (status, _) => Err(format!("The checksums of the release could not be read (HTTP {status}).")),
    }
}

fn check_file(path: &Path, name: &str, sums: &str) -> Result<(), String> {
    let data = std::fs::read(path).map_err(|_| "Could not read the downloaded installer.".to_string())?;
    if data.len() < 100_000 {
        return Err("The downloaded installer is too small.".into());
    }
    if !data.starts_with(b"MZ") {
        return Err("The downloaded file is not a Windows installer.".into());
    }
    let Some(wanted) = sums.lines().filter_map(|l| l.split_once("  ")).find(|(_, n)| n.trim() == name).map(|(hash, _)| hash.trim()) else {
        return Err("The release has no checksum for the installer.".into());
    };
    let hash: String = Sha256::digest(&data).iter().map(|b| format!("{b:02x}")).collect();
    if !hash.eq_ignore_ascii_case(wanted) {
        let _ = std::fs::remove_file(path);
        return Err("The downloaded installer is damaged or was changed. It was deleted.".into());
    }
    Ok(())
}

/// Marker file that Setup writes before it asks running termshare windows to close.
/// The app exits instead of hiding to the tray while this file is fresh.
fn setup_marker_path() -> PathBuf {
    std::env::var_os("TEMP")
        .map(PathBuf::from)
        .unwrap_or_else(std::env::temp_dir)
        .join("termshare-setup-active")
}

/// True while termshare Setup is closing apps to install an update.
pub fn setup_is_closing_apps() -> bool {
    // Setup that runs behind this copy's back is no reason to close without asking.
    if INSTALLING.load(Ordering::SeqCst) {
        return false;
    }
    let Ok(meta) = std::fs::metadata(setup_marker_path()) else {
        return false;
    };
    meta.modified()
        .ok()
        .and_then(|t| t.elapsed().ok())
        .is_some_and(|age| age < std::time::Duration::from_secs(600))
}

static INSTALLING: AtomicBool = AtomicBool::new(false);

/// This copy was put here by the installer. A portable copy is never replaced unasked.
pub fn installed() -> bool {
    std::env::current_exe().is_ok_and(|exe| exe.with_file_name("unins000.exe").exists())
}

/// Run the installer and wait for it. The app keeps running with its sessions.
pub fn install(installer: &Installer) -> Result<(), String> {
    if cfg!(debug_assertions) {
        return rehearsal::step();
    }
    // Windows lets a running exe be renamed. Move the running app aside so
    // Setup can write the new termshare.exe while this process keeps running
    // with its live sessions. The old file is removed on the next launch.
    let exe = std::env::current_exe().map_err(|e| format!("Could not find the running app: {e}"))?;
    let old = exe.with_file_name(format!("termshare.old.{}.exe", std::process::id()));
    std::fs::rename(&exe, &old).map_err(|e| format!("Could not prepare the app for the update: {e}"))?;
    // The same for the program that runs ssh, or Setup would close the open connections.
    let helper = exe.with_file_name("termshare-ssh.exe");
    let old_helper = exe.with_file_name(format!("termshare.old.ssh.{}.exe", std::process::id()));
    let moved = std::fs::rename(&helper, &old_helper).is_ok();
    let mut cmd = Command::new(&installer.0);
    // Per-user silent install. No RELAUNCH: the running app stays alive and the
    // new version starts the next time the user opens termshare.
    cmd.args(["/VERYSILENT", "/SUPPRESSMSGBOXES", "/NORESTART", "/FORCECLOSEAPPLICATIONS"]);
    hide_console(&mut cmd);
    INSTALLING.store(true, Ordering::SeqCst);
    let ran = cmd.status();
    INSTALLING.store(false, Ordering::SeqCst);
    // Setup failed, or it installs to another folder than this copy runs from.
    if !exe.exists() {
        let _ = std::fs::rename(&old, &exe);
    }
    if moved && !helper.exists() {
        let _ = std::fs::rename(&old_helper, &helper);
    }
    match ran {
        Ok(s) if s.success() => Ok(()),
        Ok(s) => Err(format!("The installer stopped with an error ({}).", s.code().unwrap_or(-1))),
        Err(e) => Err(format!("Could not start the installer: {e}")),
    }
}

/// What debug builds do instead: TERMSHARE_FAKE_UPDATE names a version, and every step
/// only takes time. The version "fail" ends with an error.
mod rehearsal {
    use super::Update;
    use std::path::PathBuf;
    use std::time::Duration;

    fn fake() -> Option<String> {
        std::env::var("TERMSHARE_FAKE_UPDATE").ok().filter(|v| !v.is_empty())
    }

    pub fn latest() -> Result<Option<Update>, String> {
        step()?;
        Ok(fake().map(|version| Update { version, url: String::new(), size: 18_400_000 }))
    }

    pub fn download(u: &Update, progress: impl Fn(u64)) -> Result<PathBuf, String> {
        for i in 0..10 {
            progress(u.size / 10 * i);
            std::thread::sleep(Duration::from_millis(200));
        }
        Ok(PathBuf::new())
    }

    pub fn step() -> Result<(), String> {
        std::thread::sleep(Duration::from_millis(700));
        if fake().as_deref() == Some("fail") { Err("Network request failed (no connection)".into()) } else { Ok(()) }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn release_json(tag: &str, assets: &[(&str, &str)]) -> String {
        let list: Vec<String> = assets
            .iter()
            .map(|(n, u)| format!("{{\"name\":\"{n}\",\"browser_download_url\":\"{u}\"}}"))
            .collect();
        format!(
            "{{\"tag_name\":\"{tag}\",\"draft\":false,\"prerelease\":false,\"assets\":[{}]}}",
            list.join(",")
        )
    }

    const URL: &str = "https://github.com/nooblk-98/termshare/releases/download/v0.7.0/termshare-setup-0.7.0.exe";

    #[test]
    fn semver_compare() {
        assert_eq!(parse_semver("v0.6.0"), None);
        assert_eq!(parse_semver("0.6.0"), Some((0, 6, 0)));
        assert_eq!(parse_semver("0.7.0-beta.1"), Some((0, 7, 0)));
        assert!(is_newer((0, 10, 0), (0, 9, 9)));
        assert!(!is_newer((0, 6, 0), (0, 6, 0)));
    }

    #[test]
    fn newer_release_is_offered() {
        let body = release_json("v0.7.0", &[("termshare-0.7.0-windows-x64-portable.zip", "https://example.com/z.zip"), ("termshare-setup-0.7.0.exe", URL), ("SHA256SUMS.txt", "https://example.com/s.txt")]);
        let got = parse_release(body.as_bytes(), "0.6.0").unwrap();
        assert_eq!(got, Some(Update { version: "0.7.0".into(), url: URL.into(), size: 0 }));
    }

    #[test]
    fn same_version_is_up_to_date() {
        let body = release_json("v0.6.0", &[("termshare-setup-0.6.0.exe", URL)]);
        assert_eq!(parse_release(body.as_bytes(), "0.6.0").unwrap(), None);
    }

    #[test]
    fn missing_installer_is_an_error() {
        let body = release_json("v0.7.0", &[("termshare-0.7.0-windows-x64-portable.zip", "https://example.com/z.zip")]);
        assert!(parse_release(body.as_bytes(), "0.6.0").is_err());
    }

    #[test]
    fn foreign_download_link_is_rejected() {
        let body = release_json("v0.7.0", &[("termshare-setup-0.7.0.exe", "https://evil.example/termshare-setup-0.7.0.exe")]);
        assert!(parse_release(body.as_bytes(), "0.6.0").is_err());
    }

    #[test]
    fn only_the_listed_installer_passes() {
        let path = crate::settings::data_dir().join("setup.exe");
        let mut data = b"MZ".to_vec();
        data.resize(200_000, 7);
        let sum = |d: &[u8]| Sha256::digest(d).iter().map(|b| format!("{b:02X}")).collect::<String>();
        let sums = format!("{}  other.zip\r\n{}  setup.exe\r\n", sum(b"x"), sum(&data));
        std::fs::write(&path, &data).unwrap();
        assert_eq!(check_file(&path, "setup.exe", &sums), Ok(()));
        assert!(check_file(&path, "missing.exe", &sums).is_err());
        data[150_000] = 8;
        std::fs::write(&path, &data).unwrap();
        assert!(check_file(&path, "setup.exe", &sums).is_err());
        assert!(!path.exists(), "a changed installer does not stay");
        std::fs::write(&path, b"<html>").unwrap();
        assert!(check_file(&path, "setup.exe", &sums).is_err());
    }

    #[test]
    fn bad_json_and_bad_tag_are_errors() {
        assert!(parse_release(b"not json", "0.6.0").is_err());
        let body = release_json("nightly", &[("termshare-setup-0.7.0.exe", URL)]);
        assert!(parse_release(body.as_bytes(), "0.6.0").is_err());
    }
}
