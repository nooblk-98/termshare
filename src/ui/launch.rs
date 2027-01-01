//! Scenes around the work itself: first start, loading, update, crash, and closing.

use super::App;
use eframe::egui::Ui;

#[derive(Default)]
pub(super) struct State {}

impl App {
    /// Draw a full-window scene. Returns true while it covers the app.
    pub(super) fn launch_scene(&mut self, _ui: &mut Ui) -> bool {
        false
    }
}
