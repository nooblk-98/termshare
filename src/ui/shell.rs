//! The window around every screen: title bar with session tabs, navigation rail,
//! window edges, notices, and the keyboard shortcuts that work everywhere.

use super::glyph;
use super::kit::{self, Btn, MEDIUM, REGULAR, SEMIBOLD};
use super::{App, settings_page};
use crate::hub::{ClientInfo, Ruling, Session};
use crate::library::Id;
use crate::safety::Class;
use crate::shortcuts::{self, Action};
use crate::theme::{group_color, mix, t};
use eframe::egui::{
    self, Color32, CornerRadius, CursorIcon, Frame, Margin, Pos2, Rect, ResizeDirection, Role, Sense, Stroke, Ui, Vec2, ViewportCommand, WidgetInfo,
};
use std::collections::HashMap;
use std::sync::Arc;
use std::sync::atomic::Ordering;
use std::time::{Duration, Instant};

pub(super) const HEADER: f32 = 44.0;

/// What the area beside the rail shows.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Route {
    Sessions,
    Hosts,
    Profiles,
    Activity,
    Settings(settings_page::Section),
    /// Sharing details of the selected session.
    Share,
}

/// One approval that waits for the user.
#[derive(Clone, Debug)]
pub(super) struct Card {
    pub id: u32,
    pub session: Option<u32>,
    pub agent: String,
    pub what: String,
    pub class: Class,
    pub ruling: Option<Ruling>,
    pub editable: bool,
    pub since: Instant,
}

/// What an agent is doing in a session, as shown next to its name.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum AgentState {
    Paused,
    NeedsYou,
    Working,
    Idle,
}

impl AgentState {
    pub fn label(self) -> &'static str {
        match self {
            AgentState::Paused => "paused",
            AgentState::NeedsYou => "needs you",
            AgentState::Working => "working",
            AgentState::Idle => "idle",
        }
    }
}

/// Everything the screens read from the hub, taken once per frame.
pub(super) struct Now {
    pub sessions: Vec<Arc<Session>>,
    pub cards: Vec<Card>,
    /// Connected agents: MCP session id and details.
    pub clients: Vec<(String, ClientInfo)>,
    pub paused: bool,
    /// Top-level folder of each open session: id, name, colour.
    groups: HashMap<u32, (Id, String, Option<u8>)>,
    /// Order of the top-level folders in the library.
    group_order: Vec<Id>,
}

impl Now {
    /// Agents that worked in this session and may still use it.
    pub fn agents_in(&self, s: &Session) -> Vec<&(String, ClientInfo)> {
        if !s.shared.load(Ordering::SeqCst) {
            return vec![];
        }
        self.clients.iter().filter(|(_, c)| c.sessions.contains(&s.id)).collect()
    }

    pub fn waiting_in(&self, id: u32) -> usize {
        self.cards.iter().filter(|c| c.session == Some(id)).count()
    }

    pub fn agent_state(&self, s: &Session) -> AgentState {
        let busy = s.running().is_some() || s.ai_typing.load(Ordering::SeqCst);
        if self.paused {
            AgentState::Paused
        } else if self.waiting_in(s.id) > 0 {
            AgentState::NeedsYou
        } else if busy {
            AgentState::Working
        } else {
            AgentState::Idle
        }
    }

    /// Colour of the tab group a session belongs to.
    pub fn color_of(&self, id: u32) -> Option<Color32> {
        self.groups.get(&id).map(|g| group_color(g.2))
    }
}

/// An entry of the tab strip.
enum Strip {
    Group { id: Id, name: String, color: Color32, folded: bool, count: usize },
    Tab(Arc<Session>),
}

impl App {
    pub(super) fn now(&self) -> Now {
        let sessions = self.hub.sessions();
        let cards = self
            .hub
            .pending
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .iter()
            .map(|p| Card {
                id: p.id,
                session: p.session,
                agent: p.agent.clone(),
                what: p.what.clone(),
                class: p.class.clone(),
                ruling: p.ruling.clone(),
                editable: p.editable,
                since: p.since,
            })
            .collect();
        let (groups, group_order) = {
            let st = self.hub.settings.lock().unwrap_or_else(|e| e.into_inner());
            let lib = &st.library;
            let groups = sessions
                .iter()
                .filter_map(|s| {
                    let root = lib.root_of(lib.host(s.host?)?.folder)?;
                    Some((s.id, (root.id, root.name.clone(), root.color)))
                })
                .collect();
            (groups, lib.subfolders(None).iter().map(|f| f.id).collect())
        };
        Now { sessions, cards, clients: self.hub.client_snapshot(), paused: self.hub.paused.load(Ordering::SeqCst), groups, group_order }
    }

    pub(super) fn go(&mut self, route: Route) {
        if self.route != route {
            self.route = route;
            if matches!(route, Route::Settings(_)) {
                self.recordings = super::list_recordings();
            }
        }
    }

    /// Show a session in the workspace.
    pub(super) fn show_session(&mut self, id: u32) {
        self.select(id);
        self.route = Route::Sessions;
    }

    pub(super) fn close_session(&mut self, id: u32) {
        let order = self.tab_order(&self.now());
        let at = order.iter().position(|x| *x == id);
        self.hub.remove(id);
        if self.other == Some(id) {
            self.other = None;
            self.active_second = false;
        }
        if self.selected == Some(id) {
            // The neighbour takes its place, as in a browser.
            self.selected = at.and_then(|i| order.get(i + 1).or_else(|| i.checked_sub(1).and_then(|p| order.get(p)))).copied();
        }
    }

    /// Open a saved host in a new tab. `credential` picks another login than its default.
    pub(super) fn open_host(&mut self, host: Id, credential: Option<Id>) {
        match self.hub.open_host(host, credential, None) {
            Ok(s) => self.show_session(s.id),
            Err(e) => self.toast(format!("Could not connect: {e}")),
        }
    }

    /// Sessions grouped by top-level folder, in the order the tabs show them.
    fn strip(&self, now: &Now) -> Vec<Strip> {
        let mut out = vec![];
        for gid in &now.group_order {
            let members: Vec<_> = now.sessions.iter().filter(|s| now.groups.get(&s.id).is_some_and(|g| g.0 == *gid)).collect();
            let Some(first) = members.first() else { continue };
            let (id, name, color) = now.groups[&first.id].clone();
            let folded = self.folded_groups.contains(&id);
            out.push(Strip::Group { id, name, color: group_color(color), folded, count: members.len() });
            out.extend(members.into_iter().filter(|s| !folded || Some(s.id) == self.selected).cloned().map(Strip::Tab));
        }
        out.extend(now.sessions.iter().filter(|s| !now.groups.contains_key(&s.id)).cloned().map(Strip::Tab));
        out
    }

    /// Session ids in tab order, folded groups included.
    pub(super) fn tab_order(&self, now: &Now) -> Vec<u32> {
        let grouped = now.group_order.iter().flat_map(|g| now.sessions.iter().filter(move |s| now.groups.get(&s.id).is_some_and(|x| x.0 == *g)));
        grouped.chain(now.sessions.iter().filter(|s| !now.groups.contains_key(&s.id))).map(|s| s.id).collect()
    }

    // ---------- title bar ----------

    pub(super) fn title_bar(&mut self, ui: &mut Ui, now: &Now) {
        let c = t();
        egui::Panel::top("title_bar").exact_size(HEADER).show_separator_line(false).frame(Frame::new().fill(c.bg)).show(ui, |ui| {
            let bar = ui.max_rect();
            ui.spacing_mut().item_spacing = Vec2::ZERO;
            ui.painter().hline(bar.x_range(), bar.bottom() - 0.5, Stroke::new(1.0, c.line));
            // Empty parts of the bar move the window.
            let grab = ui.interact(bar, ui.scope_id().with("grab"), Sense::click_and_drag());
            let maximized = ui.input(|i| i.viewport().maximized.unwrap_or(false));
            if grab.double_clicked() {
                ui.ctx().send_viewport_cmd(ViewportCommand::Maximized(!maximized));
            } else if grab.drag_started_by(egui::PointerButton::Primary) {
                ui.ctx().send_viewport_cmd(ViewportCommand::StartDrag);
            }

            // Window buttons, from the right.
            let mut right = bar.right();
            for (g, name, kind) in [
                (&glyph::CLOSE, "Close", 0),
                (if maximized { &glyph::RESTORE } else { &glyph::MAXIMISE }, if maximized { "Restore" } else { "Maximise" }, 1),
                (&glyph::MINIMISE, "Minimise", 2),
            ] {
                right -= 42.0;
                let r = Rect::from_min_size(Pos2::new(right, bar.top()), Vec2::new(42.0, HEADER - 1.0));
                let resp = ui.interact(r, ui.scope_id().with(name), Sense::click());
                resp.widget_info(|| WidgetInfo::labeled(Role::Button, true, name));
                let (fill, ink) = match (resp.hovered(), kind) {
                    (false, _) => (Color32::TRANSPARENT, c.mute),
                    (true, 0) => (Color32::from_rgb(0xC4, 0x2B, 0x1C), Color32::WHITE),
                    (true, _) => (c.raise, c.fg),
                };
                ui.painter().rect_filled(r, 0.0, fill);
                glyph::paint(ui.painter(), r.center(), 10.0, g, ink);
                if resp.clicked() {
                    ui.ctx().send_viewport_cmd(match kind {
                        0 => ViewportCommand::Close,
                        1 => ViewportCommand::Maximized(!maximized),
                        _ => ViewportCommand::Minimized(true),
                    });
                }
            }

            // Pause and side panel.
            let pause_w = if now.paused { 132.0 } else { 124.0 };
            let tools = Rect::from_min_max(Pos2::new(right - 44.0 - pause_w, bar.top()), Pos2::new(right, bar.bottom()));
            ui.scope_builder(egui::UiBuilder::new().max_rect(tools).layout(egui::Layout::right_to_left(egui::Align::Center)), |ui| {
                ui.add_space(4.0);
                let open = self.panel_shown();
                if kit::icon_toggle(ui, &glyph::RIGHT_BAR, 32.0, 16.0, "Show or hide the agent panel", false).clicked() {
                    self.set_panel(!open);
                }
                ui.add_space(4.0);
                let label = if now.paused { "Agents paused" } else { "Pause agents" };
                let b = Btn::new(label).height(28.0).glyph(&glyph::PAUSE);
                let b = if now.paused { b.ask().tip("Let agents work again") } else { b.tip("Stop every agent from reading or running anything") };
                if b.show(ui).clicked() {
                    self.toggle_pause();
                }
            });

            let side = Rect::from_min_size(bar.min + Vec2::new(8.0, 6.0), Vec2::splat(32.0));
            ui.scope_builder(egui::UiBuilder::new().max_rect(side), |ui| {
                if kit::icon_btn(ui, &glyph::LEFT_BAR, 32.0, 16.0, "Show or hide the hosts sidebar").clicked() {
                    self.set_hosts_sidebar(self.hosts_effective_collapsed);
                }
            });

            let strip = Rect::from_min_max(Pos2::new(side.right() + 8.0, bar.top()), Pos2::new(tools.left() - 8.0, bar.bottom() - 1.0));
            if strip.width() > 60.0 {
                let on_top = !self.hub.settings.lock().unwrap_or_else(|e| e.into_inner()).tabs_on_side;
                ui.scope_builder(egui::UiBuilder::new().max_rect(strip).layout(egui::Layout::left_to_right(egui::Align::Max)), |ui| {
                    if on_top {
                        self.tabs(ui, now, strip.width());
                    }
                });
            }
        });
    }

    fn tabs(&mut self, ui: &mut Ui, now: &Now, width: f32) {
        let strip = self.strip(now);
        let changed = self.tabs_scroll_selected != self.selected;
        egui::ScrollArea::horizontal()
            .id_salt("tab_strip")
            .max_width(width - 36.0)
            .scroll_bar_visibility(egui::scroll_area::ScrollBarVisibility::AlwaysHidden)
            .show(ui, |ui| {
                // A mouse wheel moves the strip sideways.
                if ui.rect_contains_pointer(ui.max_rect()) {
                    ui.input_mut(|i| {
                        if i.smooth_scroll_delta.x == 0.0 {
                            i.smooth_scroll_delta.x = std::mem::take(&mut i.smooth_scroll_delta.y);
                        }
                    });
                }
                ui.with_layout(egui::Layout::left_to_right(egui::Align::Max), |ui| {
                    ui.spacing_mut().item_spacing.x = 4.0;
                    for item in strip {
                        match item {
                            Strip::Group { id, name, color, folded, count } => {
                                if group_chip(ui, &name, color, folded, count).clicked() && !self.folded_groups.remove(&id) {
                                    self.folded_groups.insert(id);
                                }
                            }
                            Strip::Tab(s) => self.tab(ui, now, &s, changed),
                        }
                    }
                });
            });
        ui.add_space(4.0);
        ui.allocate_ui(Vec2::new(28.0, 33.0), |ui| {
            if kit::icon_btn(ui, &glyph::PLUS, 28.0, 14.0, "New local shell").clicked() {
                self.spawn_local();
            }
        });
    }

    fn tab(&mut self, ui: &mut Ui, now: &Now, s: &Arc<Session>, scroll_to: bool) {
        let c = t();
        let on = self.selected == Some(s.id) && self.route == Route::Sessions;
        let here = on || (self.other == Some(s.id) && self.route == Route::Sessions);
        let alive = s.alive.load(Ordering::SeqCst);
        let waiting = now.waiting_in(s.id);
        let has_agent = !now.agents_in(s).is_empty();
        let ink = if here { c.fg } else { c.mute };
        let name = kit::line(ui, &s.name(), 14.0, if here { MEDIUM } else { REGULAR }, ink, 190.0);
        let badge = if waiting > 0 && !now.paused {
            Some((kit::line(ui, &format!("{waiting} waiting"), 11.0, SEMIBOLD, c.on_ask, 90.0), true))
        } else if !alive {
            Some((kit::line(ui, "offline", 12.0, REGULAR, c.no, 90.0), false))
        } else if s.running().is_some() {
            Some((kit::line(ui, "running", 12.0, REGULAR, c.mute, 90.0), false))
        } else {
            None
        };
        let badge_w = badge.as_ref().map_or(0.0, |(g, filled)| g.size().x + if *filled { 20.0 } else { 8.0 });
        let width = 12.0 + 16.0 + name.size().x + badge_w + 4.0 + 22.0 + 6.0;
        let (rect, resp) = ui.allocate_exact_size(Vec2::new(width, 36.0), Sense::click());
        let label = s.name();
        resp.widget_info(|| WidgetInfo::selected(Role::Tab, true, on, &label));
        let fill = if here {
            c.term
        } else if resp.hovered() {
            mix(c.bg, c.raise, 0.7)
        } else {
            Color32::TRANSPARENT
        };
        let round = CornerRadius { nw: 8, ne: 8, sw: 0, se: 0 };
        ui.painter().rect_filled(rect, round, fill);
        let top = match now.color_of(s.id) {
            Some(col) => col.gamma_multiply(if here { 1.0 } else { 0.4 }),
            None if here => c.mute,
            None => Color32::TRANSPARENT,
        };
        // The coloured line follows the rounded corners of the tab.
        let clip = Rect::from_min_size(rect.min, Vec2::new(rect.width(), 2.0));
        ui.painter().with_clip_rect(clip.intersect(ui.clip_rect())).rect_filled(rect, round, top);
        kit::focus_ring(ui, &resp, rect, 8.0);

        let y = rect.center().y;
        let dot = Pos2::new(rect.left() + 16.0, y);
        if has_agent {
            glyph::agent_mark(ui.painter(), dot, 8.0);
        } else {
            ui.painter().circle_filled(dot, 4.0, c.mute);
        }
        let mut x = kit::put(ui, rect.left() + 28.0, y, name) + 8.0;
        if let Some((g, filled)) = badge {
            if filled {
                let r = Rect::from_min_size(Pos2::new(x, y - 9.0), Vec2::new(g.size().x + 12.0, 18.0));
                ui.painter().rect_filled(r, 4.0, c.ask);
                x += 6.0;
            }
            kit::put(ui, x, y, g);
        }
        let close = Rect::from_center_size(Pos2::new(rect.right() - 17.0, y), Vec2::splat(22.0));
        let shut = ui.interact(close, resp.id.with("close"), Sense::click());
        shut.widget_info(|| WidgetInfo::labeled(Role::Button, true, format!("Close {label}")));
        if shut.hovered() {
            ui.painter().rect_filled(close, 4.0, c.raise);
        }
        if here || resp.hovered() || shut.hovered() {
            glyph::paint(ui.painter(), close.center(), 8.0, &glyph::CLOSE, if shut.hovered() { c.fg } else { c.mute });
        }
        if on && scroll_to {
            ui.scroll_to_rect(rect, None);
            self.tabs_scroll_selected = self.selected;
        }

        if shut.clicked() || resp.middle_clicked() {
            self.close_session(s.id);
        } else if resp.double_clicked() {
            self.renaming = Some((s.id, s.name()));
            self.rename_focus = true;
        } else if resp.clicked() {
            self.show_session(s.id);
        }
        let hint = match (has_agent, s.ssh_args.as_deref()) {
            (true, _) => format!("{label}: agent connected"),
            (_, Some(a)) => format!("ssh {a}"),
            _ => label.clone(),
        };
        self.session_menu(&resp.on_hover_text(hint), s);
    }

    /// Right-click menu of a tab.
    fn session_menu(&mut self, resp: &egui::Response, s: &Arc<Session>) {
        egui::Popup::context_menu(resp).frame(kit::menu_frame()).show(|ui| {
            ui.set_min_width(190.0);
            if kit::menu_item(ui, "Rename", false).clicked() {
                self.renaming = Some((s.id, s.name()));
                self.rename_focus = true;
                ui.close();
            }
            if kit::menu_item(ui, "Agent access", false).clicked() {
                self.show_session(s.id);
                self.route = Route::Share;
                ui.close();
            }
            if self.selected.is_some_and(|x| x != s.id) && self.other != Some(s.id) && kit::menu_item(ui, "Open beside this session", false).clicked() {
                self.other = Some(s.id);
                self.route = Route::Sessions;
                ui.close();
            }
            if let Some(h) = s.host
                && kit::menu_item(ui, "New session on this host", false).clicked()
            {
                self.open_host(h, s.credential);
                ui.close();
            }
            if !s.alive.load(Ordering::SeqCst) && kit::menu_item(ui, "Reconnect", false).clicked() {
                self.hub.reconnect(s.id);
                ui.close();
            }
            if kit::menu_item_ink(ui, "Close", false, t().no).clicked() {
                self.close_session(s.id);
                ui.close();
            }
        });
    }

    // ---------- navigation rail ----------

    pub(super) fn rail(&mut self, ui: &mut Ui, now: &Now) {
        let c = t();
        egui::Panel::left("rail").exact_size(56.0).resizable(false).show_separator_line(false).frame(Frame::new().fill(c.bg)).show(ui, |ui| {
            let r = ui.max_rect();
            ui.painter().vline(r.right() - 0.5, r.y_range(), Stroke::new(1.0, c.line));
            ui.spacing_mut().item_spacing = Vec2::new(0.0, 6.0);
            ui.add_space(10.0);
            let settings = Route::Settings(self.settings_section);
            let mut pick = None;
            {
                let mut item = |ui: &mut Ui, g, name: &str, on: bool, to: Route, count: usize| {
                    ui.horizontal(|ui| {
                        ui.add_space(8.0);
                        let resp = kit::icon_toggle(ui, g, 40.0, 18.0, name, on);
                        if count > 0 {
                            let at = resp.rect.right_top() + Vec2::new(-7.0, 7.0);
                            ui.painter().circle_filled(at, 4.5, c.ask);
                        }
                        if resp.clicked() {
                            pick = Some(to);
                        }
                    });
                };
                let sessions = matches!(self.route, Route::Sessions | Route::Share);
                let away = if sessions { 0 } else { now.cards.len() };
                item(ui, &glyph::SESSIONS, "Sessions", sessions, Route::Sessions, away);
                item(ui, &glyph::HOSTS, "Hosts", self.route == Route::Hosts, Route::Hosts, 0);
                item(ui, &glyph::SHIELD, "Permission profiles", self.route == Route::Profiles, Route::Profiles, 0);
                item(ui, &glyph::ACTIVITY, "Activity", self.route == Route::Activity, Route::Activity, 0);
                ui.add_space((ui.available_height() - 52.0).max(0.0));
                item(ui, &glyph::SETTINGS, "Settings", matches!(self.route, Route::Settings(_)), settings, 0);
            }
            if let Some(to) = pick {
                self.go(to);
            }
        });
    }

    // ---------- window edges ----------

    /// The window has no system frame, so its edges resize it here.
    pub(super) fn resize_edges(&self, ctx: &egui::Context) {
        let (pos, pressed, rect, full) = ctx.input(|i| {
            let v = i.viewport();
            (i.pointer.hover_pos(), i.pointer.primary_pressed(), i.viewport_rect(), v.maximized.unwrap_or(false) || v.fullscreen.unwrap_or(false))
        });
        let Some(p) = pos.filter(|_| !full) else { return };
        const EDGE: f32 = 5.0;
        const CORNER: f32 = 12.0;
        let (l, r, u, d) = (p.x - rect.left(), rect.right() - p.x, p.y - rect.top(), rect.bottom() - p.y);
        if l.min(r).min(u).min(d) > EDGE {
            return;
        }
        use ResizeDirection::*;
        let (dir, icon) = match (l < CORNER, r < CORNER, u < CORNER, d < CORNER) {
            (true, _, true, _) => (NorthWest, CursorIcon::ResizeNorthWest),
            (_, true, true, _) => (NorthEast, CursorIcon::ResizeNorthEast),
            (true, _, _, true) => (SouthWest, CursorIcon::ResizeSouthWest),
            (_, true, _, true) => (SouthEast, CursorIcon::ResizeSouthEast),
            _ if l <= EDGE => (West, CursorIcon::ResizeWest),
            _ if r <= EDGE => (East, CursorIcon::ResizeEast),
            _ if u <= EDGE => (North, CursorIcon::ResizeNorth),
            _ => (South, CursorIcon::ResizeSouth),
        };
        ctx.set_cursor_icon(icon);
        if pressed {
            // The press belongs to the window edge, not to a button under it.
            ctx.input_mut(|i| i.events.retain(|e| !matches!(e, egui::Event::PointerButton { pressed: true, .. })));
            ctx.send_viewport_cmd(ViewportCommand::BeginResize(dir));
        }
    }

    // ---------- shortcuts ----------

    pub(super) fn shortcuts(&mut self, ctx: &egui::Context, now: &Now) {
        if self.capture_keys || self.blocked() {
            return;
        }
        let set = self.hub.settings.lock().unwrap_or_else(|e| e.into_inner()).shortcuts.clone();
        let hit = |a| shortcuts::pressed(ctx, &set, a);
        if hit(Action::NewShell) {
            self.spawn_local();
        }
        // The longer combo first: Ctrl+Shift+Tab contains Ctrl+Tab.
        let step = if hit(Action::PrevSession) { -1 } else { hit(Action::NextSession) as i32 };
        if step != 0 {
            let order = self.tab_order(now);
            if !order.is_empty() {
                let at = self.selected.and_then(|id| order.iter().position(|x| *x == id)).unwrap_or(0) as i32;
                self.show_session(order[(at + step).rem_euclid(order.len() as i32) as usize]);
            }
        }
        if hit(Action::CloseSession)
            && let Some(id) = self.selected
            && self.route == Route::Sessions
        {
            self.close_session(id);
        }
        if hit(Action::Split) {
            self.toggle_split();
            self.route = Route::Sessions;
        }
        if hit(Action::Find) && self.current().is_some() {
            self.route = Route::Sessions;
            self.toggle_search();
        }
        if hit(Action::ToggleHosts) {
            self.set_hosts_sidebar(self.hosts_effective_collapsed);
        }
        if hit(Action::TogglePanel) {
            self.set_panel(!self.panel_shown());
        }
        if hit(Action::Palette) {
            self.open_palette();
        }
        if hit(Action::SwitchView)
            && let Some(s) = self.current()
        {
            let to = !self.agent_view_on(now, &s);
            self.agent_views.insert(s.id, to);
        }
        if hit(Action::Share) && self.current().is_some() {
            self.go(if self.route == Route::Share { Route::Sessions } else { Route::Share });
        }
        if hit(Action::PauseAll) {
            self.toggle_pause();
        }
        // Answers go to the card on screen only, never to one the user cannot see.
        if let Some(card) = self.visible_cards(now).first().map(|c| (*c).clone()) {
            if hit(Action::Allow) {
                self.answer(&card, true);
            } else if hit(Action::Deny) {
                self.answer(&card, false);
            }
        }
    }

    /// A dialog is open, so keys belong to it.
    pub(super) fn blocked(&self) -> bool {
        self.paste_confirm.is_some() || self.renaming.is_some() || self.dialog_open
    }

    // ---------- notices ----------

    /// Short message that fades out by itself.
    pub(super) fn notices(&mut self, ctx: &egui::Context) {
        const SHOWN: f32 = 5.0;
        let Some((msg, since)) = self.notice.clone() else { return };
        let age = since.elapsed().as_secs_f32();
        if age > SHOWN {
            self.notice = None;
            return;
        }
        let k = (age / 0.18).min(1.0) * ((SHOWN - age) / 0.3).clamp(0.0, 1.0);
        if age < 0.2 || age > SHOWN - 0.35 {
            ctx.request_repaint();
        } else {
            ctx.request_repaint_after(Duration::from_secs_f32(SHOWN - 0.3 - age));
        }
        let c = t();
        egui::Area::new(egui::Id::unique("notice"))
            .order(egui::Order::Tooltip)
            .anchor(egui::Align2::CENTER_BOTTOM, Vec2::new(0.0, -24.0 + (1.0 - k) * 12.0))
            .show(ctx, |ui| {
                ui.set_opacity(k);
                Frame::new().fill(c.solid).corner_radius(8).inner_margin(Margin::symmetric(14, 9)).show(ui, |ui| {
                    ui.set_max_width(560.0);
                    ui.label(kit::text(msg, 14.0, MEDIUM, c.on_solid));
                });
            });
    }

    /// Approvals the user cannot see from here: say so, and offer the way there.
    pub(super) fn hidden_approvals(&mut self, ctx: &egui::Context, now: &Now) {
        let live: Vec<u32> = now.cards.iter().map(|c| c.id).collect();
        self.seen_approvals.retain(|id| live.contains(id));
        self.dismissed_approvals.retain(|id| live.contains(id));
        let fresh: Vec<u32> = live.iter().filter(|id| !self.seen_approvals.contains(id)).copied().collect();
        if !fresh.is_empty() {
            self.seen_approvals.extend(fresh);
            if !self.hub.window_focused.load(Ordering::SeqCst) {
                ctx.send_viewport_cmd(ViewportCommand::RequestUserAttention(egui::UserAttentionType::Critical));
            }
        }
        let seen: Vec<u32> = self.visible_cards(now).iter().map(|c| c.id).collect();
        let hidden: Vec<&Card> = now.cards.iter().filter(|c| !seen.contains(&c.id) && !self.dismissed_approvals.contains(&c.id)).collect();
        let Some(first) = hidden.first().map(|c| (*c).clone()) else { return };
        if now.paused {
            return;
        }
        // Without a session to go to, the card itself is shown over any screen.
        if first.session.and_then(|id| self.hub.get(id)).is_none() {
            egui::Area::new(egui::Id::unique("floating_card"))
                .order(egui::Order::Foreground)
                .anchor(egui::Align2::CENTER_BOTTOM, Vec2::new(0.0, -20.0))
                .show(ctx, |ui| {
                    ui.set_width(620.0_f32.min(ctx.content_rect().width() - 40.0));
                    self.approval_card(ui, now, &first);
                });
            return;
        }
        let c = t();
        let place = first.session.and_then(|id| self.hub.get(id)).map(|s| s.name()).unwrap_or_default();
        let text = if hidden.len() == 1 { format!("{} is waiting on {place}", first.agent) } else { format!("{} approvals are waiting", hidden.len()) };
        let (mut review, mut later) = (false, false);
        egui::Area::new(egui::Id::unique("approval_popup"))
            .order(egui::Order::Foreground)
            .anchor(egui::Align2::CENTER_TOP, Vec2::new(0.0, HEADER + 12.0))
            .show(ctx, |ui| {
                Frame::new()
                    .fill(c.side)
                    .stroke(Stroke::new(1.0, c.ask))
                    .corner_radius(10)
                    .inner_margin(Margin { left: 14, right: 8, top: 7, bottom: 7 })
                    .show(ui, |ui| {
                        ui.horizontal(|ui| {
                            ui.label(kit::strong(text));
                            ui.add_space(6.0);
                            review = Btn::new("Review").solid().height(28.0).show(ui).clicked();
                            later = Btn::new("Later").plain().height(28.0).show(ui).clicked();
                        });
                    });
            });
        if review && let Some(id) = first.session {
            self.show_session(id);
        }
        if later {
            self.dismissed_approvals.extend(hidden.iter().map(|c| c.id));
        }
    }
}

/// Name of a tab group; a click folds or unfolds it.
fn group_chip(ui: &mut Ui, name: &str, color: Color32, folded: bool, count: usize) -> egui::Response {
    let c = t();
    let g = kit::line(ui, name, 12.0, MEDIUM, c.fg, 160.0);
    let n = folded.then(|| kit::line(ui, &count.to_string(), 12.0, MEDIUM, c.mute, 40.0));
    let w = 9.0 + 8.0 + 7.0 + g.size().x + n.as_ref().map_or(0.0, |n| n.size().x + 7.0) + 9.0;
    let (slot, _) = ui.allocate_exact_size(Vec2::new(w + 4.0, 33.0), Sense::hover());
    let rect = Rect::from_min_size(slot.min + Vec2::new(4.0, 0.0), Vec2::new(w, 28.0));
    let resp = ui.interact(rect, ui.scope_id().with(("group", name)), Sense::click());
    resp.widget_info(|| WidgetInfo::selected(Role::Button, true, !folded, name));
    ui.painter().rect(rect, 6.0, if resp.hovered() { c.raise } else { Color32::TRANSPARENT }, Stroke::new(1.0, c.line), egui::StrokeKind::Inside);
    let y = rect.center().y;
    ui.painter().rect_filled(Rect::from_center_size(Pos2::new(rect.left() + 13.0, y), Vec2::splat(8.0)), 2.0, color);
    let x = kit::put(ui, rect.left() + 24.0, y, g);
    if let Some(n) = n {
        kit::put(ui, x + 7.0, y, n);
    }
    kit::focus_ring(ui, &resp, rect, 6.0);
    resp.on_hover_text(if folded { "Show these tabs" } else { "Hide these tabs" }).on_hover_cursor(CursorIcon::PointingHand)
}
