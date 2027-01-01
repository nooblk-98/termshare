//! Keyboard shortcuts the user can change. Settings store only the changed ones,
//! as text such as "Ctrl+Shift+T"; an empty text means "not set".

use eframe::egui::{self, Key, Modifiers};
use std::collections::BTreeMap;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Action {
    NewShell,
    NextSession,
    PrevSession,
    CloseSession,
    Split,
    Find,
    Copy,
    Paste,
    ToggleHosts,
    TogglePanel,
    Palette,
    SwitchView,
    Allow,
    Deny,
    Share,
    PauseAll,
}

pub struct Info {
    pub action: Action,
    /// Stable id used in settings.
    pub id: &'static str,
    pub group: &'static str,
    pub name: &'static str,
    pub default: &'static str,
}

const fn info(action: Action, id: &'static str, group: &'static str, name: &'static str, default: &'static str) -> Info {
    Info { action, id, group, name, default }
}

pub static ACTIONS: [Info; 16] = [
    info(Action::NewShell, "shell", "Sessions", "Open a local shell", "Ctrl+Shift+T"),
    info(Action::NextSession, "next", "Sessions", "Next session", "Ctrl+Tab"),
    info(Action::PrevSession, "prev", "Sessions", "Previous session", "Ctrl+Shift+Tab"),
    info(Action::CloseSession, "close", "Sessions", "Close session", "Ctrl+Shift+W"),
    info(Action::Split, "split", "Sessions", "Split view", "Ctrl+Shift+D"),
    info(Action::Find, "find", "Sessions", "Search the terminal", "Ctrl+Shift+F"),
    info(Action::Copy, "copy", "Sessions", "Copy selected text", "Ctrl+Shift+C"),
    info(Action::Paste, "paste", "Sessions", "Paste", "Ctrl+V"),
    info(Action::ToggleHosts, "hosts", "Window", "Show or hide hosts sidebar", "Ctrl+Shift+B"),
    info(Action::TogglePanel, "panel", "Window", "Show or hide agent panel", "Ctrl+Shift+E"),
    info(Action::Palette, "palette", "Window", "Find a host or command", "Ctrl+Shift+P"),
    info(Action::SwitchView, "view", "Agents", "Switch between Terminal and Agent view", "Ctrl+Shift+A"),
    info(Action::Allow, "allow", "Agents", "Allow once", "Ctrl+Shift+Y"),
    info(Action::Deny, "deny", "Agents", "Deny", "Ctrl+Shift+X"),
    info(Action::Share, "share", "Agents", "Share this session", "Ctrl+Shift+S"),
    info(Action::PauseAll, "pause", "Agents", "Pause all agents", "Ctrl+Shift+Space"),
];

pub fn info_of(action: Action) -> &'static Info {
    ACTIONS.iter().find(|i| i.action == action).unwrap_or(&ACTIONS[0])
}

/// Only the shortcuts the user changed: action id -> combo text.
pub type Changed = BTreeMap<String, String>;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Combo {
    pub ctrl: bool,
    pub alt: bool,
    pub shift: bool,
    pub key: Key,
}

impl Combo {
    pub fn new(m: Modifiers, key: Key) -> Combo {
        Combo { ctrl: m.ctrl || m.command, alt: m.alt, shift: m.shift, key }
    }

    pub fn parse(text: &str) -> Option<Combo> {
        let mut c = Combo { ctrl: false, alt: false, shift: false, key: Key::Space };
        let mut key = None;
        for part in text.split('+').map(str::trim).filter(|p| !p.is_empty()) {
            match part.to_ascii_lowercase().as_str() {
                "ctrl" => c.ctrl = true,
                "alt" => c.alt = true,
                "shift" => c.shift = true,
                _ => key = Key::from_name(part),
            }
        }
        c.key = key?;
        Some(c)
    }

    pub fn text(self) -> String {
        let mut parts = vec![];
        for (on, name) in [(self.ctrl, "Ctrl"), (self.alt, "Alt"), (self.shift, "Shift")] {
            if on {
                parts.push(name);
            }
        }
        parts.push(self.key.name());
        parts.join("+")
    }

    /// A shortcut must not swallow ordinary typing: it needs Ctrl or Alt, or is a function key.
    pub fn is_usable(self) -> bool {
        self.ctrl || self.alt || matches!(self.key.name().strip_prefix('F'), Some(n) if n.parse::<u8>().is_ok())
    }

    /// True for combos such as Ctrl+R that programs in the shell also use.
    pub fn steals_from_shell(self) -> bool {
        self.ctrl && !self.shift && !self.alt && self.key.name().len() == 1
    }
}

/// The combo text in force for an action ("" = not set).
pub fn combo_text(changed: &Changed, action: Action) -> String {
    let i = info_of(action);
    changed.get(i.id).cloned().unwrap_or_else(|| i.default.to_string())
}

pub fn combo(changed: &Changed, action: Action) -> Option<Combo> {
    Combo::parse(&combo_text(changed, action))
}

/// Another action that already uses this combo.
pub fn clash(changed: &Changed, action: Action, c: Combo) -> Option<Action> {
    ACTIONS.iter().map(|i| i.action).find(|a| *a != action && combo(changed, *a) == Some(c))
}

/// Save a new combo. Storing the default removes the entry.
pub fn assign(changed: &mut Changed, action: Action, c: Option<Combo>) {
    let i = info_of(action);
    let text = c.map(Combo::text).unwrap_or_default();
    if text == i.default {
        changed.remove(i.id);
    } else {
        changed.insert(i.id.to_string(), text);
    }
}

/// True once when the shortcut was pressed. Takes the key press out of the input
/// queue, along with the text it would type, so nothing leaks into the terminal.
pub fn pressed(ctx: &egui::Context, changed: &Changed, action: Action) -> bool {
    let Some(c) = combo(changed, action) else { return false };
    ctx.input_mut(|i| {
        let mut hit = false;
        i.events.retain(|e| match e {
            egui::Event::Key { key, pressed: true, modifiers, .. } if Combo::new(*modifiers, *key) == c => {
                hit = true;
                false
            }
            _ => true,
        });
        if hit {
            let typed = c.key.name();
            i.events.retain(|e| !matches!(e, egui::Event::Text(t) if t.eq_ignore_ascii_case(typed) || t == " " || t == "\t"));
        }
        hit
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_default_parses_and_is_unique() {
        let none = Changed::new();
        for i in &ACTIONS {
            let c = Combo::parse(i.default).unwrap_or_else(|| panic!("{}", i.default));
            assert_eq!(c.text(), i.default);
            assert!(c.is_usable());
            assert_eq!(clash(&none, i.action, c), None, "{}", i.name);
        }
    }

    #[test]
    fn changes_clashes_and_resets() {
        let mut ch = Changed::new();
        let b = Combo::parse("Ctrl+Shift+B").unwrap();
        assert_eq!(clash(&ch, Action::Split, b), Some(Action::ToggleHosts));
        assign(&mut ch, Action::ToggleHosts, None);
        assign(&mut ch, Action::Split, Some(b));
        assert_eq!(combo(&ch, Action::ToggleHosts), None);
        assert_eq!(combo(&ch, Action::Split), Some(b));
        assign(&mut ch, Action::Split, Combo::parse("Ctrl+Shift+D"));
        assert!(!ch.contains_key("split"), "the default is not stored");
    }

    #[test]
    fn plain_keys_are_refused_and_shell_keys_are_flagged() {
        assert!(!Combo::parse("A").unwrap().is_usable());
        assert!(!Combo::parse("Shift+A").unwrap().is_usable());
        assert!(Combo::parse("F5").unwrap().is_usable());
        assert!(Combo::parse("Ctrl+R").unwrap().steals_from_shell());
        assert!(!Combo::parse("Ctrl+Shift+R").unwrap().steals_from_shell());
        assert!(Combo::parse("").is_none() && Combo::parse("Ctrl+").is_none());
    }

    #[test]
    fn a_shortcut_is_consumed_with_its_text() {
        let ctx = egui::Context::default();
        let m = Modifiers { ctrl: true, shift: true, command: true, ..Default::default() };
        let key = egui::Event::Key { key: Key::T, physical_key: None, pressed: true, repeat: false, modifiers: m };
        let raw = egui::RawInput { events: vec![key, egui::Event::Text("T".into())], ..Default::default() };
        let mut out = ctx.run_ui(raw, |ui| {
            let none = Changed::new();
            assert!(!pressed(ui.ctx(), &none, Action::Split));
            assert!(pressed(ui.ctx(), &none, Action::NewShell));
            assert!(!pressed(ui.ctx(), &none, Action::NewShell), "only once");
            assert!(ui.ctx().input(|i| i.events.is_empty()));
        });
        out.textures_delta.clear();
    }
}
