//! Borders whose sides differ: in width, in color, or with a second color
//! on their inner half. Both renderers fill the same outlines, worked out
//! in buffer pixels from the box alone, so every tile cuts them alike.

use crabshell_ui::{Border, Color};

use super::{Corners, corner_points};

/// A border's width on each side in buffer pixels: top, right, bottom,
/// left.
pub(crate) type Sides = [f32; 4];

/// The box a border is drawn in, as `[left, top, right, bottom]` in buffer
/// pixels.
pub(crate) type Area = [f32; 4];

/// Whether `border` is one width and one color all round with no dash of
/// a side's own, which the plain ring draws, dashed by the style or not.
pub(crate) fn uniform(border: &Border) -> Option<Color> {
  let [top, right, bottom, left] = border.sides();
  let plain = top.inner.is_none() && top.dash.is_none();
  (top == right && top == bottom && top == left && plain).then_some(top.color)
}

/// `corners` inside a border `widths` wide: each corner's radius less the
/// wider of the two sides it joins.
pub(crate) fn inset_sides(corners: Corners, [top, right, bottom, left]: Sides) -> Corners {
  let [top_left, top_right, bottom_right, bottom_left] = corners;
  [
    top_left - top.max(left),
    top_right - top.max(right),
    bottom_right - bottom.max(right),
    bottom_left - bottom.max(left),
  ]
  .map(|radius| radius.max(0.0))
}

/// `area` less `widths` on each side, or `None` when nothing is left.
pub(crate) fn inside([left, top, right, bottom]: Area, widths: Sides) -> Option<Area> {
  let inner = [
    left + widths[3],
    top + widths[0],
    right - widths[1],
    bottom - widths[2],
  ];
  (inner[0] < inner[2] && inner[1] < inner[3]).then_some(inner)
}

/// The outlines to fill, each in one color, for `border` drawn inside
/// `area` with `corners`, its sides `widths` pixels wide: the outer band in
/// the sides' colors, then the inner one in their inner colors. A side with
/// an inner color gives its inner half, rounded down, to it. A side with a
/// dash of its own, or else `dash`, the style's, in logical pixels at
/// `scale`, is cut to its dashes, or drawn as round dots in its color.
pub(crate) fn pieces(
  area: Area,
  corners: Corners,
  widths: Sides,
  border: &Border,
  (dash, scale): (Option<(f32, f32)>, f32),
) -> Vec<(Vec<(f32, f32)>, Color)> {
  let sides = border.sides();
  let inner: Sides = std::array::from_fn(|index| match sides[index].inner {
    Some(_) => (widths[index] / 2.0).floor(),
    None => 0.0,
  });
  let outer: Sides = std::array::from_fn(|index| widths[index] - inner[index]);
  let mut bands = vec![(band(area, corners, outer), sides.map(|side| side.color))];
  if let Some(within) = inside(area, outer) {
    let colors = sides.map(|side| side.inner.unwrap_or(side.color));
    bands.push((band(within, inset_sides(corners, outer), inner), colors));
  }
  // Each side's middle line runs from its neighbors' middle lines, along
  // x for the top and bottom and y for the left and right.
  let [left, top, right, bottom] = area;
  let [wt, wr, wb, wl] = widths;
  let across = [left + wl / 2.0, right - wr / 2.0];
  let down = [top + wt / 2.0, bottom - wb / 2.0];
  let runs = [across, down, across, down];
  let middles = [down[0], across[1], down[1], across[0]];
  let along = |side: usize, (x, y): (f32, f32)| if matches!(side, 0 | 2) { x } else { y };
  // Where each dashed side's dashes are centered, and how long they are.
  let dashes: [Option<(Vec<f32>, f32)>; 4] = std::array::from_fn(|side| {
    let (on, off) = sides[side].dash.or(dash)?;
    let [start, end] = runs[side];
    let (on, off) = super::fit_dash(end - start, on * scale, off * scale)?;
    let count = ((end - start) / (on + off)).round() as usize;
    let centers = (0..=count)
      .map(|step| start + step as f32 * (on + off))
      .collect();
    Some((centers, on))
  });
  let mut out = Vec::new();
  for (pieces, colors) in bands {
    for (side, points) in pieces {
      match &dashes[side] {
        None => out.push((points, colors[side])),
        // Dots are drawn whole below.
        Some((_, on)) if *on <= 0.0 => {}
        Some((centers, on)) => out.extend(centers.iter().filter_map(|center| {
          let (from, to) = (center - on / 2.0, center + on / 2.0);
          let cut = clip(&points, |point| along(side, point) - from);
          let cut = clip(&cut, |point| to - along(side, point));
          (cut.len() >= 3).then_some((cut, colors[side]))
        })),
      }
    }
  }
  for (side, dashed) in dashes.iter().enumerate() {
    let Some((centers, on)) = dashed else {
      continue;
    };
    let radius = widths[side] / 2.0;
    if *on > 0.0 || radius <= 0.0 {
      continue;
    }
    for &center in centers {
      let (x, y) = if matches!(side, 0 | 2) {
        (center, middles[side])
      } else {
        (middles[side], center)
      };
      let square = [x - radius, y - radius, x + radius, y + radius];
      let dot = (0..4).flat_map(|index| arc(square, [radius; 4], index));
      out.push((dot.collect(), sides[side].color));
    }
  }
  out.retain(|(_, color)| color.a > 0);
  out
}

/// The outer corner of each corner, from the top left clockwise, as an
/// index into `[left, top, right, bottom]`, and which way is inward.
const CORNERS: [(usize, usize, f32, f32); 4] = [
  (0, 1, 1.0, 1.0),
  (2, 1, -1.0, 1.0),
  (2, 3, -1.0, -1.0),
  (0, 3, 1.0, -1.0),
];

/// The side across the top or bottom and the side down the left or right
/// that meet at each corner, and whether the one across takes a pixel
/// centered on their join: the top at the top left, the right at the top
/// right and the bottom at the bottom two, as Windows draws a bevel's dark
/// bottom and right edges last.
const MEET: [(usize, usize, bool); 4] = [(0, 3, true), (0, 1, false), (2, 1, true), (2, 3, true)];

/// One band of a border: the ring between `area` with `corners` and the
/// same less `widths`, each piece with its side. Two sides meet on the
/// line from the outer corner to the inner one, as in CSS and Qt. A square
/// corner is cut along whole pixels instead, each to the side whose edge
/// its center is nearer, so a bevel stays crisp; a rounded one blends
/// along the line. The cells around the corners end on whole pixels, so
/// sides of different colors meet without a seam.
fn band(area: Area, corners: Corners, widths: Sides) -> Vec<(usize, Vec<(f32, f32)>)> {
  let [left, top, right, bottom] = area;
  let [top_left, top_right, bottom_right, bottom_left] = corners;
  let [wt, wr, wb, wl] = widths;
  // Where each corner's cell ends, across and down: on the width for a
  // square corner, on a whole pixel past the curve for a round one.
  let up = |at: f32, radius: f32| if radius > 0.0 { at.ceil() } else { at };
  let down = |at: f32, radius: f32| if radius > 0.0 { at.floor() } else { at };
  let a = up(left + top_left.max(wl), top_left);
  let b = up(top + top_left.max(wt), top_left);
  let c = down(right - top_right.max(wr), top_right);
  let d = up(top + top_right.max(wt), top_right);
  let e = down(right - bottom_right.max(wr), bottom_right);
  let f = down(bottom - bottom_right.max(wb), bottom_right);
  let g = up(left + bottom_left.max(wl), bottom_left);
  let h = down(bottom - bottom_left.max(wb), bottom_left);
  let within = inside(area, widths);
  let inner_corners = inset_sides(corners, widths);
  let outline = |index: usize, from: (f32, f32), turn: [(f32, f32); 2], cell: (f32, f32)| {
    let mut points = vec![from];
    points.extend(arc(area, corners, index));
    points.push(turn[0]);
    match within {
      Some(inner) => {
        points.push(turn[1]);
        let mut inner_arc = arc(inner, inner_corners, index);
        inner_arc.reverse();
        points.extend(inner_arc);
        points.push(cell);
      }
      None => points.push(turn[1]),
    }
    points
  };
  let [il, it, ir, ib] = within.unwrap_or([a, b, e, f]);
  let outlines = [
    outline(
      0,
      (left, b),
      [(a, top), (a, if within.is_some() { it } else { b })],
      (il, b),
    ),
    outline(
      1,
      (c, top),
      [(right, d), (if within.is_some() { ir } else { c }, d)],
      (c, it),
    ),
    outline(
      2,
      (right, f),
      [(e, bottom), (e, if within.is_some() { ib } else { f })],
      (ir, f),
    ),
    outline(
      3,
      (g, bottom),
      [(left, h), (if within.is_some() { il } else { g }, h)],
      (g, ib),
    ),
  ];
  let mut out = Vec::new();
  for (index, outline) in outlines.into_iter().enumerate() {
    let (x, y, dx, dy) = CORNERS[index];
    let (across, down_side, tie) = MEET[index];
    let (wh, wv) = (widths[across], widths[down_side]);
    let origin = (area[x], area[y]);
    if corners[index] > 0.0 {
      // How far a point is on the side across's side of the join.
      let side = |(px, py): (f32, f32)| (px - origin.0) * dx * wh - (py - origin.1) * dy * wv;
      out.push((across, clip(&outline, side)));
      out.push((down_side, clip(&outline, |point| -side(point))));
    } else {
      out.extend(stairs(origin, (dx, dy), (wh, wv), tie, (across, down_side)));
    }
  }
  let middles = [
    (0, [a, top, c, top + wt]),
    (1, [right - wr, d, right, f]),
    (2, [g, bottom - wb, e, bottom]),
    (3, [left, b, left + wl, h]),
  ];
  out.extend(
    middles
      .into_iter()
      .filter(|(_, [l, t, r, b])| l < r && t < b)
      .map(|(side, rect)| (side, rectangle(rect))),
  );
  out.retain(|(side, points)| widths[*side] > 0.0 && points.len() >= 3);
  out
}

/// A square corner at `origin`, inward along `(dx, dy)`, between a side
/// `wh` wide across and one `wv` wide down, cut along whole pixels: each
/// row's pixels go to the side whose edge their centers are nearer, a
/// center on the join to the side across when `tie` says so.
fn stairs(
  origin: (f32, f32),
  (dx, dy): (f32, f32),
  (wh, wv): (f32, f32),
  tie: bool,
  (across, down_side): (usize, usize),
) -> Vec<(usize, Vec<(f32, f32)>)> {
  let place = |p: f32, q: f32| (origin.0 + dx * p, origin.1 + dy * q);
  let cell = |p0: f32, p1: f32, q0: f32, q1: f32| {
    let ((x0, y0), (x1, y1)) = (place(p0, q0), place(p1, q1));
    rectangle([x0.min(x1), y0.min(y1), x0.max(x1), y0.max(y1)])
  };
  let mut out = Vec::new();
  let mut row = 0.0;
  while row < wh {
    let middle = row + 0.5;
    let goes_across = |column: f32| {
      let (near, far) = (middle * wv, (column + 0.5) * wh);
      near < far || (near == far && tie)
    };
    // The columns that go down, before the first that goes across.
    let mut split = 0.0;
    while split < wv && !goes_across(split) {
      split += 1.0;
    }
    let split = split.min(wv);
    let next = (row + 1.0).min(wh);
    if split > 0.0 {
      out.push((down_side, cell(0.0, split, row, next)));
    }
    if split < wv {
      out.push((across, cell(split, wv, row, next)));
    }
    row += 1.0;
  }
  out
}

/// The part of `polygon` where `side` is at least 0, cut where it crosses
/// 0.
pub(crate) fn clip(polygon: &[(f32, f32)], side: impl Fn((f32, f32)) -> f32) -> Vec<(f32, f32)> {
  let mut out = Vec::new();
  for (index, &point) in polygon.iter().enumerate() {
    let next = polygon[(index + 1) % polygon.len()];
    let (here, there) = (side(point), side(next));
    if here >= 0.0 {
      out.push(point);
    }
    if (here >= 0.0) != (there >= 0.0) {
      let t = here / (here - there);
      out.push((
        point.0 + t * (next.0 - point.0),
        point.1 + t * (next.1 - point.1),
      ));
    }
  }
  out
}

/// The rectangle `[left, top, right, bottom]` as an outline.
fn rectangle([left, top, right, bottom]: Area) -> Vec<(f32, f32)> {
  vec![(left, top), (right, top), (right, bottom), (left, bottom)]
}

/// The points corner `index` of `area` with `corners` is drawn through,
/// from its start to its end clockwise, as a rounded rectangle draws it.
fn arc([left, top, right, bottom]: Area, corners: Corners, index: usize) -> Vec<(f32, f32)> {
  let mut points = Vec::new();
  if let Some(rect) = tiny_skia::Rect::from_ltrb(left, top, right, bottom) {
    corner_points(rect, corners, index, |x, y| points.push((x, y)));
  }
  points
}
