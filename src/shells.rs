//! The shells on this PC that a local session can start.

use serde::Serialize;

#[derive(Serialize, ts_rs::TS, Clone, Debug, PartialEq, Eq)]
#[ts(export)]
pub struct LocalShell {
    /// "powershell", "pwsh", "gitbash" or "wsl:<distribution>".
    pub id: String,
    pub name: String,
}

fn shell(id: &str, name: &str) -> LocalShell {
    LocalShell { id: id.into(), name: name.into() }
}

fn pwsh() -> Option<std::path::PathBuf> {
    std::env::split_paths(&std::env::var_os("PATH")?).map(|dir| dir.join("pwsh.exe")).find(|p| p.is_file())
}

fn git_bash() -> Option<std::path::PathBuf> {
    [("ProgramFiles", "Git"), ("LOCALAPPDATA", "Programs\\Git")]
        .into_iter()
        .filter_map(|(var, dir)| Some(std::path::PathBuf::from(std::env::var_os(var)?).join(dir).join("bin\\bash.exe")))
        .find(|p| p.is_file())
}

/// `wsl -l -q` writes UTF-16. Docker's own distributions are not for people.
#[cfg(any(windows, test))]
fn distributions(out: &[u8]) -> Vec<String> {
    let wide: Vec<u16> = out.as_chunks::<2>().0.iter().map(|&b| u16::from_le_bytes(b)).collect();
    String::from_utf16_lossy(&wide)
        .lines()
        .map(|l| l.trim_matches(['\u{feff}', '\r', '\0', ' ']).to_string())
        .filter(|l| !l.is_empty() && !l.starts_with("docker-desktop"))
        .collect()
}

#[cfg(windows)]
fn wsl() -> Vec<String> {
    use std::os::windows::process::CommandExt;
    const NO_WINDOW: u32 = 0x0800_0000;
    match std::process::Command::new("wsl.exe").args(["-l", "-q"]).creation_flags(NO_WINDOW).output() {
        Ok(o) if o.status.success() => distributions(&o.stdout),
        _ => vec![],
    }
}

#[cfg(not(windows))]
fn wsl() -> Vec<String> {
    vec![]
}

/// Empty where the only shell is the user's own.
pub fn found() -> Vec<LocalShell> {
    if !cfg!(windows) {
        return vec![];
    }
    let mut out = vec![];
    if pwsh().is_some() {
        out.push(shell("pwsh", "PowerShell 7"));
    }
    out.push(shell("powershell", "Windows PowerShell"));
    out.extend(wsl().iter().map(|d| shell(&format!("wsl:{d}"), &format!("{d} (WSL)"))));
    if git_bash().is_some() {
        out.push(shell("gitbash", "Git Bash"));
    }
    out
}

/// Name, program and arguments of a shell. `None` when it is not on this PC.
pub fn command(id: &str) -> Option<(String, String, Vec<String>)> {
    let path = |p: std::path::PathBuf| p.to_string_lossy().into_owned();
    let make = |name: &str, program: String, args: &[&str]| Some((name.to_string(), program, args.iter().map(|a| a.to_string()).collect()));
    match id {
        "powershell" if cfg!(windows) => make("PowerShell", "powershell.exe".into(), &["-NoLogo"]),
        "pwsh" => make("PowerShell 7", path(pwsh()?), &["-NoLogo"]),
        "gitbash" => make("Git Bash", path(git_bash()?), &["--login", "-i"]),
        _ => {
            let distro = id.strip_prefix("wsl:").filter(|d| wsl().iter().any(|x| x == d))?;
            make(distro, "wsl.exe".into(), &["-d", distro, "--cd", "~"])
        }
    }
}

pub fn is_powershell(id: &str) -> bool {
    matches!(id, "powershell" | "pwsh")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reads_the_list_wsl_prints() {
        let out: Vec<u8> = "\u{feff}Ubuntu\r\ndocker-desktop\r\nDebian\r\n".encode_utf16().flat_map(u16::to_le_bytes).collect();
        assert_eq!(distributions(&out), ["Ubuntu", "Debian"]);
    }
}
