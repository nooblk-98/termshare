//! Native GUI: title bar, connect bar, session tabs, terminal view (rendered
//! from the vt100 screen), status footer, and the AI / MCP inspector sidebar.
//! Colours follow the dark Material-style tokens of the design mock.

use crate::hub::{Hub, Session, Source};
use eframe::egui::{
    self, Align, Color32, CornerRadius, FontId, Frame, Key, Layout, Margin, Pos2, Rect, RichText, Sense, Stroke, Vec2,
};
use std::sync::Arc;
use std::sync::atomic::Ordering;
use std::time::{Duration, Instant};

// ---- design tokens (dark) ----
const BG: Color32 = Color32::from_rgb(0x11, 0x13, 0x18); // background
const LOWEST: Color32 = Color32::from_rgb(0x0C, 0x0E, 0x13); // terminal / inputs
const LOW: Color32 = Color32::from_rgb(0x1A, 0x1B, 0x21); // bars, sidebar
const CONT: Color32 = Color32::from_rgb(0x1E, 0x20, 0x25); // cards
const HIGH: Color32 = Color32::from_rgb(0x28, 0x2A, 0x2F); // buttons, active tab
const HIGHEST: Color32 = Color32::from_rgb(0x33, 0x35, 0x3A); // hover
const ON: Color32 = Color32::from_rgb(0xE2, 0xE2, 0xE9);
const ON_VAR: Color32 = Color32::from_rgb(0xC2, 0xC6, 0xD6);
const OUTLINE: Color32 = Color32::from_rgb(0x8C, 0x90, 0x9F);
const OUTLINE_VAR: Color32 = Color32::from_rgb(0x42, 0x47, 0x54);
const PRIMARY: Color32 = Color32::from_rgb(0xAD, 0xC6, 0xFF);
const ON_PRIMARY: Color32 = Color32::from_rgb(0x00, 0x2E, 0x6A);
const ACCENT: Color32 = Color32::from_rgb(0x4D, 0x8E, 0xFF);
const SUCCESS: Color32 = Color32::from_rgb(0x4E, 0xDE, 0xA3);
const TERTIARY: Color32 = Color32::from_rgb(0xFF, 0xB7, 0x86);
const ERROR: Color32 = Color32::from_rgb(0xFF, 0xB4, 0xAB);

const DEF_FG: Color32 = ON;
const DEF_BG: Color32 = LOWEST;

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
    logo: egui::TextureHandle,
    show_connect: bool,
    conn_fmt: usize,
    conn_scope: usize,
    copied: Option<(&'static str, Instant)>,
}

impl App {
    pub fn new(cc: &eframe::CreationContext<'_>, hub: Arc<Hub>, token: String) -> Self {
        *hub.repaint.lock().unwrap() = Some(cc.egui_ctx.clone());
        cc.egui_ctx.send_viewport_cmd(egui::ViewportCommand::SetTheme(egui::SystemTheme::Dark)); // dark title bar
        install_fonts(&cc.egui_ctx);
        apply_style(&cc.egui_ctx);
        let icon = eframe::icon_data::from_png_bytes(include_bytes!("../assets/icon.png")).expect("valid icon");
        let logo = cc.egui_ctx.load_texture(
            "logo",
            egui::ColorImage::from_rgba_unmultiplied([icon.width as usize, icon.height as usize], &icon.rgba),
            egui::TextureOptions::LINEAR,
        );
        Self {
            sel: None,
            hub,
            token,
            selected: None,
            ssh_input: String::new(),
            error: String::new(),
            font: FontId::monospace(14.0),
            logo,
            show_connect: false,
            conn_fmt: 0,
            conn_scope: 0,
            copied: None,
        }
    }

    fn current(&self) -> Option<Arc<Session>> {
        self.selected.and_then(|id| self.hub.get(id))
    }
}

// ---------- theme helpers ----------

fn install_fonts(ctx: &egui::Context) {
    #[cfg(windows)]
    {
        let mut fonts = egui::FontDefinitions::default();
        let mut load = |name: &str, files: &[&str], family: egui::FontFamily| {
            for f in files {
                if let Ok(bytes) = std::fs::read(format!("C:\\Windows\\Fonts\\{f}")) {
                    fonts.font_data.insert(name.to_string(), Arc::new(egui::FontData::from_owned(bytes)));
                    if let Some(list) = fonts.families.get_mut(&family) {
                        list.insert(0, name.to_string());
                    }
                    break;
                }
            }
        };
        load("ui-sans", &["segoeui.ttf"], egui::FontFamily::Proportional);
        load("ui-mono", &["CascadiaMono.ttf", "CascadiaCode.ttf", "consola.ttf"], egui::FontFamily::Monospace);
        ctx.set_fonts(fonts);
    }
    #[cfg(not(windows))]
    let _ = ctx;
}

fn apply_style(ctx: &egui::Context) {
    ctx.set_theme(egui::ThemePreference::Dark);
    let mut v = egui::Visuals::dark();
    v.panel_fill = BG;
    v.window_fill = CONT;
    v.extreme_bg_color = LOWEST;
    v.faint_bg_color = LOW;
    v.override_text_color = Some(ON);
    v.selection.bg_fill = ACCENT.linear_multiply(0.45);
    v.selection.stroke = Stroke::new(1.0, PRIMARY);
    v.hyperlink_color = PRIMARY;
    let r = CornerRadius::same(6);
    v.widgets.noninteractive.bg_stroke = Stroke::new(1.0, OUTLINE_VAR);
    v.widgets.noninteractive.corner_radius = r;
    for (w, fill) in [
        (&mut v.widgets.inactive, HIGH),
        (&mut v.widgets.hovered, HIGHEST),
        (&mut v.widgets.active, HIGHEST),
        (&mut v.widgets.open, HIGH),
    ] {
        w.bg_fill = fill;
        w.weak_bg_fill = fill;
        w.corner_radius = r;
        w.bg_stroke = Stroke::new(1.0, OUTLINE_VAR);
        w.fg_stroke = Stroke::new(1.0, ON);
    }
    v.widgets.hovered.bg_stroke = Stroke::new(1.0, ACCENT);
    v.widgets.active.bg_stroke = Stroke::new(1.0, ACCENT);
    ctx.set_visuals_of(egui::Theme::Dark, v);
    ctx.style_mut_of(egui::Theme::Dark, |s| {
        s.spacing.item_spacing = Vec2::new(8.0, 6.0);
        s.spacing.button_padding = Vec2::new(14.0, 6.0);
        s.spacing.interact_size.y = 28.0;
    });
}

/// Plain-text briefing a user can paste into any AI chat so it can join the session over HTTP.
fn agent_instructions(url: &str, token: &str, bound: Option<u32>) -> String {
    let (scope, sid) = match bound {
        Some(id) => (
            format!("This endpoint is bound to terminal session {id}: the \"session\" argument is optional and it can only control that session."),
            format!("{id}"),
        ),
        None => (
            "Start with list_sessions to see the terminal sessions I have shared with you, then pass the session id to the other tools.".to_string(),
            "1".to_string(),
        ),
    };
    "You can see and control my live terminal through termshare, a local MCP server (JSON-RPC 2.0 over HTTP).

Endpoint: @URL@
Header:   Authorization: Bearer @TOKEN@

@SCOPE@

Call a tool with an HTTP POST, for example (use curl.exe on Windows):
  curl -s -X POST @URL@ -H \"Authorization: Bearer @TOKEN@\" -H \"Content-Type: application/json\" -d '{\"jsonrpc\":\"2.0\",\"id\":1,\"method\":\"tools/call\",\"params\":{\"name\":\"read_screen\",\"arguments\":{\"session\":@SID@}}}'

Tools (all via method \"tools/call\"):
  list_sessions            - shared sessions
  read_screen(session)     - what is on screen right now
  read_output(session, since) - raw output since a byte cursor (returns the next cursor)
  run_command(session, command, timeout_secs) - run a command and get output + exit code (needs a POSIX shell)
  send_input(session, text) - raw keystrokes (use \\r for Enter, \\u0003 for Ctrl-C), for prompts/editors
  wait_for(session, pattern, timeout_secs)
  close_session(session)

Rules: it is the same shell I am typing in, so read_screen first and do not interrupt what I am doing. Ask before anything destructive. I may have to approve each action in the app, so wait for it. Never print or store the token."
        .replace("@URL@", url)
        .replace("@TOKEN@", token)
        .replace("@SCOPE@", &scope)
        .replace("@SID@", &sid)
}

fn shorten(s: &str, max: usize) -> String {
    if s.chars().count() <= max {
        s.to_string()
    } else {
        format!("{}…", s.chars().take(max - 1).collect::<String>())
    }
}

fn mono(t: impl Into<String>) -> RichText {
    RichText::new(t.into()).monospace().size(12.0)
}

fn small(t: impl Into<String>, color: Color32) -> RichText {
    RichText::new(t.into()).size(11.5).color(color)
}

fn dot(ui: &mut egui::Ui, color: Color32) {
    let (r, _) = ui.allocate_exact_size(Vec2::splat(8.0), Sense::hover());
    ui.painter().circle_filled(r.center(), 3.5, color);
}

fn pill(ui: &mut egui::Ui, dot_color: Color32, text: &str, text_color: Color32) {
    // Size the pill to its text so it never stretches inside wide layouts.
    let text_w = ui
        .ctx()
        .fonts_mut(|f| f.layout_no_wrap(text.to_string(), FontId::proportional(11.5), text_color).size().x);
    Frame::new()
        .fill(HIGH)
        .corner_radius(CornerRadius::same(255))
        .inner_margin(Margin::symmetric(9, 3))
        .show(ui, |ui| {
            ui.allocate_ui_with_layout(
                Vec2::new(text_w + 8.0 + 5.0 + 2.0, 16.0),
                Layout::left_to_right(Align::Center),
                |ui| {
                    ui.spacing_mut().item_spacing.x = 5.0;
                    dot(ui, dot_color);
                    ui.label(small(text, text_color));
                },
            );
        });
}

fn card<R>(ui: &mut egui::Ui, stroke: Color32, add: impl FnOnce(&mut egui::Ui) -> R) {
    Frame::new()
        .fill(CONT)
        .stroke(Stroke::new(1.0, stroke))
        .corner_radius(CornerRadius::same(12))
        .inner_margin(Margin::same(12))
        .show(ui, |ui| {
            ui.set_width(ui.available_width());
            add(ui)
        });
}

fn primary_btn(ui: &mut egui::Ui, text: &str, full: bool) -> egui::Response {
    let b = egui::Button::new(RichText::new(text).color(ON_PRIMARY).strong())
        .fill(PRIMARY)
        .stroke(Stroke::NONE)
        .corner_radius(CornerRadius::same(6));
    if full {
        ui.add_sized([ui.available_width(), 28.0], b)
    } else {
        ui.add(b)
    }
}

fn secondary_btn(ui: &mut egui::Ui, text: &str, full: bool) -> egui::Response {
    let b = egui::Button::new(RichText::new(text).color(ON))
        .fill(HIGH)
        .stroke(Stroke::new(1.0, OUTLINE_VAR))
        .corner_radius(CornerRadius::same(6));
    if full {
        ui.add_sized([ui.available_width(), 28.0], b)
    } else {
        ui.add(b)
    }
}

/// Titled code box with a Copy button; `shown` may mask secrets, `full` is what gets copied.
fn snippet(
    ui: &mut egui::Ui,
    id: &'static str,
    title: &str,
    shown: &str,
    full: &str,
    copied: &mut Option<(&'static str, Instant)>,
) {
    ui.label(small(title, ON_VAR));
    Frame::new()
        .fill(LOWEST)
        .stroke(Stroke::new(1.0, OUTLINE_VAR))
        .corner_radius(CornerRadius::same(6))
        .inner_margin(Margin::same(8))
        .show(ui, |ui| {
            ui.set_width(ui.available_width());
            ui.horizontal(|ui| {
                let just = copied.is_some_and(|(k, t)| k == id && t.elapsed() < Duration::from_millis(1800));
                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    if ui.small_button(if just { "Copied" } else { "Copy" }).clicked() {
                        ui.ctx().copy_text(full.to_string());
                        *copied = Some((id, Instant::now()));
                        ui.ctx().request_repaint_after(Duration::from_millis(1900));
                    }
                });
            });
            ui.add(egui::Label::new(mono(shown)).wrap());
        });
}

/// Full-width call-to-action button with a painted plug icon.
fn connect_button(ui: &mut egui::Ui, text: &str) -> egui::Response {
    let (rect, resp) = ui.allocate_exact_size(Vec2::new(ui.available_width(), 34.0), Sense::click());
    let fill = if resp.hovered() { PRIMARY.linear_multiply(0.88) } else { PRIMARY };
    let p = ui.painter();
    p.rect_filled(rect, CornerRadius::same(8), fill);
    let c = Pos2::new(rect.left() + 24.0, rect.center().y);
    let k = 1.45;
    let st = Stroke::new(1.8, ON_PRIMARY);
    let v = |x: f32, y: f32| c + Vec2::new(x * k, y * k);
    p.rect_stroke(
        Rect::from_center_size(v(0.0, 1.0), Vec2::new(10.0 * k, 8.0 * k)),
        2.5,
        st,
        egui::StrokeKind::Inside,
    );
    p.line_segment([v(-2.5, -3.0), v(-2.5, -6.5)], st);
    p.line_segment([v(2.5, -3.0), v(2.5, -6.5)], st);
    p.line_segment([v(0.0, 5.0), v(0.0, 8.5)], st);
    p.text(
        Pos2::new(rect.left() + 48.0, rect.center().y),
        egui::Align2::LEFT_CENTER,
        text,
        FontId::proportional(15.0),
        ON_PRIMARY,
    );
    resp.on_hover_cursor(egui::CursorIcon::PointingHand)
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

// ---------- main layout ----------

impl eframe::App for App {
    fn ui(&mut self, ui: &mut egui::Ui, _frame: &mut eframe::Frame) {
        let ctx = ui.ctx().clone();
        let sessions = self.hub.sessions();
        if self.current().is_none() {
            self.selected = sessions.first().map(|s| s.id);
        }
        let status = self.hub.mcp_status.lock().unwrap().clone();
        let listening = status.starts_with("http");
        let port = status.rsplit(':').next().and_then(|x| x.strip_suffix("/mcp")).unwrap_or("?").to_string();
        let activity: Vec<(Source, u32, String, String, Option<String>)> = self
            .hub
            .activity
            .lock()
            .unwrap()
            .iter()
            .map(|e| (e.source, e.session, e.text.clone(), e.time.clone(), e.status.clone()))
            .collect();

        // --- connect bar ---
        egui::Panel::top("connect")
            .frame(Frame::new().fill(BG).inner_margin(Margin::symmetric(16, 8)))
            .show(ui, |ui| {
                ui.horizontal(|ui| {
                    ui.add(egui::Image::new(&self.logo).fit_to_exact_size(Vec2::splat(30.0)));
                    let input_w = (ui.available_width() - 262.0).max(220.0);
                    let mut enter = false;
                    Frame::new()
                        .fill(LOWEST)
                        .stroke(Stroke::new(1.0, OUTLINE_VAR))
                        .corner_radius(CornerRadius::same(8))
                        .inner_margin(Margin::symmetric(12, 6))
                        .show(ui, |ui| {
                            ui.horizontal(|ui| {
                                ui.label(mono("ssh").color(PRIMARY));
                                let r = ui.add(
                                    egui::TextEdit::singleline(&mut self.ssh_input)
                                        .frame(Frame::NONE)
                                        .font(egui::TextStyle::Monospace)
                                        .hint_text("user@host (extra ssh args allowed, e.g. -p 2222)")
                                        .desired_width(input_w),
                                );
                                enter = r.lost_focus() && ui.input(|i| i.key_pressed(Key::Enter));
                            });
                        });
                    if (primary_btn(ui, "Connect", false).clicked() || enter) && !self.ssh_input.trim().is_empty() {
                        match self.hub.spawn(Some(self.ssh_input.trim()), false) {
                            Ok(s) => {
                                self.selected = Some(s.id);
                                self.ssh_input.clear();
                                self.error.clear();
                            }
                            Err(e) => self.error = e.to_string(),
                        }
                    }
                    if secondary_btn(ui, "Local shell", false).clicked() {
                        match self.hub.spawn(None, false) {
                            Ok(s) => self.selected = Some(s.id),
                            Err(e) => self.error = e.to_string(),
                        }
                    }
                });
                if !self.error.is_empty() {
                    ui.label(small(self.error.clone(), ERROR));
                }
            });

        // --- right sidebar: AI / MCP ---
        egui::Panel::right("side")
            .exact_size(340.0)
            .frame(Frame::new().fill(LOW).inner_margin(Margin::same(16)))
            .show(ui, |ui| {
                ui.horizontal(|ui| {
                    ui.label(RichText::new("AI / MCP").strong().size(18.0));
                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                        if listening {
                            pill(ui, SUCCESS, &format!("Listening :{port}"), SUCCESS);
                        } else {
                            pill(ui, ERROR, "Not listening", ERROR);
                        }
                    });
                });
                ui.add_space(4.0);

                if connect_button(ui, "Connect AI agent").clicked() {
                    self.show_connect = true;
                }
                let mut req = self.hub.require_approval.load(Ordering::SeqCst);
                if ui.checkbox(&mut req, "Require my approval for AI actions").changed() {
                    self.hub.require_approval.store(req, Ordering::SeqCst);
                }

                // pending approvals
                let pending: Vec<(u32, Option<u32>, String)> =
                    self.hub.pending.lock().unwrap().iter().map(|p| (p.id, p.session, p.what.clone())).collect();
                for (id, sess, what) in pending {
                    let mut decision = None;
                    card(ui, TERTIARY, |ui| {
                        ui.horizontal(|ui| {
                            ui.label(small("Pending approval", TERTIARY));
                            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                                let who = sess.map(|s| format!("[AI #{s}]")).unwrap_or_else(|| "[AI]".into());
                                ui.label(mono(who).color(PRIMARY));
                            });
                        });
                        Frame::new()
                            .fill(LOWEST)
                            .corner_radius(CornerRadius::same(6))
                            .inner_margin(Margin::same(8))
                            .show(ui, |ui| {
                                ui.set_width(ui.available_width());
                                ui.label(mono(what));
                            });
                        ui.columns(2, |c| {
                            if primary_btn(&mut c[0], "Approve", true).clicked() {
                                decision = Some(true);
                            }
                            if secondary_btn(&mut c[1], "Deny", true).clicked() {
                                decision = Some(false);
                            }
                        });
                    });
                    if let Some(d) = decision {
                        self.hub.resolve(id, d);
                    }
                }

                ui.add_space(4.0);
                ui.horizontal(|ui| {
                    ui.label(RichText::new("AI activity").strong().size(14.0));
                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                        ui.label(small(format!("{} events", activity.len()), ON_VAR));
                    });
                });
                egui::ScrollArea::vertical().auto_shrink([false, false]).stick_to_bottom(true).show(ui, |ui| {
                    for (src, sess, text, time, st) in &activity {
                        card(ui, OUTLINE_VAR, |ui| {
                            ui.horizontal(|ui| {
                                let tag = match src {
                                    Source::Ai => format!("[AI #{sess}]"),
                                    Source::System => format!("[sys #{sess}]"),
                                };
                                ui.label(mono(tag).color(PRIMARY));
                                ui.with_layout(Layout::right_to_left(Align::Center), |ui| match st {
                                    Some(s) if s == "exit 0" => ui.label(small(s.clone(), SUCCESS)),
                                    Some(s) => ui.label(small(s.clone(), TERTIARY)),
                                    None => ui.label(small(time.clone(), ON_VAR)),
                                });
                            });
                            ui.label(mono(text.clone()).color(ON_VAR));
                        });
                    }
                });
            });

        // --- session tabs (left column) ---
        egui::Panel::top("tabs")
            .frame(Frame::new().fill(LOW).inner_margin(Margin::symmetric(12, 6)))
            .show(ui, |ui| {
                ui.horizontal(|ui| {
                    let mut close = None;
                    for s in &sessions {
                        let alive = s.alive.load(Ordering::SeqCst);
                        let selected = self.selected == Some(s.id);
                        let (fill, stroke, text_col) = if selected {
                            (HIGH, OUTLINE_VAR, ON)
                        } else {
                            (Color32::TRANSPARENT, Color32::TRANSPARENT, ON_VAR)
                        };
                        let tab = Frame::new()
                            .fill(fill)
                            .stroke(Stroke::new(1.0, stroke))
                            .corner_radius(CornerRadius::same(6))
                            .inner_margin(Margin::symmetric(10, 4))
                            .show(ui, |ui| {
                                ui.horizontal(|ui| {
                                    dot(ui, if alive { SUCCESS } else { OUTLINE });
                                    let lbl = ui
                                        .add(
                                            egui::Label::new(mono(format!("{} {}", s.id, shorten(&s.name, 26))).color(text_col))
                                                .sense(Sense::click()),
                                        )
                                        .on_hover_text(&s.name);
                                    if s.shared.load(Ordering::SeqCst) {
                                        ui.label(small("AI", PRIMARY));
                                    }
                                    if lbl.clicked() {
                                        self.selected = Some(s.id);
                                    }
                                    if ui.add(egui::Label::new(small("✕", OUTLINE)).sense(Sense::click())).clicked() {
                                        close = Some(s.id);
                                    }
                                });
                            });
                        if selected {
                            let r = tab.response.rect;
                            ui.painter().rect_filled(
                                Rect::from_min_max(Pos2::new(r.left() + 8.0, r.bottom() - 2.0), Pos2::new(r.right() - 8.0, r.bottom())),
                                1.0,
                                ACCENT,
                            );
                        }
                        if tab.response.interact(Sense::click()).clicked() && close != Some(s.id) {
                            self.selected = Some(s.id);
                        }
                    }
                    if let Some(id) = close {
                        self.hub.remove(id);
                    }
                    if let Some(cur) = self.current() {
                        let shared = cur.shared.load(Ordering::SeqCst);
                        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                            if shared {
                                if secondary_btn(ui, "Stop sharing", false).clicked() {
                                    cur.shared.store(false, Ordering::SeqCst);
                                    self.hub.log(Source::System, cur.id, "stopped sharing with AI");
                                }
                                pill(ui, PRIMARY, &format!("Shared with AI #{}", cur.id), PRIMARY);
                            } else if primary_btn(ui, "Share with AI", false).clicked() {
                                cur.shared.store(true, Ordering::SeqCst);
                                self.hub.log(Source::System, cur.id, "shared with AI (agents can now see and control it)");
                            }
                        });
                    }
                });
            });

        // --- status footer ---
        let cur = self.current();
        egui::Panel::bottom("footer")
            .frame(Frame::new().fill(LOW).inner_margin(Margin::symmetric(16, 4)))
            .show(ui, |ui| {
                ui.horizontal(|ui| {
                    if let Some(s) = &cur {
                        ui.label(mono(s.name.clone()).color(ON_VAR));
                        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                            let (r, c) = s.parser.lock().unwrap().screen().size();
                            ui.label(mono(format!("{}×{}", c.get(), r.get())).color(ON_VAR));
                            ui.label(mono("UTF-8").color(ON_VAR));
                        });
                    } else {
                        ui.label(mono("no session").color(OUTLINE));
                    }
                });
            });

        // --- terminal ---
        egui::CentralPanel::default()
            .frame(Frame::new().fill(LOWEST).inner_margin(Margin::same(8)))
            .show(ui, |ui| {
                let Some(s) = cur else {
                    ui.centered_and_justified(|ui| {
                        ui.label(small("Open a session: type user@host above, or start a local shell.", ON_VAR));
                    });
                    return;
                };
                self.terminal(ui, &ctx, &s);
            });

        // --- "Connect AI agent" dialog ---
        if self.show_connect {
            let mut open = true;
            let tok_masked = format!("{}…", &self.token[..self.token.len().min(6)]);
            let scoped_session = if self.conn_scope == 1 { self.current() } else { None };
            if let Some(sc) = &scoped_session {
                sc.shared.store(true, Ordering::SeqCst); // binding an agent to a session shares it
            }
            let url = match &scoped_session {
                Some(sc) => format!("{status}/session/{}", sc.id),
                None => status.clone(),
            };
            let name = match &scoped_session {
                Some(sc) => format!("termshare-session-{}", sc.id),
                None => "termshare".to_string(),
            };
            let token = self.token.clone();
            let json = |t: &str| {
                format!(
                    "{{\n  \"mcpServers\": {{\n    \"{name}\": {{\n      \"type\": \"http\",\n      \"url\": \"{url}\",\n      \"headers\": {{ \"Authorization\": \"Bearer {t}\" }}\n    }}\n  }}\n}}"
                )
            };
            let cli = |t: &str| format!("claude mcp add --transport http {name} {url} --header \"Authorization: Bearer {t}\"");
            egui::Window::new("Connect an AI agent")
                .open(&mut open)
                .collapsible(false)
                .resizable(false)
                .anchor(egui::Align2::CENTER_CENTER, [0.0, 0.0])
                .fixed_size([500.0, 0.0])
                .frame(
                    Frame::new()
                        .fill(CONT)
                        .stroke(Stroke::new(1.0, OUTLINE_VAR))
                        .corner_radius(CornerRadius::same(12))
                        .inner_margin(Margin::same(16)),
                )
                .show(&ctx, |ui| {
                    ui.label(small(
                        "Any MCP-compatible agent can share your terminals. Add termshare as an HTTP MCP server with the details below.",
                        ON_VAR,
                    ));
                    ui.add_space(6.0);
                    ui.horizontal(|ui| {
                        ui.label(small("Scope", ON_VAR));
                        ui.selectable_value(&mut self.conn_scope, 0, "All shared sessions");
                        let cur_label = match self.current() {
                            Some(c) => format!("Only session {}", c.id),
                            None => "Only current session".to_string(),
                        };
                        ui.add_enabled_ui(self.current().is_some(), |ui| {
                            ui.selectable_value(&mut self.conn_scope, 1, cur_label);
                        });
                    });
                    if scoped_session.is_some() {
                        ui.label(small(
                            "This endpoint controls only that session, so an agent can join mid-way without knowing ids. The session is shared with AI while this scope is selected.",
                            TERTIARY,
                        ));
                    } else {
                        ui.label(small("Agents see only the sessions you have shared (use Share with AI on a tab).", ON_VAR));
                    }
                    ui.add_space(4.0);
                    snippet(ui, "url", "Endpoint", &url, &url, &mut self.copied);
                    ui.add_space(4.0);
                    snippet(
                        ui,
                        "hdr",
                        "Authorization header (token is private to this PC)",
                        &format!("Authorization: Bearer {tok_masked}"),
                        &format!("Authorization: Bearer {token}"),
                        &mut self.copied,
                    );
                    ui.add_space(8.0);
                    ui.horizontal(|ui| {
                        ui.label(small("Config format", ON_VAR));
                        ui.selectable_value(&mut self.conn_fmt, 0, "JSON config");
                        ui.selectable_value(&mut self.conn_fmt, 1, "Command line");
                    });
                    if self.conn_fmt == 0 {
                        snippet(ui, "json", "MCP servers JSON (field names vary slightly by client)", &json(&tok_masked), &json(&token), &mut self.copied);
                    } else {
                        snippet(ui, "cli", "CLI example (Claude Code syntax; other clients differ)", &cli(&tok_masked), &cli(&token), &mut self.copied);
                    }
                    ui.add_space(8.0);
                    ui.label(small(
                        "Chat already open, or a tool without MCP support? Paste a ready-made briefing into it. It contains your token, so paste it only into an AI you trust.",
                        ON_VAR,
                    ));
                    let just = self.copied.is_some_and(|(k, t)| k == "brief" && t.elapsed() < Duration::from_millis(1800));
                    if primary_btn(ui, if just { "Copied instructions" } else { "Copy instructions for any AI" }, true).clicked() {
                        ui.ctx().copy_text(agent_instructions(&url, &token, scoped_session.as_ref().map(|s| s.id)));
                        self.copied = Some(("brief", Instant::now()));
                        ui.ctx().request_repaint_after(Duration::from_millis(1900));
                    }
                    ui.add_space(8.0);
                    let mut req = self.hub.require_approval.load(Ordering::SeqCst);
                    if ui.checkbox(&mut req, "Require my approval for AI actions").changed() {
                        self.hub.require_approval.store(req, Ordering::SeqCst);
                    }
                    ui.add_space(4.0);
                    if secondary_btn(ui, "Close", true).clicked() {
                        self.show_connect = false;
                    }
                });
            if !open {
                self.show_connect = false;
            }
        }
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

#[cfg(test)]
mod tests {
    use super::agent_instructions;

    #[test]
    fn briefing_fills_placeholders_and_has_valid_json_example() {
        let t = agent_instructions("http://127.0.0.1:47821/mcp", "TOKEN123", None);
        assert!(t.contains("http://127.0.0.1:47821/mcp") && t.contains("TOKEN123"));
        assert!(!t.contains('@'), "unreplaced placeholder: {t}");
        let body = t.split("-d '").nth(1).unwrap().split('\'').next().unwrap();
        let v: serde_json::Value = serde_json::from_str(body).expect("example body must be valid JSON");
        assert_eq!(v["params"]["name"], "read_screen");
    }

    #[test]
    fn bound_briefing_mentions_the_session() {
        let t = agent_instructions("http://127.0.0.1:47821/mcp/session/7", "T", Some(7));
        assert!(t.contains("bound to terminal session 7"));
        assert!(t.contains("\"session\":7"));
    }
}
