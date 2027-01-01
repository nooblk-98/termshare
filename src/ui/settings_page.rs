//! Settings: a column of sections, and the page of the selected one.

use super::kit::{self, MEDIUM, REGULAR};
use super::shell::Route;
use super::{App, Frame, Margin};
use crate::theme::t;
use eframe::egui::{self, Color32, Sense, Stroke, Ui, Vec2};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Section {
    Appearance,
    Shortcuts,
    Agents,
    Notifications,
    Startup,
    Recording,
    Passwords,
    About,
}

impl Section {
    pub const ALL: [Section; 8] = [
        Section::Appearance,
        Section::Shortcuts,
        Section::Agents,
        Section::Notifications,
        Section::Startup,
        Section::Recording,
        Section::Passwords,
        Section::About,
    ];

    pub fn label(self) -> &'static str {
        match self {
            Section::Appearance => "Appearance",
            Section::Shortcuts => "Shortcuts",
            Section::Agents => "Agents",
            Section::Notifications => "Notifications",
            Section::Startup => "Startup and sessions",
            Section::Recording => "Recording",
            Section::Passwords => "Passwords and vault",
            Section::About => "Updates and about",
        }
    }
}

#[derive(Default)]
pub(super) struct State {}

impl App {
    pub(super) fn settings_page(&mut self, ui: &mut Ui, section: Section) {
        self.settings_section = section;
        let c = t();
        egui::Panel::left("settings_nav").exact_size(232.0).resizable(false).show_separator_line(false).frame(Frame::new().fill(c.side)).show(ui, |ui| {
            let r = ui.max_rect();
            ui.painter().vline(r.right() - 0.5, r.y_range(), Stroke::new(1.0, c.line));
            Frame::new().inner_margin(Margin { left: 12, right: 12, top: 18, bottom: 12 }).show(ui, |ui| {
                ui.spacing_mut().item_spacing.y = 2.0;
                ui.horizontal(|ui| {
                    ui.add_space(8.0);
                    ui.label(kit::heading("Settings"));
                });
                ui.add_space(10.0);
                for s in Section::ALL {
                    let on = s == section;
                    let (rect, resp) = ui.allocate_exact_size(Vec2::new(ui.available_width(), 34.0), Sense::click());
                    resp.widget_info(|| egui::WidgetInfo::selected(egui::Role::Tab, true, on, s.label()));
                    let fill = if on || resp.hovered() { c.raise } else { Color32::TRANSPARENT };
                    ui.painter().rect_filled(rect, 6.0, fill);
                    let g = kit::line(ui, s.label(), 14.0, if on { MEDIUM } else { REGULAR }, if on { c.fg } else { c.mute }, rect.width() - 20.0);
                    kit::put(ui, rect.left() + 10.0, rect.center().y, g);
                    kit::focus_ring(ui, &resp, rect, 6.0);
                    if resp.on_hover_cursor(egui::CursorIcon::PointingHand).clicked() {
                        self.go(Route::Settings(s));
                    }
                }
            });
        });
        egui::CentralPanel::default().frame(Frame::new().fill(c.bg)).show(ui, |ui| {
            egui::ScrollArea::vertical().id_salt(("settings", section.label())).auto_shrink([false, false]).show(ui, |ui| {
                Frame::new().inner_margin(Margin::symmetric(36, 28)).show(ui, |ui| {
                    ui.set_max_width(820.0);
                    ui.spacing_mut().item_spacing.y = 12.0;
                    ui.label(kit::title(section.label()));
                    ui.add_space(8.0);
                    match section {
                        Section::Agents => {
                            let mut st = self.prefs().clone();
                            self.settings_mcp(ui, &mut st);
                            if st.port != self.prefs().port {
                                self.hub.update_settings(|s| s.port = st.port);
                            }
                        }
                        Section::About => self.settings_updates(ui),
                        Section::Passwords => self.settings_vault(ui),
                        Section::Notifications => self.settings_notifications(ui),
                        _ => {}
                    }
                });
            });
        });
    }
}
