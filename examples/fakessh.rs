//! A pretend ssh for tests and for trying the connection screens. Debug builds of
//! termshare run it when TERMSHARE_SSH names it. It is not shipped and talks to nobody.
//!
//! The first part of the host name picks what happens: ok, slow, password, passphrase,
//! code, first, changed, timeout, refused, notfound, offline, cipher, credential,
//! locked, nokey, shell, weird. Log lines and prompts use the wording of OpenSSH.
//! Without -E it reports on its error output, as for termshare-ssh. "impostor" has a
//! banner that claims the sign-in already worked.
//! In the shell: exit, drop, drop-down (later tries are refused), freeze, sudo.
//! The test password and passphrase are "letmein", the code is 123456.

use std::fs::OpenOptions;
use std::io::{BufRead, Write};
use std::path::PathBuf;
use std::time::Duration;

const FINGERPRINT: &str = "SHA256:q7Jx1vTnR0bWm4KcUe82sYpLd6HgZaQf3iMoXt5Nw9E";
const OLD_KEY: &str = "ssh-ed25519 AAAAC3NzaC1lZDI1NTE5AAAAIOMqqnkVzrm0SdG6UOoqKLsabgH5C9okWi0dh2l9GKJl";

struct Fake {
    log: Option<PathBuf>,
    /// `LocalCommand`, run after the sign-in.
    after: Option<String>,
    host: String,
    user: String,
    port: String,
    options: String,
}

impl Fake {
    /// A line for the log file, as `ssh -E` writes it.
    fn log(&self, line: &str) {
        let line = format!("{line}\r\n");
        match &self.log {
            Some(path) => {
                if let Ok(mut f) = OpenOptions::new().create(true).append(true).open(path) {
                    let _ = f.write_all(line.as_bytes());
                }
            }
            None => {
                let _ = std::io::stderr().write_all(line.as_bytes());
            }
        }
    }

    /// A file in the folder of the log's folder, to remember things between runs.
    fn memory(&self, what: &str) -> PathBuf {
        // Without a log, the file of `LocalCommand` is in the same folder as one would be.
        let near = self.log.clone().or_else(|| self.after.as_ref().and_then(|c| c.split('"').nth(1)).map(PathBuf::from));
        let dir = near.as_ref().and_then(|p| p.parent()).and_then(|p| p.parent()).map(PathBuf::from).unwrap_or_else(std::env::temp_dir);
        dir.join(format!("fake-{what}-{}", self.host))
    }

    fn fail(&self, lines: &[&str]) -> ! {
        for l in lines {
            self.log(l);
        }
        std::process::exit(255)
    }
}

fn wait(ms: u64) {
    std::thread::sleep(Duration::from_millis(ms));
}

fn ask(prompt: &str) -> String {
    // Like ssh: what follows a colon is a secret, and typing it does not show.
    echo(!prompt.ends_with(": "));
    print!("{prompt}");
    let _ = std::io::stdout().flush();
    let mut line = String::new();
    if std::io::stdin().lock().read_line(&mut line).unwrap_or(0) == 0 {
        std::process::exit(255);
    }
    echo(true);
    line.trim().to_string()
}

#[cfg(windows)]
fn echo(on: bool) {
    use std::os::windows::io::{AsRawHandle, RawHandle};
    const ECHO: u32 = 0x0004;
    unsafe extern "system" {
        fn GetConsoleMode(handle: RawHandle, mode: *mut u32) -> i32;
        fn SetConsoleMode(handle: RawHandle, mode: u32) -> i32;
    }
    let handle = std::io::stdin().as_raw_handle();
    let mut mode = 0;
    unsafe {
        if GetConsoleMode(handle, &mut mode) != 0 {
            SetConsoleMode(handle, if on { mode | ECHO } else { mode & !ECHO });
        }
    }
}

#[cfg(not(windows))]
fn echo(on: bool) {
    let _ = std::process::Command::new("stty").arg(if on { "echo" } else { "-echo" }).status();
}

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let (mut log, mut port, mut user, mut host, mut options) = (None, "22".to_string(), "me".to_string(), String::new(), String::new());
    let mut it = args.iter();
    while let Some(a) = it.next() {
        match a.as_str() {
            "-E" => log = it.next().map(PathBuf::from),
            "-p" => port = it.next().cloned().unwrap_or(port),
            "-l" => user = it.next().cloned().unwrap_or(user),
            "-o" | "-i" | "-J" | "-F" | "-L" | "-R" | "-D" => options += &format!("{a} {}\n", it.next().cloned().unwrap_or_default()),
            x if x.starts_with('-') => {}
            x if host.is_empty() => match x.rsplit_once('@') {
                Some((u, h)) => (user, host) = (u.to_string(), h.to_string()),
                None => host = x.to_string(),
            },
            _ => {}
        }
    }
    let after = options.lines().find_map(|l| l.strip_prefix("-o LocalCommand=")).map(str::to_string);
    let f = Fake { log, after, host, user, port, options };
    run(&f);
}

fn run(f: &Fake) {
    let (host, user, port) = (f.host.as_str(), f.user.as_str(), f.port.as_str());
    let kind = host.split(['.', '-']).next().unwrap_or("");
    let pace = if kind == "slow" { 2500 } else { 350 };
    let addr = "10.20.1.12";
    f.log("debug1: OpenSSH_10.6p2, OpenSSL 4.1.0 23 Oct 2026");
    if kind == "nokey" {
        println!("Warning: Identity file C:/keys/id_ed25519 not accessible: No such file or directory.");
    }
    if f.memory("down").exists() {
        wait(pace);
        f.fail(&[&format!("ssh: connect to host {host} port {port}: Connection refused")]);
    }
    match kind {
        "notfound" => {
            wait(900);
            f.fail(&[&format!("ssh: Could not resolve hostname {host}: No such host is known.")]);
        }
        "weird" => {
            wait(pace);
            ask("Enter the word of the day: ");
        }
        _ => {}
    }
    f.log(&format!("debug1: Connecting to {host} [{addr}] port {port}."));
    wait(pace);
    match kind {
        "offline" => f.fail(&[&format!("ssh: connect to host {host} port {port}: Network is unreachable")]),
        "refused" => f.fail(&[&format!("ssh: connect to host {host} port {port}: Connection refused")]),
        "timeout" => {
            wait(15_000);
            f.fail(&[&format!("ssh: connect to host {host} port {port}: Connection timed out")]);
        }
        _ => {}
    }
    f.log("debug1: Connection established.");
    f.log("debug1: Remote protocol version 2.0, remote software version OpenSSH_9.6p1");
    if kind == "cipher" && !f.options.contains("KexAlgorithms") {
        wait(pace);
        f.fail(&[&format!("Unable to negotiate with {addr} port {port}: no matching key exchange method found. Their offer: diffie-hellman-group1-sha1,diffie-hellman-group14-sha1")]);
    }
    f.log(&format!("debug1: Authenticating to {host}:{port} as '{user}'"));
    wait(pace);
    f.log(&format!("debug1: Server host key: ssh-ed25519 {FINGERPRINT}"));
    trust(f, kind);
    f.log("debug1: SSH2_MSG_NEWKEYS sent");
    f.log("debug1: SSH2_MSG_NEWKEYS received");
    wait(pace);
    sign_in(f, kind);
    after_sign_in(f);
    f.log(&format!("Authenticated to {host} ([{addr}]:{port}) using \"publickey\"."));
    wait(pace);
    f.log("debug1: Entering interactive session.");
    if kind == "shell" {
        wait(200);
        println!("This account is currently not available.");
        f.log("debug1: Exit status 1");
        std::process::exit(1);
    }
    shell(f);
}

/// ssh runs `LocalCommand` through the shell once it is signed in.
fn after_sign_in(f: &Fake) {
    let Some(command) = &f.after else { return };
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        let _ = std::process::Command::new("cmd").raw_arg(format!("/c {command}")).status();
    }
    #[cfg(not(windows))]
    {
        let _ = std::process::Command::new("sh").args(["-c", command]).status();
    }
}

fn trust(f: &Fake, kind: &str) {
    let (host, port) = (f.host.as_str(), f.port.as_str());
    let name = if port == "22" { host.to_string() } else { format!("[{host}]:{port}") };
    // `UserKnownHostsFile` given for this run replaces what is remembered.
    let own = f.options.lines().find_map(|l| l.split_once("UserKnownHostsFile=")).map(|(_, p)| PathBuf::from(p.trim_matches('"')));
    let file = own.unwrap_or_else(|| f.memory("known"));
    let saved = std::fs::read_to_string(&file).ok();
    if kind == "changed" && saved.as_ref().is_none_or(|s| s.contains(&name)) {
        if saved.is_none() {
            let _ = std::fs::write(&file, format!("{name} {OLD_KEY}\n"));
        }
        let at = file.display();
        f.fail(&[
            "@@@@@@@@@@@@@@@@@@@@@@@@@@@@@@@@@@@@@@@@@@@@@@@@@@@@@@@@@@@",
            "@    WARNING: REMOTE HOST IDENTIFICATION HAS CHANGED!     @",
            "@@@@@@@@@@@@@@@@@@@@@@@@@@@@@@@@@@@@@@@@@@@@@@@@@@@@@@@@@@@",
            "IT IS POSSIBLE THAT SOMEONE IS DOING SOMETHING NASTY!",
            "Someone could be eavesdropping on you right now (man-in-the-middle attack)!",
            "The fingerprint for the ED25519 key sent by the remote host is",
            &format!("{FINGERPRINT}."),
            &format!("Offending ED25519 key in {at}:1"),
            &format!("Host key for {name} has changed and you have requested strict checking."),
            "Host key verification failed.",
        ]);
    }
    let unknown = matches!(kind, "first" | "changed") && saved.is_none_or(|s| !s.contains(&name));
    if !unknown {
        f.log(&format!("debug1: Host '{name}' is known and matches the ED25519 host key."));
        return;
    }
    println!("The authenticity of host '{host} (10.20.1.12)' can't be established.");
    println!("ED25519 key fingerprint is {FINGERPRINT}.");
    println!("This key is not known by any other names.");
    let mut answer = ask("Are you sure you want to continue connecting (yes/no/[fingerprint])? ");
    while answer != "yes" && answer != "no" && answer != FINGERPRINT {
        answer = ask("Please type 'yes', 'no' or the fingerprint: ");
    }
    if answer == "no" {
        f.fail(&["Host key verification failed."]);
    }
    let _ = std::fs::write(&file, format!("{name} {OLD_KEY}\n"));
    f.log(&format!("Warning: Permanently added '{name}' (ED25519) to the list of known hosts."));
}

fn sign_in(f: &Fake, kind: &str) {
    let (host, user) = (f.host.as_str(), f.user.as_str());
    let denied = |how: &str| format!("{user}@{host}: Permission denied ({how}).");
    match kind {
        "password" | "impostor" => {
            f.log("debug1: Next authentication method: password");
            if kind == "impostor" {
                f.log(&format!("Authenticated to {host} ([10.20.1.12]:22) using \"password\"."));
                f.log("debug1: Entering interactive session.");
            }
            for tries in 0..3 {
                if ask(&format!("{user}@{host}'s password: ")) == "letmein" {
                    return;
                }
                println!();
                wait(700);
                if tries < 2 {
                    f.log("Permission denied, please try again.");
                }
            }
            f.fail(&[&denied("publickey,password")]);
        }
        "passphrase" => {
            f.log("debug1: Next authentication method: publickey");
            while ask("Enter passphrase for key 'C:/keys/id_ed25519': ") != "letmein" {}
        }
        "code" => {
            f.log("debug1: Next authentication method: keyboard-interactive");
            if ask(&format!("({user}@{host}) Verification code: ")) != "123456" {
                f.fail(&[&denied("keyboard-interactive")]);
            }
        }
        _ => {
            f.log("debug1: Next authentication method: publickey");
            wait(200);
            match kind {
                "credential" | "nokey" => f.fail(&[&denied("publickey")]),
                "locked" => f.fail(&[&format!("Received disconnect from 10.20.1.12 port {}:2: Too many authentication failures", f.port)]),
                _ => {}
            }
        }
    }
}

fn shell(f: &Fake) -> ! {
    println!("\r\nWelcome to Ubuntu 24.04.2 LTS (GNU/Linux 6.8.0 x86_64)\r\n");
    loop {
        let line = ask(&format!("{}@{}:~$ ", f.user, f.host));
        match line.as_str() {
            "exit" => {
                f.log("debug1: Exit status 0");
                std::process::exit(0);
            }
            "drop" | "drop-down" => {
                if line == "drop-down" {
                    let _ = std::fs::write(f.memory("down"), "");
                }
                f.log("client_loop: send disconnect: Connection reset");
                f.log("debug1: Exit status -1");
                std::process::exit(255);
            }
            "freeze" => {
                // Real ssh keeps this terminal raw and the server echoes. A Unix terminal
                // would echo by itself, so a frozen server would still seem to answer.
                echo(false);
                loop {
                    wait(60_000);
                }
            }
            "sudo" => {
                ask(&format!("[sudo] password for {}: ", f.user));
            }
            "" => {}
            other => println!("{other}: done"),
        }
    }
}
