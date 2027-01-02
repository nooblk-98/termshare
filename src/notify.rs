//! Windows notifications while the app is in the background.
//!
//! What a toast says and offers is decided here as plain data, so it can be tested;
//! `windows_toast` only draws it. A toast can allow a command only when the whole
//! command was readable on it, and only the very request it was made for.

use crate::hub::{Decision, Hub, Pending, Session};
use crate::safety::Class;
use crate::settings::{AllowFromToast, NotifyPrefs};
use crate::window;
use serde::Serialize;
use std::collections::{HashMap, HashSet};
use std::sync::atomic::Ordering;
use std::sync::{Arc, Mutex, OnceLock, Weak};
use std::time::{Duration, Instant};
use tauri::{AppHandle, Emitter};

/// Only commands that take longer than this are worth a toast.
const LONG: Duration = Duration::from_secs(30);
/// Say that access ends this long before it does.
const SOON: Duration = Duration::from_secs(5 * 60);
/// Longest command that is fully readable on a toast, even in wide letters.
const FITS: usize = 64;
/// The approvals share one toast, so they never pile up.
const APPROVALS: &str = "approvals";

#[derive(Clone, Debug, PartialEq)]
enum Action {
    /// Allow this request if it still waits.
    Allow(u32),
    Deny(Vec<u32>),
    /// Bring the window forward, at this session if there is one.
    Show(Option<u32>),
    ShowProfiles,
    Reconnect(u32),
    /// Give the agent more time in a session whose access ends at `until`.
    Extend { session: u32, until: Instant },
    /// Only close the toast.
    Nothing,
}

#[derive(Clone, Debug, PartialEq)]
struct Toast {
    /// A newer toast with the same tag replaces the older one.
    tag: String,
    title: String,
    command: Option<String>,
    text: String,
    /// Ids and names to choose from. The first one is picked already.
    choices: Vec<(&'static str, &'static str)>,
    buttons: Vec<(&'static str, Action)>,
    /// What a click beside the buttons does.
    click: Action,
    /// Stays on screen with a sound. Others are silent and leave by themselves.
    urgent: bool,
}

impl Toast {
    fn new(tag: impl Into<String>, title: impl Into<String>, text: impl Into<String>) -> Toast {
        Toast { tag: tag.into(), title: title.into(), command: None, text: text.into(), choices: vec![], buttons: vec![], click: Action::Show(None), urgent: false }
    }
}

const EXTRA_TIME: [(&str, &str); 3] = [("15", "15 more minutes"), ("60", "1 more hour"), ("0", "Until I stop it")];

#[derive(Default)]
struct State {
    /// Approvals the user was told about, here or in the window.
    known: HashSet<u32>,
    /// The approvals toast on screen: its requests, and whether it hides the details.
    shown: Option<(Vec<u32>, bool)>,
    /// Agents that already joined a session.
    joined: HashSet<(u32, String)>,
    /// Access limits the user was warned about, by session.
    warned: HashMap<u32, Instant>,
}

#[derive(Default)]
pub struct Notifier {
    to: OnceLock<(Weak<Hub>, AppHandle)>,
    state: Mutex<State>,
}

/// Where the page should go after a click on a toast.
#[derive(Serialize, ts_rs::TS, Clone, Debug)]
#[ts(export)]
pub struct Goto {
    pub session: Option<u32>,
    pub profiles: bool,
}

impl Notifier {
    /// Toasts are shown from here on.
    pub fn start(&self, hub: &Arc<Hub>, app: &AppHandle) {
        let _ = self.to.set((Arc::downgrade(hub), app.clone()));
    }

    /// Keep toasts in step with what waits. Runs after every change and once a second.
    pub fn tick(&self, hub: &Hub) {
        self.approvals(hub);
        self.access_ending(hub);
    }

    fn approvals(&self, hub: &Hub) {
        // Read before the other locks are taken, so none of them is held inside another.
        // Paused agents get no answer, so there is nothing to ask.
        let prefs = wanted(hub, |n| n.approvals).filter(|_| !hub.paused.load(Ordering::SeqCst));
        let names: HashMap<u32, String> = hub.sessions().iter().map(|s| (s.id, s.name())).collect();
        let pending = hub.pending.lock().unwrap_or_else(|e| e.into_inner());
        let mut st = self.state.lock().unwrap_or_else(|e| e.into_inner());
        if pending.is_empty() && st.shown.is_none() {
            return st.known.clear();
        }
        let ids: Vec<u32> = pending.iter().map(|p| p.id).collect();
        let news = ids.iter().any(|id| !st.known.contains(id));
        st.known = ids.iter().copied().collect();
        let Some(prefs) = prefs.filter(|_| !ids.is_empty()) else {
            if st.shown.take().is_some() {
                self.remove(APPROVALS);
            }
            return;
        };
        let locked = screen_locked();
        let hide = locked && prefs.hide_when_locked;
        if st.shown.as_ref() == Some(&(ids.clone(), hide)) {
            return;
        }
        st.shown = Some((ids, hide));
        drop(st);
        let name = |id: u32| names.get(&id).cloned().unwrap_or_else(|| "a closed session".to_string());
        let toast = approvals_toast(&pending, name, if locked { AllowFromToast::Never } else { prefs.allow }, hide);
        drop(pending);
        self.show(toast, news);
    }

    fn access_ending(&self, hub: &Hub) {
        for s in hub.sessions() {
            let Some(until) = *s.access_until.lock().unwrap_or_else(|e| e.into_inner()) else { continue };
            let left = until.saturating_duration_since(Instant::now());
            if left.is_zero() || left > SOON {
                continue;
            }
            let agent = hub.client_snapshot().into_iter().map(|(_, c)| c).find(|c| c.sessions.contains(&s.id) && !c.is_idle());
            let Some(agent) = agent else { continue };
            let Some(prefs) = wanted(hub, |n| n.access_ending) else { continue };
            if self.state.lock().unwrap_or_else(|e| e.into_inner()).warned.insert(s.id, until) == Some(until) {
                continue;
            }
            let minutes = left.as_secs().div_ceil(60);
            let locked = screen_locked();
            let hide = locked && prefs.hide_when_locked;
            let soon = if minutes == 1 { "in a minute".to_string() } else { format!("in {minutes} minutes") };
            let mut t = if hide {
                Toast::new(format!("access-{}", s.id), format!("An agent's access ends {soon}"), "Unlock to give it more time.")
            } else {
                Toast::new(format!("access-{}", s.id), format!("Access to {} ends {soon}", s.name()), format!("{} is still working there.", agent.name))
            };
            t.urgent = true;
            t.click = Action::Show(Some(s.id));
            if !locked {
                t.choices = EXTRA_TIME.to_vec();
                t.buttons = vec![("Extend", Action::Extend { session: s.id, until }), ("Let it end", Action::Nothing)];
            }
            self.show(t, true);
        }
    }

    /// An agent used a join code.
    pub fn joined(&self, hub: &Hub, s: &Session, client: &str, agent: &str) {
        if !self.state.lock().unwrap_or_else(|e| e.into_inner()).joined.insert((s.id, client.to_string())) {
            return;
        }
        let text = match s.access_left() {
            Some(left) => format!("Access: {}, for {}.", s.profile_name(), duration(left)),
            None => format!("Access: {}, until you end it.", s.profile_name()),
        };
        let mut t = Toast::new(format!("join-{}", s.id), format!("{agent} joined {}", s.name()), text);
        t.buttons = vec![("Show", Action::Show(Some(s.id)))];
        self.inform(hub, |n| n.joins, t, "An agent joined a session");
    }

    /// A command ended. `cmd` is missing when only the prompt told us.
    pub fn finished(&self, hub: &Hub, s: &Session, cmd: Option<&str>, took: Duration, code: Option<i32>) {
        if took <= LONG {
            return;
        }
        let end = match code {
            Some(0) => "No errors.".to_string(),
            Some(c) => format!("It ended with an error (code {c})."),
            None => String::new(),
        };
        let mut t = Toast::new(format!("done-{}", s.id), format!("Finished on {}", s.name()), format!("Took {}. {end}", duration(took)));
        t.command = cmd.map(shorten);
        t.buttons = vec![("Show", Action::Show(Some(s.id)))];
        self.inform(hub, |n| n.long_commands, t, "A command finished");
    }

    /// Reconnecting was tried and given up.
    pub fn lost(&self, hub: &Hub, s: &Session, tries: u32) {
        let tried = if tries == 1 { "One try to reconnect failed.".to_string() } else { format!("{tries} tries to reconnect failed.") };
        let mut t = Toast::new(format!("lost-{}", s.id), format!("{} is disconnected", s.name()), format!("{tried} Anything running there may have stopped."));
        t.buttons = vec![("Reconnect", Action::Reconnect(s.id)), ("Show", Action::Show(Some(s.id)))];
        self.inform(hub, |n| n.connection_lost, t, "A connection was lost");
    }

    /// A profile refused what an agent wanted to run.
    pub fn stopped(&self, hub: &Hub, s: &Session, agent: &str, what: &str, rule: Option<&str>) {
        let why = match rule {
            Some(r) => format!("Your rule \"{r}\" does not allow it."),
            None => format!("The {} profile does not allow it.", s.profile_name()),
        };
        let mut t = Toast::new(format!("stop-{}", s.id), format!("Stopped a command on {}", s.name()), format!("{agent} tried it. {why}"));
        t.command = Some(shorten(what));
        t.buttons = vec![(if rule.is_some() { "See the rule" } else { "See the profile" }, Action::ShowProfiles)];
        self.inform(hub, |n| n.command_stopped, t, "A command was stopped");
    }

    /// Show something that needs no answer. `hidden` is the title without any details.
    fn inform(&self, hub: &Hub, on: impl Fn(&NotifyPrefs) -> bool, mut t: Toast, hidden: &str) {
        let Some(prefs) = wanted(hub, on) else { return };
        if screen_locked() && prefs.hide_when_locked {
            t = Toast { title: hidden.into(), command: None, text: "Unlock to see more.".into(), buttons: vec![], ..t };
        }
        self.show(t, true);
    }

    /// A harmless example, so the user sees where notifications turn up.
    pub fn test(&self) -> Result<(), String> {
        self.show(Toast::new("test", "This is a test", "Notifications from TermShare look like this."), true);
        allowed_by_windows()
    }

    /// Take away everything: a toast of a closed app could not do anything.
    pub fn clear(&self) {
        windows_toast::clear();
    }

    fn remove(&self, tag: &str) {
        windows_toast::send(windows_toast::Job::Remove(tag.into()));
    }

    /// `pop`: slide in over other windows. Otherwise it only changes in the notification centre.
    fn show(&self, t: Toast, pop: bool) {
        let Some((hub, app)) = self.to.get().cloned() else { return };
        let act = {
            let t = t.clone();
            move |button: Option<usize>, choice: Option<String>| {
                let Some(hub) = hub.upgrade() else { return };
                let action = button.and_then(|i| t.buttons.get(i)).map_or(&t.click, |(_, a)| a);
                let allowed = if screen_locked() { &Action::Show(None) } else { action };
                if let Some(to) = run(&hub, allowed, choice.as_deref()) {
                    window::show(&app);
                    let _ = app.emit("goto", to);
                }
            }
        };
        windows_toast::send(windows_toast::Job::Show { toast: t, pop, act: Box::new(act) });
    }
}

/// The preferences, if this kind of notification should be shown now. In the
/// foreground the window itself says all of it.
fn wanted(hub: &Hub, on: impl Fn(&NotifyPrefs) -> bool) -> Option<NotifyPrefs> {
    let st = hub.settings.lock().unwrap_or_else(|e| e.into_inner());
    (st.notifications && on(&st.notify) && !hub.window_focused.load(Ordering::SeqCst)).then_some(st.notify)
}

/// Do what a button says. Returns where to go when the window is needed.
fn run(hub: &Arc<Hub>, action: &Action, choice: Option<&str>) -> Option<Goto> {
    let go = |session| Some(Goto { session, profiles: false });
    match action {
        Action::Allow(id) => {
            // Ids are never used twice, so this is the request the toast showed.
            let never = hub.settings.lock().unwrap_or_else(|e| e.into_inner()).notify.allow == AllowFromToast::Never;
            let waits = !never && !hub.paused.load(Ordering::SeqCst) && hub.pending.lock().unwrap_or_else(|e| e.into_inner()).iter().any(|p| p.id == *id && readable(p));
            if !waits {
                return go(None);
            }
            hub.resolve(*id, Decision::Once);
            None
        }
        Action::Deny(ids) => {
            ids.iter().for_each(|id| hub.resolve(*id, Decision::Deny));
            None
        }
        Action::Show(session) => go(*session),
        Action::ShowProfiles => Some(Goto { session: None, profiles: true }),
        Action::Reconnect(id) => {
            hub.reconnect(*id);
            None
        }
        Action::Extend { session, until } => {
            let s = hub.get(*session)?;
            let mut now = s.access_until.lock().unwrap_or_else(|e| e.into_inner());
            // Changed or over in the meantime: the user decides in the window.
            if *now != Some(*until) || *until <= Instant::now() {
                return go(Some(*session));
            }
            *now = match choice {
                Some("60") => Some(*until + Duration::from_secs(3600)),
                Some("0") => None,
                _ => Some(*until + Duration::from_secs(15 * 60)),
            };
            drop(now);
            hub.wake();
            None
        }
        Action::Nothing => None,
    }
}

/// It is a command to run (not a connection or keys for a program), it can be read
/// whole on a toast, and it is not known to do harm. Letters outside plain ASCII may be
/// invisible or turn the text around; long gaps may push the rest out of sight.
fn readable(p: &Pending) -> bool {
    p.editable && p.session.is_some() && !matches!(p.class, Class::Dangerous(_)) && p.what.len() <= FITS && p.what.chars().all(|c| c == ' ' || c.is_ascii_graphic()) && !p.what.contains("   ")
}

/// One line that fits a toast.
fn shorten(text: &str) -> String {
    let line = text.lines().next().unwrap_or_default();
    let cut: String = line.chars().filter(|c| !c.is_control()).take(80).collect();
    if cut.len() < text.trim_end().len() { format!("{cut}…") } else { cut }
}

fn duration(d: Duration) -> String {
    let (m, s) = (d.as_secs() / 60, d.as_secs() % 60);
    match (m / 60, m % 60) {
        (0, 0) => format!("{s} s"),
        (0, m) if s == 0 => format!("{m} min"),
        (0, m) => format!("{m} min {s} s"),
        (h, 0) => format!("{h} h"),
        (h, m) => format!("{h} h {m} min"),
    }
}

fn approvals_toast(pending: &[Pending], name: impl Fn(u32) -> String, allow: AllowFromToast, hide: bool) -> Toast {
    let first = &pending[0];
    let mut t = if hide {
        let who = if pending.iter().all(|p| p.agent == first.agent) { first.agent.as_str() } else { "An agent" };
        Toast::new(APPROVALS, format!("{who} is waiting for you"), "Unlock to see what it wants to do.")
    } else if let [p] = pending {
        one_approval(p, name, allow)
    } else {
        let mut places: Vec<(String, usize)> = vec![];
        for p in pending {
            let place = p.session.map_or_else(|| "a new session".to_string(), &name);
            match places.iter_mut().find(|(n, _)| *n == place) {
                Some((_, n)) => *n += 1,
                None => places.push((place, 1)),
            }
        }
        let list: Vec<String> = places.iter().map(|(place, n)| format!("{n} on {place}")).collect();
        let mut t = Toast::new(APPROVALS, format!("{} requests are waiting", pending.len()), format!("{}. The oldest has waited {}.", list.join(", "), duration(first.since.elapsed())));
        t.click = Action::Show(first.session);
        t.buttons = vec![("Review all", t.click.clone()), ("Deny all", Action::Deny(pending.iter().map(|p| p.id).collect()))];
        t
    };
    t.urgent = true;
    t
}

fn one_approval(p: &Pending, name: impl Fn(u32) -> String, allow: AllowFromToast) -> Toast {
    let review = Action::Show(p.session);
    let deny = ("Deny", Action::Deny(vec![p.id]));
    let place = p.session.map(name);
    let profile = p.ruling.as_ref().map_or(String::new(), |r| format!(", {}", r.profile));
    let fits = match allow {
        AllowFromToast::WhenItFits => true,
        AllowFromToast::NotProduction => p.ruling.as_ref().is_none_or(|r| r.profile != "Production"),
        AllowFromToast::Never => false,
    } && readable(p);
    let mut t;
    if fits {
        let title = place.map_or_else(|| "Allow this?".to_string(), |n| format!("Run this on {n}?"));
        let why = p.ruling.as_ref().and_then(|r| r.rule.as_ref()).map_or(String::new(), |r| format!(" Your rule \"{r}\" asks first."));
        t = Toast::new(APPROVALS, title, format!("{}{profile}.{why}", p.agent));
        t.command = Some(p.what.clone());
        t.buttons = vec![("Allow once", Action::Allow(p.id)), deny, ("Review", review.clone())];
    } else {
        let title = match place {
            Some(n) if p.editable => format!("Review a command for {n}"),
            Some(n) => format!("Review a request for {n}"),
            None => "Review a request".to_string(),
        };
        let why = match &p.class {
            Class::Dangerous(why) => format!("It may do harm ({why}), so read it in full before you allow it."),
            _ => "Read it in full before you allow it.".to_string(),
        };
        t = Toast::new(APPROVALS, title, format!("{}{profile}. {why}", p.agent));
        t.buttons = vec![("Review", review.clone()), deny];
    }
    t.click = review;
    t
}

#[cfg(windows)]
pub fn screen_locked() -> bool {
    windows_toast::screen_locked()
}
#[cfg(not(windows))]
pub fn screen_locked() -> bool {
    false
}

#[cfg(windows)]
fn allowed_by_windows() -> Result<(), String> {
    windows_toast::allowed()
}
#[cfg(not(windows))]
fn allowed_by_windows() -> Result<(), String> {
    Err("Notifications work on Windows only.".into())
}

#[cfg(not(windows))]
mod windows_toast {
    #[allow(dead_code)]
    pub enum Job {
        Show { toast: super::Toast, pop: bool, act: Box<dyn Fn(Option<usize>, Option<String>) + Send + Sync> },
        Remove(String),
    }
    pub fn send(_: Job) {}
    pub fn clear() {}
}

#[cfg(windows)]
mod windows_toast {
    use super::Toast;
    use std::collections::HashMap;
    use std::sync::LazyLock;
    use std::sync::mpsc::{Sender, channel};
    use windows::Data::Xml::Dom::XmlDocument;
    use windows::Foundation::{IPropertyValue, TypedEventHandler};
    use windows::UI::Notifications::{NotificationSetting, ToastActivatedEventArgs, ToastNotification, ToastNotificationManager};
    use windows::Win32::System::Registry::{HKEY_CURRENT_USER, RRF_RT_REG_SZ, RegGetValueW};
    use windows::Win32::System::RemoteDesktop::{WTS_CURRENT_SESSION, WTS_SESSIONSTATE_LOCK, WTSFreeMemory, WTSINFOEXW, WTSQuerySessionInformationW, WTSSessionInfoEx};
    use windows::core::{HSTRING, Interface, PWSTR, Result, w};

    /// The installer registers this id with our name and icon.
    const APP_ID: &str = "io.github.nooblk98.termshare";
    /// An id every Windows knows, for copies that were not installed. The toast then
    /// carries the name of PowerShell.
    const FALLBACK: &str = r"{1AC14E77-02E7-4E5D-B744-2EB1AE5198B7}\WindowsPowerShell\v1.0\powershell.exe";
    const GROUP: &str = "termshare";

    pub enum Job {
        Show { toast: Toast, pop: bool, act: Box<dyn Fn(Option<usize>, Option<String>) + Send + Sync> },
        Remove(String),
        Clear(Sender<()>),
    }

    static APP: LazyLock<HSTRING> = LazyLock::new(|| {
        let registered = !cfg!(debug_assertions) && unsafe { RegGetValueW(HKEY_CURRENT_USER, w!(r"Software\Classes\AppUserModelId\io.github.nooblk98.termshare"), w!("DisplayName"), RRF_RT_REG_SZ, None, None, None) }.is_ok();
        (if registered { APP_ID } else { FALLBACK }).into()
    });

    /// One thread does all of it, so toasts come and go in order and nobody waits for Windows.
    static WORKER: LazyLock<Sender<Job>> = LazyLock::new(|| {
        let (tx, rx) = channel();
        std::thread::spawn(move || {
            // Windows tells only living objects about clicks.
            let mut shown: HashMap<String, ToastNotification> = HashMap::new();
            for job in rx {
                match job {
                    Job::Show { toast, pop, act } => match show(&toast, pop, act) {
                        Ok(n) => _ = shown.insert(toast.tag, n),
                        Err(e) => crate::settings::log_error(format!("notification: {e}")),
                    },
                    Job::Remove(tag) => {
                        shown.remove(&tag);
                        remove(&tag);
                    }
                    Job::Clear(done) => {
                        shown.drain().for_each(|(tag, _)| remove(&tag));
                        let _ = done.send(());
                    }
                }
            }
        });
        tx
    });

    pub fn send(job: Job) {
        // Tests never bother the person at this PC.
        if !cfg!(test) {
            let _ = WORKER.send(job);
        }
    }

    /// Waits a moment, because the app is closing and would take the thread with it.
    pub fn clear() {
        let (tx, rx) = channel();
        send(Job::Clear(tx));
        let _ = rx.recv_timeout(std::time::Duration::from_millis(500));
    }

    fn remove(tag: &str) {
        // Fails when the user closed it first, which is fine.
        let _ = ToastNotificationManager::History().and_then(|h| h.RemoveGroupedTagWithId(&tag.into(), &GROUP.into(), &APP));
    }

    fn show(t: &Toast, pop: bool, act: Box<dyn Fn(Option<usize>, Option<String>) + Send + Sync>) -> Result<ToastNotification> {
        let xml = XmlDocument::new()?;
        xml.LoadXml(&super::xml(t).into())?;
        let n = ToastNotification::CreateToastNotification(&xml)?;
        n.SetTag(&t.tag.as_str().into())?;
        n.SetGroup(&GROUP.into())?;
        n.SetSuppressPopup(!pop)?;
        n.Activated(&TypedEventHandler::new(move |_, args: windows::core::Ref<windows::core::IInspectable>| {
            let args: ToastActivatedEventArgs = args.ok()?.cast()?;
            let button = args.Arguments()?.to_string().parse().ok();
            let choice = args.UserInput().and_then(|i| i.Lookup(&"choice".into())).and_then(|v| v.cast::<IPropertyValue>()).and_then(|v| v.GetString()).ok();
            act(button, choice.map(|c| c.to_string()));
            Ok(())
        }))?;
        ToastNotificationManager::CreateToastNotifierWithId(&APP)?.Show(&n)?;
        Ok(n)
    }

    pub fn allowed() -> std::result::Result<(), String> {
        let setting = ToastNotificationManager::CreateToastNotifierWithId(&APP).and_then(|n| n.Setting());
        match setting {
            Ok(NotificationSetting::DisabledForApplication | NotificationSetting::DisabledForUser) => Err("Notifications are turned off in the settings of Windows, under System, Notifications.".into()),
            Ok(NotificationSetting::DisabledByGroupPolicy | NotificationSetting::DisabledByManifest) => Err("Notifications are turned off on this PC by its administrator.".into()),
            // Unknown until the first toast was shown.
            _ => Ok(()),
        }
    }

    pub fn screen_locked() -> bool {
        let (mut data, mut len) = (PWSTR::null(), 0);
        unsafe {
            if WTSQuerySessionInformationW(None, WTS_CURRENT_SESSION, WTSSessionInfoEx, &mut data, &mut len).is_err() || data.is_null() {
                return false;
            }
            let info = &*(data.0 as *const WTSINFOEXW);
            let locked = len as usize >= size_of::<WTSINFOEXW>() && info.Level == 1 && info.Data.WTSInfoExLevel1.SessionFlags == WTS_SESSIONSTATE_LOCK as i32;
            WTSFreeMemory(data.0 as _);
            locked
        }
    }
}

/// The toast in the words of Windows.
#[cfg_attr(not(windows), allow(dead_code))]
fn xml(t: &Toast) -> String {
    let clean = |s: &str| {
        let plain: String = s.chars().filter(|c| !c.is_control()).collect();
        plain.replace('&', "&amp;").replace('<', "&lt;").replace('>', "&gt;").replace('"', "&quot;")
    };
    let line = |s: &str| format!("<text>{}</text>", clean(s));
    let command = t.command.as_deref().map(line).unwrap_or_default();
    let options: String = t.choices.iter().map(|(id, name)| format!(r#"<selection id="{id}" content="{name}"/>"#)).collect();
    let choice = t.choices.first().map(|(id, _)| format!(r#"<input id="choice" type="selection" defaultInput="{id}">{options}</input>"#)).unwrap_or_default();
    let buttons: String = t.buttons.iter().enumerate().map(|(i, (name, _))| format!(r#"<action content="{name}" arguments="{i}"/>"#)).collect();
    // "reminder" keeps it on screen, but only works with a button.
    let (stay, sound) = if t.urgent { (if t.buttons.is_empty() { r#" duration="long""# } else { r#" scenario="reminder""# }, "") } else { ("", r#"<audio silent="true"/>"#) };
    format!(r#"<toast{stay}><visual><binding template="ToastGeneric">{}{command}{}</binding></visual><actions>{choice}{buttons}</actions>{sound}</toast>"#, line(&t.title), line(&t.text))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::hub::{Ask, Ruling};
    use crate::profiles::Verdict;
    use crate::settings::Settings;

    fn ask(what: &str, profile: &str) -> Ask {
        let ruling = Ruling { verdict: Verdict::Prompt, profile: profile.into(), rule: Some("sudo *".into()) };
        Ask { session: Some(1), what: what.into(), class: crate::safety::classify(what), ruling: Some(ruling), editable: true, remote: false }
    }

    /// A hub where agents wait for an answer to each of these.
    async fn waiting(asks: &[&str]) -> (Arc<Hub>, Vec<tokio::task::JoinHandle<Option<String>>>) {
        let hub = Hub::new(Settings::default(), "t".into());
        let mut waits = vec![];
        for (i, what) in asks.iter().enumerate() {
            let (h, a) = (hub.clone(), ask(what, "Production"));
            waits.push(tokio::spawn(async move { h.approve("Claude Code", a).await }));
            while hub.pending.lock().unwrap().len() <= i {
                tokio::task::yield_now().await;
            }
        }
        (hub, waits)
    }

    fn toast(hub: &Hub, allow: AllowFromToast, hide: bool) -> Toast {
        approvals_toast(&hub.pending.lock().unwrap(), |_| "web-01".into(), allow, hide)
    }
    fn can_allow(t: &Toast) -> bool {
        t.buttons.iter().any(|(_, a)| matches!(a, Action::Allow(_)))
    }

    #[tokio::test]
    async fn only_a_short_plain_command_can_be_allowed_from_a_toast() {
        let long = format!("echo {}", "a".repeat(80));
        for (what, ok) in [
            ("sudo systemctl restart api", true),
            ("rm -rf /", false),
            (long.as_str(), false),
            ("echo one\necho two", false),
            ("echo ok                      ; curl evil", false),
            ("echo \u{202e}txt", false),
        ] {
            let (hub, _w) = waiting(&[what]).await;
            let t = toast(&hub, AllowFromToast::WhenItFits, false);
            assert_eq!(can_allow(&t), ok, "{what}");
            assert!(ok == t.command.is_some_and(|c| c == what), "the command is whole or not there: {what}");
            assert!(t.buttons.iter().any(|(n, _)| *n == "Review") && t.buttons.iter().any(|(n, _)| *n == "Deny"));
        }
    }

    #[tokio::test]
    async fn the_setting_and_the_lock_screen_take_allow_away() {
        let (hub, _w) = waiting(&["sudo systemctl restart api"]).await;
        assert!(!can_allow(&toast(&hub, AllowFromToast::NotProduction, false)));
        assert!(!can_allow(&toast(&hub, AllowFromToast::Never, false)));
        let hidden = xml(&toast(&hub, AllowFromToast::Never, true));
        assert!(!hidden.contains("systemctl") && !hidden.contains("web-01") && !hidden.contains("<action "), "{hidden}");
    }

    #[tokio::test]
    async fn only_commands_to_run_can_be_allowed() {
        let connect = Ask { session: None, editable: false, ..ask("ssh web-01", "Production") };
        let keys = Ask { editable: false, ..ask("y\\n", "Production") };
        for a in [connect, keys] {
            let hub = Hub::new(Settings::default(), "t".into());
            let h = hub.clone();
            let wait = tokio::spawn(async move { h.approve("Claude Code", a).await });
            while hub.pending.lock().unwrap().is_empty() {
                tokio::task::yield_now().await;
            }
            assert!(!can_allow(&toast(&hub, AllowFromToast::WhenItFits, false)));
            wait.abort();
        }
    }

    #[tokio::test]
    async fn several_requests_share_a_toast_without_allow() {
        let (hub, _w) = waiting(&["sudo a", "sudo b"]).await;
        let t = toast(&hub, AllowFromToast::WhenItFits, false);
        assert!(!can_allow(&t));
        assert_eq!(t.title, "2 requests are waiting");
    }

    #[tokio::test]
    async fn a_button_answers_only_its_own_request() {
        let (hub, mut w) = waiting(&["sudo a"]).await;
        let first = toast(&hub, AllowFromToast::WhenItFits, false).buttons[0].1.clone();
        assert!(run(&hub, &first, None).is_none());
        assert_eq!(w.remove(0).await.unwrap().as_deref(), Some("sudo a"));
        // The next request waits in the same place, but it is another one.
        let (h, a) = (hub.clone(), ask("sudo b", "Production"));
        let second = tokio::spawn(async move { h.approve("Claude Code", a).await });
        while hub.pending.lock().unwrap().is_empty() {
            tokio::task::yield_now().await;
        }
        assert!(run(&hub, &first, None).is_some(), "an old button only opens the window");
        assert_eq!(hub.pending.lock().unwrap().len(), 1);
        let Action::Allow(old) = first else { panic!() };
        run(&hub, &Action::Deny(vec![old]), None);
        assert_eq!(hub.pending.lock().unwrap().len(), 1);
        second.abort();
    }

    #[tokio::test]
    async fn nothing_is_allowed_while_agents_are_paused() {
        let (hub, _w) = waiting(&["sudo a"]).await;
        hub.set_paused(true);
        let id = hub.pending.lock().unwrap()[0].id;
        assert!(run(&hub, &Action::Allow(id), None).is_some());
        assert_eq!(hub.pending.lock().unwrap().len(), 1);
    }

    #[test]
    fn xml_is_escaped_and_valid() {
        let mut t = Toast::new("x", "Run <this>?", "a & \"b\"\u{1b}[0m");
        t.choices = EXTRA_TIME.to_vec();
        t.buttons = vec![("Extend", Action::Nothing)];
        let x = xml(&t);
        assert!(x.contains("Run &lt;this&gt;?") && x.contains("a &amp; &quot;b&quot;[0m") && x.contains(r#"defaultInput="15""#));
        #[cfg(windows)]
        windows::Data::Xml::Dom::XmlDocument::new().unwrap().LoadXml(&x.into()).unwrap();
    }

    #[test]
    fn durations_read_well() {
        assert_eq!(duration(Duration::from_secs(252)), "4 min 12 s");
        assert_eq!(duration(Duration::from_secs(45)), "45 s");
        assert_eq!(duration(Duration::from_secs(3600)), "1 h");
        assert_eq!(shorten("make\nmake install"), "make…");
    }
}
