//! Native GUI: title bar, connect bar, session tabs, terminal view (rendered
//! from the vt100 screen), status footer, and the AI / MCP inspector sidebar.
//! Colours follow the dark Material-style tokens of the design mock.

use crate::hub::{
    ActivityFilter, ActivityStatus, Decision, Hub, LogEntry, Session, SessionMode, Source, activity_markdown, activity_matches,
};
use crate::icons::{self, Icon};
use crate::safety::Class;
use crate::settings::{SavedHost, grouped_hosts};
use eframe::egui::{
    self, Align, Align2, Color32, CornerRadius, FontId, Frame, Key, Layout, Margin, Pos2, Rect, RichText, Sense, Stroke, Vec2,
};
use std::sync::Arc;
use std::sync::atomic::Ordering;
use std::time::{Duration, Instant};

// ---- design tokens: NexusSSH look (slate light / zinc dark), switchable at runtime ----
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
    bg: c(0xE8ECEF),
    lowest: c(0xFFFFFF),
    low: c(0xF7F9FA),
    cont: c(0xF7F9FA),
    high: c(0xEEF2F4),
    highest: c(0xE1E7EB),
    on: c(0x1B2630),
    on_var: c(0x5F6E7A),
    outline: c(0x9AA8B3),
    outline_var: c(0xD5DCE1),
    primary: c(0x3F6AE0),
    on_primary: c(0xFFFFFF),
    accent: c(0x3F6AE0),
    success: c(0x2C8F68),
    tertiary: c(0xC98A2B),
    error: c(0xC0443A),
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

pub(crate) fn pal() -> Pal {
    PAL.with(|p| p.get())
}

fn set_pal(dark: bool) {
    PAL.with(|p| p.set(if dark { DARK } else { LIGHT }));
}

/// Width of the left column in a terminal that holds the You / AI labels.
const GUTTER_W: f32 = 56.0;
/// Colour for rows the person typed.
const YOU_COLOR: Color32 = Color32::from_rgb(0xE0, 0xA6, 0x4A);

const DEF_FG: Color32 = Color32::from_rgb(0xE2, 0xE2, 0xE9);
const DEF_BG: Color32 = Color32::from_rgb(0x0C, 0x0E, 0x13);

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

static THEMES: [TerminalTheme; 12] = [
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
        id: "harbor",
        name: "Harbor (teal navy, default)",
        fg: rgb(0xD6, 0xE2, 0xEA),
        bg: rgb(0x13, 0x21, 0x2C),
        cursor: rgb(0xD6, 0xE2, 0xEA),
        selection_bg: rgb(0x2B, 0x4A, 0x6B),
        selection_fg: Color32::WHITE,
        search_bg: rgb(0x5A, 0x4E, 0x23),
        search_current_bg: rgb(0x9A, 0x6B, 0x1C),
        palette: [
            rgb(0x0E, 0x19, 0x23), rgb(0xE0, 0x6C, 0x62), rgb(0x6F, 0xD0, 0xA6), rgb(0xE5, 0xC0, 0x7B),
            rgb(0x7A, 0xA2, 0xF7), rgb(0xC7, 0x92, 0xEA), rgb(0x56, 0xC8, 0xD8), rgb(0xD6, 0xE2, 0xEA),
            rgb(0x5C, 0x73, 0x84), rgb(0xF2, 0x8B, 0x82), rgb(0x8F, 0xE3, 0xBE), rgb(0xF0, 0xD5, 0x8A),
            rgb(0x9D, 0xBB, 0xFF), rgb(0xDD, 0xA9, 0xF2), rgb(0x7E, 0xDD, 0xEB), rgb(0xFF, 0xFF, 0xFF),
        ],
    },
    TerminalTheme {
        id: "solarized-dark",
        name: "Solarized Dark",
        fg: rgb(0x83, 0x94, 0x96),
        bg: rgb(0x00, 0x2B, 0x36),
        cursor: rgb(0x93, 0xA1, 0xA1),
        selection_bg: rgb(0x07, 0x36, 0x42),
        selection_fg: rgb(0xEE, 0xE8, 0xD5),
        search_bg: rgb(0x17, 0x45, 0x4C),
        search_current_bg: rgb(0x6B, 0x4E, 0x00),
        palette: [
            rgb(0x07, 0x36, 0x42), rgb(0xDC, 0x32, 0x2F), rgb(0x85, 0x99, 0x00), rgb(0xB5, 0x89, 0x00),
            rgb(0x26, 0x8B, 0xD2), rgb(0xD3, 0x36, 0x82), rgb(0x2A, 0xA1, 0x98), rgb(0xEE, 0xE8, 0xD5),
            rgb(0x00, 0x2B, 0x36), rgb(0xCB, 0x4B, 0x16), rgb(0x58, 0x6E, 0x75), rgb(0x65, 0x7B, 0x83),
            rgb(0x83, 0x94, 0x96), rgb(0x6C, 0x71, 0xC4), rgb(0x93, 0xA1, 0xA1), rgb(0xFD, 0xF6, 0xE3),
        ],
    },
    TerminalTheme {
        id: "dracula",
        name: "Dracula",
        fg: rgb(0xF8, 0xF8, 0xF2),
        bg: rgb(0x28, 0x2A, 0x36),
        cursor: rgb(0xF8, 0xF8, 0xF2),
        selection_bg: rgb(0x44, 0x47, 0x5A),
        selection_fg: rgb(0xF8, 0xF8, 0xF2),
        search_bg: rgb(0x4A, 0x4C, 0x63),
        search_current_bg: rgb(0x8F, 0x6A, 0x1E),
        palette: [
            rgb(0x21, 0x22, 0x2C), rgb(0xFF, 0x55, 0x55), rgb(0x50, 0xFA, 0x7B), rgb(0xF1, 0xFA, 0x8C),
            rgb(0xBD, 0x93, 0xF9), rgb(0xFF, 0x79, 0xC6), rgb(0x8B, 0xE9, 0xFD), rgb(0xF8, 0xF8, 0xF2),
            rgb(0x62, 0x72, 0xA4), rgb(0xFF, 0x6E, 0x6E), rgb(0x69, 0xFF, 0x94), rgb(0xFF, 0xFF, 0xA5),
            rgb(0xD6, 0xAC, 0xFF), rgb(0xFF, 0x92, 0xDF), rgb(0xA4, 0xFF, 0xFF), rgb(0xFF, 0xFF, 0xFF),
        ],
    },
    TerminalTheme {
        id: "gruvbox-dark",
        name: "Gruvbox Dark",
        fg: rgb(0xEB, 0xDB, 0xB2),
        bg: rgb(0x28, 0x28, 0x28),
        cursor: rgb(0xEB, 0xDB, 0xB2),
        selection_bg: rgb(0x50, 0x49, 0x45),
        selection_fg: rgb(0xEB, 0xDB, 0xB2),
        search_bg: rgb(0x45, 0x40, 0x3B),
        search_current_bg: rgb(0x8F, 0x6A, 0x1E),
        palette: [
            rgb(0x28, 0x28, 0x28), rgb(0xCC, 0x24, 0x1D), rgb(0x98, 0x97, 0x1A), rgb(0xD7, 0x99, 0x21),
            rgb(0x45, 0x85, 0x88), rgb(0xB1, 0x62, 0x86), rgb(0x68, 0x9D, 0x6A), rgb(0xA8, 0x99, 0x84),
            rgb(0x92, 0x83, 0x74), rgb(0xFB, 0x49, 0x34), rgb(0xB8, 0xBB, 0x26), rgb(0xFA, 0xBD, 0x2F),
            rgb(0x83, 0xA5, 0x98), rgb(0xD3, 0x86, 0x9B), rgb(0x8E, 0xC0, 0x7C), rgb(0xEB, 0xDB, 0xB2),
        ],
    },
    TerminalTheme {
        id: "paper-light",
        name: "Paper Light",
        fg: rgb(0x2B, 0x2B, 0x2B),
        bg: rgb(0xF7, 0xF3, 0xE8),
        cursor: rgb(0x2B, 0x2B, 0x2B),
        selection_bg: rgb(0xB3, 0xD4, 0xFC),
        selection_fg: rgb(0x1A, 0x1A, 0x1A),
        search_bg: rgb(0xFF, 0xE5, 0x8F),
        search_current_bg: rgb(0xFF, 0xB3, 0x00),
        palette: [
            rgb(0x2B, 0x2B, 0x2B), rgb(0xC9, 0x1A, 0x1A), rgb(0x2E, 0x7D, 0x32), rgb(0xA6, 0x7C, 0x00),
            rgb(0x1E, 0x5A, 0xA8), rgb(0x8E, 0x3A, 0x8E), rgb(0x0F, 0x7C, 0x82), rgb(0xB3, 0xB3, 0xB3),
            rgb(0x66, 0x66, 0x66), rgb(0xE5, 0x39, 0x35), rgb(0x43, 0xA0, 0x47), rgb(0xC4, 0x90, 0x00),
            rgb(0x3B, 0x78, 0xD8), rgb(0xAB, 0x47, 0xBC), rgb(0x26, 0xA6, 0xAD), rgb(0xF5, 0xF5, 0xF5),
        ],
    },
    TerminalTheme {
        id: "molokai",
        name: "Molokai",
        fg: rgb(0xf8, 0xf8, 0xf2),
        bg: rgb(0x1b, 0x1d, 0x1e),
        cursor: rgb(0xf8, 0xf8, 0xf0),
        selection_bg: rgb(0x49, 0x48, 0x3e),
        selection_fg: Color32::WHITE,
        search_bg: rgb(74, 72, 32),
        search_current_bg: rgb(148, 106, 26),
        palette: [
            rgb(0x1b, 0x1d, 0x1e), rgb(0xf9, 0x26, 0x72), rgb(0x82, 0xb4, 0x14), rgb(0xfd, 0x97, 0x1f),
            rgb(0x26, 0x8b, 0xd2), rgb(0x8c, 0x54, 0xfe), rgb(0x56, 0xc2, 0xd6), rgb(0xcc, 0xcc, 0xc6),
            rgb(0x50, 0x53, 0x54), rgb(0xff, 0x59, 0x95), rgb(0xb6, 0xe3, 0x54), rgb(0xfe, 0xed, 0x6c),
            rgb(0x62, 0xad, 0xff), rgb(0x9e, 0x6f, 0xfe), rgb(0x8c, 0xed, 0xff), rgb(0xf8, 0xf8, 0xf2),
        ],
    },
    TerminalTheme {
        id: "one-dark",
        name: "One Dark",
        fg: rgb(0xab, 0xb2, 0xbf),
        bg: rgb(0x28, 0x2c, 0x34),
        cursor: rgb(0x52, 0x8b, 0xff),
        selection_bg: rgb(0x3e, 0x44, 0x51),
        selection_fg: Color32::WHITE,
        search_bg: rgb(74, 72, 32),
        search_current_bg: rgb(148, 106, 26),
        palette: [
            rgb(0x28, 0x2c, 0x34), rgb(0xe0, 0x6c, 0x75), rgb(0x98, 0xc3, 0x79), rgb(0xe5, 0xc0, 0x7b),
            rgb(0x61, 0xaf, 0xef), rgb(0xc6, 0x78, 0xdd), rgb(0x56, 0xb6, 0xc2), rgb(0xab, 0xb2, 0xbf),
            rgb(0x5c, 0x63, 0x70), rgb(0xe0, 0x6c, 0x75), rgb(0x98, 0xc3, 0x79), rgb(0xe5, 0xc0, 0x7b),
            rgb(0x61, 0xaf, 0xef), rgb(0xc6, 0x78, 0xdd), rgb(0x56, 0xb6, 0xc2), rgb(0xff, 0xff, 0xff),
        ],
    },
    TerminalTheme {
        id: "nord",
        name: "Nord",
        fg: rgb(0xd8, 0xde, 0xe9),
        bg: rgb(0x2e, 0x34, 0x40),
        cursor: rgb(0xd8, 0xde, 0xe9),
        selection_bg: rgb(0x43, 0x4c, 0x5e),
        selection_fg: Color32::WHITE,
        search_bg: rgb(74, 72, 32),
        search_current_bg: rgb(148, 106, 26),
        palette: [
            rgb(0x3b, 0x42, 0x52), rgb(0xbf, 0x61, 0x6a), rgb(0xa3, 0xbe, 0x8c), rgb(0xeb, 0xcb, 0x8b),
            rgb(0x81, 0xa1, 0xc1), rgb(0xb4, 0x8e, 0xad), rgb(0x88, 0xc0, 0xd0), rgb(0xe5, 0xe9, 0xf0),
            rgb(0x4c, 0x56, 0x6a), rgb(0xbf, 0x61, 0x6a), rgb(0xa3, 0xbe, 0x8c), rgb(0xeb, 0xcb, 0x8b),
            rgb(0x81, 0xa1, 0xc1), rgb(0xb4, 0x8e, 0xad), rgb(0x8f, 0xbc, 0xbb), rgb(0xec, 0xef, 0xf4),
        ],
    },
    TerminalTheme {
        id: "solarized-light",
        name: "Solarized Light",
        fg: rgb(0x65, 0x7b, 0x83),
        bg: rgb(0xfd, 0xf6, 0xe3),
        cursor: rgb(0x58, 0x6e, 0x75),
        selection_bg: rgb(0xee, 0xe8, 0xd5),
        selection_fg: rgb(0x1A, 0x1A, 0x1A),
        search_bg: rgb(0xFF, 0xE5, 0x8F),
        search_current_bg: rgb(0xFF, 0xB3, 0x00),
        palette: [
            rgb(0x07, 0x36, 0x42), rgb(0xdc, 0x32, 0x2f), rgb(0x85, 0x99, 0x00), rgb(0xb5, 0x89, 0x00),
            rgb(0x26, 0x8b, 0xd2), rgb(0xd3, 0x36, 0x82), rgb(0x2a, 0xa1, 0x98), rgb(0xee, 0xe8, 0xd5),
            rgb(0x00, 0x2b, 0x36), rgb(0xcb, 0x4b, 0x16), rgb(0x58, 0x6e, 0x75), rgb(0x65, 0x7b, 0x83),
            rgb(0x83, 0x94, 0x96), rgb(0x6c, 0x71, 0xc4), rgb(0x93, 0xa1, 0xa1), rgb(0xfd, 0xf6, 0xe3),
        ],
    },
    TerminalTheme {
        id: "github-light",
        name: "GitHub Light",
        fg: rgb(0x24, 0x29, 0x2f),
        bg: rgb(0xff, 0xff, 0xff),
        cursor: rgb(0x09, 0x69, 0xda),
        selection_bg: rgb(0xdd, 0xf4, 0xff),
        selection_fg: rgb(0x1A, 0x1A, 0x1A),
        search_bg: rgb(0xFF, 0xE5, 0x8F),
        search_current_bg: rgb(0xFF, 0xB3, 0x00),
        palette: [
            rgb(0x24, 0x29, 0x2f), rgb(0xcf, 0x22, 0x2e), rgb(0x11, 0x63, 0x29), rgb(0x4d, 0x2d, 0x00),
            rgb(0x09, 0x69, 0xda), rgb(0x82, 0x50, 0xdf), rgb(0x1b, 0x7c, 0x83), rgb(0x6e, 0x77, 0x81),
            rgb(0x57, 0x60, 0x6a), rgb(0xa4, 0x0e, 0x26), rgb(0x1a, 0x7f, 0x37), rgb(0x63, 0x3c, 0x01),
            rgb(0x21, 0x8b, 0xff), rgb(0xa4, 0x75, 0xf9), rgb(0x31, 0x92, 0xaa), rgb(0x8c, 0x95, 0x9f),
        ],
    },
    TerminalTheme {
        id: "classic",
        name: "Classic",
        fg: rgb(0xe5, 0xe5, 0xe5),
        bg: rgb(0x00, 0x00, 0x00),
        cursor: rgb(0xe5, 0xe5, 0xe5),
        selection_bg: rgb(0x44, 0x47, 0x5a),
        selection_fg: Color32::WHITE,
        search_bg: rgb(74, 72, 32),
        search_current_bg: rgb(148, 106, 26),
        palette: [
            rgb(0x00, 0x00, 0x00), rgb(0xcd, 0x00, 0x00), rgb(0x00, 0xcd, 0x00), rgb(0xcd, 0xcd, 0x00),
            rgb(0x00, 0x00, 0xee), rgb(0xcd, 0x00, 0xcd), rgb(0x00, 0xcd, 0xcd), rgb(0xe5, 0xe5, 0xe5),
            rgb(0x7f, 0x7f, 0x7f), rgb(0xff, 0x00, 0x00), rgb(0x00, 0xff, 0x00), rgb(0xff, 0xff, 0x00),
            rgb(0x5c, 0x5c, 0xff), rgb(0xff, 0x00, 0xff), rgb(0x00, 0xff, 0xff), rgb(0xff, 0xff, 0xff),
        ],
    },
];

fn theme_preset(id: &str) -> &'static TerminalTheme {
    THEMES.iter().find(|t| t.id == id).unwrap_or(&THEMES[0])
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
    About,
}

impl SettingsSection {
    const ALL: [SettingsSection; 6] = [
        SettingsSection::Appearance,
        SettingsSection::AiAccess,
        SettingsSection::Mcp,
        SettingsSection::App,
        SettingsSection::Recordings,
        SettingsSection::About,
    ];

    fn label(self) -> &'static str {
        match self {
            SettingsSection::Appearance => "Appearance",
            SettingsSection::AiAccess => "AI & approvals",
            SettingsSection::Mcp => "MCP & agents",
            SettingsSection::App => "App & sessions",
            SettingsSection::Recordings => "Recordings",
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
            SettingsSection::About => "Version, file locations, diagnostics and keyboard shortcuts.",
        }
    }

    fn icon(self) -> Icon {
        match self {
            SettingsSection::Appearance => Icon::Eye,
            SettingsSection::AiAccess => Icon::Shield,
            SettingsSection::Mcp => Icon::Plug,
            SettingsSection::App => Icon::Terminal,
            SettingsSection::Recordings => Icon::Play,
            SettingsSection::About => Icon::Pulse,
        }
    }
}

#[derive(Clone, Debug)]
enum HostDialog {
    Add { name: String, args: String, group: String },
    Rename { idx: usize, name: String },
    Group { idx: usize, group: String },
}

#[derive(Clone, Debug, PartialEq)]
enum PaletteAction {
    NewLocalShell,
    FocusConnectInput,
    ConnectArgs(String),
    OpenHost { idx: usize, args: String },
    SwitchSession(u32),
    ShareCurrent,
    StopSharingCurrent,
    TogglePause,
    OpenConnectWizard,
    OpenSettings,
    ToggleHostsSidebar,
    ToggleAgentPanel,
    RenameCurrent,
    SplitToggle,
    CopyJoinCode,
}

#[derive(Clone, Debug)]
struct PaletteItem {
    action: PaletteAction,
    title: String,
    subtitle: String,
    keywords: String,
}

fn palette_matches(item: &PaletteItem, query: &str) -> bool {
    let q = query.trim().to_ascii_lowercase();
    if q.is_empty() {
        return true;
    }
    let hay = format!("{} {} {}", item.title, item.subtitle, item.keywords).to_ascii_lowercase();
    q.split_whitespace().all(|tok| hay.contains(tok))
}

fn filter_palette(items: &[PaletteItem], query: &str) -> Vec<PaletteItem> {
    let mut out: Vec<PaletteItem> = items.iter().filter(|it| palette_matches(it, query)).cloned().collect();
    if let Some(target) = palette_connect_target(query) {
        out.retain(|it| it.action != PaletteAction::ConnectArgs(target.clone()));
        out.insert(
            0,
            PaletteItem {
                action: PaletteAction::ConnectArgs(target.clone()),
                title: format!("Connect {target}"),
                subtitle: "Open a new SSH session".into(),
                keywords: "ssh connect host".into(),
            },
        );
    }
    out
}

/// If the palette query looks like an `ssh` destination, return its arguments.
fn palette_connect_target(query: &str) -> Option<String> {
    let mut q = query.trim();
    if q.is_empty() {
        return None;
    }
    if let Some(rest) = q.strip_prefix("ssh ") {
        q = rest.trim();
    }
    if q.is_empty() || q.starts_with('/') {
        return None;
    }
    let first = q.split_whitespace().next()?;
    let looks_host = first.contains('@') || first.contains('.') || first.contains(':');
    looks_host.then(|| q.to_string())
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
    /// Rename-session dialog data (session id, proposed name).
    renaming: Option<(u32, String)>,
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
    show_palette: bool,
    palette_query: String,
    palette_sel: usize,
    palette_focus: bool,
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
        let (font_size, restore, panel_width, panel_collapsed, hosts_collapsed) = {
            let st = hub.settings.lock().unwrap_or_else(|e| e.into_inner());
            (
                st.font_size,
                st.restore_sessions && std::env::var("TERMSHARE_NO_RESTORE").is_err(),
                st.panel_width,
                st.panel_collapsed,
                st.hosts_collapsed,
            )
        };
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
            show_palette: false,
            palette_query: String::new(),
            palette_sel: 0,
            palette_focus: false,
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
            _tray: tray,
            hub,
            selected,
            ssh_input: String::new(),
            empty_ssh_input: String::new(),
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
        SessionMode::Auto => "The AI runs commands itself. Dangerous ones always ask you first.",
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
    Frame::new()
        .fill(pal().lowest)
        .stroke(Stroke::new(1.0, pal().outline_var))
        .corner_radius(CornerRadius::same(8))
        .inner_margin(Margin::same(2))
        .show(ui, |ui| {
            ui.spacing_mut().item_spacing.x = 2.0;
            ui.horizontal(|ui| {
                let font = FontId::proportional(12.5);
                for m in SessionMode::ALL {
                    let selected = m == current;
                    let fg = if selected { pal().bg } else { pal().on_var };
                    let text_w = ui
                        .ctx()
                        .fonts_mut(|f| f.layout_no_wrap(m.label().to_string(), font.clone(), fg).size().x);
                    let (rect, resp) = ui.allocate_exact_size(Vec2::new(10.0 + 14.0 + 6.0 + text_w + 10.0, 26.0), Sense::click());
                    let fill = if selected {
                        pal().on
                    } else if resp.hovered() {
                        pal().highest
                    } else {
                        Color32::TRANSPARENT
                    };
                    let fg = if !selected && resp.hovered() { pal().on } else { fg };
                    ui.painter().rect_filled(rect, CornerRadius::same(6), fill);
                    let icon_rect = Rect::from_center_size(Pos2::new(rect.left() + 17.0, rect.center().y), Vec2::splat(14.0));
                    icons::paint_icon(ui.painter(), icon_rect, mode_icon(m), fg);
                    ui.painter().text(
                        Pos2::new(rect.left() + 30.0, rect.center().y),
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
                    ui.label(RichText::new(it.title.clone()).size(13.0).color(pal().on));
                    if let Some(c) = &it.code {
                        ui.label(mono(shorten(c, 56)).size(11.5).background_color(pal().high));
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

fn pill(ui: &mut egui::Ui, dot_color: Color32, text: &str, text_color: Color32) -> egui::Response {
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
        })
        .response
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

fn build_palette_items(
    sessions: &[Arc<Session>],
    hosts: &[SavedHost],
    paused: bool,
    current: Option<u32>,
) -> Vec<PaletteItem> {
    let mut items = vec![
        PaletteItem {
            action: PaletteAction::NewLocalShell,
            title: "New local shell".into(),
            subtitle: "Open a local terminal session".into(),
            keywords: "new local shell terminal bash".into(),
        },
        PaletteItem {
            action: PaletteAction::FocusConnectInput,
            title: "Quick connect…".into(),
            subtitle: "Focus the ssh user@host box in the hosts sidebar".into(),
            keywords: "ssh connect quick".into(),
        },
        PaletteItem {
            action: PaletteAction::TogglePause,
            title: if paused { "Resume AI access".into() } else { "Pause AI".into() },
            subtitle: "Global hard stop for every agent".into(),
            keywords: "pause resume ai stop".into(),
        },
    ];
    for (idx, h) in hosts.iter().enumerate() {
        items.push(PaletteItem {
            action: PaletteAction::OpenHost { idx, args: h.args.clone() },
            title: format!("Open host {}", h.name),
            subtitle: format!("ssh {}", h.args),
            keywords: format!("host saved ssh {} {}", h.args, h.group),
        });
    }
    for s in sessions {
        items.push(PaletteItem {
            action: PaletteAction::SwitchSession(s.id),
            title: format!("Switch to session #{} {}", s.id, s.name()),
            subtitle: format!("AI mode {}", s.mode().label()),
            keywords: format!("switch session tab {} {}", s.id, s.name()),
        });
    }
    if current.is_some() {
        items.push(PaletteItem {
            action: PaletteAction::ShareCurrent,
            title: "Share current session (Auto)".into(),
            subtitle: "Agents can run commands; approvals still apply".into(),
            keywords: "share ai auto".into(),
        });
        items.push(PaletteItem {
            action: PaletteAction::StopSharingCurrent,
            title: "Stop sharing current session (Private)".into(),
            subtitle: "Agents cannot see or control it".into(),
            keywords: "stop sharing private unshare".into(),
        });
        items.push(PaletteItem {
            action: PaletteAction::CopyJoinCode,
            title: "Copy join code message".into(),
            subtitle: "Let an already-connected AI attach to this session".into(),
            keywords: "join code copy share".into(),
        });
        items.push(PaletteItem {
            action: PaletteAction::RenameCurrent,
            title: "Rename current session…".into(),
            subtitle: "Change the tab name".into(),
            keywords: "rename session title".into(),
        });
        items.push(PaletteItem {
            action: PaletteAction::SplitToggle,
            title: "Toggle split view".into(),
            subtitle: "Show two sessions side by side or stacked".into(),
            keywords: "split unsplit pane two".into(),
        });
    }
    items.push(PaletteItem {
        action: PaletteAction::OpenConnectWizard,
        title: "Connect an AI agent…".into(),
        subtitle: "Setup wizard: Claude Code, Codex, OpenCode, Other".into(),
        keywords: "connect agent wizard setup mcp".into(),
    });
    items.push(PaletteItem {
        action: PaletteAction::OpenSettings,
        title: "Open settings".into(),
        subtitle: "Font, approvals, recordings, MCP connection".into(),
        keywords: "settings preferences options".into(),
    });
    items.push(PaletteItem {
        action: PaletteAction::ToggleHostsSidebar,
        title: "Toggle hosts sidebar".into(),
        subtitle: "Show or hide the saved-hosts sidebar".into(),
        keywords: "toggle sidebar hosts left".into(),
    });
    items.push(PaletteItem {
        action: PaletteAction::ToggleAgentPanel,
        title: "Toggle Agents / Approvals / Activity panel".into(),
        subtitle: "Show or hide the right panel".into(),
        keywords: "toggle sidebar panel right agents approvals activity".into(),
    });
    items
}

#[derive(Clone, Copy)]
struct RightPanelData<'a> {
    listening: bool,
    port: &'a str,
    pending_all: &'a [(u32, Option<u32>, String, String, Class)],
    paused: bool,
    activity: &'a [LogEntry],
    allow_approval_keys: bool,
    /// Approvals already shown inline in a visible terminal; the panel doesn't repeat them.
    inline_ids: &'a [u32],
}

impl App {
    fn open_palette(&mut self) {
        self.show_palette = true;
        self.palette_query.clear();
        self.palette_sel = 0;
        self.palette_focus = true;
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

    fn apply_palette_action(&mut self, ctx: &egui::Context, action: PaletteAction) {
        let hub = self.hub.clone();
        match action {
            PaletteAction::NewLocalShell => self.spawn_local(),
            PaletteAction::FocusConnectInput => {
                if self.hosts_effective_collapsed {
                    self.set_hosts_sidebar(true);
                }
                self.focus_ssh_input = true;
            }
            PaletteAction::ConnectArgs(args) => self.connect_ssh(&args),
            PaletteAction::OpenHost { args, .. } => self.connect_ssh(&args),
            PaletteAction::SwitchSession(id) => {
                if hub.get(id).is_some() {
                    self.select(id);
                }
            }
            PaletteAction::ShareCurrent => {
                if let Some(s) = self.current() {
                    set_session_mode(&hub, &s, SessionMode::Auto);
                }
            }
            PaletteAction::StopSharingCurrent => {
                if let Some(s) = self.current() {
                    set_session_mode(&hub, &s, SessionMode::Private);
                }
            }
            PaletteAction::TogglePause => self.toggle_pause(),
            PaletteAction::OpenConnectWizard => {
                self.show_connect = true;
                self.confirm_regen = false;
                self.conn_test_started = None;
            }
            PaletteAction::OpenSettings => {
                self.show_settings = true;
                self.settings_scroll_epoch = self.settings_scroll_epoch.wrapping_add(1);
                self.recordings = list_recordings();
            }
            PaletteAction::ToggleHostsSidebar => {
                let open = self.hosts_effective_collapsed;
                self.set_hosts_sidebar(open);
            }
            PaletteAction::ToggleAgentPanel => {
                self.panel_collapsed = !self.panel_collapsed;
                let v = self.panel_collapsed;
                hub.update_settings(|s| s.panel_collapsed = v);
            }
            PaletteAction::RenameCurrent => {
                if let Some(s) = self.current() {
                    self.renaming = Some((s.id, s.name()));
                }
            }
            PaletteAction::SplitToggle => self.toggle_split(),
            PaletteAction::CopyJoinCode => {
                if let Some(cur) = self.current() {
                    self.copy_join_code(ctx, &cur);
                }
            }
        }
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
        egui::Panel::top("topbar")
            .frame(Frame::new().fill(pal().low).inner_margin(Margin::symmetric(12, 6)))
            .show(ui, |ui| {
                ui.horizontal(|ui| {
                    ui.add(egui::Image::new(&self.logo).fit_to_exact_size(Vec2::splat(22.0)));
                    ui.label(RichText::new("termshare").strong().size(15.0));
                    ui.separator();
                    if icons::icon_button(ui, Icon::PanelLeft, 17, "Toggle hosts sidebar", !self.hosts_effective_collapsed).clicked() {
                        let open = self.hosts_effective_collapsed;
                        self.set_hosts_sidebar(open);
                    }
                    if icons::icon_button(ui, Icon::PanelRight, 17, "Toggle Agents / Approvals / Activity panel", !self.panel_collapsed).clicked() {
                        self.panel_collapsed = !self.panel_collapsed;
                        let v = self.panel_collapsed;
                        self.hub.update_settings(|s| s.panel_collapsed = v);
                    }
                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                        if icons::icon_button(ui, Icon::Gear, 17, "Settings", false).clicked() {
                            self.show_settings = true;
                            self.settings_scroll_epoch = self.settings_scroll_epoch.wrapping_add(1);
                            self.recordings = list_recordings();
                        }
                        if icons::icon_text_button(ui, Icon::Search, "Commands", false, false)
                            .on_hover_text("Command palette (Ctrl+Shift+P)")
                            .clicked()
                        {
                            self.open_palette();
                        }
                        ui.label(small("Ctrl+Shift+P", pal().outline));
                    });
                });
            });
    }

    fn footer(&mut self, ui: &mut egui::Ui, cur: Option<&Arc<Session>>, paused: bool, approvals_on: bool) {
        let no_approval_flag = self.hub.no_approval_flag.load(Ordering::SeqCst);
        let status = self.hub.mcp_status.lock().unwrap_or_else(|e| e.into_inner()).clone();
        let listening = status.starts_with("http");
        let port = status.rsplit(':').next().and_then(|x| x.strip_suffix("/mcp")).unwrap_or("?").to_string();
        egui::Panel::bottom("footer")
            .frame(Frame::new().fill(pal().low).inner_margin(Margin::symmetric(12, 4)))
            .show(ui, |ui| {
                ui.horizontal(|ui| {
                    ui.spacing_mut().item_spacing.x = 20.0;
                    match cur {
                        Some(s) => {
                            ui.label(small(format!("{} connected", shorten(&s.name(), 22)), pal().on_var));
                            let access = match s.mode() {
                                SessionMode::Private => "AI has no access",
                                SessionMode::ReadOnly => "AI can read only",
                                SessionMode::TypeOnly => "AI can type, you press Enter",
                                SessionMode::Auto => "AI can run commands",
                            };
                            ui.label(small(if paused { "AI paused" } else { access }, if paused { pal().tertiary } else { pal().on_var }));
                        }
                        None => {
                            ui.label(small("No session", pal().outline));
                        }
                    }
                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                        ui.label(small(
                            if listening { format!("MCP :{port}") } else { "MCP off".to_string() },
                            if listening { pal().on_var } else { pal().error },
                        ))
                        .on_hover_text(if listening { format!("MCP server: {status}") } else { status.clone() });
                        dot(ui, if listening { pal().success } else { pal().error });
                        ui.add_space(8.0);
                        let approval_text = if approvals_on {
                            "Approvals required"
                        } else if no_approval_flag {
                            "Approvals off (--no-approval)"
                        } else {
                            "Approvals off"
                        };
                        ui.label(small(approval_text, if approvals_on { pal().on_var } else { pal().tertiary }));
                        if let Some(s) = cur {
                            ui.label(small(format!("Mode: {}", s.mode().label()), pal().on_var));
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
                .frame(Frame::new().fill(pal().low).inner_margin(Margin::symmetric(6, 8)))
                .show(ui, |ui| {
                    ui.vertical_centered(|ui| {
                        if icons::icon_button(ui, Icon::PanelLeft, 18, "Show hosts sidebar", false).clicked() {
                            expand = true;
                        }
                        ui.add_space(4.0);
                        if icons::icon_button(ui, Icon::Folders, 18, "Hosts", false)
                            .on_hover_text("Saved hosts and quick connect (expand sidebar)")
                            .clicked()
                        {
                            expand = true;
                        }
                        ui.add_space(4.0);
                        if icons::icon_button(ui, Icon::Search, 18, "Command palette (Ctrl+Shift+P)", false).clicked() {
                            self.open_palette();
                        }
                    });
                });
            if expand {
                self.set_hosts_sidebar(true);
            }
            return;
        }

        let sessions = hub.sessions();
        let hosts = hub.settings.lock().unwrap_or_else(|e| e.into_inner()).hosts.clone();
        let mut open_args: Option<String> = None;
        let mut forget_idx: Option<usize> = None;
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
            .frame(Frame::new().fill(pal().low).inner_margin(Margin::symmetric(12, 8)))
            .show(ui, |ui| {
                ui.horizontal(|ui| {
                    let (r, _) = ui.allocate_exact_size(Vec2::splat(16.0), Sense::hover());
                    icons::paint_icon(ui.painter(), r, Icon::Folders, pal().primary);
                    ui.label(RichText::new("Connect").strong().size(14.0));
                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                        if icons::icon_button(ui, Icon::PanelLeft, 15, "Collapse hosts sidebar", false).clicked() {
                            collapse = true;
                        }
                        if icons::icon_button(ui, Icon::Plus, 15, "Add host", false).clicked() {
                            add_clicked = true;
                        }
                    });
                });
                let mut enter = false;
                Frame::new()
                    .fill(pal().lowest)
                    .stroke(Stroke::new(1.0, pal().outline_var))
                    .corner_radius(CornerRadius::same(8))
                    .inner_margin(Margin::symmetric(8, 5))
                    .show(ui, |ui| {
                        ui.horizontal(|ui| {
                            ui.label(mono("ssh").color(pal().primary));
                            let w = ui.available_width();
                            let r = ui.add(
                                egui::TextEdit::singleline(&mut quick_input)
                                    .frame(Frame::NONE)
                                    .font(egui::TextStyle::Monospace)
                                    .hint_text("user@host -p 22")
                                    .desired_width(w),
                            );
                            if self.focus_ssh_input {
                                r.request_focus();
                                self.focus_ssh_input = false;
                            }
                            enter = r.lost_focus() && ui.input(|i| i.key_pressed(Key::Enter));
                        });
                    });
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
                ui.label(RichText::new("Open now").strong().size(13.0).color(pal().on_var));
                if sessions.is_empty() {
                    ui.label(small("No sessions open.", pal().on_var));
                }
                for s in &sessions {
                    let alive = s.alive.load(Ordering::SeqCst);
                    let picked = self.selected == Some(s.id);
                    let row = Frame::new()
                        .fill(if picked { pal().high } else { pal().lowest })
                        .stroke(Stroke::new(1.0, if picked { pal().accent } else { pal().outline_var }))
                        .corner_radius(CornerRadius::same(8))
                        .inner_margin(Margin::symmetric(8, 6))
                        .show(ui, |ui| {
                            ui.set_width(ui.available_width());
                            ui.horizontal(|ui| {
                                dot(ui, if alive { pal().success } else { pal().error });
                                ui.vertical(|ui| {
                                    ui.spacing_mut().item_spacing.y = 2.0;
                                    ui.label(RichText::new(shorten(&s.name(), 22)).strong().size(13.5));
                                    let addr = s.ssh_args.clone().unwrap_or_else(|| "local shell".to_string());
                                    ui.label(mono(shorten(&addr, 26)).size(11.0).color(pal().on_var));
                                });
                            });
                        });
                    if row.response.interact(Sense::click()).on_hover_cursor(egui::CursorIcon::PointingHand).clicked() {
                        self.selected = Some(s.id);
                    }
                    ui.add_space(2.0);
                }
                ui.add_space(10.0);
                ui.label(RichText::new("Saved hosts").strong().size(13.0).color(pal().on_var));
                Frame::new()
                    .fill(pal().lowest)
                    .stroke(Stroke::new(1.0, pal().outline_var))
                    .corner_radius(CornerRadius::same(8))
                    .inner_margin(Margin::symmetric(8, 4))
                    .show(ui, |ui| {
                        ui.horizontal(|ui| {
                            let (r, _) = ui.allocate_exact_size(Vec2::splat(14.0), Sense::hover());
                            icons::paint_icon(ui.painter(), r, Icon::Search, pal().on_var);
                            let w = ui.available_width();
                            ui.add(
                                egui::TextEdit::singleline(&mut self.host_search)
                                    .frame(Frame::NONE)
                                    .hint_text("Search hosts")
                                    .desired_width(w),
                            );
                        });
                    });
                ui.add_space(2.0);

                let groups = grouped_hosts(&hosts, &self.host_search);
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
                            ui.horizontal(|ui| {
                                let (r, _) = ui.allocate_exact_size(Vec2::splat(12.0), Sense::hover());
                                icons::paint_icon(ui.painter(), r, Icon::Folder, pal().outline);
                                ui.label(small(group.clone(), pal().outline));
                            });
                            for &idx in idxs {
                                let h = &hosts[idx];
                                let open = host_is_open(h, &sessions);
                                let (rect, resp) = ui.allocate_exact_size(
                                    Vec2::new(ui.available_width(), 24.0),
                                    Sense::click(),
                                );
                                if resp.hovered() {
                                    ui.painter().rect_filled(rect, CornerRadius::same(5), pal().high);
                                }
                                let dot_col = if open { pal().success } else { pal().outline };
                                ui.painter().circle_filled(Pos2::new(rect.left() + 9.0, rect.center().y), 3.5, dot_col);
                                ui.painter().text(
                                    Pos2::new(rect.left() + 20.0, rect.center().y),
                                    egui::Align2::LEFT_CENTER,
                                    shorten(&h.name, 22),
                                    FontId::proportional(12.5),
                                    pal().on,
                                );
                                let resp = resp.on_hover_text(format!(
                                    "ssh {}\n{} · Click to open in a new session · Right-click for more",
                                    h.args,
                                    if open { "open in a session" } else { "no open session" }
                                ));
                                if resp.clicked() {
                                    open_args = Some(h.args.clone());
                                }
                                resp.context_menu(|ui| {
                                    if ui.button("Open in new session").clicked() {
                                        open_args = Some(h.args.clone());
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
                                    if ui.button("Forget").clicked() {
                                        forget_idx = Some(idx);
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
        if let Some(idx) = forget_idx {
            hub.update_settings(|st| {
                if idx < st.hosts.len() {
                    st.hosts.remove(idx);
                }
            });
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
                .corner_radius(CornerRadius::same(12))
                .inner_margin(Margin::same(10))
                .show(ui, |ui| {
                    ui.set_width(ui.available_width());
                    let head = ui.horizontal(|ui| {
                        dot(ui, color);
                        ui.label(small(shorten(&agent, 20), pal().on).strong());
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
                    let focused_now = self.approval_focus == Some(id) || ui.memory(|m| m.has_focus(fr.id));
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
                    match &class {
                        Class::ReadOnly => ui.label(small("Risk: Read-only — only inspects state.", pal().success)),
                        Class::Normal => ui.label(small("Risk: Normal — changes state and needs your OK.", pal().tertiary)),
                        Class::Dangerous(why) => ui.label(small(format!("Risk: Dangerous — {why}"), pal().error)),
                    };
                    if focused_now {
                        ui.label(small("Card focused: Enter = Allow once · Esc = Deny", pal().primary));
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
                    CornerRadius::same(12),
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

    /// Default view of the side panel: who is connected, a Pause button and a
    /// readable timeline of what the AI did and what is waiting for you.
    fn overview_panel(&mut self, ui: &mut egui::Ui, data: &RightPanelData<'_>) {
        let RightPanelData { listening, pending_all, paused, activity, allow_approval_keys, inline_ids, .. } = *data;
        let hub = self.hub.clone();
        let clients = hub.client_snapshot();
        let mut collapse = false;
        let mut toggle_pause = false;
        let mut connect = false;
        let mut open_tab: Option<RightTab> = None;

        ui.horizontal(|ui| {
            let (rect, _) = ui.allocate_exact_size(Vec2::splat(36.0), Sense::hover());
            let tint = if paused { pal().tertiary } else { pal().primary };
            ui.painter().rect_filled(rect, CornerRadius::same(10), tint);
            ui.painter()
                .text(rect.center(), Align2::CENTER_CENTER, "AI", FontId::proportional(14.0), pal().on_primary);
            ui.vertical(|ui| {
                ui.spacing_mut().item_spacing.y = 1.0;
                let title = match clients.len() {
                    0 => "No AI connected".to_string(),
                    1 => "AI agent".to_string(),
                    n => format!("{n} AI agents"),
                };
                ui.label(RichText::new(title).strong().size(14.5));
                let (sub, col) = if paused {
                    ("Paused. The AI can't act".to_string(), pal().tertiary)
                } else if clients.is_empty() {
                    if listening {
                        ("Waiting for an agent".to_string(), pal().on_var)
                    } else {
                        ("Not listening".to_string(), pal().error)
                    }
                } else {
                    match clients.iter().filter_map(|(_, c)| c.sessions.last().copied()).next_back() {
                        Some(n) => (format!("Connected to session {n}"), pal().success),
                        None => ("Connected".to_string(), pal().success),
                    }
                };
                ui.label(small(sub, col));
            });
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                if icons::icon_button(ui, Icon::PanelRight, 15, "Collapse panel", false).clicked() {
                    collapse = true;
                }
                let label = if paused { "Resume AI" } else { "Pause AI" };
                if icons::icon_text_button(ui, if paused { Icon::Play } else { Icon::Pause }, label, paused, false)
                    .on_hover_text("Global hard stop: refuses every AI tool call until resumed")
                    .clicked()
                {
                    toggle_pause = true;
                }
            });
        });
        if clients.is_empty() {
            ui.add_space(6.0);
            if icons::icon_text_button(ui, Icon::Plug, "Connect AI agent", true, true).clicked() {
                connect = true;
            }
        }
        // approvals that have no terminal to appear in (e.g. a new connection)
        for p in pending_all {
            if !inline_ids.contains(&p.0) {
                ui.add_space(6.0);
                self.approval_card(ui, &hub, p, allow_approval_keys);
            }
        }
        ui.add_space(12.0);
        ui.label(RichText::new("Recent activity").strong().size(13.0).color(pal().on_var));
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
            ui.horizontal_wrapped(|ui| {
                if ui.link("Manage agents").clicked() {
                    open_tab = Some(RightTab::Agents);
                }
                if ui.link("Approval settings").clicked() {
                    open_tab = Some(RightTab::Approvals);
                }
                if ui.link("Full activity log").clicked() {
                    open_tab = Some(RightTab::Activity);
                }
            });
        });

        if toggle_pause {
            self.toggle_pause();
        }
        if connect {
            self.show_connect = true;
            self.confirm_regen = false;
            self.conn_test_started = None;
        }
        if let Some(t) = open_tab {
            self.right_tab = t;
        }
        if collapse {
            self.panel_collapsed = true;
            hub.update_settings(|s| s.panel_collapsed = true);
        }
    }

    fn right_panel_contents(&mut self, ui: &mut egui::Ui, ctx: &egui::Context, data: &RightPanelData<'_>) {
        let RightPanelData {
            listening,
            port,
            pending_all,
            paused,
            activity,
            allow_approval_keys,
            inline_ids,
        } = *data;
        let hub = self.hub.clone();
        let pending_count = pending_all.len();
        let mut collapse = false;
        let mut toggle_pause = false;

        if self.right_tab == RightTab::Overview {
            self.overview_panel(ui, data);
            return;
        }

        ui.horizontal(|ui| {
            if ui.small_button("‹").on_hover_text("Back to overview").clicked() {
                self.right_tab = RightTab::Overview;
            }
            for (tab, label) in [
                (RightTab::Agents, "Agents"),
                (RightTab::Approvals, "Approvals"),
                (RightTab::Activity, "Activity"),
            ] {
                let selected = self.right_tab == tab;
                let text = if tab == RightTab::Approvals && pending_count > 0 {
                    format!("{label} {pending_count}")
                } else {
                    label.to_string()
                };
                let color = if tab == RightTab::Approvals && pending_count > 0 {
                    pal().error
                } else if selected {
                    pal().on
                } else {
                    pal().on_var
                };
                let b = egui::Button::new(RichText::new(text).size(12.5).color(color))
                    .fill(if selected { pal().high } else { Color32::TRANSPARENT })
                    .stroke(if selected { Stroke::new(1.0, pal().accent) } else { Stroke::NONE })
                    .corner_radius(CornerRadius::same(6))
                    .min_size(Vec2::new(0.0, 26.0));
                if ui.add(b).clicked() {
                    self.right_tab = tab;
                }
            }
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                if icons::icon_button(ui, Icon::PanelRight, 15, "Collapse panel", false).clicked() {
                    collapse = true;
                }
            });
        });
        ui.add_space(2.0);
        ui.horizontal(|ui| {
            let label = if paused { "Resume AI" } else { "Pause AI" };
            if icons::icon_text_button(ui, if paused { Icon::Play } else { Icon::Pause }, label, paused, false)
                .on_hover_text("Global hard stop: refuses every AI tool call until resumed")
                .clicked()
            {
                toggle_pause = true;
            }
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                if listening {
                    pill(ui, pal().success, &format!("Listening :{port}"), pal().success);
                } else {
                    pill(ui, pal().error, "Not listening", pal().error);
                }
            });
        });
        if toggle_pause {
            self.toggle_pause();
        }
        if pending_count > 0 && self.right_tab != RightTab::Approvals {
            let jump = egui::Button::new(small(
                format!("{pending_count} pending approval{} — show Approvals", if pending_count == 1 { "" } else { "s" }),
                pal().error,
            ))
            .fill(pal().high)
            .stroke(Stroke::new(1.0, pal().error))
            .corner_radius(CornerRadius::same(6))
            .min_size(Vec2::new(ui.available_width(), 24.0));
            if ui.add(jump).clicked() {
                self.right_tab = RightTab::Approvals;
            }
        }
        ui.add_space(2.0);

        match self.right_tab {
            RightTab::Overview => {}
            RightTab::Agents => {
                if icons::icon_text_button(ui, Icon::Plug, "Connect AI agent", true, true).clicked() {
                    self.show_connect = true;
                    self.confirm_regen = false;
                    self.conn_test_started = None;
                }
                ui.add_space(2.0);
                card(ui, pal().outline_var, |ui| {
                    ui.label(RichText::new("Session AI control").strong().size(13.0));
                    if let Some(s) = hub.get(self.selected.unwrap_or(0)) {
                        ui.label(small(format!("Session #{} · {}", s.id, shorten(&s.name(), 28)), pal().on_var));
                        if let Some(m) = session_mode_control(ui, s.mode()) {
                            set_session_mode(&hub, &s, m);
                        }
                        ui.label(small(mode_description(s.mode()), pal().on_var));
                    } else {
                        ui.label(small("No active session. Open a local shell or connect to a host.", pal().on_var));
                    }
                });
                ui.add_space(2.0);
                let clients = hub.client_snapshot();
                let session_hint = "Per-agent controls rely on the client's Mcp-Session-Id header. A request with no or an unknown id is treated as an unregistered agent and is not affected by per-agent Pause/Disconnect; global Pause AI and Regenerate token are the hard stops.";
                ui.horizontal(|ui| {
                    ui.label(RichText::new("Connected agents").strong().size(13.0))
                        .on_hover_text(session_hint);
                    ui.label(small(format!("{} live", clients.len()), pal().on_var));
                });
                egui::ScrollArea::vertical()
                    .id_salt("agents_scroll")
                    .auto_shrink([false, false])
                    .show(ui, |ui| {
                        if clients.is_empty() {
                            ui.label(small("No agents connected yet. Use Connect AI agent above.", pal().on_var));
                        }
                        for (sid, info) in &clients {
                            let col = agent_color(&info.name);
                            let mut toggle_pause_client: Option<bool> = None;
                            let mut disconnect = false;
                            Frame::new()
                                .fill(pal().cont)
                                .stroke(Stroke::new(1.0, if info.paused { pal().tertiary } else { col }))
                                .corner_radius(CornerRadius::same(10))
                                .inner_margin(Margin::same(8))
                                .show(ui, |ui| {
                                    ui.set_width(ui.available_width());
                                    ui.spacing_mut().item_spacing.y = 3.0;
                                    ui.horizontal(|ui| {
                                        dot(ui, col);
                                        ui.label(small(shorten(&info.name, 24), pal().on).strong());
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
                    if ui
                        .checkbox(&mut req, "Require approval")
                        .on_hover_text("Ask before every AI action; dangerous commands always ask")
                        .changed()
                    {
                        hub.set_require_approval(req);
                    }
                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                        if pending_count > 0 {
                            pill(ui, pal().error, &format!("{pending_count} pending"), pal().error);
                        } else {
                            ui.label(small("0 pending", pal().on_var));
                        }
                    });
                });
                ui.add_space(2.0);
                egui::ScrollArea::vertical()
                    .id_salt("approvals_scroll")
                    .auto_shrink([false, false])
                    .show(ui, |ui| {
                        if pending_all.is_empty() {
                            ui.label(small(
                                "No approvals waiting. Agent actions that need your OK appear here, at the top of the panel.",
                                pal().on_var,
                            ));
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
                    ui.label(RichText::new("Activity").strong().size(13.0));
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
                ui.horizontal_wrapped(|ui| {
                    egui::ComboBox::from_id_salt("act_agent")
                        .selected_text(self.act_agent.clone().unwrap_or_else(|| "All agents".into()))
                        .width(84.0)
                        .show_ui(ui, |ui| {
                            ui.selectable_value(&mut self.act_agent, None, "All agents");
                            for a in &agents {
                                ui.selectable_value(&mut self.act_agent, Some(a.clone()), a);
                            }
                        });
                    egui::ComboBox::from_id_salt("act_session")
                        .selected_text(self.act_session.map(|s| format!("#{s}")).unwrap_or_else(|| "All sessions".into()))
                        .width(78.0)
                        .show_ui(ui, |ui| {
                            ui.selectable_value(&mut self.act_session, None, "All sessions");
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
                        .width(84.0)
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
                            ui.label(small("No activity yet. Agent commands and input appear here.", pal().on_var));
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
        if self.panel_collapsed {
            let mut expand: Option<RightTab> = None;
            let mut toggle_pause = false;
            egui::Panel::right("side_collapsed")
                .exact_size(46.0)
                .frame(Frame::new().fill(pal().low).inner_margin(Margin::symmetric(6, 8)))
                .show(ui, |ui| {
                    ui.vertical_centered(|ui| {
                        if icons::icon_button(ui, Icon::PanelRight, 18, "Show Agents / Approvals / Activity panel", false).clicked() {
                            expand = Some(RightTab::Agents);
                        }
                        ui.add_space(4.0);
                        if icons::icon_button(ui, Icon::Robot, 18, "Agents", self.right_tab == RightTab::Agents).clicked() {
                            expand = Some(RightTab::Agents);
                        }
                        let shield = icons::icon_button(
                            ui,
                            Icon::Shield,
                            18,
                            &format!("Approvals{}", if pending_count > 0 { format!(" ({pending_count} pending)") } else { String::new() }),
                            self.right_tab == RightTab::Approvals,
                        );
                        if pending_count > 0 {
                            let c = Pos2::new(shield.rect.right() - 5.0, shield.rect.top() + 6.0);
                            ui.painter().circle_filled(c, 7.5, pal().error);
                            ui.painter().text(
                                c,
                                egui::Align2::CENTER_CENTER,
                                pending_count.min(9).to_string(),
                                FontId::proportional(9.5),
                                pal().bg,
                            );
                        }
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
                    });
                });
            if toggle_pause {
                self.toggle_pause();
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
            .frame(Frame::new().fill(pal().low).inner_margin(Margin::symmetric(12, 8)))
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
            ui.label(RichText::new(shorten(&cur.name(), 28)).strong().size(16.0));
            let addr = cur.ssh_args.clone().unwrap_or_else(|| "local shell".to_string());
            ui.label(small(shorten(&addr, 32), pal().on_var));
            ui.label(small(format!("Up {}", fmt_elapsed(cur.uptime())), pal().on_var));
            let (r, c) = cur.parser.lock().unwrap_or_else(|e| e.into_inner()).screen().size();
            ui.label(small(format!("{} × {}", c.get(), r.get()), pal().on_var));
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                Frame::new()
                    .stroke(Stroke::new(1.0, pal().outline_var))
                    .corner_radius(CornerRadius::same(6))
                    .inner_margin(Margin::symmetric(8, 2))
                    .show(ui, |ui| {
                        // this row is laid out right to left, so add the pieces in reverse
                        if ui.link("Copy").clicked() {
                            do_copy_code = true;
                        }
                        ui.label(mono(cur.code.clone()).strong());
                        ui.label(small("Join code", pal().on_var));
                    });
            });
        });
        ui.add_space(2.0);
        // The description sits beside the mode switch when there is room, else under it.
        let inline_desc = ui.available_width() > 900.0;
        ui.horizontal(|ui| {
            if let Some(m) = session_mode_control(ui, cur.mode()) {
                set_session_mode(&hub, cur, m);
            }
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                let resp = icons::icon_button(ui, Icon::Ellipsis, 17, "Session actions: share, rename, split, reconnect, close", false);
                let mut req = hub.require_approval.load(Ordering::SeqCst);
                if ui
                    .checkbox(&mut req, "Require approval")
                    .on_hover_text("Ask before every AI action; dangerous commands always ask")
                    .changed()
                {
                    hub.set_require_approval(req);
                }
                let desc = mode_description(cur.mode());
                if inline_desc {
                    ui.with_layout(Layout::left_to_right(Align::Center), |ui| {
                        ui.add(egui::Label::new(small(desc, pal().on_var)).truncate())
                            .on_hover_text(desc);
                    });
                }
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
            });
        });
        if !inline_desc {
            ui.label(small(mode_description(cur.mode()), pal().on_var));
        }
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
                if icons::icon_text_button(ui, Icon::Stop, "Stop", false, false)
                    .on_hover_text("Send Ctrl-C to stop this command")
                    .clicked()
                {
                    hub.stop_agent(cur);
                }
            });
        }
        if do_rename {
            self.renaming = Some((cur.id, cur.name()));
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
        match &mut dlg {
            HostDialog::Add { name, args, group } => {
                egui::Window::new("Add host")
                    .open(&mut open)
                    .collapsible(false)
                    .resizable(false)
                    .anchor(egui::Align2::CENTER_CENTER, [0.0, 0.0])
                    .frame(window_frame())
                    .show(ctx, |ui| {
                        ui.label(small("Name", pal().on_var));
                        ui.add(egui::TextEdit::singleline(name).desired_width(280.0));
                        ui.label(small("ssh arguments (e.g. user@host -p 2222)", pal().on_var));
                        ui.add(egui::TextEdit::singleline(args).desired_width(280.0));
                        ui.label(small("Group (optional)", pal().on_var));
                        ui.add(egui::TextEdit::singleline(group).desired_width(280.0));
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
                        ui.add(egui::TextEdit::singleline(name).desired_width(280.0));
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
            HostDialog::Group { idx, group } => {
                egui::Window::new("Move host to group")
                    .open(&mut open)
                    .collapsible(false)
                    .resizable(false)
                    .anchor(egui::Align2::CENTER_CENTER, [0.0, 0.0])
                    .frame(window_frame())
                    .show(ctx, |ui| {
                        let _ = idx;
                        ui.label(small("Group name (empty = Ungrouped)", pal().on_var));
                        ui.add(egui::TextEdit::singleline(group).desired_width(280.0));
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
        }
        if save {
            open = false;
            let hub = self.hub.clone();
            match &dlg {
                HostDialog::Add { name, args, group } => {
                    let (name, args, group) = (name.trim().to_string(), args.trim().to_string(), group.trim().to_string());
                    if !name.is_empty() && !args.is_empty() {
                        hub.update_settings(|st| {
                            st.hosts.push(SavedHost { name, args, group, last_used: None });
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
                            h.group = group;
                        }
                    });
                }
            }
        }
        if open && !cancel && !save {
            self.host_dialog = Some(dlg);
        }
    }

    fn palette_window(&mut self, ctx: &egui::Context, sessions: &[Arc<Session>], paused: bool) {
        if !self.show_palette {
            return;
        }
        let hosts = self.hub.settings.lock().unwrap_or_else(|e| e.into_inner()).hosts.clone();
        let items = build_palette_items(sessions, &hosts, paused, self.selected);
        let filtered = filter_palette(&items, &self.palette_query);
        if self.palette_sel >= filtered.len() {
            self.palette_sel = filtered.len().saturating_sub(1);
        }
        let mut clicked_action: Option<PaletteAction> = None;
        let screen_w = ctx.input(|i| i.viewport().inner_rect.map(|r| r.width()).unwrap_or(900.0));
        let w = (screen_w - 80.0).clamp(280.0, 520.0);
        egui::Window::new("Command palette")
            .title_bar(false)
            .collapsible(false)
            .resizable(false)
            .anchor(egui::Align2::CENTER_TOP, [0.0, 52.0])
            .fixed_size(Vec2::new(w, 0.0))
            .frame(window_frame())
            .show(ctx, |ui| {
                ui.set_width(w - 32.0);
                ui.horizontal(|ui| {
                    let (r, _) = ui.allocate_exact_size(Vec2::splat(16.0), Sense::hover());
                    icons::paint_icon(ui.painter(), r, Icon::Search, pal().on_var);
                    let aw = ui.available_width();
                    let resp = ui.add(
                        egui::TextEdit::singleline(&mut self.palette_query)
                            .frame(Frame::NONE)
                            .hint_text("Type a command, or an ssh destination like user@host")
                            .desired_width(aw)
                            .font(FontId::proportional(14.0)),
                    );
                    if self.palette_focus {
                        resp.request_focus();
                        self.palette_focus = false;
                    }
                    if resp.changed() {
                        self.palette_sel = 0;
                    }
                });
                ui.separator();
                egui::ScrollArea::vertical()
                    .id_salt("palette_scroll")
                    .max_height(280.0)
                    .auto_shrink([false, true])
                    .show(ui, |ui| {
                        if filtered.is_empty() {
                            ui.label(small("No matching commands. Try ssh user@host or a saved host name.", pal().on_var));
                        }
                        for (i, item) in filtered.iter().enumerate() {
                            let selected = i == self.palette_sel;
                            let b = egui::Button::new(
                                RichText::new(format!("{}\n{}", item.title, item.subtitle))
                                    .size(12.5)
                                    .color(if selected { pal().on } else { pal().on_var }),
                            )
                            .fill(if selected { pal().high } else { Color32::TRANSPARENT })
                            .stroke(if selected { Stroke::new(1.0, pal().accent) } else { Stroke::NONE })
                            .corner_radius(CornerRadius::same(6))
                            .min_size(Vec2::new(ui.available_width(), 34.0));
                            if ui.add(b).clicked() {
                                clicked_action = Some(item.action.clone());
                            }
                        }
                    });
                ui.separator();
                ui.label(small(
                    "Up/Down to choose · Enter to run · Esc to close · Ctrl+Shift+P toggles",
                    pal().outline,
                ));
            });
        if let Some(a) = clicked_action {
            self.show_palette = false;
            self.palette_focus = false;
            self.apply_palette_action(ctx, a);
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
                .corner_radius(CornerRadius::same(6))
                .inner_margin(Margin::symmetric(8, 3))
                .show(ui, |ui| {
                    ui.horizontal(|ui| {
                        let (r, _) = ui.allocate_exact_size(Vec2::splat(13.0), Sense::hover());
                        icons::paint_icon(ui.painter(), r, Icon::Search, pal().on_var);
                        let w = (ui.available_width() - 185.0).max(80.0);
                        let resp = ui.add(
                            egui::TextEdit::singleline(&mut self.search_query)
                                .frame(Frame::NONE)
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

    fn connect_wizard(&mut self, ctx: &egui::Context, status: &str) {
        if !self.show_connect {
            return;
        }
        let mut open = true;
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
        egui::Window::new("Connect an AI agent")
            .open(&mut open)
            .collapsible(false)
            .resizable(false)
            .anchor(egui::Align2::CENTER_CENTER, [0.0, 0.0])
            .min_width(560.0)
            .max_width(560.0)
            .frame(
                Frame::new()
                    .fill(pal().cont)
                    .stroke(Stroke::new(1.0, pal().outline_var))
                    .corner_radius(CornerRadius::same(12))
                    .inner_margin(Margin::same(16)),
            )
            .show(ctx, |ui| {
                ui.set_width(ui.available_width());
                let screen_h = ctx.input(|i| i.viewport().inner_rect.map(|r| r.height()).unwrap_or(720.0));
                let list_h = (screen_h - 360.0).clamp(80.0, 300.0);
                ui.label(small(
                    "Connect an external AI agent (Claude Code, Codex, OpenCode or any MCP client). The agent can then see and control the sessions you share.",
                    pal().on_var,
                ));
                ui.add_space(6.0);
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
                egui::ScrollArea::vertical()
                    .max_height(list_h)
                    .min_scrolled_height(list_h)
                    .auto_shrink([false, false])
                    .show(ui, |ui| {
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
}

impl eframe::App for App {
    fn ui(&mut self, ui: &mut egui::Ui, _frame: &mut eframe::Frame) {
        let ctx = ui.ctx().clone();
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
        if ctx.input(|i| i.viewport().close_requested())
            && self._tray.is_some()
            && self.hub.settings.lock().unwrap_or_else(|e| e.into_inner()).close_to_tray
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
        let status = self.hub.mcp_status.lock().unwrap_or_else(|e| e.into_inner()).clone();
        let listening = status.starts_with("http");
        let port = status.rsplit(':').next().and_then(|x| x.strip_suffix("/mcp")).unwrap_or("?").to_string();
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
        let paused = self.hub.paused.load(Ordering::SeqCst);
        let require_approval = self.hub.require_approval.load(Ordering::SeqCst);

        // --- command palette shortcut + modal keyboard handling (before terminal input) ---
        let palette_shortcut = ctx.input_mut(|i| i.consume_key(palette_shortcut_mods(), Key::P));
        let palette_was_open = self.show_palette;
        if palette_shortcut {
            if self.show_palette {
                self.show_palette = false;
                self.palette_focus = false;
            } else {
                self.open_palette();
            }
            // Never let the shortcut leak as typed text into the terminal or the query box.
            ctx.input_mut(|i| {
                i.events
                    .retain(|e| !matches!(e, egui::Event::Text(t) if t.eq_ignore_ascii_case("p")))
            });
        }
        let palette_modal = palette_shortcut || palette_was_open;
        let mut palette_key_action: Option<PaletteAction> = None;
        if self.show_palette {
            let hosts = self.hub.settings.lock().unwrap_or_else(|e| e.into_inner()).hosts.clone();
            let items = build_palette_items(&sessions, &hosts, paused, self.selected);
            let filtered = filter_palette(&items, &self.palette_query);
            if self.palette_sel >= filtered.len() {
                self.palette_sel = filtered.len().saturating_sub(1);
            }
            if !filtered.is_empty() {
                if ctx.input_mut(|i| i.consume_key(egui::Modifiers::NONE, Key::ArrowDown)) {
                    self.palette_sel = (self.palette_sel + 1) % filtered.len();
                }
                if ctx.input_mut(|i| i.consume_key(egui::Modifiers::NONE, Key::ArrowUp)) {
                    self.palette_sel = (self.palette_sel + filtered.len() - 1) % filtered.len();
                }
                if ctx.input_mut(|i| i.consume_key(egui::Modifiers::NONE, Key::Enter)) {
                    palette_key_action = Some(filtered[self.palette_sel].action.clone());
                }
            }
            if ctx.input_mut(|i| i.consume_key(egui::Modifiers::NONE, Key::Escape)) {
                self.show_palette = false;
                self.palette_focus = false;
            }
        }
        if let Some(a) = palette_key_action {
            self.show_palette = false;
            self.palette_focus = false;
            self.apply_palette_action(&ctx, a);
        }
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
        let allow_approval_keys = !palette_modal
            && !self.show_palette
            && !self.show_connect
            && !self.show_settings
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
            self.connect_wizard(&ctx, &status);
            return;
        }

        // --- top bar, footer, sidebars ---
        self.top_bar(ui);
        self.footer(ui, self.current().as_ref(), paused, require_approval);
        self.show_hosts_sidebar(ui);
        let visible: Vec<u32> = [self.selected, self.other].into_iter().flatten().collect();
        let inline_ids = crate::approval_routing::inline_ids(
            &pending_all.iter().map(|p| (p.0, p.1)).collect::<Vec<_>>(),
            &visible,
        );
        let panel_data = RightPanelData {
            listening,
            port: &port,
            pending_all: &pending_all,
            paused,
            activity: &activity,
            allow_approval_keys,
            inline_ids: &inline_ids,
        };
        self.show_right_panel(ui, &ctx, &panel_data);

        // --- session tabs + active-session toolbar (main column) ---
        egui::Panel::top("tabs")
            .frame(Frame::new().fill(pal().low).inner_margin(Margin::symmetric(10, 5)))
            .show(ui, |ui| {
                let mut close = None;
                let mut pick = None;
                let mut commit_rename: Option<(u32, String)> = None;
                let mut new_local = false;
                egui::ScrollArea::horizontal()
                    .id_salt("tabs_scroll")
                    .scroll_bar_visibility(egui::scroll_area::ScrollBarVisibility::AlwaysHidden)
                    .auto_shrink([false, true])
                    .show(ui, |ui| {
                        ui.horizontal(|ui| {
                            for s in &sessions {
                                let alive = s.alive.load(Ordering::SeqCst);
                                let selected = self.selected == Some(s.id);
                                let in_other = self.other == Some(s.id);
                                let mode = s.mode();
                                let pending_here = pending_all.iter().filter(|(_, sess, _, _, _)| *sess == Some(s.id)).count();
                                let run = s.running();
                                let dot_col = if let Some(r) = &run {
                                    agent_color(&r.agent)
                                } else if alive {
                                    pal().success
                                } else {
                                    pal().outline
                                };
                                let (fill, stroke, text_col) = if selected {
                                    (pal().high, pal().outline_var, pal().on)
                                } else if in_other {
                                    (pal().low, pal().outline_var, pal().on)
                                } else {
                                    (Color32::TRANSPARENT, Color32::TRANSPARENT, pal().on_var)
                                };
                                Frame::new()
                                    .fill(fill)
                                    .stroke(Stroke::new(1.0, stroke))
                                    .corner_radius(CornerRadius::same(6))
                                    .inner_margin(Margin::symmetric(7, 3))
                                    .show(ui, |ui| {
                                        ui.horizontal(|ui| {
                                            dot(ui, dot_col);
                                            let renaming_this = self.renaming.as_ref().is_some_and(|(id, _)| *id == s.id);
                                            if renaming_this {
                                                let buf = &mut self.renaming.as_mut().unwrap().1;
                                                let r = ui.add(
                                                    egui::TextEdit::singleline(buf)
                                                        .font(egui::TextStyle::Monospace)
                                                        .desired_width(120.0),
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
                                                        egui::Label::new(
                                                            mono(format!("{} {}", s.id, shorten(&s.name(), 18))).color(text_col),
                                                        )
                                                        .sense(Sense::click()),
                                                    )
                                                    .on_hover_text(format!("{}\nDouble-click to rename", s.name()));
                                                if lbl.double_clicked() {
                                                    self.renaming = Some((s.id, s.name()));
                                                } else if lbl.clicked() {
                                                    pick = Some(s.id);
                                                }
                                            }
                                            let mode_col = if mode == SessionMode::Private { pal().outline } else { pal().primary };
                                            Frame::new()
                                                .fill(pal().lowest)
                                                .corner_radius(CornerRadius::same(4))
                                                .inner_margin(Margin::symmetric(4, 1))
                                                .show(ui, |ui| {
                                                    ui.label(small(mode.label(), mode_col)).on_hover_text(mode_description(mode));
                                                });
                                            if pending_here > 0 {
                                                pill(ui, pal().error, &format!("{pending_here}!"), pal().error)
                                                    .on_hover_text(format!("{pending_here} approval(s) waiting for this session"));
                                            }
                                            if icons::icon_button(ui, Icon::Close, 11, "Close session", false).clicked() {
                                                close = Some(s.id);
                                            }
                                        });
                                    });
                            }
                            if icons::icon_button(ui, Icon::Plus, 15, "New local shell", false).clicked() {
                                new_local = true;
                            }
                        });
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

        // --- terminal or empty state ---
        let cur = self.current();
        egui::CentralPanel::default()
            .frame(Frame::new().fill(pal().lowest).inner_margin(Margin::same(8)))
            .show(ui, |ui| {
                let Some(s) = cur else {
                    let mut quick_connect: Option<String> = None;
                    let mut start_local = false;
                    let mut open_agent = false;
                    let mut open_recent: Option<String> = None;
                    let screen_w = ctx.input(|i| i.viewport().inner_rect.map(|r| r.width()).unwrap_or(900.0));
                    let avail_w = ui.available_width();
                    let card_w = (avail_w - 24.0).clamp(180.0, 440.0).min((avail_w - 8.0).max(120.0));
                    ui.vertical_centered(|ui| {
                        ui.add_space(6.0);
                        let (ir, _) = ui.allocate_exact_size(Vec2::splat(42.0), Sense::hover());
                        icons::paint_icon(ui.painter(), ir, Icon::Terminal, pal().primary);
                        ui.label(RichText::new("No session open").strong().size(18.0));
                        ui.label(small("Connect to a host, start a local shell, or hand an AI agent your shared sessions.", pal().on_var));
                        ui.add_space(6.0);
                        ui.allocate_ui_with_layout(
                            Vec2::new(card_w, 0.0),
                            Layout::top_down(Align::LEFT),
                            |ui| {
                                card(ui, pal().outline_var, |ui| {
                                    ui.label(RichText::new("Quick connect").strong().size(13.0));
                                    let mut enter = false;
                                    Frame::new()
                                        .fill(pal().lowest)
                                        .stroke(Stroke::new(1.0, pal().outline_var))
                                        .corner_radius(CornerRadius::same(8))
                                        .inner_margin(Margin::symmetric(10, 6))
                                        .show(ui, |ui| {
                                            ui.horizontal(|ui| {
                                                ui.label(mono("ssh").color(pal().primary));
                                                let w = ui.available_width();
                                                let r = ui.add(
                                                    egui::TextEdit::singleline(&mut self.empty_ssh_input)
                                                        .frame(Frame::NONE)
                                                        .font(egui::TextStyle::Monospace)
                                                        .hint_text("user@host (extra ssh args allowed)")
                                                        .desired_width(w),
                                                );
                                                enter = r.lost_focus() && ui.input(|i| i.key_pressed(Key::Enter));
                                            });
                                        });
                                    ui.horizontal_wrapped(|ui| {
                                        if primary_btn(ui, "Connect", false).clicked() {
                                            quick_connect = Some(self.empty_ssh_input.trim().to_string());
                                        }
                                        if secondary_btn(ui, "Local shell", false).clicked() {
                                            start_local = true;
                                        }
                                        if icons::icon_text_button(ui, Icon::Plug, "Connect an agent", false, false).clicked() {
                                            open_agent = true;
                                        }
                                    });
                                    if enter && !self.empty_ssh_input.trim().is_empty() {
                                        quick_connect = Some(self.empty_ssh_input.trim().to_string());
                                    }
                                });
                            },
                        );
                        ui.add_space(4.0);
                        let recent = self.hub.settings.lock().unwrap_or_else(|e| e.into_inner()).recent_hosts.clone();
                        if !recent.is_empty() {
                            ui.allocate_ui_with_layout(
                                Vec2::new(card_w, 0.0),
                                Layout::top_down(Align::LEFT),
                                |ui| {
                                    ui.label(small("Recent hosts", pal().on_var));
                                    ui.horizontal_wrapped(|ui| {
                                        for h in recent.iter().take(5) {
                                            if secondary_btn(ui, &shorten(h, 24), false)
                                                .on_hover_text(format!("ssh {h}"))
                                                .clicked()
                                            {
                                                open_recent = Some(h.clone());
                                            }
                                        }
                                    });
                                },
                            );
                        }
                        ui.add_space(4.0);
                        ui.label(small(
                            format!("Press Ctrl+Shift+P for commands · window {:.0}px wide", screen_w),
                            pal().outline,
                        ));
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
                        self.show_connect = true;
                        self.confirm_regen = false;
                        self.conn_test_started = None;
                    }
                    return;
                };
                let other = self.other.and_then(|o| self.hub.get(o));
                let block_input = palette_modal
                    || self.show_palette
                    || self.show_connect
                    || self.show_settings
                    || search_modal
                    || self.paste_confirm.is_some();
                match other {
                    None => {
                        self.terminal(ui, &ctx, &s, true, block_input);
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
                        let click_a = self.terminal(&mut ua, &ctx, &first, !self.active_second, block_input);
                        let mut ub = ui.new_child(egui::UiBuilder::new().max_rect(rb));
                        let click_b = self.terminal(&mut ub, &ctx, &second, self.active_second, block_input);
                        let active_rect = if self.active_second { rb } else { ra };
                        ui.painter().rect_stroke(
                            active_rect.expand(3.0),
                            4.0,
                            Stroke::new(1.0, pal().accent.linear_multiply(0.6)),
                            egui::StrokeKind::Outside,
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

        // --- windows: connect wizard, replay, host dialogs, palette ---
        self.connect_wizard(&ctx, &status);
        self.replay_window(&ctx);
        self.host_dialogs(&ctx);
        self.palette_window(&ctx, &sessions, paused);
        self.paste_confirm_window(&ctx);

        let need_tick = self.show_connect
            || self.show_palette
            || !self.hub.clients.lock().unwrap_or_else(|e| e.into_inner()).is_empty()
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
        .corner_radius(CornerRadius::same(12))
        .inner_margin(Margin::same(16))
}

impl App {
    /// Full-window settings page with a category sidebar and a content pane.
    fn settings_page(&mut self, ui: &mut egui::Ui, ctx: &egui::Context) {
        if !self.show_settings {
            return;
        }
        if !self.show_connect
            && !ctx.egui_wants_keyboard_input()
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
            .frame(Frame::new().fill(pal().low).inner_margin(Margin::symmetric(16, 10)))
            .show(ui, |ui| {
                ui.horizontal(|ui| {
                    ui.add(egui::Image::new(&self.logo).fit_to_exact_size(Vec2::splat(22.0)));
                    ui.label(RichText::new("termshare").strong().size(15.0));
                    ui.label(small("/", pal().outline));
                    ui.label(RichText::new(section.label()).strong().size(15.0));
                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                        if secondary_btn(ui, "Back to terminal", false).on_hover_text("Esc").clicked() {
                            self.show_settings = false;
                        }
                        ui.label(small("Changes save automatically", pal().outline));
                    });
                });
            });

        // ---- category sidebar ----
        egui::Panel::left("settings_nav")
            .exact_size(216.0)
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
                            ui.label(RichText::new(section.label()).strong().size(20.0));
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
                                        settings_row(ui, "Notifications", "Show a Windows notification when an approval is waiting and the window is not focused.", |ui| {
                                            switch(ui, &mut st.notifications);
                                        });
                                    });
                                    settings_group(ui, "Sessions", "Each open session keeps its own AI mode in its toolbar and in the Agents panel.", |ui| {
                                        ui.label(small("Private: agents cannot see the session. Read-only: agents may look and run read-only commands. Type-only: agents type commands and you press Enter. Auto: agents may run commands, with approvals as set above.", pal().on_var));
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
                                            ui.label(RichText::new("No recordings yet").strong().size(13.5));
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
                                SettingsSection::About => {
                                    let status = self.hub.mcp_status.lock().unwrap_or_else(|e| e.into_inner()).clone();
                                    let port = std::fs::read_to_string(crate::settings::port_file()).unwrap_or_else(|_| "unknown".into());
                                    settings_group(ui, "About", "", |ui| {
                                        ui.label(RichText::new(format!("termshare {}", env!("CARGO_PKG_VERSION"))).strong().size(14.0));
                                        ui.label(small("A shared terminal for you and AI agents.", pal().on_var));
                                        ui.add_space(4.0);
                                        info_row(ui, "Platform", &format!("{} {}", std::env::consts::OS, std::env::consts::ARCH));
                                        info_row(ui, "MCP server", &status);
                                        info_row(ui, "MCP port", port.trim());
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
                                            ("Ctrl+Shift+P", "Open the command palette"),
                                            ("Ctrl+Shift+F", "Search the terminal scrollback"),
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

    fn settings_appearance(&mut self, ui: &mut egui::Ui, st: &mut crate::settings::Settings, ui_theme_pick: &mut Option<bool>) {
        let dark = pal().dark;
        settings_group(
            ui,
            "Interface colour",
            "Choose the colour of panels, buttons and text.",
            |ui| {
                ui.horizontal(|ui| {
                    if choice_chip(ui, "Light", !dark) && dark {
                        *ui_theme_pick = Some(false);
                    }
                    if choice_chip(ui, "Dark", dark) && !dark {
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
                settings_row(ui, "Font", "", |ui| {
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
                settings_row(ui, "Font size", "", |ui| {
                    ui.add(egui::Slider::new(&mut st.font_size, 10.0..=26.0).step_by(1.0));
                });
                ui.add_space(6.0);
                Frame::new()
                    .fill(pal().lowest)
                    .stroke(Stroke::new(1.0, pal().outline_var))
                    .corner_radius(CornerRadius::same(6))
                    .inner_margin(Margin::symmetric(10, 8))
                    .show(ui, |ui| {
                        ui.set_width(ui.available_width());
                        ui.add(
                            egui::Label::new(
                                RichText::new("user@host:~$ echo \"Hello, termshare\"")
                                    .font(FontId::monospace(st.font_size))
                                    .color(pal().on),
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
            "You stay in control. Dangerous commands always ask, even when approvals are off.",
            |ui| {
                settings_row(
                    ui,
                    "Require my approval",
                    "Every AI command, input and connection waits for Allow or Deny.",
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
                    "Dangerous commands (rm -rf, dd, shutdown…) always ask. Closing a session also always asks.",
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
            "Each session has its own AI mode in its toolbar and in the Agents panel.",
            |ui| {
                for (mode, desc) in [
                    (SessionMode::Private, "Agents cannot see the session."),
                    (SessionMode::ReadOnly, "Agents can look and run read-only commands."),
                    (SessionMode::TypeOnly, "Agents type commands; you press Enter."),
                    (SessionMode::Auto, "Agents may run commands; approvals still apply."),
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
        settings_group(
            ui,
            "Server",
            "Agents connect on the loopback address only. The token is required for every call.",
            |ui| {
                ui.horizontal(|ui| {
                    if listening {
                        pill(ui, pal().success, "Listening", pal().success);
                    } else {
                        pill(ui, pal().error, "Not listening", pal().error);
                    }
                    ui.label(mono(status.clone()));
                });
                ui.add_space(6.0);
                snippet(ui, "settings_url", "Endpoint", &status, &status, &mut self.copied);
                ui.add_space(4.0);
                snippet(
                    ui,
                    "settings_tok",
                    "Authorization header",
                    &format!("Authorization: Bearer {}…", &token[..token.len().min(6)]),
                    &format!("Authorization: Bearer {token}"),
                    &mut self.copied,
                );
                ui.add_space(8.0);
                ui.horizontal_wrapped(|ui| {
                    if primary_btn(ui, "Connect an agent…", false).clicked() {
                        self.show_connect = true;
                        self.confirm_regen = false;
                        self.conn_test_started = None;
                    }
                    if secondary_btn(ui, "Copy endpoint", false).clicked() {
                        ui.ctx().copy_text(status.clone());
                        self.toast("Endpoint copied");
                    }
                });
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
        let cols = (((avail.x - GUTTER_W) / cw).floor() as u16).max(2);
        let rows = ((avail.y / ch).floor() as u16).max(2);
        s.resize(cols, rows);

        // `full` is the whole pane; `rect` is the text area to the right of the label column.
        let (full, resp) = ui.allocate_exact_size(avail, Sense::click_and_drag());
        let rect = Rect::from_min_max(Pos2::new(full.min.x + GUTTER_W, full.min.y), full.max);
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
        // gutter column: a bar per command in its owner's colour, and "You" / "AI"
        // on the row where it starts.
        let shared = s.shared.load(Ordering::SeqCst);
        {
            use crate::gutter::Who;
            let runs = crate::gutter::runs(&s.marks.lock().unwrap_or_else(|e| e.into_inner()), &s.human_rows.lock().unwrap_or_else(|e| e.into_inner()), base_abs, srows);
            let gp = ui.painter();
            let label_font = FontId::proportional(12.0);
            let bar_x = rect.min.x - 10.0;
            for run in &runs {
                let (col, label) = match &run.who {
                    Who::You => (YOU_COLOR, "You"),
                    Who::Agent(name) => (agent_color(name), "AI"),
                };
                let top = origin.y + run.first_row as f32 * ch;
                let height = (run.last_row - run.first_row + 1) as f32 * ch;
                gp.rect_filled(Rect::from_min_size(Pos2::new(bar_x, top), Vec2::new(3.0, height)), 1.0, col);
                if run.starts_here {
                    gp.text(Pos2::new(bar_x - 8.0, top + ch * 0.5), Align2::RIGHT_CENTER, label, label_font.clone(), col);
                }
            }
        }
        if shared {
            // Coloured border per agent: running agent, else typing agent, else the
            // agent that last touched this session.
            let typing = {
                let who = s.typing_agent.lock().unwrap_or_else(|e| e.into_inner()).clone();
                if s.ai_typing.load(Ordering::SeqCst) && !who.is_empty() { Some(who) } else { None }
            };
            let agent = s
                .running()
                .map(|r| r.agent)
                .or(typing)
                .or_else(|| s.marks.lock().unwrap_or_else(|e| e.into_inner()).last().map(|m| m.agent.clone()))
                .unwrap_or_else(|| "AI".to_string());
            painter.rect_stroke(
                full.expand(1.5),
                2.0,
                Stroke::new(1.5, agent_color(&agent)),
                egui::StrokeKind::Outside,
            );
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
            p.rect_filled(body, CornerRadius::same(6), pal().high);
            let bar = Rect::from_min_size(Pos2::new(body.left() + 2.0, body.top() + 8.0), Vec2::new(3.0, body.height() - 16.0));
            p.rect_filled(bar, CornerRadius::same(2), pal().primary);
        } else if resp.hovered() {
            p.rect_filled(body, CornerRadius::same(6), pal().high);
        }
        let icon_rect = Rect::from_center_size(Pos2::new(body.left() + 26.0, body.center().y), Vec2::splat(16.0));
        icons::paint_icon(p, icon_rect, icon, if selected { pal().primary } else { pal().on_var });
        p.text(
            Pos2::new(body.left() + 44.0, body.center().y),
            Align2::LEFT_CENTER,
            label,
            FontId::proportional(13.5),
            if selected { pal().on } else { pal().on_var },
        );
    }
    resp.clicked()
}

/// A titled settings group inside a rounded card.
fn settings_group(ui: &mut egui::Ui, title: &str, desc: &str, add: impl FnOnce(&mut egui::Ui)) {
    ui.add_space(16.0);
    if !title.is_empty() {
        ui.label(RichText::new(title).strong().size(14.0).color(pal().on));
    }
    if !desc.is_empty() {
        ui.label(small(desc, pal().on_var));
    }
    ui.add_space(4.0);
    card(ui, pal().outline_var, |ui| {
        ui.add_space(2.0);
        add(ui);
        ui.add_space(2.0);
    });
}

/// One row: label and description on the left, a control on the right.
fn settings_row(ui: &mut egui::Ui, title: &str, desc: &str, add: impl FnOnce(&mut egui::Ui)) {
    let min_h = if desc.is_empty() { 26.0 } else { 40.0 };
    ui.horizontal(|ui| {
        ui.set_min_height(min_h);
        ui.vertical(|ui| {
            ui.label(RichText::new(title).size(13.5).color(pal().on));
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

/// On/off switch. Returns the response; `.changed()` is true when clicked.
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
    let b = egui::Button::new(
        RichText::new(label)
            .color(if selected { pal().on_primary } else { pal().on })
            .strong(),
    )
    .fill(if selected { pal().primary } else { pal().high })
    .stroke(Stroke::new(1.0, if selected { pal().primary } else { pal().outline_var }))
    .corner_radius(CornerRadius::same(6));
    ui.add(b).on_hover_cursor(egui::CursorIcon::PointingHand).clicked()
}

/// Preview card for a terminal colour theme.
fn theme_card(ui: &mut egui::Ui, th: &TerminalTheme, selected: bool) -> egui::Response {
    let (rect, resp) = ui.allocate_exact_size(Vec2::new(168.0, 78.0), Sense::click());
    let resp = resp.on_hover_cursor(egui::CursorIcon::PointingHand);
    if ui.is_rect_visible(rect) {
        let p = ui.painter();
        p.rect_filled(rect, CornerRadius::same(8), th.bg);
        let stroke = if selected { Stroke::new(2.0, pal().primary) } else { Stroke::new(1.0, pal().outline_var) };
        p.rect_stroke(rect, CornerRadius::same(8), stroke, egui::StrokeKind::Inside);
        p.text(
            Pos2::new(rect.left() + 10.0, rect.top() + 9.0),
            Align2::LEFT_TOP,
            "user@host:~$ ls",
            FontId::monospace(11.5),
            th.fg,
        );
        for (i, col) in [th.palette[1], th.palette[2], th.palette[3], th.palette[4], th.palette[5], th.palette[6]]
            .iter()
            .enumerate()
        {
            p.circle_filled(Pos2::new(rect.left() + 14.0 + i as f32 * 14.0, rect.top() + 40.0), 4.5, *col);
        }
        p.text(
            Pos2::new(rect.left() + 10.0, rect.bottom() - 8.0),
            Align2::LEFT_BOTTOM,
            th.name,
            FontId::proportional(11.5),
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
    fn palette_shortcut_is_ctrl_shift_p_not_a_plain_ctrl_letter() {
        let m = palette_shortcut_mods();
        assert!(m.ctrl && m.shift && !m.alt && !m.command && !m.mac_cmd);
    }

    #[test]
    fn palette_filters_commands_hosts_sessions_and_ssh_targets() {
        let hosts = vec![
            SavedHost { name: "web".into(), args: "u@web".into(), group: "prod".into(), last_used: None },
            SavedHost { name: "nas".into(), args: "u@nas.lan".into(), group: "home".into(), last_used: None },
        ];
        let items = build_palette_items(&[], &hosts, false, None);
        let hit = filter_palette(&items, "pause");
        assert!(hit.iter().any(|i| i.action == PaletteAction::TogglePause));
        assert!(!hit.iter().any(|i| matches!(i.action, PaletteAction::OpenHost { .. })));
        let host = filter_palette(&items, "prod web");
        assert_eq!(host.len(), 1);
        assert_eq!(host[0].action, PaletteAction::OpenHost { idx: 0, args: "u@web".into() });
        let resume = filter_palette(&build_palette_items(&[], &hosts, true, None), "resume");
        assert!(resume.iter().any(|i| i.action == PaletteAction::TogglePause && i.title == "Resume AI access"));

        assert_eq!(palette_connect_target("ssh alice@box -p 2222").as_deref(), Some("alice@box -p 2222"));
        assert_eq!(palette_connect_target("alice@box").as_deref(), Some("alice@box"));
        assert_eq!(palette_connect_target("box.example.com").as_deref(), Some("box.example.com"));
        assert!(palette_connect_target("pause").is_none());
        assert!(palette_connect_target("/local/path").is_none());
        let ssh = filter_palette(&items, "ssh bob@example.com");
        assert_eq!(ssh[0].action, PaletteAction::ConnectArgs("bob@example.com".into()));
        assert_eq!(ssh[0].title, "Connect bob@example.com");
    }

    #[test]
    fn terminal_themes_include_current_one_and_fallback_for_unknown_id() {
        assert!(THEMES.len() >= 4);
        assert_eq!(THEMES[0].id, "material-dark");
        assert_eq!(theme_preset("material-dark").fg, DEF_FG);
        assert_eq!(theme_preset("material-dark").bg, DEF_BG);
        assert_eq!(theme_preset("material-dark").palette[1], Color32::from_rgb(205, 49, 49));
        assert_eq!(theme_preset("does-not-exist").id, "material-dark");
        let mut ids: Vec<&str> = THEMES.iter().map(|t| t.id).collect();
        ids.sort();
        ids.dedup();
        assert_eq!(ids.len(), THEMES.len());
        let t = theme_preset("dracula");
        assert_eq!(xterm_color(vt100::Color::Idx(4), t.fg, &t.palette), t.palette[4]);
        assert_eq!(xterm_color(vt100::Color::Default, t.fg, &t.palette), t.fg);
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
