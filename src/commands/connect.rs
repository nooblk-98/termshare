//! How a connection is going, and answers to what it asks.

use super::{Hubs, Result, find};

/// Type the answer to the question ssh asks now. `once` accepts a new key without saving it.
#[tauri::command(async)]
pub fn answer_question(hub: Hubs, id: u32, question: u32, answer: String, once: bool) -> Result<()> {
    hub.answer_question(&*find(&hub, id)?, question, &answer, once)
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
