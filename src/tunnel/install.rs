//! Fetch `cloudflared` from its official release, and run only the exact file that was
//! checked: one pinned version with a known SHA-256, kept in the data folder.
//!
//! To move to a newer version, change the three constants together. The checksum is
//! the one GitHub lists for the file on the release.

use sha2::{Digest, Sha256};
use std::path::{Path, PathBuf};

const VERSION: &str = "2026.12.2";
const SHA256: &str = "6957105acaf646bd45a85f651057bde93738a7124dc41d6324f8abfe530a7264";
/// There is no build for Windows on ARM; this one runs there too.
const FILE: &str = "cloudflared-windows-amd64.exe";

fn folder() -> PathBuf {
    crate::settings::data_dir().join("tools")
}

fn path() -> PathBuf {
    folder().join(format!("cloudflared-{VERSION}.exe"))
}

pub fn present() -> bool {
    path().is_file()
}

/// An empty config file, see `cloudflared::Quick`.
pub fn empty_config() -> PathBuf {
    let p = folder().join("empty.yml");
    let _ = std::fs::create_dir_all(folder());
    let _ = std::fs::write(&p, "");
    p
}

fn matches(file: &Path, sha256: &str) -> bool {
    let Ok(mut f) = std::fs::File::open(file) else { return false };
    let mut hash = Sha256::new();
    let mut piece = vec![0; 64 * 1024];
    loop {
        match std::io::Read::read(&mut f, &mut piece) {
            Ok(0) => break,
            Ok(n) => hash.update(&piece[..n]),
            Err(_) => return false,
        }
    }
    hash.finalize().iter().map(|b| format!("{b:02x}")).collect::<String>() == sha256
}

/// The program, checked again: the folder can be written by anything the user runs.
pub fn checked() -> Result<PathBuf, String> {
    let p = path();
    if !p.is_file() {
        return Err("Install cloudflared first.".into());
    }
    if !matches(&p, SHA256) {
        return Err("The cloudflared file on this PC is not the one that was installed. Install it again.".into());
    }
    Ok(p)
}

pub fn install() -> Result<(), String> {
    if !cfg!(windows) {
        return Err("termshare can install cloudflared on Windows only.".into());
    }
    std::fs::create_dir_all(folder()).map_err(|e| format!("Could not make the tools folder: {e}"))?;
    let part = path().with_extension("part");
    let url = format!("https://github.com/cloudflare/cloudflared/releases/download/{VERSION}/{FILE}");
    let out = crate::update::curl()
        .args(["-L", "--fail", "--max-time", "900", "-o"])
        .arg(&part)
        .arg(&url)
        .output()
        .map_err(|e| format!("Could not run curl: {e}"))?;
    let done = if !out.status.success() {
        let err = String::from_utf8_lossy(&out.stderr);
        Err(format!("The download failed ({}).", err.lines().last().unwrap_or("network error").trim()))
    } else if !matches(&part, SHA256) {
        Err("The downloaded file does not match its checksum, so it was thrown away. Antivirus software may have changed it.".into())
    } else {
        std::fs::rename(&part, path()).map_err(|e| format!("Could not keep the file: {e}"))
    };
    let _ = std::fs::remove_file(&part);
    done
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_the_exact_file_passes() {
        let p = std::env::temp_dir().join(format!("termshare-hash-{}", std::process::id()));
        std::fs::write(&p, "abc").unwrap();
        assert!(matches(&p, "ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad"));
        assert!(!matches(&p, SHA256));
        let _ = std::fs::remove_file(&p);
        assert!(!matches(&p, SHA256));
    }
}
