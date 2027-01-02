//! Terminal themes from a file: Windows Terminal (JSON) and iTerm2 (.itermcolors).

use serde::{Deserialize, Serialize};

#[derive(Serialize, Deserialize, ts_rs::TS, Clone, Debug, PartialEq)]
#[ts(export)]
pub struct TerminalTheme {
    pub id: String,
    pub name: String,
    pub fg: String,
    pub bg: String,
    pub cursor: String,
    pub selection: String,
    /// The 16 terminal colours: black to white, then the bright ones.
    pub palette: Vec<String>,
}

impl TerminalTheme {
    /// Also checked when settings are read, as the file can be edited by hand.
    pub fn is_valid(&self) -> bool {
        self.palette.len() == 16 && [&self.fg, &self.bg, &self.cursor, &self.selection].into_iter().chain(&self.palette).all(|c| hex(c).as_ref() == Some(c))
    }
}

const NAMES: [&str; 16] = [
    "black", "red", "green", "yellow", "blue", "purple", "cyan", "white", "brightBlack", "brightRed", "brightGreen", "brightYellow", "brightBlue", "brightPurple", "brightCyan", "brightWhite",
];

/// "#rrggbb" in capitals, or `None`. The short form "#rgb" is written out.
fn hex(s: &str) -> Option<String> {
    let d = s.strip_prefix('#').filter(|d| d.bytes().all(|b| b.is_ascii_hexdigit()))?;
    match d.len() {
        6 => Some(format!("#{}", d.to_uppercase())),
        3 => Some(format!("#{}", d.chars().flat_map(|c| [c, c]).collect::<String>().to_uppercase())),
        _ => None,
    }
}

/// Every theme in the file. `file` names a theme that has no name of its own.
pub fn read(text: &str, file: &str) -> Result<Vec<TerminalTheme>, String> {
    let text = text.trim_start_matches('\u{feff}').trim_start();
    let themes = if text.starts_with('<') { vec![iterm(text, file)?] } else { windows_terminal(text, file)? };
    if themes.is_empty() {
        return Err("There is no terminal theme in this file.".into());
    }
    Ok(themes)
}

fn named(name: &str, colors: [String; 4], palette: Vec<String>) -> TerminalTheme {
    let name: String = crate::timeline::plain(name).trim().chars().take(40).collect();
    let name = if name.is_empty() { "Imported theme".to_string() } else { name };
    let [fg, bg, cursor, selection] = colors;
    TerminalTheme { id: format!("own:{name}"), name, fg, bg, cursor, selection, palette }
}

/// One theme, a list of them, or a whole settings file with "schemes".
fn windows_terminal(text: &str, file: &str) -> Result<Vec<TerminalTheme>, String> {
    let v: serde_json::Value = serde_json::from_str(text).map_err(|_| "This file could not be read. Pick a Windows Terminal theme (.json) or an iTerm2 theme (.itermcolors).".to_string())?;
    let list = match v.get("schemes").unwrap_or(&v) {
        serde_json::Value::Array(a) => a.clone(),
        one => vec![one.clone()],
    };
    list.iter()
        .take(50)
        .map(|t| {
            let get = |key: &str| t[key].as_str().and_then(hex);
            let need = |key: &str| get(key).ok_or_else(|| format!("This file has no proper colour for \"{key}\"."));
            let (fg, bg) = (need("foreground")?, need("background")?);
            let palette = NAMES.iter().map(|n| need(n)).collect::<Result<Vec<_>, _>>()?;
            let cursor = get("cursorColor").unwrap_or_else(|| fg.clone());
            let selection = get("selectionBackground").unwrap_or_else(|| palette[8].clone());
            Ok(named(t["name"].as_str().unwrap_or(file), [fg, bg, cursor, selection], palette))
        })
        .collect()
}

/// A property list: each colour is a key such as "Ansi 1 Color", followed by its parts from 0 to 1.
fn iterm(text: &str, file: &str) -> Result<TerminalTheme, String> {
    let mut colors = std::collections::HashMap::<&str, [Option<u8>; 3]>::new();
    let (mut color, mut part) = ("", None);
    for piece in text.split('<') {
        let Some((tag, value)) = piece.split_once('>') else { continue };
        match tag {
            "key" if value.ends_with(" Color") => color = value,
            "key" => part = ["Red Component", "Green Component", "Blue Component"].iter().position(|p| *p == value),
            "real" | "integer" => {
                if let (Some(i), Ok(v)) = (part.take(), value.trim().parse::<f64>()) {
                    colors.entry(color).or_default()[i] = Some((v.clamp(0.0, 1.0) * 255.0).round() as u8);
                }
            }
            _ => {}
        }
    }
    let get = |key: &str| match colors.get(key) {
        Some([Some(r), Some(g), Some(b)]) => Some(format!("#{r:02X}{g:02X}{b:02X}")),
        _ => None,
    };
    let need = |key: &str| get(key).ok_or_else(|| format!("This file has no proper colour for \"{key}\"."));
    let (fg, bg) = (need("Foreground Color")?, need("Background Color")?);
    let palette = (0..16).map(|i| need(&format!("Ansi {i} Color"))).collect::<Result<Vec<_>, _>>()?;
    let cursor = get("Cursor Color").unwrap_or_else(|| fg.clone());
    let selection = get("Selection Color").unwrap_or_else(|| palette[8].clone());
    Ok(named(file, [fg, bg, cursor, selection], palette))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn scheme(name: &str) -> serde_json::Value {
        let mut v = serde_json::json!({ "name": name, "foreground": "#ccc", "background": "#0c0c0c" });
        for n in NAMES {
            v[n] = "#12aB34".into();
        }
        v
    }

    #[test]
    fn windows_terminal_files_are_read() {
        let one = &read(&scheme("Night\u{202e} owl").to_string(), "file").unwrap()[0];
        assert!(one.is_valid());
        assert_eq!((one.name.as_str(), one.fg.as_str(), one.cursor.as_str(), one.palette[3].as_str()), ("Night owl", "#CCCCCC", "#CCCCCC", "#12AB34"));
        let all = serde_json::json!({ "schemes": [scheme("a"), scheme("b")], "profiles": {} });
        assert_eq!(read(&all.to_string(), "file").unwrap().len(), 2);
    }

    #[test]
    fn iterm_files_are_read() {
        let color = |k: &str| format!("<key>{k} Color</key>\n<dict><key>Alpha Component</key><real>1</real><key>Blue Component</key><real>1</real><key>Green Component</key><real>0.5</real><key>Red Component</key><real>0</real></dict>");
        let body: String = (0..16).map(|i| color(&format!("Ansi {i}"))).chain([color("Foreground"), color("Background")]).collect();
        let t = &read(&format!("<?xml version=\"1.0\"?><plist><dict>{body}</dict></plist>"), "Ocean").unwrap()[0];
        assert!(t.is_valid());
        assert_eq!((t.name.as_str(), t.bg.as_str()), ("Ocean", "#0080FF"));
    }

    #[test]
    fn broken_files_are_refused() {
        let mut bad = scheme("x");
        bad["red"] = "red;background:url(x)".into();
        for text in [bad.to_string(), "{}".into(), "[]".into(), "not json".into(), "<plist></plist>".into(), String::new()] {
            assert!(read(&text, "f").is_err(), "{text}");
        }
    }
}
