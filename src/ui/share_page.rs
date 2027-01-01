//! Sharing details of one session: who may join, for how long, and with which rules.

use super::App;
use super::kit;
use eframe::egui::Ui;

#[derive(Default)]
pub(super) struct State {}

impl App {
    pub(super) fn share_page(&mut self, ui: &mut Ui) {
        ui.label(kit::title("Agent access"));
    }
}
