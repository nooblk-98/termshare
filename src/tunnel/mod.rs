//! Remote access: a tunnel program gives this PC a public HTTPS address that leads to
//! the remote listener of `mcp`, and to nothing else. It is off when the app starts.
//!
//! A `Provider` says how to run one kind of tunnel and what its output means. The
//! engine here does the rest: start, stop, state, log, and the end of the process.

pub mod cloudflared;
pub mod install;
pub mod setup;

use crate::hub::{Hub, Source};
use serde::Serialize;
use std::collections::VecDeque;
use std::io::{BufRead, BufReader};
use std::path::Path;
use std::process::{Child, Command, Stdio};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex, MutexGuard};

/// Lines of the tunnel's own log that are kept.
const LOG_LINES: usize = 200;

#[derive(Serialize, ts_rs::TS, Clone, Copy, Debug, Default, PartialEq, Eq)]
#[serde(rename_all = "kebab-case")]
#[ts(export)]
pub enum TunnelState {
    #[default]
    Off,
    Starting,
    On,
    Failed,
}

/// What the window shows about remote access.
#[derive(Serialize, ts_rs::TS, Clone, Debug, Default, PartialEq)]
#[ts(export)]
pub struct RemoteView {
    pub state: TunnelState,
    /// Public address without a path, such as https://example.trycloudflare.com.
    pub url: Option<String>,
    pub problem: Option<String>,
    /// The tunnel program is on this PC.
    pub installed: bool,
    pub installing: bool,
    /// Host name of the tunnel that "Set up with Cloudflare" made.
    pub own: Option<String>,
    /// That setup, while it runs.
    pub setup: Option<SetupStep>,
}

#[derive(Serialize, ts_rs::TS, Clone, Debug, PartialEq)]
#[ts(export)]
pub struct SetupStep {
    pub step: String,
    /// The sign-in page, for when the browser did not open.
    pub url: Option<String>,
}

/// What a line of the tunnel's output tells.
#[derive(Debug, PartialEq, Eq)]
pub enum Seen {
    /// The public address it was given.
    Address(String),
    /// Traffic can reach this PC now.
    Connected,
    /// Why it may stop.
    Problem(String),
}

/// One way to make this PC reachable.
pub trait Provider: Send {
    /// The public address, when it is known before the tunnel runs.
    fn address(&self) -> Option<String>;
    /// How to run the tunnel to `127.0.0.1:port`.
    fn command(&self, program: &Path, port: u16) -> Command;
    fn read(&self, line: &str) -> Vec<Seen>;
}

#[derive(Default)]
struct Inner {
    state: TunnelState,
    url: Option<String>,
    problem: Option<String>,
    log: VecDeque<String>,
    /// Goes up with every start and stop, so that a late line of an old run is ignored.
    run: u64,
    child: Option<Child>,
    server: Option<crate::mcp::RemoteServer>,
    /// Ends the child also when termshare itself dies.
    job: Option<Job>,
}

#[derive(Default)]
pub struct Tunnel {
    inner: Mutex<Inner>,
    pub installing: AtomicBool,
    pub setup: Mutex<Option<SetupStep>>,
    pub cancel_setup: AtomicBool,
}

impl Tunnel {
    fn lock(&self) -> MutexGuard<'_, Inner> {
        self.inner.lock().unwrap_or_else(|e| e.into_inner())
    }

    pub fn view(&self) -> RemoteView {
        let inner = self.lock();
        RemoteView {
            state: inner.state,
            url: inner.url.clone(),
            problem: inner.problem.clone(),
            installed: install::present(),
            installing: self.installing.load(Ordering::SeqCst),
            own: setup::own(&crate::settings::data_dir()).map(|o| o.hostname),
            setup: self.setup.lock().unwrap_or_else(|e| e.into_inner()).clone(),
        }
    }

    pub fn log(&self) -> Vec<String> {
        self.lock().log.iter().cloned().collect()
    }

    /// Show why remote access could not be turned on.
    pub fn fail(&self, problem: String) {
        let mut inner = self.lock();
        inner.state = TunnelState::Failed;
        inner.url = None;
        inner.problem = Some(problem);
    }

    /// Open the remote listener on `port`, then run the tunnel to it. Agents that come
    /// through have to show `token`.
    pub fn start(&self, hub: &Arc<Hub>, provider: Box<dyn Provider>, program: &Path, port: u16, token: String) -> Result<(), String> {
        let mut inner = self.lock();
        if matches!(inner.state, TunnelState::Starting | TunnelState::On) {
            return Err("Remote access is already on.".into());
        }
        let server = crate::mcp::start_remote(hub, port)?;
        let mut command = provider.command(program, port);
        command.stdin(Stdio::null()).stdout(Stdio::null()).stderr(Stdio::piped());
        crate::update::hide_console(&mut command);
        let mut child = command.spawn().map_err(|e| format!("The tunnel program did not start: {e}"))?;
        let job = Job::around(&child);
        let output = child.stderr.take().ok_or("The tunnel program has no output.")?;
        inner.run += 1;
        let run = inner.run;
        inner.state = TunnelState::Starting;
        inner.url = provider.address();
        inner.problem = None;
        inner.log.clear();
        inner.child = Some(child);
        inner.server = Some(server);
        inner.job = job;
        *hub.remote_token.lock().unwrap_or_else(|e| e.into_inner()) = Some(token);
        drop(inner);
        hub.log(Source::System, "you", 0, "turned remote access on");
        let hub = hub.clone();
        std::thread::spawn(move || watch(&hub, run, &*provider, output));
        Ok(())
    }

    /// Turn remote access off. Nothing an agent asked for over it can still be allowed.
    pub fn stop(&self, hub: &Hub) {
        let was_on = {
            let mut inner = self.lock();
            let was_on = matches!(inner.state, TunnelState::Starting | TunnelState::On);
            inner.run += 1;
            inner.state = TunnelState::Off;
            inner.url = None;
            inner.problem = None;
            take_down(hub, &mut inner);
            was_on
        };
        hub.drop_remote_agents();
        if was_on {
            hub.log(Source::System, "you", 0, "turned remote access off");
        }
        hub.wake();
    }
}

fn take_down(hub: &Hub, inner: &mut Inner) {
    // First, so that no request gets through while the rest goes.
    *hub.remote_token.lock().unwrap_or_else(|e| e.into_inner()) = None;
    inner.server = None;
    if let Some(mut child) = inner.child.take() {
        let _ = child.kill();
        let _ = child.wait();
    }
    inner.job = None;
}

/// Follow the tunnel's output until it ends.
fn watch(hub: &Hub, run: u64, provider: &dyn Provider, output: impl std::io::Read) {
    let mut last_problem = None;
    let mut lines = BufReader::new(output);
    let mut raw = vec![];
    loop {
        raw.clear();
        if !matches!(lines.read_until(b'\n', &mut raw), Ok(n) if n > 0) {
            break;
        }
        let line = String::from_utf8_lossy(&raw).trim_end().to_string();
        let mut inner = hub.tunnel.lock();
        if inner.run != run {
            return;
        }
        let was_on = inner.state == TunnelState::On;
        for seen in provider.read(&line) {
            match seen {
                Seen::Address(url) => inner.url = Some(url),
                Seen::Connected => inner.state = TunnelState::On,
                Seen::Problem(why) => last_problem = Some(why),
            }
        }
        if inner.log.len() >= LOG_LINES {
            inner.log.pop_front();
        }
        inner.log.push_back(line.chars().take(500).collect());
        let came_on = !was_on && inner.state == TunnelState::On;
        drop(inner);
        if came_on {
            for s in hub.sessions() {
                hub.share_for_remote(&s);
            }
        }
        hub.wake();
    }
    // It ended by itself.
    {
        let mut inner = hub.tunnel.lock();
        if inner.run != run {
            return;
        }
        inner.state = TunnelState::Failed;
        inner.url = None;
        inner.problem = Some(last_problem.unwrap_or_else(|| "The tunnel program stopped.".into()));
        take_down(hub, &mut inner);
    }
    hub.drop_remote_agents();
    hub.log(Source::System, "system", 0, "remote access stopped: the tunnel ended");
    hub.wake();
}

/// A Windows job that ends its processes when it is closed, also by a crash.
#[cfg_attr(not(windows), allow(dead_code))]
struct Job {
    #[cfg(windows)]
    _handle: std::os::windows::io::OwnedHandle,
}

impl Job {
    #[cfg(windows)]
    fn around(child: &Child) -> Option<Job> {
        use std::os::windows::io::{AsRawHandle, FromRawHandle, OwnedHandle};
        use windows_sys::Win32::System::JobObjects::{
            AssignProcessToJobObject, CreateJobObjectW, JOB_OBJECT_LIMIT_KILL_ON_JOB_CLOSE, JOBOBJECT_EXTENDED_LIMIT_INFORMATION,
            JobObjectExtendedLimitInformation, SetInformationJobObject,
        };
        // SAFETY: the new handle is owned right away, `info` has the size that is given,
        // and the child's handle is open while `child` lives.
        unsafe {
            let raw = CreateJobObjectW(std::ptr::null(), std::ptr::null());
            if raw.is_null() {
                return None;
            }
            let job = OwnedHandle::from_raw_handle(raw.cast());
            let mut info: JOBOBJECT_EXTENDED_LIMIT_INFORMATION = std::mem::zeroed();
            info.BasicLimitInformation.LimitFlags = JOB_OBJECT_LIMIT_KILL_ON_JOB_CLOSE;
            let set = SetInformationJobObject(raw, JobObjectExtendedLimitInformation, (&raw const info).cast(), size_of_val(&info) as u32);
            (set != 0 && AssignProcessToJobObject(raw, child.as_raw_handle().cast()) != 0).then_some(Job { _handle: job })
        }
    }

    #[cfg(not(windows))]
    fn around(_: &Child) -> Option<Job> {
        None
    }
}

#[cfg(all(test, windows))]
mod tests {
    use super::*;
    use std::time::Duration;

    /// Stands in for a tunnel: a shell that says a few lines and then waits or ends.
    struct Fake(&'static str);

    impl Provider for Fake {
        fn address(&self) -> Option<String> {
            None
        }

        fn command(&self, _: &Path, _: u16) -> Command {
            let mut c = Command::new("powershell.exe");
            c.args(["-NoProfile", "-NonInteractive", "-Command", self.0]);
            c
        }

        fn read(&self, line: &str) -> Vec<Seen> {
            cloudflared::Quick { config: Default::default() }.read(line)
        }
    }

    fn until(hub: &Hub, want: TunnelState) -> RemoteView {
        for _ in 0..600 {
            let v = hub.tunnel.view();
            if v.state == want {
                return v;
            }
            std::thread::sleep(Duration::from_millis(50));
        }
        panic!("never {want:?}: {:?} {:?}", hub.tunnel.view(), hub.tunnel.log());
    }

    #[cfg(windows)]
    #[test]
    fn turns_on_reads_the_address_and_turns_off() {
        let hub = Hub::new(Default::default(), "tok".into());
        let fake = Fake(
            "[Console]::Error.WriteLine('INF |  https://one-two.trycloudflare.com  |'); \
             [Console]::Error.WriteLine('INF Registered tunnel connection'); Start-Sleep 60",
        );
        hub.tunnel.start(&hub, Box::new(fake), Path::new("unused"), 48120, "remote".into()).unwrap();
        let on = until(&hub, TunnelState::On);
        assert_eq!(on.url.as_deref(), Some("https://one-two.trycloudflare.com"));
        assert!(hub.remote_on());
        assert!(hub.tunnel.start(&hub, Box::new(Fake("")), Path::new("unused"), 48121, "x".into()).is_err(), "only one at a time");
        hub.tunnel.stop(&hub);
        assert!(!hub.remote_on() && hub.tunnel.view().url.is_none());
        assert_eq!(hub.tunnel.view().state, TunnelState::Off);
    }

    #[cfg(windows)]
    #[test]
    fn a_tunnel_that_ends_by_itself_closes_remote_access() {
        let hub = Hub::new(Default::default(), "tok".into());
        let fake = Fake("[Console]::Error.WriteLine('ERR no network'); exit 1");
        hub.tunnel.start(&hub, Box::new(fake), Path::new("unused"), 48122, "remote".into()).unwrap();
        let failed = until(&hub, TunnelState::Failed);
        assert_eq!(failed.problem.as_deref(), Some("no network"));
        assert!(!hub.remote_on());
    }
}
