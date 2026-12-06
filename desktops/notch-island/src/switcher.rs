//! The wallpaper switcher: the wallpapers in one row that scrolls
//! sideways, the one on screen ringed in white. The wheel scrolls the row,
//! the arrow keys move a gray ring and bring it into view, Enter applies.

use crate::theme::*;
use crate::wallpaper::catalog::ALL;
use crate::{OPEN_W, State};
use crabshell::prelude::*;

const GAP: f32 = 10.0;
/// The ring around a thumbnail: a 2-pixel border and a 3-pixel gap.
const RING: f32 = 5.0;
const THUMB_W: f32 = 176.0;
const THUMB_H: f32 = 99.0;
const CELL_W: f32 = THUMB_W + 2.0 * RING;
const STEP: f32 = CELL_W + GAP;
/// Room before the first thumbnail and after the last.
const PAD: f32 = 20.0;
const ROW_W: f32 = 2.0 * PAD + ALL.len() as f32 * STEP - GAP;
const _: () = assert!(ROW_W > OPEN_W, "the thumbnails overflow the island");

/// Moves the keyboard ring, or applies the wallpaper under it.
pub fn key(s: State, e: &KeyEvent) -> bool {
  let last = ALL.len() - 1;
  match e.key {
    Key::Left => s.wall_focus.update(|f| *f = f.saturating_sub(1)),
    Key::Right => s.wall_focus.update(|f| *f = (*f + 1).min(last)),
    Key::Home => s.wall_focus.set(0),
    Key::End => s.wall_focus.set(last),
    Key::Enter | Key::Character(' ') => s.wallpaper.set(s.wall_focus.get_untracked()),
    _ => return false,
  }
  true
}

pub fn view(s: State) -> Column {
  // The focus whole, with `PAD` to spare at the island's edges.
  let focus = move || {
    Some(Rect::new(
      s.wall_focus.get() as f32 * STEP,
      0.0,
      CELL_W + 2.0 * PAD,
      THUMB_H,
    ))
  };
  let row = (0..ALL.len()).fold(
    Row::new()
      .gap(GAP as u32)
      .padding(0, PAD as u32)
      .style(Style::new().width(ROW_W)),
    |row, i| row.child(card(s, i)),
  );
  // A wheel notch, up and down too, glides one thumbnail.
  Column::new().child(
    ScrollView::new(row)
      .horizontal(true)
      .ensure_visible(focus)
      .scroll_transition(Transition::new(260).easing(Easing::OutCubic))
      .wheel_step(STEP)
      .style(Style::new().width(OPEN_W)),
  )
}

fn card(s: State, i: usize) -> Column {
  let on = move || s.wallpaper.get() == i;
  let focused = move || s.wall_focus.get() == i;
  let thumb = Stack::new()
    .style(
      Style::new()
        .width(THUMB_W)
        .height(THUMB_H)
        .radius(9.0)
        .clip(true)
        .background(FILL),
    )
    .child(
      Image::from_source(IconSource::Bytes(ALL[i].jpeg))
        .width(THUMB_W as u32)
        .height(THUMB_H as u32)
        .fit(Fit::Cover),
    )
    .child(
      Row::new()
        .align(Align::Center)
        .justify(Justify::Center)
        .style(
          Style::new()
            .left(THUMB_W - 28.0)
            .top(THUMB_H - 28.0)
            .width(20.0)
            .height(20.0)
            .radius(10.0)
            .background(BLUE)
            .shadow(Shadow::new(0.0, 1.0, 4.0, Color::rgba(0, 0, 0, 110))),
        )
        .visible(on)
        .child(
          line_symbol("check-bold", 11.0)
            .style(Style::new().font(Font::new(SYMBOLS_LINE, 11.0)).color(TEXT)),
        ),
    );
  Column::new()
    .gap(7)
    .align(Align::Center)
    .style(Style::new().width(CELL_W))
    .child(
      Button::new(thumb)
        .accessible_name(ALL[i].title)
        .style(move || {
          let ring = if on() {
            TEXT
          } else if focused() {
            TEXT3
          } else {
            Color::rgba(255, 255, 255, 0)
          };
          Style::new()
            .width(CELL_W)
            .height(THUMB_H + 2.0 * RING)
            .padding(3, 3)
            .radius(13.0)
            .border(2.0, ring)
            .transition(Transition::new(160))
        })
        .hover_style(Style::new().background(FILL2))
        .pressed_style(Style::new().background(FILL3))
        .on_click(move |_| {
          s.wall_focus.set(i);
          s.wallpaper.set(i);
        }),
    )
    .child(Text::new(ALL[i].title).ellipsis(true).style(move || {
      CAPTION
        .font(text(11.0, if on() { 600 } else { 500 }))
        .color(if on() { TEXT } else { TEXT2 })
        .max_width(CELL_W)
    }))
}
