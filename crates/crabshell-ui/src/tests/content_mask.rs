//! `PanelWindow::mask_content`: the mask follows what the content draws,
//! where it is drawn.

use super::{Harness, capture_logs};
use crate::{
  Align, Color, Column, Output, PanelWindow, Region, Reveal, Row, Stack, Style, Text, Transition,
  Window,
};

const BOX: Style = Style::new()
  .width(100.0)
  .height(40.0)
  .background(Color::rgb(0x20, 0x20, 0x20));
const TOP_LEFT: Style = Style::new()
  .align_self(Align::Start)
  .justify_self(Align::Start);

fn panel() -> PanelWindow {
  PanelWindow::new(&Output::new("DP-1"))
    .width(400)
    .height(300)
    .mask_content(true)
}

/// Whether the window's mask takes the pointer at `(x, y)`.
fn hits(window: &Window, x: i32, y: i32) -> bool {
  let mask = window.surface().mask.expect("a mask");
  mask
    .rects(400, 300)
    .iter()
    .any(|&[rx, ry, w, h]| (rx..rx + w).contains(&x) && (ry..ry + h).contains(&y))
}

#[test]
fn the_mask_is_what_the_content_draws_and_follows_it() {
  let mut h = Harness::new();
  let hidden = h.cx.signal(false);
  let dx = h.cx.signal(0.0_f32);
  let column = Column::new()
    .gap(10)
    .style(TOP_LEFT)
    .child(Stack::new().style(move || BOX.translate(dx.get(), 0.0)))
    // Transparent, so it draws nothing and takes nothing.
    .child(Row::new().style(Style::new().width(100.0).height(20.0)))
    // Hidden, everything inside it goes too.
    .child(
      Stack::new()
        .visible(move || !hidden.get())
        .child(Stack::new().style(BOX)),
    )
    .child(Text::new("text"));
  let window = h.window(panel().child(column), 400.0, 300.0);
  assert!(hits(&window, 50, 20), "the first box");
  assert!(!hits(&window, 50, 45), "the gap");
  assert!(!hits(&window, 50, 60), "the transparent row");
  assert!(hits(&window, 50, 100), "the second box");
  assert!(!hits(&window, 150, 20), "beside the boxes");
  assert!(hits(&window, 2, 135), "the text");
  assert!(!hits(&window, 300, 250));

  hidden.set(true);
  h.frame(&window);
  // The text moves up to 80, and the box was at 80 to 120.
  assert!(!hits(&window, 50, 115), "a hidden box takes nothing");
  // Only a transform moves: no layout, and the mask follows.
  dx.set(200.0);
  h.frame(&window);
  assert!(hits(&window, 250, 20));
  assert!(!hits(&window, 50, 20));
}

#[test]
fn a_fixed_panel_masks_to_a_child_of_its_own_size() {
  let mut h = Harness::new();
  let width = h.cx.signal(100.0_f32);
  let body = Stack::new().style(move || {
    BOX
      .width(width.get())
      .radius(10.0)
      .align_self(Align::Start)
      .justify_self(Align::Center)
  });
  let window = h.window(panel().child(body), 400.0, 300.0);
  assert!(hits(&window, 200, 20));
  assert!(!hits(&window, 140, 20));
  assert!(
    !hits(&window, 151, 1),
    "a rounded corner lets clicks through"
  );
  width.set(300.0);
  h.frame(&window);
  assert_eq!(window.surface().width, 400, "the surface keeps its size");
  assert!(hits(&window, 60, 20));
  assert!(!hits(&window, 40, 20));
}

#[test]
fn opacity_zero_and_clipping_take_content_out_of_the_mask() {
  let mut h = Harness::new();
  let faded = h.cx.signal(false);
  let clipped = Stack::new()
    .style(TOP_LEFT.width(100.0).height(30.0).clip(true))
    .child(Stack::new().style(BOX.height(200.0)));
  let faded_box = Stack::new().style(move || {
    BOX
      .left(200.0)
      .top(0.0)
      .opacity(if faded.get() { 0.0 } else { 1.0 })
  });
  let body = Stack::new()
    .style(Style::new().grow(1.0))
    .child(clipped)
    .child(faded_box);
  let window = h.window(panel().child(body), 400.0, 300.0);
  assert!(hits(&window, 50, 20));
  assert!(!hits(&window, 50, 100), "cut by the clip around it");
  assert!(hits(&window, 250, 20));
  faded.set(true);
  h.frame(&window);
  assert!(!hits(&window, 250, 20), "at opacity 0");
}

#[test]
fn a_mask_given_wins_and_off_is_the_whole_window() {
  let mut h = Harness::new();
  let on = h.cx.signal(true);
  let given = h.cx.signal(None::<Region>);
  let window = h.window(
    panel()
      .mask_content(move || on.get())
      .mask(move || given.get())
      .child(Stack::new().style(BOX.align_self(Align::Start).justify_self(Align::Start))),
    400.0,
    300.0,
  );
  assert!(hits(&window, 50, 20));
  assert!(!hits(&window, 300, 200));
  given.set(Some(Region::rect(300, 200, 10, 10)));
  h.frame(&window);
  assert!(hits(&window, 305, 205));
  assert!(!hits(&window, 50, 20));
  given.set(None);
  on.set(false);
  h.frame(&window);
  assert_eq!(window.surface().mask, None, "the whole window");
}

#[test]
fn a_closed_popover_still_lets_every_click_through() {
  let mut h = Harness::new();
  let open = h.cx.signal(true);
  let window = h.window(
    panel()
      .popover(open, Reveal::pop().transition(Transition::new(0)))
      .child(Stack::new().style(BOX.align_self(Align::Start).justify_self(Align::Start))),
    400.0,
    300.0,
  );
  assert!(hits(&window, 50, 20));
  assert!(!hits(&window, 300, 200));
  open.set(false);
  h.frame(&window);
  assert_eq!(window.surface().mask, Some(Region::empty()));
}

#[test]
fn a_panicking_mask_content_is_logged_with_its_path_and_the_window_takes_every_click() {
  let mut h = Harness::new();
  let logs = capture_logs(|| {
    let window = h.window(
      panel().mask_content(|| -> bool { panic!("mask failure") }),
      400.0,
      300.0,
    );
    assert_eq!(window.surface().mask, None);
  });
  assert!(
    logs.contains("effect PanelWindow[DP-1].mask_content panicked and is disabled"),
    "{logs}"
  );
}
