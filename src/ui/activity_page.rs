//! Activity screen: everything agents did, and session recordings.

use super::App;
use super::kit;
use eframe::egui::Ui;

#[derive(Default)]
pub(super) struct State {}

impl App {
    pub(super) fn activity_page(&mut self, ui: &mut Ui) {
        ui.label(kit::title("Activity"));
    }
}
