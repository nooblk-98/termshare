//! Settings, Notifications: what Windows may show while the app is in the background.

use super::App;
use eframe::egui::Ui;

#[derive(Default)]
pub(super) struct State {}

impl App {
    /// The page below its title.
    pub(super) fn settings_notifications(&mut self, _ui: &mut Ui) {}
}
