//! In-app updates: ask GitHub for the latest release, download the per-user
//! installer and start it. The installer closes the running app, replaces the
//! files and opens the new version (`/RELAUNCH=1`).
//!
//! HTTP goes through `curl` (bundled with Windows 10 and later), so the app
//! does not need a TLS stack of its own.

use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::mpsc::{Receiver, TryRecvError, channel};

pub const REPO: &str = "nooblk-98/termshare";
pub const CURRENT: &str = env!("CARGO_PKG_VERSION");

#[derive(Debug, Clone, PartialEq, Default)]
pub enum Phase {
    #[default]
    Idle,
    Checking,
    UpToDate,
    Available { version: String, url: String },
    Downloading { version: String },
    Ready { version: String, path: PathBuf },
    Installing { version: String },
    Failed(String),
}

enum Msg {
    Checked(Result<Option<(String, String)>, String>),
    Downloaded(Result<(String, PathBuf), String>),
    Installing(Result<(), String>),
}

#[derive(Default)]
pub struct Updater {
    phase: Phase,
    rx: Option<Receiver<Msg>>,
}

impl Updater {
    pub fn phase(&self) -> &Phase {
        &self.phase
    }

    pub fn busy(&self) -> bool {
        matches!(self.phase, Phase::Checking | Phase::Downloading { .. } | Phase::Installing { .. })
    }

    /// Back to Idle, so the About page checks again (used after the token changes).
    pub fn reset(&mut self) {
        if !self.busy() {
            self.phase = Phase::Idle;
        }
    }

    /// Ask GitHub for the latest release in the background.
    pub fn check(&mut self) {
        if self.busy() || matches!(self.phase, Phase::Ready { .. }) {
            return;
        }
        self.phase = Phase::Checking;
        let (tx, rx) = channel();
        self.rx = Some(rx);
        std::thread::spawn(move || {
            let _ = tx.send(Msg::Checked(fetch_latest()));
        });
    }

    /// Download the installer for `version` in the background.
    pub fn download(&mut self, version: &str, url: &str) {
        if self.busy() {
            return;
        }
        self.phase = Phase::Downloading { version: version.to_string() };
        let (tx, rx) = channel();
        self.rx = Some(rx);
        let (version, url) = (version.to_string(), url.to_string());
        std::thread::spawn(move || {
            let res = download_installer(&version, &url).map(|p| (version, p));
            let _ = tx.send(Msg::Downloaded(res));
        });
    }

    /// Start the downloaded installer in the background. Once it starts, poll()
    /// returns true and the app closes so the installer can replace it.
    pub fn install(&mut self, version: &str, path: &Path) {
        if self.busy() {
            return;
        }
        self.phase = Phase::Installing { version: version.to_string() };
        let (tx, rx) = channel();
        self.rx = Some(rx);
        let path = path.to_path_buf();
        std::thread::spawn(move || {
            let _ = tx.send(Msg::Installing(run_installer(&path)));
        });
    }

    /// Poll background work. Returns true when the app must close now so the
    /// installer can update it.
    pub fn poll(&mut self) -> bool {
        let Some(rx) = &self.rx else { return false };
        match rx.try_recv() {
            Ok(msg) => {
                self.rx = None;
                self.apply(msg)
            }
            Err(TryRecvError::Empty) => false,
            Err(TryRecvError::Disconnected) => {
                self.rx = None;
                if self.busy() {
                    self.phase = Phase::Failed("The update helper stopped.".into());
                }
                false
            }
        }
    }

    fn apply(&mut self, msg: Msg) -> bool {
        match msg {
            Msg::Checked(Ok(Some((version, url)))) => self.phase = Phase::Available { version, url },
            Msg::Checked(Ok(None)) => self.phase = Phase::UpToDate,
            Msg::Checked(Err(e)) => self.phase = Phase::Failed(e),
            Msg::Downloaded(Ok((version, path))) => self.phase = Phase::Ready { version, path },
            Msg::Downloaded(Err(e)) => self.phase = Phase::Failed(e),
            Msg::Installing(Ok(())) => return true,
            Msg::Installing(Err(e)) => self.phase = Phase::Failed(e),
        }
        false
    }
}

#[cfg(windows)]
const CURL: &str = "curl.exe";
#[cfg(not(windows))]
const CURL: &str = "curl";

#[cfg(windows)]
fn hide_console(cmd: &mut Command) {
    use std::os::windows::process::CommandExt;
    const CREATE_NO_WINDOW: u32 = 0x0800_0000;
    cmd.creation_flags(CREATE_NO_WINDOW);
}

#[cfg(not(windows))]
fn hide_console(_cmd: &mut Command) {}

/// Path of the saved GitHub token (only needed while the repository is private).
pub fn token_path() -> PathBuf {
    crate::settings::data_dir().join("github_token")
}

/// Token from TERMSHARE_GITHUB_TOKEN or the saved token file.
pub fn load_token() -> Option<String> {
    if let Ok(t) = std::env::var("TERMSHARE_GITHUB_TOKEN") {
        let t = t.trim().to_string();
        if !t.is_empty() {
            return Some(t);
        }
    }
    let t = std::fs::read_to_string(token_path()).ok()?.trim().to_string();
    if t.is_empty() { None } else { Some(t) }
}

pub fn has_token() -> bool {
    load_token().is_some()
}

/// Save a token, or remove the saved token when `token` is empty.
pub fn save_token(token: &str) -> Result<(), String> {
    let path = token_path();
    let token = token.trim();
    if token.is_empty() {
        if path.exists() {
            std::fs::remove_file(&path).map_err(|e| format!("Could not remove the token: {e}"))?;
        }
        return Ok(());
    }
    crate::settings::write_atomic(&path, token.as_bytes()).map_err(|e| format!("Could not save the token: {e}"))?;
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        let _ = std::fs::set_permissions(&path, std::fs::Permissions::from_mode(0o600));
    }
    Ok(())
}

fn curl_error(out: &std::process::Output) -> String {
    let err = String::from_utf8_lossy(&out.stderr);
    let line = err.lines().rev().find(|l| !l.trim().is_empty()).unwrap_or("network error").trim();
    format!("Network request failed ({line})")
}

/// GET a text URL. Returns (HTTP status, body).
fn http_get(url: &str, token: Option<&str>) -> Result<(u16, Vec<u8>), String> {
    let ua = format!("termshare/{CURRENT}");
    let mut cmd = Command::new(CURL);
    cmd.args(["-sS", "--max-time", "30", "-H", &ua, "-H", "Accept: application/vnd.github+json", "-w", "\n%{http_code}"]);
    if let Some(t) = token {
        cmd.args(["-H", &format!("Authorization: Bearer {t}")]);
    }
    cmd.arg(url);
    hide_console(&mut cmd);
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

fn fetch_latest() -> Result<Option<(String, String)>, String> {
    let url = format!("https://api.github.com/repos/{REPO}/releases/latest");
    let token = load_token();
    let (status, body) = http_get(&url, token.as_deref())?;
    match status {
        200 => parse_release(&body, CURRENT),
        404 if token.is_none() => Err(
            "GitHub returned 404. If the repository is private, add a read-only GitHub token below.".into(),
        ),
        404 => Err("GitHub returned 404. Check that the token can read nooblk-98/termshare.".into()),
        401 | 403 => Err(format!("GitHub refused the token (HTTP {status}). Check that it can read the repository.")),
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
}

/// Compare the GitHub release with `current`. Returns the newer version and
/// its installer URL, or None when there is nothing newer to install.
pub fn parse_release(body: &[u8], current: &str) -> Result<Option<(String, String)>, String> {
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
    Ok(Some((version, asset.browser_download_url.clone())))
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

fn download_installer(version: &str, url: &str) -> Result<PathBuf, String> {
    if parse_semver(version).is_none() || !is_release_asset_url(url) {
        return Err("The release has an unexpected download link.".into());
    }
    let dir = std::env::temp_dir().join("termshare-update");
    std::fs::create_dir_all(&dir).map_err(|e| format!("Could not create the temp folder: {e}"))?;
    let path = dir.join(format!("termshare-setup-{version}.exe"));
    let _ = std::fs::remove_file(&path);
    let dest = path.to_string_lossy().to_string();
    let mut cmd = Command::new(CURL);
    cmd.args(["-fL", "-sS", "--retry", "2", "--max-time", "600", "-o", &dest, "-w", "%{http_code}"]);
    if let Some(t) = load_token() {
        cmd.args(["-H", &format!("Authorization: Bearer {t}")]);
    }
    cmd.arg(url);
    hide_console(&mut cmd);
    let out = cmd.output().map_err(|e| format!("Could not run curl: {e}"))?;
    if !out.status.success() {
        let code = String::from_utf8_lossy(&out.stdout).trim().to_string();
        return Err(if code == "404" {
            "Download failed (HTTP 404). Check the GitHub token in Settings.".into()
        } else {
            format!("Download failed: {}", curl_error(&out))
        });
    }
    let len = std::fs::metadata(&path).map_err(|_| "The installer did not download.".to_string())?.len();
    if len < 100_000 {
        return Err("The downloaded installer is too small.".into());
    }
    use std::io::Read;
    let mut head = [0u8; 2];
    std::fs::File::open(&path)
        .and_then(|mut f| f.read_exact(&mut head))
        .map_err(|_| "Could not read the downloaded installer.".to_string())?;
    if &head != b"MZ" {
        return Err("The downloaded file is not a Windows installer.".into());
    }
    Ok(path)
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
    let Ok(meta) = std::fs::metadata(setup_marker_path()) else {
        return false;
    };
    meta.modified()
        .ok()
        .and_then(|t| t.elapsed().ok())
        .is_some_and(|age| age < std::time::Duration::from_secs(600))
}

fn run_installer(path: &Path) -> Result<(), String> {
    let mut cmd = Command::new(path);
    // Per-user silent install. RELAUNCH opens termshare again; FORCECLOSEAPPLICATIONS
    // is a fallback in case the running app does not exit on Setup's close request.
    cmd.args([
        "/VERYSILENT",
        "/SUPPRESSMSGBOXES",
        "/NORESTART",
        "/RELAUNCH=1",
        "/FORCECLOSEAPPLICATIONS",
    ]);
    hide_console(&mut cmd);
    cmd.spawn().map(|_| ()).map_err(|e| format!("Could not start the installer: {e}"))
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
        assert_eq!(got, Some(("0.7.0".into(), URL.into())));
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
    fn bad_json_and_bad_tag_are_errors() {
        assert!(parse_release(b"not json", "0.6.0").is_err());
        let body = release_json("nightly", &[("termshare-setup-0.7.0.exe", URL)]);
        assert!(parse_release(body.as_bytes(), "0.6.0").is_err());
    }
}
