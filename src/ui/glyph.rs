//! Line icons of the redesign, drawn from SVG path data, and the path reader behind them.

use crate::theme::t;
use eframe::egui::{Color32, Painter, Pos2, Rect, Shape, Stroke, Vec2};

/// One icon: SVG paths in a square view box.
pub struct Glyph {
    view: f32,
    stroke: f32,
    paths: &'static [&'static str],
}

const fn g(view: f32, stroke: f32, paths: &'static [&'static str]) -> Glyph {
    Glyph { view, stroke, paths }
}

// ---- navigation rail (18 unit view box) ----
pub static SESSIONS: Glyph = g(18.0, 1.5, &["M3.5 5l4 4-4 4M9.5 13.5h5"]);
pub static HOSTS: Glyph = g(
    18.0,
    1.5,
    &[
        "M4 3h10a1.5 1.5 0 0 1 1.5 1.5v2a1.5 1.5 0 0 1-1.5 1.5h-10a1.5 1.5 0 0 1-1.5-1.5v-2a1.5 1.5 0 0 1 1.5-1.5z",
        "M4 10h10a1.5 1.5 0 0 1 1.5 1.5v2a1.5 1.5 0 0 1-1.5 1.5h-10a1.5 1.5 0 0 1-1.5-1.5v-2a1.5 1.5 0 0 1 1.5-1.5z",
        "M5.5 5.5h.01M5.5 12.5h.01",
    ],
);
pub static SHIELD: Glyph = g(18.0, 1.5, &["M9 2l5.5 2v4.5c0 3.5-2.3 6-5.5 7.5-3.2-1.5-5.5-4-5.5-7.5V4z", "M6.7 9l1.7 1.7 3-3.2"]);
pub static ACTIVITY: Glyph = g(18.0, 1.5, &["M3 4.5h12M3 9h12M3 13.5h7"]);
pub static SETTINGS: Glyph = g(
    18.0,
    1.5,
    &[
        "M2.5 5h7M13.5 5h2M2.5 13h2M8.5 13h7",
        "M9.5 5a2 2 0 1 0 4 0a2 2 0 1 0-4 0z",
        "M4.5 13a2 2 0 1 0 4 0a2 2 0 1 0-4 0z",
    ],
);

// ---- window buttons (10 unit view box) ----
pub static CLOSE: Glyph = g(10.0, 1.2, &["M1 1l8 8M9 1l-8 8"]);
pub static MINIMISE: Glyph = g(10.0, 1.0, &["M0 5.5h10"]);
pub static MAXIMISE: Glyph = g(10.0, 1.0, &["M1.5 .5h7a1 1 0 0 1 1 1v7a1 1 0 0 1-1 1h-7a1 1 0 0 1-1-1v-7a1 1 0 0 1 1-1z"]);
pub static RESTORE: Glyph = g(10.0, 1.0, &["M1.5 2.5h5a1 1 0 0 1 1 1v5a1 1 0 0 1-1 1h-5a1 1 0 0 1-1-1v-5a1 1 0 0 1 1-1z", "M2.9 2.4v-.9a1 1 0 0 1 1-1h4.6a1 1 0 0 1 1 1v4.6a1 1 0 0 1-1 1h-.9"]);
pub static PAUSE: Glyph = g(10.0, 2.4, &["M2.6 2v6M7.4 2v6"]);
pub static CHEVRON: Glyph = g(10.0, 1.5, &["M3.5 2l3 3-3 3"]);
pub static CHEVRON_DOWN: Glyph = g(10.0, 1.5, &["M2 3.5l3 3 3-3"]);

// ---- toolbar (14 to 16 unit view boxes) ----
pub static PLUS: Glyph = g(14.0, 1.5, &["M7 2v10M2 7h10"]);
pub static LEFT_BAR: Glyph = g(16.0, 1.4, &["M3.7 2.7h8.6a2 2 0 0 1 2 2v6.6a2 2 0 0 1-2 2h-8.6a2 2 0 0 1-2-2v-6.6a2 2 0 0 1 2-2z", "M6 3v10"]);
pub static RIGHT_BAR: Glyph = g(16.0, 1.4, &["M3.7 2.7h8.6a2 2 0 0 1 2 2v6.6a2 2 0 0 1-2 2h-8.6a2 2 0 0 1-2-2v-6.6a2 2 0 0 1 2-2z", "M10 3v10"]);
pub static SEARCH: Glyph = g(15.0, 1.4, &["M2.3 6.5a4.2 4.2 0 1 0 8.4 0a4.2 4.2 0 1 0-8.4 0z", "M9.8 9.8L13 13"]);
pub static SPLIT: Glyph = g(15.0, 1.4, &["M3.5 2h8a2 2 0 0 1 2 2v7a2 2 0 0 1-2 2h-8a2 2 0 0 1-2-2v-7a2 2 0 0 1 2-2z", "M7.5 2v11"]);
pub static COPY: Glyph = g(
    16.0,
    1.4,
    &["M7 5.5h5a1.5 1.5 0 0 1 1.5 1.5v5a1.5 1.5 0 0 1 -1.5 1.5h-5a1.5 1.5 0 0 1 -1.5 -1.5v-5a1.5 1.5 0 0 1 1.5 -1.5z", "M10.5 5.5V4A1.5 1.5 0 0 0 9 2.5H4A1.5 1.5 0 0 0 2.5 4v5A1.5 1.5 0 0 0 4 10.5h1.5"],
);
pub static NEW_FOLDER: Glyph = g(16.0, 1.3, &["M1.7 12.5v-9h4l1.5 2h7.1v7z", "M8 7.2v3.6M6.2 9h3.6"]);
pub static MORE: Glyph = g(16.0, 2.0, &["M3.5 8h.01M8 8h.01M12.5 8h.01"]);
pub static CHECK: Glyph = g(16.0, 1.6, &["M3 8.5l3.2 3.2L13 5"]);
pub static UP: Glyph = g(16.0, 1.5, &["M4 10l4-4 4 4"]);
pub static DOWN: Glyph = g(16.0, 1.5, &["M4 6l4 4 4-4"]);
pub static GRIP: Glyph = g(16.0, 1.8, &["M6 4h.01M10 4h.01M6 8h.01M10 8h.01M6 12h.01M10 12h.01"]);
pub static TRASH: Glyph = g(16.0, 1.4, &["M2.8 4.2h10.4M6 4V2.6h4V4M4.2 4.4l.6 9h6.4l.6-9M6.8 7v4M9.2 7v4"]);
pub static EDIT: Glyph = g(16.0, 1.4, &["M10.8 2.7l2.5 2.5L5.6 12.9l-3.2.7.7-3.2z"]);
pub static KEY: Glyph = g(16.0, 1.4, &["M2.2 10.6a2.9 2.9 0 1 0 5.8 0a2.9 2.9 0 1 0-5.8 0z", "M7.2 8.6L13.4 2.5M11 4.9l2 2M9.2 6.7l1.3 1.3"]);
pub static LOCK: Glyph = g(16.0, 1.4, &["M4 7.2h8a1 1 0 0 1 1 1v4.6a1 1 0 0 1-1 1h-8a1 1 0 0 1-1-1v-4.6a1 1 0 0 1 1-1z", "M5.2 7V5a2.8 2.8 0 0 1 5.6 0v2"]);

// ---- hosts and folders (16 unit view box) ----
pub static FOLDER: Glyph = g(16.0, 1.4, &["M1.7 12.8V3.5h4l1.5 2h7.1v7.3z"]);
pub static SERVER: Glyph = g(
    16.0,
    1.4,
    &[
        "M3.5 2.5h9a1.5 1.5 0 0 1 1.5 1.5v1.5a1.5 1.5 0 0 1 -1.5 1.5h-9a1.5 1.5 0 0 1 -1.5 -1.5v-1.5a1.5 1.5 0 0 1 1.5 -1.5z",
        "M3.5 9h9a1.5 1.5 0 0 1 1.5 1.5v1.5a1.5 1.5 0 0 1 -1.5 1.5h-9a1.5 1.5 0 0 1 -1.5 -1.5v-1.5a1.5 1.5 0 0 1 1.5 -1.5z",
        "M4.7 4.8h.01M4.7 11.3h.01",
    ],
);
pub static DATABASE: Glyph = g(
    16.0,
    1.4,
    &["M3 3.8a5 1.9 0 1 0 10 0a5 1.9 0 1 0-10 0z", "M3 3.8v8.4c0 1 2.2 1.9 5 1.9s5-.9 5-1.9V3.8", "M3 8c0 1 2.2 1.9 5 1.9S13 9 13 8"],
);
pub static LAYERS: Glyph = g(16.0, 1.4, &["M8 2l6 3-6 3-6-3z", "M2 8l6 3 6-3M2 11l6 3 6-3"]);
pub static CONTAINER: Glyph = g(16.0, 1.4, &["M8 1.8l5.5 3v6.4L8 14.2l-5.5-3V4.8z", "M2.5 4.8L8 8l5.5-3.2M8 8v6.2"]);
pub static HOME: Glyph = g(16.0, 1.4, &["M2.5 7.5L8 3l5.5 4.5M4 6.5V13h8V6.5"]);
pub static GLOBE: Glyph = g(
    16.0,
    1.4,
    &["M2.2 8a5.8 5.8 0 1 0 11.6 0a5.8 5.8 0 1 0 -11.6 0z", "M2.2 8h11.6", "M8 2.2c2 1.8 2.5 3.7 2.5 5.8S10 12 8 13.8M8 2.2C6 4 5.5 5.9 5.5 8S6 12 8 13.8"],
);

pub fn of_kind(kind: crate::library::HostKind) -> &'static Glyph {
    use crate::library::HostKind::*;
    match kind {
        Server => &SERVER,
        Database => &DATABASE,
        Layers => &LAYERS,
        Container => &CONTAINER,
        Home => &HOME,
        Web => &GLOBE,
    }
}

/// Draw a glyph `size` points wide, centred on `at`.
pub fn paint(p: &Painter, at: Pos2, size: f32, glyph: &Glyph, color: Color32) {
    paint_turned(p, at, size, glyph, color, 0.0);
}

/// Like [`paint`], turned clockwise by `angle` radians.
pub fn paint_turned(p: &Painter, at: Pos2, size: f32, glyph: &Glyph, color: Color32, angle: f32) {
    let k = size / glyph.view;
    let half = glyph.view / 2.0;
    let (sin, cos) = angle.sin_cos();
    let map = |q: Pos2| {
        let v = (q.to_vec2() - Vec2::splat(half)) * k;
        at + Vec2::new(v.x * cos - v.y * sin, v.x * sin + v.y * cos)
    };
    let width = (glyph.stroke * k).max(1.0);
    for d in glyph.paths {
        for line in flatten(d) {
            stroke_line(p, line.points.iter().map(|q| map(*q)).collect(), line.closed, Stroke::new(width, color));
        }
    }
}

/// A polyline with round caps and joins at its ends, as the SVG icons have.
pub fn stroke_line(p: &Painter, mut pts: Vec<Pos2>, closed: bool, stroke: Stroke) {
    pts.dedup_by(|a, b| a.distance(*b) < 0.01);
    if closed && pts.len() > 1 && pts[0].distance(pts[pts.len() - 1]) > 0.01 {
        pts.push(pts[0]);
    }
    let cap = stroke.width / 2.0;
    let (Some(first), Some(last)) = (pts.first().copied(), pts.last().copied()) else { return };
    if stroke.width > 1.2 {
        p.circle_filled(first, cap, stroke.color);
        p.circle_filled(last, cap, stroke.color);
    }
    if pts.len() > 1 {
        p.add(Shape::line(pts, stroke));
    }
}

/// One subpath as points.
#[derive(Clone, Debug, PartialEq)]
pub struct Line {
    pub points: Vec<Pos2>,
    pub closed: bool,
}

/// Read SVG path data into polylines. Supports M L H V C S Q A Z, absolute and relative.
pub fn flatten(d: &str) -> Vec<Line> {
    let b = d.as_bytes();
    let mut i = 0usize;
    let mut out: Vec<Line> = vec![];
    let mut pts: Vec<Pos2> = vec![];
    let (mut cur, mut start) = (Pos2::ZERO, Pos2::ZERO);
    let mut last_ctrl: Option<Pos2> = None;
    let mut cmd = b' ';

    fn skip(b: &[u8], i: &mut usize) {
        while *i < b.len() && matches!(b[*i], b' ' | b',' | b'\n' | b'\r' | b'\t') {
            *i += 1;
        }
    }
    fn num(b: &[u8], i: &mut usize) -> Option<f32> {
        skip(b, i);
        let s = *i;
        if *i < b.len() && matches!(b[*i], b'-' | b'+') {
            *i += 1;
        }
        let mut dot = false;
        while *i < b.len() && (b[*i].is_ascii_digit() || (b[*i] == b'.' && !dot)) {
            dot |= b[*i] == b'.';
            *i += 1;
        }
        std::str::from_utf8(&b[s..*i]).ok()?.parse().ok()
    }
    // Arc flags are single digits and may be written without a separator.
    fn flag(b: &[u8], i: &mut usize) -> Option<bool> {
        skip(b, i);
        let v = b.get(*i).filter(|c| matches!(c, b'0' | b'1')).map(|c| *c == b'1');
        *i += 1;
        v
    }
    fn cubic(pts: &mut Vec<Pos2>, p0: Pos2, p1: Pos2, p2: Pos2, p3: Pos2) {
        const N: usize = 14;
        for s in 1..=N {
            let k = s as f32 / N as f32;
            let u = 1.0 - k;
            let (a, c, d, e) = (u * u * u, 3.0 * u * u * k, 3.0 * u * k * k, k * k * k);
            pts.push(Pos2::new(p0.x * a + p1.x * c + p2.x * d + p3.x * e, p0.y * a + p1.y * c + p2.y * d + p3.y * e));
        }
    }

    loop {
        skip(b, &mut i);
        if i >= b.len() {
            break;
        }
        if b[i].is_ascii_alphabetic() {
            cmd = b[i];
            i += 1;
            if matches!(cmd, b'Z' | b'z') {
                if !pts.is_empty() {
                    out.push(Line { points: std::mem::take(&mut pts), closed: true });
                }
                cur = start;
                last_ctrl = None;
                continue;
            }
        }
        let rel = cmd.is_ascii_lowercase();
        let base = if rel { cur.to_vec2() } else { Vec2::ZERO };
        if pts.is_empty() && !matches!(cmd, b'M' | b'm') {
            pts.push(cur);
        }
        let mut point = |i: &mut usize| Some(Pos2::new(num(b, i)?, num(b, i)?) + base);
        let mut ctrl = None;
        let done = match cmd.to_ascii_uppercase() {
            b'M' => point(&mut i).map(|p| {
                if !pts.is_empty() {
                    out.push(Line { points: std::mem::take(&mut pts), closed: false });
                }
                pts.push(p);
                start = p;
                cmd = if rel { b'l' } else { b'L' };
                p
            }),
            b'L' => point(&mut i).inspect(|p| pts.push(*p)),
            b'H' => num(b, &mut i).map(|x| Pos2::new(x + base.x, cur.y)).inspect(|p| pts.push(*p)),
            b'V' => num(b, &mut i).map(|y| Pos2::new(cur.x, y + base.y)).inspect(|p| pts.push(*p)),
            b'C' => (|| {
                let (p1, p2, p3) = (point(&mut i)?, point(&mut i)?, point(&mut i)?);
                cubic(&mut pts, cur, p1, p2, p3);
                ctrl = Some(p2);
                Some(p3)
            })(),
            b'S' => (|| {
                let (p2, p3) = (point(&mut i)?, point(&mut i)?);
                let p1 = last_ctrl.map_or(cur, |c| cur + (cur - c));
                cubic(&mut pts, cur, p1, p2, p3);
                ctrl = Some(p2);
                Some(p3)
            })(),
            b'Q' => (|| {
                let (q, p3) = (point(&mut i)?, point(&mut i)?);
                cubic(&mut pts, cur, cur + (q - cur) * (2.0 / 3.0), p3 + (q - p3) * (2.0 / 3.0), p3);
                Some(p3)
            })(),
            b'A' => (|| {
                let (rx, ry, turn) = (num(b, &mut i)?, num(b, &mut i)?, num(b, &mut i)?);
                let (large, sweep) = (flag(b, &mut i)?, flag(b, &mut i)?);
                let end = point(&mut i)?;
                arc(&mut pts, cur, rx, ry, turn.to_radians(), large, sweep, end);
                Some(end)
            })(),
            _ => None,
        };
        let Some(p) = done else { break };
        cur = p;
        last_ctrl = ctrl;
    }
    if !pts.is_empty() {
        out.push(Line { points: pts, closed: false });
    }
    out
}

/// SVG elliptical arc (endpoint form) as line segments.
#[allow(clippy::too_many_arguments)]
fn arc(pts: &mut Vec<Pos2>, from: Pos2, rx: f32, ry: f32, turn: f32, large: bool, sweep: bool, to: Pos2) {
    let (mut rx, mut ry) = (rx.abs(), ry.abs());
    if rx < 1e-6 || ry < 1e-6 || from == to {
        pts.push(to);
        return;
    }
    let (sin, cos) = turn.sin_cos();
    let d = (from - to) / 2.0;
    let (x, y) = (cos * d.x + sin * d.y, -sin * d.x + cos * d.y);
    let scale = (x / rx).powi(2) + (y / ry).powi(2);
    if scale > 1.0 {
        rx *= scale.sqrt();
        ry *= scale.sqrt();
    }
    let top = (rx * ry).powi(2) - (rx * y).powi(2) - (ry * x).powi(2);
    let low = (rx * y).powi(2) + (ry * x).powi(2);
    let k = (top / low).max(0.0).sqrt() * if large == sweep { -1.0 } else { 1.0 };
    let (cx, cy) = (k * rx * y / ry, -k * ry * x / rx);
    let mid = from + (to - from) / 2.0;
    let center = Pos2::new(cos * cx - sin * cy + mid.x, sin * cx + cos * cy + mid.y);
    let a0 = ((y - cy) / ry).atan2((x - cx) / rx);
    let a1 = ((-y - cy) / ry).atan2((-x - cx) / rx);
    let mut span = a1 - a0;
    if sweep && span < 0.0 {
        span += std::f32::consts::TAU;
    } else if !sweep && span > 0.0 {
        span -= std::f32::consts::TAU;
    }
    let steps = ((span.abs() / 0.26).ceil() as usize).max(2);
    for s in 1..steps {
        let a = a0 + span * s as f32 / steps as f32;
        let (ex, ey) = (rx * a.cos(), ry * a.sin());
        pts.push(Pos2::new(center.x + cos * ex - sin * ey, center.y + sin * ex + cos * ey));
    }
    pts.push(to);
}

/// Small filled square that marks an agent.
pub fn agent_mark(p: &Painter, at: Pos2, size: f32) {
    p.rect_filled(Rect::from_center_size(at, Vec2::splat(size)), size * 0.25, t().agent);
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn paths_read_relative_commands_and_packed_numbers() {
        let l = flatten("M8 1.8l5.5 3v6.4L8 14.2l-5.5-3V4.8z");
        assert_eq!(l.len(), 1);
        assert!(l[0].closed);
        assert_eq!(l[0].points[1], Pos2::new(13.5, 4.8));
        assert_eq!(l[0].points[5], Pos2::new(2.5, 4.8));
        assert_eq!(flatten("M2 2h3.5.5")[0].points.last(), Some(&Pos2::new(6.0, 2.0)));
        assert_eq!(flatten("M1 1h2M5 5v1").len(), 2);
        assert!(flatten("").is_empty() && flatten("M1").is_empty());
    }

    #[test]
    fn arcs_stay_on_their_circle() {
        for d in ["M2 8a6 6 0 1 0 12 0a6 6 0 1 0-12 0z", "M2 8a6 6 0 1012 0a6 6 0 10-12 0z"] {
            let l = flatten(d);
            assert!(l[0].points.len() > 20);
            for p in &l[0].points {
                assert!((p.distance(Pos2::new(8.0, 8.0)) - 6.0).abs() < 0.01, "{d} {p:?}");
            }
        }
    }

    #[test]
    fn every_glyph_stays_inside_its_box() {
        for glyph in [
            &SESSIONS, &HOSTS, &SHIELD, &ACTIVITY, &SETTINGS, &CLOSE, &MINIMISE, &MAXIMISE, &RESTORE, &PAUSE, &CHEVRON, &CHEVRON_DOWN,
            &PLUS, &LEFT_BAR, &RIGHT_BAR, &SEARCH, &SPLIT, &COPY, &NEW_FOLDER, &MORE, &CHECK, &UP, &DOWN, &GRIP, &TRASH, &EDIT, &KEY, &LOCK,
            &FOLDER, &SERVER, &DATABASE, &LAYERS, &CONTAINER, &HOME, &GLOBE,
        ] {
            for d in glyph.paths {
                let lines = flatten(d);
                assert!(!lines.is_empty(), "{d}");
                for p in lines.iter().flat_map(|l| &l.points) {
                    assert!(p.x >= -0.01 && p.y >= -0.01 && p.x <= glyph.view + 0.01 && p.y <= glyph.view + 0.01, "{d} {p:?}");
                }
            }
        }
    }
}
