//! Hosts sidebar beside the terminal: search, quick connect and the folder tree.

use super::glyph::{self, Glyph};
use super::hosts_page::Request;
use super::kit::{self, Btn, MEDIUM, REGULAR};
use super::shell::{Now, Route};
use super::{App, Frame, Margin};
use crate::library::{HostKind, Id, Library};
use crate::settings::Side;
use crate::theme::{group_color, t};
use eframe::egui::{self, Color32, Key, Pos2, Role, Sense, Stroke, Ui, Vec2, WidgetInfo};
use std::collections::HashMap;
use std::sync::atomic::Ordering;

pub(super) const WIDTH: f32 = 264.0;

#[derive(Default)]
pub(super) struct State {
    pub query: String,
    pub focus: bool,
    /// Host picked with one click; the next click connects.
    picked: Option<Id>,
}

pub(super) enum Kind {
    Folder { open: bool },
    Host(HostKind),
}

/// One line of the tree.
pub(super) struct Row {
    pub id: Id,
    pub depth: usize,
    pub kind: Kind,
    pub name: String,
    /// Profile set on this very host or folder.
    pub note: String,
    pub tint: Option<Color32>,
}

/// The tree as the sidebar shows it. With a query: matching hosts only, without folders.
pub(super) fn rows(lib: &Library, folded: &[Id], query: &str) -> Vec<Row> {
    let mut out = vec![];
    if !query.trim().is_empty() {
        out.extend(lib.hosts.iter().filter(|h| lib.matches(h, query)).map(|h| host_row(h, 0)));
        return out;
    }
    for f in lib.subfolders(None) {
        add_folder(lib, folded, f.id, 0, &mut out);
    }
    out.extend(lib.hosts.iter().filter(|h| h.folder.is_none()).map(|h| host_row(h, 0)));
    out
}

fn host_row(h: &crate::library::Host, depth: usize) -> Row {
    Row { id: h.id, depth, kind: Kind::Host(h.kind), name: h.name.clone(), note: h.profile.clone().unwrap_or_default(), tint: None }
}

fn add_folder(lib: &Library, folded: &[Id], id: Id, depth: usize, out: &mut Vec<Row>) {
    let Some(f) = lib.folder(id) else { return };
    let open = !folded.contains(&id);
    let tint = lib.root_of(Some(id)).and_then(|r| r.color).map(|c| group_color(Some(c)));
    out.push(Row { id, depth, kind: Kind::Folder { open }, name: f.name.clone(), note: f.profile.clone().unwrap_or_default(), tint });
    if open && depth < 16 {
        out.extend(lib.hosts.iter().filter(|h| h.folder == Some(id)).map(|h| host_row(h, depth + 1)));
        for sub in lib.subfolders(Some(id)) {
            add_folder(lib, folded, sub.id, depth + 1, out);
        }
    }
}

impl App {
    pub(super) fn hosts_sidebar(&mut self, ui: &mut Ui, now: &Now) {
        let side = self.hub.settings.lock().unwrap_or_else(|e| e.into_inner()).hosts_side;
        if self.hosts_effective_collapsed {
            return;
        }
        let c = t();
        let panel = if side == Side::Right { egui::Panel::right("hosts") } else { egui::Panel::left("hosts") };
        panel.exact_size(WIDTH).resizable(false).show_separator_line(false).frame(Frame::new().fill(c.side)).show(ui, |ui| {
            let r = ui.max_rect();
            let edge = if side == Side::Right { r.left() + 0.5 } else { r.right() - 0.5 };
            ui.painter().vline(edge, r.y_range(), Stroke::new(1.0, c.line));
            ui.spacing_mut().item_spacing = Vec2::ZERO;
            self.sidebar_top(ui);
            let foot = egui::Panel::bottom("hosts_foot").show_separator_line(false).frame(Frame::new().inner_margin(Margin::symmetric(12, 8)));
            foot.show(ui, |ui| {
                let r = ui.max_rect().expand2(Vec2::new(12.0, 8.0));
                ui.painter().hline(r.x_range(), r.top() + 0.5, Stroke::new(1.0, c.line));
                if Btn::new("Local shell").width(ui.available_width()).show(ui).clicked() {
                    self.spawn_local();
                }
            });
            egui::ScrollArea::vertical().auto_shrink([false, false]).show(ui, |ui| {
                Frame::new().inner_margin(Margin { left: 8, right: 8, top: 0, bottom: 8 }).show(ui, |ui| self.tree(ui, now));
            });
        });
    }

    fn sidebar_top(&mut self, ui: &mut Ui) {
        Frame::new().inner_margin(Margin { left: 12, right: 12, top: 12, bottom: 8 }).show(ui, |ui| {
            ui.horizontal(|ui| {
                ui.set_height(28.0);
                ui.label(kit::heading("Hosts"));
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    ui.spacing_mut().item_spacing.x = 2.0;
                    if kit::icon_btn(ui, &glyph::PLUS, 28.0, 14.0, "Add host").clicked() {
                        self.hosts_ui.request = Some(Request::NewHost(None));
                        self.route = Route::Hosts;
                    }
                    if kit::icon_btn(ui, &glyph::NEW_FOLDER, 28.0, 16.0, "New folder").clicked() {
                        self.hosts_ui.request = Some(Request::NewFolder(None));
                        self.route = Route::Hosts;
                    }
                });
            });
            ui.add_space(10.0);
            let r = kit::field(ui, &mut self.sidebar.query, "Search, or user@host to connect", ui.available_width(), false);
            if std::mem::take(&mut self.sidebar.focus) {
                r.request_focus();
            }
            if kit::submitted(ui, &r) {
                self.quick_open();
            }
            if r.has_focus() && ui.input(|i| i.key_pressed(Key::Escape)) {
                self.sidebar.query.clear();
            }
        });
    }

    /// Enter in the search box: connect to the typed address, or open the only match.
    fn quick_open(&mut self) {
        let q = self.sidebar.query.trim().to_string();
        if q.contains('@') {
            self.connect_ssh(&q);
            self.sidebar.query.clear();
            return;
        }
        let hits: Vec<Id> = {
            let st = self.hub.settings.lock().unwrap_or_else(|e| e.into_inner());
            rows(&st.library, &[], &q).iter().map(|r| r.id).collect()
        };
        if let (false, [only]) = (q.is_empty(), hits.as_slice()) {
            self.sidebar.query.clear();
            self.open_host(*only, None);
        }
    }

    fn tree(&mut self, ui: &mut Ui, now: &Now) {
        let c = t();
        let query = self.sidebar.query.trim().to_string();
        let (rows, height, empty) = {
            let st = self.hub.settings.lock().unwrap_or_else(|e| e.into_inner());
            (rows(&st.library, &st.folded, &query), if st.compact { 28.0 } else { 32.0 }, st.library.hosts.is_empty() && st.library.folders.is_empty())
        };
        ui.spacing_mut().item_spacing.y = 1.0;
        if query.contains('@') {
            let label = format!("Connect to {query}");
            if Btn::new(&label).solid().width(ui.available_width()).show(ui).clicked() {
                self.connect_ssh(&query);
                self.sidebar.query.clear();
            }
        } else if rows.is_empty() {
            ui.add_space(8.0);
            let text = if empty {
                "No hosts yet. Add one, or type user@host above to connect right away."
            } else if !query.is_empty() {
                "No host matches. Type user@host to connect to a new one."
            } else {
                ""
            };
            ui.horizontal_wrapped(|ui| {
                ui.add_space(4.0);
                ui.label(kit::muted(text));
            });
        }
        // The session to go to for each host that is open.
        let open: HashMap<Id, (u32, bool)> = now.sessions.iter().rev().filter_map(|s| Some((s.host?, (s.id, s.alive.load(Ordering::SeqCst))))).collect();
        let current = self.current().and_then(|s| s.host).filter(|_| self.route == Route::Sessions);
        for row in rows {
            let (rect, resp) = ui.allocate_exact_size(Vec2::new(ui.available_width(), height), Sense::click());
            let on = matches!(row.kind, Kind::Host(_)) && (current == Some(row.id) || self.sidebar.picked == Some(row.id));
            resp.widget_info(|| WidgetInfo::selected(Role::TreeItem, true, on, &row.name));
            if !ui.is_rect_visible(rect) {
                continue;
            }
            if on || resp.hovered() {
                ui.painter().rect_filled(rect, 6.0, if on { c.raise } else { c.raise.gamma_multiply(0.7) });
            }
            kit::focus_ring(ui, &resp, rect, 6.0);
            let y = rect.center().y;
            let mut x = rect.left() + 8.0 + row.depth as f32 * 14.0;
            let (icon, weight): (&Glyph, f32) = match &row.kind {
                Kind::Folder { open } => {
                    let turn = ui.ctx().animate_bool_with_time(resp.id.with("turn"), *open, 0.12);
                    glyph::paint_turned(ui.painter(), Pos2::new(x + 5.0, y), 10.0, &glyph::CHEVRON, c.mute, turn * std::f32::consts::FRAC_PI_2);
                    (&glyph::FOLDER, MEDIUM)
                }
                Kind::Host(kind) => (glyph::of_kind(*kind), REGULAR),
            };
            x += 17.0;
            glyph::paint(ui.painter(), Pos2::new(x + 8.0, y), 16.0, icon, row.tint.unwrap_or(c.mute));
            x += 23.0;
            let mut right = rect.right() - 8.0;
            if !row.note.is_empty() {
                let g = kit::line(ui, &row.note, 12.0, REGULAR, c.mute, 96.0);
                right -= g.size().x;
                kit::put(ui, right, y, g);
                right -= 7.0;
            }
            let session = open.get(&row.id).copied().filter(|_| matches!(row.kind, Kind::Host(_)));
            if let Some((_, alive)) = session {
                right -= 7.0;
                ui.painter().circle_filled(Pos2::new(right + 3.5, y), 3.5, if alive { c.ok } else { c.no });
                right -= 7.0;
            }
            kit::put(ui, x, y, kit::line(ui, &row.name, 14.0, weight, c.fg, right - x));

            let Kind::Host(_) = row.kind else {
                if resp.clicked() {
                    self.hub.update_settings(|st| match st.folded.iter().position(|f| *f == row.id) {
                        Some(i) => drop(st.folded.remove(i)),
                        None => st.folded.push(row.id),
                    });
                }
                self.folder_menu(&resp, row.id);
                continue;
            };
            let resp = resp.on_hover_text(if session.is_some() { "Go to session" } else { "Double-click to connect" });
            if resp.clicked() {
                if let Some((id, _)) = session {
                    self.sidebar.picked = None;
                    self.show_session(id);
                } else if self.sidebar.picked == Some(row.id) {
                    self.sidebar.picked = None;
                    self.open_host(row.id, None);
                } else {
                    self.sidebar.picked = Some(row.id);
                }
            }
            self.host_menu(&resp, row.id);
        }
    }

    fn folder_menu(&mut self, resp: &egui::Response, id: Id) {
        egui::Popup::context_menu(resp).frame(kit::menu_frame()).show(|ui| {
            ui.set_min_width(180.0);
            for (label, request) in [
                ("Add host here", Request::NewHost(Some(id))),
                ("New folder inside", Request::NewFolder(Some(id))),
                ("Folder settings", Request::ShowFolder(id)),
            ] {
                if kit::menu_item(ui, label, false).clicked() {
                    self.hosts_ui.request = Some(request);
                    self.route = Route::Hosts;
                    ui.close();
                }
            }
        });
    }

    /// Right-click menu of a saved host: connect, connect with another login, edit.
    pub(super) fn host_menu(&mut self, resp: &egui::Response, id: Id) {
        egui::Popup::context_menu(resp).frame(kit::menu_frame()).show(|ui| {
            ui.set_min_width(200.0);
            let logins: Vec<(Id, String)> = {
                let st = self.hub.settings.lock().unwrap_or_else(|e| e.into_inner());
                let lib = &st.library;
                let offers = lib.host(id).map(|h| lib.offers(h)).unwrap_or_default();
                offers.iter().filter_map(|o| lib.credential(o.id)).map(|c| (c.id, format!("Connect as {} ({})", c.user, c.name))).collect()
            };
            if logins.len() < 2 && kit::menu_item(ui, "Connect", false).clicked() {
                self.open_host(id, None);
                ui.close();
            }
            if logins.len() > 1 {
                for (cred, label) in logins {
                    if kit::menu_item(ui, &label, false).clicked() {
                        self.open_host(id, Some(cred));
                        ui.close();
                    }
                }
            }
            if kit::menu_item(ui, "Edit host", false).clicked() {
                self.hosts_ui.request = Some(Request::ShowHost(id));
                self.route = Route::Hosts;
                ui.close();
            }
        });
    }

    /// Ctrl+Shift+P: find a host or command.
    pub(super) fn open_palette(&mut self) {
        self.route = Route::Sessions;
        self.set_hosts_sidebar(true);
        self.sidebar.focus = true;
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::library::Host;

    #[test]
    fn the_tree_nests_hides_folded_parts_and_searches_flat() {
        let mut lib = Library::default();
        let prod = lib.add_folder("Production", None);
        let data = lib.add_folder("Data", Some(prod));
        for (name, folder) in [("web-01", Some(prod)), ("db-primary", Some(data)), ("homelab", None)] {
            let id = lib.new_id();
            lib.hosts.push(Host { id, name: name.into(), address: format!("{name}.example"), folder, ..Default::default() });
        }
        let show = |folded: &[Id], q: &str| rows(&lib, folded, q).iter().map(|r| format!("{}{}", "  ".repeat(r.depth), r.name)).collect::<Vec<_>>();
        assert_eq!(show(&[], ""), ["Production", "  web-01", "  Data", "    db-primary", "homelab"]);
        assert_eq!(show(&[data], ""), ["Production", "  web-01", "  Data", "homelab"]);
        assert_eq!(show(&[prod], ""), ["Production", "homelab"]);
        assert_eq!(show(&[prod], "DB"), ["db-primary"], "a search also finds hosts in folded folders");
    }
}
