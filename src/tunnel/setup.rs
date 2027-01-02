//! "Set up with Cloudflare": the user signs in once in the browser, and `cloudflared`
//! makes a tunnel and its DNS record for them.
//!
//! Signing in gives a certificate that may create tunnels and change DNS records of
//! that domain. It lives in a folder of its own for the few seconds it is needed and
//! is deleted after. What stays is the key of the one tunnel that was made.

use super::Job;
use serde::{Deserialize, Serialize};
use std::io::{BufRead, BufReader, Read};
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc;
use std::time::{Duration, Instant};

/// Long enough to sign in to Cloudflare.
const PATIENCE: Duration = Duration::from_secs(600);

/// A tunnel made here. Its key is in `credentials`.
#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
pub struct Own {
    pub hostname: String,
    pub id: String,
}

fn record(dir: &Path) -> PathBuf {
    dir.join("cloudflare-tunnel.json")
}

pub fn credentials(dir: &Path) -> PathBuf {
    dir.join("cloudflare-tunnel-key.json")
}

/// The tunnel made here, if there is one and its key is still there.
pub fn own(dir: &Path) -> Option<Own> {
    let own: Own = serde_json::from_slice(&std::fs::read(record(dir)).ok()?).ok()?;
    credentials(dir).is_file().then_some(own)
}

pub fn forget(dir: &Path) {
    let _ = std::fs::remove_file(record(dir));
    let _ = std::fs::remove_file(credentials(dir));
}

/// The settings file `cloudflared` runs the tunnel with.
pub fn run_config(dir: &Path, own: &Own, port: u16) -> Result<PathBuf, String> {
    let path = dir.join("cloudflare-tunnel.yml");
    // A JSON text is a valid YAML text, whatever is in the paths.
    let config = serde_json::json!({
        "tunnel": own.id,
        "credentials-file": credentials(dir),
        "ingress": [
            { "hostname": own.hostname, "service": format!("http://127.0.0.1:{port}") },
            { "service": "http_status:404" },
        ],
    });
    std::fs::write(&path, config.to_string()).map_err(|e| format!("Could not write the tunnel's settings: {e}"))?;
    Ok(path)
}

/// Deletes the certificate, however the setup ends.
struct Work(PathBuf);

impl Drop for Work {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

/// What runs `cloudflared`: its arguments, the private home folder, and each line as
/// it comes. Gives back what it wrote to standard output.
pub type Run<'a> = dyn FnMut(&[&str], &Path, &mut dyn FnMut(&str)) -> Result<String, String> + 'a;

/// Make a tunnel for `hostname`. `step` hears what is going on, and the address of
/// the sign-in page once there is one.
pub fn make(dir: &Path, hostname: &str, run: &mut Run, step: &mut dyn FnMut(&str, Option<&str>)) -> Result<(), String> {
    let work = Work(dir.join("cloudflare-setup"));
    let _ = std::fs::remove_dir_all(&work.0);
    std::fs::create_dir_all(&work.0).map_err(|e| format!("Could not make a folder for the setup: {e}"))?;
    let home = &work.0;
    let cert = home.join(".cloudflared").join("cert.pem");
    let cert_arg = cert.to_string_lossy().into_owned();
    let key = home.join("key.json");
    let key_arg = key.to_string_lossy().into_owned();

    let waiting = "Sign in to Cloudflare in your browser and choose your domain";
    step(waiting, None);
    run(&["login"], home, &mut |line| {
        if let Some(url) = sign_in_url(line) {
            step(waiting, Some(url));
        }
    })?;
    if !cert.is_file() {
        return Err("The sign-in to Cloudflare did not finish.".into());
    }

    step("Making the tunnel", None);
    // A name can be used once in an account, so each tunnel gets its own.
    let name = format!("termshare-{hostname}-{:04x}", rand::random::<u16>());
    let made = run(&["--origincert", &cert_arg, "create", "--credentials-file", &key_arg, "--output", "json", &name], home, &mut |_| {})?;
    let id = tunnel_id(&made).ok_or("Cloudflare did not say which tunnel it made.")?;

    step("Adding the DNS record", None);
    let mut said = String::new();
    let routed = run(&["--origincert", &cert_arg, "route", "dns", &id, hostname], home, &mut |line| {
        said.push_str(line);
        said.push('\n');
    });
    let routed = routed.and_then(|out| match elsewhere(&format!("{said}{out}"), hostname) {
        Some(made) => Err(format!("You chose another domain when you signed in, so Cloudflare made the record {made}. Delete it in the dashboard, then try again and choose the domain of {hostname}.")),
        None => Ok(()),
    });
    let delete = |run: &mut Run, id: &str| {
        let _ = run(&["--origincert", &cert_arg, "delete", "-f", id], home, &mut |_| {});
    };
    if let Err(why) = routed {
        delete(run, &id);
        return Err(why);
    }

    let before = own(dir);
    let kept = std::fs::copy(&key, credentials(dir))
        .and_then(|_| std::fs::write(record(dir), serde_json::to_vec(&Own { hostname: hostname.into(), id: id.clone() })?));
    if let Err(e) = kept {
        delete(run, &id);
        forget(dir);
        return Err(format!("Could not keep the tunnel's key: {e}"));
    }
    // The tunnel of an earlier setup has no use any more.
    if let Some(old) = before.filter(|o| o.id != id) {
        delete(run, &old.id);
    }
    Ok(())
}

fn sign_in_url(line: &str) -> Option<&str> {
    let url = line[line.find("https://dash.cloudflare.com/")?..].split_whitespace().next()?;
    Some(url.trim_end_matches(['"', '\'']))
}

/// The `id` in the JSON that `create` prints.
fn tunnel_id(output: &str) -> Option<String> {
    let json = &output[output.find('{')?..=output.rfind('}')?];
    let v: serde_json::Value = serde_json::from_str(json).ok()?;
    let id = v["id"].as_str()?;
    (id.len() == 36 && id.chars().all(|c| c.is_ascii_hexdigit() || c == '-')).then(|| id.to_string())
}

/// `cloudflared` adds the domain of the sign-in to a name that is not under it.
fn elsewhere<'a>(said: &'a str, hostname: &str) -> Option<&'a str> {
    let part = |c: char| c.is_ascii_alphanumeric() || c == '-' || c == '.';
    said.split(|c| !part(c))
        .map(|w| w.trim_end_matches('.'))
        .find(|w| w.strip_prefix(hostname).is_some_and(|rest| rest.starts_with('.')))
}

/// Run the real program. `cancel` ends it.
#[allow(clippy::type_complexity)]
pub fn cloudflared<'a>(program: &'a Path, config: &'a Path, cancel: &'a AtomicBool) -> impl FnMut(&[&str], &Path, &mut dyn FnMut(&str)) -> Result<String, String> + 'a {
    move |args, home, on_line| {
        let mut c = Command::new(program);
        c.args(["tunnel", "--config"]).arg(config).args(args);
        // Where it looks for its certificate. Only HOME: a browser it opens keeps
        // the user's profile.
        c.env("HOME", home);
        for name in ["TUNNEL_TOKEN", "TUNNEL_ORIGIN_CERT", "TUNNEL_CRED_FILE", "TUNNEL_FORCE_PROVISIONING_DNS"] {
            c.env_remove(name);
        }
        c.stdin(Stdio::null()).stdout(Stdio::piped()).stderr(Stdio::piped());
        crate::update::hide_console(&mut c);
        let mut child = c.spawn().map_err(|e| format!("The tunnel program did not start: {e}"))?;
        let _job = Job::around(&child);
        let (tx, rx) = mpsc::channel::<(bool, String)>();
        let follow = |from: Box<dyn Read + Send>, standard: bool, tx: mpsc::Sender<(bool, String)>| {
            std::thread::spawn(move || {
                for line in BufReader::new(from).lines().map_while(Result::ok) {
                    let _ = tx.send((standard, line));
                }
            });
        };
        follow(Box::new(child.stdout.take().ok_or("No output.")?), true, tx.clone());
        follow(Box::new(child.stderr.take().ok_or("No output.")?), false, tx);

        let started = Instant::now();
        let mut out = String::new();
        let mut last = String::new();
        loop {
            match rx.recv_timeout(Duration::from_millis(100)) {
                Ok((standard, line)) => {
                    on_line(&line);
                    if standard {
                        out.push_str(&line);
                        out.push('\n');
                    }
                    if !line.trim().is_empty() {
                        last = line;
                    }
                }
                Err(mpsc::RecvTimeoutError::Timeout) => {}
                Err(mpsc::RecvTimeoutError::Disconnected) => break,
            }
            let stop = cancel.load(Ordering::SeqCst);
            if stop || started.elapsed() > PATIENCE {
                let _ = child.kill();
                let _ = child.wait();
                return Err(if stop { "The setup was cancelled." } else { "Nobody signed in to Cloudflare in time." }.into());
            }
        }
        let status = child.wait().map_err(|e| format!("The tunnel program was lost: {e}"))?;
        if status.success() {
            Ok(out)
        } else {
            let why = last.split_once(" ERR ").map_or(last.as_str(), |(_, w)| w);
            Err(format!("Cloudflare said: {}", why.trim().chars().take(300).collect::<String>()))
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const ID: &str = "77212ed9-d3b8-455c-b1bf-92e5a6740190";

    fn folder(name: &str) -> PathBuf {
        let d = std::env::temp_dir().join(format!("termshare-setup-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        std::fs::create_dir_all(&d).unwrap();
        d
    }

    /// Stands in for cloudflared. `routed` is what `route dns` answers.
    fn fake(calls: &mut Vec<String>, routed: Result<&'static str, &'static str>) -> impl FnMut(&[&str], &Path, &mut dyn FnMut(&str)) -> Result<String, String> {
        move |args, home, on_line| {
            let what = args.iter().find(|a| matches!(**a, "login" | "create" | "route" | "delete")).unwrap();
            calls.push(what.to_string());
            match *what {
                "login" => {
                    on_line("https://dash.cloudflare.com/argotunnel?aud=x");
                    std::fs::create_dir_all(home.join(".cloudflared")).unwrap();
                    std::fs::write(home.join(".cloudflared/cert.pem"), "secret").unwrap();
                    Ok(String::new())
                }
                "create" => {
                    std::fs::write(home.join("key.json"), "{}").unwrap();
                    Ok(format!("{{\n  \"id\": \"{ID}\",\n  \"name\": \"n\"\n}}\n"))
                }
                "route" => routed.map(|line| {
                    on_line(line);
                    String::new()
                }).map_err(str::to_string),
                _ => Ok(String::new()),
            }
        }
    }

    #[test]
    fn keeps_the_tunnel_key_and_drops_the_certificate() {
        let dir = folder("ok");
        let (mut calls, mut urls) = (vec![], vec![]);
        let mut run = fake(&mut calls, Ok("INF Added CNAME mcp.example.com which will route to this tunnel"));
        make(&dir, "mcp.example.com", &mut run, &mut |_, url| urls.extend(url.map(str::to_string))).unwrap();
        drop(run);
        assert_eq!(calls, ["login", "create", "route"]);
        assert_eq!(urls, ["https://dash.cloudflare.com/argotunnel?aud=x"]);
        assert_eq!(own(&dir), Some(Own { hostname: "mcp.example.com".into(), id: ID.into() }));
        assert!(!dir.join("cloudflare-setup").exists(), "no certificate stays");
        let config = std::fs::read_to_string(run_config(&dir, &own(&dir).unwrap(), 47822).unwrap()).unwrap();
        assert!(config.contains("http://127.0.0.1:47822") && config.contains("http_status:404"), "{config}");
        forget(&dir);
        assert_eq!(own(&dir), None);
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn a_failed_record_leaves_no_tunnel_behind() {
        for routed in [Err("record already exists"), Ok("INF Added CNAME mcp.example.com.other.org which will route to this tunnel")] {
            let dir = folder("no");
            let mut calls = vec![];
            let mut run = fake(&mut calls, routed);
            let why = make(&dir, "mcp.example.com", &mut run, &mut |_, _| {}).unwrap_err();
            drop(run);
            assert!(why.contains("already exists") || why.contains("mcp.example.com.other.org"), "{why}");
            assert_eq!(calls, ["login", "create", "route", "delete"]);
            assert_eq!(own(&dir), None);
            assert!(!dir.join("cloudflare-setup").exists());
            let _ = std::fs::remove_dir_all(&dir);
        }
    }
}
