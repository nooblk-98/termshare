//! Permission profiles screen: command rules and what they decide.

use super::App;
use super::kit;
use eframe::egui::Ui;

#[derive(Default)]
pub(super) struct State {}

impl App {
    pub(super) fn profiles_page(&mut self, ui: &mut Ui) {
        ui.label(kit::title("Permission profiles"));
    }
}
