//! Closing the app for good: ask first when something would be cut off, end the
//! sessions, and never wait for a page that does not answer.

use crate::hub::Hub;
use crate::state::{Running, epoch_ms};
use crate::window;
use serde::Serialize;
use std::sync::Arc;
use std::sync::atomic::{AtomicU32, Ordering};
use std::time::{Duration, Instant};
use tauri::{AppHandle, Emitter, Manager};
use ts_rs::TS;

/// Length of the closing scene.
const SCENE: Duration = Duration::from_millis(900);
/// A page that has not shown the question by then never will.
const PATIENCE: Duration = Duration::from_secs(3);

/// What closing would interrupt.
#[derive(Serialize, TS, Clone, Debug)]
#[ts(export)]
pub struct Interrupted {
    pub jobs: Vec<Job>,
    /// Agents that are connected.
    pub agents: Vec<String>,
}

/// A session where something runs.
#[derive(Serialize, TS, Clone, Debug)]
#[ts(export)]
pub struct Job {
    pub session: String,
    /// Known for commands of agents only.
    pub running: Option<Running>,
}

/// Number of the last question, and of the last one the page has shown.
#[derive(Default)]
pub struct Question {
    asked: AtomicU32,
    shown: AtomicU32,
}

fn interrupted(hub: &Hub) -> Interrupted {
    let waiting: Vec<u32> = hub.pending.lock().unwrap_or_else(|e| e.into_inner()).iter().filter_map(|p| p.session).collect();
    let jobs = hub
        .sessions()
        .iter()
        .filter(|s| s.alive.load(Ordering::SeqCst) && (!s.is_idle() || waiting.contains(&s.id)))
        .map(|s| Job { session: s.name(), running: s.running().map(|r| Running { agent: r.agent, cmd: r.cmd, since: epoch_ms(r.started) }) })
        .collect();
    let mut agents: Vec<String> = hub.client_snapshot().into_iter().filter(|(_, c)| !c.is_idle()).map(|(_, c)| c.name).collect();
    agents.sort();
    agents.dedup();
    Interrupted { jobs, agents }
}

/// The user wants to close the app. Asks only if something is still running.
pub fn request(app: &AppHandle, hub: &Arc<Hub>) {
    let cut = interrupted(hub);
    if cut.jobs.is_empty() {
        return quit(app, hub);
    }
    window::show(app);
    let question = app.state::<Question>();
    let n = question.asked.fetch_add(1, Ordering::SeqCst) + 1;
    let _ = app.emit("close-asked", (n, cut));
    let (app, hub) = (app.clone(), hub.clone());
    std::thread::spawn(move || {
        std::thread::sleep(PATIENCE);
        if app.state::<Question>().shown.load(Ordering::SeqCst) < n {
            quit(&app, &hub);
        }
    });
}

/// End the sessions and close. Nothing here waits for the page.
pub fn quit(app: &AppHandle, hub: &Arc<Hub>) {
    if hub.quit_requested.swap(true, Ordering::SeqCst) {
        return;
    }
    let seen = window::is_seen(app);
    if seen {
        let _ = app.emit("closing", hub.sessions().len());
    }
    // Whatever hangs below, the app ends.
    std::thread::spawn(|| {
        std::thread::sleep(SCENE + PATIENCE);
        std::process::exit(0);
    });
    let (app, hub, start) = (app.clone(), hub.clone(), Instant::now());
    std::thread::spawn(move || {
        hub.shut_down();
        if seen {
            std::thread::sleep(SCENE.saturating_sub(start.elapsed()));
        }
        app.exit(0);
    });
}

/// The page shows question `n`.
#[tauri::command]
pub fn close_question_shown(question: tauri::State<Question>, n: u32) {
    question.shown.fetch_max(n, Ordering::SeqCst);
}

#[tauri::command]
pub fn close_anyway(app: AppHandle, hub: tauri::State<Arc<Hub>>) {
    quit(&app, &hub);
}

/// Leave the window, keep everything running in the notification area.
#[tauri::command]
pub fn keep_running(app: AppHandle) {
    window::hide(&app);
}
