//! Native GUI. This module holds the app state, the frame loop and helpers that
//! several screens use; each screen and each part of the window has its own module.

use crate::hub::{Hub, Session, Source, activity_markdown};
use crate::icons::{self, Icon};
use crate::library::Id;
use crate::settings::Settings;
use crate::theme;
use eframe::egui::{
    self, Align, Color32, CornerRadius, FontId, Frame, Key, Layout, Margin, Pos2, RichText, Sense, Stroke, Vec2,
};
use std::collections::{HashMap, HashSet};
use std::sync::Arc;
use std::sync::atomic::Ordering;
use std::time::{Duration, Instant};

mod activity_page;
mod agent_view;
mod boxart;
mod connecting;
mod glyph;
mod hosts_page;
mod kit;
mod launch;
mod notify_page;
mod palette;
mod panel;
mod profiles_page;
mod settings_page;
mod share_page;
mod shell;
mod sidebar;
mod terminal;
mod vault_page;
mod workspace;

use shell::Route;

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

/// The names older screens use for the design tokens in `theme`.
pub(crate) fn pal() -> Pal {
    let t = theme::t();
    Pal {
        dark: t.dark,
        bg: t.bg,
        lowest: t.term,
        low: t.side,
        cont: t.side,
        high: t.raise,
        highest: t.raise,
        on: t.fg,
        on_var: t.mute,
        outline: theme::mix(t.mute, t.side, 0.2),
        outline_var: t.line,
        primary: t.solid,
        on_primary: t.on_solid,
        accent: t.agent,
        success: t.ok,
        tertiary: t.ask,
        error: t.no,
    }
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
        name: "Paper Light",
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
/// Terminal colours by id. "app" follows the app theme.
fn theme_preset(id: &str) -> TerminalTheme {
    THEMES.iter().find(|t| t.id == id).copied().unwrap_or_else(app_terminal_theme)
}

/// Terminal colours made from the app theme, so both always match.
fn app_terminal_theme() -> TerminalTheme {
    let t = theme::t();
    let (blue, magenta, cyan) = if t.dark {
        (rgb(0x7F, 0xB2, 0xFF), rgb(0xD9, 0xA0, 0xE8), rgb(0x74, 0xCF, 0xDB))
    } else {
        (rgb(0x1F, 0x5F, 0xB5), rgb(0x8A, 0x3A, 0x9C), rgb(0x12, 0x6E, 0x80))
    };
    let lift = |c: Color32| theme::mix(c, t.fg, 0.25);
    let (black, white) = if t.dark { (theme::mix(t.term, t.fg, 0.14), t.out) } else { (t.fg, theme::mix(t.mute, t.term, 0.25)) };
    TerminalTheme {
        id: "app",
        name: "Same as app",
        fg: t.out,
        bg: t.term,
        cursor: t.fg,
        selection_bg: theme::mix(t.term, t.agent, 0.38),
        selection_fg: t.fg,
        search_bg: theme::mix(t.term, t.ask, 0.35),
        search_current_bg: theme::mix(t.term, t.ask, 0.62),
        palette: [
            black, t.no, t.ok, t.ask, blue, magenta, cyan, white,
            t.mute, lift(t.no), lift(t.ok), lift(t.ask), lift(blue), lift(magenta), lift(cyan), t.fg,
        ],
    }
}

/// True when the quiet update banner must show for this phase.
fn update_banner_visible(phase: &crate::update::Phase, dismissed: &str) -> bool {
    use crate::update::Phase;
    match phase {
        Phase::Available { version, .. } | Phase::Ready { version, .. } => version != dismissed,
        Phase::Downloading { .. } | Phase::Installing { .. } | Phase::Installed { .. } => true,
        _ => false,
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
    FontPreset { id: "red-hat-mono", label: "Red Hat Mono", candidates: &[] },
    FontPreset { id: "consolas", label: "Consolas", candidates: &["consola.ttf", "CascadiaMono.ttf", "cour.ttf"] },
    FontPreset { id: "jetbrains-mono", label: "JetBrains Mono", candidates: &[] },
    FontPreset { id: "dejavu-sans-mono", label: "DejaVu Sans Mono", candidates: &["DejaVuSansMono.ttf", "LiberationMono-Regular.ttf", "NotoSansMono-Regular.ttf"] },
    FontPreset { id: "system", label: "System monospace", candidates: &[] },
];

fn font_preset(id: &str) -> FontPreset {
    *FONT_PRESETS.iter().find(|f| f.id == id).unwrap_or(&FONT_PRESETS[3])
}

const NARROW_WINDOW_WIDTH: f32 = 1000.0;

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
    empty_ssh_input: String,
    error: String,
    font: FontId,
    logo: egui::TextureHandle,
    conn_tab: ConnTab,
    conn_scope: usize,
    conn_test_started: Option<Instant>,
    confirm_regen: bool,
    /// Approval ids already seen, so a new request triggers the alert once.
    seen_approvals: std::collections::HashSet<u32>,
    /// Approval ids the user dismissed from the in-window alert.
    dismissed_approvals: std::collections::HashSet<u32>,
    copied: Option<(&'static str, Instant)>,
    /// Session shown in the second split pane (if any).
    other: Option<u32>,
    /// Which pane holds focus: false = first (left/top), true = second.
    active_second: bool,
    split_vertical: bool,
    /// Rename-session dialog data (session id, proposed name).
    renaming: Option<(u32, String)>,
    /// Focus the rename-session text field on its first frame.
    rename_focus: bool,
    route: Route,
    /// Settings section to come back to.
    settings_section: settings_page::Section,
    /// Top-level folders whose tabs are folded into their group name.
    folded_groups: HashSet<Id>,
    /// Sessions where the user picked the Terminal (false) or Agent (true) view.
    agent_views: HashMap<u32, bool>,
    /// The side panel shows the session log instead of access.
    panel_log: bool,
    /// Approval whose command is being edited, with the new text.
    card_edit: Option<(u32, String)>,
    /// Height that cards take at the bottom of each session.
    card_space: HashMap<u32, f32>,
    /// A screen has its own dialog open, so the terminal and shortcuts get no keys.
    dialog_open: bool,
    /// The Shortcuts page is recording a key combination.
    capture_keys: bool,
    /// Last run of the once-a-second checks.
    ticked: Instant,
    sidebar: sidebar::State,
    hosts_ui: hosts_page::State,
    profiles_ui: profiles_page::State,
    activity_ui: activity_page::State,
    share_ui: share_page::State,
    settings_ui: settings_page::State,
    palette_ui: palette::State,
    launch_ui: launch::State,
    vault_ui: vault_page::State,
    notify_ui: notify_page::State,
    replay: Option<Replay>,
    recordings: Vec<std::path::PathBuf>,
    crashed: bool,
    notice: Option<(String, Instant)>,
    // ---- layout / navigation (PR 2) ----
    panel_collapsed: bool,
    hosts_collapsed: bool,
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
        apply_theme(&cc.egui_ctx, &hub.settings.lock().unwrap_or_else(|e| e.into_inner()));
        let font_family = hub.settings.lock().unwrap_or_else(|e| e.into_inner()).font_family.clone();
        install_fonts(&cc.egui_ctx, &font_family);
        let icon = eframe::icon_data::from_png_bytes(include_bytes!("../../assets/icon.png")).expect("valid icon");
        let logo = cc.egui_ctx.load_texture(
            "logo",
            egui::ColorImage::from_rgba_unmultiplied([icon.width as usize, icon.height as usize], &icon.rgba),
            egui::TextureOptions::LINEAR,
        );
        let (font_size, restore, panel_collapsed, hosts_collapsed, window_pos, window_size, window_maximized, last_ssh) = {
            let st = hub.settings.lock().unwrap_or_else(|e| e.into_inner());
            (
                st.font_size,
                st.restore_sessions && std::env::var("TERMSHARE_NO_RESTORE").is_err(),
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
            route: Route::Sessions,
            settings_section: settings_page::Section::Appearance,
            folded_groups: HashSet::new(),
            agent_views: HashMap::new(),
            panel_log: false,
            card_edit: None,
            card_space: HashMap::new(),
            dialog_open: false,
            capture_keys: false,
            ticked: Instant::now(),
            sidebar: Default::default(),
            hosts_ui: Default::default(),
            profiles_ui: Default::default(),
            activity_ui: Default::default(),
            share_ui: Default::default(),
            settings_ui: Default::default(),
            palette_ui: Default::default(),
            launch_ui: Default::default(),
            vault_ui: Default::default(),
            notify_ui: Default::default(),
            replay: None,
            recordings: vec![],
            crashed,
            notice: None,
            panel_collapsed,
            hosts_collapsed,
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
            empty_ssh_input: last_ssh,
            error: String::new(),
            font: FontId::monospace(font_size),
            logo,
            conn_tab: ConnTab::Claude,
            conn_scope: 0,
            conn_test_started: None,
            confirm_regen: false,
            seen_approvals: std::collections::HashSet::new(),
            dismissed_approvals: std::collections::HashSet::new(),
            copied: None,
        };
        #[cfg(debug_assertions)]
        app.open_for_testing();
        // Quiet update check on start; the banner appears only when a newer version is out.
        app.updater.check();
        app
    }

    /// The settings. Do not hold the guard across a call to `hub.update_settings`.
    fn prefs(&self) -> std::sync::MutexGuard<'_, Settings> {
        self.hub.settings.lock().unwrap_or_else(|e| e.into_inner())
    }

    /// Debug builds start on the screen named in TERMSHARE_SCREEN, for screenshots.
    #[cfg(debug_assertions)]
    fn open_for_testing(&mut self) {
        use settings_page::Section;
        let Some(name) = std::env::var("TERMSHARE_SCREEN").ok().filter(|n| !n.is_empty()) else { return };
        if let Ok(id) = name.parse() {
            self.show_session(id);
            return;
        }
        let section = Section::ALL.into_iter().find(|s| s.label().to_lowercase().starts_with(&name.to_lowercase()));
        self.route = match name.as_str() {
            "hosts" => Route::Hosts,
            "profiles" => Route::Profiles,
            "activity" => Route::Activity,
            "share" => Route::Share,
            _ => section.map_or(Route::Sessions, Route::Settings),
        };
    }

    /// Run after a change to the app theme, agent colour or terminal font.
    fn restyle(&mut self, ctx: &egui::Context) {
        let st = self.prefs().clone();
        apply_theme(ctx, &st);
        install_fonts(ctx, &st.font_family);
        self.font = FontId::monospace(st.font_size);
        ctx.request_repaint();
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
    // Bundled fonts (SIL OFL, see assets/fonts). Geist goes first for the interface;
    // Segoe UI and egui's own fonts stay behind it for any glyph it lacks.
    fn add(fonts: &mut egui::FontDefinitions, name: &str, family: egui::FontFamily, bytes: &'static [u8]) {
        fonts.font_data.insert(name.to_string(), Arc::new(egui::FontData::from_static(bytes)));
        if let Some(list) = fonts.families.get_mut(&family) {
            list.insert(0, name.to_string());
        }
    }
    add(&mut fonts, "geist", egui::FontFamily::Proportional, include_bytes!("../../assets/fonts/Geist.ttf"));
    // Commands outside the terminal always have JetBrains Mono behind the chosen font.
    add(&mut fonts, "jetbrains-mono", egui::FontFamily::Monospace, include_bytes!("../../assets/fonts/JetBrainsMono.ttf"));
    let preset = font_preset(font_id);
    if preset.id == "red-hat-mono" {
        add(&mut fonts, "term-mono", egui::FontFamily::Monospace, include_bytes!("../../assets/fonts/RedHatMono-Regular.ttf"));
    } else if preset.id == "system" {
        if let Some(list) = fonts.families.get_mut(&egui::FontFamily::Monospace) {
            list.retain(|n| n != "jetbrains-mono");
        }
    } else {
        load_font_file(&mut fonts, "term-mono", egui::FontFamily::Monospace, &dirs, preset.candidates);
    }
    ctx.set_fonts(fonts);
}

/// Use the app theme and agent colour from the settings.
fn apply_theme(ctx: &egui::Context, st: &crate::settings::Settings) {
    theme::set(theme::tokens(&st.app_theme, &st.agent_color));
    apply_style(ctx);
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
  connect(host | ssh_args, new_session) - get a session from a saved host name or ssh arguments (omit both for a local shell); returns one that is already open there when it is free, new_session=true always opens another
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

// ---------- main layout (PR 2: layout & navigation) ----------

impl App {
    fn toggle_pause(&mut self) {
        let hub = self.hub.clone();
        let paused = hub.paused.load(Ordering::SeqCst);
        hub.paused.store(!paused, Ordering::SeqCst);
        hub.log(Source::System, "you", 0, if paused { "resumed AI access" } else { "paused AI access" });
    }

    fn toggle_search(&mut self) {
        self.search_open = !self.search_open;
        self.search_focus = self.search_open;
        self.search_jump_pending = self.search_open;
        self.search_cache_key = None;
    }

    fn set_hosts_sidebar(&mut self, open: bool) {
        self.hosts_collapsed = !open;
        self.narrow_hosts_override = open && self.window_narrow;
        if open {
            self.route = Route::Sessions;
        }
        self.hosts_effective_collapsed = self.hosts_collapsed || (self.window_narrow && !self.narrow_hosts_override);
        self.hub.update_settings(|s| s.hosts_collapsed = !open);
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
                self.show_session(s.id);
                self.error.clear();
            }
            Err(e) => {
                self.toast(format!("Could not open a shell: {e}"));
                self.error = e.to_string();
            }
        }
    }

    /// Connect to a typed address such as "user@host -p 2222". A saved host opens as itself.
    fn connect_ssh(&mut self, raw: &str) {
        let args = raw.trim().trim_start_matches("ssh ").trim().to_string();
        if args.is_empty() {
            return;
        }
        let saved = self.prefs().library.find(&args).map(|h| h.id);
        if let Some(id) = saved {
            self.empty_ssh_input.clear();
            self.open_host(id, None);
            return;
        }
        match self.hub.spawn(Some(&args), false) {
            Ok(s) => {
                self.show_session(s.id);
                self.error.clear();
                self.empty_ssh_input.clear();
                self.hub.update_settings(|st| {
                    st.recent_hosts.retain(|x| x != &args);
                    st.recent_hosts.insert(0, args.clone());
                    st.recent_hosts.truncate(6);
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
                let bracketed = s.parser.lock().unwrap_or_else(|e| e.into_inner()).screen().bracketed_paste();
                s.write_human(terminal::paste_bytes(&c.text, bracketed).as_bytes());
            }
        } else if cancel || !open {
            self.paste_confirm = None;
        }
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
                        "Agents see only sessions whose AI mode is shared (Read-only, Type-only, Auto or Unrestricted). Set it in the session toolbar or sidebar.",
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
        self.window_state(&ctx);
        self.background_work(&ctx);

        let sessions = self.hub.sessions();
        if self.current().is_none() {
            self.selected = sessions.iter().find(|s| Some(s.id) != self.other).or(sessions.first()).map(|s| s.id);
        }
        if self.other.is_some_and(|o| self.hub.get(o).is_none() || Some(o) == self.selected) {
            self.other = None;
            self.active_second = false;
        }
        if self.current().is_none() {
            self.search_open = false;
            if self.route == Route::Share {
                self.route = Route::Sessions;
            }
        }
        if self.paste_requested.is_some_and(|t| t.elapsed() > Duration::from_secs(2)) {
            self.paste_requested = None;
        }
        let now = self.now();
        if self.card_edit.as_ref().is_some_and(|(id, _)| !now.cards.iter().any(|c| c.id == *id)) {
            self.card_edit = None;
        }

        self.resize_edges(&ctx);
        if self.launch_scene(ui) {
            return;
        }
        self.shortcuts(&ctx, &now);
        self.dialog_open = false;
        self.title_bar(ui, &now);
        self.rail(ui, &now);
        if self.crashed {
            self.crash_banner(ui);
        }
        self.update_banner(ui);
        match self.route {
            Route::Sessions => {
                self.hosts_sidebar(ui, &now);
                self.side_panel(ui, &now);
                self.workspace(ui, &now);
            }
            Route::Settings(section) => self.settings_page(ui, section),
            page => {
                egui::CentralPanel::default().frame(Frame::new().fill(theme::t().bg)).show(ui, |ui| match page {
                    Route::Hosts => self.hosts_page(ui),
                    Route::Profiles => self.profiles_page(ui),
                    Route::Activity => self.activity_page(ui),
                    _ => self.share_page(ui),
                });
            }
        }

        self.hidden_approvals(&ctx, &now);
        self.palette(&ctx);
        self.replay_window(&ctx);
        self.rename_window(&ctx);
        self.paste_confirm_window(&ctx);
        self.notices(&ctx);
    }
}

impl App {
    /// Window size, focus, close-to-tray and "show" requests from the tray or a second launch.
    fn window_state(&mut self, ctx: &egui::Context) {
        self.track_window_geometry(ctx);
        self.window_width = ctx.input(|i| i.viewport().inner_rect.map(|r| r.width())).unwrap_or(self.window_width);
        self.window_narrow = self.window_width < NARROW_WINDOW_WIDTH;
        if !self.window_narrow {
            self.narrow_hosts_override = false;
        }
        self.hosts_effective_collapsed = self.hosts_collapsed || (self.window_narrow && !self.narrow_hosts_override);
        self.hub.window_focused.store(ctx.input(|i| i.focused), Ordering::SeqCst);
        if ctx.input(|i| i.viewport().close_requested()) {
            self.save_window_geometry();
            if self._tray.is_some()
                && self.prefs().close_to_tray
                && !self.hub.quit_requested.load(Ordering::SeqCst)
                && !crate::update::setup_is_closing_apps()
            {
                ctx.send_viewport_cmd(egui::ViewportCommand::CancelClose);
                ctx.send_viewport_cmd(egui::ViewportCommand::Visible(false));
            }
        }
        if self.hub.show_requested.swap(false, Ordering::SeqCst) {
            crate::tray::show_window(ctx, &self.hub);
        }
    }

    /// Replay playback, updates, and checks that run once a second.
    fn background_work(&mut self, ctx: &egui::Context) {
        if let Some(r) = &mut self.replay {
            r.tick();
            if r.playing {
                ctx.request_repaint_after(Duration::from_millis(33));
            }
        }
        if self.updater.poll() {
            // This process keeps its live sessions; the new version starts on the next launch.
            let version = match self.updater.phase() {
                crate::update::Phase::Installed { version } => version.clone(),
                _ => String::new(),
            };
            self.toast(format!("termshare {version} is installed and starts the next time you open termshare"));
        }
        if self.updater.busy() {
            ctx.request_repaint_after(Duration::from_millis(100));
        }
        if self.ticked.elapsed() >= Duration::from_secs(1) {
            self.ticked = Instant::now();
            for id in self.hub.end_expired_access() {
                if let Some(s) = self.hub.get(id) {
                    self.toast(format!("Agent access to {} has ended", s.name()));
                }
            }
        }
        // Keeps clocks, agent states and access timers current.
        let live = !self.hub.clients.lock().unwrap_or_else(|e| e.into_inner()).is_empty();
        ctx.request_repaint_after(if live { Duration::from_millis(500) } else { Duration::from_secs(5) });
    }

    fn crash_banner(&mut self, ui: &mut egui::Ui) {
        let c = theme::t();
        egui::Panel::top("crash").show_separator_line(false).frame(Frame::new().fill(c.side).inner_margin(Margin::symmetric(16, 8))).show(ui, |ui| {
            ui.horizontal(|ui| {
                ui.label(kit::text("termshare closed unexpectedly last time. A crash report was saved.", 14.0, kit::REGULAR, c.no));
                if kit::Btn::new("Show report").height(28.0).show(ui).clicked() {
                    reveal(&crate::settings::crash_log_path());
                }
                if kit::Btn::new("Dismiss").plain().height(28.0).show(ui).clicked() {
                    self.crashed = false;
                }
            });
        });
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

impl App {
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
                    ui.label(small("Listening", pal().success));
                } else {
                    ui.label(small("Not listening", pal().error));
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
        let (theme, spacing) = {
            let st = self.hub.settings.lock().unwrap_or_else(|e| e.into_inner());
            (theme_preset(&st.theme), st.line_spacing)
        };
        let cell = terminal::Cell::measure(ctx, &self.font, spacing);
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
                    let size = Vec2::new(r.size.0 as f32 * cell.w, r.size.1 as f32 * cell.h);
                    let (rect, _) = ui.allocate_exact_size(size, Sense::hover());
                    let painter = ui.painter_at(rect);
                    painter.rect_filled(rect, 0.0, theme.bg);
                    let look = terminal::Look { font: &self.font, cell, theme, selected: None, hits: &[] };
                    terminal::paint_cells(&painter, rect.min, r.parser.screen(), &look);
                });
            });
        if !open {
            self.replay = None;
        }
    }

}

// ---------- settings page widgets ----------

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
        assert_eq!(theme_preset("does-not-exist").id, "app");
        assert_eq!(theme_preset("high-contrast").bg, Color32::BLACK);
        let mut ids: Vec<&str> = THEMES.iter().map(|t| t.id).collect();
        ids.sort();
        ids.dedup();
        assert_eq!(ids.len(), THEMES.len());
    }

    #[test]
    fn the_app_terminal_theme_is_readable_in_every_app_theme() {
        for app in &theme::APP_THEMES {
            theme::set(theme::tokens(app.id, "periwinkle"));
            let t = theme_preset("app");
            assert_eq!((t.id, t.bg), ("app", theme::t().term));
            for (i, c) in t.palette.iter().enumerate().skip(1) {
                let r = theme::contrast(*c, t.bg);
                assert!(r >= 3.0, "{} colour {i}: {r:.2}", app.name);
            }
            for bg in [t.selection_bg, t.search_bg] {
                assert!(theme::contrast(t.selection_fg, bg) >= 4.5, "{}", app.name);
            }
        }
        theme::set(theme::tokens("graphite", "periwinkle"));
    }

    #[test]
    fn font_presets_keep_fallback_order_and_default_for_unknown() {
        assert_eq!(font_preset("consolas").candidates[0], "consola.ttf");
        assert_eq!(font_preset("cascadia-mono").candidates[0], "CascadiaMono.ttf");
        assert_eq!(font_preset("cascadia-mono").candidates.last(), Some(&"consola.ttf"));
        assert_eq!(font_preset("nope").id, "jetbrains-mono");
        assert!(font_preset("system").candidates.is_empty());
        assert!(!font_search_dirs().is_empty());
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

}
