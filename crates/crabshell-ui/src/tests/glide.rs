//! A scroll view's `ensure_visible` and `scroll_transition`: scrolling
//! the least that shows a rectangle, and gliding there or by a wheel's
//! notches on the animation clock.

use std::time::{Duration, Instant};

use crabshell_reactive::Signal;

use super::{Harness, capture_logs, wheel};
use crate::{
  Align, Column, Easing, Icon, Point, Rect, Row, ScrollView, Style, Transition, Window,
  advance_animations, animating, next_timer,
};

const GLIDE: Transition = Transition::new(160).easing(Easing::Linear);

/// A 20 by 50 view of 30 icons of 20 pixels, scrolling 550, that keeps
/// `show` in view.
fn view(
  h: &mut Harness,
  offset: Signal<f32>,
  show: Signal<Option<Rect>>,
  tune: fn(ScrollView) -> ScrollView,
) -> Window {
  let column = (0..30).fold(Column::new(), |column, _| {
    column.child(Icon::new("x").size(20))
  });
  let view = tune(
    ScrollView::new(column)
      .offset(offset)
      .ensure_visible(move || show.get()),
  )
  .style(Style::new().width(20.0).height(50.0));
  let row = Row::new().align(Align::Start).child(view);
  h.window(h.panel().child(row), 100.0, 100.0)
}

fn icon(n: f32) -> Option<Rect> {
  Some(Rect::new(0.0, n * 20.0, 20.0, 20.0))
}

/// Ticks the clock at `at` milliseconds after `start`, then a frame.
fn tick(h: &mut Harness, window: &Window, start: Instant, at: u64) {
  advance_animations(start + Duration::from_millis(at));
  h.frame(window);
}

#[test]
fn ensure_visible_scrolls_the_least_that_shows_its_rect_at_once_by_default() {
  let mut h = Harness::new();
  let (offset, show) = (h.cx.signal(0.0), h.cx.signal(None));
  let window = view(&mut h, offset, show, |view| view);
  assert_eq!(offset.get(), 0.0, "None scrolls nothing");
  show.set(icon(5.0));
  h.frame(&window);
  assert_eq!(offset.get(), 70.0, "its bottom at the box's");
  show.set(icon(4.0));
  h.frame(&window);
  assert_eq!(offset.get(), 70.0, "already shown");
  show.set(icon(2.0));
  h.frame(&window);
  assert_eq!(offset.get(), 40.0, "its top at the box's");
  show.set(Some(Rect::new(0.0, 200.0, 20.0, 100.0)));
  h.frame(&window);
  assert_eq!(
    offset.get(),
    200.0,
    "a rect longer than the box shows its top"
  );
  show.set(icon(40.0));
  h.frame(&window);
  assert_eq!(offset.get(), 550.0, "past the end, the end");
  assert!(!animating());
}

#[test]
fn with_a_scroll_transition_it_glides_once_shown_and_then_wakes_nothing() {
  let mut h = Harness::new();
  let (offset, show) = (h.cx.signal(0.0), h.cx.signal(icon(15.0)));
  let window = view(&mut h, offset, show, |view| view.scroll_transition(GLIDE));
  assert_eq!(offset.get(), 270.0, "a view not yet shown jumps");
  assert!(!animating());

  show.set(icon(0.0));
  h.frame(&window);
  assert!(animating());
  let start = Instant::now();
  tick(&mut h, &window, start, 0);
  assert_eq!(offset.get(), 270.0);
  tick(&mut h, &window, start, 80);
  assert_eq!(offset.get(), 135.0, "halfway through a linear glide");
  // A rect shown from where the glide goes doesn't start it over.
  show.set(Some(Rect::new(0.0, -40.0, 20.0, 20.0)));
  h.frame(&window);
  tick(&mut h, &window, start, 160);
  assert_eq!(offset.get(), 0.0);
  assert!(
    !animating() && next_timer().is_none(),
    "nothing left to wake"
  );
}

#[test]
fn wheel_notches_glide_add_up_and_stop_for_a_write() {
  let mut h = Harness::new();
  let (offset, show) = (h.cx.signal(0.0), h.cx.signal(None));
  let window = view(&mut h, offset, show, |view| view.scroll_transition(GLIDE));
  window.pointer_motion(Point::new(10.0, 10.0));
  window.pointer_scroll(wheel(120));
  assert_eq!(offset.get(), 0.0, "it glides rather than jumps");
  let start = Instant::now();
  tick(&mut h, &window, start, 0);
  tick(&mut h, &window, start, 80);
  assert_eq!(offset.get(), 24.0);
  // A second notch goes on from where the first was going.
  window.pointer_scroll(wheel(120));
  tick(&mut h, &window, start, 100);
  tick(&mut h, &window, start, 260);
  assert_eq!(offset.get(), 96.0);
  assert!(!animating());

  // A write at rest leaves nothing of the glide to add to.
  offset.set(120.0);
  h.frame(&window);
  window.pointer_scroll(wheel(-120));
  tick(&mut h, &window, start, 300);
  tick(&mut h, &window, start, 380);
  assert_eq!(offset.get(), 96.0);
  offset.set(10.0);
  tick(&mut h, &window, start, 400);
  assert_eq!(offset.get(), 10.0, "the write stopped it");
  assert!(!animating());
}

#[test]
fn a_capped_glide_sleeps_between_its_frames() {
  let mut h = Harness::new();
  let (offset, show) = (h.cx.signal(0.0), h.cx.signal(None));
  let window = view(&mut h, offset, show, |view| {
    view.scroll_transition(GLIDE.max_fps(10))
  });
  show.set(icon(10.0));
  h.frame(&window);
  let start = Instant::now();
  tick(&mut h, &window, start, 0);
  assert!(!animating(), "asleep until its next frame");
  assert!(next_timer().is_some());
}

#[test]
fn a_panicking_ensure_visible_or_scroll_transition_is_logged_with_its_path() {
  let mut h = Harness::new();
  let offset = h.cx.signal(0.0);
  let logs = capture_logs(|| {
    let column = (0..30).fold(Column::new(), |column, _| {
      column.child(Icon::new("x").size(20))
    });
    let view = ScrollView::new(column)
      .offset(offset)
      .ensure_visible(|| -> Option<Rect> { panic!("rect failure") })
      .scroll_transition(|| -> Transition { panic!("transition failure") })
      .style(Style::new().width(20.0).height(50.0));
    let row = Row::new().align(Align::Start).child(view);
    let window = h.window(h.panel().child(row), 100.0, 100.0);
    window.pointer_motion(Point::new(10.0, 10.0));
    window.pointer_scroll(wheel(120));
  });
  for prop in ["ensure_visible", "scroll_transition"] {
    let path = format!("PanelWindow[DP-1]/Row/ScrollView[0].{prop}");
    assert!(logs.contains(&path), "{logs}");
  }
  assert_eq!(offset.get(), 48.0, "the wheel still scrolls, at once");
}

#[test]
fn wheel_step_sets_how_far_a_notch_scrolls_and_glides_add_up() {
  let mut h = Harness::new();
  let (offset, show) = (h.cx.signal(0.0), h.cx.signal(None));
  let window = view(&mut h, offset, show, |view| view.wheel_step(20.0));
  window.pointer_motion(Point::new(10.0, 10.0));
  window.pointer_scroll(wheel(120));
  h.frame(&window);
  assert_eq!(offset.get(), 20.0, "one icon a notch");
  window.pointer_scroll(wheel(-60));
  h.frame(&window);
  assert_eq!(offset.get(), 10.0, "half a notch, half a step");

  let mut h = Harness::new();
  let offset = h.cx.signal(0.0);
  let step = h.cx.signal(20.0);
  let column = (0..30).fold(Column::new(), |column, _| {
    column.child(Icon::new("x").size(20))
  });
  let scroll = ScrollView::new(column)
    .offset(offset)
    .scroll_transition(GLIDE)
    .wheel_step(move || step.get())
    .style(Style::new().width(20.0).height(50.0));
  let row = Row::new().align(Align::Start).child(scroll);
  let window = h.window(h.panel().child(row), 100.0, 100.0);
  window.pointer_motion(Point::new(10.0, 10.0));
  window.pointer_scroll(wheel(120));
  let start = Instant::now();
  tick(&mut h, &window, start, 0);
  // A second notch during the glide goes on from where it was going.
  window.pointer_scroll(wheel(120));
  tick(&mut h, &window, start, 20);
  tick(&mut h, &window, start, 400);
  assert_eq!(offset.get(), 40.0);
  step.set(30.0);
  h.frame(&window);
  window.pointer_scroll(wheel(120));
  tick(&mut h, &window, start, 420);
  tick(&mut h, &window, start, 800);
  assert_eq!(offset.get(), 70.0, "a closure is read again as it changes");
  assert!(!animating());
}

#[test]
fn a_horizontal_view_steps_sideways_for_a_turned_wheel() {
  let mut h = Harness::new();
  let offset = h.cx.signal(0.0);
  let row = (0..30).fold(Row::new(), |row, _| row.child(Icon::new("x").size(20)));
  let scroll = ScrollView::new(row)
    .horizontal(true)
    .offset(offset)
    .wheel_step(20.0)
    .style(Style::new().width(50.0).height(20.0));
  let window = h.window(
    h.panel()
      .child(Row::new().align(Align::Start).child(scroll)),
    100.0,
    100.0,
  );
  window.pointer_motion(Point::new(10.0, 10.0));
  window.pointer_scroll(wheel(240));
  h.frame(&window);
  assert_eq!(offset.get(), 40.0, "two notches, two icons along");
}

#[test]
fn a_panicking_wheel_step_is_logged_and_a_notch_scrolls_48() {
  let mut h = Harness::new();
  let offset = h.cx.signal(0.0);
  let logs = capture_logs(|| {
    let column = (0..30).fold(Column::new(), |column, _| {
      column.child(Icon::new("x").size(20))
    });
    let view = ScrollView::new(column)
      .offset(offset)
      .wheel_step(|| -> f32 { panic!("step failure") })
      .style(Style::new().width(20.0).height(50.0));
    let row = Row::new().align(Align::Start).child(view);
    let window = h.window(h.panel().child(row), 100.0, 100.0);
    window.pointer_motion(Point::new(10.0, 10.0));
    window.pointer_scroll(wheel(120));
  });
  let path = "PanelWindow[DP-1]/Row/ScrollView[0].wheel_step";
  assert!(logs.contains(path), "{logs}");
  assert_eq!(offset.get(), 48.0);
}
