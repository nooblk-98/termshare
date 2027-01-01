//! Design tokens: four app themes and four agent colours, from the redesign.
//!
//! Every screen reads colours through `t()`. The older `pal()` names are derived
//! from the same tokens, so both always agree.

use eframe::egui::Color32;

pub const fn hex(v: u32) -> Color32 {
    Color32::from_rgb((v >> 16) as u8, (v >> 8) as u8, v as u8)
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Tokens {
    pub dark: bool,
    /// Window background, input fields.
    pub bg: Color32,
    /// Sidebars, cards, dialogs.
    pub side: Color32,
    /// Terminal and code blocks.
    pub term: Color32,
    /// Hover and selection.
    pub raise: Color32,
    pub line: Color32,
    pub fg: Color32,
    /// Secondary text and icons.
    pub mute: Color32,
    /// Command output.
    pub out: Color32,
    pub ok: Color32,
    pub ask: Color32,
    pub on_ask: Color32,
    pub no: Color32,
    /// Main button.
    pub solid: Color32,
    pub on_solid: Color32,
    /// Everything an agent does.
    pub agent: Color32,
    pub on_agent: Color32,
}

pub struct AppTheme {
    pub id: &'static str,
    pub name: &'static str,
    tokens: Tokens,
}

const AGENT: Color32 = hex(0x8FA8FF);
const ON_AGENT: Color32 = hex(0x10162B);

pub static APP_THEMES: [AppTheme; 4] = [
    AppTheme {
        id: "graphite",
        name: "Graphite",
        tokens: Tokens {
            dark: true,
            bg: hex(0x171A20),
            side: hex(0x1C2027),
            term: hex(0x0F1217),
            raise: hex(0x272C36),
            line: hex(0x2E343F),
            fg: hex(0xE8EBF1),
            mute: hex(0x9BA4B4),
            out: hex(0xC3CAD6),
            ok: hex(0x6FD3A0),
            ask: hex(0xF2C14E),
            on_ask: hex(0x1B1606),
            no: hex(0xFF8A80),
            solid: hex(0xE8EBF1),
            on_solid: hex(0x14171D),
            agent: AGENT,
            on_agent: ON_AGENT,
        },
    },
    AppTheme {
        id: "paper",
        name: "Paper",
        tokens: Tokens {
            dark: false,
            bg: hex(0xEEF1F5),
            side: hex(0xF7F8FA),
            term: hex(0xFFFFFF),
            raise: hex(0xDFE4EB),
            line: hex(0xCFD6E0),
            fg: hex(0x171B22),
            mute: hex(0x566072),
            out: hex(0x3A4352),
            ok: hex(0x176B41),
            ask: hex(0x855600),
            on_ask: hex(0xFFFFFF),
            no: hex(0xB3261E),
            solid: hex(0x171B22),
            on_solid: hex(0xFFFFFF),
            agent: hex(0x3A51C4),
            on_agent: hex(0xFFFFFF),
        },
    },
    AppTheme {
        id: "spruce",
        name: "Spruce",
        tokens: Tokens {
            dark: true,
            bg: hex(0x10211F),
            side: hex(0x152927),
            term: hex(0x0A1716),
            raise: hex(0x21403C),
            line: hex(0x294A46),
            fg: hex(0xE3EFEC),
            mute: hex(0x96B0AB),
            out: hex(0xBED0CC),
            ok: hex(0x7FD9A8),
            ask: hex(0xF2C14E),
            on_ask: hex(0x1B1606),
            no: hex(0xFF9388),
            solid: hex(0xE3EFEC),
            on_solid: hex(0x0A1716),
            agent: AGENT,
            on_agent: ON_AGENT,
        },
    },
    AppTheme {
        id: "high-contrast",
        name: "High contrast",
        tokens: Tokens {
            dark: true,
            bg: hex(0x000000),
            side: hex(0x000000),
            term: hex(0x000000),
            raise: hex(0x333333),
            line: hex(0x8C8C8C),
            fg: hex(0xFFFFFF),
            mute: hex(0xD0D0D0),
            out: hex(0xFFFFFF),
            ok: hex(0x5CFF9D),
            ask: hex(0xFFE14D),
            on_ask: hex(0x000000),
            no: hex(0xFF8080),
            solid: hex(0xFFFFFF),
            on_solid: hex(0x000000),
            agent: AGENT,
            on_agent: ON_AGENT,
        },
    },
];

pub struct AgentColor {
    pub id: &'static str,
    pub name: &'static str,
    on_dark: Color32,
    on_light: Color32,
}

pub static AGENT_COLORS: [AgentColor; 4] = [
    AgentColor { id: "periwinkle", name: "Periwinkle", on_dark: hex(0x8FA8FF), on_light: hex(0x3A51C4) },
    AgentColor { id: "coral", name: "Coral", on_dark: hex(0xFF9E7A), on_light: hex(0xB0431C) },
    AgentColor { id: "sky", name: "Sky", on_dark: hex(0x6CC7F2), on_light: hex(0x0F6690) },
    AgentColor { id: "rose", name: "Rose", on_dark: hex(0xF29AC0), on_light: hex(0xA82F68) },
];

/// Tokens for a theme id and agent colour id. Unknown ids use the first of each.
pub fn tokens(theme: &str, agent: &str) -> Tokens {
    let mut t = APP_THEMES.iter().find(|x| x.id == theme).unwrap_or(&APP_THEMES[0]).tokens;
    let a = AGENT_COLORS.iter().find(|x| x.id == agent).unwrap_or(&AGENT_COLORS[0]);
    t.agent = if t.dark { a.on_dark } else { a.on_light };
    t
}

thread_local! {
    static CURRENT: std::cell::Cell<Tokens> = const { std::cell::Cell::new(APP_THEMES[0].tokens) };
}

/// The colours in use on this thread.
pub fn t() -> Tokens {
    CURRENT.with(|c| c.get())
}

pub fn set(tokens: Tokens) {
    CURRENT.with(|c| c.set(tokens));
}

/// Colour of a top-level folder's tab group. `None` is a neutral grey.
pub fn group_color(index: Option<u8>) -> Color32 {
    const DARK: [u32; 8] = [0xE58FB0, 0x7CC4D8, 0xB7A2F2, 0xE8B36B, 0x8FCB8B, 0xE8957A, 0x8FB2F0, 0xC9C177];
    const LIGHT: [u32; 8] = [0xA83E68, 0x1F7187, 0x6B4FC0, 0x8A5A10, 0x2F7A3B, 0xA5492B, 0x2F5FB3, 0x6E6620];
    match index {
        Some(i) => hex(if t().dark { DARK } else { LIGHT }[i as usize % 8]),
        None if t().dark => hex(0xAEB6C4),
        None => hex(0x6A7485),
    }
}

/// Blend from `a` to `b`; `k` runs from 0 to 1.
pub fn mix(a: Color32, b: Color32, k: f32) -> Color32 {
    let f = |x: u8, y: u8| (x as f32 + (y as f32 - x as f32) * k.clamp(0.0, 1.0)).round() as u8;
    Color32::from_rgb(f(a.r(), b.r()), f(a.g(), b.g()), f(a.b(), b.b()))
}

/// WCAG contrast ratio between two opaque colours.
#[cfg(test)]
pub fn contrast(a: Color32, b: Color32) -> f32 {
    let lum = |c: Color32| {
        let f = |v: u8| {
            let v = v as f32 / 255.0;
            if v <= 0.04045 { v / 12.92 } else { ((v + 0.055) / 1.055).powf(2.4) }
        };
        0.2126 * f(c.r()) + 0.7152 * f(c.g()) + 0.0722 * f(c.b())
    };
    let (x, y) = (lum(a), lum(b));
    (x.max(y) + 0.05) / (x.min(y) + 0.05)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn text_is_readable_in_every_theme() {
        for theme in &APP_THEMES {
            for agent in &AGENT_COLORS {
                let t = tokens(theme.id, agent.id);
                for (what, fg, bg) in [
                    ("text", t.fg, t.bg),
                    ("muted", t.mute, t.bg),
                    ("muted on sidebar", t.mute, t.side),
                    ("output", t.out, t.term),
                    ("allowed", t.ok, t.side),
                    ("prompt", t.ask, t.side),
                    ("refused", t.no, t.side),
                    ("button", t.on_solid, t.solid),
                    ("ask badge", t.on_ask, t.ask),
                    ("agent", t.agent, t.term),
                    ("agent badge", t.on_agent, t.agent),
                ] {
                    let r = contrast(fg, bg);
                    assert!(r >= 4.5, "{} {} {what}: {r:.2}", theme.name, agent.name);
                }
            }
        }
    }

    #[test]
    fn unknown_ids_fall_back() {
        assert_eq!(tokens("nope", "nope"), tokens("graphite", "periwinkle"));
        assert_ne!(tokens("paper", "coral").agent, tokens("graphite", "coral").agent);
    }
}
