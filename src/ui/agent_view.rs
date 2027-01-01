//! Agent view: the terminal with who typed each command and how it was decided.

use super::App;
use super::shell::Now;
use crate::hub::Session;
use eframe::egui::Ui;
use std::sync::Arc;

impl App {
    /// Draw the Agent view of a session in place of its terminal. Returns true when it was clicked.
    pub(super) fn agent_view(&mut self, ui: &mut Ui, _now: &Now, s: &Arc<Session>, active: bool, block: bool, covered: f32) -> bool {
        let ctx = ui.ctx().clone();
        self.terminal(ui, &ctx, s, active, block, covered)
    }
}
