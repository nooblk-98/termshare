//! Line-drawing and block characters, painted to fill their cell. Fonts leave gaps
//! between rows as soon as there is extra line spacing.

use eframe::egui::{Color32, Painter, Pos2, Rect, Shape, Stroke, Vec2};

/// Weight of the line towards each side: up, right, down, left. 1 light, 2 heavy, 3 double.
fn arms(c: char) -> Option<[u8; 4]> {
    Some(match c {
        '─' => [0, 1, 0, 1],
        '━' => [0, 2, 0, 2],
        '│' => [1, 0, 1, 0],
        '┃' => [2, 0, 2, 0],
        '┌' | '╭' => [0, 1, 1, 0],
        '┐' | '╮' => [0, 0, 1, 1],
        '└' | '╰' => [1, 1, 0, 0],
        '┘' | '╯' => [1, 0, 0, 1],
        '├' => [1, 1, 1, 0],
        '┤' => [1, 0, 1, 1],
        '┬' => [0, 1, 1, 1],
        '┴' => [1, 1, 0, 1],
        '┼' => [1, 1, 1, 1],
        '┏' => [0, 2, 2, 0],
        '┓' => [0, 0, 2, 2],
        '┗' => [2, 2, 0, 0],
        '┛' => [2, 0, 0, 2],
        '┣' => [2, 2, 2, 0],
        '┫' => [2, 0, 2, 2],
        '┳' => [0, 2, 2, 2],
        '┻' => [2, 2, 0, 2],
        '╋' => [2, 2, 2, 2],
        '═' => [0, 3, 0, 3],
        '║' => [3, 0, 3, 0],
        '╔' => [0, 3, 3, 0],
        '╗' => [0, 0, 3, 3],
        '╚' => [3, 3, 0, 0],
        '╝' => [3, 0, 0, 3],
        '╠' => [3, 3, 3, 0],
        '╣' => [3, 0, 3, 3],
        '╦' => [0, 3, 3, 3],
        '╩' => [3, 3, 0, 3],
        '╬' => [3, 3, 3, 3],
        '╴' => [0, 0, 0, 1],
        '╵' => [1, 0, 0, 0],
        '╶' => [0, 1, 0, 0],
        '╷' => [0, 0, 1, 0],
        _ => return None,
    })
}

/// Filled part of a block element as left, top, right, bottom in eighths of the cell.
fn block(c: char) -> Option<[u8; 4]> {
    let n = c as u32;
    Some(match n {
        0x2580 => [0, 0, 8, 4],
        0x2581..=0x2588 => [0, 8 - (n - 0x2580) as u8, 8, 8],
        0x2589..=0x258F => [0, 0, 8 - (n - 0x2588) as u8, 8],
        0x2590 => [4, 0, 8, 8],
        0x2594 => [0, 0, 8, 1],
        0x2595 => [7, 0, 8, 8],
        _ => return None,
    })
}

/// Paint `c` into `cell`. Returns false when the font should draw it.
pub(super) fn paint(p: &Painter, cell: Rect, c: char, fg: Color32, bg: Color32) -> bool {
    if !('\u{2500}'..='\u{259F}').contains(&c) {
        return false;
    }
    if let Some(e) = block(c) {
        let at = |x: u8, y: u8| cell.min + Vec2::new(cell.width() * x as f32 / 8.0, cell.height() * y as f32 / 8.0);
        p.rect_filled(Rect::from_min_max(at(e[0], e[1]), at(e[2], e[3])), 0.0, fg);
        return true;
    }
    if let Some(k) = match c {
        '░' => Some(0.25),
        '▒' => Some(0.5),
        '▓' => Some(0.75),
        _ => None,
    } {
        p.rect_filled(cell, 0.0, crate::theme::mix(bg, fg, k));
        return true;
    }
    let Some(a) = arms(c) else { return false };
    let m = Pos2::new(cell.center().x.round(), cell.center().y.round());
    if matches!(c, '╭' | '╮' | '╯' | '╰') {
        let dx = if a[1] > 0 { 1.0 } else { -1.0 };
        let dy = if a[2] > 0 { 1.0 } else { -1.0 };
        let r = cell.width().min(cell.height()) / 2.0;
        let side = Pos2::new(if dx > 0.0 { cell.right() } else { cell.left() }, m.y);
        let end = Pos2::new(m.x, if dy > 0.0 { cell.bottom() } else { cell.top() });
        let mut pts = vec![side];
        for i in 0..=6 {
            let t = i as f32 / 6.0;
            let (p0, p2) = (Pos2::new(m.x + dx * r, m.y), Pos2::new(m.x, m.y + dy * r));
            let u = 1.0 - t;
            pts.push(Pos2::new(p0.x * u * u + m.x * 2.0 * u * t + p2.x * t * t, p0.y * u * u + m.y * 2.0 * u * t + p2.y * t * t));
        }
        pts.push(end);
        p.add(Shape::line(pts, Stroke::new(1.2, fg)));
        return true;
    }
    let ends = [Pos2::new(m.x, cell.top()), Pos2::new(cell.right(), m.y), Pos2::new(m.x, cell.bottom()), Pos2::new(cell.left(), m.y)];
    for (i, weight) in a.into_iter().enumerate() {
        let across = if i % 2 == 0 { Vec2::X } else { Vec2::Y };
        // A little past the middle, so corners close.
        let (width, offsets): (f32, &[f32]) = match weight {
            0 => continue,
            1 => (1.2, &[0.0]),
            2 => (2.6, &[0.0]),
            _ => (1.0, &[-1.5, 1.5]),
        };
        let back = (m - ends[i]).normalized() * if weight == 3 { 2.0 } else { width / 2.0 };
        for o in offsets {
            p.line_segment([m + back + across * *o, ends[i] + across * *o], Stroke::new(width, fg));
        }
    }
    true
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn neighbours_meet_and_blocks_fill() {
        // A line leaving a cell to the right enters the next one from the left.
        for (l, r) in [('┌', '─'), ('├', '┤'), ('╔', '═'), ('━', '┓')] {
            assert_eq!(arms(l).unwrap()[1], arms(r).unwrap()[3], "{l}{r}");
        }
        assert_eq!(block('█'), Some([0, 0, 8, 8]));
        assert_eq!(block('▄'), Some([0, 4, 8, 8]));
        assert_eq!(block('▌'), Some([0, 0, 4, 8]));
        assert!(arms('a').is_none() && block('a').is_none());
    }
}
