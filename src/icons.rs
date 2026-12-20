//! UI icons rendered from SVG path data in `icon_svg.rs`. The paths come from
//! the icon sprite in `mock/ui-mock.html` (Iconoir) and a few more Iconoir
//! icons, so the app uses the same icon library as the mock.

use crate::ui::pal;
use eframe::egui::{self, Align2, Color32, CornerRadius, FontId, Pos2, Rect, Response, Sense, Stroke, Ui, Vec2};
use std::sync::OnceLock;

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
    SidebarLeftClose,
    SidebarLeftOpen,
    SidebarRightClose,
    SidebarRightOpen,
    Ellipsis,
    Folder,
    Import,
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
    Bookmark,
    ChevronLeft,
    ChevronRight,
}

const ICON_COUNT: usize = 37;
static CACHE: [OnceLock<Vec<Subpath>>; ICON_COUNT] = [const { OnceLock::new() }; ICON_COUNT];

/// One SVG subpath, flattened to points in the 24x24 view box.
struct Subpath {
    pts: Vec<Pos2>,
    closed: bool,
    /// A zero-length segment such as "M12 7.51L12.01 7.49889": a round-capped dot.
    dot: bool,
}

fn subpaths(icon: Icon) -> &'static [Subpath] {
    let slot = &CACHE[icon as usize];
    slot.get_or_init(|| {
        let mut out = Vec::new();
        for d in crate::icon_svg::paths(icon) {
            flatten_path(d, &mut out);
        }
        out
    })
}

fn finish(pts: &mut Vec<Pos2>, closed: bool, out: &mut Vec<Subpath>) {
    if pts.is_empty() {
        return;
    }
    let mut len = 0.0f32;
    for w in pts.windows(2) {
        len += w[0].distance(w[1]);
    }
    out.push(Subpath { pts: std::mem::take(pts), closed, dot: len < 0.15 });
}

/// Flatten an SVG path with the commands used by the icon set: M, L, H, V, C, Z.
fn flatten_path(d: &str, out: &mut Vec<Subpath>) {
    let b = d.as_bytes();
    let mut i = 0usize;
    let mut cmd = ' ';
    let mut cur = Pos2::ZERO;
    let mut start = Pos2::ZERO;
    let mut pts: Vec<Pos2> = Vec::new();

    let skip = |i: &mut usize| {
        while *i < b.len() && matches!(b[*i], b' ' | b',' | b'\n' | b'\r' | b'\t') {
            *i += 1;
        }
    };
    let read_num = |i: &mut usize| -> Option<f32> {
        skip(i);
        let s = *i;
        if *i < b.len() && (b[*i] == b'-' || b[*i] == b'+') {
            *i += 1;
        }
        while *i < b.len() && (b[*i].is_ascii_digit() || b[*i] == b'.') {
            *i += 1;
        }
        if *i == s {
            return None;
        }
        std::str::from_utf8(&b[s..*i]).ok()?.parse().ok()
    };

    loop {
        skip(&mut i);
        if i >= b.len() {
            break;
        }
        if b[i].is_ascii_alphabetic() {
            cmd = b[i] as char;
            i += 1;
            if cmd == 'Z' || cmd == 'z' {
                finish(&mut pts, true, out);
                cur = start;
                continue;
            }
        }
        match cmd {
            'M' => {
                let (Some(x), Some(y)) = (read_num(&mut i), read_num(&mut i)) else { break };
                finish(&mut pts, false, out);
                cur = Pos2::new(x, y);
                start = cur;
                pts.push(cur);
                // Further coordinate pairs after M are line-to commands.
                cmd = 'L';
            }
            'L' => {
                let (Some(x), Some(y)) = (read_num(&mut i), read_num(&mut i)) else { break };
                cur = Pos2::new(x, y);
                pts.push(cur);
            }
            'H' => {
                let Some(x) = read_num(&mut i) else { break };
                cur.x = x;
                pts.push(cur);
            }
            'V' => {
                let Some(y) = read_num(&mut i) else { break };
                cur.y = y;
                pts.push(cur);
            }
            'C' => {
                let (Some(x1), Some(y1), Some(x2), Some(y2), Some(x), Some(y)) = (
                    read_num(&mut i),
                    read_num(&mut i),
                    read_num(&mut i),
                    read_num(&mut i),
                    read_num(&mut i),
                    read_num(&mut i),
                ) else {
                    break;
                };
                let p0 = cur;
                let p1 = Pos2::new(x1, y1);
                let p2 = Pos2::new(x2, y2);
                let p3 = Pos2::new(x, y);
                const STEPS: usize = 16;
                for step in 1..=STEPS {
                    let t = step as f32 / STEPS as f32;
                    let u = 1.0 - t;
                    let w0 = u * u * u;
                    let w1 = 3.0 * u * u * t;
                    let w2 = 3.0 * u * t * t;
                    let w3 = t * t * t;
                    pts.push(Pos2::new(
                        p0.x * w0 + p1.x * w1 + p2.x * w2 + p3.x * w3,
                        p0.y * w0 + p1.y * w1 + p2.y * w2 + p3.y * w3,
                    ));
                }
                cur = p3;
            }
            _ => {
                // Unknown command: skip one number so the loop cannot spin.
                if read_num(&mut i).is_none() {
                    i += 1;
                }
            }
        }
    }
    finish(&mut pts, false, out);
}

/// Paint `icon` centred in `rect` using `color`.
pub fn paint_icon(painter: &egui::Painter, rect: Rect, icon: Icon, color: Color32) {
    let side = rect.width().min(rect.height());
    let scale = side / 24.0;
    let ox = rect.center().x - 12.0 * scale;
    let oy = rect.center().y - 12.0 * scale;
    // The mock's .ic rule: 1.5 stroke in a 24x24 view box, round caps and joins.
    let width = (1.5 * scale).clamp(1.0, 2.2);
    let stroke = Stroke::new(width, color);
    let cap = width * 0.5;
    let map = |p: &Pos2| Pos2::new(ox + p.x * scale, oy + p.y * scale);
    for sp in subpaths(icon) {
        if sp.dot {
            painter.circle_filled(map(&sp.pts[0]), cap.max(0.55), color);
        } else if sp.closed {
            // Closed outlines are drawn as open polylines with a round cap at the seam:
            // egui's closed-line miter join explodes on sharp cusps (e.g. the Robot star).
            let mut pts: Vec<Pos2> = sp.pts.iter().map(map).collect();
            pts.dedup_by(|a, b| a.distance(*b) < 0.01);
            if pts.len() >= 2 {
                if pts[0].distance(*pts.last().unwrap()) > 0.01 {
                    pts.push(pts[0]);
                }
                painter.circle_filled(pts[0], cap, color);
                painter.add(egui::Shape::line(pts, stroke));
            }
        } else {
            let pts: Vec<Pos2> = sp.pts.iter().map(map).collect();
            if let (Some(first), Some(last)) = (pts.first(), pts.last()) {
                // Round line caps, as stroke-linecap="round" in the SVG.
                painter.circle_filled(*first, cap, color);
                painter.circle_filled(*last, cap, color);
            }
            painter.add(egui::Shape::line(pts, stroke));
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
    icon_button_badged(ui, icon, size, tooltip, active, None)
}

/// Icon button with an optional count badge in the top-right corner.
pub fn icon_button_badged(
    ui: &mut Ui,
    icon: Icon,
    size: impl IconSize,
    tooltip: &str,
    active: bool,
    badge: Option<&str>,
) -> Response {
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
    if let Some(txt) = badge {
        let font = FontId::proportional(10.0);
        let tw = ui
            .ctx()
            .fonts_mut(|f| f.layout_no_wrap(txt.to_string(), font.clone(), pal().on_primary).size().x);
        let w = (tw + 8.0).max(15.0);
        let r = Rect::from_min_size(Pos2::new(rect.right() - w - 1.0, rect.top() + 1.0), Vec2::new(w, 14.0));
        ui.painter().rect_filled(r, CornerRadius::same(7), pal().tertiary);
        ui.painter().text(r.center(), Align2::CENTER_CENTER, txt, font, pal().on_primary);
    }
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
    icon_text_button_with(ui, icon, text, primary, full, 13.5, 28.0, 16.0, 6.0, 8.0, 60.0)
}

/// Compact pill/button for dense status rows: small font, low height.
pub fn icon_text_button_small(ui: &mut Ui, icon: Icon, text: &str, primary: bool) -> Response {
    icon_text_button_with(ui, icon, text, primary, false, 11.5, 22.0, 12.0, 4.0, 6.0, 0.0)
}

#[allow(clippy::too_many_arguments)]
fn icon_text_button_with(
    ui: &mut Ui,
    icon: Icon,
    text: &str,
    primary: bool,
    full: bool,
    font_size: f32,
    height: f32,
    icon_size: f32,
    gap: f32,
    pad_x: f32,
    min_w: f32,
) -> Response {
    let font = FontId::proportional(font_size);
    let text_color = if primary { pal().on_primary } else { pal().on };
    let text_w = ui
        .ctx()
        .fonts_mut(|f| f.layout_no_wrap(text.to_string(), font.clone(), text_color).size().x);
    let w = if full {
        ui.available_width()
    } else {
        (text_w + icon_size + gap + pad_x * 2.0).max(min_w)
    };
    let (rect, resp) = ui.allocate_exact_size(Vec2::new(w, height), Sense::click());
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
        ui.painter().rect_stroke(rect, corner, Stroke::new(1.0, pal().outline_var), egui::StrokeKind::Inside);
    }
    let group_w = icon_size + gap + text_w;
    let start_x = rect.center().x - group_w * 0.5;
    let icon_rect = Rect::from_center_size(Pos2::new(start_x + icon_size * 0.5, rect.center().y), Vec2::splat(icon_size));
    paint_icon(ui.painter(), icon_rect, icon, text_color);
    ui.painter().text(
        Pos2::new(start_x + icon_size + gap, rect.center().y),
        Align2::LEFT_CENTER,
        text,
        font,
        text_color,
    );
    resp.on_hover_cursor(egui::CursorIcon::PointingHand)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_icon_has_paths_that_flatten() {
        for icon in [
            Icon::Close,
            Icon::Gear,
            Icon::Plus,
            Icon::Search,
            Icon::Pause,
            Icon::Play,
            Icon::Stop,
            Icon::Folders,
            Icon::Robot,
            Icon::Shield,
            Icon::Pulse,
            Icon::Terminal,
            Icon::SidebarLeftClose,
            Icon::SidebarLeftOpen,
            Icon::SidebarRightClose,
            Icon::SidebarRightOpen,
            Icon::ChevronLeft,
            Icon::ChevronRight,
            Icon::Ellipsis,
            Icon::Folder,
            Icon::Import,
            Icon::ChevronUp,
            Icon::ChevronDown,
            Icon::Lock,
            Icon::Eye,
            Icon::Keyboard,
            Icon::Bolt,
            Icon::Palette,
            Icon::Computer,
            Icon::VideoCamera,
            Icon::Link,
            Icon::InfoCircle,
            Icon::SunLight,
            Icon::HalfMoon,
            Icon::ArrowLeft,
            Icon::Bookmark,
        ] {
            let sp = subpaths(icon);
            assert!(!sp.is_empty(), "{icon:?} has no subpaths");
            for s in sp {
                assert!(s.pts.iter().all(|p| p.x >= -1.0 && p.x <= 25.0 && p.y >= -1.0 && p.y <= 25.0), "{icon:?} point outside 24x24 box");
            }
        }
    }

    #[test]
    fn zero_length_segments_become_dots() {
        let mut out = Vec::new();
        flatten_path("M12 7.51L12.01 7.49889", &mut out);
        assert_eq!(out.len(), 1);
        assert!(out[0].dot);
        let mut out = Vec::new();
        flatten_path("M6 12H12M18 12H12M12 12V6M12 12V18", &mut out);
        assert_eq!(out.len(), 4);
        assert!(out.iter().all(|s| !s.dot && !s.closed));
    }

    #[test]
    fn cubic_and_closed_paths_flatten() {
        let mut out = Vec::new();
        flatten_path("M2 12C2 6.48 6.48 2 12 2H22V22H2Z", &mut out);
        assert_eq!(out.len(), 1);
        assert!(out[0].closed);
        // 16 samples for the curve plus the straight edges.
        assert!(out[0].pts.len() >= 18);
    }
}
