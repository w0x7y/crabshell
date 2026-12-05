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

/// Whether `border` is one width and one color all round, which the plain
/// ring draws, dashed or not.
pub(crate) fn uniform(border: &Border) -> Option<Color> {
  let [top, right, bottom, left] = border.sides();
  (top == right && top == bottom && top == left && top.inner.is_none()).then_some(top.color)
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
/// an inner color gives its inner half, rounded down, to it.
pub(crate) fn pieces(
  area: Area,
  corners: Corners,
  widths: Sides,
  border: &Border,
) -> Vec<(Vec<(f32, f32)>, Color)> {
  let sides = border.sides();
  let inner: Sides = std::array::from_fn(|index| match sides[index].inner {
    Some(_) => (widths[index] / 2.0).floor(),
    None => 0.0,
  });
  let outer: Sides = std::array::from_fn(|index| widths[index] - inner[index]);
  let mut out = band(area, corners, outer, sides.map(|side| side.color));
  if let Some(within) = inside(area, outer) {
    let colors = sides.map(|side| side.inner.unwrap_or(side.color));
    out.extend(band(within, inset_sides(corners, outer), inner, colors));
  }
  out
}

/// One band of a border: the ring between `area` with `corners` and the
/// same less `widths`, cut where the sides meet. A corner goes whole to
/// one side, the top-left to the top and the others to the right or the
/// bottom, the right at the bottom-right, as a bevel lit from the top
/// left wants; a side 0 wide gives its corners to the side it meets. The
/// cuts fall on whole pixels, so sides of different colors meet without a
/// seam.
fn band(
  area: Area,
  corners: Corners,
  widths: Sides,
  colors: [Color; 4],
) -> Vec<(Vec<(f32, f32)>, Color)> {
  let [left, top, right, bottom] = area;
  let [top_left, top_right, bottom_right, bottom_left] = corners;
  let [wt, wr, wb, wl] = widths;
  // Where each corner's cell ends, across and down.
  let a = (left + top_left.max(wl)).ceil();
  let b = (top + top_left.max(wt)).ceil();
  let c = (right - top_right.max(wr)).floor();
  let d = (top + top_right.max(wt)).ceil();
  let e = (right - bottom_right.max(wr)).floor();
  let f = (bottom - bottom_right.max(wb)).floor();
  let g = (left + bottom_left.max(wl)).ceil();
  let h = (bottom - bottom_left.max(wb)).floor();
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
  let corner_pieces = [
    (
      if wt > 0.0 { 0 } else { 3 },
      outline(
        0,
        (left, b),
        [(a, top), (a, if within.is_some() { it } else { b })],
        (il, b),
      ),
    ),
    (
      if wr > 0.0 { 1 } else { 0 },
      outline(
        1,
        (c, top),
        [(right, d), (if within.is_some() { ir } else { c }, d)],
        (c, it),
      ),
    ),
    (
      if wr > 0.0 { 1 } else { 2 },
      outline(
        2,
        (right, f),
        [(e, bottom), (e, if within.is_some() { ib } else { f })],
        (ir, f),
      ),
    ),
    (
      if wb > 0.0 { 2 } else { 3 },
      outline(
        3,
        (g, bottom),
        [(left, h), (if within.is_some() { il } else { g }, h)],
        (g, ib),
      ),
    ),
  ];
  let middles = [
    (0, [a, top, c, top + wt]),
    (1, [right - wr, d, right, f]),
    (2, [g, bottom - wb, e, bottom]),
    (3, [left, b, left + wl, h]),
  ];
  let shows = |side: usize| widths[side] > 0.0 && colors[side].a > 0;
  let mut out: Vec<(Vec<(f32, f32)>, Color)> = corner_pieces
    .into_iter()
    .filter(|(side, _)| shows(*side))
    .map(|(side, points)| (points, colors[side]))
    .collect();
  out.extend(
    middles
      .into_iter()
      .filter(|(side, [l, t, r, b])| shows(*side) && l < r && t < b)
      .map(|(side, [l, t, r, b])| (vec![(l, t), (r, t), (r, b), (l, b)], colors[side])),
  );
  out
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
