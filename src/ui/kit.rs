//! Widgets of the redesign. Every screen is built from these, so spacing, colours,
//! hover states and keyboard focus are the same everywhere.

use super::glyph::{self, Glyph};
use crate::theme::{mix, t};
use eframe::egui::text::{LayoutJob, TextFormat};
use eframe::epaint::text::VariationCoords;
use eframe::egui::{
    self, Align, Color32, CornerRadius, CursorIcon, FontFamily, FontId, Frame, Galley, Id, Key, Layout, Margin, Pos2, Rect, Response, RichText,
    Sense, Stroke, StrokeKind, Ui, Vec2, Role, WidgetInfo,
};
use std::sync::Arc;

pub const REGULAR: f32 = 400.0;
pub const MEDIUM: f32 = 500.0;
pub const SEMIBOLD: f32 = 600.0;

/// Time for hover and toggle transitions, in seconds.
const QUICK: f32 = 0.12;

// ---------- text ----------

/// Interface text at a given size, weight and colour.
pub fn text(s: impl Into<String>, size: f32, weight: f32, color: Color32) -> RichText {
    RichText::new(s.into()).size(size).variation(b"wght", weight).color(color)
}

pub fn body(s: impl Into<String>) -> RichText {
    text(s, 14.0, REGULAR, t().fg)
}

pub fn strong(s: impl Into<String>) -> RichText {
    text(s, 14.0, MEDIUM, t().fg)
}

pub fn muted(s: impl Into<String>) -> RichText {
    text(s, 14.0, REGULAR, t().mute)
}

/// Secondary 12 point text.
pub fn note(s: impl Into<String>) -> RichText {
    text(s, 12.0, REGULAR, t().mute)
}

/// Page title.
pub fn title(s: impl Into<String>) -> RichText {
    text(s, 22.0, SEMIBOLD, t().fg)
}

/// Section heading inside a page or panel.
pub fn heading(s: impl Into<String>) -> RichText {
    text(s, 14.0, SEMIBOLD, t().fg)
}

pub fn code(s: impl Into<String>, size: f32, weight: f32, color: Color32) -> RichText {
    RichText::new(s.into()).font(FontId::monospace(size)).variation(b"wght", weight).color(color)
}

/// Lay out one line of interface text for direct painting. Cut with "…" at `max` width.
pub fn line(ui: &Ui, s: &str, size: f32, weight: f32, color: Color32, max: f32) -> Arc<Galley> {
    lay(ui, s, FontId::new(size, FontFamily::Proportional), weight, color, max)
}

pub fn code_line(ui: &Ui, s: &str, size: f32, weight: f32, color: Color32, max: f32) -> Arc<Galley> {
    lay(ui, s, FontId::new(size, FontFamily::Monospace), weight, color, max)
}

fn lay(ui: &Ui, s: &str, font_id: FontId, weight: f32, color: Color32, max: f32) -> Arc<Galley> {
    let format = TextFormat { font_id, color, coords: VariationCoords::new([(b"wght", weight)]), ..Default::default() };
    let mut job = LayoutJob::single_section(s.replace('\n', " "), format);
    job.wrap = egui::text::TextWrapping { max_width: max.max(0.0), max_rows: 1, break_anywhere: true, ..Default::default() };
    ui.fonts_mut(|f| f.layout_job(job))
}

/// Paint a laid-out line with its left edge at `x`, centred on `y`. Returns its right edge.
pub fn put(ui: &Ui, x: f32, y: f32, g: Arc<Galley>) -> f32 {
    let size = g.size();
    ui.painter().galley(Pos2::new(x, y - size.y / 2.0), g, t().fg);
    x + size.x
}

// ---------- buttons ----------

#[derive(Clone, Copy, PartialEq, Eq)]
enum Look {
    Solid,
    Line,
    Plain,
    Ask,
}

/// Text button. `Btn::new("Save").solid().show(ui).clicked()`
pub struct Btn<'a> {
    label: &'a str,
    look: Look,
    ink: Option<Color32>,
    height: f32,
    hint: Option<&'a str>,
    glyph: Option<&'static Glyph>,
    width: Option<f32>,
    enabled: bool,
    tip: Option<&'a str>,
}

impl<'a> Btn<'a> {
    /// An outlined button.
    pub fn new(label: &'a str) -> Self {
        Btn { label, look: Look::Line, ink: None, height: 32.0, hint: None, glyph: None, width: None, enabled: true, tip: None }
    }
    /// The one main action of a view.
    pub fn solid(mut self) -> Self {
        self.look = Look::Solid;
        self
    }
    /// No outline until hovered.
    pub fn plain(mut self) -> Self {
        self.look = Look::Plain;
        self
    }
    /// Filled with the "needs your answer" colour.
    pub fn ask(mut self) -> Self {
        self.look = Look::Ask;
        self
    }
    /// Red text, for refusing or removing something.
    pub fn danger(mut self) -> Self {
        self.ink = Some(t().no);
        self
    }
    pub fn ink(mut self, c: Color32) -> Self {
        self.ink = Some(c);
        self
    }
    pub fn height(mut self, h: f32) -> Self {
        self.height = h;
        self
    }
    /// Shortcut shown after the label.
    pub fn hint(mut self, keys: &'a str) -> Self {
        self.hint = (!keys.is_empty()).then_some(keys);
        self
    }
    pub fn glyph(mut self, g: &'static Glyph) -> Self {
        self.glyph = Some(g);
        self
    }
    pub fn width(mut self, w: f32) -> Self {
        self.width = Some(w);
        self
    }
    pub fn enabled(mut self, on: bool) -> Self {
        self.enabled = on;
        self
    }
    pub fn tip(mut self, s: &'a str) -> Self {
        self.tip = Some(s);
        self
    }

    pub fn show(self, ui: &mut Ui) -> Response {
        let c = t();
        let (fill, edge, ink) = match self.look {
            Look::Solid => (c.solid, c.solid, self.ink.unwrap_or(c.on_solid)),
            Look::Ask => (c.ask, c.ask, self.ink.unwrap_or(c.on_ask)),
            Look::Line => (Color32::TRANSPARENT, c.line, self.ink.unwrap_or(c.fg)),
            Look::Plain => (Color32::TRANSPARENT, Color32::TRANSPARENT, self.ink.unwrap_or(c.fg)),
        };
        let filled = matches!(self.look, Look::Solid | Look::Ask);
        let size = if self.height < 30.0 { 13.0 } else { 14.0 };
        let label = line(ui, self.label, size, if filled { SEMIBOLD } else { MEDIUM }, ink, f32::INFINITY);
        let hint_ink = if filled { mix(ink, fill, 0.2) } else { c.mute };
        let hint = self.hint.map(|h| line(ui, h, 12.0, REGULAR, hint_ink, f32::INFINITY));
        let pad = if self.height < 30.0 { 10.0 } else { 13.0 };
        let content = label.size().x + hint.as_ref().map_or(0.0, |h| h.size().x + 10.0) + if self.glyph.is_some() { 23.0 } else { 0.0 };
        let want = Vec2::new(self.width.unwrap_or(content + pad * 2.0), self.height);
        let (rect, resp) = ui.allocate_exact_size(want, if self.enabled { Sense::click() } else { Sense::hover() });
        let label_text = self.label.to_string();
        let enabled = self.enabled;
        resp.widget_info(move || WidgetInfo::labeled(Role::Button, enabled, &label_text));
        if ui.is_rect_visible(rect) {
            let hover = ui.ctx().animate_bool_with_time(resp.id, resp.hovered() && self.enabled, QUICK);
            let bg = if filled { mix(fill, c.bg, hover * 0.12) } else { c.raise.gamma_multiply(hover) };
            let p = if self.enabled { ui.painter().clone() } else { ui.painter().clone().with_layer_id(ui.layer_id()) };
            let mut p = p;
            if !self.enabled {
                p.set_opacity(0.45);
            }
            let r = CornerRadius::same(if self.height > 32.0 { 7 } else { 6 });
            p.rect(rect, r, bg, Stroke::new(1.0, edge), StrokeKind::Inside);
            focus_ring(ui, &resp, rect, 6.0);
            let mut x = rect.center().x - content / 2.0;
            let y = rect.center().y;
            if let Some(g) = self.glyph {
                glyph::paint(&p, Pos2::new(x + 7.5, y), 15.0, g, ink);
                x += 23.0;
            }
            let lw = label.size();
            p.galley(Pos2::new(x, y - lw.y / 2.0), label, ink);
            if let Some(h) = hint {
                p.galley(Pos2::new(x + lw.x + 10.0, y - h.size().y / 2.0), h, hint_ink);
            }
        }
        let resp = if self.enabled { resp.on_hover_cursor(CursorIcon::PointingHand) } else { resp };
        match self.tip {
            Some(tip) => resp.on_hover_text(tip),
            None => resp,
        }
    }
}

/// Outline around the element that has keyboard focus.
pub fn focus_ring(ui: &Ui, resp: &Response, rect: Rect, radius: f32) {
    if resp.has_focus() {
        ui.painter().rect_stroke(rect.expand(1.5), radius + 1.0, Stroke::new(2.0, t().agent), StrokeKind::Outside);
    }
}

/// Square button with an icon. `name` is its tooltip and accessible name.
pub fn icon_btn(ui: &mut Ui, g: &'static Glyph, side: f32, icon: f32, name: &str) -> Response {
    icon_toggle(ui, g, side, icon, name, false)
}

/// Icon button that can show a selected state.
pub fn icon_toggle(ui: &mut Ui, g: &'static Glyph, side: f32, icon: f32, name: &str, on: bool) -> Response {
    let c = t();
    let (rect, resp) = ui.allocate_exact_size(Vec2::splat(side), Sense::click());
    let label = name.to_string();
    resp.widget_info(move || WidgetInfo::labeled(Role::Button, true, &label));
    let hover = ui.ctx().animate_bool_with_time(resp.id, resp.hovered() || on, QUICK);
    let r = if side >= 40.0 { 10.0 } else { 6.0 };
    ui.painter().rect_filled(rect, r, c.raise.gamma_multiply(hover));
    focus_ring(ui, &resp, rect, r);
    glyph::paint(ui.painter(), rect.center(), icon, g, if on { c.fg } else { c.mute });
    resp.on_hover_text(name).on_hover_cursor(CursorIcon::PointingHand)
}

/// Underlined text that acts as a link.
pub fn link(ui: &mut Ui, s: &str) -> Response {
    let c = t();
    let g = line(ui, s, 14.0, MEDIUM, c.fg, ui.available_width());
    let (rect, resp) = ui.allocate_exact_size(g.size(), Sense::click());
    let label = s.to_string();
    resp.widget_info(move || WidgetInfo::labeled(Role::Link, true, &label));
    let w = g.size().x;
    ui.painter().galley(rect.min, g, c.fg);
    let y = rect.bottom() + 1.0;
    ui.painter().hline(rect.left()..=rect.left() + w, y, Stroke::new(1.0, if resp.hovered() { c.fg } else { c.mute }));
    focus_ring(ui, &resp, rect, 3.0);
    resp.on_hover_cursor(CursorIcon::PointingHand)
}

// ---------- choices ----------

/// On/off switch. `name` is the accessible name.
pub fn switch(ui: &mut Ui, on: &mut bool, name: &str) -> Response {
    let c = t();
    let (rect, mut resp) = ui.allocate_exact_size(Vec2::new(40.0, 24.0), Sense::click());
    if resp.clicked() {
        *on = !*on;
        resp.mark_changed();
    }
    let (state, label) = (*on, name.to_string());
    resp.widget_info(move || WidgetInfo::selected(Role::Switch, true, state, &label));
    let k = ui.ctx().animate_bool_with_time(resp.id, *on, 0.16);
    ui.painter().rect_filled(rect, 12.0, mix(c.raise, c.solid, k));
    if !*on {
        ui.painter().rect_stroke(rect, 12.0, Stroke::new(1.0, c.line), StrokeKind::Inside);
    }
    let x = egui::lerp(rect.left() + 12.0..=rect.right() - 12.0, k);
    ui.painter().circle_filled(Pos2::new(x, rect.center().y), 9.0, mix(c.mute, c.on_solid, k));
    focus_ring(ui, &resp, rect, 12.0);
    resp.on_hover_cursor(CursorIcon::PointingHand)
}

/// Row of joined options. Returns the index that was clicked.
pub fn segmented(ui: &mut Ui, id: impl std::hash::Hash + std::fmt::Debug, options: &[&str], current: usize) -> Option<usize> {
    let c = t();
    let mut picked = None;
    let inner = Frame::new().stroke(Stroke::new(1.0, c.line)).corner_radius(7).inner_margin(Margin::same(2));
    // Left to right even inside a row that is filled from the right.
    let width: f32 = options.iter().map(|o| line(ui, o, 13.0, MEDIUM, c.fg, f32::INFINITY).size().x + 22.0).sum::<f32>() + 4.0;
    ui.push_id(id, |ui| {
        ui.allocate_ui_with_layout(Vec2::new(width, 30.0), egui::Layout::left_to_right(egui::Align::Center), |ui| inner.show(ui, |ui| {
            ui.spacing_mut().item_spacing = Vec2::new(2.0, 0.0);
            ui.horizontal(|ui| {
                for (i, name) in options.iter().enumerate() {
                    let on = i == current;
                    let g = line(ui, name, 13.0, MEDIUM, if on { c.fg } else { c.mute }, f32::INFINITY);
                    let (rect, resp) = ui.allocate_exact_size(Vec2::new(g.size().x + 20.0, 24.0), Sense::click());
                    let label = name.to_string();
                    resp.widget_info(move || WidgetInfo::selected(Role::RadioButton, true, on, &label));
                    let k = ui.ctx().animate_bool_with_time(resp.id, on, QUICK);
                    let hover = if resp.hovered() && !on { 0.5 } else { 0.0 };
                    ui.painter().rect_filled(rect, 5.0, c.raise.gamma_multiply(k.max(hover)));
                    let at = rect.center() - g.size() / 2.0;
                    ui.painter().galley(at, g, c.fg);
                    focus_ring(ui, &resp, rect, 5.0);
                    if resp.on_hover_cursor(CursorIcon::PointingHand).clicked() && !on {
                        picked = Some(i);
                    }
                }
            });
        }));
    });
    picked
}

/// Drop-down list. Returns the index that was picked.
pub fn select(ui: &mut Ui, id: impl std::hash::Hash + std::fmt::Debug, options: &[String], current: usize, width: f32) -> Option<usize> {
    let c = t();
    let (rect, resp) = ui.allocate_exact_size(Vec2::new(width, 34.0), Sense::click());
    let shown = options.get(current).cloned().unwrap_or_default();
    let label = shown.clone();
    resp.widget_info(move || WidgetInfo::labeled(Role::ComboBox, true, &label));
    ui.painter().rect(rect, 6.0, c.bg, Stroke::new(1.0, if resp.hovered() { c.mute } else { c.line }), StrokeKind::Inside);
    put(ui, rect.left() + 11.0, rect.center().y, line(ui, &shown, 14.0, MEDIUM, c.fg, width - 40.0));
    glyph::paint(ui.painter(), Pos2::new(rect.right() - 15.0, rect.center().y), 10.0, &glyph::CHEVRON_DOWN, c.mute);
    focus_ring(ui, &resp, rect, 6.0);
    let mut picked = None;
    egui::Popup::menu(&resp.clone().on_hover_cursor(CursorIcon::PointingHand))
        .id(ui.scope_id().with(id))
        .frame(menu_frame())
        .show(|ui| {
            ui.set_min_width(width - 12.0);
            egui::ScrollArea::vertical().max_height(320.0).show(ui, |ui| {
                for (i, o) in options.iter().enumerate() {
                    if menu_item(ui, o, i == current).clicked() {
                        picked = Some(i);
                        ui.close();
                    }
                }
            });
        });
    picked.filter(|i| *i != current)
}

pub fn menu_frame() -> Frame {
    let c = t();
    Frame::new().fill(c.side).stroke(Stroke::new(1.0, c.line)).corner_radius(8).inner_margin(Margin::same(5)).shadow(egui::Shadow {
        offset: [0, 8],
        blur: 24,
        spread: 0,
        color: Color32::from_black_alpha(if c.dark { 110 } else { 40 }),
    })
}

/// One entry in a menu or drop-down.
pub fn menu_item(ui: &mut Ui, s: &str, on: bool) -> Response {
    menu_item_ink(ui, s, on, t().fg)
}

pub fn menu_item_ink(ui: &mut Ui, s: &str, on: bool, ink: Color32) -> Response {
    let c = t();
    let g = line(ui, s, 14.0, if on { MEDIUM } else { REGULAR }, ink, f32::INFINITY);
    let w = ui.available_width().max(g.size().x + 40.0).min(420.0);
    ui.spacing_mut().item_spacing.y = 1.0;
    let (rect, resp) = ui.allocate_exact_size(Vec2::new(w, 30.0), Sense::click());
    let label = s.to_string();
    resp.widget_info(move || WidgetInfo::selected(Role::MenuItem, true, on, &label));
    if resp.hovered() || resp.has_focus() {
        ui.painter().rect_filled(rect, 5.0, c.raise);
    }
    put(ui, rect.left() + 9.0, rect.center().y, g);
    if on {
        glyph::paint(ui.painter(), Pos2::new(rect.right() - 14.0, rect.center().y), 14.0, &glyph::CHECK, c.mute);
    }
    resp.on_hover_cursor(CursorIcon::PointingHand)
}

// ---------- input ----------

/// Single-line text field. Set `mono` for addresses, paths and commands.
pub fn field(ui: &mut Ui, value: &mut String, hint: &str, width: f32, mono: bool) -> Response {
    field_with(ui, value, hint, width, mono, false)
}

/// Password field: the text is hidden.
pub fn secret_field(ui: &mut Ui, value: &mut String, hint: &str, width: f32) -> Response {
    field_with(ui, value, hint, width, false, true)
}

fn field_with(ui: &mut Ui, value: &mut String, hint: &str, width: f32, mono: bool, hidden: bool) -> Response {
    let c = t();
    let font = if mono { FontId::monospace(13.0) } else { FontId::proportional(14.0) };
    let (rect, _) = ui.allocate_exact_size(Vec2::new(width, 34.0), Sense::hover());
    let back = ui.painter().add(egui::Shape::Noop);
    let mut child = ui.new_child(egui::UiBuilder::new().max_rect(rect.shrink2(Vec2::new(10.0, 0.0))).layout(Layout::left_to_right(Align::Center)));
    let resp = child.add(
        egui::TextEdit::singleline(value)
            .frame(Frame::NONE)
            .font(font.clone())
            .text_color(c.fg)
            .align(egui::Align2::LEFT_CENTER)
            .password(hidden)
            .hint_text(RichText::new(hint).font(font).color(c.mute))
            .desired_width(rect.width() - 20.0),
    );
    let edge = if resp.has_focus() {
        c.agent
    } else if resp.hovered() {
        c.mute
    } else {
        c.line
    };
    ui.painter().set(back, egui::epaint::RectShape::new(rect, 6, c.bg, Stroke::new(if resp.has_focus() { 1.5 } else { 1.0 }, edge), StrokeKind::Inside));
    resp
}

/// True when Enter was pressed in a field that just had focus.
pub fn submitted(ui: &Ui, resp: &Response) -> bool {
    resp.lost_focus() && ui.input(|i| i.key_pressed(Key::Enter))
}

// ---------- layout ----------

/// Thin full-width line.
pub fn divider(ui: &mut Ui) {
    let (rect, _) = ui.allocate_exact_size(Vec2::new(ui.available_width(), 1.0), Sense::hover());
    ui.painter().rect_filled(rect, 0.0, t().line);
}

/// Panel with rounded corners and an outline.
pub fn card() -> Frame {
    let c = t();
    Frame::new().fill(c.side).stroke(Stroke::new(1.0, c.line)).corner_radius(10).inner_margin(Margin::symmetric(16, 14))
}

/// Row with a name and explanation on the left and a control on the right.
pub fn setting(ui: &mut Ui, name: &str, about: &str, control: impl FnOnce(&mut Ui)) {
    ui.horizontal(|ui| {
        let w = (ui.available_width() - 250.0).max(160.0);
        ui.allocate_ui_with_layout(Vec2::new(w, 0.0), Layout::top_down(Align::Min), |ui| {
            ui.spacing_mut().item_spacing.y = 3.0;
            ui.label(strong(name));
            if !about.is_empty() {
                ui.add(egui::Label::new(muted(about)).wrap());
            }
        });
        ui.with_layout(Layout::right_to_left(Align::Center), control);
    });
}

/// Small filled label, such as "1 waiting".
pub fn badge(ui: &mut Ui, s: &str, fill: Color32, ink: Color32) -> Response {
    let g = line(ui, s, 11.0, SEMIBOLD, ink, f32::INFINITY);
    let (rect, resp) = ui.allocate_exact_size(Vec2::new(g.size().x + 12.0, 18.0), Sense::hover());
    ui.painter().rect_filled(rect, 4.0, fill);
    put(ui, rect.left() + 6.0, rect.center().y, g);
    resp
}

/// Letter tile for an agent.
pub fn agent_tile(ui: &mut Ui, name: &str, side: f32) {
    let c = t();
    let (rect, _) = ui.allocate_exact_size(Vec2::splat(side), Sense::hover());
    ui.painter().rect_filled(rect, side * 0.27, c.agent);
    let letter = match name {
        // Codex would share its letter with Claude.
        "Codex" => "X".to_string(),
        _ => name.chars().next().unwrap_or('A').to_uppercase().to_string(),
    };
    let g = line(ui, &letter, side * 0.47, SEMIBOLD, c.on_agent, f32::INFINITY);
    ui.painter().galley(rect.center() - g.size() / 2.0, g, c.on_agent);
}

/// Centred dialog over a dimmed window. Returns false when the user closed it
/// with Esc or a click outside.
pub fn dialog(ctx: &egui::Context, id: &str, heading_text: &str, width: f32, add: impl FnOnce(&mut Ui)) -> bool {
    let c = t();
    let frame = Frame::new().fill(c.side).stroke(Stroke::new(1.0, c.line)).corner_radius(12).inner_margin(Margin::same(20));
    let shade = Color32::from_black_alpha(if c.dark { 140 } else { 80 });
    let modal = egui::Modal::new(Id::unique(id)).frame(frame).backdrop_color(shade).show(ctx, |ui| {
        ui.set_width(width);
        ui.spacing_mut().item_spacing.y = 12.0;
        ui.label(text(heading_text, 17.0, SEMIBOLD, t().fg));
        add(ui);
    });
    !modal.should_close()
}

/// Buttons at the bottom right of a dialog, main action last.
pub fn dialog_buttons(ui: &mut Ui, add: impl FnOnce(&mut Ui)) {
    ui.add_space(4.0);
    ui.allocate_ui_with_layout(Vec2::new(ui.available_width(), 34.0), Layout::right_to_left(Align::Center), |ui| {
        ui.spacing_mut().item_spacing.x = 8.0;
        add(ui);
    });
}
