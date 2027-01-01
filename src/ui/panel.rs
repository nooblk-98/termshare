//! Side panel of the selected session: what agents may do here, temporary
//! access, connected agents, and the session's log.

use super::glyph;
use super::kit::{self, Btn, MEDIUM, REGULAR};
use super::shell::{AgentState, Now, Route};
use super::{App, Frame, Margin};
use crate::hub::Session;
use crate::profiles;
use crate::settings::Side;
use crate::theme::t;
use crate::timeline::{self, Tone, Waiting};
use eframe::egui::{self, Color32, Layout, Rect, Sense, Stroke, Ui, Vec2};
use std::sync::Arc;
use std::sync::atomic::Ordering;
use std::time::{Duration, Instant};

pub(super) const WIDTH: f32 = 320.0;

impl App {
    pub(super) fn panel_shown(&self) -> bool {
        !self.panel_collapsed && self.route == Route::Sessions && self.current().is_some()
    }

    pub(super) fn set_panel(&mut self, open: bool) {
        if open {
            self.route = Route::Sessions;
        }
        self.panel_collapsed = !open;
        self.hub.update_settings(|s| s.panel_collapsed = !open);
    }

    pub(super) fn side_panel(&mut self, ui: &mut Ui, now: &Now) {
        if !self.panel_shown() {
            return;
        }
        let Some(s) = self.current() else { return };
        let c = t();
        let side = self.hub.settings.lock().unwrap_or_else(|e| e.into_inner()).panel_side;
        let panel = if side == Side::Left { egui::Panel::left("session_panel") } else { egui::Panel::right("session_panel") };
        panel.exact_size(WIDTH).resizable(false).show_separator_line(false).frame(Frame::new().fill(c.side)).show(ui, |ui| {
            let r = ui.max_rect();
            let edge = if side == Side::Left { r.right() - 0.5 } else { r.left() + 0.5 };
            ui.painter().vline(edge, r.y_range(), Stroke::new(1.0, c.line));
            ui.spacing_mut().item_spacing = Vec2::ZERO;
            let (head, _) = ui.allocate_exact_size(Vec2::new(ui.available_width(), 44.0), Sense::hover());
            ui.painter().hline(head.x_range(), head.bottom() - 0.5, Stroke::new(1.0, c.line));
            let mut x = head.left() + 16.0;
            for (name, log) in [("Access", false), ("Session log", true)] {
                let on = self.panel_log == log;
                let g = kit::line(ui, name, 14.0, MEDIUM, if on { c.fg } else { c.mute }, 160.0);
                let tab = Rect::from_min_size(egui::pos2(x, head.top()), Vec2::new(g.size().x, 43.0));
                let resp = ui.interact(tab, ui.scope_id().with(name), Sense::click());
                resp.widget_info(|| egui::WidgetInfo::selected(egui::Role::Tab, true, on, name));
                if on {
                    ui.painter().hline(tab.x_range(), tab.bottom() - 1.0, Stroke::new(2.0, c.fg));
                }
                kit::focus_ring(ui, &resp, tab.shrink2(Vec2::new(-4.0, 8.0)), 4.0);
                x = kit::put(ui, x, tab.center().y, g) + 20.0;
                if resp.on_hover_cursor(egui::CursorIcon::PointingHand).clicked() {
                    self.panel_log = log;
                }
            }
            egui::ScrollArea::vertical().id_salt(("panel", s.id, self.panel_log)).auto_shrink([false, false]).show(ui, |ui| {
                let pad = Margin { left: 16, right: 16, top: if self.panel_log { 8 } else { 16 }, bottom: 16 };
                Frame::new().inner_margin(pad).show(ui, |ui| {
                    ui.set_width(WIDTH - 32.0);
                    if self.panel_log { self.session_log(ui, now, &s) } else { self.access(ui, now, &s) }
                });
            });
        });
    }

    fn access(&mut self, ui: &mut Ui, now: &Now, s: &Arc<Session>) {
        let w = ui.available_width();
        ui.spacing_mut().item_spacing.y = 12.0;
        ui.label(kit::heading("What agents can do here"));
        self.profile_select(ui, s, w);
        let p = self.hub.profile(&s.profile_name());
        ui.add(egui::Label::new(kit::muted(&p.description)).wrap());
        access_rows(ui, &p);
        if kit::link(ui, "Edit command rules").clicked() {
            self.go(Route::Profiles);
        }
        if !s.shared.load(Ordering::SeqCst) {
            return;
        }
        ui.add_space(8.0);
        kit::divider(ui);
        ui.add_space(2.0);
        self.temporary_access(ui, s);
        ui.add_space(8.0);
        kit::divider(ui);
        ui.add_space(2.0);
        ui.label(kit::heading("Connected agents"));
        self.agents_here(ui, now, s);
        if Btn::new("End agent access").danger().width(w).show(ui).clicked() {
            self.hub.set_profile(s, profiles::PRIVATE);
            self.toast("Agents can no longer see this session");
        }
    }

    /// Drop-down with every permission profile for a session.
    pub(super) fn profile_select(&mut self, ui: &mut Ui, s: &Arc<Session>, width: f32) {
        let names = profiles::names(&self.hub.settings.lock().unwrap_or_else(|e| e.into_inner()).profiles);
        let at = names.iter().position(|n| *n == s.profile_name()).unwrap_or(0);
        if let Some(i) = kit::select(ui, ("profile", s.id), &names, at, width) {
            self.hub.set_profile(s, &names[i]);
        }
    }

    /// Join code and the time agents have left.
    pub(super) fn temporary_access(&mut self, ui: &mut Ui, s: &Arc<Session>) {
        let c = t();
        ui.label(kit::heading("Temporary access"));
        ui.horizontal(|ui| {
            ui.label(kit::code(&s.code, 22.0, MEDIUM, c.fg).extra_letter_spacing(2.0));
            ui.with_layout(Layout::right_to_left(egui::Align::Center), |ui| {
                let copied = self.copied.is_some_and(|(what, at)| what == "code" && at.elapsed() < Duration::from_secs(2));
                let label = if copied { "Copied" } else { "Copy" };
                if Btn::new(label).glyph(&glyph::COPY).height(30.0).tip("Copy a message that lets an agent join").show(ui).clicked() {
                    let ctx = ui.ctx().clone();
                    self.copy_join_code(&ctx, s);
                }
            });
        });
        let left = s.access_left();
        ui.horizontal(|ui| {
            let text = match left {
                Some(d) => format!("Code stops working in {} min", d.as_secs().div_ceil(60)),
                None => "Works until you end access".to_string(),
            };
            ui.label(kit::muted(text));
            ui.with_layout(Layout::right_to_left(egui::Align::Center), |ui| {
                let label = if left.is_some() { "Add 30 min" } else { "End in 30 min" };
                if kit::link(ui, label).clicked() {
                    let half = Duration::from_secs(30 * 60);
                    *s.access_until.lock().unwrap_or_else(|e| e.into_inner()) = Some(Instant::now() + left.unwrap_or_default() + half);
                }
            });
        });
    }

    /// Agents that use this session, each with its own pause button.
    pub(super) fn agents_here(&mut self, ui: &mut Ui, now: &Now, s: &Arc<Session>) {
        let c = t();
        let agents = now.agents_in(s);
        if agents.is_empty() {
            ui.add(egui::Label::new(kit::muted("None yet. Copy the code above and give it to your agent.")).wrap());
        }
        if let Some(run) = s.running() {
            let pad = Margin { left: 12, right: 6, top: 6, bottom: 6 };
            Frame::new().fill(c.term).corner_radius(6).inner_margin(pad).show(ui, |ui| {
                ui.horizontal(|ui| {
                    ui.with_layout(Layout::right_to_left(egui::Align::Center), |ui| {
                        if Btn::new("Stop").danger().height(28.0).tip("Press Ctrl+C in this session").show(ui).clicked() {
                            self.hub.stop_agent(s);
                        }
                        let secs = run.started.elapsed().as_secs();
                        ui.label(kit::note(format!("{}:{:02}", secs / 60, secs % 60)));
                        ui.with_layout(Layout::left_to_right(egui::Align::Center), |ui| {
                            ui.add(egui::Label::new(kit::code(run.cmd.lines().next().unwrap_or(""), 12.0, REGULAR, c.agent)).truncate());
                        });
                    });
                });
            });
        }
        for (sid, a) in agents {
            ui.horizontal(|ui| {
                ui.spacing_mut().item_spacing.x = 10.0;
                kit::agent_tile(ui, &a.name, 30.0);
                ui.with_layout(Layout::right_to_left(egui::Align::Center), |ui| {
                    if Btn::new(if a.paused { "Resume" } else { "Pause" }).height(28.0).show(ui).clicked() {
                        self.hub.set_client_paused(sid, !a.paused);
                    }
                    ui.with_layout(Layout::top_down(egui::Align::Min), |ui| {
                        ui.spacing_mut().item_spacing.y = 0.0;
                        ui.add(egui::Label::new(kit::strong(&a.name)).truncate());
                        let state = if a.paused || now.paused {
                            "Paused by you"
                        } else if now.agent_state(s) == AgentState::NeedsYou && now.cards.iter().any(|x| x.session == Some(s.id) && x.agent == a.name) {
                            "Waiting for your approval"
                        } else if s.running().is_some_and(|r| r.agent == a.name) {
                            "Running a command"
                        } else if a.is_idle() {
                            "Idle"
                        } else {
                            "Connected"
                        };
                        ui.label(kit::text(state, 12.0, REGULAR, c.mute));
                    });
                });
            });
        }
    }

    fn session_log(&mut self, ui: &mut Ui, now: &Now, s: &Arc<Session>) {
        let c = t();
        let items = {
            let log = self.hub.activity.lock().unwrap_or_else(|e| e.into_inner());
            let mine: Vec<_> = log.iter().rev().filter(|e| e.session == s.id).take(60).cloned().collect();
            let mine: Vec<_> = mine.into_iter().rev().collect();
            let waiting: Vec<Waiting> = now.cards.iter().filter(|x| x.session == Some(s.id)).map(|x| Waiting { what: &x.what }).collect();
            timeline::items(&mine, &waiting, 60)
        };
        if items.is_empty() {
            ui.add_space(8.0);
            ui.add(egui::Label::new(kit::muted("Nothing yet. What agents do in this session shows up here.")).wrap());
        }
        for i in items {
            ui.add_space(10.0);
            let ink: Color32 = match i.tone {
                Tone::Waiting => c.ask,
                Tone::Done => c.ok,
                Tone::Failed => c.no,
                Tone::Info => c.mute,
            };
            let title = i.title.trim_end_matches(':').to_string();
            let (main, verdict) = match i.code {
                Some(code) => (code, title),
                None => (title, String::new()),
            };
            ui.add(egui::Label::new(kit::code(main, 12.0, REGULAR, c.fg)).wrap());
            ui.add_space(3.0);
            ui.horizontal(|ui| {
                ui.label(kit::text(verdict, 12.0, REGULAR, ink));
                ui.with_layout(Layout::right_to_left(egui::Align::Center), |ui| {
                    ui.label(kit::note(i.time.chars().take(5).collect::<String>()));
                });
            });
            ui.add_space(10.0);
            kit::divider(ui);
        }
        ui.add_space(14.0);
        if kit::link(ui, "Open full activity").clicked() {
            self.go(Route::Activity);
        }
    }
}

/// The three lines that sum up a profile.
pub(super) fn access_rows(ui: &mut Ui, p: &profiles::Profile) {
    let c = t();
    let [allow, ask, deny] = p.summary();
    ui.scope(|ui| {
        ui.spacing_mut().item_spacing.y = 6.0;
        for (g, name, ink, text) in [(Some(&glyph::CHECK), "Allow", c.ok, allow), (None, "Prompt", c.ask, ask), (Some(&glyph::CLOSE), "Not allowed", c.no, deny)] {
            ui.horizontal_top(|ui| {
                ui.spacing_mut().item_spacing.x = 8.0;
                let (r, _) = ui.allocate_exact_size(Vec2::new(104.0, 20.0), Sense::hover());
                let mark = egui::pos2(r.left() + 6.0, r.center().y);
                match g {
                    Some(g) => glyph::paint(ui.painter(), mark, if name == "Allow" { 13.0 } else { 8.0 }, g, ink),
                    None => drop(kit::put(ui, r.left() + 2.5, r.center().y, kit::line(ui, "?", 14.0, MEDIUM, ink, 20.0))),
                }
                kit::put(ui, r.left() + 18.0, r.center().y, kit::line(ui, name, 14.0, REGULAR, ink, 86.0));
                ui.add(egui::Label::new(kit::body(text)).wrap());
            });
        }
    });
}
