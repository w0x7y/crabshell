//! The frame: one shape that holds the bar, the screen border and every
//! drawer, so a drawer grows out of the edge with concave fillets.

use crate::theme::SURFACE;
use crabshell::prelude::*;

pub const BAR: f32 = 60.0;
pub const BORDER: f32 = 6.0;
/// Drawer corners and the fillets where a drawer meets the edge.
pub const RADIUS: f32 = 25.0;
/// The four corners of the wallpaper window.
pub const SCREEN_RADIUS: f32 = 12.0;

/// A drawer on one edge, `depth` measured from the screen edge.
#[derive(Clone, Copy, Debug, PartialEq, Default)]
pub struct Span {
  pub from: f32,
  pub to: f32,
  pub depth: f32,
}

#[derive(Clone, Copy, Debug, PartialEq, Default)]
pub struct Frame {
  pub width: f32,
  pub height: f32,
  pub top: Span,
  /// Width and depth of the drawer in the top-right corner.
  pub corner: (f32, f32),
  pub right: Span,
  pub bottom: Span,
  /// The switcher beside the bar, `depth` measured from the screen's left.
  pub left: Span,
  /// The bottom drawer's corners and fillets: the launcher's are larger.
  pub bottom_radius: f32,
}

impl Frame {
  /// The outline of the wallpaper the frame leaves open, clockwise, each
  /// corner with its drawer's radius.
  pub fn hole(&self) -> Vec<(Point, f32)> {
    let (w, h) = (self.width, self.height);
    let (l, t, r, b) = (BAR, BORDER, w - BORDER, h - BORDER);
    let mut p = vec![Point::new(l, t)];
    let s = self.top;
    if s.depth > t + 0.5 {
      p.extend([(s.from, t), (s.from, s.depth), (s.to, s.depth), (s.to, t)].map(pt));
    }
    let (cw, ch) = self.corner;
    if ch > t + 0.5 && cw > BORDER + 0.5 {
      p.extend([(w - cw, t), (w - cw, ch), (r, ch)].map(pt));
    } else {
      p.push(pt((r, t)));
    }
    let s = self.right;
    if s.depth > BORDER + 0.5 {
      p.extend(
        [
          (r, s.from),
          (w - s.depth, s.from),
          (w - s.depth, s.to),
          (r, s.to),
        ]
        .map(pt),
      );
    }
    p.push(pt((r, b)));
    let s = self.bottom;
    let bottom = p.len();
    if s.depth > BORDER + 0.5 {
      p.extend(
        [
          (s.to, b),
          (s.to, h - s.depth),
          (s.from, h - s.depth),
          (s.from, b),
        ]
        .map(pt),
      );
    }
    p.push(pt((l, b)));
    let s = self.left;
    if s.depth > BAR + 0.5 {
      p.extend([(l, s.to), (s.depth, s.to), (s.depth, s.from), (l, s.from)].map(pt));
    }
    let mut p: Vec<(Point, f32)> = p
      .into_iter()
      .enumerate()
      .map(|(i, q)| {
        let ours = (bottom..bottom + 4).contains(&i);
        (q, if ours { self.bottom_radius } else { RADIUS })
      })
      .collect();
    p.dedup_by(|a, b| (a.0.x - b.0.x).abs() < 0.01 && (a.0.y - b.0.y).abs() < 0.01);
    p
  }

  /// The input region: the bar, the border and the drawer boxes.
  pub fn region(&self) -> Region {
    let (w, h) = (self.width as i32, self.height as i32);
    let band = BORDER as u32;
    let mut region = Region::rect(0, 0, BAR as u32, h as u32)
      .union(Region::rect(0, 0, w as u32, band))
      .union(Region::rect(0, h - band as i32, w as u32, band))
      .union(Region::rect(w - band as i32, 0, band, h as u32));
    let mut add = |x: f32, y: f32, bw: f32, bh: f32| {
      if bw > 0.5 && bh > 0.5 {
        region = region.clone().union(Region::rect(
          x as i32,
          y as i32,
          bw.ceil() as u32,
          bh.ceil() as u32,
        ));
      }
    };
    add(
      self.top.from,
      0.0,
      self.top.to - self.top.from,
      self.top.depth,
    );
    add(
      self.width - self.corner.0,
      0.0,
      self.corner.0,
      self.corner.1,
    );
    add(
      self.width - self.right.depth,
      self.right.from,
      self.right.depth,
      self.right.to - self.right.from,
    );
    add(
      0.0,
      self.left.from,
      self.left.depth,
      self.left.to - self.left.from,
    );
    add(
      self.bottom.from,
      self.height - self.bottom.depth,
      self.bottom.to - self.bottom.from,
      self.bottom.depth,
    );
    region
  }
}

fn pt((x, y): (f32, f32)) -> Point {
  Point::new(x, y)
}

/// Paints the frame around `hole`, shadow first, on a screen of `size`.
pub fn paint(pen: &mut Pen, hole: &[(Point, f32)], size: (f32, f32)) {
  // A soft ink shadow where the paper overlaps the wallpaper: rings that
  // reach 1.25 to 9 px into the wallpaper and darken where they stack,
  // each filled between the outline and a copy inset into the hole.
  for (reach, alpha) in [(9.0, 6), (5.5, 9), (3.0, 12), (1.25, 16)] {
    let ring = trace(hole, size, 0.0)
      .append(&trace(hole, size, reach))
      .fill_rule(FillRule::EvenOdd);
    pen.fill(&ring, Color::rgba(0x2b, 0x1a, 0x16, alpha));
  }
  let outer = Path::rect(Rect::new(0.0, 0.0, size.0, size.1))
    .append(&trace(hole, size, 0.0))
    .fill_rule(FillRule::EvenOdd);
  pen.fill(&outer, SURFACE);
}

/// The hole as one closed, rounded outline, moved `inset` pixels into the
/// hole. The screen's corners take `SCREEN_RADIUS`, the drawers' their own,
/// both concentric when inset, and less where an edge is too short to hold
/// two full corners.
fn trace(points: &[(Point, f32)], (width, height): (f32, f32), inset: f32) -> Path {
  let (l, t, r, b) = (BAR, BORDER, width - BORDER, height - BORDER);
  let screen_corner = |p: Point| (p.x == l || p.x == r) && (p.y == t || p.y == b);
  let n = points.len();
  let unit = |a: Point, b: Point| {
    let d = ((b.x - a.x).powi(2) + (b.y - a.y).powi(2)).sqrt().max(0.01);
    ((b.x - a.x) / d, (b.y - a.y) / d)
  };
  // Each corner moved along its edges' inward normals, with its radius:
  // a corner the hole bulges out of (a left turn here) shrinks by the
  // inset and one it wraps around grows by it.
  let moved: Vec<(Point, f32)> = (0..n)
    .map(|i| {
      let (prev, (v, corner), next) = (points[(i + n - 1) % n].0, points[i], points[(i + 1) % n].0);
      let (din, dout) = (unit(prev, v), unit(v, next));
      let turn = din.0 * dout.1 - din.1 * dout.0;
      let base = if screen_corner(v) {
        SCREEN_RADIUS
      } else {
        corner
      };
      let radius = if turn > 0.0 {
        base - inset
      } else {
        base + inset
      };
      let p = Point::new(
        v.x + inset * (-din.1 - dout.1),
        v.y + inset * (din.0 + dout.0),
      );
      (p, radius.max(0.0))
    })
    .collect();
  Path::rounded_polygon_corners(&moved)
}

#[cfg(test)]
mod tests {
  use super::*;

  fn frame() -> Frame {
    Frame {
      width: 1920.0,
      height: 1080.0,
      ..Frame::default()
    }
  }

  #[test]
  fn closed_frame_is_a_rectangle() {
    let hole = frame().hole();
    assert_eq!(hole.len(), 4);
    assert_eq!((hole[0].0.x, hole[0].0.y), (BAR, BORDER));
    assert_eq!(
      (hole[2].0.x, hole[2].0.y),
      (1920.0 - BORDER, 1080.0 - BORDER)
    );
  }

  #[test]
  fn drawers_add_notches_in_order() {
    let mut f = frame();
    f.top = Span {
      from: 550.0,
      to: 1420.0,
      depth: 520.0,
    };
    f.right = Span {
      from: 285.0,
      to: 795.0,
      depth: 120.0,
    };
    f.bottom = Span {
      from: 670.0,
      to: 1300.0,
      depth: 604.0,
    };
    f.corner = (430.0, 200.0);
    f.bottom_radius = 40.0;
    let hole = f.hole();
    // 4 corners + 4 per edge drawer + 2 extra for the corner drawer.
    assert_eq!(hole.len(), 4 + 12 + 2);
    // The bottom drawer's four corners alone take its radius.
    let bottom: Vec<_> = hole.iter().filter(|c| c.1 == 40.0).map(|c| c.0).collect();
    assert_eq!(
      bottom,
      [
        (1300.0, 1074.0),
        (1300.0, 476.0),
        (670.0, 476.0),
        (670.0, 1074.0)
      ]
      .map(|(x, y)| Point::new(x, y))
    );
    // Every edge is axis-aligned, so each corner rounds cleanly.
    for i in 0..hole.len() {
      let (a, b) = (hole[i].0, hole[(i + 1) % hole.len()].0);
      assert!(a.x == b.x || a.y == b.y, "diagonal edge {a:?} -> {b:?}");
    }
  }

  #[test]
  fn switcher_notches_the_bar_side_last() {
    let f = Frame {
      left: Span {
        from: 400.0,
        to: 680.0,
        depth: BAR + 300.0,
      },
      ..frame()
    };
    let hole = f.hole();
    assert_eq!(hole.len(), 8);
    assert_eq!(hole[5].0, Point::new(BAR + 300.0, 680.0));
    assert_eq!(hole[6].0, Point::new(BAR + 300.0, 400.0));
  }

  #[test]
  fn shallow_drawer_is_ignored() {
    let mut f = frame();
    f.top = Span {
      from: 600.0,
      to: 900.0,
      depth: BORDER,
    };
    assert_eq!(f.hole().len(), 4);
  }
}
