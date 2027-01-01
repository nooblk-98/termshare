//! Hosts screen: folders, hosts and their logins.

use super::App;
use super::kit;
use crate::library::Id;
use eframe::egui::Ui;

/// What another screen asks the Hosts screen to open.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Request {
    /// Add a host, in this folder.
    NewHost(Option<Id>),
    NewFolder(Option<Id>),
    ShowFolder(Id),
    ShowHost(Id),
}

#[derive(Default)]
pub(super) struct State {
    pub request: Option<Request>,
}

impl App {
    pub(super) fn hosts_page(&mut self, ui: &mut Ui) {
        ui.label(kit::title("Hosts"));
    }
}
