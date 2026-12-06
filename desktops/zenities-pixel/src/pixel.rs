//! Hand-drawn pixel icons. Each icon is a grid of `#` cells drawn as pixel
//! art, so at a whole-number cell size every edge lands on a screen pixel.

use crabshell::prelude::*;

pub type Bitmap = &'static [&'static str];

// Every icon is 7 x 7 cells, 21 px at the bar's 3 px cell, so a set lines up
// on one grid and sits in a 37 px tile with room around it.
pub static MENU: Bitmap = &[
  ".......", "#######", ".......", "#######", ".......", "#######", ".......",
];
pub static VOLUME: Bitmap = &[
  "...#...", "..##.#.", "####..#", "####..#", "####..#", "..##.#.", "...#...",
];
pub static MUTED: Bitmap = &[
  "...#...", "..##...", "####.#.", "#####..", "####.#.", "..##...", "...#...",
];
pub static MIC: Bitmap = &[
  "..###..", "..###..", "..###..", "#.###.#", ".#...#.", "..###..", "...#...",
];
pub static WIFI: Bitmap = &[
  ".......", ".#####.", "#######", ".#####.", "..###..", "...#...", ".......",
];
pub static WIFI_OFF: Bitmap = &[
  ".......", ".#####.", "#.....#", ".#...#.", "..#.#..", "...#...", ".......",
];
pub static BLUETOOTH: Bitmap = &[
  "...#...", "...##..", ".#.#.#.", "..###..", ".#.#.#.", "...##..", "...#...",
];
pub static EYE: Bitmap = &[
  ".......", "..###..", ".#...#.", "#..#..#", ".#...#.", "..###..", ".......",
];
pub static CAMERA: Bitmap = &[
  ".......", ".##....", "#######", "##...##", "##.#.##", "##...##", "#######",
];
pub static CHIP: Bitmap = &[
  ".#.#.#.", "#######", "#.....#", "#.###.#", "#.....#", "#######", ".#.#.#.",
];
pub static PREV: Bitmap = &[
  "...#..#", "..##.##", ".######", "#######", ".######", "..##.##", "...#..#",
];
pub static NEXT: Bitmap = &[
  "#..#...", "##.##..", "######.", "#######", "######.", "##.##..", "#..#...",
];
pub static PLAY: Bitmap = &[
  ".#.....", ".##....", ".###...", ".####..", ".###...", ".##....", ".#.....",
];
pub static PAUSE: Bitmap = &[
  ".##.##.", ".##.##.", ".##.##.", ".##.##.", ".##.##.", ".##.##.", ".##.##.",
];
pub static NOTE: Bitmap = &[
  "..#####", "..#...#", "..#...#", "..#...#", "###.###", "###.###", ".......",
];
pub static SEARCH: Bitmap = &[
  ".###...", "#...#..", "#...#..", "#...#..", ".###...", "....##.", ".....##",
];
pub static BELL: Bitmap = &[
  "...#...", "..###..", ".#####.", ".#####.", ".#####.", "#######", "...#...",
];
/// The bell's outline: Do Not Disturb.
pub static BELL_OFF: Bitmap = &[
  "...#...", "..#.#..", ".#...#.", ".#...#.", ".#...#.", "#######", "...#...",
];
pub static CLOSE: Bitmap = &[
  ".......", ".#...#.", "..#.#..", "...#...", "..#.#..", ".#...#.", ".......",
];
pub static LOCK: Bitmap = &[
  "..###..", ".#...#.", ".#...#.", "#######", "###.###", "###.###", "#######",
];
pub static SUN: Bitmap = &[
  "#..#..#", ".#...#.", "..###..", "#.###.#", "..###..", ".#...#.", "#..#..#",
];
pub static CROP: Bitmap = &[
  ".#.....", "######.", ".#...#.", ".#...#.", ".#...#.", ".######", ".....#.",
];
pub static LOGOUT: Bitmap = &[
  "####...", "#......", "#...#..", "#.#####", "#...#..", "#......", "####...",
];
pub static MOON: Bitmap = &[
  "...###.", "..##...", ".##....", ".##....", ".##....", "..##...", "...###.",
];
pub static RESTART: Bitmap = &[
  ".###.#.", "#...##.", "#..###.", "#......", "#.....#", ".#...#.", "..###..",
];
pub static POWER: Bitmap = &[
  "...#...", ".#.#.#.", "#..#..#", "#.....#", "#.....#", ".#...#.", "..###..",
];
pub static BATTERY: Bitmap = &[
  ".......", "######.", "#....##", "#.##.##", "#....##", "######.", ".......",
];
pub static LEFT: Bitmap = &["...#", "..#.", ".#..", "#...", ".#..", "..#.", "...#"];
pub static RIGHT: Bitmap = &["#...", ".#..", "..#.", "...#", "..#.", ".#..", "#..."];
pub static DIAMOND: Bitmap = &[
  "...##...", "..#..#..", ".#....#.", "#......#", ".#....#.", "..#..#..", "...##...",
];
/// A small ring on the diamond's grid, so a workspace can switch between them.
pub static RING: Bitmap = &[
  "........", "........", "...##...", "..#..#..", "..#..#..", "...##...", "........",
];

/// An 8 x 8 pixel keycap for inline calculator results (4 px per cell at 32 px).
pub static CALC: Bitmap = &[
  "########", "#......#", "#.====.#", "#......#", "#.====.#", "#......#", "#......#", "########",
];

pub fn size(bitmap: Bitmap, cell: f32) -> (f32, f32) {
  let cols = bitmap.iter().map(|l| l.len()).max().unwrap_or(0);
  (cols as f32 * cell, bitmap.len() as f32 * cell)
}

/// White cells, tinted to the icon's color.
static CELLS: &[(char, Color)] = &[('#', Color::rgb(0xff, 0xff, 0xff))];

/// An icon whose bitmap and color can follow signals. An `Image`, not an
/// `Icon`, since an icon is square and these grids aren't all.
pub fn icon(
  bitmap: impl Fn() -> Bitmap + 'static,
  cell: f32,
  color: impl Fn() -> Color + 'static,
) -> Image {
  // Every bitmap a caller switches between has the same grid, so the first sets the box.
  let (w, h) = size(bitmap(), cell);
  Image::from_source(move || Some(IconSource::pixels(bitmap(), CELLS)))
    .width(w.round() as u32)
    .height(h.round() as u32)
    .tint(move || Some(color()))
    .style(Style::new().shrink(0.0))
}

pub fn fixed(bitmap: Bitmap, cell: f32, color: Color) -> Image {
  icon(move || bitmap, cell, move || color)
}

#[cfg(test)]
mod tests {
  use super::*;

  #[test]
  fn icon_grids_are_rectangular() {
    for bitmap in [
      MENU, VOLUME, MUTED, MIC, WIFI, WIFI_OFF, BLUETOOTH, EYE, CAMERA, CHIP, PREV, NEXT, PLAY,
      PAUSE, NOTE, SEARCH, LEFT, RIGHT, DIAMOND, RING, BELL, BELL_OFF, CLOSE, LOCK, SUN, CROP,
      LOGOUT, MOON, RESTART, POWER, BATTERY, CALC,
    ] {
      let width = bitmap[0].len();
      assert!(bitmap.iter().all(|row| row.len() == width), "{bitmap:?}");
    }
    for pair in [
      [VOLUME, MUTED],
      [WIFI, WIFI_OFF],
      [PLAY, PAUSE],
      [DIAMOND, RING],
      [BELL, BELL_OFF],
    ] {
      assert_eq!(size(pair[0], 2.0), size(pair[1], 2.0));
    }
  }
}
