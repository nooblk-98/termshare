//! Native GUI: title bar, connect bar, session tabs, terminal view (rendered
//! from the vt100 screen), status footer, and the AI / MCP inspector sidebar.
//! Colours follow the dark Material-style tokens of the design mock.

use crate::hub::{
    ActivityFilter, ActivityStatus, Decision, Hub, LogEntry, Session, SessionMode, Source, activity_markdown, activity_matches,
};
use crate::icons::{self, Icon};
use crate::safety::Class;
use crate::settings::{SavedHost, grouped_hosts_with};
use eframe::egui::{
    self, Align, Align2, Color32, CornerRadius, FontId, Frame, Key, Layout, Margin, Pos2, Rect, RichText, Sense, Stroke, Vec2,
};
use std::sync::Arc;
use std::sync::atomic::Ordering;
use std::time::{Duration, Instant};

// ---- design tokens: warm neutral grays with one teal accent, switchable at runtime ----
#[derive(Clone, Copy)]
pub struct Pal {
    pub dark: bool,
    pub(crate) bg: Color32,
    pub(crate) lowest: Color32,
    pub(crate) low: Color32,
    pub(crate) cont: Color32,
    pub(crate) high: Color32,
    pub(crate) highest: Color32,
    pub(crate) on: Color32,
    pub(crate) on_var: Color32,
    pub(crate) outline: Color32,
    pub(crate) outline_var: Color32,
    pub(crate) primary: Color32,
    pub(crate) on_primary: Color32,
    pub(crate) accent: Color32,
    pub(crate) success: Color32,
    pub(crate) tertiary: Color32,
    pub(crate) error: Color32,
}

const fn c(hex: u32) -> Color32 {
    Color32::from_rgb((hex >> 16) as u8, (hex >> 8) as u8, hex as u8)
}

const LIGHT: Pal = Pal {
    dark: false,
    bg: c(0xE9E7E3),
    lowest: c(0xFFFEFC),
    low: c(0xF5F3F0),
    cont: c(0xF5F3F0),
    high: c(0xEBE8E3),
    highest: c(0xDFDBD4),
    on: c(0x1D1B18),
    on_var: c(0x6A655D),
    outline: c(0x9C968C),
    outline_var: c(0xD6D1C9),
    primary: c(0x1F6F6B),
    on_primary: c(0xFFFFFF),
    accent: c(0x1F6F6B),
    success: c(0x2E7D4F),
    tertiary: c(0xB06E12),
    error: c(0xB8402F),
};

const DARK: Pal = Pal {
    dark: true,
    bg: c(0x1A1918),
    lowest: c(0x111010),
    low: c(0x161514),
    cont: c(0x161514),
    high: c(0x252321),
    highest: c(0x35322F),
    on: c(0xE7E3DD),
    on_var: c(0xA6A097),
    outline: c(0x7C766D),
    outline_var: c(0x35322F),
    primary: c(0x5FB5AC),
    on_primary: c(0x0E1A19),
    accent: c(0x5FB5AC),
    success: c(0x4FAE7E),
    tertiary: c(0xD99A4E),
    error: c(0xE07A6B),
};

thread_local! {
    static PAL: std::cell::Cell<Pal> = const { std::cell::Cell::new(DARK) };
}

pub(crate) fn pal() -> Pal {
    PAL.with(|p| p.get())
}

fn set_pal(dark: bool) {
    PAL.with(|p| p.set(if dark { DARK } else { LIGHT }));
}

const DEF_FG: Color32 = Color32::from_rgb(0xE2, 0xE2, 0xE9);
const DEF_BG: Color32 = Color32::from_rgb(0x0C, 0x0E, 0x13);

// One small radius scale: small marks, controls, cards.
const R_SM: u8 = 4;
const R_CTRL: u8 = 6;
const R_CARD: u8 = 8;

// ---------- terminal colour themes + font presets (PR 3) ----------

#[derive(Clone, Copy)]
struct TerminalTheme {
    id: &'static str,
    name: &'static str,
    fg: Color32,
    bg: Color32,
    cursor: Color32,
    selection_bg: Color32,
    selection_fg: Color32,
    search_bg: Color32,
    search_current_bg: Color32,
    palette: [Color32; 16],
}

const fn rgb(r: u8, g: u8, b: u8) -> Color32 {
    Color32::from_rgb(r, g, b)
}

static THEMES: [TerminalTheme; 4] = [
    TerminalTheme {
        id: "harbor",
        name: "Harbor",
        fg: rgb(0xE7, 0xE3, 0xDD),
        bg: rgb(0x11, 0x10, 0x10),
        cursor: rgb(0xE7, 0xE3, 0xDD),
        selection_bg: rgb(0x2F, 0x4A, 0x47),
        selection_fg: Color32::WHITE,
        search_bg: rgb(0x52, 0x43, 0x1F),
        search_current_bg: rgb(0x92, 0x6B, 0x1D),
        palette: [
            rgb(0x24, 0x22, 0x20), rgb(0xE0, 0x7A, 0x6B), rgb(0x4F, 0xAE, 0x7E), rgb(0xD9, 0x9A, 0x4E),
            rgb(0x6C, 0x9F, 0xD4), rgb(0xC5, 0x8B, 0xD6), rgb(0x5F, 0xB5, 0xAC), rgb(0xD6, 0xD0, 0xC7),
            rgb(0x7C, 0x76, 0x6D), rgb(0xEE, 0x95, 0x86), rgb(0x6F, 0xC7, 0x97), rgb(0xE8, 0xB5, 0x6E),
            rgb(0x8D, 0xBB, 0xE8), rgb(0xD8, 0xA9, 0xE5), rgb(0x7F, 0xC9, 0xC0), rgb(0xFF, 0xFD, 0xF9),
        ],
    },
    TerminalTheme {
        id: "material-dark",
        name: "Material Dark",
        fg: DEF_FG,
        bg: DEF_BG,
        cursor: rgb(220, 220, 220),
        selection_bg: rgb(52, 92, 160),
        selection_fg: Color32::WHITE,
        search_bg: rgb(74, 72, 32),
        search_current_bg: rgb(148, 106, 26),
        palette: [
            rgb(0, 0, 0), rgb(205, 49, 49), rgb(13, 188, 121), rgb(229, 229, 16),
            rgb(36, 114, 200), rgb(188, 63, 188), rgb(17, 168, 205), rgb(229, 229, 229),
            rgb(102, 102, 102), rgb(241, 76, 76), rgb(35, 209, 139), rgb(245, 245, 67),
            rgb(59, 142, 234), rgb(214, 112, 214), rgb(41, 184, 219), rgb(255, 255, 255),
        ],
    },
    TerminalTheme {
        id: "paper-light",
        name: "Paper Light (default)",
        fg: rgb(0x1D, 0x1B, 0x18),
        bg: rgb(0xFF, 0xFE, 0xFC),
        cursor: rgb(0x1D, 0x1B, 0x18),
        selection_bg: rgb(0xBF, 0xDD, 0xD9),
        selection_fg: rgb(0x10, 0x1F, 0x1E),
        search_bg: rgb(0xFF, 0xE5, 0x8F),
        search_current_bg: rgb(0xFF, 0xB3, 0x00),
        palette: [
            rgb(0x1D, 0x1B, 0x18), rgb(0xB8, 0x40, 0x2F), rgb(0x2E, 0x7D, 0x4F), rgb(0x9A, 0x6B, 0x1C),
            rgb(0x23, 0x65, 0x8F), rgb(0x8E, 0x3A, 0x8E), rgb(0x1F, 0x6F, 0x6B), rgb(0x6A, 0x65, 0x5D),
            rgb(0x9C, 0x96, 0x8C), rgb(0xD0, 0x54, 0x42), rgb(0x3C, 0x99, 0x63), rgb(0xB5, 0x82, 0x26),
            rgb(0x2F, 0x7C, 0xAE), rgb(0xA8, 0x4F, 0xA8), rgb(0x2A, 0x85, 0x80), rgb(0x4A, 0x45, 0x3E),
        ],
    },
    TerminalTheme {
        id: "high-contrast",
        name: "High Contrast",
        fg: rgb(0xFF, 0xFF, 0xFF),
        bg: rgb(0x00, 0x00, 0x00),
        cursor: rgb(0xFF, 0xFF, 0xFF),
        selection_bg: rgb(0x33, 0x33, 0x33),
        selection_fg: rgb(0xFF, 0xFF, 0xFF),
        search_bg: rgb(0x5A, 0x4E, 0x23),
        search_current_bg: rgb(0x9A, 0x6B, 0x1C),
        palette: [
            rgb(0x00, 0x00, 0x00), rgb(0xFF, 0x5C, 0x5C), rgb(0x48, 0xFF, 0x8B), rgb(0xFF, 0xE1, 0x4D),
            rgb(0x4D, 0xC3, 0xFF), rgb(0xFF, 0x7A, 0xFF), rgb(0x4D, 0xFF, 0xFF), rgb(0xFF, 0xFF, 0xFF),
            rgb(0x80, 0x80, 0x80), rgb(0xFF, 0x5C, 0x5C), rgb(0x48, 0xFF, 0x8B), rgb(0xFF, 0xE1, 0x4D),
            rgb(0x4D, 0xC3, 0xFF), rgb(0xFF, 0x7A, 0xFF), rgb(0x4D, 0xFF, 0xFF), rgb(0xFF, 0xFF, 0xFF),
        ],
    },
];
fn theme_preset(id: &str) -> &'static TerminalTheme {
    THEMES.iter().find(|t| t.id == id).unwrap_or(&THEMES[0])
}

/// Terminal theme that matches the interface colour. When the interface switches,
/// a terminal theme from the default pair follows it; custom picks stay as chosen.
/// True when the quiet update banner must show for this phase.
fn update_banner_visible(phase: &crate::update::Phase, dismissed: &str) -> bool {
    use crate::update::Phase;
    match phase {
        Phase::Available { version, .. } | Phase::Ready { version, .. } => version != dismissed,
        Phase::Downloading { .. } | Phase::Installing { .. } | Phase::Installed { .. } => true,
        _ => false,
    }
}

fn paired_terminal_theme(ui_dark: bool, current: &str) -> Option<&'static str> {
    match (ui_dark, current) {
        (true, "paper-light") => Some("harbor"),
        (false, "harbor") => Some("paper-light"),
        _ => None,
    }
}

#[derive(Clone, Copy)]
struct FontPreset {
    id: &'static str,
    label: &'static str,
    /// Candidate file names tried in order; the first readable one is used and
    /// egui's built-in monospace family remains the fallback.
    candidates: &'static [&'static str],
}

static FONT_PRESETS: [FontPreset; 6] = [
    FontPreset { id: "cascadia-mono", label: "Cascadia Mono", candidates: &["CascadiaMono.ttf", "CascadiaCode.ttf", "consola.ttf"] },
    FontPreset { id: "red-hat-mono", label: "Red Hat Mono (bundled)", candidates: &[] },
    FontPreset { id: "consolas", label: "Consolas", candidates: &["consola.ttf", "CascadiaMono.ttf", "cour.ttf"] },
    FontPreset { id: "jetbrains-mono", label: "JetBrains Mono", candidates: &["JetBrainsMono-Regular.ttf", "JetBrainsMonoNL-Regular.ttf", "CascadiaMono.ttf", "consola.ttf"] },
    FontPreset { id: "dejavu-sans-mono", label: "DejaVu Sans Mono", candidates: &["DejaVuSansMono.ttf", "LiberationMono-Regular.ttf", "NotoSansMono-Regular.ttf"] },
    FontPreset { id: "system", label: "System monospace", candidates: &[] },
];

fn font_preset(id: &str) -> FontPreset {
    *FONT_PRESETS.iter().find(|f| f.id == id).unwrap_or(&FONT_PRESETS[0])
}

const NARROW_WINDOW_WIDTH: f32 = 1000.0;

/// Maximum right-panel width at a given window width: leaves room for the
/// 220px hosts sidebar and 260px of terminal, clamped to the user range.
fn panel_max_width(window_width: f32) -> f32 {
    (window_width - 220.0 - 260.0).clamp(280.0, 560.0)
}

fn search_shortcut_mods() -> egui::Modifiers {
    egui::Modifiers::CTRL | egui::Modifiers::SHIFT
}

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

#[derive(Clone, Copy, PartialEq, Eq)]
enum RightTab {
    Overview,
    Agents,
    Approvals,
    Activity,
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum SettingsSection {
    Appearance,
    AiAccess,
    Mcp,
    App,
    Recordings,
    Credits,
    About,
}

impl SettingsSection {
    const ALL: [SettingsSection; 7] = [
        SettingsSection::Appearance,
        SettingsSection::AiAccess,
        SettingsSection::Mcp,
        SettingsSection::App,
        SettingsSection::Recordings,
        SettingsSection::Credits,
        SettingsSection::About,
    ];

    fn label(self) -> &'static str {
        match self {
            SettingsSection::Appearance => "Appearance",
            SettingsSection::AiAccess => "AI & approvals",
            SettingsSection::Mcp => "MCP & agents",
            SettingsSection::App => "App & sessions",
            SettingsSection::Recordings => "Recordings",
            SettingsSection::Credits => "Credits & version",
            SettingsSection::About => "About & diagnostics",
        }
    }

    fn subtitle(self) -> &'static str {
        match self {
            SettingsSection::Appearance => "Choose the interface colour, terminal theme and font.",
            SettingsSection::AiAccess => "Control what AI agents may do and when they need your approval.",
            SettingsSection::Mcp => "Connection details for AI agents that use termshare over MCP.",
            SettingsSection::App => "Window behaviour, startup and session restore.",
            SettingsSection::Recordings => "Record session output and replay it later.",
            SettingsSection::Credits => "App version, developer credits and project links.",
            SettingsSection::About => "File locations, updates, diagnostics and keyboard shortcuts.",
        }
    }

    fn icon(self) -> Icon {
        match self {
            SettingsSection::Appearance => Icon::Palette,
            SettingsSection::AiAccess => Icon::Bolt,
            SettingsSection::Mcp => Icon::Link,
            SettingsSection::App => Icon::Computer,
            SettingsSection::Recordings => Icon::VideoCamera,
            SettingsSection::Credits => Icon::Bookmark,
            SettingsSection::About => Icon::InfoCircle,
        }
    }
}

#[derive(Clone, Debug)]
enum HostDialog {
    Add { name: String, args: String, group: String },
    Edit { idx: usize, name: String, args: String, group: String },
    Rename { idx: usize, name: String },
    Group { idx: usize, group: String },
    Delete { idx: usize, name: String },
    NewGroup { name: String },
    RenameGroup { from: String, name: String },
    DeleteGroup { name: String },
}

// ---------- terminal search / links / paste helpers (PR 3) ----------

#[derive(Clone, Debug, PartialEq, Eq)]
struct SearchHit {
    /// Absolute row from the oldest scrollback row (visible rows follow scrollback rows).
    row: usize,
    start: u16,
    end: u16,
}

#[derive(Clone, Debug)]
struct PasteConfirm {
    session: u32,
    text: String,
}

fn find_matches_in_text(line: &str, query: &str) -> Vec<(u16, u16)> {
    if query.is_empty() {
        return vec![];
    }
    let hay: Vec<char> = line.chars().map(|c| c.to_ascii_lowercase()).collect();
    let needle: Vec<char> = query.chars().map(|c| c.to_ascii_lowercase()).collect();
    let mut out = Vec::new();
    if needle.len() > hay.len() {
        return out;
    }
    let mut i = 0usize;
    while i + needle.len() <= hay.len() {
        if hay[i..i + needle.len()] == needle[..] {
            out.push((i as u16, (i + needle.len()) as u16));
            i += needle.len();
        } else {
            i += 1;
        }
    }
    out
}

/// Search every scrollback + visible row of a vt100 parser. Rows are absolute
/// (0 = oldest scrollback row); columns are character cells on that row.
fn search_parser(parser: &mut vt100::Parser, query: &str) -> Vec<SearchHit> {
    if query.is_empty() {
        return vec![];
    }
    let (rows, cols) = {
        let s = parser.screen();
        let (r, c) = s.size();
        (r.get() as usize, c.get())
    };
    let sb_len = parser.screen().scrollback_len();
    let mut hits = Vec::new();
    for abs in 0..(sb_len + rows) {
        let sc = sb_len.saturating_sub(abs);
        parser.screen_mut().set_scrollback(sc);
        let base = sb_len - parser.screen().scrollback();
        let r = abs - base;
        let line = parser.screen().rows(0, cols).nth(r).unwrap_or_default();
        let line = line.trim_end();
        for (start, end) in find_matches_in_text(line, query) {
            hits.push(SearchHit { row: abs, start, end });
        }
    }
    parser.screen_mut().set_scrollback(0);
    hits
}

/// Center the viewport on a match row (clamped to the live viewport).
fn scroll_to_hit(s: &Arc<Session>, hit: &SearchHit) {
    let p = s.parser.lock().unwrap_or_else(|e| e.into_inner());
    let rows = p.screen().size().0.get() as usize;
    let sb_len = p.screen().scrollback_len();
    let desired_base = hit.row.saturating_sub(rows / 2);
    let sc = sb_len.saturating_sub(desired_base).min(sb_len);
    *s.scroll.lock().unwrap_or_else(|e| e.into_inner()) = sc;
}

fn find_urls_in_line(line: &str) -> Vec<(usize, usize, String)> {
    let mut out = Vec::new();
    let bytes = line.as_bytes();
    let mut i = 0usize;
    while i < bytes.len() {
        let rest = &line[i..];
        let scheme_len = if rest.starts_with("https://") {
            Some(8)
        } else if rest.starts_with("http://") {
            Some(7)
        } else {
            None
        };
        if let Some(sl) = scheme_len {
            let boundary = i == 0
                || line[..i]
                    .chars()
                    .last()
                    .is_some_and(|c| c.is_whitespace() || "([<{\"'".contains(c));
            if boundary {
                let mut end = i + sl;
                while end < bytes.len() {
                    let c = line[end..].chars().next().unwrap();
                    if c.is_whitespace() || c.is_control() || "\"'<>`".contains(c) {
                        break;
                    }
                    end += c.len_utf8();
                }
                while end > i + sl {
                    let c = line[..end].chars().last().unwrap();
                    if ".,;:!?)]}".contains(c) {
                        end -= c.len_utf8();
                    } else {
                        break;
                    }
                }
                if end > i + sl {
                    let start_col = line[..i].chars().count();
                    let end_col = line[..end].chars().count();
                    out.push((start_col, end_col, line[i..end].to_string()));
                    i = end;
                    continue;
                }
            }
        }
        let c = line[i..].chars().next().unwrap();
        i += c.len_utf8();
    }
    out
}

fn find_url_at(line: &str, col: usize) -> Option<String> {
    find_urls_in_line(line)
        .into_iter()
        .find(|(start, end, _)| col >= *start && col < *end)
        .map(|(_, _, url)| url)
}

fn paste_needs_confirm(text: &str) -> bool {
    text.contains('\n') || text.contains('\r')
}

pub struct App {
    sel: Option<Sel>,
    hub: Arc<Hub>,
    selected: Option<u32>,
    ssh_input: String,
    /// Separate quick-connect box on the empty state (so both fields can coexist).
    empty_ssh_input: String,
    error: String,
    font: FontId,
    logo: egui::TextureHandle,
    conn_tab: ConnTab,
    conn_scope: usize,
    conn_test_started: Option<Instant>,
    confirm_regen: bool,
    /// Approval card that was clicked to receive Enter/Esc shortcuts.
    approval_focus: Option<u32>,
    /// Approval ids already seen, so a new request triggers the alert once.
    seen_approvals: std::collections::HashSet<u32>,
    /// Approval ids the user dismissed from the in-window alert.
    dismissed_approvals: std::collections::HashSet<u32>,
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
    /// Rename-session dialog data (session id, proposed name).
    renaming: Option<(u32, String)>,
    /// Focus the rename-session text field on its first frame.
    rename_focus: bool,
    show_settings: bool,
    settings_section: SettingsSection,
    /// Bumped whenever the settings page opens or the category changes, so the
    /// content scrolls back to the top.
    settings_scroll_epoch: u64,
    replay: Option<Replay>,
    recordings: Vec<std::path::PathBuf>,
    crashed: bool,
    notice: Option<(String, Instant)>,
    // ---- layout / navigation (PR 2) ----
    right_tab: RightTab,
    panel_width: f32,
    panel_width_dirty: bool,
    panel_collapsed: bool,
    hosts_collapsed: bool,
    host_search: String,
    host_dialog: Option<HostDialog>,
    focus_ssh_input: bool,
    // ---- terminal quality (PR 3) ----
    search_open: bool,
    search_query: String,
    search_focus: bool,
    search_current: usize,
    search_hits: Vec<SearchHit>,
    search_cache_key: Option<(u32, String, u64, u16, u16)>,
    search_jump_pending: bool,
    paste_confirm: Option<PasteConfirm>,
    paste_requested: Option<Instant>,
    // ---- narrow-window layout follow-up ----
    window_width: f32,
    window_narrow: bool,
    narrow_hosts_override: bool,
    hosts_effective_collapsed: bool,
    updater: crate::update::Updater,
    /// Last known normal window geometry: outer position, inner size, maximized.
    window_geom: (Option<[f32; 2]>, Option<[f32; 2]>, bool),
    window_geom_dirty: Option<Instant>,
    /// Selected session the tab strip has already scrolled into view.
    tabs_scroll_selected: Option<u32>,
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
            if v[1] == "o"
                && let (Some(t), Some(d)) = (v[0].as_f64(), v[2].as_str())
            {
                events.push((t, d.to_string()));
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
        *hub.repaint.lock().unwrap_or_else(|e| e.into_inner()) = Some(cc.egui_ctx.clone());
        set_pal(hub.settings.lock().unwrap_or_else(|e| e.into_inner()).ui_theme != "light");
        let font_family = hub.settings.lock().unwrap_or_else(|e| e.into_inner()).font_family.clone();
        install_fonts(&cc.egui_ctx, &font_family);
        apply_style(&cc.egui_ctx);
        let icon = eframe::icon_data::from_png_bytes(include_bytes!("../assets/icon.png")).expect("valid icon");
        let logo = cc.egui_ctx.load_texture(
            "logo",
            egui::ColorImage::from_rgba_unmultiplied([icon.width as usize, icon.height as usize], &icon.rgba),
            egui::TextureOptions::LINEAR,
        );
        let (font_size, restore, panel_width, panel_collapsed, hosts_collapsed, window_pos, window_size, window_maximized, last_ssh) = {
            let st = hub.settings.lock().unwrap_or_else(|e| e.into_inner());
            (
                st.font_size,
                st.restore_sessions && std::env::var("TERMSHARE_NO_RESTORE").is_err(),
                st.panel_width,
                st.panel_collapsed,
                st.hosts_collapsed,
                st.window_pos,
                st.window_size,
                st.window_maximized,
                // Remember the last used ssh arguments in the quick-connect field.
                st.recent_hosts.first().cloned().unwrap_or_default(),
            )
        };
        if restore {
            hub.restore();
        }
        let tray = crate::tray::create(&cc.egui_ctx, &hub);
        let selected = hub.sessions().first().map(|s| s.id);
        let mut app = Self {
            sel: None,
            other: None,
            active_second: false,
            split_vertical: true,
            renaming: None,
            rename_focus: false,
            show_settings: false,
            settings_section: SettingsSection::Appearance,
            settings_scroll_epoch: 0,
            replay: None,
            recordings: vec![],
            crashed,
            notice: None,
            right_tab: RightTab::Overview,
            panel_width,
            panel_width_dirty: false,
            panel_collapsed,
            hosts_collapsed,
            host_search: String::new(),
            host_dialog: None,
            focus_ssh_input: false,
            search_open: false,
            search_query: String::new(),
            search_focus: false,
            search_current: 0,
            search_hits: vec![],
            search_cache_key: None,
            search_jump_pending: false,
            paste_confirm: None,
            paste_requested: None,
            window_width: 1200.0,
            window_narrow: false,
            narrow_hosts_override: false,
            hosts_effective_collapsed: false,
            updater: Default::default(),
            window_geom: (window_pos, window_size, window_maximized),
            window_geom_dirty: None,
            tabs_scroll_selected: None,
            _tray: tray,
            hub,
            selected,
            ssh_input: String::new(),
            empty_ssh_input: last_ssh,
            error: String::new(),
            font: FontId::monospace(font_size),
            logo,
            conn_tab: ConnTab::Claude,
            conn_scope: 0,
            conn_test_started: None,
            confirm_regen: false,
            approval_focus: None,
            seen_approvals: std::collections::HashSet::new(),
            dismissed_approvals: std::collections::HashSet::new(),
            copied: None,
            act_agent: None,
            act_session: None,
            act_status: ActivityStatus::All,
            expanded_activity: std::collections::HashSet::new(),
        };
        // Quiet update check on start; the banner appears only when a newer version is out.
        app.updater.check();
        app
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

    /// Track the window position, size and maximized state; save after the window stops moving.
    fn track_window_geometry(&mut self, ctx: &egui::Context) {
        let (pos, size, maximized, minimized) = ctx.input(|i| {
            let vp = i.viewport();
            (
                vp.outer_rect.map(|r| [r.min.x, r.min.y]),
                vp.inner_rect.map(|r| [r.width(), r.height()]),
                vp.maximized.unwrap_or(false),
                vp.minimized.unwrap_or(false),
            )
        });
        let mut changed = false;
        if maximized != self.window_geom.2 {
            self.window_geom.2 = maximized;
            changed = true;
        }
        if !maximized && !minimized {
            if let Some(p) = pos
                && p[0].is_finite()
                && p[1].is_finite()
                && self.window_geom.0.is_none_or(|o| (o[0] - p[0]).abs() > 0.5 || (o[1] - p[1]).abs() > 0.5)
            {
                self.window_geom.0 = Some(p);
                changed = true;
            }
            if let Some(sz) = size
                && sz[0].is_finite()
                && sz[1].is_finite()
                && self.window_geom.1.is_none_or(|o| (o[0] - sz[0]).abs() > 0.5 || (o[1] - sz[1]).abs() > 0.5)
            {
                self.window_geom.1 = Some(sz);
                changed = true;
            }
        }
        if changed {
            self.window_geom_dirty = Some(Instant::now());
        }
        if self.window_geom_dirty.is_some_and(|t| t.elapsed() >= Duration::from_millis(700)) {
            self.save_window_geometry();
        } else if self.window_geom_dirty.is_some() {
            ctx.request_repaint_after(Duration::from_millis(750));
        }
    }

    fn save_window_geometry(&mut self) {
        self.window_geom_dirty = None;
        let (pos, size, maximized) = self.window_geom;
        self.hub.update_settings(|s| {
            s.window_pos = pos;
            s.window_size = size;
            s.window_maximized = maximized;
        });
    }

    /// Quiet banner on the main view when a newer release is available.
    fn update_banner(&mut self, ui: &mut egui::Ui) {
        use crate::update::Phase;
        let dismissed = self
            .hub
            .settings
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .dismissed_update
            .clone();
        let phase = self.updater.phase().clone();
        if !update_banner_visible(&phase, &dismissed) {
            return;
        }
        let mut act: Option<u8> = None;
        egui::Panel::top("update_banner")
            .show_separator_line(false)
            .frame(Frame::new().fill(pal().high).inner_margin(Margin::symmetric(16, 6)))
            .show(ui, |ui| {
                ui.horizontal_wrapped(|ui| match &phase {
                    Phase::Available { version, .. } => {
                        ui.label(small(format!("termshare {version} is available."), pal().on));
                        if primary_btn(ui, "Install update", false).clicked() {
                            act = Some(0);
                        }
                        if secondary_btn(ui, "Later", false).clicked() {
                            act = Some(3);
                        }
                    }
                    Phase::Downloading { version } => {
                        ui.label(small(format!("Downloading termshare {version}…"), pal().on_var));
                    }
                    Phase::Ready { version, .. } => {
                        ui.label(small(
                            format!("termshare {version} is ready to install. Your sessions keep running; the new version starts the next time you open termshare."),
                            pal().on,
                        ));
                        if primary_btn(ui, "Install update", false).clicked() {
                            act = Some(1);
                        }
                        if secondary_btn(ui, "Later", false).clicked() {
                            act = Some(3);
                        }
                    }
                    Phase::Installing { version } => {
                        ui.label(small(format!("Installing termshare {version}…"), pal().on_var));
                    }
                    Phase::Installed { version } => {
                        ui.label(small(
                            format!("termshare {version} is installed. Your sessions keep running; the new version starts the next time you open termshare."),
                            pal().on,
                        ));
                        if secondary_btn(ui, "OK", false).clicked() {
                            act = Some(3);
                        }
                    }
                    _ => {}
                });
            });
        match (act, phase) {
            (Some(0), Phase::Available { version, url }) => self.updater.download(&version, &url),
            (Some(1), Phase::Ready { version, path }) => self.updater.install(&version, &path),
            (Some(3), Phase::Available { version, .. } | Phase::Ready { version, .. } | Phase::Installed { version }) => {
                self.hub.update_settings(|s| s.dismissed_update = version);
                self.updater.reset();
            }
            _ => {}
        }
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
        let entries = self.hub.activity.lock().unwrap_or_else(|e| e.into_inner()).clone();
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
    Color32::from_rgb(0x2F, 0x7E, 0x8C),
    Color32::from_rgb(0x4C, 0x8C, 0x4A),
    Color32::from_rgb(0xB8, 0x73, 0x33),
    Color32::from_rgb(0x8A, 0x6B, 0xB0),
    Color32::from_rgb(0xB5, 0x8A, 0x2A),
    Color32::from_rgb(0x4F, 0x7B, 0xA8),
    Color32::from_rgb(0xB0, 0x5C, 0x6B),
    Color32::from_rgb(0x6E, 0x7B, 0x8B),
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
        pal().primary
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

fn mode_description(mode: SessionMode) -> &'static str {
    match mode {
        SessionMode::Private => "The AI can't see this session.",
        SessionMode::ReadOnly => "The AI reads the screen and runs read-only commands. It can't type.",
        SessionMode::TypeOnly => "The AI types at the prompt. You press Enter to run it.",
        SessionMode::Auto => "Full access: the AI runs any command and types input without asking. Closing the session still asks.",
    }
}

fn mode_icon(mode: SessionMode) -> Icon {
    match mode {
        SessionMode::Private => Icon::Lock,
        SessionMode::ReadOnly => Icon::Eye,
        SessionMode::TypeOnly => Icon::Keyboard,
        SessionMode::Auto => Icon::Bolt,
    }
}

/// Segmented control for the four per-session AI modes: icon + label per
/// segment, the active one filled. Returns the clicked mode.
fn session_mode_control(ui: &mut egui::Ui, current: SessionMode) -> Option<SessionMode> {
    let mut picked = None;
    Frame::new().inner_margin(Margin::same(0)).show(ui, |ui| {
        ui.spacing_mut().item_spacing.x = 2.0;
        ui.horizontal_wrapped(|ui| {
            let font = FontId::proportional(12.0);
            for m in SessionMode::ALL {
                let selected = m == current;
                let fg = if selected { pal().on } else { pal().on_var };
                let text_w = ui
                    .ctx()
                    .fonts_mut(|f| f.layout_no_wrap(m.label().to_string(), font.clone(), fg).size().x);
                let (rect, resp) = ui.allocate_exact_size(Vec2::new(8.0 + 13.0 + 5.0 + text_w + 8.0, 26.0), Sense::click());
                let fill = if selected {
                    pal().high
                } else if resp.hovered() {
                    pal().high.linear_multiply(0.6)
                } else {
                    Color32::TRANSPARENT
                };
                let fg = if !selected && resp.hovered() { pal().on } else { fg };
                ui.painter().rect_filled(rect, CornerRadius::same(R_SM), fill);
                    let icon_rect = Rect::from_center_size(Pos2::new(rect.left() + 15.0, rect.center().y), Vec2::splat(13.0));
                    icons::paint_icon(ui.painter(), icon_rect, mode_icon(m), fg);
                    ui.painter().text(
                        Pos2::new(rect.left() + 27.0, rect.center().y),
                        Align2::LEFT_CENTER,
                        m.label(),
                        font.clone(),
                        fg,
                    );
                    if resp
                        .on_hover_text(mode_description(m))
                        .on_hover_cursor(egui::CursorIcon::PointingHand)
                        .clicked()
                    {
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

struct CellPaint<'a> {
    range: Option<((u16, u16), (u16, u16))>,
    theme: TerminalTheme,
    /// Visible-viewport `(row, start_col, end_col, is_current)` ranges.
    highlights: &'a [(u16, u16, u16, bool)],
}

/// Draw the cells of a vt100 screen (shared by the live terminal and the replay viewer).
fn paint_cells(
    painter: &egui::Painter,
    origin: Pos2,
    screen: &vt100::Screen,
    font: &FontId,
    cw: f32,
    ch: f32,
    paint: CellPaint<'_>,
) {
    let range = paint.range;
    let theme = paint.theme;
    let highlights = paint.highlights;
    let (srows, scols) = screen.size();
    let (srows, scols) = (srows.get(), scols.get());
    let in_sel = |r: u16, c: u16| range.is_some_and(|(a, b)| (r, c) >= a && (r, c) <= b);
    let search_bg_at = |r: u16, c: u16| {
        highlights
            .iter()
            .find(|(hr, start, end, _)| *hr == r && c >= *start && c < *end)
            .map(|(_, _, _, current)| if *current { theme.search_current_bg } else { theme.search_bg })
    };
    for r in 0..srows {
        for c in 0..scols {
            let Some(cell) = screen.cell(r, c) else { continue };
            if cell.is_wide_continuation() {
                continue;
            }
            let (mut fg, mut bg) = (
                xterm_color(cell.fgcolor(), theme.fg, &theme.palette),
                xterm_color(cell.bgcolor(), theme.bg, &theme.palette),
            );
            if cell.inverse() {
                std::mem::swap(&mut fg, &mut bg);
            }
            if let Some(search_bg) = search_bg_at(r, c) {
                bg = search_bg;
            }
            if in_sel(r, c) {
                bg = theme.selection_bg;
                fg = theme.selection_fg;
            }
            let w = if cell.is_wide() { 2.0 } else { 1.0 };
            let pos = Pos2::new(origin.x + c as f32 * cw, origin.y + r as f32 * ch);
            if bg != theme.bg {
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

fn font_search_dirs() -> Vec<std::path::PathBuf> {
    let mut dirs: Vec<std::path::PathBuf> = vec![];
    #[cfg(windows)]
    {
        dirs.push(std::path::PathBuf::from("C:\\Windows\\Fonts"));
        if let Ok(local) = std::env::var("LOCALAPPDATA") {
            dirs.push(std::path::PathBuf::from(local).join("Microsoft").join("Windows").join("Fonts"));
        }
    }
    #[cfg(not(windows))]
    {
        if let Ok(home) = std::env::var("HOME") {
            dirs.push(std::path::PathBuf::from(&home).join(".local/share/fonts"));
            dirs.push(std::path::PathBuf::from(&home).join(".fonts"));
        }
        for d in [
            "/usr/share/fonts/truetype/dejavu",
            "/usr/share/fonts/truetype/liberation",
            "/usr/share/fonts/truetype/liberation2",
            "/usr/share/fonts/truetype/noto",
            "/usr/share/fonts/truetype/jetbrains-mono",
            "/usr/share/fonts/opentype/urw-base35",
            "/usr/share/fonts",
        ] {
            dirs.push(std::path::PathBuf::from(d));
        }
    }
    dirs
}

fn load_font_file(
    fonts: &mut egui::FontDefinitions,
    name: &str,
    family: egui::FontFamily,
    dirs: &[std::path::PathBuf],
    files: &[&str],
) -> bool {
    for dir in dirs {
        for f in files {
            if let Ok(bytes) = std::fs::read(dir.join(f)) {
                fonts.font_data.insert(name.to_string(), Arc::new(egui::FontData::from_owned(bytes)));
                if let Some(list) = fonts.families.get_mut(&family) {
                    list.insert(0, name.to_string());
                }
                return true;
            }
        }
    }
    false
}

/// Install UI + terminal fonts. The chosen terminal font is inserted at the
/// front of the monospace family; egui's built-in monospace remains the
/// fallback when the chosen font is not installed.
fn install_fonts(ctx: &egui::Context, font_id: &str) {
    let mut fonts = egui::FontDefinitions::default();
    let dirs = font_search_dirs();
    #[cfg(windows)]
    {
        let _ = load_font_file(&mut fonts, "ui-sans", egui::FontFamily::Proportional, &dirs, &["segoeui.ttf"]);
    }
    // Bundled interface font (SIL OFL, see assets/fonts). It goes first so it wins over Segoe UI;
    // egui's built-in fonts remain behind it for any glyph it lacks.
    fonts.font_data.insert(
        "ui-hanken".to_string(),
        Arc::new(egui::FontData::from_static(include_bytes!("../assets/fonts/HankenGrotesk-Regular.ttf"))),
    );
    if let Some(list) = fonts.families.get_mut(&egui::FontFamily::Proportional) {
        list.insert(0, "ui-hanken".to_string());
    }
    let preset = font_preset(font_id);
    if preset.id == "red-hat-mono" {
        fonts.font_data.insert(
            "term-mono".to_string(),
            Arc::new(egui::FontData::from_static(include_bytes!("../assets/fonts/RedHatMono-Regular.ttf"))),
        );
        if let Some(list) = fonts.families.get_mut(&egui::FontFamily::Monospace) {
            list.insert(0, "term-mono".to_string());
        }
    } else {
        let _loaded = load_font_file(&mut fonts, "term-mono", egui::FontFamily::Monospace, &dirs, preset.candidates);
    }
    ctx.set_fonts(fonts);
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
    let r = CornerRadius::same(R_CTRL);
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
  list_sessions            - shared sessions (with ssh arguments)
  list_hosts               - saved hosts: name, ssh arguments, group, open
  save_host(ssh_args, name, group) - save an ssh host to Saved hosts; pass session to save an open ssh session
  connect(host | ssh_args) - open a new session from a saved host name or ssh arguments (omit both for a local shell)
  read_screen(session)     - what is on screen right now
  read_output(session, since) - raw output since a byte cursor (returns the next cursor)
  run_command(session, command, timeout_secs) - run a command and get output + exit code (needs a POSIX shell)
  send_input(session, text) - raw keystrokes (use \\r for Enter, \\u0003 for Ctrl-C), for prompts/editors
  wait_for(session, pattern, timeout_secs)
  close_session(session)

Rules: it is the same shell I am typing in, so read_screen first and do not interrupt what I am doing. Ask before anything destructive. I may have to approve each action in the app, so wait for it; in Auto mode your commands run directly. Never print or store the token."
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

/// Show the ssh arguments as a subtitle only when they add information the
/// session name does not already show. Unnamed ssh sessions use the arguments
/// as their title, so repeating them just duplicates the path.
fn show_session_addr(name: &str, addr: &str) -> bool {
    name.trim() != addr.trim()
}

fn mono(t: impl Into<String>) -> RichText {
    RichText::new(t.into()).monospace().size(12.0)
}

fn small(t: impl Into<String>, color: Color32) -> RichText {
    RichText::new(t.into()).size(11.0).color(color)
}

/// Single-line host input with an "ssh" prefix inside the text edit, so the
/// prefix, hint, and typed text share one font and one baseline.
fn ssh_field(ui: &mut egui::Ui, value: &mut String, hint: &str, width: f32) -> egui::Response {
    let p = pal();
    let font = FontId::monospace(12.0);
    Frame::new()
        .fill(p.lowest)
        .stroke(Stroke::new(1.0, p.outline_var))
        .corner_radius(CornerRadius::same(R_CTRL))
        .inner_margin(Margin::symmetric(10, 0))
        .show(ui, |ui| {
            ui.allocate_ui_with_layout(
                Vec2::new((width - 20.0).max(40.0), 32.0),
                Layout::left_to_right(Align::Center),
                |ui| {
                    ui.add(
                        egui::TextEdit::singleline(value)
                            .frame(Frame::NONE)
                            .align(egui::Align2::LEFT_CENTER)
                            .font(font.clone())
                            .prefix(RichText::new("ssh ").font(font.clone()).color(p.on_var))
                            .hint_text(RichText::new(hint.to_owned()).font(font.clone()).color(p.outline))
                            .desired_width(f32::INFINITY),
                    )
                },
            )
            .inner
        })
        .inner
}

fn dot(ui: &mut egui::Ui, color: Color32) {
    let (r, _) = ui.allocate_exact_size(Vec2::splat(8.0), Sense::hover());
    ui.painter().circle_filled(r.center(), 3.5, color);
}

/// Draws the activity timeline: a dot per item joined by a thin line.
fn paint_timeline(ui: &mut egui::Ui, items: &[crate::timeline::Item]) {
    use crate::timeline::Tone;
    if items.is_empty() {
        ui.label(small("Nothing yet. What the AI does will show up here.", pal().on_var));
        return;
    }
    let n = items.len();
    for (i, it) in items.iter().enumerate() {
        let col = match it.tone {
            Tone::Waiting => pal().primary,
            Tone::Done => pal().success,
            Tone::Failed => pal().error,
            Tone::Info => pal().outline,
        };
        let row = ui.horizontal(|ui| {
            ui.add_space(22.0);
            ui.vertical(|ui| {
                ui.spacing_mut().item_spacing.y = 1.0;
                ui.horizontal_wrapped(|ui| {
                    ui.spacing_mut().item_spacing.x = 4.0;
                    ui.label(RichText::new(it.title.clone()).size(14.0).color(pal().on));
                    if let Some(c) = &it.code {
                        ui.label(mono(shorten(c, 56)).background_color(pal().high));
                    }
                });
                if !it.time.is_empty() {
                    ui.label(small(it.time.clone(), pal().on_var));
                }
            });
        });
        let r = row.response.rect;
        let (x, y) = (r.left() + 6.0, r.top() + 8.0);
        let painter = ui.painter();
        if i + 1 < n {
            painter.line_segment(
                [Pos2::new(x, y + 6.0), Pos2::new(x, r.bottom() + 8.0)],
                Stroke::new(2.0, pal().outline_var),
            );
        }
        if it.tone == Tone::Waiting {
            painter.circle_filled(Pos2::new(x, y), 6.0, col);
        } else {
            painter.circle_filled(Pos2::new(x, y), 6.0, pal().lowest);
            painter.circle_stroke(Pos2::new(x, y), 5.0, Stroke::new(2.0, col));
        }
        ui.add_space(6.0);
    }
}

/// Plain text with a dot. No box, so state does not look like a badge.
fn pill(ui: &mut egui::Ui, dot_color: Color32, text: &str, text_color: Color32) -> egui::Response {
    Frame::new()
        .inner_margin(Margin::symmetric(0, 2))
        .show(ui, |ui| {
            ui.horizontal(|ui| {
                ui.spacing_mut().item_spacing.x = 5.0;
                dot(ui, dot_color);
                ui.label(small(text, text_color));
            });
        })
        .response
}

/// Flat section. Add `ui.separator()` between sections that sit in a list.
fn card<R>(ui: &mut egui::Ui, _stroke: Color32, add: impl FnOnce(&mut egui::Ui) -> R) -> R {
    Frame::new()
        .inner_margin(Margin::symmetric(0, 8))
        .show(ui, |ui| {
            ui.set_width(ui.available_width());
            add(ui)
        })
        .inner
}

fn primary_btn(ui: &mut egui::Ui, text: &str, full: bool) -> egui::Response {
    let b = egui::Button::new(RichText::new(text).color(pal().on_primary))
        .fill(pal().primary)
        .stroke(Stroke::NONE)
        .corner_radius(CornerRadius::same(R_CTRL));
    if full {
        ui.add_sized([ui.available_width(), 28.0], b)
    } else {
        ui.add(b)
    }
}

/// Destructive action button (red fill, light text).
fn danger_btn(ui: &mut egui::Ui, text: &str) -> egui::Response {
    let b = egui::Button::new(RichText::new(text).color(pal().on_primary))
        .fill(pal().error)
        .stroke(Stroke::NONE)
        .corner_radius(CornerRadius::same(R_CTRL));
    ui.add(b)
}

/// True on the frame the user presses Escape.
fn cancel_pressed(ctx: &egui::Context) -> bool {
    ctx.input(|i| i.key_pressed(Key::Escape))
}

fn secondary_btn(ui: &mut egui::Ui, text: &str, full: bool) -> egui::Response {
    let b = egui::Button::new(RichText::new(text).color(pal().on))
        .fill(pal().high)
        .stroke(Stroke::new(1.0, pal().outline_var))
        .corner_radius(CornerRadius::same(R_CTRL));
    if full {
        ui.add_sized([ui.available_width(), 28.0], b)
    } else {
        ui.add(b)
    }
}

/// Button with a keyboard hint chip ("Allow once [Enter]"). The label never
/// wraps, so narrow approval cards keep both buttons on one line.
fn key_button(ui: &mut egui::Ui, label: &str, key: &str, primary: bool, width: f32) -> egui::Response {
    let font = FontId::proportional(14.0);
    let key_font = FontId::proportional(11.0);
    let text_color = if primary { pal().on_primary } else { pal().on };
    let (tw, kw) = ui.ctx().fonts_mut(|f| {
        (
            f.layout_no_wrap(label.to_string(), font.clone(), text_color).size().x,
            f.layout_no_wrap(key.to_string(), key_font.clone(), text_color).size().x,
        )
    });
    let (rect, resp) = ui.allocate_exact_size(Vec2::new(width.max(tw + kw + 34.0), 28.0), Sense::click());
    let fill = if primary {
        if resp.hovered() { pal().primary.linear_multiply(0.9) } else { pal().primary }
    } else if resp.hovered() {
        pal().highest
    } else {
        pal().high
    };
    let p = ui.painter();
    p.rect_filled(rect, CornerRadius::same(R_CTRL), fill);
    if !primary {
        p.rect_stroke(rect, CornerRadius::same(R_CTRL), Stroke::new(1.0, pal().outline_var), egui::StrokeKind::Inside);
    }
    let gap = 6.0;
    let key_pad = 5.0;
    let key_box_w = kw + key_pad * 2.0;
    let start = rect.center().x - (tw + gap + key_box_w) * 0.5;
    p.text(Pos2::new(start, rect.center().y), Align2::LEFT_CENTER, label, font, text_color);
    let kb = Rect::from_min_size(Pos2::new(start + tw + gap, rect.center().y - 9.0), Vec2::new(key_box_w, 18.0));
    if primary {
        p.rect_filled(kb, CornerRadius::same(R_SM), Color32::from_black_alpha(28));
    } else {
        p.rect_stroke(kb, CornerRadius::same(R_SM), Stroke::new(1.0, pal().outline_var), egui::StrokeKind::Inside);
    }
    p.text(kb.center(), Align2::CENTER_CENTER, key, key_font, text_color);
    resp.on_hover_cursor(egui::CursorIcon::PointingHand)
}

/// Titled code box with a Copy button; `shown` may mask secrets, `full` is what gets copied.
/// Plain-text report for bug reports. It never contains the MCP token.
fn diagnostics_text(hub: &Hub) -> String {
    let status = hub.mcp_status.lock().unwrap_or_else(|e| e.into_inner()).clone();
    let port = std::fs::read_to_string(crate::settings::port_file()).unwrap_or_else(|_| "unknown".into());
    let token = hub.token.lock().unwrap_or_else(|e| e.into_inner()).clone();
    format!(
        "termshare {}\nOS: {} {}\nMCP: {}\nMCP port: {}\nApprovals required: {}\nAI paused: {}\nAI clients connected: {}\nToken file: {} (token length {})\nData folder: {}\n",
        env!("CARGO_PKG_VERSION"),
        std::env::consts::OS,
        std::env::consts::ARCH,
        status,
        port.trim(),
        hub.require_approval.load(Ordering::SeqCst),
        hub.paused.load(Ordering::SeqCst),
        hub.client_snapshot().len(),
        crate::mcp::token_path().display(),
        token.len(),
        crate::settings::data_dir().display(),
    )
}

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
        .inner_margin(Margin::symmetric(10, 6))
        .show(ui, |ui| {
            ui.set_width(ui.available_width());
            ui.horizontal(|ui| {
                let just = copied.is_some_and(|(k, t)| k == id && t.elapsed() < Duration::from_millis(1800));
                // Copy button on the right, value on the left, all on one row.
                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    if ui.small_button(if just { "Copied" } else { "Copy" }).clicked() {
                        ui.ctx().copy_text(full.to_string());
                        *copied = Some((id, Instant::now()));
                        ui.ctx().request_repaint_after(Duration::from_millis(1900));
                    }
                    ui.with_layout(Layout::left_to_right(Align::Center), |ui| {
                        ui.add(egui::Label::new(mono(shown)).wrap());
                    });
                });
            });
        });
}

fn xterm_color(c: vt100::Color, default: Color32, palette: &[Color32; 16]) -> Color32 {
    match c {
        vt100::Color::Default => default,
        vt100::Color::Rgb(r, g, b) => Color32::from_rgb(r, g, b),
        vt100::Color::Idx(i) => {
            let i = i as usize;
            if i < 16 {
                palette[i]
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

// ---------- main layout (PR 2: layout & navigation) ----------

fn palette_shortcut_mods() -> egui::Modifiers {
    egui::Modifiers::CTRL | egui::Modifiers::SHIFT
}

fn host_is_open(host: &SavedHost, sessions: &[Arc<Session>]) -> bool {
    sessions.iter().any(|s| {
        s.alive.load(Ordering::SeqCst)
            && (s.ssh_args.as_deref() == Some(host.args.as_str()) || s.name() == host.name)
    })
}

#[derive(Clone, Copy)]
struct RightPanelData<'a> {
    pending_all: &'a [(u32, Option<u32>, String, String, Class)],
    paused: bool,
    activity: &'a [LogEntry],
    allow_approval_keys: bool,
    /// Approvals already shown inline in a visible terminal; the panel doesn't repeat them.
    inline_ids: &'a [u32],
}

impl App {
    /// Alert the user when an approval is waiting: flash the taskbar when the
    /// window is not focused, and show an in-window popup when the approvals are
    /// not on screen (panel collapsed, another tab, or the settings page).
    fn approval_alerts(&mut self, ctx: &egui::Context, pending_all: &[(u32, Option<u32>, String, String, Class)]) {
        let live: Vec<u32> = pending_all.iter().map(|p| p.0).collect();
        self.seen_approvals.retain(|id| live.contains(id));
        self.dismissed_approvals.retain(|id| live.contains(id));
        if pending_all.iter().any(|p| !self.seen_approvals.contains(&p.0)) {
            for p in pending_all {
                self.seen_approvals.insert(p.0);
            }
            // A new request always brings the alert back.
            self.dismissed_approvals.clear();
            if !self.hub.window_focused.load(Ordering::SeqCst) {
                ctx.send_viewport_cmd(egui::ViewportCommand::RequestUserAttention(
                    egui::UserAttentionType::Critical,
                ));
            }
        }
        if pending_all.is_empty() {
            return;
        }
        let on_screen = !self.panel_collapsed
            && !self.show_settings
            && self.current().is_some()
            && matches!(self.right_tab, RightTab::Approvals | RightTab::Overview);
        if on_screen || pending_all.iter().all(|p| self.dismissed_approvals.contains(&p.0)) {
            return;
        }
        let mut review = false;
        let mut dismiss = false;
        egui::Area::new(egui::Id::unique("approval_popup"))
            .order(egui::Order::Foreground)
            .anchor(egui::Align2::CENTER_TOP, egui::vec2(0.0, 58.0))
            .show(ctx, |ui| {
                Frame::new()
                    .fill(pal().cont)
                    .stroke(Stroke::new(1.0, pal().tertiary))
                    .corner_radius(CornerRadius::same(R_CARD))
                    .inner_margin(Margin::symmetric(12, 8))
                    .show(ui, |ui| {
                        ui.horizontal(|ui| {
                            dot(ui, pal().tertiary);
                            let who = shorten(&pending_all[0].2, 20);
                            let text = if pending_all.len() == 1 {
                                format!("{who} is waiting for approval")
                            } else {
                                format!("{} approvals waiting ({who} and more)", pending_all.len())
                            };
                            ui.label(RichText::new(text).size(12.0).color(pal().on));
                            if ui.small_button("Review").clicked() {
                                review = true;
                            }
                            if ui.small_button("Dismiss").clicked() {
                                dismiss = true;
                            }
                        });
                    });
            });
        if review {
            self.show_settings = false;
            self.right_tab = RightTab::Approvals;
            if self.panel_collapsed {
                self.panel_collapsed = false;
                self.hub.update_settings(|s| s.panel_collapsed = false);
            }
            if let Some(id) = pending_all[0].1
                && self.hub.get(id).is_some()
            {
                self.select(id);
            }
            self.dismissed_approvals.clear();
        }
        if dismiss {
            for p in pending_all {
                self.dismissed_approvals.insert(p.0);
            }
        }
    }

    fn toggle_pause(&mut self) {
        let hub = self.hub.clone();
        let paused = hub.paused.load(Ordering::SeqCst);
        hub.paused.store(!paused, Ordering::SeqCst);
        hub.log(Source::System, "you", 0, if paused { "resumed AI access" } else { "paused AI access" });
    }

    fn toggle_split(&mut self) {
        let hub = self.hub.clone();
        if self.other.is_some() {
            self.other = None;
            self.active_second = false;
        } else if let Some(cur) = self.current() {
            if let Some(o) = hub.sessions().iter().find(|x| x.id != cur.id) {
                self.other = Some(o.id);
            } else if let Ok(n) = hub.spawn(None, false) {
                self.other = Some(n.id);
            }
        }
    }

    fn spawn_local(&mut self) {
        let hub = self.hub.clone();
        match hub.spawn(None, false) {
            Ok(s) => {
                self.select(s.id);
                self.error.clear();
            }
            Err(e) => self.error = e.to_string(),
        }
    }

    fn connect_ssh(&mut self, raw: &str) {
        let args = raw.trim();
        if args.is_empty() {
            return;
        }
        let hub = self.hub.clone();
        match hub.spawn(Some(args), false) {
            Ok(s) => {
                self.select(s.id);
                self.error.clear();
                self.ssh_input.clear();
                self.empty_ssh_input.clear();
                let now = chrono::Local::now().to_rfc3339();
                let key = args.to_string();
                hub.update_settings(|st| {
                    st.recent_hosts.retain(|x| x != &key);
                    st.recent_hosts.insert(0, key.clone());
                    st.recent_hosts.truncate(6);
                    for h in st.hosts.iter_mut() {
                        if h.args == key {
                            h.last_used = Some(now.clone());
                        }
                    }
                });
            }
            Err(e) => self.error = e.to_string(),
        }
    }

    fn copy_join_code(&mut self, ctx: &egui::Context, cur: &Arc<Session>) {
        ctx.copy_text(format!(
            "Join my termshare terminal session with join code {} (call the join_session tool with code \"{}\", then use the returned session id).",
            cur.code, cur.code
        ));
        self.copied = Some(("code", Instant::now()));
        self.notice = Some((format!("Copied join message for session {} ({})", cur.id, cur.code), Instant::now()));
    }

    fn set_hosts_sidebar(&mut self, open: bool) {
        let hub = self.hub.clone();
        if open {
            self.hosts_collapsed = false;
            if self.window_narrow {
                self.narrow_hosts_override = true;
            }
        } else {
            self.hosts_collapsed = true;
            self.narrow_hosts_override = false;
        }
        self.hosts_effective_collapsed = self.hosts_collapsed || (self.window_narrow && !self.narrow_hosts_override);
        let v = self.hosts_collapsed;
        hub.update_settings(|s| s.hosts_collapsed = v);
    }

    fn top_bar(&mut self, ui: &mut egui::Ui) {
        // The settings icon sits on the same centre line as the icons in the
        // collapsed right rail below it.
        egui::Panel::top("topbar")
            .show_separator_line(false)
            .frame(Frame::new().fill(pal().low).inner_margin(Margin { left: 12, right: 10, top: 1, bottom: 1 }))
            .show(ui, |ui| {
                ui.horizontal(|ui| {
                    let (hosts_icon, hosts_tip) = if self.hosts_effective_collapsed {
                        (Icon::SidebarLeftOpen, "Expand hosts sidebar")
                    } else {
                        (Icon::SidebarLeftClose, "Collapse hosts sidebar")
                    };
                    if icons::icon_button(ui, hosts_icon, 17, hosts_tip, !self.hosts_effective_collapsed).clicked() {
                        let open = self.hosts_effective_collapsed;
                        self.set_hosts_sidebar(open);
                    }
                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                        if icons::icon_button(ui, Icon::Gear, 18, "Settings", false).clicked() {
                            self.show_settings = true;
                            self.settings_scroll_epoch = self.settings_scroll_epoch.wrapping_add(1);
                            self.recordings = list_recordings();
                        }
                        // The right-panel toggle sits at the right end of the bar,
                        // above the right rail, away from the hosts toggle on the left.
                        let (panel_icon, panel_tip) = if self.panel_collapsed {
                            (Icon::SidebarRightOpen, "Expand Agents / Approvals / Activity panel")
                        } else {
                            (Icon::SidebarRightClose, "Collapse Agents / Approvals / Activity panel")
                        };
                        if icons::icon_button(ui, panel_icon, 17, panel_tip, !self.panel_collapsed).clicked() {
                            self.panel_collapsed = !self.panel_collapsed;
                            let v = self.panel_collapsed;
                            self.hub.update_settings(|s| s.panel_collapsed = v);
                        }
                    });
                });
            });
    }

    fn show_hosts_sidebar(&mut self, ui: &mut egui::Ui) {
        let hub = self.hub.clone();
        if self.hosts_effective_collapsed {
            let mut expand = false;
            egui::Panel::left("hosts_rail")
                .exact_size(44.0)
                .show_separator_line(false)
                .frame(Frame::new().fill(pal().low).inner_margin(Margin::symmetric(6, 4)))
                .show(ui, |ui| {
                    ui.vertical_centered(|ui| {
                        if icons::icon_button(ui, Icon::ChevronRight, 18, "Expand hosts sidebar", false).clicked() {
                            expand = true;
                        }
                        ui.add_space(4.0);
                        if icons::icon_button(ui, Icon::Folders, 18, "Hosts", false)
                            .on_hover_text("Saved hosts and quick connect (expand sidebar)")
                            .clicked()
                        {
                            expand = true;
                        }
                    });
                });
            if expand {
                self.set_hosts_sidebar(true);
            }
            return;
        }

        let sessions = hub.sessions();
        let (hosts, host_groups, collapsed_groups) = {
            let st = hub.settings.lock().unwrap_or_else(|e| e.into_inner());
            (st.hosts.clone(), st.host_groups.clone(), st.collapsed_host_groups.clone())
        };
        let mut host_move: Option<(usize, usize)> = None;
        let mut group_toggle: Option<String> = None;
        let mut open_args: Option<String> = None;
        let mut bookmark_click: Option<(String, String, bool)> = None;
        let mut import_clicked = false;
        let mut add_clicked = false;
        let mut spawn_local = false;
        let mut collapse = false;
        let mut new_dialog: Option<HostDialog> = None;
        let mut quick_input = std::mem::take(&mut self.ssh_input);
        let mut connect_now = false;

        egui::Panel::left("hosts")
            .resizable(false)
            .exact_size(220.0)
            .show_separator_line(false)
            .frame(Frame::new().fill(pal().low).inner_margin(Margin::symmetric(12, 4)))
            .show(ui, |ui| {
                ui.horizontal(|ui| {
                    let (r, _) = ui.allocate_exact_size(Vec2::splat(16.0), Sense::hover());
                    icons::paint_icon(ui.painter(), r, Icon::Folders, pal().primary);
                    ui.label(RichText::new("Connect").size(14.0));
                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                        if icons::icon_button(ui, Icon::ChevronLeft, 15, "Collapse hosts sidebar", false).clicked() {
                            collapse = true;
                        }
                        if icons::icon_button(ui, Icon::Plus, 15, "Add host", false).clicked() {
                            add_clicked = true;
                        }
                    });
                });
                let r = ssh_field(ui, &mut quick_input, "user@host -p 22", ui.available_width());
                if self.focus_ssh_input {
                    r.request_focus();
                    self.focus_ssh_input = false;
                }
                let enter = r.lost_focus() && ui.input(|i| i.key_pressed(Key::Enter));
                ui.horizontal_wrapped(|ui| {
                    if primary_btn(ui, "Connect", false).clicked() {
                        connect_now = true;
                    }
                    if secondary_btn(ui, "Local shell", false).clicked() {
                        spawn_local = true;
                    }
                });
                if enter && !quick_input.trim().is_empty() {
                    connect_now = true;
                }
                if !self.error.is_empty() {
                    ui.label(small(self.error.clone(), pal().error));
                }
                ui.add_space(10.0);
                ui.label(small("Open now", pal().on_var));
                if sessions.is_empty() {
                    ui.label(small("No sessions open.", pal().on_var));
                }
                for s in &sessions {
                    let alive = s.alive.load(Ordering::SeqCst);
                    let picked = self.selected == Some(s.id);
                    let ssh_args = s.ssh_args.clone();
                    let name = s.name();
                    let mut bookmark_rect: Option<Rect> = None;
                    let row = Frame::new()
                        .fill(if picked { pal().high } else { Color32::TRANSPARENT })
                        .stroke(Stroke::NONE)
                        .corner_radius(CornerRadius::same(R_CTRL))
                        .inner_margin(Margin::symmetric(6, 5))
                        .show(ui, |ui| {
                            ui.set_width(ui.available_width());
                            ui.horizontal(|ui| {
                                dot(ui, if alive { pal().success } else { pal().error });
                                ui.vertical(|ui| {
                                    ui.spacing_mut().item_spacing.y = 2.0;
                                    ui.horizontal(|ui| {
                                        let name_max = if ssh_args.is_some() { 18 } else { 22 };
                                        ui.label(RichText::new(shorten(&name, name_max)).size(14.0));
                                        if let Some(args) = &ssh_args {
                                            let saved = hosts.iter().any(|h| h.args == *args);
                                            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                                                let tip = if saved {
                                                    "Saved in hosts · Click to remove"
                                                } else {
                                                    "Bookmark this host · Save it to Saved hosts"
                                                };
                                                let resp = icons::icon_button(ui, Icon::Bookmark, 12, tip, saved);
                                                bookmark_rect = Some(resp.rect);
                                                if resp.clicked() {
                                                    bookmark_click = Some((
                                                        args.clone(),
                                                        crate::settings::default_host_name(&name, args),
                                                        saved,
                                                    ));
                                                }
                                            });
                                        }
                                    });
                                    let addr = ssh_args
                                        .as_deref()
                                        .map(|a| crate::settings::default_host_name("", a))
                                        .unwrap_or_else(|| "local shell".to_string());
                                    if show_session_addr(&name, &addr) {
                                        let addr_max = if ssh_args.is_some() { 22 } else { 26 };
                                        ui.label(mono(shorten(&addr, addr_max)).color(pal().on_var));
                                    }
                                });
                            });
                        });
                    // The click area stops before the bookmark button, so a bookmark click never selects the row.
                    let mut click_rect = row.response.rect;
                    if let Some(br) = bookmark_rect {
                        click_rect.max.x = br.left() - 2.0;
                    }
                    let resp = ui
                        .interact(click_rect, ui.scope_id().with(("open_session", s.id)), Sense::click())
                        .on_hover_cursor(egui::CursorIcon::PointingHand);
                    if resp.clicked() {
                        self.selected = Some(s.id);
                    }
                    ui.add_space(2.0);
                }
                ui.add_space(10.0);
                ui.horizontal(|ui| {
                    ui.label(small("Saved hosts", pal().on_var));
                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                        if ui.link(RichText::new("New group").size(11.5)).clicked() {
                            new_dialog = Some(HostDialog::NewGroup { name: String::new() });
                        }
                    });
                });
                let field_w = ui.available_width();
                Frame::new()
                    .fill(pal().lowest)
                    .stroke(Stroke::new(1.0, pal().outline_var))
                    .corner_radius(CornerRadius::same(R_CTRL))
                    .inner_margin(Margin::symmetric(10, 0))
                    .show(ui, |ui| {
                        // Fixed-height row with both the icon and the text centred in it.
                        ui.allocate_ui_with_layout(
                            Vec2::new((field_w - 20.0).max(40.0), 30.0),
                            Layout::left_to_right(Align::Center),
                            |ui| {
                                let (r, _) = ui.allocate_exact_size(Vec2::splat(14.0), Sense::hover());
                                icons::paint_icon(ui.painter(), r, Icon::Search, pal().on_var);
                                let w = ui.available_width();
                                ui.add(
                                    egui::TextEdit::singleline(&mut self.host_search)
                                        .frame(Frame::NONE)
                                        .align(egui::Align2::LEFT_CENTER)
                                        .hint_text("Search hosts")
                                        .desired_width(w),
                                );
                            },
                        );
                    });
                ui.add_space(2.0);

                let groups = grouped_hosts_with(&hosts, &host_groups, &self.host_search);
                let list_h = (ui.available_height() - 34.0).max(48.0);
                egui::ScrollArea::vertical()
                    .id_salt("hosts_scroll")
                    .max_height(list_h)
                    .auto_shrink([false, true])
                    .show(ui, |ui| {
                        if hosts.is_empty() {
                            ui.label(small(
                                "Hosts you connect to will be saved here. Already use SSH?",
                                pal().on_var,
                            ));
                        } else if groups.is_empty() {
                            ui.label(small("No hosts match your search.", pal().on_var));
                        }
                        for (group, idxs) in &groups {
                            let collapsed = collapsed_groups.iter().any(|g| g == group);
                            let (grect, gresp) = ui.allocate_exact_size(
                                Vec2::new(ui.available_width(), 22.0),
                                Sense::click(),
                            );
                            let gresp = gresp.on_hover_cursor(egui::CursorIcon::PointingHand);
                            if gresp.hovered() {
                                ui.painter().rect_filled(grect, CornerRadius::same(R_SM), pal().high);
                            }
                            let chev = Rect::from_center_size(Pos2::new(grect.left() + 8.0, grect.center().y), Vec2::splat(10.0));
                            icons::paint_icon(
                                ui.painter(),
                                chev,
                                if collapsed { Icon::ChevronDown } else { Icon::ChevronUp },
                                pal().outline,
                            );
                            let folder = Rect::from_center_size(Pos2::new(grect.left() + 22.0, grect.center().y), Vec2::splat(12.0));
                            icons::paint_icon(ui.painter(), folder, Icon::Folder, pal().outline);
                            ui.painter().text(
                                Pos2::new(grect.left() + 32.0, grect.center().y),
                                egui::Align2::LEFT_CENTER,
                                format!("{group} ({})", idxs.len()),
                                FontId::proportional(12.0),
                                pal().outline,
                            );
                            let gresp = gresp.on_hover_text(if collapsed {
                                "Click to show this group"
                            } else {
                                "Click to fold this group"
                            });
                            if gresp.clicked() {
                                group_toggle = Some(group.clone());
                            }
                            if group != "Ungrouped" {
                                let mrect = Rect::from_center_size(
                                    Pos2::new(grect.right() - 10.0, grect.center().y),
                                    Vec2::splat(18.0),
                                );
                                let mresp = ui.interact(mrect, ui.scope_id().with(("group_menu", group)), Sense::click());
                                let mcol = if mresp.hovered() { pal().on } else { pal().outline };
                                icons::paint_icon(
                                    ui.painter(),
                                    Rect::from_center_size(mrect.center(), Vec2::splat(13.0)),
                                    Icon::Ellipsis,
                                    mcol,
                                );
                                let mresp = mresp.on_hover_text("Group actions: rename, delete");
                                egui::Popup::menu(&mresp).show(|ui| {
                                    ui.set_min_width(160.0);
                                    if ui.button("Rename group…").clicked() {
                                        new_dialog = Some(HostDialog::RenameGroup {
                                            from: group.clone(),
                                            name: group.clone(),
                                        });
                                        ui.close();
                                    }
                                    if ui.button("Delete group").clicked() {
                                        new_dialog = Some(HostDialog::DeleteGroup { name: group.clone() });
                                        ui.close();
                                    }
                                });
                            }
                            if collapsed {
                                continue;
                            }
                            for &idx in idxs {
                                let h = &hosts[idx];
                                let open = host_is_open(h, &sessions);
                                let (rect, resp) = ui.allocate_exact_size(
                                    Vec2::new(ui.available_width(), 24.0),
                                    Sense::click_and_drag(),
                                );
                                if resp.hovered() {
                                    ui.painter().rect_filled(rect, CornerRadius::same(R_SM), pal().high);
                                }
                                let dot_col = if open { pal().success } else { pal().outline };
                                ui.painter().circle_filled(Pos2::new(rect.left() + 9.0, rect.center().y), 3.5, dot_col);
                                ui.painter().text(
                                    Pos2::new(rect.left() + 20.0, rect.center().y),
                                    egui::Align2::LEFT_CENTER,
                                    shorten(&h.name, 18),
                                    FontId::proportional(14.0),
                                    pal().on,
                                );
                                let mrect = Rect::from_center_size(
                                    Pos2::new(rect.right() - 10.0, rect.center().y),
                                    Vec2::splat(18.0),
                                );
                                let mresp = ui.interact(mrect, ui.scope_id().with(("host_menu", idx)), Sense::click());
                                let mcol = if mresp.hovered() { pal().on } else { pal().outline };
                                icons::paint_icon(
                                    ui.painter(),
                                    Rect::from_center_size(mrect.center(), Vec2::splat(13.0)),
                                    Icon::Ellipsis,
                                    mcol,
                                );
                                let mresp = mresp.on_hover_text("Host actions: edit, rename, group, delete");
                                egui::Popup::menu(&mresp).show(|ui| {
                                    ui.set_min_width(170.0);
                                    if ui.button("Open in new session").clicked() {
                                        open_args = Some(h.args.clone());
                                        ui.close();
                                    }
                                    ui.separator();
                                    if ui.button("Edit…").clicked() {
                                        new_dialog = Some(HostDialog::Edit {
                                            idx,
                                            name: h.name.clone(),
                                            args: h.args.clone(),
                                            group: h.group.clone(),
                                        });
                                        ui.close();
                                    }
                                    if ui.button("Rename…").clicked() {
                                        new_dialog = Some(HostDialog::Rename { idx, name: h.name.clone() });
                                        ui.close();
                                    }
                                    if ui.button("Group…").clicked() {
                                        new_dialog = Some(HostDialog::Group { idx, group: h.group.clone() });
                                        ui.close();
                                    }
                                    ui.separator();
                                    if ui.button("Delete").clicked() {
                                        new_dialog = Some(HostDialog::Delete { idx, name: h.name.clone() });
                                        ui.close();
                                    }
                                });
                                let resp = resp.on_hover_text(format!(
                                    "ssh {}\n{} · Click to open · Drag to reorder · Right-click for edit, rename, group, delete",
                                    h.args,
                                    if open { "open in a session" } else { "no open session" }
                                ));
                                // Drag to reorder hosts inside the same group.
                                resp.dnd_set_drag_payload(idx);
                                if let Some(src) = resp.dnd_hover_payload::<usize>() {
                                    let src = *src;
                                    if src != idx && hosts.get(src).is_some_and(|sh| sh.group.trim() == h.group.trim()) {
                                        let after = ui.ctx().pointer_interact_pos().is_some_and(|p| p.y > rect.center().y);
                                        let y = if after { rect.bottom() } else { rect.top() };
                                        ui.painter().line_segment(
                                            [Pos2::new(rect.left() + 4.0, y), Pos2::new(rect.right() - 4.0, y)],
                                            Stroke::new(2.0, pal().primary),
                                        );
                                    }
                                }
                                if let Some(src) = resp.dnd_release_payload::<usize>()
                                    && *src != idx
                                {
                                    host_move = Some((*src, idx));
                                }
                                let over_menu = ui.ctx().pointer_interact_pos().is_some_and(|p| mrect.contains(p));
                                if resp.clicked() && !over_menu {
                                    open_args = Some(h.args.clone());
                                }
                                resp.context_menu(|ui| {
                                    if ui.button("Open in new session").clicked() {
                                        open_args = Some(h.args.clone());
                                        ui.close();
                                    }
                                    ui.separator();
                                    if ui.button("Edit…").clicked() {
                                        new_dialog = Some(HostDialog::Edit {
                                            idx,
                                            name: h.name.clone(),
                                            args: h.args.clone(),
                                            group: h.group.clone(),
                                        });
                                        ui.close();
                                    }
                                    if ui.button("Rename…").clicked() {
                                        new_dialog = Some(HostDialog::Rename { idx, name: h.name.clone() });
                                        ui.close();
                                    }
                                    if ui.button("Group…").clicked() {
                                        new_dialog = Some(HostDialog::Group { idx, group: h.group.clone() });
                                        ui.close();
                                    }
                                    ui.separator();
                                    if ui.button("Delete").clicked() {
                                        new_dialog = Some(HostDialog::Delete { idx, name: h.name.clone() });
                                        ui.close();
                                    }
                                });
                            }
                        }
                    });
                if icons::icon_text_button(ui, Icon::Import, "Import ~/.ssh/config", false, true).clicked() {
                    import_clicked = true;
                }
            });

        self.ssh_input = quick_input;
        if let Some((from, to)) = host_move {
            hub.update_settings(|st| {
                if from >= st.hosts.len() || to >= st.hosts.len() {
                    return;
                }
                let groups = crate::settings::grouped_hosts(&st.hosts, "");
                let Some((_, mut order)) = groups.into_iter().find(|(_, idxs)| idxs.contains(&to)) else {
                    return;
                };
                let (Some(from_pos), Some(to_pos)) = (
                    order.iter().position(|&i| i == from),
                    order.iter().position(|&i| i == to),
                ) else {
                    return;
                };
                let moved = order.remove(from_pos);
                order.insert(to_pos, moved);
                for (pos, &hi) in order.iter().enumerate() {
                    st.hosts[hi].order = Some(pos as u32);
                }
            });
        }
        if let Some(group) = group_toggle {
            hub.update_settings(|st| {
                if let Some(pos) = st.collapsed_host_groups.iter().position(|g| g == &group) {
                    st.collapsed_host_groups.remove(pos);
                } else {
                    st.collapsed_host_groups.push(group);
                }
            });
        }
        if collapse {
            self.set_hosts_sidebar(false);
        }
        if add_clicked {
            self.host_dialog = Some(HostDialog::Add {
                name: String::new(),
                args: self.ssh_input.trim().to_string(),
                group: String::new(),
            });
        }
        if spawn_local {
            self.spawn_local();
        }
        if connect_now && !self.ssh_input.trim().is_empty() {
            let args = self.ssh_input.clone();
            self.connect_ssh(&args);
        }
        if let Some(args) = open_args {
            self.connect_ssh(&args);
        }
        if let Some((args, name, saved)) = bookmark_click {
            if saved {
                let mut removed = String::new();
                hub.update_settings(|st| {
                    if let Some(pos) = st.hosts.iter().position(|h| h.args == args) {
                        removed = st.hosts.remove(pos).name;
                    }
                });
                if !removed.is_empty() {
                    self.toast(format!("Removed {removed} from saved hosts"));
                }
            } else {
                let mut added = String::new();
                hub.update_settings(|st| {
                    if !st.hosts.iter().any(|h| h.args == args) {
                        st.hosts.push(SavedHost {
                            name: name.clone(),
                            args: args.clone(),
                            group: String::new(),
                            last_used: None,
                            order: None,
                        });
                        added = name.clone();
                    }
                });
                if !added.is_empty() {
                    self.toast(format!("Saved {added} to saved hosts"));
                }
            }
        }
        if import_clicked {
            let found = crate::settings::import_ssh_config();
            let n = hub.settings.lock().unwrap_or_else(|e| e.into_inner()).hosts.len();
            hub.update_settings(|st| {
                for h in found {
                    if !st.hosts.iter().any(|x| x.args == h.args) {
                        st.hosts.push(h);
                    }
                }
            });
            let added = hub.settings.lock().unwrap_or_else(|e| e.into_inner()).hosts.len() - n;
            self.toast(format!("Imported {added} host(s) from ~/.ssh/config"));
        }
        if let Some(d) = new_dialog {
            self.host_dialog = Some(d);
        }
    }

    fn approval_card(
        &mut self,
        ui: &mut egui::Ui,
        hub: &Arc<Hub>,
        pending: &(u32, Option<u32>, String, String, Class),
        allow_keys: bool,
    ) {
        let (id, sess, agent, what, class) = pending.clone();
        let mut decision: Option<Decision> = None;
        let mut focus_resp: Option<egui::Response> = None;
        let mut card_rect: Option<Rect> = None;
        let dangerous = matches!(class, Class::Dangerous(_));
        let color = agent_color(&agent);
        let stroke = if dangerous { pal().error } else { color };
        ui.push_id(("approval", id), |ui| {
            let frame = Frame::new()
                .fill(pal().cont)
                .stroke(Stroke::new(1.0, stroke))
                .corner_radius(CornerRadius::same(R_CARD))
                .inner_margin(Margin::same(10))
                .show(ui, |ui| {
                    ui.set_width(ui.available_width());
                    let head = ui.horizontal(|ui| {
                        dot(ui, color);
                        ui.label(RichText::new(shorten(&agent, 20).clone()).size(12.0).color(pal().on));
                        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                            let (label, col) = match &class {
                                Class::ReadOnly => ("Read-only".to_string(), pal().success),
                                Class::Normal => ("Normal".to_string(), pal().tertiary),
                                Class::Dangerous(why) => (format!("Dangerous · {why}"), pal().error),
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
                    focus_resp = Some(fr);
                    let target = match sess {
                        Some(i) => match hub.get(i) {
                            Some(s) => format!("session #{} · {}", s.id, shorten(&s.name(), 26)),
                            None => format!("session #{i} (closed)"),
                        },
                        None => "new connection".to_string(),
                    };
                    ui.label(small(format!("Target: {target}"), pal().on_var));
                    Frame::new()
                        .fill(pal().lowest)
                        .corner_radius(CornerRadius::same(6))
                        .inner_margin(Margin::same(8))
                        .show(ui, |ui| {
                            ui.set_width(ui.available_width());
                            ui.add(egui::Label::new(mono(what.clone())).wrap());
                        });
                    ui.add_space(2.0);
                    ui.horizontal(|ui| {
                        let gap = 8.0;
                        ui.spacing_mut().item_spacing.x = gap;
                        let total = ui.available_width();
                        let allow_w = ((total - gap) * 0.56).max(96.0);
                        let deny_w = (total - gap - allow_w).max(64.0);
                        if key_button(ui, "Allow once", "Enter", true, allow_w).clicked() {
                            decision = Some(Decision::Once);
                        }
                        if key_button(ui, "Deny", "Esc", false, deny_w).clicked() {
                            decision = Some(Decision::Deny);
                        }
                    });
                    if !dangerous {
                        if sess.is_some() && secondary_btn(ui, "Allow for this session", true).clicked() {
                            decision = Some(Decision::Session);
                        }
                        if class == Class::ReadOnly
                            && secondary_btn(ui, "Always allow read-only commands", true).clicked()
                        {
                            decision = Some(Decision::AlwaysReadOnly);
                        }
                    }
                });
            card_rect = Some(frame.response.rect);
        });
        let focused = self.approval_focus == Some(id)
            || focus_resp.as_ref().is_some_and(|r| ui.memory(|m| m.has_focus(r.id)));
        if allow_keys && focused {
            if ui.input(|i| i.key_pressed(Key::Enter)) {
                decision = Some(Decision::Once);
            }
            if ui.input(|i| i.key_pressed(Key::Escape)) {
                decision = Some(Decision::Deny);
            }
            if let Some(r) = card_rect {
                ui.painter().rect_stroke(
                    r.expand(1.5),
                    CornerRadius::same(R_CARD),
                    Stroke::new(1.5, pal().accent),
                    egui::StrokeKind::Outside,
                );
            }
        }
        if let Some(d) = decision {
            self.approval_focus = None;
            hub.resolve(id, d);
        }
    }

    /// Default view of the side panel: simple Connect AI agent button, pending
    /// approvals and a readable timeline of what the AI did and what is waiting.
    fn overview_panel(&mut self, ui: &mut egui::Ui, data: &RightPanelData<'_>) {
        let RightPanelData { pending_all, activity, allow_approval_keys, inline_ids, .. } = *data;
        let hub = self.hub.clone();
        let mut connect = false;
        let mut open_tab: Option<RightTab> = None;

        if icons::icon_text_button(ui, Icon::Plus, "Connect AI agent…", true, true).clicked() {
            connect = true;
        }
        // approvals that have no terminal to appear in (e.g. a new connection)
        for p in pending_all {
            if !inline_ids.contains(&p.0) {
                ui.add_space(6.0);
                self.approval_card(ui, &hub, p, allow_approval_keys);
            }
        }
        ui.add_space(12.0);
        ui.label(RichText::new("Recent activity").size(14.0).color(pal().on_var));
        ui.add_space(4.0);
        let waiting: Vec<crate::timeline::Waiting> = pending_all
            .iter()
            .filter(|p| inline_ids.contains(&p.0))
            .map(|p| crate::timeline::Waiting { what: &p.3 })
            .collect();
        let items = crate::timeline::items(activity, &waiting, 14);
        egui::ScrollArea::vertical().id_salt("overview_scroll").auto_shrink([false, false]).show(ui, |ui| {
            paint_timeline(ui, &items);
            ui.add_space(8.0);
            if ui.link("Full activity log").clicked() {
                open_tab = Some(RightTab::Activity);
            }
        });

        if connect {
            self.open_settings_mcp();
        }
        if let Some(t) = open_tab {
            self.right_tab = t;
        }
    }

    fn right_panel_contents(&mut self, ui: &mut egui::Ui, ctx: &egui::Context, data: &RightPanelData<'_>) {
        let RightPanelData { pending_all, paused, activity, allow_approval_keys, inline_ids } = *data;
        let hub = self.hub.clone();
        let mut collapse = false;
        let mut toggle_pause = false;

        // AI mode for the current session (moved here from the session toolbar).
        if let Some(cur) = self.current() {
            ui.label(small("AI mode", pal().on_var));
            if let Some(m) = session_mode_control(ui, cur.mode()) {
                set_session_mode(&hub, &cur, m);
            }
            ui.add_space(6.0);
        }

        // Plain text tabs with a short underline on the active one.
        let pending_count = pending_all.len();
        ui.horizontal(|ui| {
            ui.spacing_mut().item_spacing.x = 12.0;
            for (tab, label) in [
                (RightTab::Overview, "Overview"),
                (RightTab::Agents, "Agents"),
                (RightTab::Approvals, "Approvals"),
                (RightTab::Activity, "Activity"),
            ] {
                let selected = self.right_tab == tab;
                let font = FontId::proportional(12.0);
                let tw = ui
                    .ctx()
                    .fonts_mut(|f| f.layout_no_wrap(label.to_string(), font.clone(), pal().on).size().x);
                let badge = if tab == RightTab::Approvals && pending_count > 0 {
                    let txt = pending_count.to_string();
                    let bw = ui.ctx().fonts_mut(|f| {
                        f.layout_no_wrap(txt.clone(), FontId::proportional(10.0), pal().on_primary).size().x
                    });
                    Some((txt, (bw + 8.0).max(15.0)))
                } else {
                    None
                };
                let extra = badge.as_ref().map_or(0.0, |(_, w)| w + 5.0);
                let (rect, resp) = ui.allocate_exact_size(Vec2::new(tw + 2.0 + extra, 28.0), Sense::click());
                let col = if selected || resp.hovered() { pal().on } else { pal().on_var };
                let p = ui.painter();
                p.text(
                    Pos2::new(rect.left() + 1.0, rect.center().y - 1.0),
                    Align2::LEFT_CENTER,
                    label,
                    font,
                    col,
                );
                if let Some((txt, bw)) = badge {
                    let br = Rect::from_min_size(
                        Pos2::new(rect.left() + 1.0 + tw + 5.0, rect.center().y - 7.5),
                        Vec2::new(bw, 14.0),
                    );
                    p.rect_filled(br, CornerRadius::same(7), pal().tertiary);
                    p.text(
                        br.center(),
                        Align2::CENTER_CENTER,
                        txt,
                        FontId::proportional(10.0),
                        pal().on_primary,
                    );
                }
                if selected {
                    p.line_segment(
                        [Pos2::new(rect.left(), rect.bottom() - 2.0), Pos2::new(rect.right() - 2.0, rect.bottom() - 2.0)],
                        Stroke::new(1.5, pal().primary),
                    );
                }
                if resp.on_hover_cursor(egui::CursorIcon::PointingHand).clicked() {
                    self.right_tab = tab;
                }
            }
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                if icons::icon_button(ui, Icon::ChevronRight, 15, "Collapse panel", false).clicked() {
                    collapse = true;
                }
            });
        });
        ui.add_space(6.0);
        // Leave a strip at the right for the floating scroll bar, which draws
        // over its scroll area. Without it, right-aligned text (time, exit
        // status) and wrapped command lines are cut off under the bar.
        let body_w = (ui.available_width() - 14.0).max(120.0);
        ui.set_width(body_w);

        if self.right_tab != RightTab::Overview {
            ui.horizontal(|ui| {
                let label = if paused { "Resume AI" } else { "Pause AI" };
                if icons::icon_text_button(ui, if paused { Icon::Play } else { Icon::Pause }, label, paused, false)
                    .on_hover_text("Global hard stop: refuses every AI tool call until resumed")
                    .clicked()
                {
                    toggle_pause = true;
                }
            });
            if toggle_pause {
                self.toggle_pause();
            }
            ui.add_space(2.0);
        }

        match self.right_tab {
            RightTab::Overview => {
                self.overview_panel(ui, data);
            }
            RightTab::Agents => {
                if icons::icon_text_button(ui, Icon::Plus, "Connect AI agent…", true, true).clicked() {
                    self.open_settings_mcp();
                }
                // The session mode control lives in the session toolbar only; do not repeat it here.
                ui.add_space(8.0);
                let clients = hub.client_snapshot();
                let session_hint = "Per-agent controls rely on the client's Mcp-Session-Id header. A request with no or an unknown id is treated as an unregistered agent and is not affected by per-agent Pause/Disconnect; global Pause AI and Regenerate token are the hard stops.";
                ui.horizontal(|ui| {
                    ui.label(RichText::new("Connected agents").size(14.0).color(pal().on_var))
                        .on_hover_text(session_hint);
                    ui.label(small(format!("{} live", clients.len()), pal().on_var));
                });
                egui::ScrollArea::vertical()
                    .id_salt("agents_scroll")
                    .auto_shrink([false, false])
                    .show(ui, |ui| {
                        if clients.is_empty() {
                            ui.label(small("No agents connected.", pal().on_var));
                        }
                        for (sid, info) in &clients {
                            let col = agent_color(&info.name);
                            let mut toggle_pause_client: Option<bool> = None;
                            let mut disconnect = false;
                            Frame::new()
                                .inner_margin(Margin::symmetric(0, 8))
                                .show(ui, |ui| {
                                    ui.set_width(ui.available_width());
                                    ui.spacing_mut().item_spacing.y = 3.0;
                                    ui.horizontal(|ui| {
                                        dot(ui, col);
                                        ui.label(small(shorten(&info.name, 24), pal().on));
                                        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                                            if info.paused {
                                                pill(ui, pal().tertiary, "Paused", pal().tertiary);
                                            } else {
                                                ui.label(small(
                                                    format!("{} call{}", info.calls, if info.calls == 1 { "" } else { "s" }),
                                                    pal().on_var,
                                                ));
                                            }
                                        });
                                    });
                                    let ago = info.last_seen.elapsed().as_secs();
                                    ui.label(small(
                                        format!("first {} · last {} ({ago}s ago)", info.first_seen_text, info.last_seen_text),
                                        pal().on_var,
                                    ));
                                    let touched = if info.sessions.is_empty() {
                                        "no sessions touched yet".to_string()
                                    } else {
                                        format!(
                                            "sessions {}",
                                            info.sessions.iter().map(|i| format!("#{i}")).collect::<Vec<_>>().join(", ")
                                        )
                                    };
                                    ui.horizontal(|ui| {
                                        ui.label(small(touched, pal().on_var));
                                        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                                            if icons::icon_text_button(ui, Icon::Close, "Disconnect", false, false)
                                                .on_hover_text(format!("{session_hint}\nRevokes this session id (HTTP 404) until the agent re-initializes."))
                                                .clicked()
                                            {
                                                disconnect = true;
                                            }
                                            if icons::icon_text_button(
                                                ui,
                                                if info.paused { Icon::Play } else { Icon::Pause },
                                                if info.paused { "Resume" } else { "Pause" },
                                                false,
                                                false,
                                            )
                                            .on_hover_text(session_hint)
                                            .clicked()
                                            {
                                                toggle_pause_client = Some(!info.paused);
                                            }
                                        });
                                    });
                                });
                            ui.separator();
                            if let Some(p) = toggle_pause_client {
                                hub.set_client_paused(sid, p);
                                hub.log(
                                    Source::System,
                                    "you",
                                    0,
                                    format!("{} agent {}", if p { "paused" } else { "resumed" }, info.name),
                                );
                            }
                            if disconnect {
                                hub.revoke_client(sid);
                                self.toast(format!("Disconnected {}; it must reconnect", info.name));
                            }
                        }
                    });
            }
            RightTab::Approvals => {
                let mut req = hub.require_approval.load(Ordering::SeqCst);
                ui.horizontal(|ui| {
                    ui.label(RichText::new("Require approval").size(14.0).color(pal().on));
                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                        if switch(ui, &mut req)
                            .on_hover_text("Ask before AI actions outside Auto sessions. Closing a session always asks.")
                            .changed()
                        {
                            hub.set_require_approval(req);
                        }
                    });
                });
                ui.add_space(2.0);
                egui::ScrollArea::vertical()
                    .id_salt("approvals_scroll")
                    .auto_shrink([false, false])
                    .show(ui, |ui| {
                        if pending_all.is_empty() {
                            ui.label(small("No approvals waiting.", pal().on_var));
                        }
                        for p in pending_all {
                            if inline_ids.contains(&p.0) {
                                ui.label(small(
                                    format!("{} is waiting for your OK in the terminal.", shorten(&p.2, 20)),
                                    pal().on_var,
                                ));
                            } else {
                                self.approval_card(ui, &hub, p, allow_approval_keys);
                            }
                            ui.add_space(4.0);
                        }
                    });
            }
            RightTab::Activity => {
                let mut do_export_json = false;
                let mut do_export_md = false;
                ui.horizontal(|ui| {
                    ui.label(RichText::new("Activity").size(14.0).color(pal().on_var));
                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                        if ui
                            .small_button("JSONL")
                            .on_hover_text("Export the full audit log (JSON lines)")
                            .clicked()
                        {
                            do_export_json = true;
                        }
                        if ui
                            .small_button("Runbook .md")
                            .on_hover_text("Export Markdown runbook (who ran what, exit status)")
                            .clicked()
                        {
                            do_export_md = true;
                        }
                    });
                });
                let mut agents: Vec<String> = activity.iter().map(|e| e.agent.clone()).collect();
                agents.sort();
                agents.dedup();
                let mut sess_ids: Vec<u32> = activity.iter().map(|e| e.session).filter(|n| *n > 0).collect();
                sess_ids.sort_unstable();
                sess_ids.dedup();
                let filter_w = ((ui.available_width() - 2.0 * ui.spacing().item_spacing.x) / 3.0).floor().max(60.0);
                ui.horizontal(|ui| {
                    egui::ComboBox::from_id_salt("act_agent")
                        .selected_text(self.act_agent.clone().unwrap_or_else(|| "Any agent".into()))
                        .width(filter_w)
                        .show_ui(ui, |ui| {
                            ui.selectable_value(&mut self.act_agent, None, "Any agent");
                            for a in &agents {
                                ui.selectable_value(&mut self.act_agent, Some(a.clone()), a);
                            }
                        });
                    egui::ComboBox::from_id_salt("act_session")
                        .selected_text(self.act_session.map(|s| format!("#{s}")).unwrap_or_else(|| "Any session".into()))
                        .width(filter_w)
                        .show_ui(ui, |ui| {
                            ui.selectable_value(&mut self.act_session, None, "Any session");
                            for s in &sess_ids {
                                ui.selectable_value(&mut self.act_session, Some(*s), format!("#{s}"));
                            }
                        });
                    egui::ComboBox::from_id_salt("act_status")
                        .selected_text(match self.act_status {
                            ActivityStatus::All => "Any status",
                            ActivityStatus::Ok => "Exit 0",
                            ActivityStatus::Failed => "Non-zero exit",
                            ActivityStatus::Other => "Other / none",
                        })
                        .width(filter_w)
                        .show_ui(ui, |ui| {
                            ui.selectable_value(&mut self.act_status, ActivityStatus::All, "Any status");
                            ui.selectable_value(&mut self.act_status, ActivityStatus::Ok, "Exit 0");
                            ui.selectable_value(&mut self.act_status, ActivityStatus::Failed, "Non-zero exit");
                            ui.selectable_value(&mut self.act_status, ActivityStatus::Other, "Other / none");
                        });
                });
                let filter = ActivityFilter {
                    agent: self.act_agent.clone(),
                    session: self.act_session,
                    status: self.act_status,
                };
                let shown_count = activity.iter().filter(|e| activity_matches(&filter, e)).count();
                ui.label(small(format!("Showing {shown_count} of {} events", activity.len()), pal().on_var));
                egui::ScrollArea::vertical()
                    .id_salt("activity_scroll")
                    .auto_shrink([false, false])
                    .show(ui, |ui| {
                        if activity.is_empty() {
                            ui.label(small("No activity yet.", pal().on_var));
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
                            ui.separator();
                            card(ui, pal().outline_var, |ui| {
                                ui.horizontal(|ui| {
                                    dot(ui, color);
                                    ui.label(mono(tag.clone()).color(color));
                                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| match &e.status {
                                        Some(s) if s == "exit 0" => ui.label(small(s.clone(), pal().success)),
                                        Some(s) => ui.label(small(s.clone(), pal().tertiary)),
                                        None => ui.label(small(e.time.clone(), pal().on_var)),
                                    });
                                });
                                ui.add(egui::Label::new(mono(shown).color(pal().on_var)).wrap());
                                if long {
                                    let label = if expanded {
                                        "Show less".to_string()
                                    } else {
                                        format!("Show all ({} lines)", e.text.lines().count())
                                    };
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
                if do_export_json {
                    self.export_activity();
                }
                if do_export_md {
                    self.export_runbook();
                }
            }
        }
        if collapse {
            self.panel_collapsed = true;
            hub.update_settings(|s| s.panel_collapsed = true);
        }
        let _ = ctx;
    }

    fn show_right_panel(&mut self, ui: &mut egui::Ui, ctx: &egui::Context, data: &RightPanelData<'_>) {
        let pending_all = data.pending_all;
        let paused = data.paused;
        let hub = self.hub.clone();
        let pending_count = pending_all.len();
        let cur_mode = self.current().map(|c| c.mode());
        if self.panel_collapsed {
            let mut expand: Option<RightTab> = None;
            let mut toggle_pause = false;
            let mut pick_mode: Option<SessionMode> = None;
            egui::Panel::right("side_collapsed")
                .exact_size(46.0)
                .show_separator_line(false)
                .frame(Frame::new().fill(pal().low).inner_margin(Margin::symmetric(6, 4)))
                .show(ui, |ui| {
                    // Centre the icon column vertically in the rail.
                    // Heights match the 26 px buttons and 6 px item spacing below:
                    // 316 px with the AI mode group, 166 px without it.
                    let column_h = if cur_mode.is_some() { 316.0 } else { 166.0 };
                    ui.add_space(((ui.available_height() - column_h) * 0.5).max(0.0));
                    ui.vertical_centered(|ui| {
                        if icons::icon_button(ui, Icon::ChevronLeft, 18, "Expand Agents / Approvals / Activity panel", false).clicked() {
                            expand = Some(RightTab::Agents);
                        }
                        ui.add_space(4.0);
                        if icons::icon_button(ui, Icon::Robot, 18, "Agents", self.right_tab == RightTab::Agents).clicked() {
                            expand = Some(RightTab::Agents);
                        }
                        let badge = (pending_count > 0).then(|| pending_count.to_string());
                        let shield = icons::icon_button_badged(
                            ui,
                            Icon::Shield,
                            18,
                            &format!("Approvals{}", if pending_count > 0 { format!(" ({pending_count} pending)") } else { String::new() }),
                            self.right_tab == RightTab::Approvals,
                            badge.as_deref(),
                        );
                        if shield.clicked() {
                            expand = Some(RightTab::Approvals);
                        }
                        if icons::icon_button(ui, Icon::Pulse, 18, "Activity", self.right_tab == RightTab::Activity).clicked() {
                            expand = Some(RightTab::Activity);
                        }
                        ui.add_space(8.0);
                        if icons::icon_button(
                            ui,
                            if paused { Icon::Play } else { Icon::Pause },
                            18,
                            if paused { "Resume AI access" } else { "Pause AI" },
                            paused,
                        )
                        .clicked()
                        {
                            toggle_pause = true;
                        }
                        // AI mode for the current session (moved here from the session toolbar).
                        if let Some(mode) = cur_mode {
                            ui.add_space(8.0);
                            ui.separator();
                            ui.add_space(2.0);
                            for m in SessionMode::ALL {
                                let tip = format!("AI mode: {} · {}", m.label(), mode_description(m));
                                if icons::icon_button(ui, mode_icon(m), 18, &tip, m == mode).clicked() {
                                    pick_mode = Some(m);
                                }
                            }
                        }
                    });
                });
            if toggle_pause {
                self.toggle_pause();
            }
            if let Some(m) = pick_mode
                && let Some(cur) = self.current()
            {
                set_session_mode(&hub, &cur, m);
            }
            if let Some(tab) = expand {
                self.right_tab = tab;
                self.panel_collapsed = false;
                hub.update_settings(|s| s.panel_collapsed = false);
            }
            return;
        }

        let panel_max = panel_max_width(self.window_width);
        let effective_w = self.panel_width.min(panel_max).max(280.0);
        let resp = egui::Panel::right("side")
            .resizable(true)
            .default_size(effective_w)
            .min_size(280.0)
            .max_size(panel_max)
            .show_separator_line(false)
            .frame(Frame::new().fill(pal().low).inner_margin(Margin::symmetric(12, 4)))
            .show(ui, |ui| {
                self.right_panel_contents(ui, ctx, data);
            });
        let width = resp.response.rect.width();
        let clamped = width.clamp(280.0, panel_max);
        if (clamped - self.panel_width).abs() > 0.5 {
            self.panel_width = clamped;
            self.panel_width_dirty = true;
        }
        if self.panel_width_dirty && !ctx.input(|i| i.pointer.primary_down()) {
            let w = self.panel_width;
            hub.update_settings(|s| s.panel_width = w);
            self.panel_width_dirty = false;
        }
    }

    fn session_toolbar(&mut self, ui: &mut egui::Ui, cur: &Arc<Session>, ctx: &egui::Context) {
        let hub = self.hub.clone();
        let mut do_rename = false;
        let mut do_share = false;
        let mut do_private = false;
        let mut do_copy_code = false;
        let mut do_split = false;
        let mut do_unsplit = false;
        let mut do_switch_orientation = false;
        let mut do_reconnect = false;
        let mut do_close = false;
        ui.horizontal(|ui| {
            let name = cur.name();
            let addr = cur
                .ssh_args
                .as_deref()
                .map(|a| crate::settings::default_host_name("", a))
                .unwrap_or_else(|| "local shell".to_string());
            // The session name is on its tab, so the toolbar shows only the
            // destination when it adds information (custom-named sessions) and
            // never repeats the name.
            if show_session_addr(&name, &addr) {
                ui.label(small(shorten(&addr, 32), pal().on_var));
            }
                                    ui.label(small(format!("up {}", fmt_elapsed(cur.uptime())), pal().on_var));
            let (r, c) = cur.parser.lock().unwrap_or_else(|e| e.into_inner()).screen().size();
            ui.label(small(format!("{} × {}", c.get(), r.get()), pal().on_var));
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                ui.spacing_mut().item_spacing.x = 6.0;
                // this row is laid out right to left, so add the pieces in reverse
                let resp = icons::icon_button(ui, Icon::Ellipsis, 17, "Session actions: share, rename, split, reconnect, close", false);
                egui::Popup::menu(&resp).show(|ui| {
                    ui.set_min_width(190.0);
                    if ui.button("Rename session…").clicked() {
                        do_rename = true;
                        ui.close();
                    }
                    if cur.mode() == SessionMode::Private {
                        if ui.button("Share with AI (Auto)").clicked() {
                            do_share = true;
                            ui.close();
                        }
                    } else if ui.button("Stop sharing (Private)").clicked() {
                        do_private = true;
                        ui.close();
                    }
                    if ui.button(format!("Copy join code ({})", cur.code)).clicked() {
                        do_copy_code = true;
                        ui.close();
                    }
                    ui.separator();
                    if self.other.is_some() {
                        if ui.button("Unsplit view").clicked() {
                            do_unsplit = true;
                            ui.close();
                        }
                        if ui
                            .button(if self.split_vertical { "Stack top / bottom" } else { "Place side by side" })
                            .clicked()
                        {
                            do_switch_orientation = true;
                            ui.close();
                        }
                    } else if ui.button("Split with another session").clicked() {
                        do_split = true;
                        ui.close();
                    }
                    if !cur.alive.load(Ordering::SeqCst) && ui.button("Reconnect").clicked() {
                        do_reconnect = true;
                        ui.close();
                    }
                    ui.separator();
                    if ui.button("Close session").clicked() {
                        do_close = true;
                        ui.close();
                    }
                });
                if ui.link("Copy").clicked() {
                    do_copy_code = true;
                }
                ui.label(mono(cur.code.clone()));
                ui.label(small("Join code", pal().on_var));
            });
        });
        if cur.ai_waiting.load(Ordering::SeqCst) {
            pill(ui, pal().tertiary, "AI waiting for you to stop typing", pal().tertiary);
        }
        if cur.ai_typing.load(Ordering::SeqCst) {
            let who = cur.typing_agent.lock().unwrap_or_else(|e| e.into_inner()).clone();
            let col = agent_color(if who.is_empty() { "AI" } else { &who });
            pill(ui, col, "AI is typing…", col);
        }
        if let Some(r) = cur.running() {
            let col = agent_color(&r.agent);
            ui.horizontal_wrapped(|ui| {
                dot(ui, col);
                let cmd = r.cmd.lines().next().unwrap_or("");
                ui.label(small(
                    format!("{} running: {}", shorten(&r.agent, 14), shorten(cmd, 20)),
                    pal().on,
                ));
                ui.label(mono(fmt_elapsed(r.started.elapsed())).color(col));
                if icons::icon_text_button_small(ui, Icon::Stop, "Stop", false)
                    .on_hover_text("Send Ctrl-C to stop this command")
                    .clicked()
                {
                    hub.stop_agent(cur);
                }
            });
        }
        if do_rename {
            self.renaming = Some((cur.id, cur.name()));
            self.rename_focus = true;
        }
        if do_share {
            set_session_mode(&hub, cur, SessionMode::Auto);
        }
        if do_private {
            set_session_mode(&hub, cur, SessionMode::Private);
        }
        if do_copy_code {
            self.copy_join_code(ctx, cur);
        }
        if do_split {
            self.toggle_split();
        }
        if do_unsplit {
            self.other = None;
            self.active_second = false;
        }
        if do_switch_orientation {
            self.split_vertical = !self.split_vertical;
        }
        if do_reconnect {
            hub.reconnect(cur.id);
        }
        if do_close {
            hub.remove(cur.id);
            if self.selected == Some(cur.id) {
                self.selected = None;
            }
        }
    }

    fn host_dialogs(&mut self, ctx: &egui::Context) {
        let Some(mut dlg) = self.host_dialog.take() else { return };
        let mut open = true;
        let mut save = false;
        let mut cancel = false;
        let editing = matches!(dlg, HostDialog::Edit { .. });
        match &mut dlg {
            HostDialog::Add { name, args, group } | HostDialog::Edit { name, args, group, .. } => {
                let title = if editing { "Edit host" } else { "Add host" };
                egui::Window::new(title)
                    .open(&mut open)
                    .collapsible(false)
                    .resizable(false)
                    .anchor(egui::Align2::CENTER_CENTER, [0.0, 0.0])
                    .frame(window_frame())
                    .show(ctx, |ui| {
                        ui.label(small("Name", pal().on_var));
                        let r = ui.add(egui::TextEdit::singleline(name).align(egui::Align2::LEFT_CENTER).desired_width(280.0));
                        ui.label(small("ssh arguments (e.g. user@host -p 2222)", pal().on_var));
                        ui.add(egui::TextEdit::singleline(args).align(egui::Align2::LEFT_CENTER).desired_width(280.0));
                        ui.label(small("Group (optional)", pal().on_var));
                        ui.add(egui::TextEdit::singleline(group).align(egui::Align2::LEFT_CENTER).desired_width(280.0));
                        if editing && r.lost_focus() && ui.input(|i| i.key_pressed(Key::Enter)) {
                            save = true;
                        }
                        ui.add_space(6.0);
                        ui.horizontal(|ui| {
                            if primary_btn(ui, "Save", false).clicked() {
                                save = true;
                            }
                            if secondary_btn(ui, "Cancel", false).clicked() {
                                cancel = true;
                            }
                        });
                    });
            }
            HostDialog::Rename { name, .. } => {
                egui::Window::new("Rename host")
                    .open(&mut open)
                    .collapsible(false)
                    .resizable(false)
                    .anchor(egui::Align2::CENTER_CENTER, [0.0, 0.0])
                    .frame(window_frame())
                    .show(ctx, |ui| {
                        ui.label(small("Host name", pal().on_var));
                        let r = ui.add(egui::TextEdit::singleline(name).align(egui::Align2::LEFT_CENTER).desired_width(280.0));
                        if r.lost_focus() && ui.input(|i| i.key_pressed(Key::Enter)) {
                            save = true;
                        }
                        ui.add_space(6.0);
                        ui.horizontal(|ui| {
                            if primary_btn(ui, "Save", false).clicked() {
                                save = true;
                            }
                            if secondary_btn(ui, "Cancel", false).clicked() {
                                cancel = true;
                            }
                        });
                    });
            }
            HostDialog::Group { group, .. } => {
                egui::Window::new("Move host to group")
                    .open(&mut open)
                    .collapsible(false)
                    .resizable(false)
                    .anchor(egui::Align2::CENTER_CENTER, [0.0, 0.0])
                    .frame(window_frame())
                    .show(ctx, |ui| {
                        ui.label(small("Group name (empty = Ungrouped)", pal().on_var));
                        let r = ui.add(egui::TextEdit::singleline(group).align(egui::Align2::LEFT_CENTER).desired_width(280.0));
                        if r.lost_focus() && ui.input(|i| i.key_pressed(Key::Enter)) {
                            save = true;
                        }
                        ui.add_space(6.0);
                        ui.horizontal(|ui| {
                            if primary_btn(ui, "Save", false).clicked() {
                                save = true;
                            }
                            if secondary_btn(ui, "Cancel", false).clicked() {
                                cancel = true;
                            }
                        });
                    });
            }
            HostDialog::NewGroup { name } => {
                egui::Window::new("New group")
                    .open(&mut open)
                    .collapsible(false)
                    .resizable(false)
                    .anchor(egui::Align2::CENTER_CENTER, [0.0, 0.0])
                    .frame(window_frame())
                    .show(ctx, |ui| {
                        ui.label(small("Group name", pal().on_var));
                        let r = ui.add(egui::TextEdit::singleline(name).align(egui::Align2::LEFT_CENTER).desired_width(280.0));
                        if r.lost_focus() && ui.input(|i| i.key_pressed(Key::Enter)) {
                            save = true;
                        }
                        ui.add_space(6.0);
                        ui.horizontal(|ui| {
                            if primary_btn(ui, "Create", false).clicked() {
                                save = true;
                            }
                            if secondary_btn(ui, "Cancel", false).clicked() {
                                cancel = true;
                            }
                        });
                    });
            }
            HostDialog::RenameGroup { name, .. } => {
                egui::Window::new("Rename group")
                    .open(&mut open)
                    .collapsible(false)
                    .resizable(false)
                    .anchor(egui::Align2::CENTER_CENTER, [0.0, 0.0])
                    .frame(window_frame())
                    .show(ctx, |ui| {
                        ui.label(small("Group name", pal().on_var));
                        let r = ui.add(egui::TextEdit::singleline(name).align(egui::Align2::LEFT_CENTER).desired_width(280.0));
                        if r.lost_focus() && ui.input(|i| i.key_pressed(Key::Enter)) {
                            save = true;
                        }
                        ui.add_space(6.0);
                        ui.horizontal(|ui| {
                            if primary_btn(ui, "Save", false).clicked() {
                                save = true;
                            }
                            if secondary_btn(ui, "Cancel", false).clicked() {
                                cancel = true;
                            }
                        });
                    });
            }
            HostDialog::Delete { name, .. } => {
                egui::Window::new("Delete host")
                    .open(&mut open)
                    .collapsible(false)
                    .resizable(false)
                    .anchor(egui::Align2::CENTER_CENTER, [0.0, 0.0])
                    .frame(window_frame())
                    .show(ctx, |ui| {
                        ui.label(small(format!("Delete \"{name}\" from saved hosts?"), pal().on));
                        ui.add_space(8.0);
                        ui.horizontal(|ui| {
                            if danger_btn(ui, "Delete").clicked() {
                                save = true;
                            }
                            if secondary_btn(ui, "Cancel", false).clicked() {
                                cancel = true;
                            }
                        });
                    });
            }
            HostDialog::DeleteGroup { name } => {
                egui::Window::new("Delete group")
                    .open(&mut open)
                    .collapsible(false)
                    .resizable(false)
                    .anchor(egui::Align2::CENTER_CENTER, [0.0, 0.0])
                    .frame(window_frame())
                    .show(ctx, |ui| {
                        ui.label(small(
                            format!("Delete group \"{name}\"? Its hosts move to Ungrouped."),
                            pal().on,
                        ));
                        ui.add_space(8.0);
                        ui.horizontal(|ui| {
                            if danger_btn(ui, "Delete group").clicked() {
                                save = true;
                            }
                            if secondary_btn(ui, "Cancel", false).clicked() {
                                cancel = true;
                            }
                        });
                    });
            }
        }
        if open && cancel_pressed(ctx) {
            cancel = true;
        }
        if save {
            open = false;
            let hub = self.hub.clone();
            match &dlg {
                HostDialog::Add { name, args, group } => {
                    let (name, args, group) = (name.trim().to_string(), args.trim().to_string(), group.trim().to_string());
                    if !name.is_empty() && !args.is_empty() {
                        hub.update_settings(|st| {
                            if !group.is_empty() && !st.host_groups.iter().any(|g| g == &group) {
                                st.host_groups.push(group.clone());
                            }
                            st.hosts.push(SavedHost { name, args, group, last_used: None, order: None });
                        });
                    }
                }
                HostDialog::Edit { idx, name, args, group } => {
                    let idx = *idx;
                    let (name, args, group) = (name.trim().to_string(), args.trim().to_string(), group.trim().to_string());
                    if !name.is_empty() && !args.is_empty() {
                        hub.update_settings(|st| {
                            if let Some(h) = st.hosts.get_mut(idx) {
                                if h.group.trim() != group {
                                    h.order = None;
                                }
                                h.name = name.clone();
                                h.args = args.clone();
                                h.group = group.clone();
                            }
                            if !group.is_empty() && !st.host_groups.iter().any(|g| g == &group) {
                                st.host_groups.push(group.clone());
                            }
                        });
                    }
                }
                HostDialog::Rename { idx, name } => {
                    let idx = *idx;
                    let name = name.trim().to_string();
                    if !name.is_empty() {
                        hub.update_settings(|st| {
                            if let Some(h) = st.hosts.get_mut(idx) {
                                h.name = name;
                            }
                        });
                    }
                }
                HostDialog::Group { idx, group } => {
                    let idx = *idx;
                    let group = group.trim().to_string();
                    hub.update_settings(|st| {
                        if let Some(h) = st.hosts.get_mut(idx) {
                            if h.group.trim() != group {
                                h.order = None;
                            }
                            h.group = group.clone();
                        }
                        if !group.is_empty() && !st.host_groups.iter().any(|g| g == &group) {
                            st.host_groups.push(group.clone());
                        }
                    });
                }
                HostDialog::Delete { idx, .. } => {
                    let idx = *idx;
                    hub.update_settings(|st| {
                        if idx < st.hosts.len() {
                            st.hosts.remove(idx);
                        }
                    });
                }
                HostDialog::NewGroup { name } => {
                    let name = name.trim().to_string();
                    if !name.is_empty() && name != "Ungrouped" {
                        hub.update_settings(|st| {
                            if !st.host_groups.iter().any(|g| g == &name) {
                                st.host_groups.push(name.clone());
                            }
                        });
                    }
                }
                HostDialog::RenameGroup { from, name } => {
                    let from = from.trim().to_string();
                    let name = name.trim().to_string();
                    if !name.is_empty() && name != "Ungrouped" && name != from {
                        hub.update_settings(|st| {
                            for h in st.hosts.iter_mut() {
                                if h.group.trim() == from {
                                    h.group = name.clone();
                                }
                            }
                            if let Some(pos) = st.host_groups.iter().position(|g| *g == from) {
                                st.host_groups[pos] = name.clone();
                            } else {
                                st.host_groups.push(name.clone());
                            }
                            let mut seen = std::collections::HashSet::new();
                            st.host_groups.retain(|g| seen.insert(g.clone()));
                            if let Some(pos) = st.collapsed_host_groups.iter().position(|g| *g == from) {
                                st.collapsed_host_groups[pos] = name.clone();
                            }
                        });
                    }
                }
                HostDialog::DeleteGroup { name } => {
                    let name = name.trim().to_string();
                    hub.update_settings(|st| {
                        for h in st.hosts.iter_mut() {
                            if h.group.trim() == name {
                                h.group.clear();
                                h.order = None;
                            }
                        }
                        st.host_groups.retain(|g| *g != name);
                        st.collapsed_host_groups.retain(|g| *g != name);
                    });
                }
            }
        }
        if open && !cancel && !save {
            self.host_dialog = Some(dlg);
        }
    }

    /// Rename-session prompt. Applies on Enter or Save, cancels on Esc or Cancel.
    fn rename_window(&mut self, ctx: &egui::Context) {
        let Some((id, mut name)) = self.renaming.clone() else { return };
        let mut open = true;
        let mut save = false;
        let mut cancel = false;
        egui::Window::new("Rename session")
            .open(&mut open)
            .collapsible(false)
            .resizable(false)
            .anchor(egui::Align2::CENTER_CENTER, [0.0, 0.0])
            .frame(window_frame())
            .show(ctx, |ui| {
                ui.label(small("Session name", pal().on_var));
                let r = ui.add(egui::TextEdit::singleline(&mut name).align(egui::Align2::LEFT_CENTER).desired_width(280.0));
                if self.rename_focus {
                    r.request_focus();
                    self.rename_focus = false;
                }
                if r.lost_focus() && ui.input(|i| i.key_pressed(Key::Enter)) {
                    save = true;
                }
                ui.add_space(6.0);
                ui.horizontal(|ui| {
                    if primary_btn(ui, "Save", false).clicked() {
                        save = true;
                    }
                    if secondary_btn(ui, "Cancel", false).clicked() {
                        cancel = true;
                    }
                });
            });
        if cancel_pressed(ctx) {
            cancel = true;
        }
        if save {
            if !name.trim().is_empty() {
                self.hub.rename(id, &name);
            }
            self.renaming = None;
            self.rename_focus = false;
        } else if cancel || !open {
            self.renaming = None;
            self.rename_focus = false;
        } else {
            self.renaming = Some((id, name));
        }
    }

    fn search_bar(&mut self, ui: &mut egui::Ui, s: &Arc<Session>, ctx: &egui::Context) {
        let raw_total = s.raw.lock().unwrap_or_else(|e| e.into_inner()).total();
        let (rows, cols) = {
            let p = s.parser.lock().unwrap_or_else(|e| e.into_inner());
            let (r, c) = p.screen().size();
            (r.get(), c.get())
        };
        let key = (s.id, self.search_query.clone(), raw_total, cols, rows);
        if self.search_cache_key.as_ref() != Some(&key) {
            let hits = if self.search_query.is_empty() {
                vec![]
            } else {
                let mut p = s.parser.lock().unwrap_or_else(|e| e.into_inner());
                search_parser(&mut p, &self.search_query)
            };
            self.search_hits = hits;
            self.search_cache_key = Some(key);
            self.search_current = 0;
            self.search_jump_pending = true;
        }
        if self.search_hits.is_empty() {
            self.search_current = 0;
        } else if self.search_current >= self.search_hits.len() {
            self.search_current = self.search_hits.len() - 1;
        }
        if self.search_jump_pending {
            if let Some(hit) = self.search_hits.get(self.search_current) {
                scroll_to_hit(s, hit);
            }
            self.search_jump_pending = false;
        }
        let mut close = false;
        let mut step: i32 = 0;
        if ctx.input_mut(|i| i.consume_key(egui::Modifiers::SHIFT, Key::Enter)) {
            step = -1;
        } else if ctx.input_mut(|i| i.consume_key(egui::Modifiers::NONE, Key::Enter)) {
            step = 1;
        }
        if ctx.input_mut(|i| i.consume_key(egui::Modifiers::NONE, Key::Escape)) {
            close = true;
        }
        ui.add_space(2.0);
        ui.horizontal_wrapped(|ui| {
            Frame::new()
                .fill(pal().lowest)
                .stroke(Stroke::new(1.0, pal().outline_var))
                .corner_radius(CornerRadius::same(R_CTRL))
                .inner_margin(Margin::symmetric(8, 3))
                .show(ui, |ui| {
                    ui.horizontal(|ui| {
                        let (r, _) = ui.allocate_exact_size(Vec2::splat(13.0), Sense::hover());
                        icons::paint_icon(ui.painter(), r, Icon::Search, pal().on_var);
                        let w = (ui.available_width() - 185.0).max(80.0);
                        let resp = ui.add(
                            egui::TextEdit::singleline(&mut self.search_query)
                                .frame(Frame::NONE)
                                .align(egui::Align2::LEFT_CENTER)
                                .hint_text("Search scrollback")
                                .desired_width(w),
                        );
                        if self.search_focus {
                            resp.request_focus();
                            self.search_focus = false;
                        }
                        if resp.changed() {
                            self.search_cache_key = None;
                            self.search_jump_pending = true;
                        }
                    });
                });
            let count = if self.search_query.is_empty() {
                "0/0".to_string()
            } else if self.search_hits.is_empty() {
                "No matches".to_string()
            } else {
                format!("{}/{}", self.search_current + 1, self.search_hits.len())
            };
            ui.label(small(count, pal().on_var));
            if icons::icon_button(ui, Icon::ChevronUp, 14, "Previous match (Shift+Enter)", false).clicked() {
                step = -1;
            }
            if icons::icon_button(ui, Icon::ChevronDown, 14, "Next match (Enter)", false).clicked() {
                step = 1;
            }
            if icons::icon_button(ui, Icon::Close, 14, "Close search (Esc)", false).clicked() {
                close = true;
            }
        });
        if step != 0 && !self.search_hits.is_empty() {
            let n = self.search_hits.len();
            self.search_current = if step > 0 {
                (self.search_current + 1) % n
            } else {
                (self.search_current + n - 1) % n
            };
            scroll_to_hit(s, &self.search_hits[self.search_current]);
            self.search_jump_pending = false;
        }
        if close {
            self.search_open = false;
            self.search_focus = false;
            ctx.request_repaint();
        }
    }

    fn paste_confirm_window(&mut self, ctx: &egui::Context) {
        let Some(c) = self.paste_confirm.clone() else { return };
        let session_label = match self.hub.get(c.session) {
            Some(s) => format!("#{} · {}", s.id, shorten(&s.name(), 24)),
            None => format!("#{} (closed)", c.session),
        };
        let lines = c.text.lines().count().max(1);
        let preview = truncate_output(&c.text.replace('\t', "    "), 6, 500);
        let mut open = true;
        let mut do_paste = false;
        let mut cancel = false;
        egui::Window::new("Paste multiple lines?")
            .open(&mut open)
            .collapsible(false)
            .resizable(false)
            .anchor(egui::Align2::CENTER_CENTER, [0.0, 0.0])
            .frame(window_frame())
            .show(ctx, |ui| {
                ui.set_width(420.0);
                ui.label(small(
                    format!("Paste {lines} lines into session {session_label}? A multi-line paste can run commands before you see them."),
                    pal().tertiary,
                ));
                ui.add_space(4.0);
                Frame::new()
                    .fill(pal().lowest)
                    .corner_radius(CornerRadius::same(6))
                    .inner_margin(Margin::same(8))
                    .show(ui, |ui| {
                        ui.set_width(ui.available_width());
                        ui.add(egui::Label::new(mono(preview.clone())).wrap());
                    });
                ui.add_space(6.0);
                ui.horizontal(|ui| {
                    if primary_btn(ui, "Paste", false).clicked() {
                        do_paste = true;
                    }
                    if secondary_btn(ui, "Cancel", false).clicked() {
                        cancel = true;
                    }
                });
            });
        if ctx.input_mut(|i| i.consume_key(egui::Modifiers::NONE, Key::Escape)) {
            cancel = true;
        }
        if do_paste {
            if let Some(c) = self.paste_confirm.take()
                && let Some(s) = self.hub.get(c.session)
            {
                self.sel = None;
                *s.scroll.lock().unwrap_or_else(|e| e.into_inner()) = 0;
                s.write_human(c.text.as_bytes());
            }
        } else if cancel || !open {
            self.paste_confirm = None;
        }
    }

    /// Open Settings -> MCP & agents, where the Connect an AI agent setup lives.
    fn open_settings_mcp(&mut self) {
        self.show_settings = true;
        self.settings_section = SettingsSection::Mcp;
        self.settings_scroll_epoch = self.settings_scroll_epoch.wrapping_add(1);
        self.recordings = list_recordings();
        self.confirm_regen = false;
        self.conn_test_started = None;
    }

    fn connect_agent_group(&mut self, ui: &mut egui::Ui, status: &str) {
        let mut regen = false;
        let hub = self.hub.clone();
        let scoped_session = if self.conn_scope == 1 { self.current() } else { None };
        if let Some(sc) = &scoped_session {
            sc.shared.store(true, Ordering::SeqCst);
        }
        let url = match &scoped_session {
            Some(sc) => format!("{status}/session/{}", sc.id),
            None => status.to_string(),
        };
        let name = match &scoped_session {
            Some(sc) => format!("termshare-session-{}", sc.id),
            None => "termshare".to_string(),
        };
        let token = hub.token.lock().unwrap_or_else(|e| e.into_inner()).clone();
        let masked = mask_token(&token);
        let clients = hub.client_snapshot();
        let has_cur = self.current().is_some();
        let cur_label = self
            .current()
            .map(|c| format!("Only session {}", c.id))
            .unwrap_or_else(|| "Only current session".to_string());
        settings_group(
            ui,
            "Connect an AI agent",
            "Connect Claude Code, Codex, OpenCode or any MCP client. The agent can then see and control the sessions you share.",
            |ui| {
                ui.horizontal(|ui| {
                    ui.label(small("Scope", pal().on_var));
                    ui.selectable_value(&mut self.conn_scope, 0, "All shared sessions");
                    ui.add_enabled_ui(has_cur, |ui| {
                        ui.selectable_value(&mut self.conn_scope, 1, cur_label.clone());
                    });
                });
                if scoped_session.is_some() {
                    ui.label(small(
                        "This endpoint controls only that session, so an agent can join mid-way without knowing ids. The session becomes shared while this scope is selected.",
                        pal().tertiary,
                    ));
                } else {
                    ui.label(small(
                        "Agents see only sessions whose AI mode is shared (Read-only, Type-only or Auto). Set it in the session toolbar or sidebar.",
                        pal().on_var,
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
                {
                        snippet(ui, "url", "Endpoint", &url, &url, &mut self.copied);
                        ui.label(small("Token is masked on screen; Copy puts the real value on your clipboard.", pal().on_var));
                        ui.add_space(4.0);
                        match self.conn_tab {
                            ConnTab::Claude => {
                                ui.label(small("Claude Code — run this command:", pal().on_var));
                                let full = claude_mcp_command(&url, &token);
                                let shown = claude_mcp_command(&url, &masked);
                                snippet(ui, "cc_cmd", "claude mcp add (verified with Claude Code 2.1.339)", &shown, &full, &mut self.copied);
                                ui.label(small(
                                    "Adds an HTTP MCP server with the Authorization header. Docs: docs.claude.com/en/docs/claude-code/mcp",
                                    pal().on_var,
                                ));
                            }
                            ConnTab::Codex => {
                                ui.label(small("Codex — add this to ~/.codex/config.toml:", pal().on_var));
                                let full = codex_toml(&url, &token);
                                let shown = codex_toml(&url, &masked);
                                snippet(ui, "cx_toml", "config.toml — static Authorization header", &shown, &full, &mut self.copied);
                                ui.add_space(4.0);
                                ui.label(small("Or keep the token in an environment variable:", pal().on_var));
                                let env_toml = codex_env_toml(&url);
                                snippet(ui, "cx_env_toml", "config.toml — bearer_token_env_var", &env_toml, &env_toml, &mut self.copied);
                                ui.add_space(4.0);
                                let ex_full = codex_env_export(&token);
                                let ex_shown = codex_env_export(&masked);
                                snippet(ui, "cx_env", "PowerShell — set the token for this session", &ex_shown, &ex_full, &mut self.copied);
                                ui.label(small(
                                    "bash/zsh: export TERMSHARE_TOKEN=\"<token>\". Verified with codex-cli 0.174.0. Docs: learn.chatgpt.com/docs/extend/mcp",
                                    pal().on_var,
                                ));
                            }
                            ConnTab::OpenCode => {
                                ui.label(small("OpenCode — save as opencode.json in your project (or the global config):", pal().on_var));
                                let full = opencode_config(&url, &token);
                                let shown = opencode_config(&url, &masked);
                                snippet(ui, "oc_json", "opencode.json — OpenCode v2 schema (tested with opencode 2.4.6)", &shown, &full, &mut self.copied);
                                ui.add_space(4.0);
                                ui.label(small("Or add it with the CLI:", pal().on_var));
                                let cli_full = opencode_cli(&url, &token);
                                let cli_shown = opencode_cli(&url, &masked);
                                snippet(ui, "oc_cli", "opencode mcp add", &cli_shown, &cli_full, &mut self.copied);
                                ui.label(small(
                                    "OpenCode v2 nests servers under mcp.servers (v1 used mcp.<name>). Docs: dev.opencode.ai/docs/mcp-servers/",
                                    pal().on_var,
                                ));
                            }
                            ConnTab::Other => {
                                ui.label(small("Other MCP clients — JSON config (field names vary slightly by client):", pal().on_var));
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
                                    pal().on_var,
                                ));
                                let just = self.copied.is_some_and(|(k, t)| k == "brief" && t.elapsed() < Duration::from_millis(1800));
                                if primary_btn(ui, if just { "Copied instructions" } else { "Copy instructions for any AI" }, true).clicked() {
                                    ui.ctx().copy_text(agent_instructions(&url, &token, scoped_session.as_ref().map(|s| s.id)));
                                    self.copied = Some(("brief", Instant::now()));
                                    ui.ctx().request_repaint_after(Duration::from_millis(1900));
                                }
                            }
                        }
                }
                ui.separator();
                ui.horizontal_wrapped(|ui| {
                    if secondary_btn(ui, "Test connection", false).clicked() {
                        self.conn_test_started = Some(Instant::now());
                        ui.ctx().request_repaint();
                    }
                    if !self.confirm_regen
                        && secondary_btn(ui, "Regenerate token…", false)
                            .on_hover_text("Rotate the bearer token; connected agents will be refused until reconfigured")
                            .clicked()
                    {
                        self.confirm_regen = true;
                    }
                });
                if !clients.is_empty() {
                    let names: Vec<String> = clients
                        .iter()
                        .map(|(_, c)| format!("{} ({} call{})", c.name, c.calls, if c.calls == 1 { "" } else { "s" }))
                        .collect();
                    ui.label(small(format!("Connected: {}", names.join(", ")), pal().success));
                } else if let Some(t) = self.conn_test_started {
                    ui.label(small(
                        format!(
                            "Waiting for an agent to connect… Ask it to list termshare sessions (checking {}s)",
                            t.elapsed().as_secs()
                        ),
                        pal().tertiary,
                    ));
                } else {
                    ui.label(small("No agent connected yet. Use Test connection after configuring an agent.", pal().on_var));
                }
                if self.confirm_regen {
                    ui.add_space(4.0);
                    card(ui, pal().error, |ui| {
                        ui.label(small(
                            "Regenerate the token? Every connected agent will be refused until you paste the new token into its config.",
                            pal().error,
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
            },
        );
        if regen {
            hub.rotate_token();
            self.confirm_regen = false;
            self.conn_test_started = None;
            self.toast("Token regenerated — connected agents must reconnect with the new token");
        }
    }
}

impl eframe::App for App {
    fn ui(&mut self, ui: &mut egui::Ui, _frame: &mut eframe::Frame) {
        let ctx = ui.ctx().clone();
        self.track_window_geometry(&ctx);
        let win_w = ctx
            .input(|i| i.viewport().inner_rect.map(|r| r.width()))
            .unwrap_or(self.window_width);
        self.window_width = win_w;
        self.window_narrow = win_w < NARROW_WINDOW_WIDTH;
        if !self.window_narrow {
            self.narrow_hosts_override = false;
        }
        self.hosts_effective_collapsed = self.hosts_collapsed || (self.window_narrow && !self.narrow_hosts_override);
        // A click anywhere drops approval keyboard focus; clicking a card's header
        // below re-arms it for that card only.
        if ctx.input(|i| i.pointer.any_click()) {
            self.approval_focus = None;
        }

        // window state: focus tracking (for toasts), tray hide-on-close, "show" requests
        self.hub.window_focused.store(ctx.input(|i| i.focused), Ordering::SeqCst);
        if ctx.input(|i| i.viewport().close_requested()) {
            self.save_window_geometry();
        }
        if ctx.input(|i| i.viewport().close_requested())
            && self._tray.is_some()
            && self.hub.settings.lock().unwrap_or_else(|e| e.into_inner()).close_to_tray
            && !self.hub.quit_requested.load(Ordering::SeqCst)
            && !crate::update::setup_is_closing_apps()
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
        if self.updater.poll() {
            // The update is installed in the background; this process keeps its
            // live sessions. The new version starts on the next launch.
            let version = match self.updater.phase() {
                crate::update::Phase::Installed { version } => version.clone(),
                _ => String::new(),
            };
            self.toast(format!(
                "termshare {version} installed — the new version starts the next time you open termshare"
            ));
        }
        if self.updater.busy() {
            ctx.request_repaint_after(Duration::from_millis(100));
        }

        let sessions = self.hub.sessions();
        if self.current().is_none() {
            self.selected = sessions.iter().find(|s| Some(s.id) != self.other).or(sessions.first()).map(|s| s.id);
        }
        if self.other.is_some_and(|o| self.hub.get(o).is_none() || Some(o) == self.selected) {
            self.other = None;
            self.active_second = false;
        }
        let activity: Vec<LogEntry> = self.hub.activity.lock().unwrap_or_else(|e| e.into_inner()).clone();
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
        self.approval_alerts(&ctx, &pending_all);
        let paused = self.hub.paused.load(Ordering::SeqCst);

        // --- Ctrl+Shift+F scrollback search shortcut (plain Ctrl keys are untouched) ---
        let search_shortcut = ctx.input_mut(|i| i.consume_key(search_shortcut_mods(), Key::F));
        let search_was_open = self.search_open;
        if search_shortcut {
            if self.search_open {
                self.search_open = false;
                self.search_focus = false;
            } else {
                self.search_open = true;
                self.search_focus = true;
                self.search_jump_pending = true;
                self.search_cache_key = None;
            }
            ctx.input_mut(|i| {
                i.events
                    .retain(|e| !matches!(e, egui::Event::Text(t) if t.eq_ignore_ascii_case("f")))
            });
        }
        let search_modal = search_shortcut || search_was_open || self.search_open;
        if self.paste_requested.is_some_and(|t| t.elapsed() > Duration::from_secs(2)) {
            self.paste_requested = None;
        }
        if self.current().is_none() && self.search_open {
            self.search_open = false;
        }
        // --- Ctrl+Shift+T (new local shell), Ctrl+Shift+D (split), Ctrl+Tab / Ctrl+Shift+Tab (sessions) ---
        if !self.show_settings && self.paste_confirm.is_none() {
            let prev_session = ctx.input_mut(|i| i.consume_key(palette_shortcut_mods(), Key::Tab));
            let next_session = ctx.input_mut(|i| i.consume_key(egui::Modifiers::CTRL, Key::Tab));
            let new_shell = ctx.input_mut(|i| i.consume_key(palette_shortcut_mods(), Key::T));
            let split = ctx.input_mut(|i| i.consume_key(palette_shortcut_mods(), Key::D));
            if new_shell || split || next_session || prev_session {
                // Never let these shortcuts leak as typed text into a search box or terminal.
                ctx.input_mut(|i| {
                    i.events.retain(|e| {
                        !matches!(
                            e,
                            egui::Event::Text(t)
                                if (new_shell && t.eq_ignore_ascii_case("t"))
                                    || (split && t.eq_ignore_ascii_case("d"))
                                    || ((next_session || prev_session) && t == "\t")
                        )
                    })
                });
            }
            if new_shell {
                self.spawn_local();
            }
            if split {
                self.toggle_split();
            }
            if (next_session || prev_session) && sessions.len() > 1 {
                let pos = self
                    .selected
                    .and_then(|id| sessions.iter().position(|s| s.id == id))
                    .unwrap_or(0);
                let n = sessions.len();
                let next = if prev_session { (pos + n - 1) % n } else { (pos + 1) % n };
                let id = sessions[next].id;
                self.select(id);
            }
        }
        let allow_approval_keys = !self.show_settings
            && !search_modal
            && self.paste_confirm.is_none();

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

        // --- settings page: replaces the terminal view until the user goes back ---
        if self.show_settings {
            self.settings_page(ui, &ctx);
                return;
        }

        // --- quiet update banner when a newer version is out ---
        self.update_banner(ui);

        // --- top bar, sidebars ---
        self.top_bar(ui);
        // Like the mock empty state, hide the panels and tabs when no session is open.
        if self.current().is_some() {
        self.show_hosts_sidebar(ui);
        let visible: Vec<u32> = [self.selected, self.other].into_iter().flatten().collect();
        let inline_ids = crate::approval_routing::inline_ids(
            &pending_all.iter().map(|p| (p.0, p.1)).collect::<Vec<_>>(),
            &visible,
        );
        let panel_data = RightPanelData {
            pending_all: &pending_all,
            paused,
            activity: &activity,
            allow_approval_keys,
            inline_ids: &inline_ids,
        };
        self.show_right_panel(ui, &ctx, &panel_data);

        // --- session tabs + active-session toolbar (main column) ---
        egui::Panel::top("tabs")
            .show_separator_line(false)
            .frame(Frame::new().fill(pal().low).inner_margin(Margin::symmetric(10, 1)))
            .show(ui, |ui| {
                let mut close = None;
                let mut pick = None;
                let mut new_local = false;
                let mut selected_drawn = false;
                let selected_tab_changed = self.tabs_scroll_selected != self.selected;
                // Show a soft horizontal scroll bar instead of hiding it until hover.
                ui.spacing_mut().scroll.floating = false;
                ui.spacing_mut().scroll.foreground_color = false;
                egui::ScrollArea::horizontal()
                    .id_salt("tabs_scroll")
                    .scroll_bar_visibility(egui::scroll_area::ScrollBarVisibility::VisibleWhenNeeded)
                    .auto_shrink([false, true])
                    .show(ui, |ui| {
                        ui.horizontal(|ui| {
                            for s in &sessions {
                                let alive = s.alive.load(Ordering::SeqCst);
                                let selected = self.selected == Some(s.id);
                                let in_other = self.other == Some(s.id);
                                let pending_here = pending_all.iter().filter(|(_, sess, _, _, _)| *sess == Some(s.id)).count();
                                let run = s.running();
                                let typing_agent = if s.ai_typing.load(Ordering::SeqCst) {
                                    let who = s.typing_agent.lock().unwrap_or_else(|e| e.into_inner()).clone();
                                    (!who.is_empty()).then_some(who)
                                } else {
                                    None
                                };
                                let dot_col = if pending_here > 0 {
                                    pal().tertiary
                                } else if let Some(r) = &run {
                                    agent_color(&r.agent)
                                } else if let Some(a) = &typing_agent {
                                    agent_color(a)
                                } else if alive {
                                    pal().success
                                } else {
                                    pal().outline
                                };
                                let text_col = if selected || in_other { pal().on } else { pal().on_var };
                                let tab = Frame::new()
                                    .inner_margin(Margin::symmetric(6, 2))
                                    .show(ui, |ui| {
                                        ui.horizontal(|ui| {
                                            dot(ui, dot_col);
                                            let lbl = ui
                                                .add(
                                                    egui::Label::new(
                                                        mono(format!("{} {}", s.id, shorten(&s.name(), 18))).color(text_col),
                                                    )
                                                    .sense(Sense::click()),
                                                )
                                                .on_hover_text(format!("{}\nDouble-click to rename", s.name()));
                                            if lbl.double_clicked() {
                                                self.renaming = Some((s.id, s.name()));
                                                self.rename_focus = true;
                                            } else if lbl.clicked() {
                                                pick = Some(s.id);
                                            }
                                            if icons::icon_button(ui, Icon::Close, 11, "Close session", false).clicked() {
                                                close = Some(s.id);
                                            }
                                        });
                                    });
                                if selected {
                                    selected_drawn = true;
                                    let r = tab.response.rect;
                                    ui.painter().line_segment(
                                        [Pos2::new(r.left() + 4.0, r.bottom() + 1.0), Pos2::new(r.right() - 4.0, r.bottom() + 1.0)],
                                        Stroke::new(2.0, pal().primary),
                                    );
                                    if selected_tab_changed {
                                        ui.scroll_to_rect(r, Some(Align::Center));
                                    }
                                }
                            }
                            if icons::icon_button(ui, Icon::Plus, 15, "New local shell", false).clicked() {
                                new_local = true;
                            }
                        });
                    });
                // Wait until the selected tab is on screen: a new session can be selected
                // one frame before it joins the session list.
                if selected_drawn {
                    self.tabs_scroll_selected = self.selected;
                }
                if let Some(id) = pick {
                    self.select(id);
                }
                if let Some(id) = close {
                    self.hub.remove(id);
                    if self.selected == Some(id) {
                        self.selected = None;
                    }
                }
                if new_local {
                    self.spawn_local();
                }
                if let Some(cur) = self.current() {
                    ui.add_space(2.0);
                    self.session_toolbar(ui, &cur, &ctx);
                    if self.search_open {
                        self.search_bar(ui, &cur, &ctx);
                    }
                }
            });
        }

        // --- terminal or empty state ---
        let cur = self.current();
        // An open session fills the pane with the terminal; no gutter around it,
        // but keep a small footer band below the terminal border.
        let central_frame = if cur.is_some() {
            Frame::new().fill(pal().low).inner_margin(Margin { left: 0, right: 0, top: 0, bottom: 8 })
        } else {
            Frame::new().fill(pal().lowest).inner_margin(Margin::same(8))
        };
        egui::CentralPanel::default()
            .frame(central_frame)
            .show(ui, |ui| {
                let Some(s) = cur else {
                    let mut quick_connect: Option<String> = None;
                    let mut start_local = false;
                    let mut open_agent = false;
                    let mut open_recent: Option<String> = None;
                    let p = pal();
                    let recent = self.hub.settings.lock().unwrap_or_else(|e| e.into_inner()).recent_hosts.clone();
                    let avail = ui.available_size();
                    let content_h = if recent.is_empty() { 292.0 } else { 338.0 };
                    let top_pad = ((avail.y - content_h) * 0.5).max(16.0);
                    ui.allocate_ui_with_layout(avail, Layout::top_down(Align::Center), |ui| {
                        ui.spacing_mut().item_spacing.y = 0.0;
                        ui.add_space(top_pad);
                        ui.add(egui::Image::new(&self.logo).fit_to_exact_size(Vec2::splat(48.0)));
                        ui.add_space(14.0);
                        ui.label(RichText::new("Start a session").strong().size(24.0));
                        ui.add_space(6.0);
                        ui.label(
                            RichText::new("Connect to a server, open a local shell, or connect an AI agent.")
                                .size(14.0)
                                .color(p.on_var),
                        );
                        ui.add_space(24.0);

                        // Main action: one host field with the primary button on the same line.
                        let row_w = 420.0_f32.min(ui.available_width() - 32.0);
                        let btn_w = 88.0;
                        let field_w = row_w - btn_w - 8.0;
                        let mut enter = false;
                        ui.allocate_ui_with_layout(
                            Vec2::new(row_w, 34.0),
                            Layout::left_to_right(Align::Center),
                            |ui| {
                                ui.spacing_mut().item_spacing.x = 8.0;
                                let r = ssh_field(ui, &mut self.empty_ssh_input, "user@host", field_w);
                                enter = r.lost_focus() && ui.input(|i| i.key_pressed(Key::Enter));
                                let b = egui::Button::new(RichText::new("Connect").size(14.0).color(p.on_primary))
                                    .fill(p.primary)
                                    .stroke(Stroke::NONE)
                                    .corner_radius(CornerRadius::same(R_CTRL));
                                if ui.add_sized([btn_w, 32.0], b).clicked() {
                                    quick_connect = Some(self.empty_ssh_input.trim().to_string());
                                }
                            },
                        );
                        if enter && !self.empty_ssh_input.trim().is_empty() {
                            quick_connect = Some(self.empty_ssh_input.trim().to_string());
                        }

                        // Two quiet links for the other ways to start.
                        ui.add_space(14.0);
                        let link_font = FontId::proportional(14.0);
                        let l1 = ui.ctx().fonts_mut(|f| {
                            f.layout_no_wrap("Open local shell".into(), link_font.clone(), p.on).size().x
                        });
                        let l2 = ui.ctx().fonts_mut(|f| {
                            f.layout_no_wrap("Connect an agent…".into(), link_font.clone(), p.on).size().x
                        });
                        let item_w = |tw: f32| 16.0 + 6.0 + tw + 6.0;
                        let links_w = item_w(l1) + item_w(l2) + 12.0;
                        ui.allocate_ui_with_layout(
                            Vec2::new(links_w, 28.0),
                            Layout::left_to_right(Align::Center),
                            |ui| {
                                ui.spacing_mut().item_spacing.x = 12.0;
                                let link = |ui: &mut egui::Ui, icon: Icon, text: &str, tw: f32| -> bool {
                                    let (rect, resp) =
                                        ui.allocate_exact_size(Vec2::new(item_w(tw), 28.0), Sense::click());
                                    let col = if resp.hovered() { p.on } else { p.on_var };
                                    let ir = Rect::from_center_size(
                                        Pos2::new(rect.left() + 8.0, rect.center().y),
                                        Vec2::splat(16.0),
                                    );
                                    icons::paint_icon(ui.painter(), ir, icon, col);
                                    ui.painter().text(
                                        Pos2::new(rect.left() + 22.0, rect.center().y),
                                        Align2::LEFT_CENTER,
                                        text,
                                        link_font.clone(),
                                        col,
                                    );
                                    resp.on_hover_cursor(egui::CursorIcon::PointingHand).clicked()
                                };
                                if link(ui, Icon::Terminal, "Open local shell", l1) {
                                    start_local = true;
                                }
                                if link(ui, Icon::Bolt, "Connect an agent…", l2) {
                                    open_agent = true;
                                }
                            },
                        );

                        if !recent.is_empty() {
                            ui.add_space(14.0);
                            // Up to three one-click chips for the last used ssh arguments.
                            let row_max = row_w;
                            let chip_font = FontId::proportional(12.0);
                            let label_w = ui.ctx().fonts_mut(|f| {
                                f.layout_no_wrap("Recent".into(), FontId::proportional(11.0), p.on_var).size().x
                            });
                            let mut chips: Vec<(usize, String, f32)> = Vec::new();
                            let mut used = label_w;
                            for (i, h) in recent.iter().enumerate().take(3) {
                                let txt = shorten(h, 20);
                                let tw = ui.ctx().fonts_mut(|f| {
                                    f.layout_no_wrap(txt.clone(), chip_font.clone(), p.on).size().x
                                });
                                let w = 10.0 + 14.0 + 6.0 + tw + 10.0;
                                let next = used + 8.0 + w;
                                if !chips.is_empty() && next > row_max {
                                    break;
                                }
                                used = next;
                                chips.push((i, txt, w));
                            }
                            ui.allocate_ui_with_layout(
                                Vec2::new(used, 28.0),
                                Layout::left_to_right(Align::Center),
                                |ui| {
                                    ui.spacing_mut().item_spacing.x = 8.0;
                                    ui.label(small("Recent", p.on_var));
                                    for (i, txt, w) in &chips {
                                        let (rect, resp) =
                                            ui.allocate_exact_size(Vec2::new(*w, 28.0), Sense::click());
                                        let hovered = resp.hovered();
                                        let bg = if hovered { p.high } else { p.low };
                                        ui.painter().rect_filled(rect, CornerRadius::same(R_CTRL), bg);
                                        ui.painter().rect_stroke(
                                            rect,
                                            CornerRadius::same(R_CTRL),
                                            Stroke::new(1.0, if hovered { p.outline } else { p.outline_var }),
                                            egui::StrokeKind::Inside,
                                        );
                                        let ir = Rect::from_center_size(
                                            Pos2::new(rect.left() + 17.0, rect.center().y),
                                            Vec2::splat(14.0),
                                        );
                                        icons::paint_icon(
                                            ui.painter(),
                                            ir,
                                            Icon::Terminal,
                                            if hovered { p.on } else { p.on_var },
                                        );
                                        ui.painter().text(
                                            Pos2::new(rect.left() + 30.0, rect.center().y),
                                            Align2::LEFT_CENTER,
                                            txt,
                                            chip_font.clone(),
                                            p.on,
                                        );
                                        if resp
                                            .on_hover_text(format!("ssh {}", recent[*i]))
                                            .on_hover_cursor(egui::CursorIcon::PointingHand)
                                            .clicked()
                                        {
                                            open_recent = Some(recent[*i].clone());
                                        }
                                    }
                                },
                            );
                        }

                        ui.add_space(18.0);
                        let tip_font = FontId::proportional(11.0);
                        let kbd_font = FontId::proportional(11.0);
                        let w1 = ui.ctx().fonts_mut(|f| {
                            f.layout_no_wrap("Press".into(), tip_font.clone(), p.outline).size().x
                        });
                        let kw = ui.ctx().fonts_mut(|f| {
                            f.layout_no_wrap("Ctrl Shift F".into(), kbd_font.clone(), p.on_var).size().x
                        });
                        let w3 = ui.ctx().fonts_mut(|f| {
                            f.layout_no_wrap("to search the terminal".into(), tip_font.clone(), p.outline).size().x
                        });
                        let kbox_w = kw + 10.0;
                        let tg = 6.0;
                        let total = w1 + tg + kbox_w + tg + w3;
                        let (rect, _) = ui.allocate_exact_size(Vec2::new(total, 18.0), Sense::hover());
                        let painter = ui.painter();
                        let cy = rect.center().y;
                        painter.text(
                            Pos2::new(rect.left(), cy),
                            Align2::LEFT_CENTER,
                            "Press",
                            tip_font.clone(),
                            p.outline,
                        );
                        let krect =
                            Rect::from_min_size(Pos2::new(rect.left() + w1 + tg, cy - 9.0), Vec2::new(kbox_w, 18.0));
                        painter.rect_filled(krect, CornerRadius::same(R_SM), p.low);
                        painter.rect_stroke(
                            krect,
                            CornerRadius::same(R_SM),
                            Stroke::new(1.0, p.outline_var),
                            egui::StrokeKind::Inside,
                        );
                        painter.text(krect.center(), Align2::CENTER_CENTER, "Ctrl Shift F", kbd_font, p.on_var);
                        painter.text(
                            Pos2::new(krect.right() + tg, cy),
                            Align2::LEFT_CENTER,
                            "to search the terminal",
                            tip_font,
                            p.outline,
                        );
                    });
                    if let Some(args) = quick_connect.or(open_recent)
                        && !args.is_empty()
                    {
                        self.connect_ssh(&args);
                    }
                    if start_local {
                        self.spawn_local();
                    }
                    if open_agent {
                        self.open_settings_mcp();
                    }
                    return;
                };
                let other = self.other.and_then(|o| self.hub.get(o));
                let block_input = self.show_settings
                    || search_modal
                    || self.paste_confirm.is_some()
                    || self.host_dialog.is_some()
                    || self.renaming.is_some();
                let theme = *theme_preset(&self.hub.settings.lock().unwrap_or_else(|e| e.into_inner()).theme);
                match other {
                    None => {
                        terminal_card(ui, &theme, |ui| {
                            self.terminal(ui, &ctx, &s, true, block_input);
                        });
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
                        let click_a = terminal_card(&mut ua, &theme, |ui| {
                            self.terminal(ui, &ctx, &first, !self.active_second, block_input)
                        });
                        let mut ub = ui.new_child(egui::UiBuilder::new().max_rect(rb));
                        let click_b = terminal_card(&mut ub, &theme, |ui| {
                            self.terminal(ui, &ctx, &second, self.active_second, block_input)
                        });
                        let active_rect = if self.active_second { rb } else { ra };
                        ui.painter().rect_stroke(
                            active_rect,
                            0.0,
                            Stroke::new(1.0, pal().accent.linear_multiply(0.6)),
                            egui::StrokeKind::Inside,
                        );
                        if (click_a && self.active_second) || (click_b && !self.active_second) {
                            std::mem::swap(&mut self.selected, &mut self.other);
                            self.active_second = !self.active_second;
                            self.sel = None;
                        }
                        ui.allocate_rect(full, Sense::hover());
                    }
                }
            });

        // --- windows: replay, host dialogs ---
        self.replay_window(&ctx);
        self.host_dialogs(&ctx);
        self.rename_window(&ctx);
        self.paste_confirm_window(&ctx);

        let need_tick = !self.hub.clients.lock().unwrap_or_else(|e| e.into_inner()).is_empty()
            || self
                .hub
                .sessions()
                .iter()
                .any(|s| s.running.lock().unwrap_or_else(|e| e.into_inner()).is_some() || s.ai_typing.load(Ordering::SeqCst));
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
        .fill(pal().cont)
        .stroke(Stroke::new(1.0, pal().outline_var))
        .corner_radius(CornerRadius::same(R_CARD))
        .inner_margin(Margin::same(16))
}

/// Terminal pane that fills its space, with a thin 1 px line border: black on
/// light terminals and white on dark terminals. No gutter and no rounded corners.
fn terminal_card<R>(ui: &mut egui::Ui, theme: &TerminalTheme, add: impl FnOnce(&mut egui::Ui) -> R) -> R {
    let lum = theme.bg.r() as u32 + theme.bg.g() as u32 + theme.bg.b() as u32;
    let stroke = if lum > 3 * 128 { Color32::BLACK } else { Color32::WHITE };
    Frame::new()
        .fill(theme.bg)
        .stroke(Stroke::new(1.0, stroke))
        .inner_margin(Margin::same(4))
        .show(ui, add)
        .inner
}

impl App {
    /// Full-window settings page with a category sidebar and a content pane.
    fn settings_page(&mut self, ui: &mut egui::Ui, ctx: &egui::Context) {
        if !self.show_settings {
            return;
        }
        if !ctx.egui_wants_keyboard_input()
            && ctx.input_mut(|i| i.consume_key(egui::Modifiers::NONE, Key::Escape))
        {
            self.show_settings = false;
            return;
        }
        let mut st = self.hub.settings.lock().unwrap_or_else(|e| e.into_inner()).clone();
        let before = (
            st.font_size,
            st.port,
            st.auto_allow_readonly,
            st.close_to_tray,
            st.restore_sessions,
            st.auto_reconnect,
            st.record_sessions,
            st.notifications,
            st.theme.clone(),
            st.font_family.clone(),
        );
        let mut replay_pick: Option<std::path::PathBuf> = None;
        let mut ui_theme_pick: Option<bool> = None;
        let mut section = self.settings_section;

        // ---- header bar ----
        egui::Panel::top("settings_header")
            .show_separator_line(false)
            .frame(Frame::new().fill(pal().low).inner_margin(Margin::symmetric(16, 8)))
            .show(ui, |ui| {
                ui.horizontal(|ui| {
                    ui.label(RichText::new("termshare").size(14.0));
                    ui.label(small("/", pal().outline));
                    ui.label(RichText::new(section.label()).size(14.0));
                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                        if icons::icon_link_button(ui, Icon::ArrowLeft, "Back to terminal")
                            .on_hover_text("Esc")
                            .clicked()
                        {
                            self.show_settings = false;
                        }
                    });
                });
            });

        // ---- category sidebar ----
        egui::Panel::left("settings_nav")
            .exact_size(216.0)
            .show_separator_line(false)
            .frame(Frame::new().fill(pal().low).inner_margin(Margin::symmetric(12, 14)))
            .show(ui, |ui| {
                ui.label(small("SETTINGS", pal().outline));
                ui.add_space(4.0);
                for s in SettingsSection::ALL {
                    if settings_nav_item(ui, s.icon(), s.label(), section == s) && section != s {
                        section = s;
                        self.settings_section = s;
                        self.settings_scroll_epoch = self.settings_scroll_epoch.wrapping_add(1);
                    }
                    ui.add_space(2.0);
                }
                ui.with_layout(Layout::bottom_up(Align::LEFT), |ui| {
                    ui.label(small(format!("termshare {}", env!("CARGO_PKG_VERSION")), pal().outline));
                });
            });

        // ---- content pane ----
        egui::CentralPanel::default()
            .frame(Frame::new().fill(pal().bg).inner_margin(Margin::same(0)))
            .show(ui, |ui| {
                egui::ScrollArea::vertical()
                    .id_salt(("settings_scroll", self.settings_scroll_epoch))
                    .auto_shrink([false, false])
                    .show(ui, |ui| {
                    egui::Frame::new()
                        .inner_margin(Margin::symmetric(28, 22))
                        .show(ui, |ui| {
                            let max_w = 840.0_f32.min(ui.available_width());
                            ui.set_max_width(max_w);
                            ui.label(RichText::new(section.label()).strong().size(24.0));
                            ui.label(small(section.subtitle(), pal().on_var));

                            match section {
                                SettingsSection::Appearance => {
                                    self.settings_appearance(ui, &mut st, &mut ui_theme_pick);
                                }
                                SettingsSection::AiAccess => {
                                    self.settings_ai_access(ui, &mut st);
                                }
                                SettingsSection::Mcp => {
                                    self.settings_mcp(ui, &mut st);
                                }
                                SettingsSection::App => {
                                    settings_group(ui, "Window and startup", "How termshare behaves when you close it or start it again.", |ui| {
                                        settings_row(ui, "Close to tray", "Closing the window keeps termshare running in the notification area.", |ui| {
                                            switch(ui, &mut st.close_to_tray);
                                        });
                                        ui.separator();
                                        settings_row(ui, "Restore sessions", "Reopen my sessions when termshare starts.", |ui| {
                                            switch(ui, &mut st.restore_sessions);
                                        });
                                        ui.separator();
                                        settings_row(ui, "Auto-reconnect", "Reconnect dropped ssh sessions automatically (up to 3 tries).", |ui| {
                                            switch(ui, &mut st.auto_reconnect);
                                        });
                                        ui.separator();
                                        settings_row(ui, "Notifications", "Show a Windows notification (plus a taskbar flash) when an approval is waiting and the window is not focused. Inside termshare, a popup and a count badge always show waiting approvals.", |ui| {
                                            switch(ui, &mut st.notifications);
                                        });
                                    });
                                }
                                SettingsSection::Recordings => {
                                    settings_group(ui, "Recording", "Sessions record output only (your keystrokes are never recorded).", |ui| {
                                        settings_row(ui, "Record new sessions", "Save output as asciicast (.cast) files so you can replay them.", |ui| {
                                            switch(ui, &mut st.record_sessions);
                                        });
                                        ui.add_space(6.0);
                                        ui.horizontal(|ui| {
                                            if secondary_btn(ui, "Refresh", false).clicked() {
                                                self.recordings = list_recordings();
                                            }
                                            if secondary_btn(ui, "Open folder", false).clicked() {
                                                open_folder(&crate::hub::recordings_dir());
                                            }
                                        });
                                    });
                                    ui.add_space(14.0);
                                    if self.recordings.is_empty() {
                                        card(ui, pal().outline_var, |ui| {
                                            ui.label(RichText::new("No recordings yet").size(14.0));
                                            ui.label(small("Turn on \"Record new sessions\" above, then open a session. Recordings appear here.", pal().on_var));
                                        });
                                    } else {
                                        card(ui, pal().outline_var, |ui| {
                                            for (i, p) in self.recordings.iter().take(60).enumerate() {
                                                if i > 0 {
                                                    ui.separator();
                                                }
                                                let name = p
                                                    .file_name()
                                                    .map(|n| n.to_string_lossy().to_string())
                                                    .unwrap_or_default();
                                                ui.horizontal(|ui| {
                                                    ui.label(mono(name));
                                                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                                                        if secondary_btn(ui, "Replay", false).clicked() {
                                                            replay_pick = Some(p.clone());
                                                        }
                                                    });
                                                });
                                            }
                                        });
                                    }
                                }
                                SettingsSection::Credits => {
                                    settings_group(ui, "Version", "The release of termshare installed on this PC.", |ui| {
                                        ui.label(RichText::new(format!("termshare {}", env!("CARGO_PKG_VERSION"))).strong().size(18.0));
                                        ui.add_space(6.0);
                                        info_row(ui, "Platform", &format!("{} {}", std::env::consts::OS, std::env::consts::ARCH));
                                    });
                                    settings_group(ui, "Developer credits", "The developer and the source behind termshare.", |ui| {
                                        settings_row(ui, "Developer", "Design, code and maintenance.", |ui| {
                                            ui.label(RichText::new("Lahiru S Liyanage").size(14.0).color(pal().on));
                                        });
                                        ui.separator();
                                        settings_row(ui, "GitHub", "", |ui| {
                                            credit_link(ui, "nooblk-98", "https://github.com/nooblk-98");
                                        });
                                        ui.separator();
                                        settings_row(ui, "Source code", "", |ui| {
                                            credit_link(ui, "github.com/nooblk-98/termshare", "https://github.com/nooblk-98/termshare");
                                        });
                                        ui.separator();
                                        settings_row(ui, "Releases", "Release notes and downloads for every version.", |ui| {
                                            credit_link(ui, "Latest release", "https://github.com/nooblk-98/termshare/releases/latest");
                                        });
                                    });
                                    settings_group(ui, "Built with", "Open-source projects that power termshare.", |ui| {
                                        info_row(ui, "Language", "Rust");
                                        info_row(ui, "Interface", "egui / eframe");
                                        info_row(ui, "Terminal", "portable-pty, vt100");
                                        info_row(ui, "Local MCP server", "axum, tokio");
                                    });
                                }
                                SettingsSection::About => {
                                    self.settings_updates(ui);
                                    settings_group(ui, "File locations", "Where termshare keeps its data on this PC.", |ui| {
                                        info_row(ui, "Data folder", &crate::settings::data_dir().display().to_string());
                                        info_row(ui, "Token file", &crate::mcp::token_path().display().to_string());
                                    });
                                    settings_group(ui, "Diagnostics", "Files that help when you report a problem. The diagnostics text never includes your token.", |ui| {
                                        ui.horizontal_wrapped(|ui| {
                                            if secondary_btn(ui, "Open data folder", false).clicked() {
                                                open_folder(&crate::settings::data_dir());
                                            }
                                            if secondary_btn(ui, "Crash log", false).clicked() {
                                                reveal(&crate::settings::crash_log_path());
                                            }
                                            if primary_btn(ui, "Copy diagnostics", false).clicked() {
                                                ui.ctx().copy_text(diagnostics_text(&self.hub));
                                                self.toast("Diagnostics copied");
                                            }
                                        });
                                    });
                                    settings_group(ui, "Keyboard shortcuts", "These shortcuts are handled by termshare. Other Ctrl+letter keys go to the terminal.", |ui| {
                                        for (keys, what) in [
                                            ("Ctrl+Shift+F", "Search the terminal scrollback"),
                                            ("Ctrl+Shift+T", "Open a new local shell"),
                                            ("Ctrl+Shift+D", "Toggle split view"),
                                            ("Ctrl+Tab / Ctrl+Shift+Tab", "Switch to the next or previous session"),
                                            ("Ctrl+C", "Copy selected text, or send Ctrl-C to the shell"),
                                            ("Ctrl+Shift+C", "Copy selected text"),
                                            ("Ctrl+V", "Paste into the terminal"),
                                            ("Ctrl+click", "Open an http/https link in your browser"),
                                            ("Right-click", "Terminal menu: copy, paste, search, clear"),
                                        ] {
                                            settings_row(ui, what, "", |ui| {
                                                ui.label(mono(keys).color(pal().on_var));
                                            });
                                        }
                                    });
                                }
                            }
                        });
                });
            });
        self.settings_section = section;
        if section == SettingsSection::About && matches!(self.updater.phase(), crate::update::Phase::Idle) {
            self.updater.check();
        }

        if let Some(p) = replay_pick {
            self.replay = Replay::load(&p);
            if self.replay.is_none() {
                self.toast("Could not read that recording");
            } else {
                self.show_settings = false;
            }
        }
        if let Some(dark) = ui_theme_pick {
            set_pal(dark);
            apply_style(ctx);
            if let Some(next) = paired_terminal_theme(dark, &st.theme) {
                st.theme = next.to_string();
            }
            self.hub.update_settings(|s| s.ui_theme = if dark { "dark".into() } else { "light".into() });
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
            st.theme.clone(),
            st.font_family.clone(),
        );
        if before != after {
            self.font = FontId::monospace(st.font_size);
            let font_changed = before.9 != st.font_family;
            self.hub.update_settings(|s| {
                s.font_size = st.font_size;
                s.port = st.port;
                s.auto_allow_readonly = st.auto_allow_readonly;
                s.close_to_tray = st.close_to_tray;
                s.restore_sessions = st.restore_sessions;
                s.auto_reconnect = st.auto_reconnect;
                s.record_sessions = st.record_sessions;
                s.notifications = st.notifications;
                s.theme = st.theme.clone();
                s.font_family = st.font_family.clone();
            });
            if font_changed {
                install_fonts(ctx, &st.font_family);
                ctx.request_repaint();
            }
        }
    }

    /// Update controls shown at the top of Settings → About & diagnostics.
    fn settings_updates(&mut self, ui: &mut egui::Ui) {
        use crate::update::Phase;
        let phase = self.updater.phase().clone();
        let mut act: Option<u8> = None; // 0 = check, 1 = download, 2 = install
        settings_group(
            ui,
            "Updates",
            "Check GitHub for a new version and install it without a browser. The installer is per-user, so it never asks for admin rights.",
            |ui| {
                ui.label(small(format!("Installed version: {}", env!("CARGO_PKG_VERSION")), pal().on));
                ui.add_space(4.0);
                match &phase {
                    Phase::Idle => {
                        if secondary_btn(ui, "Check for updates", false).clicked() {
                            act = Some(0);
                        }
                    }
                    Phase::Checking => {
                        ui.label(small("Checking GitHub…", pal().on_var));
                    }
                    Phase::UpToDate => {
                        ui.horizontal_wrapped(|ui| {
                            ui.label(small("You have the latest version.", pal().on_var));
                            if secondary_btn(ui, "Check again", false).clicked() {
                                act = Some(0);
                            }
                        });
                    }
                    Phase::Available { version, .. } => {
                        ui.label(small(format!("Version {version} is available."), pal().on));
                        ui.add_space(4.0);
                        if primary_btn(ui, "Download update", false).clicked() {
                            act = Some(1);
                        }
                    }
                    Phase::Downloading { version } => {
                        ui.label(small(format!("Downloading termshare {version}…"), pal().on_var));
                    }
                    Phase::Ready { version, .. } => {
                        ui.label(small(
                            format!(
                                "Version {version} is downloaded. Install now: your open sessions keep running, and the new version starts the next time you open termshare."
                            ),
                            pal().on_var,
                        ));
                        ui.add_space(4.0);
                        if primary_btn(ui, "Install update", false).clicked() {
                            act = Some(2);
                        }
                    }
                    Phase::Installing { version } => {
                        ui.label(small(format!("Installing termshare {version}…"), pal().on_var));
                    }
                    Phase::Installed { version } => {
                        ui.label(small(
                            format!("Version {version} is installed. It starts the next time you open termshare."),
                            pal().on_var,
                        ));
                    }
                    Phase::Failed(e) => {
                        ui.label(small(e.clone(), pal().error));
                        ui.add_space(4.0);
                        if secondary_btn(ui, "Try again", false).clicked() {
                            act = Some(0);
                        }
                    }
                }
            },
        );
        match (act, phase) {
            (Some(0), _) => self.updater.check(),
            (Some(1), Phase::Available { version, url }) => self.updater.download(&version, &url),
            (Some(2), Phase::Ready { version, path }) => self.updater.install(&version, &path),
            _ => {}
        }
    }

    fn settings_appearance(&mut self, ui: &mut egui::Ui, st: &mut crate::settings::Settings, ui_theme_pick: &mut Option<bool>) {
        let dark = pal().dark;
        let term = *theme_preset(&st.theme);
        settings_group(
            ui,
            "Interface colour",
            "Choose the colour of panels, buttons and text.",
            |ui| {
                ui.horizontal(|ui| {
                    if icon_choice_chip(ui, Icon::SunLight, "Light", !dark) && dark {
                        *ui_theme_pick = Some(false);
                    }
                    if icon_choice_chip(ui, Icon::HalfMoon, "Dark", dark) && !dark {
                        *ui_theme_pick = Some(true);
                    }
                });
            },
        );
        settings_group(
            ui,
            "Terminal theme",
            "Click a preview to apply the theme to all terminal sessions.",
            |ui| {
                ui.horizontal_wrapped(|ui| {
                    for th in &THEMES {
                        if theme_card(ui, th, st.theme == th.id).clicked() {
                            st.theme = th.id.to_string();
                        }
                    }
                });
            },
        );
        settings_group(
            ui,
            "Terminal font",
            "Font choices fall back to your system monospace if the selected font is not installed.",
            |ui| {
                ui.horizontal(|ui| {
                    ui.allocate_ui_with_layout(Vec2::new(90.0, 20.0), Layout::left_to_right(Align::Center), |ui| {
                        ui.label(RichText::new("Font").size(14.0).color(pal().on));
                    });
                    egui::ComboBox::from_id_salt("settings_font")
                        .selected_text(font_preset(&st.font_family).label)
                        .width(230.0)
                        .show_ui(ui, |ui| {
                            for fp in &FONT_PRESETS {
                                ui.selectable_value(&mut st.font_family, fp.id.to_string(), fp.label);
                            }
                        });
                });
                ui.add_space(4.0);
                ui.horizontal(|ui| {
                    ui.allocate_ui_with_layout(Vec2::new(90.0, 20.0), Layout::left_to_right(Align::Center), |ui| {
                        ui.label(RichText::new("Font size").size(14.0).color(pal().on));
                    });
                    ui.spacing_mut().slider_width = 220.0;
                    styled_slider(ui, egui::Slider::new(&mut st.font_size, 10.0..=26.0).step_by(1.0));
                });
                ui.add_space(6.0);
                Frame::new()
                    .fill(term.bg)
                    .stroke(Stroke::new(1.0, pal().outline_var))
                    .corner_radius(CornerRadius::same(6))
                    .inner_margin(Margin::symmetric(10, 8))
                    .show(ui, |ui| {
                        ui.set_width(ui.available_width());
                        ui.add(
                            egui::Label::new(
                                RichText::new("user@host:~$ echo \"Hello, termshare\"")
                                    .font(FontId::monospace(st.font_size))
                                    .color(term.fg),
                            )
                            .wrap(),
                        );
                    });
            },
        );
    }

    fn settings_ai_access(&mut self, ui: &mut egui::Ui, st: &mut crate::settings::Settings) {
        let mut manual = self.hub.manual_enter.load(Ordering::SeqCst);
        settings_group(
            ui,
            "New sessions",
            "Default AI mode for sessions you open yourself. Each session can still be changed from its toolbar.",
            |ui| {
                ui.horizontal_wrapped(|ui| {
                    let mut changed = false;
                    if choice_chip(ui, "Run automatically", !manual) && manual {
                        manual = false;
                        changed = true;
                    }
                    if choice_chip(ui, "Type only: I press Enter", manual) && !manual {
                        manual = true;
                        changed = true;
                    }
                    if changed {
                        self.hub.set_manual_enter(manual);
                    }
                });
            },
        );
        let mut req = self.hub.require_approval.load(Ordering::SeqCst);
        settings_group(
            ui,
            "Approvals",
            "You stay in control outside Auto sessions. Dangerous commands always ask there, even when approvals are off.",
            |ui| {
                settings_row(
                    ui,
                    "Require my approval",
                    "Every AI command, input and connection waits for Allow or Deny. Auto sessions run without asking.",
                    |ui| {
                        if switch(ui, &mut req).changed() {
                            self.hub.set_require_approval(req);
                        }
                    },
                );
                ui.separator();
                settings_row(
                    ui,
                    "Skip approval for read-only commands",
                    "Allow clearly read-only commands (ls, df, cat…) without asking.",
                    |ui| {
                        switch(ui, &mut st.auto_allow_readonly);
                    },
                );
                ui.add_space(2.0);
                ui.label(small(
                    "Dangerous commands (rm -rf, dd, shutdown…) always ask outside Auto mode. Closing a session always asks.",
                    pal().on_var,
                ));
                if self.hub.no_approval_flag.load(Ordering::SeqCst) {
                    ui.add_space(2.0);
                    ui.label(small(
                        "Started with --no-approval: approvals are off for this run.",
                        pal().tertiary,
                    ));
                }
            },
        );
        settings_group(
            ui,
            "Session modes",
            "Each open session keeps its own AI mode in its toolbar and in the Agents panel. Closing a session always asks.",
            |ui| {
                for (mode, desc) in [
                    (SessionMode::Private, "Agents cannot see the session."),
                    (SessionMode::ReadOnly, "Agents can look and run read-only commands."),
                    (SessionMode::TypeOnly, "Agents type commands; you press Enter."),
                    (SessionMode::Auto, "Full access: agents run any command and type input without asking."),
                ] {
                    ui.horizontal(|ui| {
                        Frame::new()
                            .fill(pal().lowest)
                            .corner_radius(CornerRadius::same(4))
                            .inner_margin(Margin::symmetric(5, 1))
                            .show(ui, |ui| {
                                ui.label(small(mode.label(), pal().primary));
                            });
                        ui.label(small(desc, pal().on_var));
                    });
                }
            },
        );
    }

    fn settings_mcp(&mut self, ui: &mut egui::Ui, st: &mut crate::settings::Settings) {
        let status = self.hub.mcp_status.lock().unwrap_or_else(|e| e.into_inner()).clone();
        let listening = status.starts_with("http");
        let token = self.hub.token.lock().unwrap_or_else(|e| e.into_inner()).clone();
        self.connect_agent_group(ui, &status);
        settings_group(
            ui,
            "Server",
            "Agents connect on the loopback address only. The token is required for every call.",
            |ui| {
                if listening {
                    pill(ui, pal().success, "Listening", pal().success);
                } else {
                    pill(ui, pal().error, "Not listening", pal().error);
                }
                ui.add_space(6.0);
                snippet(
                    ui,
                    "settings_tok",
                    "Authorization header",
                    &format!("Authorization: Bearer {}…", &token[..token.len().min(6)]),
                    &format!("Authorization: Bearer {token}"),
                    &mut self.copied,
                );
            },
        );
        settings_group(
            ui,
            "Port",
            "The MCP server uses this port. Restart termshare to apply a change.",
            |ui| {
                settings_row(
                    ui,
                    "Preferred port",
                    "If the port is busy, termshare tries the next 20 ports and shows the real URL above.",
                    |ui| {
                        ui.add(egui::DragValue::new(&mut st.port).range(1024..=65000));
                    },
                );
            },
        );
        settings_group(
            ui,
            "Join codes",
            "Attach an agent to one exact session.",
            |ui| {
                ui.label(small(
                    "Every session tab has a six-character join code. Paste it into a connected agent and it calls join_session to attach to that session.",
                    pal().on_var,
                ));
            },
        );
    }

    fn replay_window(&mut self, ctx: &egui::Context) {
        let Some(r) = self.replay.as_mut() else { return };
        let (cw, ch) = ctx.fonts_mut(|f| (f.glyph_width(&self.font, 'M'), f.row_height(&self.font)));
        let theme = *theme_preset(&self.hub.settings.lock().unwrap_or_else(|e| e.into_inner()).theme);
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
                    if styled_slider(ui, egui::Slider::new(&mut t, 0.0..=r.total.max(0.1)).show_value(false)).changed() {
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
                    painter.rect_filled(rect, 0.0, theme.bg);
                    paint_cells(
                        &painter,
                        rect.min,
                        r.parser.screen(),
                        &self.font,
                        cw,
                        ch,
                        CellPaint { range: None, theme, highlights: &[] },
                    );
                });
            });
        if !open {
            self.replay = None;
        }
    }

    /// Returns true when the pane was clicked (so the caller can give it focus).
    fn terminal(&mut self, ui: &mut egui::Ui, ctx: &egui::Context, s: &Arc<Session>, active: bool, block_input: bool) -> bool {
        let theme = *theme_preset(&self.hub.settings.lock().unwrap_or_else(|e| e.into_inner()).theme);
        let (cw, ch) = ctx.fonts_mut(|f| (f.glyph_width(&self.font, 'M'), f.row_height(&self.font)));
        let avail = ui.available_size();
        let cols = ((avail.x / cw).floor() as u16).max(2);
        let rows = ((avail.y / ch).floor() as u16).max(2);
        s.resize(cols, rows);

        // `full` and `rect` are both the whole terminal pane (no label gutter).
        let (full, resp) = ui.allocate_exact_size(avail, Sense::click_and_drag());
        let rect = full;
        let pane_clicked = resp.clicked() || resp.drag_started();
        if pane_clicked {
            resp.request_focus();
            self.approval_focus = None;
            if self.search_open {
                self.search_open = false;
                self.search_focus = false;
            }
        }
        if active && !block_input && !ctx.egui_wants_keyboard_input() {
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
        let cur_scroll = *s.scroll.lock().unwrap_or_else(|e| e.into_inner());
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
        if let Some(sel) = &self.sel
            && (sel.session != s.id || sel.scroll != cur_scroll)
        {
            self.sel = None;
        }
        let has_sel = self.sel.as_ref().is_some_and(|x| x.a != x.b);
        let mut copy_now = false;
        let mut copy_menu = false;

        // ---- terminal right-click menu ----
        let mut menu_paste = false;
        let mut menu_search = false;
        let mut menu_clear = false;
        resp.context_menu(|ui| {
            if ui
                .add_enabled(has_sel, egui::Button::new("Copy"))
                .on_hover_text("Copy the selected text")
                .clicked()
            {
                copy_menu = true;
                ui.close();
            }
            if ui.button("Paste").on_hover_text("Paste from the clipboard").clicked() {
                menu_paste = true;
                ui.close();
            }
            if ui.button("Search…").on_hover_text("Search scrollback (Ctrl+Shift+F)").clicked() {
                menu_search = true;
                ui.close();
            }
            ui.separator();
            if ui.button("Clear scrollback").on_hover_text("Keep the visible screen, drop scrollback history").clicked() {
                menu_clear = true;
                ui.close();
            }
        });
        if menu_paste {
            resp.request_focus();
            self.paste_requested = Some(Instant::now());
            ctx.send_viewport_cmd(egui::ViewportCommand::RequestPaste);
        }
        if menu_search {
            self.search_open = true;
            self.search_focus = true;
            self.search_jump_pending = true;
            self.search_cache_key = None;
        }
        if menu_clear {
            s.parser.lock().unwrap_or_else(|e| e.into_inner()).screen_mut().clear_scrollback();
            *s.scroll.lock().unwrap_or_else(|e| e.into_inner()) = 0;
            if self.sel.as_ref().is_some_and(|x| x.session == s.id) {
                self.sel = None;
            }
            self.search_cache_key = None;
            self.search_hits.clear();
            self.search_current = 0;
        }

        // ---- input ----
        let paste_event_expected = self.paste_requested.is_some();
        if (resp.has_focus() || paste_event_expected) && !block_input {
            let app_cursor = s.parser.lock().unwrap_or_else(|e| e.into_inner()).screen().application_cursor();
            let events = ui.input(|i| i.events.clone());
            for ev in events {
                let out: Option<String> = match ev {
                    egui::Event::Text(t) => Some(t),
                    egui::Event::Paste(t) => {
                        self.paste_requested = None;
                        if paste_needs_confirm(&t) {
                            if self.paste_confirm.is_none() {
                                self.paste_confirm = Some(PasteConfirm { session: s.id, text: t });
                            }
                            None
                        } else {
                            Some(t)
                        }
                    }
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
                    *s.scroll.lock().unwrap_or_else(|e| e.into_inner()) = 0;
                    s.write_human(o.as_bytes());
                }
            }
        }
        // scrollback
        if resp.hovered() {
            let dy = ui.input(|i| i.smooth_scroll_delta.y);
            if dy != 0.0 {
                let mut sc = s.scroll.lock().unwrap_or_else(|e| e.into_inner());
                let lines = (dy / ch).round() as i64;
                *sc = (*sc as i64 + lines).clamp(0, crate::hub::SCROLLBACK as i64) as usize;
            }
        }

        // Ctrl+click on a URL cell
        let ctrl_click_cell = if resp.clicked_by(egui::PointerButton::Primary)
            && ctx.input(|i| i.modifiers.ctrl || i.modifiers.command)
        {
            resp.interact_pointer_pos().map(&cell_at)
        } else {
            None
        };

        // ---- paint ----
        let painter = ui.painter_at(rect);
        painter.rect_filled(full, 0.0, theme.bg);
        let mut parser = s.parser.lock().unwrap_or_else(|e| e.into_inner());
        let scroll = *s.scroll.lock().unwrap_or_else(|e| e.into_inner());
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
        let base_abs = sb_len.saturating_sub(eff_scroll);
        let highlights: Vec<(u16, u16, u16, bool)> = if active && self.search_open {
            self.search_hits
                .iter()
                .enumerate()
                .filter_map(|(i, h)| {
                    let rel = h.row as isize - base_abs as isize;
                    if rel >= 0 && rel < srows as isize {
                        Some((rel as u16, h.start, h.end.min(scols), i == self.search_current))
                    } else {
                        None
                    }
                })
                .collect()
        } else {
            vec![]
        };
        paint_cells(
            &painter,
            origin,
            screen,
            &self.font,
            cw,
            ch,
            CellPaint { range, theme, highlights: &highlights },
        );
        if active
            && self.search_open
            && let Some((r, start, end)) = highlights.iter().find(|h| h.3).map(|h| (h.0, h.1, h.2))
        {
            let hr = Rect::from_min_size(
                Pos2::new(origin.x + start as f32 * cw, origin.y + r as f32 * ch),
                Vec2::new((end.saturating_sub(start)).max(1) as f32 * cw, ch),
            );
            painter.rect_stroke(
                hr.expand(1.0),
                2.0,
                Stroke::new(1.5, theme.cursor),
                egui::StrokeKind::Outside,
            );
        }
        // approvals aimed at this session appear here, where the command would run
        let inline: Vec<(u32, Option<u32>, String, String, Class)> = self
            .hub
            .pending
            .lock()
            .unwrap()
            .iter()
            .filter(|p| p.session == Some(s.id))
            .map(|p| (p.id, p.session, p.agent.clone(), p.what.clone(), p.class.clone()))
            .collect();
        if !inline.is_empty() {
            let hub = self.hub.clone();
            let width = (rect.width() - 24.0).clamp(240.0, 560.0);
            egui::Area::new(ui.scope_id().with(("inline_approvals", s.id)))
                .order(egui::Order::Foreground)
                .pivot(Align2::CENTER_BOTTOM)
                .fixed_pos(Pos2::new(rect.center().x, rect.bottom() - 12.0))
                .show(ctx, |ui| {
                    ui.set_width(width);
                    for p in &inline {
                        self.approval_card(ui, &hub, p, !block_input);
                        ui.add_space(6.0);
                    }
                });
        }
        let mut url_to_open: Option<String> = None;
        if let Some((cr, cc)) = ctrl_click_cell
            && let Some(line) = screen.rows(0, scols).nth(cr as usize)
            && let Some(u) = find_url_at(&line, cc as usize)
        {
            url_to_open = Some(u);
        }
        if copy_now || copy_menu {
            if let Some((a, b)) = range {
                let mut out = String::new();
                for r in a.0..=b.0 {
                    let c0 = if r == a.0 { a.1 } else { 0 };
                    let c1 = if r == b.0 { b.1 } else { scols - 1 };
                    let mut line = String::new();
                    for c in c0..=c1.min(scols - 1) {
                        match screen.cell(r, c) {
                            Some(cell) if cell.is_wide_continuation() => {}
                            Some(cell) if !cell.contents().is_empty() => line.push_str(cell.contents()),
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
            let color = if resp.has_focus() {
                Color32::from_rgba_unmultiplied(theme.cursor.r(), theme.cursor.g(), theme.cursor.b(), 150)
            } else {
                Color32::TRANSPARENT
            };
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
        drop(parser);
        if let Some(url) = url_to_open {
            ctx.open_url(egui::OpenUrl::new_tab(url.clone()));
            self.hub.log(Source::System, "you", s.id, format!("opened link {url}"));
            self.toast(format!("Opening {url}"));
        }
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

// ---------- settings page widgets ----------

/// A sidebar entry in the settings page. Returns true when clicked.
fn settings_nav_item(ui: &mut egui::Ui, icon: Icon, label: &str, selected: bool) -> bool {
    let w = ui.available_width();
    let (rect, resp) = ui.allocate_exact_size(Vec2::new(w, 34.0), Sense::click());
    let resp = resp.on_hover_cursor(egui::CursorIcon::PointingHand);
    if ui.is_rect_visible(rect) {
        let p = ui.painter();
        let body = rect.shrink2(Vec2::new(0.0, 2.0));
        if selected {
            p.rect_filled(body, CornerRadius::same(R_CTRL), pal().high);
            let bar = Rect::from_min_size(Pos2::new(body.left() + 2.0, body.top() + 8.0), Vec2::new(3.0, body.height() - 16.0));
            p.rect_filled(bar, CornerRadius::same(2), pal().primary);
        } else if resp.hovered() {
            p.rect_filled(body, CornerRadius::same(R_CTRL), pal().high);
        }
        let icon_rect = Rect::from_center_size(Pos2::new(body.left() + 26.0, body.center().y), Vec2::splat(16.0));
        icons::paint_icon(p, icon_rect, icon, if selected { pal().primary } else { pal().on_var });
        p.text(
            Pos2::new(body.left() + 44.0, body.center().y),
            Align2::LEFT_CENTER,
            label,
            FontId::proportional(14.0),
            if selected { pal().on } else { pal().on_var },
        );
    }
    resp.clicked()
}

/// A titled settings group. Groups are flat and divided by a thin line.
fn settings_group(ui: &mut egui::Ui, title: &str, desc: &str, add: impl FnOnce(&mut egui::Ui)) {
    ui.add_space(20.0);
    ui.separator();
    ui.add_space(10.0);
    if !title.is_empty() {
        ui.label(RichText::new(title).size(14.0).color(pal().on));
    }
    if !desc.is_empty() {
        ui.add_space(2.0);
        ui.label(small(desc, pal().on_var));
    }
    ui.add_space(6.0);
    add(ui);
    ui.add_space(2.0);
}

/// One row: label and description on the left, a control on the right.
fn settings_row(ui: &mut egui::Ui, title: &str, desc: &str, add: impl FnOnce(&mut egui::Ui)) {
    let min_h = if desc.is_empty() { 26.0 } else { 40.0 };
    ui.horizontal(|ui| {
        ui.set_min_height(min_h);
        ui.vertical(|ui| {
            ui.label(RichText::new(title).size(14.0).color(pal().on));
            if !desc.is_empty() {
                ui.label(small(desc, pal().on_var));
            }
        });
        ui.with_layout(Layout::right_to_left(Align::Center), add);
    });
}

/// Key-value line for the About section.
fn info_row(ui: &mut egui::Ui, key: &str, value: &str) {
    ui.horizontal(|ui| {
        ui.allocate_ui_with_layout(Vec2::new(120.0, 18.0), Layout::left_to_right(Align::Center), |ui| {
            ui.label(small(key, pal().on_var));
        });
        ui.add(egui::Label::new(mono(value).color(pal().on)).wrap());
    });
}

/// External link for the Credits & version tab. Opens in the default browser.
fn credit_link(ui: &mut egui::Ui, text: &str, url: &str) {
    let label = RichText::new(text).size(13.5).color(pal().primary);
    ui.add(egui::Hyperlink::from_label_and_url(label, url).open_in_new_tab(true));
}

/// On/off switch. Returns the response; `.changed()` is true when clicked.
fn mix(a: Color32, b: Color32, t: f32) -> Color32 {
    let m = |x: u8, y: u8| (x as f32 + (y as f32 - x as f32) * t).round() as u8;
    Color32::from_rgb(m(a.r(), b.r()), m(a.g(), b.g()), m(a.b(), b.b()))
}

/// Slider with a visible track. egui paints the rail with the inactive widget
/// fill, which matches the page background in the light theme, so the rail now
/// uses the darker `highest` tone and an accent fill up to the handle.
fn styled_slider(ui: &mut egui::Ui, slider: egui::Slider) -> egui::Response {
    ui.scope(|ui| {
        let v = ui.visuals_mut();
        v.widgets.inactive.bg_fill = pal().highest;
        v.widgets.inactive.fg_stroke = Stroke::new(1.0, pal().on);
        v.slider_trailing_fill = true;
        v.selection.bg_fill = mix(pal().bg, pal().primary, 0.55);
        ui.add(slider)
    })
    .inner
}

fn switch(ui: &mut egui::Ui, on: &mut bool) -> egui::Response {
    let (rect, mut resp) = ui.allocate_exact_size(Vec2::new(40.0, 22.0), Sense::click());
    resp = resp.on_hover_cursor(egui::CursorIcon::PointingHand);
    if resp.clicked() {
        *on = !*on;
        resp.mark_changed();
    }
    if ui.is_rect_visible(rect) {
        let t = ui.ctx().animate_bool_with_time(resp.id, *on, 0.12);
        let bg = if *on { pal().primary } else { pal().outline }; // muted when off
        ui.painter().rect_filled(rect, CornerRadius::same(11), bg);
        let r = rect.height() / 2.0 - 3.0;
        let x0 = rect.left() + 3.0 + r;
        let x1 = rect.right() - 3.0 - r;
        let cx = x0 + (x1 - x0) * t;
        ui.painter().circle_filled(Pos2::new(cx, rect.center().y), r, Color32::WHITE);
    }
    resp
}

/// A pill-shaped option button used for small choices.
fn choice_chip(ui: &mut egui::Ui, label: &str, selected: bool) -> bool {
    let b = egui::Button::new(RichText::new(label).size(14.0).color(if selected { pal().on_primary } else { pal().on }))
        .fill(if selected { pal().primary } else { pal().high })
        .stroke(Stroke::new(1.0, if selected { pal().primary } else { pal().outline_var }))
        .corner_radius(CornerRadius::same(R_CTRL));
    ui.add(b).on_hover_cursor(egui::CursorIcon::PointingHand).clicked()
}

/// Option button with a leading icon (used for Light / Dark).
fn icon_choice_chip(ui: &mut egui::Ui, icon: Icon, label: &str, selected: bool) -> bool {
    let font = FontId::proportional(14.0);
    let fg = if selected { pal().on_primary } else { pal().on };
    let tw = ui
        .ctx()
        .fonts_mut(|f| f.layout_no_wrap(label.to_string(), font.clone(), fg).size().x);
    let (rect, resp) = ui.allocate_exact_size(Vec2::new(10.0 + 15.0 + 6.0 + tw + 10.0, 30.0), Sense::click());
    let fill = if selected {
        pal().primary
    } else if resp.hovered() {
        pal().highest
    } else {
        pal().high
    };
    let p = ui.painter();
    p.rect_filled(rect, CornerRadius::same(R_CTRL), fill);
    p.rect_stroke(
        rect,
        CornerRadius::same(R_CTRL),
        Stroke::new(1.0, if selected { pal().primary } else { pal().outline_var }),
        egui::StrokeKind::Inside,
    );
    let icon_rect = Rect::from_center_size(Pos2::new(rect.left() + 17.0, rect.center().y), Vec2::splat(15.0));
    icons::paint_icon(p, icon_rect, icon, fg);
    p.text(Pos2::new(rect.left() + 31.0, rect.center().y), Align2::LEFT_CENTER, label, font, fg);
    resp.on_hover_cursor(egui::CursorIcon::PointingHand).clicked()
}

/// Preview card for a terminal colour theme.
fn theme_card(ui: &mut egui::Ui, th: &TerminalTheme, selected: bool) -> egui::Response {
    let (rect, resp) = ui.allocate_exact_size(Vec2::new(168.0, 78.0), Sense::click());
    let resp = resp.on_hover_cursor(egui::CursorIcon::PointingHand);
    if ui.is_rect_visible(rect) {
        let p = ui.painter();
        p.rect_filled(rect, CornerRadius::same(R_CTRL), th.bg);
        let stroke = if selected { Stroke::new(2.0, pal().primary) } else { Stroke::new(1.0, pal().outline_var) };
        p.rect_stroke(rect, CornerRadius::same(R_CTRL), stroke, egui::StrokeKind::Inside);
        p.text(
            Pos2::new(rect.left() + 14.0, rect.top() + 12.0),
            Align2::LEFT_TOP,
            "user@host:~$ ls",
            FontId::monospace(12.0),
            th.fg,
        );
        for (i, col) in [th.palette[1], th.palette[2], th.palette[3], th.palette[4], th.palette[5], th.palette[6]]
            .iter()
            .enumerate()
        {
            p.circle_filled(Pos2::new(rect.left() + 18.0 + i as f32 * 14.0, rect.top() + 44.0), 4.5, *col);
        }
        p.text(
            Pos2::new(rect.left() + 14.0, rect.bottom() - 10.0),
            Align2::LEFT_BOTTOM,
            th.name,
            FontId::proportional(12.0),
            th.fg,
        );
        if selected {
            let c = Pos2::new(rect.right() - 14.0, rect.top() + 14.0);
            p.circle_filled(c, 7.0, pal().primary);
            // Painted tick, so it never depends on font glyphs.
            let tick = Stroke::new(1.6, pal().on_primary);
            p.line_segment([Pos2::new(c.x - 3.2, c.y + 0.2), Pos2::new(c.x - 0.8, c.y + 2.6)], tick);
            p.line_segment([Pos2::new(c.x - 0.8, c.y + 2.6), Pos2::new(c.x + 3.4, c.y - 2.4)], tick);
        }
    }
    resp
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
        assert_eq!(agent_color("you"), pal().primary);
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

    #[test]
    fn update_banner_shows_for_new_versions_only_once() {
        use crate::update::Phase;
        let available = Phase::Available { version: "0.7.0".into(), url: "u".into() };
        assert!(update_banner_visible(&available, ""));
        assert!(!update_banner_visible(&available, "0.7.0"));
        assert!(update_banner_visible(&available, "0.6.9"));
        assert!(!update_banner_visible(&Phase::Idle, ""));
        assert!(!update_banner_visible(&Phase::Checking, ""));
        assert!(!update_banner_visible(&Phase::UpToDate, ""));
        assert!(!update_banner_visible(&Phase::Failed("x".into()), ""));
        let ready = Phase::Ready { version: "0.7.0".into(), path: "p".into() };
        assert!(update_banner_visible(&ready, ""));
        assert!(!update_banner_visible(&ready, "0.7.0"));
        assert!(update_banner_visible(&Phase::Downloading { version: "0.7.0".into() }, "0.7.0"));
        assert!(update_banner_visible(&Phase::Installing { version: "0.7.0".into() }, "0.7.0"));
    }

    #[test]
    fn terminal_themes_include_current_one_and_fallback_for_unknown_id() {
        assert_eq!(THEMES.len(), 4);
        assert_eq!(THEMES[0].id, "harbor");
        assert_eq!(theme_preset("material-dark").fg, DEF_FG);
        assert_eq!(theme_preset("material-dark").bg, DEF_BG);
        assert_eq!(theme_preset("material-dark").palette[1], Color32::from_rgb(205, 49, 49));
        assert_eq!(theme_preset("does-not-exist").id, "harbor");
        assert_eq!(theme_preset("high-contrast").bg, Color32::BLACK);
        let mut ids: Vec<&str> = THEMES.iter().map(|t| t.id).collect();
        ids.sort();
        ids.dedup();
        assert_eq!(ids.len(), THEMES.len());
        let t = theme_preset("high-contrast");
        assert_eq!(xterm_color(vt100::Color::Idx(4), t.fg, &t.palette), t.palette[4]);
        assert_eq!(xterm_color(vt100::Color::Default, t.fg, &t.palette), t.fg);
        // Default terminal themes match the interface colours.
        assert_eq!(theme_preset("harbor").bg, DARK.lowest);
        assert_eq!(theme_preset("harbor").fg, DARK.on);
        assert_eq!(theme_preset("paper-light").bg, LIGHT.lowest);
        assert_eq!(theme_preset("paper-light").fg, LIGHT.on);
    }

    #[test]
    fn default_terminal_theme_follows_interface_colour() {
        assert_eq!(paired_terminal_theme(true, "paper-light"), Some("harbor"));
        assert_eq!(paired_terminal_theme(false, "harbor"), Some("paper-light"));
        assert_eq!(paired_terminal_theme(true, "harbor"), None);
        assert_eq!(paired_terminal_theme(false, "paper-light"), None);
        assert_eq!(paired_terminal_theme(true, "material-dark"), None);
        assert_eq!(paired_terminal_theme(false, "high-contrast"), None);
    }

    #[test]
    fn font_presets_keep_fallback_order_and_default_for_unknown() {
        assert_eq!(font_preset("consolas").candidates[0], "consola.ttf");
        assert_eq!(font_preset("cascadia-mono").candidates[0], "CascadiaMono.ttf");
        assert_eq!(font_preset("cascadia-mono").candidates.last(), Some(&"consola.ttf"));
        assert_eq!(font_preset("nope").id, "cascadia-mono");
        assert!(font_preset("system").candidates.is_empty());
        assert!(!font_search_dirs().is_empty());
    }

    #[test]
    fn narrow_window_and_panel_caps_leave_terminal_room() {
        assert_eq!(NARROW_WINDOW_WIDTH, 1000.0);
        assert_eq!(panel_max_width(1200.0), 560.0);
        assert_eq!(panel_max_width(860.0), 380.0);
        assert_eq!(panel_max_width(700.0), 280.0);
    }

    #[test]
    fn search_matching_is_case_insensitive_and_finds_scrollback_rows() {
        assert_eq!(find_matches_in_text("two TWO two", "two"), vec![(0, 3), (4, 7), (8, 11)]);
        assert!(find_matches_in_text("short", "longer query").is_empty());
        assert!(find_matches_in_text("anything", "").is_empty());

        let nz = std::num::NonZeroU16::new;
        let mut parser = vt100::Parser::new(nz(3).unwrap(), nz(20).unwrap(), 100);
        for i in 0..8 {
            parser.process(format!("row{i} needle\r\n").as_bytes());
        }
        let hits = search_parser(&mut parser, "NEEDLE");
        assert_eq!(hits.len(), 8, "visible rows plus scrolled-back rows must all match");
        assert!(hits.iter().all(|h| h.start == 5 && h.end == 11));
        assert!(hits.windows(2).all(|w| w[0].row < w[1].row));
        assert_eq!(parser.screen().scrollback(), 0, "search restores live viewport");
    }

    #[test]
    fn ctrl_click_url_detection_and_multiline_paste_confirmation() {
        let line = "visit https://example.com/a?b=1, and http://x.test/p).";
        let urls = find_urls_in_line(line);
        assert_eq!(urls.len(), 2);
        assert_eq!(urls[0].2, "https://example.com/a?b=1");
        assert_eq!(urls[1].2, "http://x.test/p");
        assert_eq!(find_url_at(line, 10).as_deref(), Some("https://example.com/a?b=1"));
        assert_eq!(find_url_at(line, 40).as_deref(), Some("http://x.test/p"));
        assert!(find_url_at(line, 2).is_none());
        assert!(find_urls_in_line("xhttps://not-a-url").is_empty());
        assert!(find_urls_in_line("see (https://example.com/ok)").iter().any(|u| u.2 == "https://example.com/ok"));

        assert!(!paste_needs_confirm("single line"));
        assert!(paste_needs_confirm("echo one\necho two"));
        assert!(paste_needs_confirm("echo one\recho two"));
    }

    #[test]
    fn search_shortcut_does_not_match_plain_ctrl_keys() {
        let shift_f = search_shortcut_mods();
        assert!(shift_f.ctrl && shift_f.shift && !shift_f.alt && !shift_f.command && !shift_f.mac_cmd);
        assert!(egui::Modifiers::CTRL.matches_logically(egui::Modifiers::CTRL));
        assert!(!egui::Modifiers::CTRL.matches_logically(shift_f));
        assert!((egui::Modifiers::CTRL | egui::Modifiers::SHIFT).matches_logically(shift_f));
    }
}
