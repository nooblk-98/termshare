//! The session screen: session bar, one or two terminals, approval cards, the
//! card of a lost connection, and the start screen without sessions.

use super::glyph;
use super::kit::{self, Btn, MEDIUM, REGULAR};
use super::shell::{AgentState, Card, Now, Route};
use super::{App, theme_preset};
use crate::hub::{Decision, Session};
use crate::safety::Class;
use crate::settings::AgentView;
use crate::shortcuts::{self, Action};
use crate::theme::t;
use eframe::egui::{self, Align, CornerRadius, Frame, Layout, Margin, Pos2, Rect, RichText, Sense, Stroke, Ui, Vec2};
use std::sync::Arc;
use std::sync::atomic::Ordering;
use std::time::Duration;

const BAR: f32 = 44.0;

impl App {
    /// Approvals for the sessions on screen, the focused one first.
    pub(super) fn visible_cards<'a>(&self, now: &'a Now) -> Vec<&'a Card> {
        if self.route != Route::Sessions || now.paused {
            return vec![];
        }
        let on_screen = [self.selected, self.other];
        on_screen.into_iter().flatten().flat_map(|id| now.cards.iter().filter(move |c| c.session == Some(id))).collect()
    }

    /// Allow once or deny. A card that only just appeared is not answered, so a key
    /// press meant for the one before it cannot approve it.
    pub(super) fn answer(&mut self, card: &Card, allow: bool) {
        if card.since.elapsed() < Duration::from_millis(400) {
            return;
        }
        self.card_edit = None;
        self.hub.resolve(card.id, if allow { Decision::Once } else { Decision::Deny });
    }

    /// Whether a session shows the Agent view: the user's pick, or the setting.
    pub(super) fn agent_view_on(&self, now: &Now, s: &Session) -> bool {
        if now.agents_in(s).is_empty() {
            return false;
        }
        if let Some(picked) = self.agent_views.get(&s.id) {
            return *picked;
        }
        let state = now.agent_state(s);
        match self.hub.settings.lock().unwrap_or_else(|e| e.into_inner()).agent_view {
            AgentView::WhenWorking => matches!(state, AgentState::Working | AgentState::NeedsYou),
            AgentView::WhenNeeded => state == AgentState::NeedsYou,
            AgentView::Manual => false,
        }
    }

    pub(super) fn workspace(&mut self, ui: &mut Ui, now: &Now) {
        let c = t();
        egui::CentralPanel::default().frame(Frame::new().fill(c.term)).show(ui, |ui| {
            let Some(cur) = self.current() else {
                self.start_screen(ui);
                return;
            };
            let full = ui.max_rect();
            let Some(other) = self.other.and_then(|o| self.hub.get(o)) else {
                self.pane(ui, full, now, &cur, true, false);
                return;
            };
            let gap = 1.0;
            let (ra, rb) = if self.split_vertical {
                let w = (full.width() - gap) / 2.0;
                let a = Rect::from_min_size(full.min, Vec2::new(w, full.height()));
                (a, a.translate(Vec2::new(w + gap, 0.0)))
            } else {
                let h = (full.height() - gap) / 2.0;
                let a = Rect::from_min_size(full.min, Vec2::new(full.width(), h));
                (a, a.translate(Vec2::new(0.0, h + gap)))
            };
            ui.painter().rect_filled(full, 0.0, c.line);
            let (first, second) = if self.active_second { (other, cur) } else { (cur, other) };
            let hit_a = self.pane(ui, ra, now, &first, !self.active_second, true);
            let hit_b = self.pane(ui, rb, now, &second, self.active_second, true);
            if (hit_a && self.active_second) || (hit_b && !self.active_second) {
                std::mem::swap(&mut self.selected, &mut self.other);
                self.active_second = !self.active_second;
                self.sel = None;
            }
        });
    }

    /// One session with its bar. Returns true when it was clicked.
    fn pane(&mut self, ui: &mut Ui, rect: Rect, now: &Now, s: &Arc<Session>, active: bool, split: bool) -> bool {
        let bar = Rect::from_min_size(rect.min, Vec2::new(rect.width(), BAR));
        let mut body = Rect::from_min_max(bar.left_bottom(), rect.max);
        let c = t();
        ui.painter().rect_filled(bar, 0.0, c.term);
        ui.push_id(("bar", s.id), |ui| self.session_bar(ui, bar, now, s, active, split));
        ui.painter().hline(bar.x_range(), bar.bottom() - 0.5, Stroke::new(1.0, c.line));
        if active && self.search_open {
            let r = Rect::from_min_size(body.min, Vec2::new(body.width(), 44.0));
            body.min.y = r.bottom();
            ui.painter().rect_filled(r, 0.0, c.side);
            ui.painter().hline(r.x_range(), r.bottom() - 0.5, Stroke::new(1.0, c.line));
            let inner = r.shrink2(Vec2::new(12.0, 5.0));
            ui.scope_builder(egui::UiBuilder::new().max_rect(inner).layout(Layout::left_to_right(Align::Center)), |ui| {
                let ctx = ui.ctx().clone();
                self.search_bar(ui, s, &ctx);
            });
        }
        if self.connection_scene(ui, body, now, s) {
            return ui.rect_contains_pointer(body) && ui.input(|i| i.pointer.any_click());
        }
        let ctx = ui.ctx().clone();
        let covered = self.card_space.get(&s.id).copied().unwrap_or(0.0);
        let block = self.blocked() || (self.search_open && active) || self.card_edit.is_some();
        let mut clicked = false;
        ui.scope_builder(egui::UiBuilder::new().max_rect(body).id_salt(("terminal", s.id)), |ui| {
            clicked = if self.agent_view_on(now, s) {
                self.agent_view(ui, now, s, active, block, covered)
            } else {
                self.terminal(ui, &ctx, s, active, block, covered)
            };
        });
        self.cards(ui, body, now, s);
        clicked
    }

    // ---------- session bar ----------

    fn session_bar(&mut self, ui: &mut Ui, bar: Rect, now: &Now, s: &Arc<Session>, active: bool, split: bool) {
        let c = t();
        let inner = Rect::from_min_max(bar.min + Vec2::new(16.0, 0.0), bar.max - Vec2::new(12.0, 1.0));
        let agents = now.agents_in(s);
        let shared = s.shared.load(Ordering::SeqCst);
        let mut left_limit = inner.right();
        ui.scope_builder(egui::UiBuilder::new().max_rect(inner).layout(Layout::right_to_left(Align::Center)), |ui| {
            ui.spacing_mut().item_spacing.x = 8.0;
            if split && kit::icon_btn(ui, &glyph::CLOSE, 30.0, 9.0, "Close this side").clicked() {
                // The session stays open in its tab; only the split ends.
                if active {
                    self.selected = self.other;
                }
                self.other = None;
                self.active_second = false;
            }
            if let Some((_, first)) = agents.first() {
                let state = now.agent_state(s);
                let extra = if agents.len() > 1 { format!(" +{}", agents.len() - 1) } else { String::new() };
                if agent_chip(ui, &format!("{}{extra}", first.name), state, self.panel_shown()).clicked() {
                    self.set_panel(!self.panel_shown());
                }
                if !split {
                    let on = self.agent_view_on(now, s);
                    if let Some(i) = kit::segmented(ui, "view", &["Terminal", "Agent"], on as usize) {
                        self.agent_views.insert(s.id, i == 1);
                    }
                }
            } else {
                let label = if shared { "Manage sharing" } else { "Share with agent" };
                let b = Btn::new(label).height(30.0);
                let b = if shared || split { b } else { b.solid() };
                if b.show(ui).clicked() {
                    self.show_session(s.id);
                    self.route = Route::Share;
                }
            }
            if !split && kit::icon_btn(ui, &glyph::SPLIT, 30.0, 15.0, "Split view").clicked() {
                self.toggle_split();
            }
            if active && kit::icon_btn(ui, &glyph::SEARCH, 30.0, 15.0, "Search the terminal").clicked() {
                self.toggle_search();
            }
            left_limit = ui.min_rect().left() - 12.0;
        });
        let y = inner.center().y;
        let addr = match s.ssh_args.as_deref() {
            Some(a) => crate::settings::default_host_name("", a),
            None => "Local shell".to_string(),
        };
        let g = kit::code_line(ui, &addr, 13.0, MEDIUM, if active { c.fg } else { c.mute }, left_limit - inner.left());
        let x = kit::put(ui, inner.left(), y, g) + 12.0;
        let (note, ink) = if !s.alive.load(Ordering::SeqCst) {
            ("Disconnected".to_string(), c.no)
        } else if split {
            (s.profile_name(), c.mute)
        } else {
            (format!("up {}", ago(s.uptime())), c.mute)
        };
        if left_limit - x > 40.0 {
            kit::put(ui, x, y, kit::line(ui, &note, 14.0, REGULAR, ink, left_limit - x));
        }
    }

    // ---------- cards over the terminal ----------

    /// Approvals and the lost-connection card, at the bottom of a session.
    fn cards(&mut self, ui: &mut Ui, body: Rect, now: &Now, s: &Arc<Session>) {
        let cards: Vec<Card> = if now.paused { vec![] } else { now.cards.iter().filter(|c| c.session == Some(s.id)).cloned().collect() };
        let gone = !s.alive.load(Ordering::SeqCst);
        let shown = gone || !cards.is_empty();
        let id = ui.scope_id().with(("cards", s.id));
        let k = ui.ctx().animate_bool_with_time(id, shown, 0.16);
        if !shown {
            self.card_space.remove(&s.id);
            return;
        }
        let height = self.card_space.get(&s.id).copied().unwrap_or(170.0);
        let top = body.bottom() - height + (1.0 - k) * 24.0;
        let area = Rect::from_min_max(Pos2::new(body.left() + 16.0, top.max(body.top() + 8.0)), Pos2::new(body.right() - 16.0, body.bottom()));
        let used = ui.scope_builder(egui::UiBuilder::new().max_rect(area).id_salt(("cards", s.id)), |ui| {
            ui.multiply_opacity(k.max(0.05));
            ui.spacing_mut().item_spacing.y = 8.0;
            if gone {
                self.lost_card(ui, s);
            }
            // One card at a time; the rest wait behind it.
            if let Some(card) = cards.first() {
                self.approval_card(ui, now, card);
            }
        });
        let want = used.response.rect.height() + 16.0;
        if (want - height).abs() > 0.5 {
            self.card_space.insert(s.id, want);
            ui.ctx().request_repaint();
        } else {
            self.card_space.insert(s.id, height);
        }
    }

    /// Something an agent wants to do, with the rule that stopped it and the answers.
    pub(super) fn approval_card(&mut self, ui: &mut Ui, now: &Now, card: &Card) {
        let c = t();
        let target = card.session.and_then(|id| self.hub.get(id));
        let place = target.as_ref().map(|s| s.name());
        let danger = matches!(card.class, Class::Dangerous(_));
        let editing = self.card_edit.as_ref().is_some_and(|(id, _)| *id == card.id);
        ui.ctx().request_repaint_after(Duration::from_millis(500));
        let frame = Frame::new().fill(c.side).stroke(Stroke::new(1.0, if danger { c.no } else { c.ask })).corner_radius(10);
        frame.show(ui, |ui| {
            ui.set_width(ui.available_width());
            ui.spacing_mut().item_spacing = Vec2::ZERO;
            Frame::new().inner_margin(Margin { left: 16, right: 16, top: 14, bottom: 12 }).show(ui, |ui| {
                ui.spacing_mut().item_spacing.y = 10.0;
                ui.horizontal(|ui| {
                    let verb = if card.editable { "wants to run this" } else { "wants to do this" };
                    let title = match &place {
                        Some(p) => format!("{} {verb} on {p}", card.agent),
                        None => format!("{} {verb}", card.agent),
                    };
                    let wait = card.since.elapsed().as_secs();
                    let others = now.cards.iter().filter(|x| x.session == card.session).count().saturating_sub(1);
                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                        let more = if others > 0 { format!("{others} more after this · ") } else { String::new() };
                        ui.label(kit::muted(format!("{more}Waiting {}:{:02}", wait / 60, wait % 60)));
                        ui.with_layout(Layout::left_to_right(Align::Center), |ui| {
                            ui.add(egui::Label::new(kit::heading(title)).truncate());
                        });
                    });
                });
                if let Some((_, text)) = self.card_edit.as_mut().filter(|_| editing) {
                    let r = kit::field(ui, text, "Command", ui.available_width(), true);
                    if !r.has_focus() && !r.lost_focus() {
                        r.request_focus();
                    }
                } else {
                    Frame::new().fill(c.term).corner_radius(6).inner_margin(Margin::symmetric(12, 10)).show(ui, |ui| {
                        ui.set_width(ui.available_width());
                        egui::ScrollArea::vertical().id_salt(("what", card.id)).max_height(150.0).show(ui, |ui| {
                            ui.add(egui::Label::new(kit::code(&card.what, 15.0, MEDIUM, c.fg)).wrap());
                        });
                    });
                }
                self.card_reason(ui, card);
            });
            let line = ui.max_rect().x_range();
            ui.painter().hline(line, ui.cursor().top() + 0.5, Stroke::new(1.0, c.line));
            Frame::new().inner_margin(Margin { left: 16, right: 16, top: 10, bottom: 10 }).show(ui, |ui| {
                ui.horizontal_wrapped(|ui| {
                    ui.spacing_mut().item_spacing = Vec2::new(8.0, 8.0);
                    self.card_buttons(ui, card, editing, danger);
                });
            });
        });
    }

    /// Why this needs an answer: what the command does, and the rule that asks.
    fn card_reason(&mut self, ui: &mut Ui, card: &Card) {
        let c = t();
        ui.horizontal_wrapped(|ui| {
            ui.spacing_mut().item_spacing = Vec2::new(4.0, 2.0);
            if let Class::Dangerous(why) = &card.class {
                let mut ch = why.chars();
                let why = ch.next().map(|f| f.to_uppercase().collect::<String>() + ch.as_str()).unwrap_or_default();
                ui.label(kit::text(format!("{why}."), 14.0, MEDIUM, c.no));
            }
            match &card.ruling {
                Some(r) => {
                    ui.label(kit::muted("Your"));
                    if kit::link(ui, &format!("{} profile", r.profile)).clicked() {
                        self.go(Route::Profiles);
                    }
                    match &r.rule {
                        Some(rule) => {
                            ui.label(kit::muted("asks for anything matching"));
                            ui.label(kit::code(rule, 14.0, REGULAR, c.fg));
                        }
                        None if card.editable => drop(ui.label(kit::muted("asks when no rule matches a command."))),
                        None => drop(ui.label(kit::muted("asks before this."))),
                    }
                }
                None => drop(ui.label(kit::muted("This always needs your answer."))),
            }
        });
    }

    fn card_buttons(&mut self, ui: &mut Ui, card: &Card, editing: bool, danger: bool) {
        let keys = self.hub.settings.lock().unwrap_or_else(|e| e.into_inner()).shortcuts.clone();
        let ready = card.since.elapsed() >= Duration::from_millis(400);
        if editing {
            let text = self.card_edit.as_ref().map(|e| e.1.trim().to_string()).unwrap_or_default();
            let enter = ui.input(|i| i.key_pressed(egui::Key::Enter));
            if Btn::new("Run this instead").solid().height(34.0).enabled(!text.is_empty()).show(ui).clicked() || (enter && !text.is_empty()) {
                self.card_edit = None;
                self.hub.resolve(card.id, Decision::Edited(text));
            } else if Btn::new("Cancel").height(34.0).show(ui).clicked() || ui.input(|i| i.key_pressed(egui::Key::Escape)) {
                self.card_edit = None;
            }
            return;
        }
        let allow = shortcuts::combo_text(&keys, Action::Allow);
        let deny = shortcuts::combo_text(&keys, Action::Deny);
        // Shortcuts answer cards inside a session only.
        let hint = |k: &str| if card.session.is_some() { k.to_string() } else { String::new() };
        if Btn::new("Allow once").solid().height(34.0).hint(&hint(&allow)).enabled(ready).show(ui).clicked() {
            self.answer(card, true);
        }
        if card.session.is_some() && card.editable && !danger && Btn::new("Allow for this session").height(34.0).enabled(ready).show(ui).clicked() {
            self.hub.resolve(card.id, Decision::Session);
        }
        if card.editable && Btn::new("Edit command").height(34.0).show(ui).clicked() {
            self.card_edit = Some((card.id, card.what.clone()));
        }
        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
            if Btn::new("Deny").danger().height(34.0).hint(&hint(&deny)).show(ui).clicked() {
                self.answer(card, false);
            }
        });
    }

    // ---------- without sessions ----------

    fn start_screen(&mut self, ui: &mut Ui) {
        let c = t();
        let recent: Vec<(u64, String, String)> = {
            let st = self.hub.settings.lock().unwrap_or_else(|e| e.into_inner());
            let lib = &st.library;
            let mut v: Vec<_> = lib.hosts.iter().filter(|h| h.last_used.is_some()).collect();
            v.sort_by(|a, b| b.last_used.cmp(&a.last_used));
            v.truncate(4);
            v.iter().map(|h| (h.id, h.name.clone(), lib.path(h.folder))).collect()
        };
        let width = 440.0_f32.min(ui.available_width() - 40.0);
        let height = 250.0 + if recent.is_empty() { 0.0 } else { 34.0 + recent.len() as f32 * 41.0 };
        let at = Rect::from_center_size(ui.max_rect().center(), Vec2::new(width, height)).intersect(ui.max_rect().shrink(20.0));
        ui.scope_builder(egui::UiBuilder::new().max_rect(at), |ui| {
            ui.spacing_mut().item_spacing.y = 8.0;
            ui.add(egui::Image::new(&self.logo).fit_to_exact_size(Vec2::splat(40.0)).corner_radius(CornerRadius::same(9)));
            ui.add_space(6.0);
            ui.label(kit::title("Connect to a server"));
            ui.label(kit::muted("Type an address, pick a host from the sidebar, or open a shell on this PC."));
            ui.add_space(8.0);
            ui.horizontal(|ui| {
                ui.spacing_mut().item_spacing.x = 8.0;
                let r = kit::field(ui, &mut self.empty_ssh_input, "user@host", width - 98.0, true);
                let go = Btn::new("Connect").solid().height(34.0).width(90.0).enabled(!self.empty_ssh_input.trim().is_empty()).show(ui).clicked();
                if go || kit::submitted(ui, &r) {
                    let args = self.empty_ssh_input.trim().to_string();
                    self.connect_ssh(&args);
                }
            });
            ui.horizontal(|ui| {
                ui.spacing_mut().item_spacing.x = 8.0;
                if Btn::new("Local shell").show(ui).clicked() {
                    self.spawn_local();
                }
                if Btn::new("Add a host").show(ui).clicked() {
                    self.hosts_ui.request = Some(super::hosts_page::Request::NewHost(None));
                    self.route = Route::Hosts;
                }
            });
            if !self.error.is_empty() {
                ui.label(RichText::new(&self.error).color(c.no));
            }
            if recent.is_empty() {
                return;
            }
            ui.add_space(14.0);
            ui.label(kit::note("Recent"));
            ui.spacing_mut().item_spacing.y = 1.0;
            for (id, name, path) in recent {
                let (r, resp) = ui.allocate_exact_size(Vec2::new(width, 40.0), Sense::click());
                resp.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Button, true, &name));
                if resp.hovered() {
                    ui.painter().rect_filled(r, 6.0, c.raise);
                }
                kit::focus_ring(ui, &resp, r, 6.0);
                glyph::paint(ui.painter(), Pos2::new(r.left() + 18.0, r.center().y), 16.0, &glyph::SERVER, c.mute);
                let x = kit::put(ui, r.left() + 36.0, r.center().y, kit::line(ui, &name, 14.0, MEDIUM, c.fg, width * 0.55));
                let g = kit::line(ui, &path, 12.0, REGULAR, c.mute, r.right() - x - 24.0);
                kit::put(ui, r.right() - 12.0 - g.size().x, r.center().y, g);
                if resp.on_hover_cursor(egui::CursorIcon::PointingHand).clicked() {
                    self.open_host(id, None);
                }
            }
        });
    }

    /// Colours of the terminal: the host's own theme, or the one from the settings.
    pub(super) fn terminal_theme(&self, s: &Session) -> super::TerminalTheme {
        let st = self.hub.settings.lock().unwrap_or_else(|e| e.into_inner());
        let own = s.host.and_then(|h| st.library.host(h)).and_then(|h| h.terminal_theme.clone());
        theme_preset(own.as_deref().unwrap_or(&st.theme))
    }
}

/// Agent name and what it is doing, at the right of the session bar.
fn agent_chip(ui: &mut Ui, name: &str, state: AgentState, on: bool) -> egui::Response {
    let c = t();
    let a = kit::line(ui, name, 14.0, MEDIUM, c.fg, 180.0);
    let b = kit::line(ui, state.label(), 14.0, REGULAR, if state == AgentState::NeedsYou { c.ask } else { c.mute }, 90.0);
    let w = 11.0 + 16.0 + a.size().x + 8.0 + b.size().x + 11.0;
    let (rect, resp) = ui.allocate_exact_size(Vec2::new(w, 30.0), Sense::click());
    let label = format!("{name} {}", state.label());
    resp.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Button, true, &label));
    if on || resp.hovered() {
        ui.painter().rect_filled(rect, 7.0, c.raise);
    }
    glyph::agent_mark(ui.painter(), Pos2::new(rect.left() + 15.0, rect.center().y), 8.0);
    let x = kit::put(ui, rect.left() + 27.0, rect.center().y, a);
    kit::put(ui, x + 8.0, rect.center().y, b);
    kit::focus_ring(ui, &resp, rect, 7.0);
    resp.on_hover_text("Show or hide the agent panel").on_hover_cursor(egui::CursorIcon::PointingHand)
}

/// A duration in words: "less than a minute", "24 min", "3 h 5 min", "2 days".
pub(super) fn ago(d: Duration) -> String {
    let m = d.as_secs() / 60;
    match m {
        0 => "less than a minute".to_string(),
        1..60 => format!("{m} min"),
        60..1440 if m % 60 == 0 => format!("{} h", m / 60),
        60..1440 => format!("{} h {} min", m / 60, m % 60),
        1440..2880 => "1 day".to_string(),
        _ => format!("{} days", m / 1440),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn durations_read_naturally() {
        for (secs, text) in [(12, "less than a minute"), (60, "1 min"), (3600, "1 h"), (3900, "1 h 5 min"), (90_000, "1 day"), (200_000, "2 days")] {
            assert_eq!(ago(Duration::from_secs(secs)), text);
        }
    }
}
