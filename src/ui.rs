//! Native GUI: title bar, connect bar, session tabs, terminal view (rendered
//! from the vt100 screen), status footer, and the AI / MCP inspector sidebar.
//! Colours follow the dark Material-style tokens of the design mock.

use crate::hub::{
    ActivityFilter, ActivityStatus, Decision, Hub, LogEntry, Session, SessionMode, Source, activity_markdown, activity_matches,
};
use crate::safety::Class;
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

#[derive(Clone, Copy, PartialEq, Eq)]
enum ConnTab {
    Claude,
    Codex,
    OpenCode,
    Other,
}

pub struct App {
    sel: Option<Sel>,
    hub: Arc<Hub>,
    selected: Option<u32>,
    ssh_input: String,
    error: String,
    font: FontId,
    logo: egui::TextureHandle,
    show_connect: bool,
    conn_tab: ConnTab,
    conn_scope: usize,
    conn_test_started: Option<Instant>,
    confirm_regen: bool,
    /// Approval card that was clicked to receive Enter/Esc shortcuts.
    approval_focus: Option<u32>,
    copied: Option<(&'static str, Instant)>,
    act_agent: Option<String>,
    act_session: Option<u32>,
    act_status: ActivityStatus,
    expanded_activity: std::collections::HashSet<usize>,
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
    pub fn new(cc: &eframe::CreationContext<'_>, hub: Arc<Hub>, crashed: bool) -> Self {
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
        let font_size = hub.settings.lock().unwrap().font_size;
        let restore = hub.settings.lock().unwrap().restore_sessions && std::env::var("TERMSHARE_NO_RESTORE").is_err();
        if restore {
            hub.restore();
        }
        let tray = crate::tray::create(&cc.egui_ctx, &hub);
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
            hub,
            selected,
            ssh_input: String::new(),
            error: String::new(),
            font: FontId::monospace(font_size),
            logo,
            show_connect: false,
            conn_tab: ConnTab::Claude,
            conn_scope: 0,
            conn_test_started: None,
            confirm_regen: false,
            approval_focus: None,
            copied: None,
            act_agent: None,
            act_session: None,
            act_status: ActivityStatus::All,
            expanded_activity: std::collections::HashSet::new(),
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

    fn toast(&mut self, text: impl Into<String>) {
        self.notice = Some((text.into(), Instant::now()));
    }

    fn export_activity(&mut self) {
        let dir = export_dir();
        let path = dir.join(format!("termshare-activity-{}.jsonl", chrono::Local::now().format("%Y%m%d-%H%M%S")));
        match std::fs::copy(crate::hub::audit_path(), &path) {
            Ok(_) => {
                reveal(&path);
                self.toast(format!("Exported to {}", path.display()));
            }
            Err(e) => self.toast(format!("Nothing to export yet ({e})")),
        }
    }

    fn export_runbook(&mut self) {
        let entries = self.hub.activity.lock().unwrap().clone();
        if entries.is_empty() {
            self.toast("Nothing to export yet");
            return;
        }
        let dir = export_dir();
        let path = dir.join(format!("termshare-runbook-{}.md", chrono::Local::now().format("%Y%m%d-%H%M%S")));
        let generated = chrono::Local::now().format("%Y-%m-%d %H:%M:%S").to_string();
        match std::fs::write(&path, activity_markdown(&entries, &generated)) {
            Ok(_) => {
                reveal(&path);
                self.toast(format!("Runbook exported to {}", path.display()));
            }
            Err(e) => self.toast(format!("Could not export runbook: {e}")),
        }
    }
}

fn export_dir() -> std::path::PathBuf {
    std::env::var("USERPROFILE")
        .map(|h| std::path::PathBuf::from(h).join("Documents"))
        .ok()
        .filter(|d| d.is_dir())
        .unwrap_or_else(crate::settings::data_dir)
}

// ---------- agent colours + per-session mode control ----------

pub const AGENT_PALETTE: [Color32; 8] = [
    Color32::from_rgb(0xAD, 0xC6, 0xFF),
    Color32::from_rgb(0x4E, 0xDE, 0xA3),
    Color32::from_rgb(0xFF, 0xB7, 0x86),
    Color32::from_rgb(0xE8, 0x9E, 0xF0),
    Color32::from_rgb(0xF2, 0xCC, 0x7A),
    Color32::from_rgb(0x7F, 0xD8, 0xE8),
    Color32::from_rgb(0xFF, 0x9E, 0xB5),
    Color32::from_rgb(0xB8, 0xC4, 0xE0),
];

pub fn agent_color_index(name: &str) -> usize {
    let mut h: u64 = 0xcbf2_9ce4_8422_2325;
    for b in name.as_bytes() {
        h ^= *b as u64;
        h = h.wrapping_mul(0x0000_0100_0000_01b3);
    }
    (h as usize) % AGENT_PALETTE.len()
}

pub fn agent_color(name: &str) -> Color32 {
    if name == "you" {
        PRIMARY
    } else {
        AGENT_PALETTE[agent_color_index(name)]
    }
}

fn fmt_elapsed(d: Duration) -> String {
    let s = d.as_secs();
    format!("{:02}:{:02}", s / 60, s % 60)
}

fn truncate_output(text: &str, max_lines: usize, max_chars: usize) -> String {
    let total_lines = text.lines().count();
    let mut out = text.lines().take(max_lines).collect::<Vec<_>>().join("\n");
    let mut cut = total_lines > max_lines;
    if out.chars().count() > max_chars {
        out = out.chars().take(max_chars).collect();
        cut = true;
    }
    if cut {
        out.push('…');
    }
    out
}

fn mode_chip(mode: SessionMode) -> &'static str {
    match mode {
        SessionMode::Private => "Private",
        SessionMode::ReadOnly => "AI·ro",
        SessionMode::TypeOnly => "AI·type",
        SessionMode::Auto => "AI·auto",
    }
}

fn mode_description(mode: SessionMode) -> &'static str {
    match mode {
        SessionMode::Private => "Agents cannot see or control this session.",
        SessionMode::ReadOnly => "Agents can look, and only read-only commands (ls, df, cat…) are allowed.",
        SessionMode::TypeOnly => "Agents type commands without Enter; you press Enter to run them.",
        SessionMode::Auto => "Agents can run commands (your approval rules still apply).",
    }
}

/// Segmented control for the four per-session AI modes. Returns the clicked mode.
fn session_mode_control(ui: &mut egui::Ui, current: SessionMode) -> Option<SessionMode> {
    let mut picked = None;
    Frame::new()
        .fill(LOWEST)
        .stroke(Stroke::new(1.0, OUTLINE_VAR))
        .corner_radius(CornerRadius::same(8))
        .inner_margin(Margin::same(2))
        .show(ui, |ui| {
            ui.spacing_mut().item_spacing.x = 2.0;
            ui.spacing_mut().button_padding = Vec2::new(7.0, 4.0);
            ui.horizontal(|ui| {
                for m in SessionMode::ALL {
                    let selected = m == current;
                    let b = egui::Button::new(RichText::new(m.label()).size(11.5).color(if selected { ON } else { ON_VAR }))
                        .fill(if selected { HIGH } else { Color32::TRANSPARENT })
                        .stroke(if selected { Stroke::new(1.0, ACCENT) } else { Stroke::NONE })
                        .corner_radius(CornerRadius::same(6));
                    if ui.add(b).on_hover_text(mode_description(m)).clicked() {
                        picked = Some(m);
                    }
                }
            });
        });
    picked
}

fn set_session_mode(hub: &Arc<Hub>, s: &Arc<Session>, mode: SessionMode) {
    let old = s.mode();
    if old == mode {
        return;
    }
    s.set_mode(mode);
    let msg = match (old, mode) {
        (SessionMode::Private, _) => format!("shared with AI (mode: {})", mode.label()),
        (_, SessionMode::Private) => "stopped sharing with AI".to_string(),
        _ => format!("AI mode: {}", mode.label()),
    };
    hub.log(Source::System, "you", s.id, msg);
    hub.wake();
}

// ---------- connect wizard snippets (pure, unit-tested) ----------

pub fn mask_token(token: &str) -> String {
    let prefix: String = token.chars().take(6).collect();
    format!("{prefix}…")
}

fn toml_quote(s: &str) -> String {
    let mut out = String::with_capacity(s.len() + 2);
    out.push('"');
    for c in s.chars() {
        match c {
            '\\' => out.push_str("\\\\"),
            '"' => out.push_str("\\\""),
            '\n' => out.push_str("\\n"),
            '\r' => out.push_str("\\r"),
            '\t' => out.push_str("\\t"),
            c if (c as u32) < 0x20 => out.push_str(&format!("\\u{:04x}", c as u32)),
            c => out.push(c),
        }
    }
    out.push('"');
    out
}

pub fn claude_mcp_command(url: &str, token: &str) -> String {
    format!("claude mcp add --transport http termshare {url} --header \"Authorization: Bearer {token}\"")
}

pub fn codex_toml(url: &str, token: &str) -> String {
    format!(
        "[mcp_servers.termshare]\nurl = {}\nhttp_headers = {{ Authorization = {} }}\n",
        toml_quote(url),
        toml_quote(&format!("Bearer {token}"))
    )
}

pub fn codex_env_toml(url: &str) -> String {
    format!("[mcp_servers.termshare]\nurl = {}\nbearer_token_env_var = \"TERMSHARE_TOKEN\"\n", toml_quote(url))
}

pub fn codex_env_export(token: &str) -> String {
    format!("$env:TERMSHARE_TOKEN = {}", toml_quote(token))
}

pub fn opencode_config(url: &str, token: &str) -> String {
    let v = serde_json::json!({
        "$schema": "https://opencode.ai/config.json",
        "mcp": {
            "servers": {
                "termshare": {
                    "type": "remote",
                    "url": url,
                    "headers": { "Authorization": format!("Bearer {token}") }
                }
            }
        }
    });
    serde_json::to_string_pretty(&v).unwrap_or_default()
}

pub fn opencode_cli(url: &str, token: &str) -> String {
    format!("opencode mcp add termshare --url \"{url}\" --header \"Authorization=Bearer {token}\"")
}

pub fn mcp_servers_json(name: &str, url: &str, token: &str) -> String {
    let v = serde_json::json!({
        "mcpServers": {
            name: {
                "type": "http",
                "url": url,
                "headers": { "Authorization": format!("Bearer {token}") }
            }
        }
    });
    serde_json::to_string_pretty(&v).unwrap_or_default()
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
        // A click anywhere drops approval keyboard focus; clicking a card's header
        // below re-arms it for that card only.
        if ctx.input(|i| i.pointer.any_click()) {
            self.approval_focus = None;
        }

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
        let activity: Vec<LogEntry> = self.hub.activity.lock().unwrap().clone();
        let pending_all: Vec<(u32, Option<u32>, String, String, Class)> = self
            .hub
            .pending
            .lock()
            .unwrap()
            .iter()
            .map(|p| (p.id, p.session, p.agent.clone(), p.what.clone(), p.class.clone()))
            .collect();
        if self.approval_focus.is_some_and(|fid| !pending_all.iter().any(|(id, ..)| *id == fid)) {
            self.approval_focus = None;
        }
        let paused = self.hub.paused.load(Ordering::SeqCst);

        // --- banners: crash notice, transient toast ---
        if self.crashed {
            egui::Panel::top("crash")
                .frame(Frame::new().fill(Color32::from_rgb(0x4A, 0x1F, 0x1B)).inner_margin(Margin::symmetric(16, 6)))
                .show(ui, |ui| {
                    ui.horizontal(|ui| {
                        ui.label(small("termshare closed unexpectedly last time. A crash report was saved.", ERROR));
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
                .frame(Frame::new().fill(HIGHEST).inner_margin(Margin::symmetric(16, 6)))
                .show(ui, |ui| {
                    ui.label(small(msg.clone(), ON));
                });
            ctx.request_repaint_after(Duration::from_secs(1));
        }

        // --- connect bar ---
        egui::Panel::top("connect")
            .frame(Frame::new().fill(BG).inner_margin(Margin::symmetric(16, 8)))
            .show(ui, |ui| {
                ui.horizontal(|ui| {
                    ui.add(egui::Image::new(&self.logo).fit_to_exact_size(Vec2::splat(30.0)));
                    let input_w = (ui.available_width() - 380.0).max(180.0);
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
                                self.select(s.id);
                                self.ssh_input.clear();
                                self.error.clear();
                            }
                            Err(e) => self.error = e.to_string(),
                        }
                    }
                    if secondary_btn(ui, "Local shell", false).clicked() {
                        match self.hub.spawn(None, false) {
                            Ok(s) => self.select(s.id),
                            Err(e) => self.error = e.to_string(),
                        }
                    }
                    let mut open_host: Option<String> = None;
                    let mut forget: Option<usize> = None;
                    ui.menu_button("Hosts ▾", |ui| {
                        let hosts = self.hub.settings.lock().unwrap().hosts.clone();
                        if hosts.is_empty() {
                            ui.label(small("No saved hosts yet.", ON_VAR));
                        }
                        for (i, h) in hosts.iter().enumerate() {
                            ui.horizontal(|ui| {
                                if ui.button(&h.name).on_hover_text(format!("ssh {}", h.args)).clicked() {
                                    open_host = Some(h.args.clone());
                                    ui.close();
                                }
                                if ui.small_button("✕").on_hover_text("Forget this host").clicked() {
                                    forget = Some(i);
                                }
                            });
                        }
                        ui.separator();
                        let can_save = !self.ssh_input.trim().is_empty();
                        if ui.add_enabled(can_save, egui::Button::new("Save current as host")).clicked() {
                            let args = self.ssh_input.trim().to_string();
                            let name = args.split_whitespace().find(|w| !w.starts_with('-')).unwrap_or(&args).to_string();
                            self.hub.update_settings(|st| {
                                if !st.hosts.iter().any(|h| h.args == args) {
                                    st.hosts.push(crate::settings::SavedHost { name, args });
                                }
                            });
                            ui.close();
                        }
                        if ui.button("Import from ~/.ssh/config").clicked() {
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
                            ui.close();
                        }
                    });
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
                    if secondary_btn(ui, "⚙", false).on_hover_text("Settings").clicked() {
                        self.show_settings = true;
                        self.recordings = list_recordings();
                    }
                });
                if !self.error.is_empty() {
                    ui.label(small(self.error.clone(), ERROR));
                }
            });

        // --- right sidebar: AI / MCP hub ---
        let mut do_export_json = false;
        let mut do_export_md = false;
        egui::Panel::right("side")
            .exact_size(340.0)
            .frame(Frame::new().fill(LOW).inner_margin(Margin::same(16)))
            .show(ui, |ui| {
                let hub = self.hub.clone();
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
                if !pending_all.is_empty() {
                    ui.horizontal(|ui| {
                        pill(ui, ERROR, &format!("{} pending approval{}", pending_all.len(), if pending_all.len() == 1 { "" } else { "s" }), ERROR);
                    });
                }
                ui.add_space(4.0);
                if connect_button(ui, "Connect AI agent").clicked() {
                    self.show_connect = true;
                    self.confirm_regen = false;
                    self.conn_test_started = None;
                }
                let pause_label = if paused { "▶  Resume AI access" } else { "⏸  Pause AI" };
                let pause_resp = if paused { primary_btn(ui, pause_label, true) } else { secondary_btn(ui, pause_label, true) };
                if pause_resp.on_hover_text("Instantly refuses every AI tool call until resumed").clicked() {
                    hub.paused.store(!paused, Ordering::SeqCst);
                    hub.log(Source::System, "you", 0, if paused { "resumed AI access" } else { "paused AI access" });
                }
                if paused {
                    ui.label(small("AI access is paused: all tool calls are being refused.", TERTIARY));
                }
                ui.add_space(4.0);

                egui::ScrollArea::vertical().auto_shrink([false, false]).show(ui, |ui| {
                    // ---- approvals ----
                    ui.label(
                        RichText::new(if pending_all.is_empty() { "Approvals".to_string() } else { format!("Approvals ({})", pending_all.len()) })
                            .strong()
                            .size(14.0),
                    );
                    let mut req = hub.require_approval.load(Ordering::SeqCst);
                    if ui.checkbox(&mut req, "Require my approval for AI actions").changed() {
                        hub.set_require_approval(req);
                    }
                    if pending_all.is_empty() {
                        ui.label(small("No approvals waiting.", ON_VAR));
                    }
                    for (id, sess, agent, what, class) in pending_all.clone() {
                        let mut decision: Option<Decision> = None;
                        let mut focus_resp: Option<egui::Response> = None;
                        let mut card_rect: Option<Rect> = None;
                        let dangerous = matches!(class, Class::Dangerous(_));
                        let color = agent_color(&agent);
                        let stroke = if dangerous { ERROR } else { color };
                        ui.push_id(("approval", id), |ui| {
                            let frame = Frame::new()
                                .fill(CONT)
                                .stroke(Stroke::new(1.0, stroke))
                                .corner_radius(CornerRadius::same(12))
                                .inner_margin(Margin::same(12))
                                .show(ui, |ui| {
                                    ui.set_width(ui.available_width());
                                    let head = ui.horizontal(|ui| {
                                        dot(ui, color);
                                        ui.label(small(shorten(&agent, 20), ON).strong());
                                        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                                            let (label, col) = match &class {
                                                Class::ReadOnly => ("Read-only".to_string(), SUCCESS),
                                                Class::Normal => ("Normal".to_string(), TERTIARY),
                                                Class::Dangerous(why) => (format!("Dangerous · {why}"), ERROR),
                                            };
                                            pill(ui, col, &label, col);
                                        });
                                    });
                                    let fr = ui
                                        .interact(head.response.rect, ui.scope_id().with("focus"), Sense::click())
                                        .on_hover_text("Click to focus this card: Enter = Allow once, Esc = Deny");
                                    if fr.clicked() {
                                        fr.request_focus();
                                        self.approval_focus = Some(id);
                                    }
                                    let focused_now = self.approval_focus == Some(id) || ui.memory(|m| m.has_focus(fr.id));
                                    focus_resp = Some(fr);
                                    let target = match sess {
                                        Some(i) => match hub.get(i) {
                                            Some(s) => format!("session #{} · {}", s.id, shorten(&s.name(), 26)),
                                            None => format!("session #{i} (closed)"),
                                        },
                                        None => "new connection".to_string(),
                                    };
                                    ui.label(small(format!("Target: {target}"), ON_VAR));
                                    Frame::new()
                                        .fill(LOWEST)
                                        .corner_radius(CornerRadius::same(6))
                                        .inner_margin(Margin::same(8))
                                        .show(ui, |ui| {
                                            ui.set_width(ui.available_width());
                                            ui.add(egui::Label::new(mono(what.clone())).wrap());
                                        });
                                    match &class {
                                        Class::ReadOnly => ui.label(small("Risk: Read-only — only inspects state.", SUCCESS)),
                                        Class::Normal => ui.label(small("Risk: Normal — changes state and needs your OK.", TERTIARY)),
                                        Class::Dangerous(why) => ui.label(small(format!("Risk: Dangerous — {why}"), ERROR)),
                                    };
                                    if focused_now {
                                        ui.label(small("Card focused: Enter = Allow once · Esc = Deny", PRIMARY));
                                    }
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
                            card_rect = Some(frame.response.rect);
                        });
                        let focused = self.approval_focus == Some(id)
                            || focus_resp.as_ref().is_some_and(|r| ui.memory(|m| m.has_focus(r.id)));
                        if focused {
                            if ui.input(|i| i.key_pressed(Key::Enter)) {
                                decision = Some(Decision::Once);
                            }
                            if ui.input(|i| i.key_pressed(Key::Escape)) {
                                decision = Some(Decision::Deny);
                            }
                            if let Some(r) = card_rect {
                                ui.painter().rect_stroke(r.expand(1.5), CornerRadius::same(12), Stroke::new(1.5, ACCENT), egui::StrokeKind::Outside);
                            }
                        }
                        if let Some(d) = decision {
                            self.approval_focus = None;
                            hub.resolve(id, d);
                        }
                        ui.add_space(4.0);
                    }

                    ui.separator();

                    // ---- per-session AI control ----
                    ui.label(RichText::new("Session AI control").strong().size(14.0));
                    if let Some(s) = hub.sessions().iter().find(|s| self.selected == Some(s.id)).cloned() {
                        ui.label(small(format!("Session #{} · {}", s.id, shorten(&s.name(), 28)), ON_VAR));
                        if let Some(m) = session_mode_control(ui, s.mode()) {
                            set_session_mode(&hub, &s, m);
                        }
                        ui.label(small(mode_description(s.mode()), ON_VAR));
                    } else {
                        ui.label(small("No active session. Open a local shell or connect to a host.", ON_VAR));
                    }

                    ui.separator();

                    // ---- connected agents ----
                    let clients = hub.client_snapshot();
                    ui.horizontal(|ui| {
                        ui.label(RichText::new("Connected agents").strong().size(14.0));
                        ui.label(small(format!("{} live", clients.len()), ON_VAR));
                    });
                    if clients.is_empty() {
                        ui.label(small("No agents connected yet. Use Connect AI agent above.", ON_VAR));
                    }
                    for (sid, info) in &clients {
                        let col = agent_color(&info.name);
                        let mut toggle_pause: Option<bool> = None;
                        let mut disconnect = false;
                        card(ui, if info.paused { TERTIARY } else { col }, |ui| {
                            ui.horizontal(|ui| {
                                dot(ui, col);
                                ui.label(small(shorten(&info.name, 24), ON).strong());
                                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                                    if info.paused {
                                        pill(ui, TERTIARY, "Paused", TERTIARY);
                                    } else {
                                        ui.label(small(format!("{} call{}", info.calls, if info.calls == 1 { "" } else { "s" }), ON_VAR));
                                    }
                                });
                            });
                            let ago = info.last_seen.elapsed().as_secs();
                            ui.label(small(
                                format!("first seen {} · last call {} ({ago}s ago)", info.first_seen_text, info.last_seen_text),
                                ON_VAR,
                            ));
                            let touched = if info.sessions.is_empty() {
                                "no sessions touched yet".to_string()
                            } else {
                                format!("sessions {}", info.sessions.iter().map(|i| format!("#{i}")).collect::<Vec<_>>().join(", "))
                            };
                            ui.label(small(touched, ON_VAR));
                            ui.horizontal(|ui| {
                                if ui.small_button(if info.paused { "Resume" } else { "Pause" }).clicked() {
                                    toggle_pause = Some(!info.paused);
                                }
                                if ui
                                    .small_button("Disconnect")
                                    .on_hover_text("Refuse this agent's session id until it reconnects")
                                    .clicked()
                                {
                                    disconnect = true;
                                }
                            });
                        });
                        if let Some(p) = toggle_pause {
                            hub.set_client_paused(sid, p);
                            hub.log(Source::System, "you", 0, format!("{} agent {}", if p { "paused" } else { "resumed" }, info.name));
                        }
                        if disconnect {
                            hub.revoke_client(sid);
                            self.toast(format!("Disconnected {}; it must reconnect", info.name));
                        }
                    }

                    ui.separator();

                    // ---- activity timeline ----
                    ui.horizontal(|ui| {
                        ui.label(RichText::new("Activity").strong().size(14.0));
                        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                            if ui.small_button("Runbook .md").on_hover_text("Export Markdown runbook (who ran what, exit status)").clicked() {
                                do_export_md = true;
                            }
                            if ui.small_button("JSONL").on_hover_text("Export the full audit log (JSON lines)").clicked() {
                                do_export_json = true;
                            }
                        });
                    });
                    let mut agents: Vec<String> = activity.iter().map(|e| e.agent.clone()).collect();
                    agents.sort();
                    agents.dedup();
                    let mut sess_ids: Vec<u32> = activity.iter().map(|e| e.session).filter(|n| *n > 0).collect();
                    sess_ids.sort_unstable();
                    sess_ids.dedup();
                    ui.horizontal_wrapped(|ui| {
                        egui::ComboBox::from_id_salt("act_agent")
                            .selected_text(self.act_agent.clone().unwrap_or_else(|| "All agents".into()))
                            .width(98.0)
                            .show_ui(ui, |ui| {
                                ui.selectable_value(&mut self.act_agent, None, "All agents");
                                for a in &agents {
                                    ui.selectable_value(&mut self.act_agent, Some(a.clone()), a);
                                }
                            });
                        egui::ComboBox::from_id_salt("act_session")
                            .selected_text(self.act_session.map(|s| format!("#{s}")).unwrap_or_else(|| "All sessions".into()))
                            .width(96.0)
                            .show_ui(ui, |ui| {
                                ui.selectable_value(&mut self.act_session, None, "All sessions");
                                for s in &sess_ids {
                                    ui.selectable_value(&mut self.act_session, Some(*s), format!("#{s}"));
                                }
                            });
                        egui::ComboBox::from_id_salt("act_status")
                            .selected_text(match self.act_status {
                                ActivityStatus::All => "All statuses",
                                ActivityStatus::Ok => "Exit 0",
                                ActivityStatus::Failed => "Non-zero exit",
                                ActivityStatus::Other => "Other / none",
                            })
                            .width(100.0)
                            .show_ui(ui, |ui| {
                                ui.selectable_value(&mut self.act_status, ActivityStatus::All, "All statuses");
                                ui.selectable_value(&mut self.act_status, ActivityStatus::Ok, "Exit 0");
                                ui.selectable_value(&mut self.act_status, ActivityStatus::Failed, "Non-zero exit");
                                ui.selectable_value(&mut self.act_status, ActivityStatus::Other, "Other / none");
                            });
                    });
                    let filter = ActivityFilter { agent: self.act_agent.clone(), session: self.act_session, status: self.act_status };
                    let shown_count = activity.iter().filter(|e| activity_matches(&filter, e)).count();
                    ui.label(small(format!("Showing {shown_count} of {} events", activity.len()), ON_VAR));
                    if activity.is_empty() {
                        ui.label(small("No activity yet. Agent commands and input appear here.", ON_VAR));
                    }
                    for (idx, e) in activity.iter().enumerate() {
                        if !activity_matches(&filter, e) {
                            continue;
                        }
                        let color = agent_color(&e.agent);
                        let tag = match (e.source, e.session) {
                            (Source::Ai, n) => format!("[{} #{n}]", shorten(&e.agent, 16)),
                            (Source::System, 0) => format!("[{}]", shorten(&e.agent, 16)),
                            (Source::System, n) => format!("[{} #{n}]", shorten(&e.agent, 16)),
                        };
                        let long = e.text.lines().count() > 4 || e.text.chars().count() > 240;
                        let expanded = self.expanded_activity.contains(&idx);
                        let shown = if long && !expanded { truncate_output(&e.text, 4, 240) } else { e.text.clone() };
                        let mut toggle = false;
                        card(ui, OUTLINE_VAR, |ui| {
                            ui.horizontal(|ui| {
                                dot(ui, color);
                                ui.label(mono(tag.clone()).color(color));
                                ui.with_layout(Layout::right_to_left(Align::Center), |ui| match &e.status {
                                    Some(s) if s == "exit 0" => ui.label(small(s.clone(), SUCCESS)),
                                    Some(s) => ui.label(small(s.clone(), TERTIARY)),
                                    None => ui.label(small(e.time.clone(), ON_VAR)),
                                });
                            });
                            ui.add(egui::Label::new(mono(shown).color(ON_VAR)).wrap());
                            if long {
                                let label = if expanded { "Show less".to_string() } else { format!("Show all ({} lines)", e.text.lines().count()) };
                                if ui.small_button(label).clicked() {
                                    toggle = true;
                                }
                            }
                        });
                        if toggle {
                            if expanded {
                                self.expanded_activity.remove(&idx);
                            } else {
                                self.expanded_activity.insert(idx);
                            }
                        }
                    }
                });
            });
        if do_export_json {
            self.export_activity();
        }
        if do_export_md {
            self.export_runbook();
        }

        // --- session tabs + active-session toolbar (left column) ---
        egui::Panel::top("tabs")
            .frame(Frame::new().fill(LOW).inner_margin(Margin::symmetric(12, 6)))
            .show(ui, |ui| {
                let mut close = None;
                let mut pick = None;
                let mut stop_id = None;
                let mut commit_rename: Option<(u32, String)> = None;
                ui.horizontal_wrapped(|ui| {
                    for s in &sessions {
                        let alive = s.alive.load(Ordering::SeqCst);
                        let selected = self.selected == Some(s.id);
                        let in_other = self.other == Some(s.id);
                        let mode = s.mode();
                        let pending_here = pending_all.iter().filter(|(_, sess, _, _, _)| *sess == Some(s.id)).count();
                        let run = s.running();
                        let (fill, stroke, text_col) = if selected {
                            (HIGH, OUTLINE_VAR, ON)
                        } else if in_other {
                            (LOW, OUTLINE_VAR, ON)
                        } else {
                            (Color32::TRANSPARENT, Color32::TRANSPARENT, ON_VAR)
                        };
                        let tab = Frame::new()
                            .fill(fill)
                            .stroke(Stroke::new(1.0, stroke))
                            .corner_radius(CornerRadius::same(6))
                            .inner_margin(Margin::symmetric(10, 4))
                            .show(ui, |ui| {
                                ui.vertical(|ui| {
                                    ui.horizontal(|ui| {
                                        dot(ui, if alive { SUCCESS } else { OUTLINE });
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
                                                    egui::Label::new(mono(format!("{} {}", s.id, shorten(&s.name(), 24))).color(text_col))
                                                        .sense(Sense::click()),
                                                )
                                                .on_hover_text(format!("{}\nDouble-click to rename", s.name()));
                                            if lbl.double_clicked() {
                                                self.renaming = Some((s.id, s.name()));
                                            } else if lbl.clicked() {
                                                pick = Some(s.id);
                                            }
                                        }
                                        if mode != SessionMode::Private {
                                            ui.label(small(mode_chip(mode), PRIMARY)).on_hover_text(mode_description(mode));
                                        }
                                        if s.ai_typing.load(Ordering::SeqCst) {
                                            let who = s.typing_agent.lock().unwrap().clone();
                                            let col = agent_color(if who.is_empty() { "AI" } else { &who });
                                            pill(ui, col, "AI is typing…", col);
                                        }
                                        if pending_here > 0 {
                                            pill(
                                                ui,
                                                ERROR,
                                                &format!("{pending_here} approval{}", if pending_here == 1 { "" } else { "s" }),
                                                ERROR,
                                            );
                                        }
                                        if ui.add(egui::Label::new(small("✕", OUTLINE)).sense(Sense::click())).clicked() {
                                            close = Some(s.id);
                                        }
                                    });
                                    if let Some(r) = &run {
                                        let col = agent_color(&r.agent);
                                        ui.horizontal(|ui| {
                                            dot(ui, col);
                                            let cmd = r.cmd.lines().next().unwrap_or("");
                                            ui.label(small(format!("{} running: {}", shorten(&r.agent, 14), shorten(cmd, 22)), ON));
                                            ui.label(mono(fmt_elapsed(r.started.elapsed())).color(col));
                                            if ui
                                                .small_button("Stop")
                                                .on_hover_text("Send Ctrl-C to stop this command")
                                                .clicked()
                                            {
                                                stop_id = Some(s.id);
                                            }
                                        });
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
                    }
                });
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
                if let Some(id) = stop_id
                    && let Some(s) = self.hub.get(id)
                {
                    self.hub.stop_agent(&s);
                }
                if let Some(cur) = self.current() {
                    ui.add_space(2.0);
                    ui.horizontal_wrapped(|ui| {
                        if let Some(m) = session_mode_control(ui, cur.mode()) {
                            set_session_mode(&self.hub, &cur, m);
                        }
                        if cur.ai_waiting.load(Ordering::SeqCst) {
                            pill(ui, TERTIARY, "AI waiting for you to stop typing", TERTIARY);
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
                        if !cur.alive.load(Ordering::SeqCst) && secondary_btn(ui, "Reconnect", false).clicked() {
                            self.hub.reconnect(cur.id);
                        }
                    });
                }
            });

        // --- status footer ---
        let cur = self.current();
        egui::Panel::bottom("footer")
            .frame(Frame::new().fill(LOW).inner_margin(Margin::symmetric(16, 4)))
            .show(ui, |ui| {
                ui.horizontal(|ui| {
                    if let Some(s) = &cur {
                        ui.label(mono(s.name()).color(ON_VAR));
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
                        ui.painter().rect_stroke(active_rect.expand(3.0), 4.0, Stroke::new(1.0, ACCENT.linear_multiply(0.6)), egui::StrokeKind::Outside);
                        if (click_a && self.active_second) || (click_b && !self.active_second) {
                            std::mem::swap(&mut self.selected, &mut self.other);
                            self.active_second = !self.active_second;
                            self.sel = None;
                        }
                        ui.allocate_rect(full, Sense::hover());
                    }
                }
            });

        // --- "Connect AI agent" wizard ---
        if self.show_connect {
            let mut open = true;
            let mut regen = false;
            let hub = self.hub.clone();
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
            let token = hub.token.lock().unwrap().clone();
            let masked = mask_token(&token);
            let clients = hub.client_snapshot();
            let has_cur = self.current().is_some();
            let cur_label = self
                .current()
                .map(|c| format!("Only session {}", c.id))
                .unwrap_or_else(|| "Only current session".to_string());
            egui::Window::new("Connect an AI agent")
                .open(&mut open)
                .collapsible(false)
                .resizable(false)
                .anchor(egui::Align2::CENTER_CENTER, [0.0, 0.0])
                .min_width(560.0)
                .max_width(560.0)
                .frame(
                    Frame::new()
                        .fill(CONT)
                        .stroke(Stroke::new(1.0, OUTLINE_VAR))
                        .corner_radius(CornerRadius::same(12))
                        .inner_margin(Margin::same(16)),
                )
                .show(&ctx, |ui| {
                    ui.set_width(ui.available_width());
                    let screen_h = ctx.input(|i| i.viewport().inner_rect.map(|r| r.height()).unwrap_or(720.0));
                    let list_h = (screen_h - 360.0).clamp(80.0, 300.0);
                    ui.label(small(
                        "Connect an external AI agent (Claude Code, Codex, OpenCode or any MCP client). The agent can then see and control the sessions you share.",
                        ON_VAR,
                    ));
                    ui.add_space(6.0);
                    ui.horizontal(|ui| {
                        ui.label(small("Scope", ON_VAR));
                        ui.selectable_value(&mut self.conn_scope, 0, "All shared sessions");
                        ui.add_enabled_ui(has_cur, |ui| {
                            ui.selectable_value(&mut self.conn_scope, 1, cur_label.clone());
                        });
                    });
                    if scoped_session.is_some() {
                        ui.label(small(
                            "This endpoint controls only that session, so an agent can join mid-way without knowing ids. The session becomes shared while this scope is selected.",
                            TERTIARY,
                        ));
                    } else {
                        ui.label(small(
                            "Agents see only sessions whose AI mode is shared (Read-only, Type-only or Auto). Set it in the session toolbar or sidebar.",
                            ON_VAR,
                        ));
                    }
                    ui.add_space(6.0);
                    ui.horizontal_wrapped(|ui| {
                        for (tab, label) in [
                            (ConnTab::Claude, "Claude Code"),
                            (ConnTab::Codex, "Codex"),
                            (ConnTab::OpenCode, "OpenCode"),
                            (ConnTab::Other, "Other"),
                        ] {
                            ui.selectable_value(&mut self.conn_tab, tab, label);
                        }
                    });
                    ui.separator();
                    egui::ScrollArea::vertical()
                        .max_height(list_h)
                        .min_scrolled_height(list_h)
                        .auto_shrink([false, false])
                        .show(ui, |ui| {
                        snippet(ui, "url", "Endpoint", &url, &url, &mut self.copied);
                        ui.label(small("Token is masked on screen; Copy puts the real value on your clipboard.", ON_VAR));
                        ui.add_space(4.0);
                        match self.conn_tab {
                            ConnTab::Claude => {
                                ui.label(small("Claude Code — run this command:", ON_VAR));
                                let full = claude_mcp_command(&url, &token);
                                let shown = claude_mcp_command(&url, &masked);
                                snippet(ui, "cc_cmd", "claude mcp add (verified with Claude Code 2.1.339)", &shown, &full, &mut self.copied);
                                ui.label(small(
                                    "Adds an HTTP MCP server with the Authorization header. Docs: docs.claude.com/en/docs/claude-code/mcp",
                                    ON_VAR,
                                ));
                            }
                            ConnTab::Codex => {
                                ui.label(small("Codex — add this to ~/.codex/config.toml:", ON_VAR));
                                let full = codex_toml(&url, &token);
                                let shown = codex_toml(&url, &masked);
                                snippet(ui, "cx_toml", "config.toml — static Authorization header", &shown, &full, &mut self.copied);
                                ui.add_space(4.0);
                                ui.label(small("Or keep the token in an environment variable:", ON_VAR));
                                let env_toml = codex_env_toml(&url);
                                snippet(ui, "cx_env_toml", "config.toml — bearer_token_env_var", &env_toml, &env_toml, &mut self.copied);
                                ui.add_space(4.0);
                                let ex_full = codex_env_export(&token);
                                let ex_shown = codex_env_export(&masked);
                                snippet(ui, "cx_env", "PowerShell — set the token for this session", &ex_shown, &ex_full, &mut self.copied);
                                ui.label(small(
                                    "bash/zsh: export TERMSHARE_TOKEN=\"<token>\". Verified with codex-cli 0.174.0. Docs: learn.chatgpt.com/docs/extend/mcp",
                                    ON_VAR,
                                ));
                            }
                            ConnTab::OpenCode => {
                                ui.label(small("OpenCode — save as opencode.json in your project (or the global config):", ON_VAR));
                                let full = opencode_config(&url, &token);
                                let shown = opencode_config(&url, &masked);
                                snippet(ui, "oc_json", "opencode.json — OpenCode v2 schema (tested with opencode 2.4.6)", &shown, &full, &mut self.copied);
                                ui.add_space(4.0);
                                ui.label(small("Or add it with the CLI:", ON_VAR));
                                let cli_full = opencode_cli(&url, &token);
                                let cli_shown = opencode_cli(&url, &masked);
                                snippet(ui, "oc_cli", "opencode mcp add", &cli_shown, &cli_full, &mut self.copied);
                                ui.label(small(
                                    "OpenCode v2 nests servers under mcp.servers (v1 used mcp.<name>). Docs: dev.opencode.ai/docs/mcp-servers/",
                                    ON_VAR,
                                ));
                            }
                            ConnTab::Other => {
                                ui.label(small("Other MCP clients — JSON config (field names vary slightly by client):", ON_VAR));
                                let full = mcp_servers_json(&name, &url, &token);
                                let shown = mcp_servers_json(&name, &url, &masked);
                                snippet(ui, "oth_json", "MCP servers JSON", &shown, &full, &mut self.copied);
                                ui.add_space(4.0);
                                snippet(
                                    ui,
                                    "oth_hdr",
                                    "Authorization header",
                                    &format!("Authorization: Bearer {masked}"),
                                    &format!("Authorization: Bearer {token}"),
                                    &mut self.copied,
                                );
                                ui.add_space(6.0);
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
                            }
                        }
                    });
                    ui.separator();
                    ui.horizontal_wrapped(|ui| {
                        if secondary_btn(ui, "Test connection", false).clicked() {
                            self.conn_test_started = Some(Instant::now());
                            ctx.request_repaint();
                        }
                        if !self.confirm_regen
                            && secondary_btn(ui, "Regenerate token", false)
                                .on_hover_text("Rotate the bearer token; connected agents will be refused until reconfigured")
                                .clicked()
                        {
                            self.confirm_regen = true;
                        }
                        if secondary_btn(ui, "Close", false).clicked() {
                            self.show_connect = false;
                        }
                    });
                    if !clients.is_empty() {
                        let names: Vec<String> = clients
                            .iter()
                            .map(|(_, c)| format!("{} ({} call{})", c.name, c.calls, if c.calls == 1 { "" } else { "s" }))
                            .collect();
                        ui.label(small(format!("Connected: {}", names.join(", ")), SUCCESS));
                    } else if let Some(t) = self.conn_test_started {
                        ui.label(small(
                            format!(
                                "Waiting for an agent to connect… Ask it to list termshare sessions (checking {}s)",
                                t.elapsed().as_secs()
                            ),
                            TERTIARY,
                        ));
                    } else {
                        ui.label(small("No agent connected yet. Use Test connection after configuring an agent.", ON_VAR));
                    }
                    if self.confirm_regen {
                        ui.add_space(4.0);
                        card(ui, ERROR, |ui| {
                            ui.label(small(
                                "Regenerate the token? Every connected agent will be refused until you paste the new token into its config.",
                                ERROR,
                            ));
                            ui.horizontal(|ui| {
                                if primary_btn(ui, "Confirm regenerate", false).clicked() {
                                    regen = true;
                                }
                                if secondary_btn(ui, "Cancel", false).clicked() {
                                    self.confirm_regen = false;
                                }
                            });
                        });
                    }
                });
            if regen {
                hub.rotate_token();
                self.confirm_regen = false;
                self.conn_test_started = None;
                self.toast("Token regenerated — connected agents must reconnect with the new token");
            }
            if !open {
                self.show_connect = false;
            }
        }

        self.settings_window(&ctx);
        self.replay_window(&ctx);
        let need_tick = self.show_connect
            || !self.hub.clients.lock().unwrap().is_empty()
            || self
                .hub
                .sessions()
                .iter()
                .any(|s| s.running.lock().unwrap().is_some() || s.ai_typing.load(Ordering::SeqCst));
        if need_tick {
            ctx.request_repaint_after(Duration::from_millis(500));
        }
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
        .fill(CONT)
        .stroke(Stroke::new(1.0, OUTLINE_VAR))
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
        let before = (st.font_size, st.port, st.auto_allow_readonly, st.close_to_tray, st.restore_sessions, st.auto_reconnect, st.record_sessions, st.notifications);
        let mut replay_pick: Option<std::path::PathBuf> = None;
        egui::Window::new("Settings")
            .open(&mut open)
            .collapsible(false)
            .resizable(true)
            .anchor(egui::Align2::CENTER_CENTER, [0.0, 0.0])
            .default_width(460.0)
            .vscroll(true)
            .frame(window_frame())
            .show(ctx, |ui| {
                ui.label(RichText::new("Terminal").strong());
                ui.horizontal(|ui| {
                    ui.label(small("Font size", ON_VAR));
                    ui.add(egui::Slider::new(&mut st.font_size, 10.0..=26.0).step_by(1.0));
                });
                ui.add_space(6.0);
                ui.label(RichText::new("AI access").strong());
                let mut manual = self.hub.manual_enter.load(Ordering::SeqCst);
                ui.horizontal(|ui| {
                    ui.label(small("New sessions: AI commands", ON_VAR));
                    let a = ui.selectable_value(&mut manual, false, "Run automatically");
                    let b = ui.selectable_value(&mut manual, true, "Type only: I press Enter");
                    if a.clicked() || b.clicked() {
                        self.hub.set_manual_enter(manual);
                    }
                });
                ui.label(small("Each open session has its own mode (Private / Read-only / Type-only / Auto) in its toolbar.", ON_VAR));
                let mut req = self.hub.require_approval.load(Ordering::SeqCst);
                if ui.checkbox(&mut req, "Require my approval for AI actions").changed() {
                    self.hub.set_require_approval(req);
                }
                ui.checkbox(&mut st.auto_allow_readonly, "Skip approval for clearly read-only commands (ls, df, cat…)");
                ui.label(small("Dangerous commands (rm -rf, dd, shutdown…) always ask, even when approval is off.", ON_VAR));
                ui.horizontal(|ui| {
                    ui.label(small("MCP port (restart to apply)", ON_VAR));
                    ui.add(egui::DragValue::new(&mut st.port).range(1024..=65000));
                });
                ui.add_space(6.0);
                ui.label(RichText::new("MCP connection").strong());
                let status = self.hub.mcp_status.lock().unwrap().clone();
                let token = self.hub.token.lock().unwrap().clone();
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
                if secondary_btn(ui, "More connection options…", true).clicked() {
                    self.show_connect = true;
                }
                ui.label(small("Each tab also has a join code: paste it into an AI that is already connected so it attaches to exactly that session.", ON_VAR));
                ui.add_space(6.0);
                ui.label(RichText::new("App").strong());
                ui.checkbox(&mut st.close_to_tray, "Closing the window keeps termshare running in the tray");
                ui.checkbox(&mut st.restore_sessions, "Reopen my sessions when termshare starts");
                ui.checkbox(&mut st.auto_reconnect, "Reconnect dropped ssh sessions automatically");
                ui.checkbox(&mut st.notifications, "Show a notification when an approval is waiting");
                ui.checkbox(&mut st.record_sessions, "Record new sessions (output only) for replay");
                ui.add_space(6.0);
                ui.horizontal(|ui| {
                    if secondary_btn(ui, "Open data folder", false).clicked() {
                        open_folder(&crate::settings::data_dir());
                    }
                    if secondary_btn(ui, "Crash log", false).clicked() {
                        reveal(&crate::settings::crash_log_path());
                    }
                });
                ui.add_space(8.0);
                ui.horizontal(|ui| {
                    ui.label(RichText::new("Recordings").strong());
                    if ui.small_button("Refresh").clicked() {
                        self.recordings = list_recordings();
                    }
                    if ui.small_button("Open folder").clicked() {
                        open_folder(&crate::hub::recordings_dir());
                    }
                });
                if self.recordings.is_empty() {
                    ui.label(small("No recordings yet. Turn on recording above, then open a session.", ON_VAR));
                }
                egui::ScrollArea::vertical().max_height(140.0).show(ui, |ui| {
                    for p in self.recordings.iter().take(40) {
                        let name = p.file_name().map(|n| n.to_string_lossy().to_string()).unwrap_or_default();
                        if ui.button(mono(name)).clicked() {
                            replay_pick = Some(p.clone());
                        }
                    }
                });
            });
        if let Some(p) = replay_pick {
            self.replay = Replay::load(&p);
            if self.replay.is_none() {
                self.toast("Could not read that recording");
            }
        }
        let after = (st.font_size, st.port, st.auto_allow_readonly, st.close_to_tray, st.restore_sessions, st.auto_reconnect, st.record_sessions, st.notifications);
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
                    ui.label(small(format!("{:.0}s / {:.0}s", r.t, r.total), ON_VAR));
                });
                ui.add_space(4.0);
                egui::ScrollArea::both().auto_shrink([false, false]).show(ui, |ui| {
                    let size = Vec2::new(r.size.0 as f32 * cw, r.size.1 as f32 * ch);
                    let (rect, _) = ui.allocate_exact_size(size, Sense::hover());
                    let painter = ui.painter_at(rect);
                    painter.rect_filled(rect, 0.0, LOWEST);
                    paint_cells(&painter, rect.min, r.parser.screen(), &self.font, cw, ch, None);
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
        let pane_clicked = resp.clicked() || resp.drag_started();
        if pane_clicked {
            resp.request_focus();
            self.approval_focus = None;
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
        paint_cells(&painter, origin, screen, &self.font, cw, ch, range);
        // gutter: rows touched by AI commands get a bar in that agent's colour
        let shared = s.shared.load(Ordering::SeqCst);
        {
            let marks = s.marks.lock().unwrap();
            let base = sb_len.saturating_sub(eff_scroll);
            let gp = ui.painter();
            for r in 0..srows {
                let abs = base + r as usize;
                if let Some(m) = marks
                    .iter()
                    .rev()
                    .find(|m| abs >= m.start && (abs < m.end || m.end <= m.start && abs == m.start))
                {
                    let y = origin.y + r as f32 * ch;
                    gp.rect_filled(
                        Rect::from_min_size(Pos2::new(origin.x - 6.0, y), Vec2::new(3.0, ch)),
                        1.0,
                        agent_color(&m.agent),
                    );
                }
            }
        }
        if shared {
            // Coloured border per agent: running agent, else typing agent, else the
            // agent that last touched this session.
            let typing = {
                let who = s.typing_agent.lock().unwrap().clone();
                if s.ai_typing.load(Ordering::SeqCst) && !who.is_empty() { Some(who) } else { None }
            };
            let agent = s
                .running()
                .map(|r| r.agent)
                .or(typing)
                .or_else(|| s.marks.lock().unwrap().last().map(|m| m.agent.clone()))
                .unwrap_or_else(|| "AI".to_string());
            painter.rect_stroke(
                rect.expand(1.5),
                2.0,
                Stroke::new(1.5, agent_color(&agent)),
                egui::StrokeKind::Outside,
            );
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
    use super::*;

    const TOK: &str = "0123456789abcdef0123456789abcdef";

    #[test]
    fn token_is_masked_and_never_shown_in_full() {
        let m = mask_token(TOK);
        assert_eq!(m, "012345…");
        assert!(!m.contains("6789abcdef"));
        assert!(mask_token("short").ends_with('…'));
    }

    #[test]
    fn claude_snippet_has_command_url_and_header() {
        let url = "http://127.0.0.1:47821/mcp";
        let full = claude_mcp_command(url, TOK);
        assert!(full.contains("claude mcp add --transport http termshare"));
        assert!(full.contains(url));
        assert!(full.contains(&format!("\"Authorization: Bearer {TOK}\"")));
        let shown = claude_mcp_command(url, &mask_token(TOK));
        assert!(!shown.contains(TOK) && shown.contains("012345…"));
    }

    #[test]
    fn codex_snippets_are_valid_toml_shapes_and_escape_values() {
        let url = "http://127.0.0.1:47821/mcp";
        let full = codex_toml(url, TOK);
        assert!(full.lines().any(|l| l == "[mcp_servers.termshare]"));
        assert!(full.contains(&format!("url = \"{url}\"")));
        assert!(full.contains(&format!("http_headers = {{ Authorization = \"Bearer {TOK}\" }}")));
        let env = codex_env_toml(url);
        assert!(env.contains("bearer_token_env_var = \"TERMSHARE_TOKEN\""));
        let ex = codex_env_export(TOK);
        assert_eq!(ex, format!("$env:TERMSHARE_TOKEN = \"{TOK}\""));
        // Quoting helper escapes backslash, quote and control characters.
        assert_eq!(toml_quote("a\"b\\c\n"), "\"a\\\"b\\\\c\\n\"");
        assert!(codex_toml(url, &mask_token(TOK)).contains("Bearer 012345…"));
        assert!(!codex_toml(url, &mask_token(TOK)).contains(TOK));
    }

    #[test]
    fn opencode_and_other_json_snippets_parse_and_match_schema() {
        let url = "http://127.0.0.1:47821/mcp/session/7";
        let full = opencode_config(url, TOK);
        let v: serde_json::Value = serde_json::from_str(&full).expect("valid OpenCode JSON");
        assert_eq!(v["$schema"], "https://opencode.ai/config.json");
        let srv = &v["mcp"]["servers"]["termshare"];
        assert_eq!(srv["type"], "remote");
        assert_eq!(srv["url"], url);
        assert_eq!(srv["headers"]["Authorization"], format!("Bearer {TOK}"));
        assert!(v["mcp"].get("termshare").is_none(), "must use the v2 mcp.servers layout");
        let shown = opencode_config(url, &mask_token(TOK));
        assert!(!shown.contains(TOK) && shown.contains("012345…"));
        let cli = opencode_cli(url, TOK);
        assert!(cli.starts_with("opencode mcp add termshare --url \""));
        assert!(cli.contains(&format!("\"Authorization=Bearer {TOK}\"")));

        let other = mcp_servers_json("termshare-session-7", url, TOK);
        let v: serde_json::Value = serde_json::from_str(&other).expect("valid mcpServers JSON");
        let srv = &v["mcpServers"]["termshare-session-7"];
        assert_eq!(srv["type"], "http");
        assert_eq!(srv["url"], url);
        assert_eq!(srv["headers"]["Authorization"], format!("Bearer {TOK}"));
        let other_shown = mcp_servers_json("termshare-session-7", url, &mask_token(TOK));
        assert!(!other_shown.contains(TOK));
    }

    #[test]
    fn agent_colours_are_stable_and_truncation_keeps_a_tail_marker() {
        assert_eq!(agent_color_index("Claude Code"), agent_color_index("Claude Code"));
        assert_eq!(agent_color("you"), PRIMARY);
        assert_ne!(agent_color("Claude Code"), agent_color("you"));
        let long = (1..=10).map(|i| format!("line{i}")).collect::<Vec<_>>().join("\n");
        let t = truncate_output(&long, 4, 1000);
        assert!(t.contains("line1") && t.contains("line4") && !t.contains("line5") && t.ends_with('…'));
        let wide = "x".repeat(300);
        assert_eq!(truncate_output(&wide, 4, 240).chars().count(), 241);
    }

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
