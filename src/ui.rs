//! Native GUI: title bar, connect bar, session tabs, terminal view (rendered
//! from the vt100 screen), status footer, and the AI / MCP inspector sidebar.
//! Colours follow the dark Material-style tokens of the design mock.

use crate::hub::{Decision, Hub, Session, Source};
use crate::safety::Class;
use crate::themes::{self, TermTheme};
use eframe::egui::{
    self, Align, Color32, CornerRadius, FontId, Frame, Key, Layout, Margin, Pos2, Rect, RichText, Sense, Stroke, Vec2,
};
use std::sync::Arc;
use std::sync::atomic::Ordering;
use std::time::{Duration, Instant};

// ---- design tokens: NexusSSH look (slate light / zinc dark), switchable at runtime ----
#[derive(Clone, Copy)]
pub struct Pal {
    pub dark: bool,
    bg: Color32,
    lowest: Color32,
    low: Color32,
    cont: Color32,
    high: Color32,
    highest: Color32,
    on: Color32,
    on_var: Color32,
    outline: Color32,
    outline_var: Color32,
    primary: Color32,
    on_primary: Color32,
    accent: Color32,
    success: Color32,
    tertiary: Color32,
    error: Color32,
}

const fn c(hex: u32) -> Color32 {
    Color32::from_rgb((hex >> 16) as u8, (hex >> 8) as u8, hex as u8)
}

const LIGHT: Pal = Pal {
    dark: false,
    bg: c(0xF8FAFC),
    lowest: c(0xFFFFFF),
    low: c(0xFFFFFF),
    cont: c(0xFFFFFF),
    high: c(0xF1F5F9),
    highest: c(0xE2E8F0),
    on: c(0x334155),
    on_var: c(0x64748B),
    outline: c(0x94A3B8),
    outline_var: c(0xCBD5E1),
    primary: c(0x2563EB),
    on_primary: c(0xFFFFFF),
    accent: c(0x2563EB),
    success: c(0x16A34A),
    tertiary: c(0xD97706),
    error: c(0xDC2626),
};

const DARK: Pal = Pal {
    dark: true,
    bg: c(0x1C1C1F),
    lowest: c(0x09090B),
    low: c(0x18181B),
    cont: c(0x18181B),
    high: c(0x27272A),
    highest: c(0x3F3F46),
    on: c(0xE4E4E7),
    on_var: c(0xA1A1AA),
    outline: c(0x71717A),
    outline_var: c(0x3F3F46),
    primary: c(0x60A5FA),
    on_primary: c(0x18181B),
    accent: c(0x60A5FA),
    success: c(0x4ADE80),
    tertiary: c(0xFBBF24),
    error: c(0xF87171),
};

thread_local! {
    static PAL: std::cell::Cell<Pal> = const { std::cell::Cell::new(DARK) };
}

fn pal() -> Pal {
    PAL.with(|p| p.get())
}

fn set_pal(dark: bool) {
    PAL.with(|p| p.set(if dark { DARK } else { LIGHT }));
}

/// Translucent tint of a colour (selected rows, soft badges).
fn soft(col: Color32) -> Color32 {
    Color32::from_rgba_unmultiplied(col.r(), col.g(), col.b(), 40)
}

fn rgb3(t: (u8, u8, u8)) -> Color32 {
    Color32::from_rgb(t.0, t.1, t.2)
}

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
    /// Session shown in the second split pane (if any).
    other: Option<u32>,
    /// Which pane holds focus: false = first (left/top), true = second.
    active_second: bool,
    split_vertical: bool,
    renaming: Option<(u32, String)>,
    show_settings: bool,
    replay: Option<Replay>,
    recordings: Vec<std::path::PathBuf>,
    crashed: bool,
    notice: Option<(String, Instant)>,
    _tray: Option<crate::tray::Tray>,
    term: &'static TermTheme,
    side_tab: usize,
    search: String,
    show_new: bool,
    settings_tab: usize,
    show_right: bool,
}

/// asciicast v2 playback into a private vt100 screen.
struct Replay {
    name: String,
    events: Vec<(f64, String)>,
    parser: vt100::Parser,
    size: (u16, u16),
    applied: usize,
    t: f64,
    total: f64,
    playing: bool,
    speed: f64,
    last: Instant,
}

impl Replay {
    fn load(path: &std::path::Path) -> Option<Replay> {
        let text = std::fs::read_to_string(path).ok()?;
        let mut lines = text.lines();
        let head: serde_json::Value = serde_json::from_str(lines.next()?).ok()?;
        let cols = head["width"].as_u64().unwrap_or(120).clamp(2, 400) as u16;
        let rows = head["height"].as_u64().unwrap_or(32).clamp(2, 200) as u16;
        let mut events = vec![];
        for l in lines {
            let Ok(v) = serde_json::from_str::<serde_json::Value>(l) else { continue };
            if v[1] == "o" {
                if let (Some(t), Some(d)) = (v[0].as_f64(), v[2].as_str()) {
                    events.push((t, d.to_string()));
                }
            }
        }
        let total = events.last().map(|e| e.0).unwrap_or(0.0);
        let nzu = |v: u16| std::num::NonZeroU16::new(v).unwrap();
        Some(Replay {
            name: path.file_name()?.to_string_lossy().to_string(),
            events,
            parser: vt100::Parser::new(nzu(rows), nzu(cols), 1000),
            size: (cols, rows),
            applied: 0,
            t: 0.0,
            total,
            playing: true,
            speed: 1.0,
            last: Instant::now(),
        })
    }

    fn seek(&mut self, t: f64) {
        let nzu = |v: u16| std::num::NonZeroU16::new(v).unwrap();
        if t < self.t {
            self.parser = vt100::Parser::new(nzu(self.size.1), nzu(self.size.0), 1000);
            self.applied = 0;
        }
        self.t = t.clamp(0.0, self.total);
        while self.applied < self.events.len() && self.events[self.applied].0 <= self.t {
            self.parser.process(self.events[self.applied].1.as_bytes());
            self.applied += 1;
        }
    }

    fn tick(&mut self) {
        let dt = self.last.elapsed().as_secs_f64();
        self.last = Instant::now();
        if self.playing {
            let t = self.t + dt * self.speed;
            self.seek(t);
            if self.t >= self.total {
                self.playing = false;
            }
        }
    }
}

impl App {
    pub fn new(cc: &eframe::CreationContext<'_>, hub: Arc<Hub>, token: String, crashed: bool) -> Self {
        *hub.repaint.lock().unwrap() = Some(cc.egui_ctx.clone());
        set_pal(hub.settings.lock().unwrap().ui_theme != "light");
        install_fonts(&cc.egui_ctx);
        apply_style(&cc.egui_ctx);
        let icon = eframe::icon_data::from_png_bytes(include_bytes!("../assets/icon.png")).expect("valid icon");
        let logo = cc.egui_ctx.load_texture(
            "logo",
            egui::ColorImage::from_rgba_unmultiplied([icon.width as usize, icon.height as usize], &icon.rgba),
            egui::TextureOptions::LINEAR,
        );
        let font_size = hub.settings.lock().unwrap().font_size;
        let restore = hub.settings.lock().unwrap().restore_sessions && std::env::var("TERMSHARE_NO_RESTORE").is_err();
        if restore {
            hub.restore();
        }
        let tray = crate::tray::create(&cc.egui_ctx, &hub);
        let (dark, term_name) = {
            let st = hub.settings.lock().unwrap();
            (st.ui_theme != "light", st.terminal_theme.clone())
        };
        set_pal(dark);
        let selected = hub.sessions().first().map(|s| s.id);
        Self {
            sel: None,
            other: None,
            active_second: false,
            split_vertical: true,
            renaming: None,
            show_settings: false,
            replay: None,
            recordings: vec![],
            crashed,
            notice: None,
            _tray: tray,
            term: themes::by_name(&term_name),
            side_tab: 0,
            search: String::new(),
            show_new: false,
            settings_tab: 0,
            show_right: true,
            hub,
            token,
            selected,
            ssh_input: String::new(),
            error: String::new(),
            font: FontId::monospace(font_size),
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

    /// Show session `id` in the focused pane (or focus the pane that already has it).
    fn select(&mut self, id: u32) {
        if self.other == Some(id) {
            self.other = self.selected;
            self.active_second = !self.active_second;
        }
        self.selected = Some(id);
        self.sel = None;
    }

    fn set_ui_theme(&mut self, ctx: &egui::Context, dark: bool) {
        set_pal(dark);
        apply_style(ctx);
        self.hub.update_settings(|s| s.ui_theme = if dark { "dark".into() } else { "light".into() });
    }

    fn new_session_window(&mut self, ctx: &egui::Context) {
        if !self.show_new {
            return;
        }
        let mut open = true;
        let mut go: Option<Option<String>> = None;
        egui::Window::new("New session")
            .open(&mut open)
            .collapsible(false)
            .resizable(false)
            .anchor(egui::Align2::CENTER_CENTER, [0.0, 0.0])
            .fixed_size([440.0, 0.0])
            .frame(window_frame())
            .show(ctx, |ui| {
                ui.label(small("SSH connection (extra ssh arguments allowed, e.g. -p 2222)", pal().on_var));
                let mut enter = false;
                Frame::new()
                    .fill(pal().lowest)
                    .stroke(Stroke::new(1.0, pal().outline_var))
                    .corner_radius(CornerRadius::same(8))
                    .inner_margin(Margin::symmetric(12, 8))
                    .show(ui, |ui| {
                        ui.horizontal(|ui| {
                            ui.label(mono("ssh").color(pal().primary));
                            let r = ui.add(
                                egui::TextEdit::singleline(&mut self.ssh_input)
                                    .frame(Frame::NONE)
                                    .font(egui::TextStyle::Monospace)
                                    .hint_text("user@host")
                                    .desired_width(ui.available_width()),
                            );
                            r.request_focus();
                            enter = r.lost_focus() && ui.input(|i| i.key_pressed(Key::Enter));
                        });
                    });
                ui.add_space(8.0);
                ui.horizontal(|ui| {
                    if (primary_btn(ui, "Connect", false).clicked() || enter) && !self.ssh_input.trim().is_empty() {
                        go = Some(Some(self.ssh_input.trim().to_string()));
                    }
                    if secondary_btn(ui, "Save as host", false).clicked() && !self.ssh_input.trim().is_empty() {
                        let args = self.ssh_input.trim().to_string();
                        let name = args.split_whitespace().find(|w| !w.starts_with('-')).unwrap_or(&args).to_string();
                        self.hub.update_settings(|st| {
                            if !st.hosts.iter().any(|h| h.args == args) {
                                st.hosts.push(crate::settings::SavedHost { name, args });
                            }
                        });
                        self.toast("Host saved");
                    }
                    if secondary_btn(ui, "Local shell", false).clicked() {
                        go = Some(None);
                    }
                });
                if !self.error.is_empty() {
                    ui.label(small(self.error.clone(), pal().error));
                }
            });
        if let Some(target) = go {
            match self.hub.spawn(target.as_deref(), false) {
                Ok(s) => {
                    self.select(s.id);
                    self.ssh_input.clear();
                    self.error.clear();
                    open = false;
                }
                Err(e) => self.error = e.to_string(),
            }
        }
        if !open {
            self.show_new = false;
        }
    }

    fn toast(&mut self, text: impl Into<String>) {
        self.notice = Some((text.into(), Instant::now()));
    }

    fn export_activity(&mut self) {
        let dir = std::env::var("USERPROFILE")
            .map(|h| std::path::PathBuf::from(h).join("Documents"))
            .ok()
            .filter(|d| d.is_dir())
            .unwrap_or_else(crate::settings::data_dir);
        let path = dir.join(format!("termshare-activity-{}.jsonl", chrono::Local::now().format("%Y%m%d-%H%M%S")));
        match std::fs::copy(crate::hub::audit_path(), &path) {
            Ok(_) => {
                reveal(&path);
                self.toast(format!("Exported to {}", path.display()));
            }
            Err(e) => self.toast(format!("Nothing to export yet ({e})")),
        }
    }
}

/// Select a file in Explorer (Windows) or open its folder elsewhere.
fn reveal(path: &std::path::Path) {
    #[cfg(windows)]
    {
        let _ = std::process::Command::new("explorer").arg(format!("/select,{}", path.display())).spawn();
    }
    #[cfg(not(windows))]
    {
        let dir = path.parent().unwrap_or(path);
        let _ = std::process::Command::new("xdg-open").arg(dir).spawn();
    }
}

fn open_folder(path: &std::path::Path) {
    let _ = std::fs::create_dir_all(path);
    #[cfg(windows)]
    {
        let _ = std::process::Command::new("explorer").arg(path).spawn();
    }
    #[cfg(not(windows))]
    {
        let _ = std::process::Command::new("xdg-open").arg(path).spawn();
    }
}

/// Draw the cells of a vt100 screen (shared by the live terminal and the replay viewer).
fn paint_cells(
    painter: &egui::Painter,
    origin: Pos2,
    screen: &vt100::Screen,
    font: &FontId,
    cw: f32,
    ch: f32,
    range: Option<((u16, u16), (u16, u16))>,
    theme: &TermTheme,
) {
    let (srows, scols) = screen.size();
    let (srows, scols) = (srows.get(), scols.get());
    let in_sel = |r: u16, c: u16| range.is_some_and(|(a, b)| (r, c) >= a && (r, c) <= b);
    for r in 0..srows {
        for c in 0..scols {
            let Some(cell) = screen.cell(r, c) else { continue };
            if cell.is_wide_continuation() {
                continue;
            }
            let (def_fg, def_bg) = (rgb3(theme.fg), rgb3(theme.bg));
            let (mut fg, mut bg) = (xterm_color(cell.fgcolor(), def_fg, theme), xterm_color(cell.bgcolor(), def_bg, theme));
            if cell.inverse() {
                std::mem::swap(&mut fg, &mut bg);
            }
            if in_sel(r, c) {
                bg = rgb3(theme.selection);
                fg = Color32::WHITE;
            }
            let w = if cell.is_wide() { 2.0 } else { 1.0 };
            let pos = Pos2::new(origin.x + c as f32 * cw, origin.y + r as f32 * ch);
            if bg != def_bg {
                painter.rect_filled(Rect::from_min_size(pos, Vec2::new(cw * w, ch)), 0.0, bg);
            }
            let txt = cell.contents();
            if !txt.is_empty() && txt != " " {
                painter.text(pos, egui::Align2::LEFT_TOP, txt, font.clone(), fg);
            }
            if cell.underline() {
                let y = pos.y + ch - 1.0;
                painter.line_segment([Pos2::new(pos.x, y), Pos2::new(pos.x + cw * w, y)], (1.0, fg));
            }
        }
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
        // symbols (✕ ⚙ ☾ ⏸ …) that Segoe UI lacks
        if let Ok(bytes) = std::fs::read("C:\\Windows\\Fonts\\seguisym.ttf") {
            fonts.font_data.insert("ui-sym".to_string(), Arc::new(egui::FontData::from_owned(bytes)));
            for fam in [egui::FontFamily::Proportional, egui::FontFamily::Monospace] {
                if let Some(list) = fonts.families.get_mut(&fam) {
                    list.push("ui-sym".to_string());
                }
            }
        }
        ctx.set_fonts(fonts);
    }
    #[cfg(not(windows))]
    let _ = ctx;
}

fn apply_style(ctx: &egui::Context) {
    let dark = pal().dark;
    let theme = if dark { egui::Theme::Dark } else { egui::Theme::Light };
    ctx.set_theme(if dark { egui::ThemePreference::Dark } else { egui::ThemePreference::Light });
    ctx.send_viewport_cmd(egui::ViewportCommand::SetTheme(if dark { egui::SystemTheme::Dark } else { egui::SystemTheme::Light }));
    let mut v = if dark { egui::Visuals::dark() } else { egui::Visuals::light() };
    v.panel_fill = pal().bg;
    v.window_fill = pal().cont;
    v.extreme_bg_color = pal().lowest;
    v.faint_bg_color = pal().low;
    v.override_text_color = Some(pal().on);
    v.selection.bg_fill = pal().accent.linear_multiply(0.45);
    v.selection.stroke = Stroke::new(1.0, pal().primary);
    v.hyperlink_color = pal().primary;
    let r = CornerRadius::same(6);
    v.widgets.noninteractive.bg_stroke = Stroke::new(1.0, pal().outline_var);
    v.widgets.noninteractive.corner_radius = r;
    for (w, fill) in [
        (&mut v.widgets.inactive, pal().high),
        (&mut v.widgets.hovered, pal().highest),
        (&mut v.widgets.active, pal().highest),
        (&mut v.widgets.open, pal().high),
    ] {
        w.bg_fill = fill;
        w.weak_bg_fill = fill;
        w.corner_radius = r;
        w.bg_stroke = Stroke::new(1.0, pal().outline_var);
        w.fg_stroke = Stroke::new(1.0, pal().on);
    }
    v.widgets.hovered.bg_stroke = Stroke::new(1.0, pal().accent);
    v.widgets.active.bg_stroke = Stroke::new(1.0, pal().accent);
    ctx.set_visuals_of(theme, v);
    ctx.style_mut_of(theme, |s| {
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
        .fill(pal().high)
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

fn badge(ui: &mut egui::Ui, text: &str) {
    Frame::new()
        .fill(soft(pal().primary))
        .stroke(Stroke::new(1.0, pal().primary.linear_multiply(0.5)))
        .corner_radius(CornerRadius::same(255))
        .inner_margin(Margin::symmetric(7, 1))
        .show(ui, |ui| {
            ui.label(RichText::new(text).size(10.0).color(pal().primary));
        });
}

fn section_label(ui: &mut egui::Ui, text: &str, right: &str) {
    ui.add_space(6.0);
    ui.horizontal(|ui| {
        ui.label(RichText::new(text.to_uppercase()).size(10.5).color(pal().on_var));
        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
            ui.label(RichText::new(right).size(10.5).color(pal().on_var));
        });
    });
}

fn nav_row(ui: &mut egui::Ui, icon: &str, text: &str) -> egui::Response {
    let (rect, resp) = ui.allocate_exact_size(Vec2::new(ui.available_width(), 34.0), Sense::click());
    if resp.hovered() {
        ui.painter().rect_filled(rect, 8.0, pal().high);
    }
    ui.painter().text(Pos2::new(rect.left() + 12.0, rect.center().y), egui::Align2::LEFT_CENTER, icon, FontId::proportional(15.0), pal().on_var);
    ui.painter().text(Pos2::new(rect.left() + 38.0, rect.center().y), egui::Align2::LEFT_CENTER, text, FontId::proportional(13.5), pal().on);
    resp.on_hover_cursor(egui::CursorIcon::PointingHand)
}

/// Two-line list row (status dot, title, subtitle, optional code tag).
fn list_row(ui: &mut egui::Ui, selected: bool, dot_col: Color32, title: &str, sub: &str, tag: Option<&str>) -> egui::Response {
    let (rect, resp) = ui.allocate_exact_size(Vec2::new(ui.available_width(), 46.0), Sense::click());
    let p = ui.painter();
    if selected {
        p.rect_filled(rect, 8.0, soft(pal().primary));
        p.rect_stroke(rect, 8.0, Stroke::new(1.0, pal().primary.linear_multiply(0.45)), egui::StrokeKind::Inside);
    } else if resp.hovered() {
        p.rect_filled(rect, 8.0, pal().high);
    }
    p.circle_filled(Pos2::new(rect.left() + 14.0, rect.center().y), 4.0, dot_col);
    let mut right = rect.right() - 10.0;
    if let Some(t) = tag {
        let g = p.layout_no_wrap(t.to_string(), FontId::monospace(10.5), pal().primary);
        let tr = Rect::from_min_size(Pos2::new(right - g.size().x - 12.0, rect.center().y - 10.0), Vec2::new(g.size().x + 12.0, 20.0));
        p.rect_filled(tr, 6.0, soft(pal().primary));
        p.rect_stroke(tr, 6.0, Stroke::new(1.0, pal().primary.linear_multiply(0.5)), egui::StrokeKind::Inside);
        p.galley(Pos2::new(tr.left() + 6.0, tr.center().y - g.size().y / 2.0), g, pal().primary);
        right = tr.left() - 6.0;
    }
    let clip = Rect::from_min_max(Pos2::new(rect.left() + 28.0, rect.top()), Pos2::new(right, rect.bottom()));
    let cp = p.with_clip_rect(clip);
    cp.text(Pos2::new(rect.left() + 28.0, rect.top() + 8.0), egui::Align2::LEFT_TOP, title, FontId::proportional(13.5), pal().on);
    cp.text(Pos2::new(rect.left() + 28.0, rect.top() + 26.0), egui::Align2::LEFT_TOP, sub, FontId::proportional(11.0), pal().on_var);
    resp.on_hover_cursor(egui::CursorIcon::PointingHand)
}

fn card<R>(ui: &mut egui::Ui, stroke: Color32, add: impl FnOnce(&mut egui::Ui) -> R) {
    Frame::new()
        .fill(pal().cont)
        .stroke(Stroke::new(1.0, stroke))
        .corner_radius(CornerRadius::same(12))
        .inner_margin(Margin::same(12))
        .show(ui, |ui| {
            ui.set_width(ui.available_width());
            add(ui)
        });
}

fn primary_btn(ui: &mut egui::Ui, text: &str, full: bool) -> egui::Response {
    let b = egui::Button::new(RichText::new(text).color(pal().on_primary).strong())
        .fill(pal().primary)
        .stroke(Stroke::NONE)
        .corner_radius(CornerRadius::same(6));
    if full {
        ui.add_sized([ui.available_width(), 28.0], b)
    } else {
        ui.add(b)
    }
}

fn secondary_btn(ui: &mut egui::Ui, text: &str, full: bool) -> egui::Response {
    let b = egui::Button::new(RichText::new(text).color(pal().on))
        .fill(pal().high)
        .stroke(Stroke::new(1.0, pal().outline_var))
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
    ui.label(small(title, pal().on_var));
    Frame::new()
        .fill(pal().lowest)
        .stroke(Stroke::new(1.0, pal().outline_var))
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
    let fill = if resp.hovered() { pal().primary.linear_multiply(0.88) } else { pal().primary };
    let p = ui.painter();
    p.rect_filled(rect, CornerRadius::same(8), fill);
    let c = Pos2::new(rect.left() + 24.0, rect.center().y);
    let k = 1.45;
    let st = Stroke::new(1.8, pal().on_primary);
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
        pal().on_primary,
    );
    resp.on_hover_cursor(egui::CursorIcon::PointingHand)
}

fn xterm_color(c: vt100::Color, default: Color32, theme: &TermTheme) -> Color32 {
    match c {
        vt100::Color::Default => default,
        vt100::Color::Rgb(r, g, b) => Color32::from_rgb(r, g, b),
        vt100::Color::Idx(i) => {
            let i = i as usize;
            if i < 16 {
                rgb3(theme.ansi[i])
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

        // window state: focus tracking (for toasts), tray hide-on-close, "show" requests
        self.hub.window_focused.store(ctx.input(|i| i.focused), Ordering::SeqCst);
        if ctx.input(|i| i.viewport().close_requested())
            && self._tray.is_some()
            && self.hub.settings.lock().unwrap().close_to_tray
            && !self.hub.quit_requested.load(Ordering::SeqCst)
        {
            ctx.send_viewport_cmd(egui::ViewportCommand::CancelClose);
            ctx.send_viewport_cmd(egui::ViewportCommand::Visible(false));
        }
        if self.hub.show_requested.swap(false, Ordering::SeqCst) {
            crate::tray::show_window(&ctx, &self.hub);
        }
        if let Some(r) = &mut self.replay {
            r.tick();
            if r.playing {
                ctx.request_repaint_after(Duration::from_millis(33));
            }
        }

        let sessions = self.hub.sessions();
        if self.current().is_none() {
            self.selected = sessions.iter().find(|s| Some(s.id) != self.other).or(sessions.first()).map(|s| s.id);
        }
        if self.other.is_some_and(|o| self.hub.get(o).is_none() || Some(o) == self.selected) {
            self.other = None;
            self.active_second = false;
        }
        let status = self.hub.mcp_status.lock().unwrap().clone();
        let listening = status.starts_with("http");
        let port = status.rsplit(':').next().and_then(|x| x.strip_suffix("/mcp")).unwrap_or("?").to_string();
        let activity: Vec<(Source, String, u32, String, String, Option<String>)> = self
            .hub
            .activity
            .lock()
            .unwrap()
            .iter()
            .map(|e| (e.source, e.agent.clone(), e.session, e.text.clone(), e.time.clone(), e.status.clone()))
            .collect();
        let paused = self.hub.paused.load(Ordering::SeqCst);

        // --- banners: crash notice, transient toast ---
        if self.crashed {
            egui::Panel::top("crash")
                .frame(Frame::new().fill(Color32::from_rgb(0x4A, 0x1F, 0x1B)).inner_margin(Margin::symmetric(16, 6)))
                .show(ui, |ui| {
                    ui.horizontal(|ui| {
                        ui.label(small("termshare closed unexpectedly last time. A crash report was saved.", pal().error));
                        if ui.small_button("Show log").clicked() {
                            reveal(&crate::settings::crash_log_path());
                        }
                        if ui.small_button("Dismiss").clicked() {
                            self.crashed = false;
                        }
                    });
                });
        }
        if self.notice.as_ref().is_some_and(|(_, t)| t.elapsed() > Duration::from_secs(6)) {
            self.notice = None;
        }
        if let Some((msg, _)) = &self.notice {
            egui::Panel::bottom("toast")
                .frame(Frame::new().fill(pal().highest).inner_margin(Margin::symmetric(16, 6)))
                .show(ui, |ui| {
                    ui.label(small(msg.clone(), pal().on));
                });
            ctx.request_repaint_after(Duration::from_secs(1));
        }

        // --- left sidebar: sessions / hosts / recordings ---
        egui::Panel::left("nav")
            .exact_size(272.0)
            .frame(
                Frame::new()
                    .fill(pal().low)
                    .stroke(Stroke::new(1.0, pal().outline_var))
                    .inner_margin(Margin::symmetric(10, 12)),
            )
            .show(ui, |ui| {
                let mut open_host: Option<String> = None;
                let mut forget: Option<usize> = None;
                let mut pick: Option<u32> = None;
                let mut close_id: Option<u32> = None;
                ui.with_layout(Layout::bottom_up(Align::LEFT), |ui| {
                    if nav_row(ui, "⚙", "Settings").clicked() {
                        self.show_settings = true;
                        self.recordings = list_recordings();
                    }
                    ui.separator();
                    ui.with_layout(Layout::top_down(Align::LEFT), |ui| {
                        // brand
                        ui.horizontal(|ui| {
                            ui.add(egui::Image::new(&self.logo).fit_to_exact_size(Vec2::splat(24.0)));
                            ui.label(RichText::new("termshare").strong().size(16.0).color(pal().primary));
                            badge(ui, "MCP");
                            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                                let icon = if pal().dark { "☀" } else { "☾" };
                                if ui.add(egui::Button::new(RichText::new(icon).size(15.0)).frame(false)).on_hover_text("Switch light / dark").clicked() {
                                    let dark = !pal().dark;
                                    self.set_ui_theme(&ctx, dark);
                                }
                            });
                        });
                        ui.add_space(8.0);
                        // search + new session
                        ui.horizontal(|ui| {
                            let w = ui.available_width() - 44.0;
                            Frame::new()
                                .fill(pal().lowest)
                                .stroke(Stroke::new(1.0, pal().outline_var))
                                .corner_radius(CornerRadius::same(8))
                                .inner_margin(Margin::symmetric(10, 5))
                                .show(ui, |ui| {
                                    ui.horizontal(|ui| {
                                        ui.label(small("⌕", pal().on_var));
                                        ui.add(
                                            egui::TextEdit::singleline(&mut self.search)
                                                .frame(Frame::NONE)
                                                .hint_text("Search sessions & hosts")
                                                .desired_width(w - 40.0),
                                        );
                                    });
                                });
                            if ui
                                .add_sized([34.0, 34.0], egui::Button::new(RichText::new("+").size(18.0)).corner_radius(CornerRadius::same(8)))
                                .on_hover_text("New session")
                                .clicked()
                            {
                                self.show_new = true;
                            }
                        });
                        ui.add_space(6.0);
                        // segmented control
                        Frame::new().fill(pal().high).corner_radius(CornerRadius::same(8)).inner_margin(Margin::same(3)).show(ui, |ui| {
                            ui.columns(3, |cols| {
                                for (i, name) in ["Sessions", "Hosts", "Replays"].iter().enumerate() {
                                    let on = self.side_tab == i;
                                    let b = egui::Button::new(RichText::new(*name).size(12.0).color(if on { pal().on } else { pal().on_var }))
                                        .fill(if on { pal().cont } else { Color32::TRANSPARENT })
                                        .stroke(Stroke::NONE)
                                        .corner_radius(CornerRadius::same(6));
                                    if cols[i].add_sized([cols[i].available_width(), 24.0], b).clicked() {
                                        self.side_tab = i;
                                        if i == 2 {
                                            self.recordings = list_recordings();
                                        }
                                    }
                                }
                            });
                        });
                        ui.add_space(6.0);
                        let q = self.search.trim().to_lowercase();
                        let matches = |t: &str| q.is_empty() || t.to_lowercase().contains(&q);
                        egui::ScrollArea::vertical().auto_shrink([false, false]).show(ui, |ui| match self.side_tab {
                            0 => {
                                section_label(ui, "Open sessions", &sessions.len().to_string());
                                if sessions.is_empty() {
                                    ui.label(small("No sessions yet. Press + to start one.", pal().on_var));
                                }
                                for s in sessions.iter().filter(|s| matches(&s.name()) || matches(s.ssh_args.as_deref().unwrap_or("local"))) {
                                    let alive = s.alive.load(Ordering::SeqCst);
                                    let shared = s.shared.load(Ordering::SeqCst);
                                    let sub = match (&s.ssh_args, alive) {
                                        (_, false) => "disconnected".to_string(),
                                        (Some(a), _) => shorten(a, 30),
                                        (None, _) => "local shell".to_string(),
                                    };
                                    let sub = if shared { format!("{sub} · shared with AI") } else { sub };
                                    let selected = self.selected == Some(s.id);
                                    let r = list_row(
                                        ui,
                                        selected || self.other == Some(s.id),
                                        if alive { pal().success } else { pal().outline },
                                        &s.name(),
                                        &sub,
                                        Some(&s.code),
                                    );
                                    if r.clicked() {
                                        pick = Some(s.id);
                                    }
                                    r.context_menu(|ui| {
                                        if ui.button("Rename").clicked() {
                                            self.renaming = Some((s.id, s.name()));
                                            ui.close();
                                        }
                                        if ui.button(if shared { "Stop sharing with AI" } else { "Share with AI" }).clicked() {
                                            s.shared.store(!shared, Ordering::SeqCst);
                                            ui.close();
                                        }
                                        if !alive && ui.button("Reconnect").clicked() {
                                            self.hub.reconnect(s.id);
                                            ui.close();
                                        }
                                        if ui.button("Close session").clicked() {
                                            close_id = Some(s.id);
                                            ui.close();
                                        }
                                    });
                                }
                                let hosts = self.hub.settings.lock().unwrap().hosts.clone();
                                if !hosts.is_empty() {
                                    section_label(ui, "Saved hosts", &hosts.len().to_string());
                                }
                                for (i, h) in hosts.iter().enumerate().filter(|(_, h)| matches(&h.name) || matches(&h.args)) {
                                    let r = list_row(ui, false, pal().outline, &h.name, &shorten(&h.args, 30), None);
                                    if r.clicked() {
                                        open_host = Some(h.args.clone());
                                    }
                                    r.context_menu(|ui| {
                                        if ui.button("Forget host").clicked() {
                                            forget = Some(i);
                                            ui.close();
                                        }
                                    });
                                }
                            }
                            1 => {
                                let hosts = self.hub.settings.lock().unwrap().hosts.clone();
                                section_label(ui, "Saved hosts", &hosts.len().to_string());
                                if hosts.is_empty() {
                                    ui.label(small("No saved hosts yet.", pal().on_var));
                                }
                                for (i, h) in hosts.iter().enumerate().filter(|(_, h)| matches(&h.name) || matches(&h.args)) {
                                    let r = list_row(ui, false, pal().outline, &h.name, &shorten(&h.args, 30), None);
                                    if r.clicked() {
                                        open_host = Some(h.args.clone());
                                    }
                                    r.context_menu(|ui| {
                                        if ui.button("Forget host").clicked() {
                                            forget = Some(i);
                                            ui.close();
                                        }
                                    });
                                }
                                ui.add_space(8.0);
                                if secondary_btn(ui, "Import from ~/.ssh/config", true).clicked() {
                                    let found = crate::settings::import_ssh_config();
                                    let n = self.hub.settings.lock().unwrap().hosts.len();
                                    self.hub.update_settings(|st| {
                                        for h in found {
                                            if !st.hosts.iter().any(|x| x.args == h.args) {
                                                st.hosts.push(h);
                                            }
                                        }
                                    });
                                    let added = self.hub.settings.lock().unwrap().hosts.len() - n;
                                    self.toast(format!("Imported {added} host(s) from ~/.ssh/config"));
                                }
                            }
                            _ => {
                                section_label(ui, "Recordings", &self.recordings.len().to_string());
                                if self.recordings.is_empty() {
                                    ui.label(small("Turn on recording in Settings, then open a session.", pal().on_var));
                                }
                                let mut pick_rec = None;
                                for p in self.recordings.iter().take(60) {
                                    let name = p.file_name().map(|n| n.to_string_lossy().to_string()).unwrap_or_default();
                                    if !matches(&name) {
                                        continue;
                                    }
                                    if list_row(ui, false, pal().outline, &shorten(&name, 30), "output only · replay", None).clicked() {
                                        pick_rec = Some(p.clone());
                                    }
                                }
                                if let Some(p) = pick_rec {
                                    self.replay = Replay::load(&p);
                                }
                                ui.add_space(8.0);
                                if secondary_btn(ui, "Open recordings folder", true).clicked() {
                                    open_folder(&crate::hub::recordings_dir());
                                }
                            }
                        });
                    });
                });
                if let Some(id) = pick {
                    self.select(id);
                }
                if let Some(id) = close_id {
                    self.hub.remove(id);
                    if self.selected == Some(id) {
                        self.selected = None;
                    }
                }
                if let Some(i) = forget {
                    self.hub.update_settings(|st| {
                        if i < st.hosts.len() {
                            st.hosts.remove(i);
                        }
                    });
                }
                if let Some(args) = open_host {
                    match self.hub.spawn(Some(&args), false) {
                        Ok(s) => self.select(s.id),
                        Err(e) => self.error = e.to_string(),
                    }
                }
            });

        // --- right sidebar: AI / MCP ---
        if self.show_right {
        egui::Panel::right("side")
            .exact_size(if self.show_right { 330.0 } else { 0.0 })
            .show_separator_line(self.show_right)
            .frame(
                Frame::new()
                    .fill(pal().low)
                    .stroke(Stroke::new(if self.show_right { 1.0 } else { 0.0 }, pal().outline_var))
                    .inner_margin(Margin::same(if self.show_right { 16 } else { 0 })),
            )
            .show(ui, |ui| {
                ui.horizontal(|ui| {
                    ui.label(RichText::new("AI / MCP").strong().size(18.0));
                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                        if listening {
                            pill(ui, pal().success, &format!("Listening :{port}"), pal().success);
                        } else {
                            pill(ui, pal().error, "Not listening", pal().error);
                        }
                    });
                });
                ui.add_space(4.0);

                if connect_button(ui, "Connect AI agent").clicked() {
                    self.show_connect = true;
                }
                let mut req = self.hub.require_approval.load(Ordering::SeqCst);
                if ui.checkbox(&mut req, "Require my approval for AI actions").changed() {
                    self.hub.set_require_approval(req);
                }
                let mut manual = self.hub.manual_enter.load(Ordering::SeqCst);
                ui.label(small("When AI sends a command", pal().on_var));
                ui.horizontal(|ui| {
                    let a = ui.selectable_value(&mut manual, false, "Run automatically");
                    let b = ui.selectable_value(&mut manual, true, "Type only: I press Enter");
                    if a.changed() || b.changed() || a.clicked() || b.clicked() {
                        self.hub.set_manual_enter(manual);
                    }
                });
                let pause_label = if paused { "▶  Resume AI access" } else { "⏸  Pause AI" };
                let pause_resp = if paused { primary_btn(ui, pause_label, true) } else { secondary_btn(ui, pause_label, true) };
                if pause_resp.on_hover_text("Instantly refuses every AI tool call until resumed").clicked() {
                    self.hub.paused.store(!paused, Ordering::SeqCst);
                    self.hub.log(Source::System, "you", 0, if paused { "resumed AI access" } else { "paused AI access" });
                }
                if paused {
                    ui.label(small("AI access is paused: all tool calls are being refused.", pal().tertiary));
                }

                // pending approvals
                let pending: Vec<(u32, Option<u32>, String, String, Class)> = self
                    .hub
                    .pending
                    .lock()
                    .unwrap()
                    .iter()
                    .map(|p| (p.id, p.session, p.agent.clone(), p.what.clone(), p.class.clone()))
                    .collect();
                for (id, sess, agent, what, class) in pending {
                    let mut decision = None;
                    let dangerous = matches!(class, Class::Dangerous(_));
                    card(ui, if dangerous { pal().error } else { pal().tertiary }, |ui| {
                        ui.horizontal(|ui| {
                            ui.label(small(if dangerous { "Dangerous command: approval required" } else { "Pending approval" }, if dangerous { pal().error } else { pal().tertiary }));
                            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                                let who = match sess {
                                    Some(s) => format!("[{} #{s}]", shorten(&agent, 18)),
                                    None => format!("[{}]", shorten(&agent, 18)),
                                };
                                ui.label(mono(who).color(pal().primary));
                            });
                        });
                        Frame::new()
                            .fill(pal().lowest)
                            .corner_radius(CornerRadius::same(6))
                            .inner_margin(Margin::same(8))
                            .show(ui, |ui| {
                                ui.set_width(ui.available_width());
                                ui.label(mono(what));
                            });
                        ui.columns(2, |c| {
                            if primary_btn(&mut c[0], "Allow once", true).clicked() {
                                decision = Some(Decision::Once);
                            }
                            if secondary_btn(&mut c[1], "Deny", true).clicked() {
                                decision = Some(Decision::Deny);
                            }
                        });
                        if !dangerous {
                            if sess.is_some() && secondary_btn(ui, "Allow for this session", true).clicked() {
                                decision = Some(Decision::Session);
                            }
                            if class == Class::ReadOnly && secondary_btn(ui, "Always allow read-only commands", true).clicked() {
                                decision = Some(Decision::AlwaysReadOnly);
                            }
                        }
                    });
                    if let Some(d) = decision {
                        self.hub.resolve(id, d);
                    }
                }

                ui.add_space(4.0);
                ui.horizontal(|ui| {
                    ui.label(RichText::new("AI activity").strong().size(14.0));
                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                        if ui.small_button("Export").on_hover_text("Save the full audit log (JSON lines)").clicked() {
                            self.export_activity();
                        }
                        ui.label(small(format!("{} events", activity.len()), pal().on_var));
                    });
                });
                egui::ScrollArea::vertical().auto_shrink([false, false]).stick_to_bottom(true).show(ui, |ui| {
                    for (src, agent, sess, text, time, st) in &activity {
                        card(ui, pal().outline_var, |ui| {
                            ui.horizontal(|ui| {
                                let tag = match (src, *sess) {
                                    (Source::Ai, n) => format!("[{} #{n}]", shorten(agent, 16)),
                                    (Source::System, 0) => "[you]".to_string(),
                                    (Source::System, n) => format!("[you #{n}]"),
                                };
                                ui.label(mono(tag).color(pal().primary));
                                ui.with_layout(Layout::right_to_left(Align::Center), |ui| match st {
                                    Some(s) if s == "exit 0" => ui.label(small(s.clone(), pal().success)),
                                    Some(s) => ui.label(small(s.clone(), pal().tertiary)),
                                    None => ui.label(small(time.clone(), pal().on_var)),
                                });
                            });
                            ui.label(mono(text.clone()).color(pal().on_var));
                        });
                    }
                });
            });

        }

        // --- session tabs (left column) ---
        egui::Panel::top("tabs")
            .frame(Frame::new().fill(pal().low).inner_margin(Margin::symmetric(8, 4)))
            .show(ui, |ui| {
                ui.horizontal(|ui| {
                    let mut close = None;
                    let mut pick = None;
                    let mut commit_rename: Option<(u32, String)> = None;
                    for s in &sessions {
                        let alive = s.alive.load(Ordering::SeqCst);
                        let selected = self.selected == Some(s.id);
                        let in_other = self.other == Some(s.id);
                        let (fill, stroke, text_col) = if selected {
                            (pal().high, pal().outline_var, pal().on)
                        } else if in_other {
                            (pal().low, pal().outline_var, pal().on)
                        } else {
                            (Color32::TRANSPARENT, Color32::TRANSPARENT, pal().on_var)
                        };
                        let tab = Frame::new()
                            .fill(fill)
                            .stroke(Stroke::new(1.0, stroke))
                            .corner_radius(CornerRadius::same(6))
                            .inner_margin(Margin::symmetric(10, 4))
                            .show(ui, |ui| {
                                ui.horizontal(|ui| {
                                    dot(ui, if alive { pal().success } else { pal().outline });
                                    let renaming_this = self.renaming.as_ref().is_some_and(|(id, _)| *id == s.id);
                                    if renaming_this {
                                        let buf = &mut self.renaming.as_mut().unwrap().1;
                                        let r = ui.add(
                                            egui::TextEdit::singleline(buf)
                                                .font(egui::TextStyle::Monospace)
                                                .desired_width(150.0),
                                        );
                                        r.request_focus();
                                        let esc = ui.input(|i| i.key_pressed(Key::Escape));
                                        if r.lost_focus() && !esc {
                                            commit_rename = Some((s.id, buf.clone()));
                                        } else if esc {
                                            commit_rename = Some((s.id, String::new()));
                                        }
                                    } else {
                                        let lbl = ui
                                            .add(
                                                egui::Label::new(mono(format!("{} {}", s.id, shorten(&s.name(), 26))).color(text_col))
                                                    .sense(Sense::click()),
                                            )
                                            .on_hover_text(format!("{}\nDouble-click to rename", s.name()));
                                        if lbl.double_clicked() {
                                            self.renaming = Some((s.id, s.name()));
                                        } else if lbl.clicked() {
                                            pick = Some(s.id);
                                        }
                                    }
                                    if s.shared.load(Ordering::SeqCst) {
                                        ui.label(small(if s.read_only.load(Ordering::SeqCst) { "AI·ro" } else { "AI" }, pal().primary));
                                    }
                                    if ui.add(egui::Label::new(small("✕", pal().outline)).sense(Sense::click())).clicked() {
                                        close = Some(s.id);
                                    }
                                });
                            });
                        if selected {
                            let r = tab.response.rect;
                            ui.painter().rect_filled(
                                Rect::from_min_max(Pos2::new(r.left() + 8.0, r.bottom() - 2.0), Pos2::new(r.right() - 8.0, r.bottom())),
                                1.0,
                                pal().accent,
                            );
                        }
                        if tab.response.interact(Sense::click()).clicked() && close != Some(s.id) && self.renaming.is_none() {
                            pick = Some(s.id);
                        }
                    }
                    if let Some(id) = pick {
                        self.select(id);
                    }
                    if let Some((id, name)) = commit_rename {
                        if !name.trim().is_empty() {
                            self.hub.rename(id, &name);
                        }
                        self.renaming = None;
                    }
                    if let Some(id) = close {
                        self.hub.remove(id);
                        if self.selected == Some(id) {
                            self.selected = None;
                        }
                    }
                });
            });

        // --- toolbar for the active session ---
        egui::Panel::top("toolbar")
            .frame(
                Frame::new()
                    .fill(pal().low)
                    .stroke(Stroke::new(1.0, pal().outline_var))
                    .inner_margin(Margin::symmetric(12, 6)),
            )
            .show(ui, |ui| {
                ui.horizontal(|ui| {
                    if let Some(cur) = self.current() {
                        let shared = cur.shared.load(Ordering::SeqCst);
                        let alive = cur.alive.load(Ordering::SeqCst);
                        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                            if shared {
                                if secondary_btn(ui, "Stop sharing", false).clicked() {
                                    cur.shared.store(false, Ordering::SeqCst);
                                    self.hub.log(Source::System, "you", cur.id, "stopped sharing with AI");
                                }
                                let mut ro = cur.read_only.load(Ordering::SeqCst);
                                if ui.checkbox(&mut ro, "AI read-only").on_hover_text("AI can read the screen but not type or run commands (except read-only ones)").changed() {
                                    cur.read_only.store(ro, Ordering::SeqCst);
                                    self.hub.log(Source::System, "you", cur.id, if ro { "set AI to read-only" } else { "AI may type again" });
                                }
                                if cur.ai_waiting.load(Ordering::SeqCst) {
                                    pill(ui, pal().tertiary, "AI waiting for you to stop typing", pal().tertiary);
                                } else {
                                    pill(ui, pal().primary, &format!("Shared with AI #{}", cur.id), pal().primary);
                                }
                            } else if primary_btn(ui, "Share with AI", false).clicked() {
                                cur.shared.store(true, Ordering::SeqCst);
                                self.hub.log(Source::System, "you", cur.id, "shared with AI (agents can now see and control it)");
                            }
                            let code_btn = secondary_btn(ui, &format!("Code {}  ⧉", cur.code), false)
                                .on_hover_text("Copy a message you can paste into any AI so it joins exactly this session");
                            if code_btn.clicked() {
                                ui.ctx().copy_text(format!(
                                    "Join my termshare terminal session with join code {} (call the join_session tool with code \"{}\", then use the returned session id).",
                                    cur.code, cur.code
                                ));
                                self.copied = Some(("code", Instant::now()));
                                self.notice = Some((format!("Copied join message for session {} ({})", cur.id, cur.code), Instant::now()));
                            }
                            // split panes
                            let split_label = if self.other.is_some() { "Unsplit" } else { "Split" };
                            if secondary_btn(ui, split_label, false).on_hover_text("Show two sessions side by side").clicked() {
                                if self.other.is_some() {
                                    self.other = None;
                                    self.active_second = false;
                                } else if let Some(o) = sessions.iter().find(|x| x.id != cur.id) {
                                    self.other = Some(o.id);
                                } else if let Ok(n) = self.hub.spawn(None, false) {
                                    self.other = Some(n.id);
                                }
                            }
                            if self.other.is_some() {
                                let lbl = if self.split_vertical { "▥" } else { "▤" };
                                if secondary_btn(ui, lbl, false).on_hover_text("Switch side-by-side / stacked").clicked() {
                                    self.split_vertical = !self.split_vertical;
                                }
                            }
                            if !alive && secondary_btn(ui, "Reconnect", false).clicked() {
                                self.hub.reconnect(cur.id);
                            }
                            let tgl = if self.show_right { "AI panel ▸" } else { "◂ AI panel" };
                            if secondary_btn(ui, tgl, false).clicked() {
                                self.show_right = !self.show_right;
                            }
                        });
                    } else {
                        ui.label(small("No session open", pal().on_var));
                    }
                });
            });

        // --- status footer ---
        let cur = self.current();
        egui::Panel::bottom("footer")
            .frame(Frame::new().fill(pal().low).inner_margin(Margin::symmetric(16, 4)))
            .show(ui, |ui| {
                ui.horizontal(|ui| {
                    if let Some(s) = &cur {
                        ui.label(mono(s.name()).color(pal().on_var));
                        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                            let (r, c) = s.parser.lock().unwrap().screen().size();
                            ui.label(mono(format!("{}×{}", c.get(), r.get())).color(pal().on_var));
                            ui.label(mono("UTF-8").color(pal().on_var));
                        });
                    } else {
                        ui.label(mono("no session").color(pal().outline));
                    }
                });
            });

        // --- terminal ---
        egui::CentralPanel::default()
            .frame(Frame::new().fill(pal().bg).inner_margin(Margin::same(10)))
            .show(ui, |ui| {
                let Some(s) = cur else {
                    ui.centered_and_justified(|ui| {
                        ui.label(small("Open a session: type user@host above, or start a local shell.", pal().on_var));
                    });
                    return;
                };
                let other = self.other.and_then(|o| self.hub.get(o));
                match other {
                    None => {
                        self.terminal(ui, &ctx, &s, true);
                    }
                    Some(o) => {
                        let full = ui.available_rect_before_wrap();
                        let gap = 14.0;
                        let (ra, rb) = if self.split_vertical {
                            let w = (full.width() - gap) / 2.0;
                            (
                                Rect::from_min_size(full.min, Vec2::new(w, full.height())),
                                Rect::from_min_size(Pos2::new(full.min.x + w + gap, full.min.y), Vec2::new(w, full.height())),
                            )
                        } else {
                            let h = (full.height() - gap) / 2.0;
                            (
                                Rect::from_min_size(full.min, Vec2::new(full.width(), h)),
                                Rect::from_min_size(Pos2::new(full.min.x, full.min.y + h + gap), Vec2::new(full.width(), h)),
                            )
                        };
                        let (first, second) = if self.active_second { (o.clone(), s.clone()) } else { (s.clone(), o.clone()) };
                        let mut ua = ui.new_child(egui::UiBuilder::new().max_rect(ra));
                        let click_a = self.terminal(&mut ua, &ctx, &first, !self.active_second);
                        let mut ub = ui.new_child(egui::UiBuilder::new().max_rect(rb));
                        let click_b = self.terminal(&mut ub, &ctx, &second, self.active_second);
                        let active_rect = if self.active_second { rb } else { ra };
                        ui.painter().rect_stroke(active_rect.expand(3.0), 4.0, Stroke::new(1.0, pal().accent.linear_multiply(0.6)), egui::StrokeKind::Outside);
                        if (click_a && self.active_second) || (click_b && !self.active_second) {
                            std::mem::swap(&mut self.selected, &mut self.other);
                            self.active_second = !self.active_second;
                            self.sel = None;
                        }
                        ui.allocate_rect(full, Sense::hover());
                    }
                }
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
                        .fill(pal().cont)
                        .stroke(Stroke::new(1.0, pal().outline_var))
                        .corner_radius(CornerRadius::same(12))
                        .inner_margin(Margin::same(16)),
                )
                .show(&ctx, |ui| {
                    ui.label(small(
                        "Any MCP-compatible agent can share your terminals. Add termshare as an HTTP MCP server with the details below.",
                        pal().on_var,
                    ));
                    ui.add_space(6.0);
                    ui.horizontal(|ui| {
                        ui.label(small("Scope", pal().on_var));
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
                            pal().tertiary,
                        ));
                    } else {
                        ui.label(small("Agents see only the sessions you have shared (use Share with AI on a tab).", pal().on_var));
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
                        ui.label(small("Config format", pal().on_var));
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
                        pal().on_var,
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
                        self.hub.set_require_approval(req);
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

        self.new_session_window(&ctx);
        self.settings_window(&ctx);
        self.replay_window(&ctx);
    }
}

fn list_recordings() -> Vec<std::path::PathBuf> {
    let mut v: Vec<_> = std::fs::read_dir(crate::hub::recordings_dir())
        .map(|d| d.filter_map(|e| e.ok()).map(|e| e.path()).filter(|p| p.extension().is_some_and(|x| x == "cast")).collect())
        .unwrap_or_default();
    v.sort();
    v.reverse();
    v
}

fn window_frame() -> Frame {
    Frame::new()
        .fill(pal().cont)
        .stroke(Stroke::new(1.0, pal().outline_var))
        .corner_radius(CornerRadius::same(12))
        .inner_margin(Margin::same(16))
}

impl App {
    fn settings_window(&mut self, ctx: &egui::Context) {
        if !self.show_settings {
            return;
        }
        let mut open = true;
        let mut st = self.hub.settings.lock().unwrap().clone();
        let before = (
            st.font_size,
            st.port,
            st.auto_allow_readonly,
            st.close_to_tray,
            st.restore_sessions,
            st.auto_reconnect,
            st.record_sessions,
            st.notifications,
        );
        let mut term_pick: Option<&'static TermTheme> = None;
        let mut dark_pick: Option<bool> = None;
        egui::Window::new("Settings")
            .open(&mut open)
            .collapsible(false)
            .resizable(true)
            .default_size([780.0, 560.0])
            .min_width(640.0)
            .anchor(egui::Align2::CENTER_CENTER, [0.0, 0.0])
            .frame(window_frame().inner_margin(Margin::same(0)))
            .show(ctx, |ui| {
                ui.horizontal_top(|ui| {
                    // left nav
                    Frame::new()
                        .fill(pal().bg)
                        .inner_margin(Margin::symmetric(8, 12))
                        .show(ui, |ui| {
                            ui.set_width(170.0);
                            ui.set_min_height(500.0);
                            for (group, items) in [
                                ("AI & MCP", &[(0usize, "🔌", "MCP Server"), (1, "✅", "Approvals")][..]),
                                ("General", &[(2, "🎨", "Appearance"), (3, "⌨", "Terminal"), (4, "🗂", "App"), (5, "⏺", "Recordings")][..]),
                            ] {
                                section_label(ui, group, "");
                                for (i, icon, name) in items {
                                    let on = self.settings_tab == *i;
                                    let (rect, resp) = ui.allocate_exact_size(Vec2::new(ui.available_width(), 32.0), Sense::click());
                                    if on {
                                        ui.painter().rect_filled(rect, 8.0, soft(pal().primary));
                                    } else if resp.hovered() {
                                        ui.painter().rect_filled(rect, 8.0, pal().high);
                                    }
                                    let col = if on { pal().primary } else { pal().on };
                                    ui.painter().text(Pos2::new(rect.left() + 10.0, rect.center().y), egui::Align2::LEFT_CENTER, *icon, FontId::proportional(14.0), col);
                                    ui.painter().text(Pos2::new(rect.left() + 34.0, rect.center().y), egui::Align2::LEFT_CENTER, *name, FontId::proportional(13.0), col);
                                    if resp.clicked() {
                                        self.settings_tab = *i;
                                        if *i == 5 {
                                            self.recordings = list_recordings();
                                        }
                                    }
                                }
                            }
                        });
                    // content
                    Frame::new().inner_margin(Margin::symmetric(24, 18)).show(ui, |ui| {
                        ui.set_width(ui.available_width());
                        egui::ScrollArea::vertical().auto_shrink([false, false]).max_height(520.0).show(ui, |ui| match self.settings_tab {
                            0 => {
                                ui.label(RichText::new("MCP Server").strong().size(18.0));
                                ui.label(small("Connect once. Paste a session's join code into any connected AI to attach to exactly that session.", pal().on_var));
                                ui.add_space(8.0);
                                let status = self.hub.mcp_status.lock().unwrap().clone();
                                let token = self.token.clone();
                                snippet(ui, "set_url", "Endpoint", &status, &status, &mut self.copied);
                                ui.add_space(4.0);
                                snippet(
                                    ui,
                                    "set_tok",
                                    "Authorization header",
                                    &format!("Authorization: Bearer {}…", &token[..token.len().min(6)]),
                                    &format!("Authorization: Bearer {token}"),
                                    &mut self.copied,
                                );
                                ui.add_space(4.0);
                                let cli = format!("claude mcp add --transport http termshare {status} --header \"Authorization: Bearer {}…\"", &token[..token.len().min(6)]);
                                let cli_full = format!("claude mcp add --transport http termshare {status} --header \"Authorization: Bearer {token}\"");
                                snippet(ui, "set_cli", "Claude Code", &cli, &cli_full, &mut self.copied);
                                ui.add_space(6.0);
                                if secondary_btn(ui, "More connection options…", false).clicked() {
                                    self.show_connect = true;
                                }
                                ui.add_space(10.0);
                                section_label(ui, "Tools", "");
                                ui.label(mono("join_session  list_sessions  run_command  send_input\nread_screen  read_output  wait_for  connect  close_session").color(pal().on));
                            }
                            1 => {
                                ui.label(RichText::new("Approvals").strong().size(18.0));
                                ui.label(small("Decide how much control AI agents get.", pal().on_var));
                                ui.add_space(8.0);
                                let mut manual = self.hub.manual_enter.load(Ordering::SeqCst);
                                section_label(ui, "When AI sends a command", "");
                                let a = ui.selectable_value(&mut manual, false, "Run automatically");
                                let b = ui.selectable_value(&mut manual, true, "Type only: I press Enter");
                                if a.clicked() || b.clicked() {
                                    self.hub.set_manual_enter(manual);
                                }
                                ui.add_space(6.0);
                                let mut req = self.hub.require_approval.load(Ordering::SeqCst);
                                if ui.checkbox(&mut req, "Require my approval for AI actions").changed() {
                                    self.hub.set_require_approval(req);
                                }
                                ui.checkbox(&mut st.auto_allow_readonly, "Skip approval for clearly read-only commands (ls, df, cat…)");
                                ui.label(small("Dangerous commands (rm -rf, dd, shutdown…) always ask, even when approval is off.", pal().on_var));
                                ui.add_space(6.0);
                                ui.horizontal(|ui| {
                                    ui.label(small("MCP port (restart to apply)", pal().on_var));
                                    ui.add(egui::DragValue::new(&mut st.port).range(1024..=65000));
                                });
                                ui.add_space(8.0);
                                if secondary_btn(ui, "Export audit log", false).clicked() {
                                    self.export_activity();
                                }
                            }
                            2 => {
                                ui.label(RichText::new("Appearance").strong().size(18.0));
                                ui.label(small("Interface colours follow the NexusSSH design.", pal().on_var));
                                ui.add_space(8.0);
                                section_label(ui, "Theme", "");
                                ui.horizontal(|ui| {
                                    let dark = pal().dark;
                                    if ui.selectable_label(!dark, "  Light  ").clicked() {
                                        dark_pick = Some(false);
                                    }
                                    if ui.selectable_label(dark, "  Dark  ").clicked() {
                                        dark_pick = Some(true);
                                    }
                                });
                            }
                            3 => {
                                ui.label(RichText::new("Terminal").strong().size(18.0));
                                ui.label(small("Terminal colour themes are shared with NexusSSH.", pal().on_var));
                                ui.add_space(8.0);
                                ui.horizontal(|ui| {
                                    ui.label(small("Font size", pal().on_var));
                                    ui.add(egui::Slider::new(&mut st.font_size, 10.0..=26.0).step_by(1.0));
                                });
                                section_label(ui, "Colours", "");
                                ui.horizontal_wrapped(|ui| {
                                    for t in themes::THEMES {
                                        let (rect, resp) = ui.allocate_exact_size(Vec2::new(116.0, 76.0), Sense::click());
                                        let on = std::ptr::eq(t, self.term);
                                        let p = ui.painter();
                                        p.rect_filled(rect, 8.0, pal().cont);
                                        p.rect_stroke(rect, 8.0, Stroke::new(if on { 2.0 } else { 1.0 }, if on { pal().primary } else { pal().outline_var }), egui::StrokeKind::Inside);
                                        let prev = Rect::from_min_size(rect.min + Vec2::new(6.0, 6.0), Vec2::new(104.0, 42.0));
                                        p.rect_filled(prev, 5.0, rgb3(t.bg));
                                        let f = FontId::monospace(10.0);
                                        p.text(prev.min + Vec2::new(6.0, 4.0), egui::Align2::LEFT_TOP, "$ ls -la", f.clone(), rgb3(t.fg));
                                        p.text(prev.min + Vec2::new(6.0, 16.0), egui::Align2::LEFT_TOP, "ok  warn  err", f.clone(), rgb3(t.ansi[2]));
                                        p.text(prev.min + Vec2::new(6.0, 28.0), egui::Align2::LEFT_TOP, "dir  link", f, rgb3(t.ansi[4]));
                                        p.text(Pos2::new(rect.center().x, rect.bottom() - 12.0), egui::Align2::CENTER_CENTER, t.name, FontId::proportional(11.5), pal().on);
                                        if resp.clicked() {
                                            term_pick = Some(t);
                                        }
                                    }
                                });
                            }
                            4 => {
                                ui.label(RichText::new("App").strong().size(18.0));
                                ui.add_space(8.0);
                                ui.checkbox(&mut st.close_to_tray, "Closing the window keeps termshare running in the tray");
                                ui.checkbox(&mut st.restore_sessions, "Reopen my sessions when termshare starts");
                                ui.checkbox(&mut st.auto_reconnect, "Reconnect dropped ssh sessions automatically");
                                ui.checkbox(&mut st.notifications, "Show a notification when an approval is waiting");
                                ui.checkbox(&mut st.record_sessions, "Record new sessions (output only) for replay");
                                ui.add_space(10.0);
                                ui.horizontal(|ui| {
                                    if secondary_btn(ui, "Open data folder", false).clicked() {
                                        open_folder(&crate::settings::data_dir());
                                    }
                                    if secondary_btn(ui, "Crash log", false).clicked() {
                                        reveal(&crate::settings::crash_log_path());
                                    }
                                });
                                ui.add_space(10.0);
                                ui.label(small(format!("termshare {}", env!("CARGO_PKG_VERSION")), pal().on_var));
                            }
                            _ => {
                                ui.label(RichText::new("Recordings").strong().size(18.0));
                                ui.label(small("Output-only recordings (typed passwords are never captured). Turn recording on under App.", pal().on_var));
                                ui.add_space(8.0);
                                ui.horizontal(|ui| {
                                    if secondary_btn(ui, "Refresh", false).clicked() {
                                        self.recordings = list_recordings();
                                    }
                                    if secondary_btn(ui, "Open folder", false).clicked() {
                                        open_folder(&crate::hub::recordings_dir());
                                    }
                                });
                                let mut pick = None;
                                for p in self.recordings.iter().take(60) {
                                    let name = p.file_name().map(|n| n.to_string_lossy().to_string()).unwrap_or_default();
                                    if ui.button(mono(name)).clicked() {
                                        pick = Some(p.clone());
                                    }
                                }
                                if let Some(p) = pick {
                                    self.replay = Replay::load(&p);
                                }
                            }
                        });
                    });
                });
            });
        if let Some(d) = dark_pick {
            self.set_ui_theme(ctx, d);
        }
        if let Some(t) = term_pick {
            self.term = t;
            self.hub.update_settings(|s| s.terminal_theme = t.name.to_string());
        }
        let after = (
            st.font_size,
            st.port,
            st.auto_allow_readonly,
            st.close_to_tray,
            st.restore_sessions,
            st.auto_reconnect,
            st.record_sessions,
            st.notifications,
        );
        if before != after {
            self.font = FontId::monospace(st.font_size);
            self.hub.update_settings(|s| {
                s.font_size = st.font_size;
                s.port = st.port;
                s.auto_allow_readonly = st.auto_allow_readonly;
                s.close_to_tray = st.close_to_tray;
                s.restore_sessions = st.restore_sessions;
                s.auto_reconnect = st.auto_reconnect;
                s.record_sessions = st.record_sessions;
                s.notifications = st.notifications;
            });
        }
        if !open {
            self.show_settings = false;
        }
    }

    fn replay_window(&mut self, ctx: &egui::Context) {
        let Some(r) = self.replay.as_mut() else { return };
        let (cw, ch) = ctx.fonts_mut(|f| (f.glyph_width(&self.font, 'M'), f.row_height(&self.font)));
        let mut open = true;
        egui::Window::new(format!("Replay · {}", r.name))
            .open(&mut open)
            .collapsible(false)
            .resizable(true)
            .default_size([720.0, 460.0])
            .frame(window_frame())
            .show(ctx, |ui| {
                ui.horizontal(|ui| {
                    if secondary_btn(ui, if r.playing { "Pause" } else if r.t >= r.total { "Replay" } else { "Play" }, false).clicked() {
                        if r.t >= r.total {
                            r.seek(0.0);
                        }
                        r.playing = !r.playing;
                        r.last = Instant::now();
                    }
                    for sp in [1.0, 2.0, 4.0, 8.0] {
                        ui.selectable_value(&mut r.speed, sp, format!("{sp}×"));
                    }
                    let mut t = r.t;
                    ui.spacing_mut().slider_width = (ui.available_width() - 120.0).max(80.0);
                    if ui.add(egui::Slider::new(&mut t, 0.0..=r.total.max(0.1)).show_value(false)).changed() {
                        r.seek(t);
                        r.last = Instant::now();
                    }
                    ui.label(small(format!("{:.0}s / {:.0}s", r.t, r.total), pal().on_var));
                });
                ui.add_space(4.0);
                egui::ScrollArea::both().auto_shrink([false, false]).show(ui, |ui| {
                    let size = Vec2::new(r.size.0 as f32 * cw, r.size.1 as f32 * ch);
                    let (rect, _) = ui.allocate_exact_size(size, Sense::hover());
                    let painter = ui.painter_at(rect);
                    painter.rect_filled(rect, 0.0, rgb3(self.term.bg));
                    paint_cells(&painter, rect.min, r.parser.screen(), &self.font, cw, ch, None, self.term);
                });
            });
        if !open {
            self.replay = None;
        }
    }

    /// Returns true when the pane was clicked (so the caller can give it focus).
    fn terminal(&mut self, ui: &mut egui::Ui, ctx: &egui::Context, s: &Arc<Session>, active: bool) -> bool {
        let (cw, ch) = ctx.fonts_mut(|f| (f.glyph_width(&self.font, 'M'), f.row_height(&self.font)));
        let avail = ui.available_size();
        let cols = ((avail.x / cw).floor() as u16).max(2);
        let rows = ((avail.y / ch).floor() as u16).max(2);
        s.resize(cols, rows);

        let (rect, resp) = ui.allocate_exact_size(avail, Sense::click_and_drag());
        {
            // terminal "card": rounded theme-coloured surface with a thin border
            let card = rect.expand(6.0);
            ui.painter().rect_filled(card, 10.0, rgb3(self.term.bg));
            ui.painter().rect_stroke(card, 10.0, Stroke::new(1.0, pal().outline_var), egui::StrokeKind::Outside);
        }
        let pane_clicked = resp.clicked() || resp.drag_started();
        if pane_clicked {
            resp.request_focus();
        }
        if active && !ctx.egui_wants_keyboard_input() {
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
                    s.write_human(o.as_bytes());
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
        parser.screen_mut().set_scrollback(usize::MAX);
        let sb_len = parser.screen().scrollback();
        parser.screen_mut().set_scrollback(scroll);
        let eff_scroll = parser.screen().scrollback();
        let screen = parser.screen();
        let (_, scols) = screen.size();
        let (srows, scols) = (screen.size().0.get(), scols.get());
        let origin = rect.min;
        let range = self.sel.as_ref().filter(|x| x.a != x.b).map(|x| {
            if x.a <= x.b { (x.a, x.b) } else { (x.b, x.a) }
        });
        paint_cells(&painter, origin, screen, &self.font, cw, ch, range, self.term);
        // gutter: rows touched by AI commands get an accent bar
        {
            let marks = s.marks.lock().unwrap();
            let base = sb_len.saturating_sub(eff_scroll);
            let gp = ui.painter();
            for r in 0..srows {
                let abs = base + r as usize;
                if marks.iter().any(|m| abs >= m.start && (abs < m.end || m.end <= m.start && abs == m.start)) {
                    let y = origin.y + r as f32 * ch;
                    gp.rect_filled(
                        Rect::from_min_size(Pos2::new(origin.x - 6.0, y), Vec2::new(3.0, ch)),
                        1.0,
                        pal().accent,
                    );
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
            let color = if resp.has_focus() { rgb3(self.term.cursor).linear_multiply(0.7) } else { Color32::TRANSPARENT };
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
        pane_clicked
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
