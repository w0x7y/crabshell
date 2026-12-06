//! The dot language: a dot-matrix clock that ripples, dotted rings, dotted
//! lines, dot graphs, and dot screens for pictures and icons.

use crate::theme::*;
use crabshell::prelude::*;
use std::f32::consts::PI;

// ------------------------------------------------------------ the big clock

/// The clock's grid: four 5 x 7 digits and a colon of two single dots in
/// the middle column, two dark columns either side of it.
pub const COLS: usize = 27;
pub const ROWS: usize = 7;
pub const COLON_COLS: std::ops::Range<usize> = 13..14;
/// The colon's rows: a third and two thirds of the way down a digit.
pub const COLON_ROWS: [usize; 2] = [2, 4];
const STARTS: [usize; 4] = [0, 6, 16, 22];

pub type Grid = [[bool; COLS]; ROWS];

const DIGITS: [[&str; 7]; 10] = [
  [
    ".###.", "#...#", "#...#", "#...#", "#...#", "#...#", ".###.",
  ],
  [
    "..#..", ".##..", "#.#..", "..#..", "..#..", "..#..", "#####",
  ],
  [
    ".###.", "#...#", "....#", "...#.", "..#..", ".#...", "#####",
  ],
  [
    ".###.", "#...#", "....#", "..##.", "....#", "#...#", ".###.",
  ],
  [
    "...#.", "..##.", ".#.#.", "#..#.", "#####", "...#.", "...#.",
  ],
  [
    "#####", "#....", "####.", "....#", "....#", "#...#", ".###.",
  ],
  [
    "..##.", ".#...", "#....", "####.", "#...#", "#...#", ".###.",
  ],
  [
    "#####", "....#", "...#.", "...#.", "..#..", ".#...", ".#...",
  ],
  [
    ".###.", "#...#", "#...#", ".###.", "#...#", "#...#", ".###.",
  ],
  [
    ".###.", "#...#", "#...#", ".####", "....#", "...#.", ".##..",
  ],
];

/// The lit cells for four clock digits ("1711"). Anything that isn't a digit
/// stays dark, so a blank string is an empty clock to grow out of.
pub fn grid(hhmm: &str) -> Grid {
  let mut g = [[false; COLS]; ROWS];
  for (slot, ch) in hhmm.chars().take(4).enumerate() {
    let Some(d) = ch.to_digit(10) else { continue };
    for (row, line) in DIGITS[d as usize].iter().enumerate() {
      for (col, c) in line.chars().enumerate() {
        g[row][STARTS[slot] + col] = c == '#';
      }
    }
  }
  if !hhmm.trim().is_empty() {
    for row in COLON_ROWS {
      g[row][COLON_COLS.start] = true;
    }
  }
  g
}

/// The ripple runs this long, the wave crossing left to right, a little
/// slanted, with each dot taking `DOT_MS` to change.
pub const RIPPLE_MS: f32 = 1150.0;
const DOT_MS: f32 = 320.0;

fn delay(col: usize, row: usize) -> f32 {
  (col as f32 + row as f32 * 0.9) * 22.0
}

fn out_back(t: f32) -> f32 {
  let c = 1.9;
  let u = t - 1.0;
  1.0 + (c + 1.0) * u * u * u + c * u * u
}

/// One dot to draw: center, radius and color.
pub type Dot = (Point, f32, Color);

/// The dots of `cols` at `t_ms` into a ripple from `old` to `new`. Dots that
/// stay lit dip as the wave passes, new ones pop in, old ones shrink away,
/// and dark cells glint faintly, so the whole matrix shows the wave.
pub fn ripple(
  old: &Grid,
  new: &Grid,
  t_ms: f32,
  cols: std::ops::Range<usize>,
  pitch: f32,
  dot: f32,
) -> Vec<Dot> {
  let r = dot / 2.0;
  let mut out = Vec::new();
  for row in 0..ROWS {
    for col in cols.clone() {
      let local = ((t_ms - delay(col, row)) / DOT_MS).clamp(0.0, 1.0);
      let at = Point::new(
        (col - cols.start) as f32 * pitch + r,
        row as f32 * pitch + r,
      );
      let wave = (PI * local).sin();
      match (old[row][col], new[row][col]) {
        (true, true) => out.push((at, r * (1.0 - 0.42 * wave), INK)),
        (false, true) => {
          if local > 0.0 {
            out.push((at, r * out_back(local).max(0.0), INK));
          }
        }
        (true, false) => {
          let k = 1.0 - local;
          if k > 0.0 {
            out.push((at, r * k * k, INK));
          }
        }
        (false, false) => {
          if wave > 0.01 {
            out.push((at, r * 0.5, LINE.with_alpha(wave)));
          }
        }
      }
    }
  }
  out
}

/// A canvas drawing part of the clock grid. `t_ms` past `RIPPLE_MS` is at rest.
pub fn matrix(
  grids: impl Fn() -> (Grid, Grid) + 'static,
  t_ms: impl Fn() -> f32 + 'static,
  cols: std::ops::Range<usize>,
  pitch: f32,
  dot: f32,
) -> Canvas {
  let width = (cols.len() - 1) as f32 * pitch + dot;
  let height = (ROWS - 1) as f32 * pitch + dot;
  let span = cols.clone();
  Canvas::new(move |pen| {
    let (old, new) = grids();
    for (at, r, color) in ripple(&old, &new, t_ms(), span.clone(), pitch, dot) {
      if r > 0.2 {
        pen.fill(&Path::circle(at, r), color);
      }
    }
  })
  .style(Style::new().width(width).height(height))
}

/// `HH:MM` in Doto with our own colon. Doto's colon is two plus-shaped
/// clusters; this one is two single dots on the digits' grid (a tenth of an
/// em apart), on rows 2 and 4 of the seven, two empty dot steps either side.
pub fn clock_text(
  cx: &Cx,
  now: ReadSignal<crabshell::jiff::Zoned>,
  size: f32,
  color: Color,
) -> Row {
  let font = doto(size);
  let ink = cx.measure_text("0", font).ink;
  let pitch = size / 10.0;
  // A digit's ink is six pitches between its outer dot centers, plus one dot.
  let r = ((ink.height - 6.0 * pitch) / 2.0).max(0.5);
  let top = ink.y + r;
  let part = move |fmt: &'static str| {
    Text::new(move || now.get().strftime(fmt).to_string())
      .style(Style::new().font(font).color(color))
  };
  let colon = Canvas::new(move |pen| {
    for row in COLON_ROWS {
      let at = Point::new(1.5 * pitch, top + row as f32 * pitch);
      pen.fill(&Path::circle(at, r), color);
    }
  })
  .style(Style::new().width(4.0 * pitch).height(ink.y + ink.height));
  Row::new().child(part("%H")).child(colon).child(part("%M"))
}

// -------------------------------------------------------------- rings, lines

/// Dots evenly round a circle from 12 o'clock, the first `value` of them lit.
#[cfg(test)]
pub fn ring_dots(size: f32, value: f32, count: usize, inset: f32) -> Vec<Dot> {
  ring_dots_scaled(size, value, count, inset, 1.0)
}

fn ring_dots_scaled(size: f32, value: f32, count: usize, inset: f32, scale: f32) -> Vec<Dot> {
  let c = Point::new(size / 2.0, size / 2.0);
  let radius = size / 2.0 - inset;
  let lit = (value.clamp(0.0, 1.0) * count as f32).round() as usize;
  (0..count)
    .map(|i| {
      let a = -PI / 2.0 + i as f32 / count as f32 * 2.0 * PI;
      let at = Point::new(c.x + radius * a.cos(), c.y + radius * a.sin());
      if i < lit {
        (at, 2.6 * scale, INK)
      } else {
        (at, 1.9 * scale, LINE)
      }
    })
    .collect()
}

/// A round gauge face: a ring of dots, lit up to `value` from 0 to 1.
pub fn ring(size: f32, count: usize, inset: f32, value: impl Fn() -> f32 + 'static) -> Canvas {
  ring_scaled(size, count, inset, 1.0, value)
}

/// Like `ring`, with dot radii scaled by `scale`.
pub fn ring_scaled(
  size: f32,
  count: usize,
  inset: f32,
  scale: f32,
  value: impl Fn() -> f32 + 'static,
) -> Canvas {
  Canvas::new(move |pen| {
    for (at, r, color) in ring_dots_scaled(size, value(), count, inset, scale) {
      pen.fill(&Path::circle(at, r), color);
    }
  })
  .style(Style::new().width(size).height(size))
}

/// A row of dots across the box, lit up to `value`.
pub fn line(value: impl Fn() -> f32 + 'static, pitch: f32, lit: Color, dim: Color) -> Canvas {
  Canvas::new(move |pen| {
    let size = pen.size();
    let k = (pitch / 8.0).min(1.0);
    let pad = 2.0 * k;
    let n = ((size.width - 2.0 * pad) / pitch).floor().max(1.0) as usize + 1;
    let on = (value().clamp(0.0, 1.0) * n as f32).round() as usize;
    let y = size.height / 2.0;
    for i in 0..n {
      let at = Point::new(pad + i as f32 * pitch, y);
      let (r, c) = if i < on {
        (2.3 * k, lit)
      } else {
        (1.6 * k, dim)
      };
      pen.fill(&Path::circle(at, r), c);
    }
  })
}

/// A dot-matrix graph: one column per sample, newest at the right, lit from
/// the bottom; the bottom row is always lit so an idle graph is a baseline.
pub fn graph(samples: impl Fn() -> Vec<f32> + 'static, cols: usize, rows: usize) -> Canvas {
  Canvas::new(move |pen| {
    let size = pen.size();
    let px = size.width / cols as f32;
    let py = size.height / rows as f32;
    let all = samples();
    let skip = all.len().saturating_sub(cols);
    let start = cols.saturating_sub(all.len() - skip);
    for col in 0..cols {
      let v = col
        .checked_sub(start)
        .and_then(|i| all.get(skip + i))
        .copied()
        .unwrap_or(0.0);
      let lit = ((v.clamp(0.0, 1.0) * rows as f32).ceil() as usize).max(1);
      for row in 0..rows {
        let at = Point::new(
          col as f32 * px + px / 2.0,
          size.height - row as f32 * py - py / 2.0,
        );
        let (r, c) = if row < lit { (1.6, INK) } else { (1.3, RAISED) };
        pen.fill(&Path::circle(at, r), c);
      }
    }
  })
}

/// The logo: a ring of dots with one in the middle.
pub fn logo(size: f32, color: Color) -> Canvas {
  Canvas::new(move |pen| {
    let c = Point::new(size / 2.0, size / 2.0);
    let radius = size / 2.0 - 1.6;
    for i in 0..16 {
      let a = i as f32 / 16.0 * 2.0 * PI;
      let at = Point::new(c.x + radius * a.cos(), c.y + radius * a.sin());
      pen.fill(&Path::circle(at, 1.25), color);
    }
    pen.fill(&Path::circle(c, size * 0.13), color);
  })
  .style(Style::new().width(size).height(size))
}

// ---------------------------------------------------------------- pictures

/// A picture as round dots, `side` pixels square: Crabshell's halftone, whose
/// dots grow with the brightness under them. Symbolic icons take `tint`;
/// anything else (album art, app icons) turns gray with stronger contrast,
/// like a print. `round` crops the picture to a disc.
pub fn picture(
  image: impl Fn() -> Option<IconSource> + Copy + 'static,
  side: u32,
  round: bool,
  tint: Option<Color>,
) -> Stack {
  let r = if round { side as f32 / 2.0 } else { 0.0 };
  // A symbolic glyph's strokes are two or three pixels thick, so a 3 px
  // screen melts them (the weather icon's rain became a blot); it takes
  // the finest screen. Pictures and app icons keep the coarser one.
  let cell = match (side, tint.is_some()) {
    (100.., _) => 3.6,
    (30.., false) => 3.0,
    _ => 2.0,
  };
  let art = Image::from_source(image)
    .width(side)
    .height(side)
    .fit(if round { Fit::Cover } else { Fit::Contain })
    .tint(tint)
    .halftone(cell);
  let art = if tint.is_none() {
    art.saturation(0.0).contrast(1.5)
  } else {
    art
  };
  // App icons get a floor: the same picture as even mid-gray dots under
  // the art, on the same grid. A dark icon (kitty, btop, Zed) would
  // otherwise drop out on the black tile; a light one covers the floor.
  let floor = (tint.is_none() && !round).then(|| {
    Image::from_source(image)
      .width(side)
      .height(side)
      .fit(Fit::Contain)
      .tint(MUTED)
      .halftone(cell)
  });
  let disc = Stack::new().style(
    Style::new()
      .width(side as f32)
      .height(side as f32)
      .radius(r)
      .clip(round)
      .background(if round { BLACK } else { BLACK.with_alpha(0.0) }),
  );
  match floor {
    Some(floor) => disc.child(floor).child(art),
    None => disc.child(art),
  }
}

#[cfg(test)]
mod tests {
  use super::*;

  fn lit(g: &Grid) -> usize {
    g.iter().flatten().filter(|c| **c).count()
  }

  #[test]
  fn digits_land_in_their_slots() {
    let g = grid("1711");
    // The 1's base is five dots wide, the 7's top bar too.
    assert!(g[6][0..5].iter().all(|c| *c));
    assert!(g[0][6..11].iter().all(|c| *c));
    // Colon: two single dots, one above the other, nothing else in its column.
    let colon: Vec<usize> = (0..ROWS).filter(|r| g[*r][13]).collect();
    assert_eq!(colon, COLON_ROWS);
    // Gaps between digits and round the colon stay dark.
    assert!((0..ROWS).all(|r| [5, 11, 12, 14, 15, 21].iter().all(|c| !g[r][*c])));
    assert_eq!(lit(&grid("    ")), 0);
    // An 8 has 17 dots; a blank slot drops just that digit.
    assert_eq!(lit(&grid("88 8")) + 17, lit(&grid("8888")));
  }

  #[test]
  fn ripple_settles_on_the_new_time() {
    let (old, new) = (grid("1711"), grid("1712"));
    let rest = ripple(&old, &new, RIPPLE_MS, 0..COLS, 30.0, 26.0);
    assert_eq!(rest.len(), lit(&new));
    assert!(
      rest
        .iter()
        .all(|(_, r, c)| (*r - 13.0).abs() < 1e-3 && *c == INK)
    );
    // Midway, the wave is somewhere in the matrix and dark cells glint.
    let mid = ripple(&old, &new, RIPPLE_MS / 2.0, 0..COLS, 30.0, 26.0);
    assert!(mid.len() > lit(&new));
    // Before it starts, the old time shows.
    assert_eq!(
      ripple(&old, &new, 0.0, 0..COLS, 30.0, 26.0).len(),
      lit(&old)
    );
  }

  #[test]
  fn ring_lights_its_share() {
    let dots = ring_dots(100.0, 0.25, 40, 6.0);
    assert_eq!(dots.len(), 40);
    assert_eq!(dots.iter().filter(|d| d.2 == INK).count(), 10);
    // The first dot sits at 12 o'clock.
    assert!((dots[0].0.x - 50.0).abs() < 1e-3 && (dots[0].0.y - 6.0).abs() < 1e-3);
  }
}
