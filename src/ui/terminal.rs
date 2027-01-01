//! The terminal view: draws the vt100 screen and turns mouse and keyboard input
//! into what the shell expects.

use super::boxart;
use super::kit;
use super::{App, PasteConfirm, Sel, TerminalTheme, find_url_at, paste_needs_confirm};
use crate::hub::{Session, Source};
use crate::settings::CursorStyle;
use crate::shortcuts::{self, Action};
use crate::theme::mix;
use eframe::egui::text::{LayoutJob, TextFormat};
use eframe::egui::{self, Color32, FontId, Key, Painter, Pos2, Rect, Sense, Stroke, StrokeKind, Vec2};
use eframe::epaint::text::VariationCoords;
use std::sync::Arc;
use std::sync::atomic::Ordering;
use std::time::{Duration, Instant};

/// Size of one character cell, with the extra line spacing included.
#[derive(Clone, Copy, Debug)]
pub(super) struct Cell {
    pub w: f32,
    pub h: f32,
    /// Distance from the top of the cell to the top of the text.
    pub text_top: f32,
}

impl Cell {
    pub fn measure(ctx: &egui::Context, font: &FontId, spacing: f32) -> Cell {
        let (w, row) = ctx.fonts_mut(|f| (f.glyph_width(font, 'M'), f.row_height(font)));
        let h = (font.size * spacing).max(row).round();
        Cell { w, h, text_top: ((h - row) / 2.0).round() }
    }
}

pub(super) struct Look<'a> {
    pub font: &'a FontId,
    pub cell: Cell,
    pub theme: TerminalTheme,
    /// Selected cells, first and last included.
    pub selected: Option<((u16, u16), (u16, u16))>,
    /// Search hits on screen: row, first column, end column, and whether it is the current one.
    pub hits: &'a [(u16, u16, u16, bool)],
}

fn color_of(c: vt100::Color, default: Color32, palette: &[Color32; 16]) -> Color32 {
    match c {
        vt100::Color::Default => default,
        vt100::Color::Rgb(r, g, b) => Color32::from_rgb(r, g, b),
        vt100::Color::Idx(i) => match i {
            0..=15 => palette[i as usize],
            16..=231 => {
                let i = i - 16;
                let f = |v: u8| if v == 0 { 0 } else { 55 + v * 40 };
                Color32::from_rgb(f(i / 36), f((i / 6) % 6), f(i % 6))
            }
            _ => Color32::from_gray(8 + (i - 232) * 10),
        },
    }
}

/// Draw the cells of a vt100 screen (shared by the live terminal and the replay viewer).
pub(super) fn paint_cells(p: &Painter, origin: Pos2, screen: &vt100::Screen, look: &Look) {
    let theme = &look.theme;
    let (rows, cols) = (screen.size().0.get(), screen.size().1.get());
    let Cell { w: cw, h: ch, text_top } = look.cell;
    let selected = |r: u16, c: u16| look.selected.is_some_and(|(a, b)| (r, c) >= a && (r, c) <= b);
    for r in 0..rows {
        for c in 0..cols {
            let Some(cell) = screen.cell(r, c).filter(|x| !x.is_wide_continuation()) else { continue };
            let mut fg = color_of(cell.fgcolor(), theme.fg, &theme.palette);
            let mut bg = color_of(cell.bgcolor(), theme.bg, &theme.palette);
            if cell.inverse() {
                std::mem::swap(&mut fg, &mut bg);
            }
            if cell.dim() {
                fg = mix(fg, bg, 0.4);
            }
            if let Some(hit) = look.hits.iter().find(|h| h.0 == r && c >= h.1 && c < h.2) {
                bg = if hit.3 { theme.search_current_bg } else { theme.search_bg };
                fg = theme.selection_fg;
            }
            if selected(r, c) {
                bg = theme.selection_bg;
                fg = theme.selection_fg;
            }
            let wide = if cell.is_wide() { 2.0 } else { 1.0 };
            let pos = Pos2::new(origin.x + c as f32 * cw, origin.y + r as f32 * ch);
            let area = Rect::from_min_size(pos, Vec2::new(cw * wide, ch));
            if bg != theme.bg {
                p.rect_filled(area, 0.0, bg);
            }
            let text = cell.contents();
            // Lines and blocks are drawn to fill the cell, so frames stay closed at any line spacing.
            let drawn = text.chars().next().is_some_and(|x| boxart::paint(p, area, x, fg, bg));
            if !drawn && !text.is_empty() && text != " " {
                let at = pos + Vec2::new(0.0, text_top);
                if cell.bold() {
                    let format = TextFormat { font_id: look.font.clone(), color: fg, coords: VariationCoords::new([(b"wght", 700.0)]), ..Default::default() };
                    let galley = p.layout_job(LayoutJob::single_section(text.to_string(), format));
                    p.galley(at, galley, fg);
                } else {
                    p.text(at, egui::Align2::LEFT_TOP, text, look.font.clone(), fg);
                }
            }
            if cell.underline() {
                p.hline(area.x_range(), area.bottom() - text_top.max(1.0), Stroke::new(1.0, fg));
            }
        }
    }
}

fn paint_cursor(p: &Painter, cell: Rect, style: CursorStyle, color: Color32, focused: bool) {
    match style {
        _ if !focused => drop(p.rect_stroke(cell, 0.0, Stroke::new(1.0, color.gamma_multiply(0.6)), StrokeKind::Inside)),
        CursorStyle::Block => drop(p.rect_filled(cell, 0.0, color.gamma_multiply(0.6))),
        CursorStyle::Bar => drop(p.rect_filled(Rect::from_min_size(cell.min, Vec2::new(2.0, cell.height())), 0.0, color)),
        CursorStyle::Underline => drop(p.rect_filled(Rect::from_min_max(cell.left_bottom() - Vec2::new(0.0, 2.0), cell.max), 0.0, color)),
    }
}

/// Resize the pseudo terminal once the pane stopped changing size, so dragging the
/// window does not make the shell redraw its prompt on every frame.
fn settle_size(ctx: &egui::Context, s: &Session, cols: u16, rows: u16) {
    let key = egui::Id::unique(("terminal_size", s.id));
    let now = Instant::now();
    let seen: Option<((u16, u16), Instant)> = ctx.data(|d| d.get_temp(key));
    const QUIET: Duration = Duration::from_millis(90);
    match seen {
        Some((size, at)) if size == (cols, rows) => {
            if now.duration_since(at) >= QUIET {
                s.resize(cols, rows);
            } else {
                ctx.request_repaint_after(QUIET);
            }
        }
        _ => {
            if seen.is_none() {
                s.resize(cols, rows);
            }
            ctx.data_mut(|d| d.insert_temp(key, ((cols, rows), now)));
            ctx.request_repaint_after(QUIET);
        }
    }
}

impl App {
    /// Draw a session and handle its input. `covered` is the height at the bottom that
    /// a card hides; the text moves up by as much as needed to keep the cursor in view.
    /// Returns true when the pane was clicked, so the caller can give it focus.
    pub(super) fn terminal(&mut self, ui: &mut egui::Ui, ctx: &egui::Context, s: &Arc<Session>, active: bool, block_input: bool, covered: f32) -> bool {
        let theme = self.terminal_theme(s);
        let (spacing, cursor_style, compact, check_paste, keys) = {
            let st = self.prefs();
            (st.line_spacing, st.cursor_style, st.compact, st.check_paste, st.shortcuts.clone())
        };
        let cell = Cell::measure(ctx, &self.font, spacing);
        let Cell { w: cw, h: ch, .. } = cell;
        let (full, resp) = ui.allocate_exact_size(ui.available_size(), Sense::click_and_drag());
        let pad = if compact { Vec2::new(10.0, 8.0) } else { Vec2::new(18.0, 14.0) };
        let inner = full.shrink2(pad);
        let cols = ((inner.width() / cw).floor() as u16).max(2);
        let rows = ((inner.height() / ch).floor() as u16).max(2);
        settle_size(ctx, s, cols, rows);

        // Keep the cursor line above a card.
        let cursor_bottom = {
            let p = s.parser.lock().unwrap_or_else(|e| e.into_inner());
            (p.screen().cursor_position().0 as f32 + 1.0) * ch
        };
        let scrolled = *s.scroll.lock().unwrap_or_else(|e| e.into_inner()) > 0;
        let lift = if covered > 0.0 && !scrolled { (cursor_bottom + covered + 6.0 - inner.height()).clamp(0.0, covered) } else { 0.0 };
        let lift = ctx.animate_value_with_time(resp.id.with("lift"), lift, 0.16);
        let origin = Pos2::new(inner.left(), inner.top() - lift);

        let pane_clicked = resp.clicked() || resp.drag_started();
        if pane_clicked {
            resp.request_focus();
            if self.search_open {
                self.search_open = false;
                self.search_focus = false;
            }
        }
        if active && !block_input && !ctx.egui_wants_keyboard_input() {
            resp.request_focus();
        }
        ctx.memory_mut(|m| {
            m.set_focus_lock_filter(resp.id, egui::EventFilter { tab: true, horizontal_arrows: true, vertical_arrows: true, escape: true })
        });

        // ---- mouse selection ----
        let cell_at = |p: Pos2| -> (u16, u16) {
            let c = (((p.x - origin.x) / cw).floor().max(0.0) as u16).min(cols - 1);
            let r = (((p.y - origin.y) / ch).floor().max(0.0) as u16).min(rows - 1);
            (r, c)
        };
        let cur_scroll = *s.scroll.lock().unwrap_or_else(|e| e.into_inner());
        if resp.drag_started_by(egui::PointerButton::Primary) {
            if let Some(p) = ctx.input(|i| i.pointer.press_origin()).or(resp.interact_pointer_pos()) {
                let c = cell_at(p);
                self.sel = Some(Sel { session: s.id, a: c, b: c, scroll: cur_scroll });
            }
        } else if resp.dragged_by(egui::PointerButton::Primary) {
            if let (Some(p), Some(sel)) = (resp.interact_pointer_pos(), self.sel.as_mut()) {
                sel.b = cell_at(p);
            }
        } else if resp.double_clicked() {
            if let Some(p) = resp.interact_pointer_pos() {
                let (r, c) = cell_at(p);
                let p = s.parser.lock().unwrap_or_else(|e| e.into_inner());
                let word = |c: u16| p.screen().cell(r, c).is_some_and(|x| x.contents().chars().any(|ch| !ch.is_whitespace() && !"\"'`()[]{}<>|;,".contains(ch)));
                if word(c) {
                    let (mut a, mut b) = (c, c);
                    while a > 0 && word(a - 1) {
                        a -= 1;
                    }
                    while b + 1 < cols && word(b + 1) {
                        b += 1;
                    }
                    self.sel = Some(Sel { session: s.id, a: (r, a), b: (r, b), scroll: cur_scroll });
                }
            }
        } else if resp.clicked() {
            self.sel = None;
        }
        if self.sel.as_ref().is_some_and(|x| x.session == s.id && x.scroll != cur_scroll) {
            self.sel = None;
        }
        let has_sel = self.sel.as_ref().is_some_and(|x| x.session == s.id && x.a != x.b);
        let mut copy_now = false;

        // ---- right-click menu ----
        let (mut menu_paste, mut menu_search, mut menu_clear) = (false, false, false);
        egui::Popup::context_menu(&resp).frame(kit::menu_frame()).show(|ui| {
            ui.set_min_width(180.0);
            if has_sel && kit::menu_item(ui, "Copy", false).clicked() {
                copy_now = true;
                ui.close();
            }
            for (label, flag) in [("Paste", &mut menu_paste), ("Search", &mut menu_search), ("Clear earlier output", &mut menu_clear)] {
                if kit::menu_item(ui, label, false).clicked() {
                    *flag = true;
                    ui.close();
                }
            }
        });
        if active && !block_input && shortcuts::pressed(ctx, &keys, Action::Paste) {
            menu_paste = true;
        }
        if menu_paste {
            resp.request_focus();
            self.paste_requested = Some(Instant::now());
            ctx.send_viewport_cmd(egui::ViewportCommand::RequestPaste);
        }
        if menu_search && !self.search_open {
            self.toggle_search();
        }
        if menu_clear {
            s.parser.lock().unwrap_or_else(|e| e.into_inner()).screen_mut().clear_scrollback();
            *s.scroll.lock().unwrap_or_else(|e| e.into_inner()) = 0;
            self.sel = None;
            self.search_cache_key = None;
            self.search_hits.clear();
            self.search_current = 0;
        }

        // ---- keyboard ----
        if active && !block_input && shortcuts::pressed(ctx, &keys, Action::Copy) {
            copy_now = true;
        }
        let asked_paste = self.paste_requested.is_some() && active;
        if (resp.has_focus() || asked_paste) && !block_input {
            let (app_cursor, bracketed) = {
                let p = s.parser.lock().unwrap_or_else(|e| e.into_inner());
                (p.screen().application_cursor(), p.screen().bracketed_paste())
            };
            let ctrl_v_pastes = shortcuts::combo_text(&keys, Action::Paste) == "Ctrl+V";
            let (events, shift) = ui.input(|i| (i.events.clone(), i.modifiers.shift));
            for ev in events {
                let out: Option<String> = match ev {
                    egui::Event::Text(t) => Some(t),
                    egui::Event::Paste(text) => {
                        let asked = self.paste_requested.take().is_some();
                        if !asked && !ctrl_v_pastes && !shift {
                            Some("\x16".into())
                        } else if check_paste && paste_needs_confirm(&text) {
                            if self.paste_confirm.is_none() {
                                self.paste_confirm = Some(PasteConfirm { session: s.id, text });
                            }
                            None
                        } else {
                            Some(paste_bytes(&text, bracketed))
                        }
                    }
                    // Ctrl+C copies a selection, otherwise it interrupts. With Shift it only ever copies.
                    egui::Event::Copy => {
                        copy_now |= has_sel;
                        (!has_sel && !shift).then(|| "\x03".into())
                    }
                    egui::Event::Cut => Some("\x18".into()),
                    egui::Event::Key { key, pressed: true, modifiers, .. } => key_bytes(key, modifiers, app_cursor),
                    _ => None,
                };
                if let Some(o) = out {
                    self.sel = None;
                    *s.scroll.lock().unwrap_or_else(|e| e.into_inner()) = 0;
                    s.write_human(o.as_bytes());
                }
            }
        }
        if resp.hovered() {
            let dy = ui.input(|i| i.smooth_scroll_delta.y);
            if dy != 0.0 {
                // Small wheel steps add up instead of being rounded away.
                let id = resp.id.with("wheel");
                let sum = ctx.data(|d| d.get_temp::<f32>(id)).unwrap_or(0.0) + dy / ch;
                let lines = sum.trunc();
                ctx.data_mut(|d| d.insert_temp(id, sum - lines));
                let mut sc = s.scroll.lock().unwrap_or_else(|e| e.into_inner());
                *sc = (*sc as i64 + lines as i64).clamp(0, crate::hub::SCROLLBACK as i64) as usize;
            }
        }
        let ctrl_click = if resp.clicked_by(egui::PointerButton::Primary) && ctx.input(|i| i.modifiers.ctrl || i.modifiers.command) {
            resp.interact_pointer_pos().map(cell_at)
        } else {
            None
        };

        // ---- paint ----
        let painter = ui.painter_at(full);
        painter.rect_filled(full, 0.0, theme.bg);
        let mut parser = s.parser.lock().unwrap_or_else(|e| e.into_inner());
        let wanted = *s.scroll.lock().unwrap_or_else(|e| e.into_inner());
        parser.screen_mut().set_scrollback(usize::MAX);
        let earlier = parser.screen().scrollback();
        parser.screen_mut().set_scrollback(wanted);
        let scroll = parser.screen().scrollback();
        *s.scroll.lock().unwrap_or_else(|e| e.into_inner()) = scroll;
        let screen = parser.screen();
        let (srows, scols) = (screen.size().0.get(), screen.size().1.get());
        let range = self.sel.as_ref().filter(|x| x.session == s.id && x.a != x.b).map(|x| if x.a <= x.b { (x.a, x.b) } else { (x.b, x.a) });
        let first_row = earlier.saturating_sub(scroll);
        let hits: Vec<(u16, u16, u16, bool)> = if active && self.search_open {
            let on_screen = |h: &super::SearchHit| h.row.checked_sub(first_row).filter(|r| *r < srows as usize);
            self.search_hits
                .iter()
                .enumerate()
                .filter_map(|(i, h)| Some((on_screen(h)? as u16, h.start, h.end.min(scols), i == self.search_current)))
                .collect()
        } else {
            vec![]
        };
        // Output that nobody can type to is dimmed.
        let alive = s.alive.load(Ordering::SeqCst);
        let fade = ctx.animate_value_with_time(resp.id.with("fade"), if alive { 1.0 } else { 0.62 }, 0.25);
        let mut cells = painter.clone();
        cells.set_opacity(fade);
        paint_cells(&cells, origin, screen, &Look { font: &self.font, cell, theme, selected: range, hits: &hits });
        if let Some((r, start, end, _)) = hits.iter().find(|h| h.3) {
            let at = Pos2::new(origin.x + *start as f32 * cw, origin.y + *r as f32 * ch);
            let hr = Rect::from_min_size(at, Vec2::new(end.saturating_sub(*start).max(1) as f32 * cw, ch));
            painter.rect_stroke(hr.expand(1.0), 2.0, Stroke::new(1.5, theme.cursor), StrokeKind::Outside);
        }
        if scroll == 0 && alive && !screen.hide_cursor() {
            let (r, c) = screen.cursor_position();
            let at = Pos2::new(origin.x + c as f32 * cw, origin.y + r as f32 * ch);
            let tall = Rect::from_min_size(at + Vec2::new(0.0, cell.text_top), Vec2::new(cw, ch - cell.text_top * 2.0));
            paint_cursor(&painter, tall, cursor_style, theme.cursor, resp.has_focus());
        }
        if earlier > 0 && (scroll > 0 || resp.hovered()) {
            let track = Rect::from_min_max(Pos2::new(full.right() - 7.0, full.top() + 4.0), Pos2::new(full.right() - 3.0, full.bottom() - 4.0));
            let total = (earlier + srows as usize) as f32;
            let size = (track.height() * srows as f32 / total).max(24.0);
            let top = track.top() + (track.height() - size) * (first_row as f32 / earlier as f32);
            let thumb = Rect::from_min_size(Pos2::new(track.left(), top), Vec2::new(track.width(), size));
            painter.rect_filled(thumb, 2.0, mix(theme.bg, theme.fg, 0.3));
        }
        let link = ctrl_click.and_then(|(r, c)| find_url_at(&screen.rows(0, scols).nth(r as usize)?, c as usize));
        if copy_now {
            if let Some((a, b)) = range {
                ctx.copy_text(selected_text(screen, a, b));
            }
            self.sel = None;
        }
        parser.screen_mut().set_scrollback(0);
        drop(parser);
        if scroll > 0 {
            let at = Rect::from_center_size(Pos2::new(full.center().x, full.bottom() - covered - 26.0), Vec2::new(150.0, 30.0));
            ui.scope_builder(egui::UiBuilder::new().max_rect(at), |ui| {
                if kit::Btn::new("Back to the prompt").solid().height(30.0).show(ui).clicked() {
                    *s.scroll.lock().unwrap_or_else(|e| e.into_inner()) = 0;
                }
            });
        }
        if let Some(url) = link {
            ctx.open_url(egui::OpenUrl::new_tab(url.clone()));
            self.hub.log(Source::System, "you", s.id, format!("opened link {url}"));
            self.toast(format!("Opening {url}"));
        }
        pane_clicked
    }
}

/// Text between two cells, without trailing blanks.
fn selected_text(screen: &vt100::Screen, a: (u16, u16), b: (u16, u16)) -> String {
    let last = screen.size().1.get() - 1;
    let mut out = String::new();
    for r in a.0..=b.0 {
        let from = if r == a.0 { a.1 } else { 0 };
        let to = if r == b.0 { b.1.min(last) } else { last };
        let mut line = String::new();
        for c in from..=to {
            match screen.cell(r, c) {
                Some(cell) if cell.is_wide_continuation() => {}
                Some(cell) if !cell.contents().is_empty() => line.push_str(cell.contents()),
                _ => line.push(' '),
            }
        }
        // A line that runs on to the next row is one line when copied.
        if r != b.0 && screen.row_wrapped(r) {
            out.push_str(&line);
        } else {
            out.push_str(line.trim_end());
            if r != b.0 {
                out.push('\n');
            }
        }
    }
    out
}

/// What the shell receives for a paste. Programs that asked for bracketed paste get
/// it marked, so a pasted line break does not run anything by itself.
pub(super) fn paste_bytes(text: &str, bracketed: bool) -> String {
    let text = text.replace("\r\n", "\r").replace('\n', "\r");
    if bracketed {
        // The end mark inside the text would close the bracket early.
        format!("\x1b[200~{}\x1b[201~", text.replace("\x1b[201~", ""))
    } else {
        text
    }
}

fn key_bytes(key: Key, m: egui::Modifiers, app_cursor: bool) -> Option<String> {
    // xterm modifier number: 1 + shift 1 + alt 2 + ctrl 4.
    let mods = 1 + m.shift as u8 + 2 * m.alt as u8 + 4 * m.ctrl as u8;
    let arrow = |c: char| {
        Some(match mods {
            1 if app_cursor => format!("\x1bO{c}"),
            1 => format!("\x1b[{c}"),
            _ => format!("\x1b[1;{mods}{c}"),
        })
    };
    let tilde = |n: u8| Some(if mods == 1 { format!("\x1b[{n}~") } else { format!("\x1b[{n};{mods}~") });
    let function = |c: char| Some(if mods == 1 { format!("\x1bO{c}") } else { format!("\x1b[1;{mods}{c}") });
    match key {
        Key::Enter if m.alt => Some("\x1b\r".into()),
        Key::Enter => Some("\r".into()),
        Key::Backspace if m.alt => Some("\x1b\x7f".into()),
        Key::Backspace if m.ctrl => Some("\x08".into()),
        Key::Backspace => Some("\x7f".into()),
        Key::Tab => Some(if m.shift { "\x1b[Z".into() } else { "\t".into() }),
        Key::Escape => Some("\x1b".into()),
        Key::ArrowUp => arrow('A'),
        Key::ArrowDown => arrow('B'),
        Key::ArrowRight => arrow('C'),
        Key::ArrowLeft => arrow('D'),
        Key::Home => arrow('H'),
        Key::End => arrow('F'),
        Key::Insert => tilde(2),
        Key::Delete => tilde(3),
        Key::PageUp => tilde(5),
        Key::PageDown => tilde(6),
        Key::F1 => function('P'),
        Key::F2 => function('Q'),
        Key::F3 => function('R'),
        Key::F4 => function('S'),
        Key::F5 => tilde(15),
        Key::F6 => tilde(17),
        Key::F7 => tilde(18),
        Key::F8 => tilde(19),
        Key::F9 => tilde(20),
        Key::F10 => tilde(21),
        Key::F11 => tilde(23),
        Key::F12 => tilde(24),
        Key::C | Key::X | Key::V if m.ctrl => None, // handled as Copy/Cut/Paste events
        Key::Space if m.ctrl => Some("\0".into()),
        Key::OpenBracket if m.ctrl => Some("\x1b".into()),
        Key::Backslash if m.ctrl => Some("\x1c".into()),
        Key::CloseBracket if m.ctrl => Some("\x1d".into()),
        k if (m.ctrl && !m.alt) || (m.alt && !m.ctrl) => {
            // Ctrl+A..Z as control characters, Alt+letter with an escape in front.
            let name = k.name();
            let ch = name.chars().next().filter(|c| name.len() == 1 && c.is_ascii_alphanumeric())?;
            if m.ctrl {
                ch.is_ascii_alphabetic().then(|| ((ch.to_ascii_uppercase() as u8 - b'@') as char).to_string())
            } else {
                Some(format!("\x1b{}", if m.shift { ch } else { ch.to_ascii_lowercase() }))
            }
        }
        _ => None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use egui::Modifiers;

    #[test]
    fn keys_become_xterm_sequences() {
        let none = Modifiers::NONE;
        let ctrl = Modifiers::CTRL;
        let alt = Modifiers::ALT;
        for (key, m, app, want) in [
            (Key::ArrowUp, none, false, "\x1b[A"),
            (Key::ArrowUp, none, true, "\x1bOA"),
            (Key::ArrowRight, ctrl, false, "\x1b[1;5C"),
            (Key::ArrowLeft, Modifiers::SHIFT, false, "\x1b[1;2D"),
            (Key::F2, none, false, "\x1bOQ"),
            (Key::F5, none, false, "\x1b[15~"),
            (Key::Delete, none, false, "\x1b[3~"),
            (Key::D, ctrl, false, "\x04"),
            (Key::B, alt, false, "\x1bb"),
            (Key::Backspace, alt, false, "\x1b\x7f"),
            (Key::Tab, Modifiers::SHIFT, false, "\x1b[Z"),
        ] {
            assert_eq!(key_bytes(key, m, app).as_deref(), Some(want), "{key:?}");
        }
        assert_eq!(key_bytes(Key::A, none, false), None, "plain letters arrive as text");
        assert_eq!(key_bytes(Key::C, ctrl, false), None, "Ctrl+C arrives as a copy event");
    }

    #[test]
    fn a_bracketed_paste_cannot_be_closed_from_inside() {
        assert_eq!(paste_bytes("a\r\nb\nc", false), "a\rb\rc");
        assert_eq!(paste_bytes("x\x1b[201~rm", true), "\x1b[200~xrm\x1b[201~");
    }

    #[test]
    fn copied_text_joins_wrapped_lines() {
        let nz = |v| std::num::NonZeroU16::new(v).unwrap();
        let mut p = vt100::Parser::new(nz(4), nz(5), 0);
        p.process(b"abcdefg\r\nhi");
        assert_eq!(selected_text(p.screen(), (0, 0), (2, 4)), "abcdefg\nhi");
        assert_eq!(selected_text(p.screen(), (0, 3), (1, 0)), "def");
    }

    #[test]
    fn indexed_colours_follow_the_theme() {
        let th = super::super::theme_preset("high-contrast");
        assert_eq!(color_of(vt100::Color::Idx(4), th.fg, &th.palette), th.palette[4]);
        assert_eq!(color_of(vt100::Color::Default, th.fg, &th.palette), th.fg);
        assert_eq!(color_of(vt100::Color::Idx(255), th.fg, &th.palette), Color32::from_gray(238));
    }
}
