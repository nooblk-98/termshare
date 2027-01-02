//! Cloudflare Tunnel, run with the `cloudflared` program.

use super::{Provider, Seen};
use crate::secrets::Secret;
use std::path::{Path, PathBuf};
use std::process::Command;

/// Without an account. Cloudflare picks a new address at every start.
pub struct Quick {
    /// An empty file. Without it a config.yml of the user's own would be read, and
    /// a quick tunnel does not start with one.
    pub config: PathBuf,
}

/// A tunnel made in the user's Cloudflare dashboard, where its host name and the
/// local address it leads to are set.
pub struct Named {
    pub hostname: String,
    pub token: Secret,
}

/// A tunnel that "Set up with Cloudflare" made; `config` says where it leads.
pub struct Own {
    pub hostname: String,
    pub config: PathBuf,
}

impl Provider for Own {
    fn address(&self) -> Option<String> {
        Some(format!("https://{}", self.hostname))
    }

    fn command(&self, program: &Path, _: u16) -> Command {
        let mut c = Command::new(program);
        c.args(["tunnel", "--no-autoupdate", "--config"]).arg(&self.config).arg("run");
        c.env_remove("TUNNEL_TOKEN");
        c
    }

    fn read(&self, line: &str) -> Vec<Seen> {
        common(line)
    }
}

impl Provider for Quick {
    fn address(&self) -> Option<String> {
        None
    }

    fn command(&self, program: &Path, port: u16) -> Command {
        let mut c = Command::new(program);
        c.args(["tunnel", "--no-autoupdate", "--config"]).arg(&self.config).args(["--url", &format!("http://127.0.0.1:{port}")]);
        c.env_remove("TUNNEL_TOKEN");
        c
    }

    fn read(&self, line: &str) -> Vec<Seen> {
        let mut seen = common(line);
        seen.extend(quick_address(line).map(Seen::Address));
        seen
    }
}

impl Provider for Named {
    fn address(&self) -> Option<String> {
        Some(format!("https://{}", self.hostname))
    }

    fn command(&self, program: &Path, _: u16) -> Command {
        let mut c = Command::new(program);
        c.args(["tunnel", "--no-autoupdate", "run"]);
        // Not as an argument: other programs can read the command line.
        c.env("TUNNEL_TOKEN", self.token.expose());
        c
    }

    fn read(&self, line: &str) -> Vec<Seen> {
        common(line)
    }
}

fn common(line: &str) -> Vec<Seen> {
    let mut seen = vec![];
    if line.contains("Registered tunnel connection") {
        seen.push(Seen::Connected);
    }
    if let Some((_, why)) = line.split_once(" ERR ").or_else(|| line.strip_prefix("ERR ").map(|w| ("", w))) {
        seen.push(Seen::Problem(why.trim().chars().take(300).collect()));
    }
    seen
}

/// The address in the box cloudflared prints for a quick tunnel.
fn quick_address(line: &str) -> Option<String> {
    let rest = &line[line.find("https://")?..];
    let url: String = rest.chars().take_while(|c| c.is_ascii_alphanumeric() || matches!(c, ':' | '/' | '.' | '-')).collect();
    let host = url.strip_prefix("https://")?.trim_end_matches('/');
    let name = host.strip_suffix(".trycloudflare.com")?;
    // api.trycloudflare.com is where it asks for an address, named when that fails.
    (!name.is_empty() && name != "api" && !name.contains('/')).then(|| format!("https://{host}"))
}

/// The host name of a named tunnel, from what the user typed or pasted.
pub fn hostname(typed: &str) -> Option<String> {
    let t = typed.trim().to_ascii_lowercase();
    let t = t.strip_prefix("https://").unwrap_or(&t).trim_end_matches('/');
    let t = t.strip_suffix("/mcp").unwrap_or(t);
    let label = |l: &str| !l.is_empty() && !l.starts_with('-') && !l.ends_with('-') && l.chars().all(|c| c.is_ascii_alphanumeric() || c == '-');
    (t.len() <= 253 && t.contains('.') && t.split('.').all(label)).then(|| t.to_string())
}

/// The token in what the user pasted: the dashboard shows it inside a command.
pub fn token(pasted: &str) -> Option<&str> {
    pasted
        .split_whitespace()
        .map(|w| w.trim_matches(['"', '\'']))
        .find(|w| w.len() >= 80 && w.starts_with("eyJ") && w.chars().all(|c| c.is_ascii_alphanumeric() || matches!(c, '+' | '/' | '=' | '-' | '_')))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reads_the_quick_address_only() {
        let q = Quick { config: PathBuf::new() };
        assert_eq!(
            q.read("2027-01-02T10:00:00Z INF |  https://red-fox-12.trycloudflare.com                       |"),
            [Seen::Address("https://red-fox-12.trycloudflare.com".into())]
        );
        let failed = q.read(r#"2027-01-02T10:00:00Z ERR failed to request quick Tunnel: Post "https://api.trycloudflare.com/tunnel": timeout"#);
        assert!(matches!(&failed[..], [Seen::Problem(_)]), "{failed:?}");
        assert!(q.read("INF see https://developers.cloudflare.com/x").is_empty());
        assert_eq!(q.read("INF Registered tunnel connection connIndex=0"), [Seen::Connected]);
    }

    #[test]
    fn takes_host_names_and_tokens_as_pasted() {
        assert_eq!(hostname(" https://Term.Example.com/mcp ").as_deref(), Some("term.example.com"));
        for bad in ["", "localhost", "a b.com", "x.com/path", "-a.com", "a..com", "http://a.com"] {
            assert_eq!(hostname(bad), None, "{bad}");
        }
        let t = format!("eyJ{}", "a".repeat(100));
        assert_eq!(token(&format!("cloudflared.exe service install {t}")), Some(t.as_str()));
        assert_eq!(token(&t), Some(t.as_str()));
        assert_eq!(token("cloudflared service install"), None);
    }

    #[test]
    fn the_token_is_not_on_the_command_line() {
        let named = Named { hostname: "a.example.com".into(), token: Secret::new("eyJsecret") };
        let c = named.command(Path::new("cloudflared"), 47822);
        assert!(c.get_args().all(|a| !a.to_string_lossy().contains("secret")));
        assert!(c.get_envs().any(|(k, v)| k == "TUNNEL_TOKEN" && v.is_some()));
    }
}
