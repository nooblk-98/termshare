//! Opening a connection: progress, questions from ssh, failures, and a lost connection.

use super::App;
use super::kit::{self, Btn, SEMIBOLD};
use super::shell::Now;
use crate::hub::Session;
use crate::theme::t;
use eframe::egui::{Align, Frame, Layout, Margin, Rect, Stroke, Ui};
use std::sync::Arc;

impl App {
    /// Draw the connection scene over `body`. Returns true while it takes the place of the terminal.
    pub(super) fn connection_scene(&mut self, _ui: &mut Ui, _body: Rect, _now: &Now, _s: &Arc<Session>) -> bool {
        false
    }

    /// Card at the bottom of a session whose connection is gone.
    pub(super) fn lost_card(&mut self, ui: &mut Ui, s: &Arc<Session>) {
        let c = t();
        Frame::new().fill(c.side).stroke(Stroke::new(1.0, c.no)).corner_radius(10).inner_margin(Margin::symmetric(18, 14)).show(ui, |ui| {
            ui.horizontal(|ui| {
                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    ui.spacing_mut().item_spacing.x = 8.0;
                    if Btn::new("Close tab").height(34.0).show(ui).clicked() {
                        self.close_session(s.id);
                    }
                    let again = if s.ssh_args.is_some() { "Reconnect" } else { "Start again" };
                    if Btn::new(again).solid().height(34.0).show(ui).clicked() {
                        self.hub.reconnect(s.id);
                    }
                    ui.with_layout(Layout::top_down(Align::Min), |ui| {
                        ui.spacing_mut().item_spacing.y = 3.0;
                        ui.label(kit::text(format!("{} is disconnected", s.name()), 15.0, SEMIBOLD, c.fg));
                        ui.label(kit::muted("Your screen is still here to read and copy. Anything that was running may have stopped."));
                    });
                });
            });
        });
    }
}
