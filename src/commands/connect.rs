//! How a connection is going, and answers to what it asks.

use super::{Hubs, Result, find};
use crate::secrets::Secret;
use tauri::AppHandle;

/// Type the answer to the question ssh asks now. `once` accepts a new key without saving it.
#[tauri::command(async)]
pub fn answer_question(hub: Hubs, id: u32, question: u32, answer: Secret, once: bool, save: bool) -> Result<()> {
    hub.answer_question(&*find(&hub, id)?, question, answer.expose(), once, save)
}

#[tauri::command(async)]
pub fn replace_key(hub: Hubs, id: u32, name: String) -> Result<()> {
    hub.replace_key(&find(&hub, id)?, &name)
}

#[tauri::command(async)]
pub fn allow_weak(hub: Hubs, id: u32) -> Result<()> {
    hub.allow_weak(&find(&hub, id)?)
}

#[tauri::command(async)]
pub fn retry_saved(hub: Hubs, id: u32) -> Result<()> {
    hub.retry_saved(&*find(&hub, id)?);
    Ok(())
}

#[tauri::command(async)]
pub fn stop_retrying(hub: Hubs, id: u32) -> Result<()> {
    hub.stop_retrying(&*find(&hub, id)?);
    Ok(())
}

/// Keep the password that just worked. An announcement tells the Passwords page.
#[tauri::command(async)]
pub fn save_offered(app: AppHandle, hub: Hubs, id: u32) -> Result<()> {
    let done = hub.save_offered(&*find(&hub, id)?);
    super::vault::announce(&app, &hub);
    done
}

#[tauri::command(async)]
pub fn dismiss_offer(hub: Hubs, id: u32) -> Result<()> {
    hub.dismiss_offer(&*find(&hub, id)?);
    Ok(())
}
