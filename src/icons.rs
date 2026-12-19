//! Small vector icon set painted with egui's painter (no font glyphs, no
//! network fetches). Used for tab strip, panel controls, toolbar and dialogs.

use crate::ui::pal;
use eframe::egui::{
    self, Align2, Color32, CornerRadius, FontId, Pos2, Rect, Response, Sense, Stroke, StrokeKind, Ui, Vec2,
};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Icon {
    Close,
    Gear,
    Plus,
    Search,
    Pause,
    Play,
    Stop,
    Folders,
    Robot,
    Shield,
    Pulse,
    Terminal,
    PanelLeft,
    PanelRight,
    Ellipsis,
    Folder,
    Import,
    Plug,
    ChevronUp,
    ChevronDown,
    Lock,
    Eye,
    Keyboard,
    Bolt,
    Palette,
    Computer,
    VideoCamera,
    Link,
    InfoCircle,
    SunLight,
    HalfMoon,
    ArrowLeft,
}

fn pt(c: Pos2, r: f32, x: f32, y: f32) -> Pos2 {
    Pos2::new(c.x + x * r, c.y + y * r)
}

/// Paint `icon` centred in `rect` using `color`.
pub fn paint_icon(painter: &egui::Painter, rect: Rect, icon: Icon, color: Color32) {
    let c = rect.center();
    let r = rect.width().min(rect.height()) * 0.5;
    let st = Stroke::new((r * 0.17).clamp(1.2, 1.9), color);
    let thin = Stroke::new((r * 0.13).clamp(1.0, 1.5), color);
    let line = |a: Pos2, b: Pos2| painter.line_segment([a, b], st);
    match icon {
        Icon::Close => {
            line(pt(c, r, -0.42, -0.42), pt(c, r, 0.42, 0.42));
            line(pt(c, r, 0.42, -0.42), pt(c, r, -0.42, 0.42));
        }
        Icon::Gear => {
            painter.circle_stroke(c, r * 0.42, st);
            painter.circle_filled(c, r * 0.14, color);
            for i in 0..8 {
                let a = i as f32 * std::f32::consts::TAU / 8.0;
                let d = Vec2::new(a.cos(), a.sin());
                painter.line_segment([c + d * (r * 0.58), c + d * (r * 0.88)], st);
            }
        }
        Icon::Plus => {
            line(pt(c, r, -0.5, 0.0), pt(c, r, 0.5, 0.0));
            line(pt(c, r, 0.0, -0.5), pt(c, r, 0.0, 0.5));
        }
        Icon::Search => {
            painter.circle_stroke(pt(c, r, -0.15, -0.15), r * 0.42, st);
            line(pt(c, r, 0.2, 0.2), pt(c, r, 0.62, 0.62));
        }
        Icon::Pause => {
            let h = r * 1.0;
            let w = r * 0.26;
            painter.rect_filled(Rect::from_center_size(c + Vec2::new(-r * 0.3, 0.0), Vec2::new(w, h)), 1.0, color);
            painter.rect_filled(Rect::from_center_size(c + Vec2::new(r * 0.3, 0.0), Vec2::new(w, h)), 1.0, color);
        }
        Icon::Play => {
            let a = pt(c, r, -0.35, -0.5);
            let b = pt(c, r, -0.35, 0.5);
            let d = pt(c, r, 0.52, 0.0);
            painter.add(egui::Shape::convex_polygon(vec![a, b, d], color, Stroke::NONE));
        }
        Icon::Stop => {
            painter.rect_filled(Rect::from_center_size(c, Vec2::splat(r * 0.95)), 1.5, color);
        }
        Icon::Folders => {
            let a = Rect::from_center_size(c + Vec2::new(-r * 0.12, -r * 0.12), Vec2::new(r * 1.05, r * 0.85));
            let b = Rect::from_center_size(c + Vec2::new(r * 0.16, r * 0.14), Vec2::new(r * 1.05, r * 0.85));
            painter.rect_stroke(b, CornerRadius::same(2), thin, StrokeKind::Inside);
            painter.rect_stroke(a, CornerRadius::same(2), st, StrokeKind::Inside);
            line(pt(c, r, -0.62, -0.55), pt(c, r, -0.25, -0.55));
        }
        Icon::Folder => {
            let q = Rect::from_center_size(c + Vec2::new(0.0, r * 0.08), Vec2::new(r * 1.35, r * 1.0));
            painter.rect_stroke(q, CornerRadius::same(2), st, StrokeKind::Inside);
            line(pt(c, r, -0.65, -0.42), pt(c, r, -0.2, -0.42));
        }
        Icon::Robot => {
            let q = Rect::from_center_size(c + Vec2::new(0.0, r * 0.12), Vec2::new(r * 1.25, r * 0.95));
            painter.rect_stroke(q, CornerRadius::same(3), st, StrokeKind::Inside);
            line(pt(c, r, 0.0, -0.35), pt(c, r, 0.0, -0.72));
            painter.circle_filled(pt(c, r, 0.0, -0.78), r * 0.1, color);
            painter.circle_filled(pt(c, r, -0.28, 0.02), r * 0.11, color);
            painter.circle_filled(pt(c, r, 0.28, 0.02), r * 0.11, color);
            line(pt(c, r, -0.24, 0.38), pt(c, r, 0.24, 0.38));
        }
        Icon::Shield => {
            let pts = vec![
                pt(c, r, 0.0, -0.62),
                pt(c, r, 0.55, -0.42),
                pt(c, r, 0.5, 0.12),
                pt(c, r, 0.0, 0.62),
                pt(c, r, -0.5, 0.12),
                pt(c, r, -0.55, -0.42),
                pt(c, r, 0.0, -0.62),
            ];
            painter.add(egui::Shape::line(pts, st));
            line(pt(c, r, -0.22, 0.02), pt(c, r, -0.04, 0.2));
            line(pt(c, r, -0.04, 0.2), pt(c, r, 0.28, -0.18));
        }
        Icon::Pulse => {
            let pts = vec![
                pt(c, r, -0.72, 0.05),
                pt(c, r, -0.38, 0.05),
                pt(c, r, -0.22, -0.45),
                pt(c, r, 0.02, 0.5),
                pt(c, r, 0.2, -0.12),
                pt(c, r, 0.36, 0.05),
                pt(c, r, 0.72, 0.05),
            ];
            painter.add(egui::Shape::line(pts, st));
        }
        Icon::Terminal => {
            let q = Rect::from_center_size(c, Vec2::new(r * 1.5, r * 1.25));
            painter.rect_stroke(q, CornerRadius::same(2), st, StrokeKind::Inside);
            line(pt(c, r, -0.45, -0.24), pt(c, r, -0.15, 0.0));
            line(pt(c, r, -0.15, 0.0), pt(c, r, -0.45, 0.24));
            line(pt(c, r, 0.05, 0.26), pt(c, r, 0.45, 0.26));
        }
        Icon::PanelLeft => {
            let q = Rect::from_center_size(c, Vec2::new(r * 1.55, r * 1.3));
            painter.rect_stroke(q, CornerRadius::same(2), st, StrokeKind::Inside);
            line(pt(c, r, -0.28, -0.65), pt(c, r, -0.28, 0.65));
            painter.rect_filled(Rect::from_min_max(pt(c, r, -0.77, -0.64), pt(c, r, -0.28, 0.64)), 0.0, color.linear_multiply(0.45));
        }
        Icon::PanelRight => {
            let q = Rect::from_center_size(c, Vec2::new(r * 1.55, r * 1.3));
            painter.rect_stroke(q, CornerRadius::same(2), st, StrokeKind::Inside);
            line(pt(c, r, 0.28, -0.65), pt(c, r, 0.28, 0.65));
            painter.rect_filled(Rect::from_min_max(pt(c, r, 0.28, -0.64), pt(c, r, 0.77, 0.64)), 0.0, color.linear_multiply(0.45));
        }
        Icon::Ellipsis => {
            for x in [-0.42, 0.0, 0.42] {
                painter.circle_filled(pt(c, r, x, 0.0), r * 0.13, color);
            }
        }
        Icon::Import => {
            line(pt(c, r, 0.0, -0.58), pt(c, r, 0.0, 0.22));
            line(pt(c, r, -0.28, -0.04), pt(c, r, 0.0, 0.24));
            line(pt(c, r, 0.28, -0.04), pt(c, r, 0.0, 0.24));
            let pts = vec![pt(c, r, -0.55, 0.3), pt(c, r, -0.55, 0.58), pt(c, r, 0.55, 0.58), pt(c, r, 0.55, 0.3)];
            painter.add(egui::Shape::line(pts, st));
        }
        Icon::Plug => {
            let body = Rect::from_center_size(c + Vec2::new(0.0, r * 0.12), Vec2::new(r * 0.72, r * 0.62));
            painter.rect_stroke(body, CornerRadius::same(2), st, StrokeKind::Inside);
            line(pt(c, r, -0.2, -0.2), pt(c, r, -0.2, -0.62));
            line(pt(c, r, 0.2, -0.2), pt(c, r, 0.2, -0.62));
            line(pt(c, r, 0.0, 0.44), pt(c, r, 0.0, 0.66));
        }
        Icon::ChevronUp => {
            line(pt(c, r, -0.42, 0.2), pt(c, r, 0.0, -0.24));
            line(pt(c, r, 0.0, -0.24), pt(c, r, 0.42, 0.2));
        }
        Icon::ChevronDown => {
            line(pt(c, r, -0.42, -0.2), pt(c, r, 0.0, 0.24));
            line(pt(c, r, 0.0, 0.24), pt(c, r, 0.42, -0.2));
        }
        Icon::Lock => {
            let body = Rect::from_center_size(c + Vec2::new(0.0, r * 0.2), Vec2::new(r * 0.95, r * 0.7));
            painter.rect_stroke(body, CornerRadius::same(2), st, StrokeKind::Inside);
            let shackle = vec![
                pt(c, r, -0.26, -0.15),
                pt(c, r, -0.26, -0.4),
                pt(c, r, -0.1, -0.6),
                pt(c, r, 0.1, -0.6),
                pt(c, r, 0.26, -0.4),
                pt(c, r, 0.26, -0.15),
            ];
            painter.add(egui::Shape::line(shackle, st));
        }
        Icon::Eye => {
            let mut top = Vec::new();
            let mut bottom = Vec::new();
            for i in 0..=16 {
                let x = -0.78 + 1.56 * (i as f32 / 16.0);
                let y = 0.42 * (1.0 - (x / 0.78) * (x / 0.78));
                top.push(pt(c, r, x, -y));
                bottom.push(pt(c, r, x, y));
            }
            painter.add(egui::Shape::line(top, st));
            painter.add(egui::Shape::line(bottom, st));
            painter.circle_stroke(c, r * 0.2, st);
        }
        Icon::Keyboard => {
            let body = Rect::from_center_size(c, Vec2::new(r * 1.6, r * 0.96));
            painter.rect_stroke(body, CornerRadius::same(2), st, StrokeKind::Inside);
            for i in 0..4 {
                painter.circle_filled(pt(c, r, -0.48 + i as f32 * 0.32, -0.14), r * 0.06, color);
            }
            line(pt(c, r, -0.32, 0.18), pt(c, r, 0.32, 0.18));
        }
        Icon::Bolt => {
            let pts = vec![
                pt(c, r, 0.18, -0.72),
                pt(c, r, -0.4, 0.1),
                pt(c, r, -0.02, 0.1),
                pt(c, r, -0.18, 0.72),
                pt(c, r, 0.4, -0.12),
                pt(c, r, 0.02, -0.12),
            ];
            painter.add(egui::Shape::closed_line(pts, thin));
        }
        Icon::Palette => {
            let outline: Vec<Pos2> = (0..=24)
                .map(|i| {
                    let a = i as f32 * std::f32::consts::TAU / 24.0;
                    pt(c, r, a.cos() * 0.72, a.sin() * 0.62)
                })
                .collect();
            painter.add(egui::Shape::closed_line(outline, st));
            for (x, y) in [(-0.36, -0.24), (-0.06, -0.38), (0.28, -0.28), (-0.40, 0.10), (-0.10, 0.32)] {
                painter.circle_filled(pt(c, r, x, y), r * 0.10, color);
            }
        }
        Icon::Computer => {
            let q = Rect::from_min_max(pt(c, r, -0.72, -0.55), pt(c, r, 0.72, 0.30));
            painter.rect_stroke(q, CornerRadius::same(2), st, StrokeKind::Inside);
            line(pt(c, r, 0.0, 0.30), pt(c, r, 0.0, 0.58));
            line(pt(c, r, -0.34, 0.58), pt(c, r, 0.34, 0.58));
        }
        Icon::VideoCamera => {
            let q = Rect::from_min_max(pt(c, r, -0.72, -0.38), pt(c, r, 0.18, 0.38));
            painter.rect_stroke(q, CornerRadius::same(2), st, StrokeKind::Inside);
            painter.add(egui::Shape::closed_line(
                vec![pt(c, r, 0.18, -0.10), pt(c, r, 0.72, -0.40), pt(c, r, 0.72, 0.40), pt(c, r, 0.18, 0.10)],
                st,
            ));
        }
        Icon::Link => {
            painter.add(egui::Shape::line(
                vec![pt(c, r, -0.62, -0.08), pt(c, r, -0.36, -0.38), pt(c, r, 0.02, -0.38), pt(c, r, 0.28, -0.12)],
                st,
            ));
            painter.add(egui::Shape::line(
                vec![pt(c, r, 0.62, 0.08), pt(c, r, 0.36, 0.38), pt(c, r, -0.02, 0.38), pt(c, r, -0.28, 0.12)],
                st,
            ));
            line(pt(c, r, -0.26, 0.26), pt(c, r, 0.26, -0.26));
        }
        Icon::InfoCircle => {
            painter.circle_stroke(c, r * 0.72, st);
            painter.circle_filled(pt(c, r, 0.0, -0.32), r * 0.10, color);
            line(pt(c, r, 0.0, -0.10), pt(c, r, 0.0, 0.38));
        }
        Icon::SunLight => {
            painter.circle_stroke(c, r * 0.34, st);
            for i in 0..8 {
                let a = i as f32 * std::f32::consts::TAU / 8.0;
                let d = Vec2::new(a.cos(), a.sin());
                painter.line_segment([c + d * (r * 0.52), c + d * (r * 0.76)], st);
            }
        }
        Icon::HalfMoon => {
            let mut pts = Vec::with_capacity(28);
            // Outer arc: top tip, around the right side, to the bottom tip.
            for i in 0..=12 {
                let a = -2.06 + i as f32 * (4.12 / 12.0);
                pts.push(pt(c, r, a.cos() * 0.72, a.sin() * 0.72));
            }
            // Inner arc: bottom tip back to the top tip, bulging to the right.
            for i in 1..=12 {
                let a = 1.649 - i as f32 * (3.298 / 12.0);
                pts.push(pt(c, r, -0.28 + a.cos() * 0.64, a.sin() * 0.64));
            }
            painter.add(egui::Shape::closed_line(pts, st));
        }
        Icon::ArrowLeft => {
            line(pt(c, r, 0.55, 0.0), pt(c, r, -0.55, 0.0));
            painter.add(egui::Shape::line(vec![pt(c, r, -0.20, -0.35), pt(c, r, -0.55, 0.0), pt(c, r, -0.20, 0.35)], st));
        }
    }
}

pub trait IconSize {
    fn px(self) -> f32;
}
impl IconSize for f32 {
    fn px(self) -> f32 {
        self
    }
}
impl IconSize for i32 {
    fn px(self) -> f32 {
        self as f32
    }
}

/// Clickable square icon button with hover/active background and tooltip.
pub fn icon_button(ui: &mut Ui, icon: Icon, size: impl IconSize, tooltip: &str, active: bool) -> Response {
    let size = size.px();
    let (rect, resp) = ui.allocate_exact_size(Vec2::splat(size + 8.0), Sense::click());
    let fill = if active {
        pal().high
    } else if resp.hovered() {
        pal().highest
    } else {
        Color32::TRANSPARENT
    };
    if fill != Color32::TRANSPARENT {
        ui.painter().rect_filled(rect, CornerRadius::same(6), fill);
    }
    let color = if active {
        pal().primary
    } else if resp.hovered() {
        pal().on
    } else {
        pal().on_var
    };
    paint_icon(ui.painter(), rect.shrink(6.0), icon, color);
    resp.on_hover_text(tooltip).on_hover_cursor(egui::CursorIcon::PointingHand)
}

/// Plain text button with a leading icon: no box, the text colour changes on hover.
pub fn icon_link_button(ui: &mut Ui, icon: Icon, text: &str) -> Response {
    let font = FontId::proportional(14.0);
    let text_w = ui
        .ctx()
        .fonts_mut(|f| f.layout_no_wrap(text.to_string(), font.clone(), pal().on).size().x);
    let (rect, resp) = ui.allocate_exact_size(Vec2::new(16.0 + 6.0 + text_w + 10.0, 28.0), Sense::click());
    let col = if resp.hovered() { pal().on } else { pal().on_var };
    let icon_rect = Rect::from_center_size(Pos2::new(rect.left() + 8.0, rect.center().y), Vec2::splat(16.0));
    paint_icon(ui.painter(), icon_rect, icon, col);
    ui.painter().text(
        Pos2::new(rect.left() + 22.0, rect.center().y),
        Align2::LEFT_CENTER,
        text,
        font,
        col,
    );
    resp.on_hover_cursor(egui::CursorIcon::PointingHand)
}

/// Pill/button with a painted icon and text (used instead of ad-hoc glyphs).
pub fn icon_text_button(ui: &mut Ui, icon: Icon, text: &str, primary: bool, full: bool) -> Response {
    let font = FontId::proportional(13.5);
    let text_color = if primary { pal().on_primary } else { pal().on };
    let text_w = ui
        .ctx()
        .fonts_mut(|f| f.layout_no_wrap(text.to_string(), font.clone(), text_color).size().x);
    let w = if full {
        ui.available_width()
    } else {
        (text_w + 16.0 + 6.0 + 20.0).max(60.0)
    };
    let (rect, resp) = ui.allocate_exact_size(Vec2::new(w, 28.0), Sense::click());
    let fill = if primary {
        if resp.hovered() { pal().primary.linear_multiply(0.88) } else { pal().primary }
    } else if resp.hovered() {
        pal().highest
    } else {
        pal().high
    };
    let corner = CornerRadius::same(6);
    ui.painter().rect_filled(rect, corner, fill);
    if !primary {
        ui.painter().rect_stroke(rect, corner, Stroke::new(1.0, pal().outline_var), StrokeKind::Inside);
    }
    let group_w = 16.0 + 6.0 + text_w;
    let start_x = rect.center().x - group_w * 0.5;
    let icon_rect = Rect::from_center_size(Pos2::new(start_x + 8.0, rect.center().y), Vec2::splat(16.0));
    paint_icon(ui.painter(), icon_rect, icon, text_color);
    ui.painter().text(
        Pos2::new(start_x + 22.0, rect.center().y),
        Align2::LEFT_CENTER,
        text,
        font,
        text_color,
    );
    resp.on_hover_cursor(egui::CursorIcon::PointingHand)
}

