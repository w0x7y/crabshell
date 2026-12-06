//! The wallpapers and their switcher: a drawer out of the bottom edge with
//! an endless carousel of three. The pick sits in the middle, a little
//! larger than its neighbors, and the row glides to keep it there, wrapping
//! both ways. Left/Right or the wheel move, Enter or a click applies, Escape
//! closes.

use crate::shape::{BAR, BORDER};
use crate::theme::*;
use crate::{Motion, State};
use crabshell::prelude::*;

pub struct Wall {
  /// The file name, which is what the saved choice holds.
  pub file: &'static str,
  pub title: &'static str,
  pub bytes: &'static [u8],
}

macro_rules! wall {
  ($file:literal, $title:literal) => {
    Wall {
      file: $file,
      title: $title,
      bytes: include_bytes!(concat!("assets/wallpaper/", $file)),
    }
  };
}

/// Each is 1920 × 1080 with the cream paper wash baked in.
pub const WALLS: [Wall; 6] = [
  wall!("ink-valley-wallhaven-zyxk5w.jpg", "Ink valley"),
  wall!("plum-snow-wallhaven-vq95d8.jpg", "Plum snow"),
  wall!("snow-umbrella-wallhaven-8536e2.jpg", "Snow umbrella"),
  wall!("ink-scroll-wallhaven-p9d21m.jpg", "Ink scroll"),
  wall!("laundry-sky-wallhaven-m3g9zm.jpg", "Laundry sky"),
  wall!("rooftop-cats-wallhaven-6dd3vw.jpg", "Rooftop cats"),
];

/// Shares the picked wallpaper with the greeter (`cx.share_wallpaper_source`).
pub fn share(cx: &Cx, s: State) {
  cx.share_wallpaper_source(move || {
    let wall = &WALLS[find(&s.wall.get())];
    Some(IconSource::Bytes(wall.bytes))
  });
}

/// The wallpaper saved as `file`, or the first for a name not in the list.
pub fn find(file: &str) -> usize {
  WALLS.iter().position(|w| w.file == file).unwrap_or(0)
}

/// The wallpaper at carousel position `pick`, which counts on past either
/// end so the row can glide around.
pub fn index(pick: isize) -> usize {
  pick.rem_euclid(WALLS.len() as isize) as usize
}

/// Where wallpaper `i` sits from the middle at position `pos`, in steps,
/// taking the nearer way round: in `-len/2..len/2`.
fn offset(i: usize, pos: f32) -> f32 {
  let n = WALLS.len() as f32;
  let d = (i as f32 - pos).rem_euclid(n);
  if d >= n / 2.0 { d - n } else { d }
}

const THUMB: (f32, f32) = (256.0, 144.0);
/// The distance between neighbors' centers.
const STEP: f32 = 250.0;
const PAD: f32 = 16.0;
/// A neighbor's size against the pick's.
const SIDE: f32 = 0.86;
/// The gap above a neighbor, which the drawer's sides match.
const GAP: f32 = PAD + THUMB.1 * (1.0 - SIDE) / 2.0;
pub const WIDTH: f32 = 2.0 * (STEP + THUMB.0 * SIDE / 2.0 + GAP);
const NAME: f32 = 18.0;
/// The drawer's depth from the bottom of the screen, border band included.
pub const DEPTH: f32 = BORDER + PAD + THUMB.1 + 8.0 + NAME + 12.0;

/// Moves the pick to wallpaper `i` the short way round.
fn go(s: State, i: usize) {
  s.wall_pick
    .update(|p| *p += offset(i, *p as f32).round() as isize);
}

pub fn open(s: State) {
  go(s, find(&s.wall.get_untracked()));
  s.close_all();
  s.wall_open.set(true);
}

pub fn toggle(s: State) {
  if s.wall_open.get_untracked() {
    s.wall_open.set(false);
  } else {
    open(s);
  }
}

fn step(s: State, by: isize) {
  s.wall_pick.update(|p| *p += by);
}

fn apply(s: State) {
  s.wall
    .set(WALLS[index(s.wall_pick.get_untracked())].file.to_string());
  s.wall_open.set(false);
}

pub fn key(s: State, event: &KeyEvent) -> bool {
  match event.key {
    Key::Left => step(s, -1),
    Key::Right => step(s, 1),
    Key::Enter => apply(s),
    _ => return false,
  }
  true
}

/// One thumbnail. Its box never changes size, so the picture is decoded
/// once at thumbnail size; it moves and grows with transforms only.
fn thumb(s: State, i: usize, pos: ReadSignal<f32>) -> Button {
  Button::new(
    Image::from_source(IconSource::Bytes(WALLS[i].bytes))
      .width(THUMB.0 as u32)
      .height(THUMB.1 as u32)
      .fit(Fit::Cover),
  )
  .accessible_name(WALLS[i].title)
  .style(move || {
    let d = offset(i, pos.get());
    let far = d.abs().min(2.0);
    Style::new()
      .left((WIDTH - THUMB.0) / 2.0)
      .top(0.0)
      .width(THUMB.0)
      .height(THUMB.1)
      .radius(14.0)
      .clip(true)
      .translate(d * STEP, 0.0)
      .scale(1.0 - (1.0 - SIDE) * far)
      // The fourth fades in from beyond the edge as the row glides.
      .opacity((2.0 - d.abs()).clamp(0.0, 1.0))
  })
  .on_click(move |_| {
    go(s, i);
    apply(s);
  })
}

/// The box stays put and the carousel slides up inside it.
pub fn drawer(cx: &Cx, s: State, m: Motion) -> Button {
  let alive = cx.memo(move || s.wall_open.get() || m.wall.get() > 0.001);
  let pos = cx.animate(move || s.wall_pick.get() as f32, MORPH);
  // The thumbnails exist only while the drawer shows, so a closed drawer
  // holds no pictures.
  let carousel = Stack::new()
    .style(Style::new().width(WIDTH).height(THUMB.1))
    .children_keyed(
      move || {
        if alive.get() {
          (0..WALLS.len()).collect()
        } else {
          vec![]
        }
      },
      |i: &usize| *i,
      move |_cx, i| thumb(s, i.get_untracked(), pos),
    );
  let name = Text::new(move || WALLS[index(s.wall_pick.get())].title.to_string()).style(
    Style::new()
      .width(WIDTH)
      .height(NAME)
      .text_align(TextAlign::Center)
      .font(sans(13.0))
      .color(MUTED),
  );
  Button::new(
    Column::new()
      .gap(8)
      .style(move || {
        let p = m.wall.get();
        Style::new()
          .width(WIDTH)
          .height(DEPTH)
          .padding_top(PAD as u32)
          .translate(0.0, (1.0 - p) * DEPTH)
          .opacity((p * 1.4 - 0.2).clamp(0.0, 1.0))
      })
      .child(carousel)
      .child(name),
  )
  .cursor(CursorShape::Default)
  .on_scroll(move |_, steps| step(s, if steps > 0 { -1 } else { 1 }))
  .style(move || {
    let (w, h) = m.size.get();
    Style::new()
      .left((w + BAR - BORDER - WIDTH) / 2.0)
      .top(h - DEPTH)
      .width(WIDTH)
      .height(DEPTH)
      .clip(true)
  })
  .visible(move || alive.get())
}

#[cfg(test)]
mod tests {
  use super::*;

  #[test]
  fn the_carousel_wraps_both_ways() {
    assert_eq!(index(0), 0);
    assert_eq!(index(-1), 5);
    assert_eq!(index(6), 0);
    assert_eq!(index(-13), 5);
    // Around the first: the last sits to its left, the second right.
    assert_eq!(offset(5, 0.0), -1.0);
    assert_eq!(offset(1, 0.0), 1.0);
    // Past the last, the first comes in from the right.
    assert_eq!(offset(0, 5.0), 1.0);
    assert_eq!(offset(0, 5.5), 0.5);
    // The far one sits just off the left edge, out of sight.
    assert_eq!(offset(3, 0.0), -3.0);
    assert_eq!(offset(2, -7.0), -3.0);
  }

  #[test]
  fn saved_names_find_their_wallpaper() {
    assert_eq!(find("ink-valley-wallhaven-zyxk5w.jpg"), 0);
    assert_eq!(find("plum-snow-wallhaven-vq95d8.jpg"), 1);
    assert_eq!(find("rooftop-cats-wallhaven-6dd3vw.jpg"), 5);
    // A file this build no longer ships, or an old index, falls back.
    assert_eq!(find("gone.jpg"), 0);
    assert_eq!(find("3"), 0);
    assert_eq!(find(""), 0);
  }
}
