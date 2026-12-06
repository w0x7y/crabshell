//! The wallpaper and its picker. Each wallpaper is a still, pre-dotted picture
//! made by `assets/wallpaper/still.py` and built in, so nothing is read from
//! disk and nothing runs at rest. The choice is saved by file name.
//!
//! The picker is a carousel of halftone thumbnails along the bottom: three
//! in view, the pick in the middle, a little larger and ringed in white. It
//! wraps endlessly, gliding the same way past either end.

use crate::theme::*;
use crate::{Panel, State};
use crabshell::prelude::*;

pub const WALLS: [(&str, &[u8]); 6] = [
  (
    "moon-railing.png",
    include_bytes!("../assets/wallpaper/moon-railing.png"),
  ),
  (
    "light-beam.png",
    include_bytes!("../assets/wallpaper/light-beam.png"),
  ),
  (
    "asleep.png",
    include_bytes!("../assets/wallpaper/asleep.png"),
  ),
  (
    "framed.png",
    include_bytes!("../assets/wallpaper/framed.png"),
  ),
  (
    "crouch.png",
    include_bytes!("../assets/wallpaper/crouch.png"),
  ),
  (
    "leaning.png",
    include_bytes!("../assets/wallpaper/leaning.png"),
  ),
];

const THUMB: (f32, f32) = (224.0, 126.0);
/// The middle tile's scale; the others are 1.
const GROW: f32 = 1.15;
const GAP: f32 = 14.0;
pub const PAD: f32 = 18.0;
/// From one tile's center to the next: half the grown middle tile, the gap,
/// half a side tile.
const PITCH: f32 = THUMB.0 * GROW / 2.0 + GAP + THUMB.0 / 2.0;
pub const W: f32 = 2.0 * PITCH + THUMB.0 + 2.0 * PAD;
pub const H: f32 = THUMB.1 * GROW + 2.0 * PAD;

/// The index of a saved file name; an unknown one is the first.
pub fn find(name: &str) -> usize {
  WALLS.iter().position(|(n, _)| *n == name).unwrap_or(0)
}

pub fn saved(cx: &Cx) -> Signal<String> {
  cx.saved_state("wallpaper", WALLS[0].0.to_string())
}

pub fn window(cx: &Cx, o: &Output) -> PanelWindow {
  let wall = saved(cx);
  Wallpaper::from_source(move || Some(IconSource::Bytes(WALLS[find(&wall.get())].1)))
    .window(cx, o)
    .namespace("glyph-dots-wallpaper")
    .mask(Some(Region::empty()))
    .style(Style::new().background(BLACK))
}

/// Shares the wallpaper in use with the greeter.
pub fn share(cx: &Cx) {
  let wall = saved(cx);
  cx.share_wallpaper_source(move || Some(IconSource::Bytes(WALLS[find(&wall.get())].1)));
}

/// The wallpaper at a carousel position; positions run on past both ends.
pub fn wall_at(at: i32) -> usize {
  at.rem_euclid(WALLS.len() as i32) as usize
}

/// Where a reopened carousel stands: on the wallpaper in use, in the same
/// lap as `at`.
pub fn reopen(at: i32, used: usize) -> i32 {
  at - wall_at(at) as i32 + used as i32
}

#[derive(Clone, Copy)]
pub struct Picker {
  /// The pick, unwrapped: one step per key, never reset by a wrap.
  at: Signal<i32>,
  /// `at`, eased.
  pos: ReadSignal<f32>,
  wall: Signal<String>,
}

pub fn picker(cx: &Cx, s: State) -> Picker {
  let at = cx.signal(0);
  let wall = saved(cx);
  let glide = cx.animation(
    move || at.get() as f32,
    Transition::new(260).easing(Easing::Bezier(0.3, 0.0, 0.2, 1.0)),
  );
  // Each open starts on the wallpaper in use, without a glide.
  cx.effect(move || {
    if s.is(Panel::Walls) {
      at.set(reopen(at.get_untracked(), find(&wall.get_untracked())));
      glide.jump();
    }
  });
  Picker {
    at,
    pos: glide.value(),
    wall,
  }
}

impl Picker {
  fn apply(self, s: State) {
    self
      .wall
      .set(WALLS[wall_at(self.at.get_untracked())].0.to_string());
    s.close();
  }
}

pub fn key(s: State, p: Picker, event: &KeyEvent) -> bool {
  match event.key {
    Key::Right | Key::Tab if !event.modifiers.shift => p.at.update(|a| *a += 1),
    Key::Left | Key::Tab => p.at.update(|a| *a -= 1),
    Key::Enter => p.apply(s),
    _ => return false,
  }
  true
}

/// One of five tiles: the three in view and one waiting past each edge,
/// `slot` places from the middle. A tile follows the glide and hands its
/// place to the next once the middle passes halfway.
fn tile(cx: &Cx, s: State, p: Picker, slot: i32) -> Button {
  let at = cx.memo(move || p.pos.get().round() as i32 + slot);
  // How far from the middle, in tiles: 0 in the middle, 1 at the sides.
  let off = move || at.get() as f32 - p.pos.get();
  let near = move || (1.0 - off().abs()).max(0.0);
  let image = Image::from_source(move || Some(IconSource::Bytes(WALLS[wall_at(at.get())].1)))
    // Decoded at the thumbnail's size, lifted from the desktop's 30%
    // gray to a light gray, and dotted like the launcher's icons.
    .decode_size((THUMB.0 as u32, THUMB.1 as u32))
    .fit(Fit::Cover)
    .brightness(2.4)
    .halftone(2.0)
    .width(THUMB.0 as u32)
    .height(THUMB.1 as u32);
  Button::new(image)
    .accessible_name(move || WALLS[wall_at(at.get())].0.to_string())
    .style(move || {
      let k = near();
      Style::new()
        .left(W / 2.0 + off() * PITCH - THUMB.0 / 2.0)
        .top((H - THUMB.1) / 2.0)
        .width(THUMB.0)
        .height(THUMB.1)
        .radius(14.0)
        .clip(true)
        .background(BLACK)
        .border(2.0, INK.with_alpha(k))
        .scale(1.0 + (GROW - 1.0) * k)
        .opacity(0.55 + 0.45 * k)
    })
    // The middle applies; a side tile steps toward itself.
    .on_click(move |_| match at.get_untracked() - p.at.get_untracked() {
      0 => p.apply(s),
      d => p.at.update(|a| *a += d.signum()),
    })
}

pub fn panel(cx: &Cx, s: State, p: Picker) -> Stack {
  (-2..=2).fold(Stack::new(), |row, slot| row.child(tile(cx, s, p, slot)))
}

#[cfg(test)]
mod tests {
  use super::*;

  #[test]
  fn carousel_wraps_both_ways() {
    let n = WALLS.len() as i32;
    // Past the last comes the first, before the first the last, forever.
    assert_eq!(wall_at(n - 1), WALLS.len() - 1);
    assert_eq!(wall_at(n), 0);
    assert_eq!(wall_at(-1), WALLS.len() - 1);
    assert_eq!(wall_at(-n), 0);
    assert_eq!(wall_at(5 * n + 2), 2);
    assert_eq!(wall_at(-5 * n - 2), WALLS.len() - 2);
  }

  #[test]
  fn reopening_lands_on_the_wallpaper_in_use() {
    let n = WALLS.len() as i32;
    for at in [-2 * n - 1, -1, 0, 3, n, 4 * n + 5] {
      for used in 0..WALLS.len() {
        let to = reopen(at, used);
        assert_eq!(wall_at(to), used);
        assert!((to - at).abs() < n, "{at} -> {to}");
      }
    }
  }

  #[test]
  fn saved_name_finds_its_wallpaper() {
    assert_eq!(find("asleep.png"), 2);
    assert_eq!(find("leaning.png"), WALLS.len() - 1);
    // A renamed or removed file falls back to the first.
    assert_eq!(find("still-1920x1080.png"), 0);
    assert_eq!(find(""), 0);
  }
}
