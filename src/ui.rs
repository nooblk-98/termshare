//! Native GUI: tabs, terminal view (rendered from the vt100 screen), and a
//! side panel with MCP info, approvals and the AI activity log.

use crate::hub::{Hub, Session, Source};
use eframe::egui::{self, Color32, FontId, Key, Pos2, Rect, Sense, Vec2};
use std::sync::Arc;
use std::sync::atomic::Ordering;

/// Text selection in viewport (row, col) cells; cleared when the view scrolls.
struct Sel {
    session: u32,
    a: (u16, u16),
    b: (u16, u16),
    scroll: usize,
}

pub struct App {
    sel: Option<Sel>,
    hub: Arc<Hub>,
    token: String,
    selected: Option<u32>,
    ssh_input: String,
    error: String,
    font: FontId,
}

impl App {
    pub fn new(cc: &eframe::CreationContext<'_>, hub: Arc<Hub>, token: String) -> Self {
        *hub.repaint.lock().unwrap() = Some(cc.egui_ctx.clone());
        cc.egui_ctx.set_theme(egui::ThemePreference::Dark);
        Self {
            sel: None,
            hub,
            token,
            selected: None,
            ssh_input: String::new(),
            error: String::new(),
            font: FontId::monospace(15.0),
        }
    }

    fn current(&self) -> Option<Arc<Session>> {
        self.selected.and_then(|id| self.hub.get(id))
    }
}

fn xterm_color(c: vt100::Color, default: Color32) -> Color32 {
    const BASE: [(u8, u8, u8); 16] = [
        (0, 0, 0), (205, 49, 49), (13, 188, 121), (229, 229, 16),
        (36, 114, 200), (188, 63, 188), (17, 168, 205), (229, 229, 229),
        (102, 102, 102), (241, 76, 76), (35, 209, 139), (245, 245, 67),
        (59, 142, 234), (214, 112, 214), (41, 184, 219), (255, 255, 255),
    ];
    match c {
        vt100::Color::Default => default,
        vt100::Color::Rgb(r, g, b) => Color32::from_rgb(r, g, b),
        vt100::Color::Idx(i) => {
            let i = i as usize;
            if i < 16 {
                let (r, g, b) = BASE[i];
                Color32::from_rgb(r, g, b)
            } else if i < 232 {
                let n = i - 16;
                let lv = |v: usize| if v == 0 { 0 } else { (55 + v * 40) as u8 };
                Color32::from_rgb(lv(n / 36), lv((n / 6) % 6), lv(n % 6))
            } else {
                let g = (8 + (i - 232) * 10) as u8;
                Color32::from_rgb(g, g, g)
            }
        }
    }
}

const DEF_FG: Color32 = Color32::from_rgb(204, 204, 204);
const DEF_BG: Color32 = Color32::from_rgb(18, 18, 18);

impl eframe::App for App {
    fn ui(&mut self, ui: &mut egui::Ui, _frame: &mut eframe::Frame) {
        let ctx = ui.ctx().clone();
        // keep selection valid
        let sessions = self.hub.sessions();
        if self.current().is_none() {
            self.selected = sessions.first().map(|s| s.id);
        }

        egui::Panel::top("top").show(ui, |ui| {
            ui.horizontal(|ui| {
                ui.label("ssh");
                let r = ui.add(
                    egui::TextEdit::singleline(&mut self.ssh_input)
                        .hint_text("user@host  (extra ssh args allowed, e.g. -p 2222)")
                        .desired_width(340.0),
                );
                let enter = r.lost_focus() && ui.input(|i| i.key_pressed(Key::Enter));
                if (ui.button("Connect").clicked() || enter) && !self.ssh_input.trim().is_empty() {
                    match self.hub.spawn(Some(self.ssh_input.trim())) {
                        Ok(s) => {
                            self.selected = Some(s.id);
                            self.ssh_input.clear();
                            self.error.clear();
                        }
                        Err(e) => self.error = e.to_string(),
                    }
                }
                if ui.button("Local shell").clicked() {
                    match self.hub.spawn(None) {
                        Ok(s) => self.selected = Some(s.id),
                        Err(e) => self.error = e.to_string(),
                    }
                }
                if !self.error.is_empty() {
                    ui.colored_label(Color32::LIGHT_RED, &self.error);
                }
            });
            ui.horizontal_wrapped(|ui| {
                let mut close = None;
                for s in &sessions {
                    let alive = s.alive.load(Ordering::SeqCst);
                    let label = format!("{} {} {}", if alive { "●" } else { "○" }, s.id, s.name);
                    if ui.selectable_label(self.selected == Some(s.id), label).clicked() {
                        self.selected = Some(s.id);
                    }
                    if ui.small_button("✕").clicked() {
                        close = Some(s.id);
                    }
                    ui.separator();
                }
                if let Some(id) = close {
                    self.hub.remove(id);
                }
            });
        });

        egui::Panel::right("side").default_size(340.0).show(ui, |ui| {
            ui.heading("AI / MCP");
            let status = self.hub.mcp_status.lock().unwrap().clone();
            ui.label(format!("endpoint: {status}"));
            let mut req = self.hub.require_approval.load(Ordering::SeqCst);
            if ui.checkbox(&mut req, "Require my approval for AI actions").changed() {
                self.hub.require_approval.store(req, Ordering::SeqCst);
            }
            if ui.button("Copy Claude Code setup command").clicked() {
                ui.ctx().copy_text(format!(
                    "claude mcp add --transport http termshare {status} --header \"Authorization: Bearer {}\"",
                    self.token
                ));
            }
            ui.separator();

            let pending: Vec<(u32, String)> = self
                .hub
                .pending
                .lock()
                .unwrap()
                .iter()
                .map(|p| (p.id, p.what.clone()))
                .collect();
            if !pending.is_empty() {
                ui.colored_label(Color32::YELLOW, "Waiting for approval");
                for (id, what) in pending {
                    ui.group(|ui| {
                        ui.label(egui::RichText::new(what).monospace());
                        ui.horizontal(|ui| {
                            if ui.button("Allow").clicked() {
                                self.hub.resolve(id, true);
                            }
                            if ui.button("Deny").clicked() {
                                self.hub.resolve(id, false);
                            }
                        });
                    });
                }
                ui.separator();
            }

            ui.label("AI activity");
            egui::ScrollArea::vertical().stick_to_bottom(true).show(ui, |ui| {
                for e in self.hub.activity.lock().unwrap().iter() {
                    let who = match e.source {
                        Source::Ai => ("AI", Color32::from_rgb(120, 170, 255)),
                        Source::System => ("sys", Color32::GRAY),
                    };
                    ui.horizontal_wrapped(|ui| {
                        ui.colored_label(who.1, format!("[{} #{}]", who.0, e.session));
                        ui.label(egui::RichText::new(&e.text).monospace());
                    });
                }
            });
        });

        egui::CentralPanel::default()
            .frame(egui::Frame::new().fill(DEF_BG).inner_margin(6.0))
            .show(ui, |ui| {
                let Some(s) = self.current() else {
                    ui.centered_and_justified(|ui| {
                        ui.label("Open a session: type user@host above, or start a local shell.");
                    });
                    return;
                };
                self.terminal(ui, &ctx, &s);
            });
    }
}

impl App {
    fn terminal(&mut self, ui: &mut egui::Ui, ctx: &egui::Context, s: &Arc<Session>) {
        let (cw, ch) = ctx.fonts_mut(|f| (f.glyph_width(&self.font, 'M'), f.row_height(&self.font)));
        let avail = ui.available_size();
        let cols = ((avail.x / cw).floor() as u16).max(2);
        let rows = ((avail.y / ch).floor() as u16).max(2);
        s.resize(cols, rows);

        let (rect, resp) = ui.allocate_exact_size(avail, Sense::click_and_drag());
        if resp.clicked() {
            resp.request_focus();
        }
        if !ctx.egui_wants_keyboard_input() {
            resp.request_focus();
        }
        ctx.memory_mut(|m| {
            m.set_focus_lock_filter(
                resp.id,
                egui::EventFilter {
                    tab: true,
                    horizontal_arrows: true,
                    vertical_arrows: true,
                    escape: true,
                },
            )
        });

        // ---- mouse selection ----
        let cell_at = |p: Pos2| -> (u16, u16) {
            let c = (((p.x - rect.min.x) / cw).floor().max(0.0) as u16).min(cols - 1);
            let r = (((p.y - rect.min.y) / ch).floor().max(0.0) as u16).min(rows - 1);
            (r, c)
        };
        let cur_scroll = *s.scroll.lock().unwrap();
        if resp.drag_started_by(egui::PointerButton::Primary) {
            if let Some(p) = resp.interact_pointer_pos() {
                let c = cell_at(p);
                self.sel = Some(Sel { session: s.id, a: c, b: c, scroll: cur_scroll });
            }
        } else if resp.dragged_by(egui::PointerButton::Primary) {
            if let (Some(p), Some(sel)) = (resp.interact_pointer_pos(), self.sel.as_mut()) {
                sel.b = cell_at(p);
            }
        } else if resp.clicked() {
            self.sel = None;
        }
        if let Some(sel) = &self.sel {
            if sel.session != s.id || sel.scroll != cur_scroll {
                self.sel = None;
            }
        }
        let has_sel = self.sel.as_ref().is_some_and(|x| x.a != x.b);
        let mut copy_now = false;

        // ---- input ----
        if resp.has_focus() {
            let app_cursor = s.parser.lock().unwrap().screen().application_cursor();
            let events = ui.input(|i| i.events.clone());
            for ev in events {
                let out: Option<String> = match ev {
                    egui::Event::Text(t) => Some(t),
                    egui::Event::Paste(t) => Some(t),
                    egui::Event::Copy => {
                        if has_sel {
                            copy_now = true;
                            None
                        } else {
                            Some("\x03".into())
                        }
                    }
                    egui::Event::Key { key: Key::C, pressed: true, modifiers, .. }
                        if modifiers.ctrl && modifiers.shift =>
                    {
                        copy_now = true;
                        None
                    }
                    egui::Event::Cut => Some("\x18".into()),
                    egui::Event::Key { key, pressed: true, modifiers, .. } => {
                        key_bytes(key, modifiers, app_cursor)
                    }
                    _ => None,
                };
                if let Some(o) = out {
                    self.sel = None;
                    *s.scroll.lock().unwrap() = 0;
                    s.write(o.as_bytes());
                }
            }
        }
        // scrollback
        if resp.hovered() {
            let dy = ui.input(|i| i.smooth_scroll_delta.y);
            if dy != 0.0 {
                let mut sc = s.scroll.lock().unwrap();
                let lines = (dy / ch).round() as i64;
                *sc = (*sc as i64 + lines).clamp(0, crate::hub::SCROLLBACK as i64) as usize;
            }
        }

        // ---- paint ----
        let painter = ui.painter_at(rect);
        let mut parser = s.parser.lock().unwrap();
        let scroll = *s.scroll.lock().unwrap();
        parser.screen_mut().set_scrollback(scroll);
        let screen = parser.screen();
        let (srows, scols) = screen.size();
        let (srows, scols) = (srows.get(), scols.get());
        let origin = rect.min;
        let range = self.sel.as_ref().filter(|x| x.a != x.b).map(|x| {
            if x.a <= x.b { (x.a, x.b) } else { (x.b, x.a) }
        });
        let in_sel = |r: u16, c: u16| range.is_some_and(|(a, b)| (r, c) >= a && (r, c) <= b);
        for r in 0..srows {
            for c in 0..scols {
                let Some(cell) = screen.cell(r, c) else { continue };
                if cell.is_wide_continuation() {
                    continue;
                }
                let (mut fg, mut bg) = (xterm_color(cell.fgcolor(), DEF_FG), xterm_color(cell.bgcolor(), DEF_BG));
                if cell.inverse() {
                    std::mem::swap(&mut fg, &mut bg);
                }
                if in_sel(r, c) {
                    bg = Color32::from_rgb(52, 92, 160);
                    fg = Color32::WHITE;
                }
                let w = if cell.is_wide() { 2.0 } else { 1.0 };
                let pos = Pos2::new(origin.x + c as f32 * cw, origin.y + r as f32 * ch);
                if bg != DEF_BG {
                    painter.rect_filled(Rect::from_min_size(pos, Vec2::new(cw * w, ch)), 0.0, bg);
                }
                let txt = cell.contents();
                if !txt.is_empty() && txt != " " {
                    painter.text(pos, egui::Align2::LEFT_TOP, txt, self.font.clone(), fg);
                }
                if cell.underline() {
                    let y = pos.y + ch - 1.0;
                    painter.line_segment([Pos2::new(pos.x, y), Pos2::new(pos.x + cw * w, y)], (1.0, fg));
                }
            }
        }
        if copy_now {
            if let Some((a, b)) = range {
                let mut out = String::new();
                for r in a.0..=b.0 {
                    let c0 = if r == a.0 { a.1 } else { 0 };
                    let c1 = if r == b.0 { b.1 } else { scols - 1 };
                    let mut line = String::new();
                    for c in c0..=c1.min(scols - 1) {
                        match screen.cell(r, c) {
                            Some(cell) if cell.is_wide_continuation() => {}
                            Some(cell) if !cell.contents().is_empty() => line.push_str(&cell.contents()),
                            _ => line.push(' '),
                        }
                    }
                    out.push_str(line.trim_end());
                    if r != b.0 {
                        out.push('\n');
                    }
                }
                ctx.copy_text(out);
            }
            self.sel = None;
        }
        if scroll == 0 && !screen.hide_cursor() {
            let (cr, cc) = screen.cursor_position();
            let pos = Pos2::new(origin.x + cc as f32 * cw, origin.y + cr as f32 * ch);
            let color = if resp.has_focus() { Color32::from_rgba_unmultiplied(220, 220, 220, 150) } else { Color32::TRANSPARENT };
            painter.rect_filled(Rect::from_min_size(pos, Vec2::new(cw, ch)), 0.0, color);
            if !resp.has_focus() {
                painter.rect_stroke(
                    Rect::from_min_size(pos, Vec2::new(cw, ch)),
                    0.0,
                    (1.0, Color32::GRAY),
                    egui::StrokeKind::Inside,
                );
            }
        }
        if !s.alive.load(Ordering::SeqCst) {
            painter.text(
                rect.right_top() + Vec2::new(-8.0, 8.0),
                egui::Align2::RIGHT_TOP,
                "[session ended]",
                self.font.clone(),
                Color32::LIGHT_RED,
            );
        }
        parser.screen_mut().set_scrollback(0);
    }
}

fn key_bytes(key: Key, m: egui::Modifiers, app_cursor: bool) -> Option<String> {
    let arrow = |c: char| {
        Some(if app_cursor { format!("\x1bO{c}") } else { format!("\x1b[{c}") })
    };
    match key {
        Key::Enter => Some("\r".into()),
        Key::Backspace => Some("\x7f".into()),
        Key::Tab => Some(if m.shift { "\x1b[Z".into() } else { "\t".into() }),
        Key::Escape => Some("\x1b".into()),
        Key::ArrowUp => arrow('A'),
        Key::ArrowDown => arrow('B'),
        Key::ArrowRight => arrow('C'),
        Key::ArrowLeft => arrow('D'),
        Key::Home => Some("\x1b[H".into()),
        Key::End => Some("\x1b[F".into()),
        Key::Delete => Some("\x1b[3~".into()),
        Key::Insert => Some("\x1b[2~".into()),
        Key::PageUp => Some("\x1b[5~".into()),
        Key::PageDown => Some("\x1b[6~".into()),
        Key::C | Key::X | Key::V if m.ctrl => None, // handled as Copy/Cut/Paste events
        k if m.ctrl && !m.alt => {
            // Ctrl+A..Z (C/X/V arrive as Copy/Cut/Paste events instead)
            let name = k.name();
            let ch = name.chars().next()?;
            if name.len() == 1 && ch.is_ascii_alphabetic() {
                Some(((ch.to_ascii_uppercase() as u8 - b'@') as char).to_string())
            } else {
                None
            }
        }
        _ => None,
    }
}
