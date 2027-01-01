//! Settings, Passwords and vault: where secrets live, the encrypted vault, and sync.

use super::App;
use eframe::egui::Ui;

#[derive(Default)]
pub(super) struct State {}

impl App {
    /// The page below its title.
    pub(super) fn settings_vault(&mut self, _ui: &mut Ui) {}
}
