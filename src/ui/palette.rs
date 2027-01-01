//! Ctrl+Shift+P: find a host, a session or a command.

use super::App;
use eframe::egui;

#[derive(Default)]
pub(super) struct State {}

impl App {
    /// Draw the palette while it is open.
    pub(super) fn palette(&mut self, _ctx: &egui::Context) {}
}
