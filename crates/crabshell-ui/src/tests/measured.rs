//! `measured`: a widget's natural size, what it takes with nothing
//! limiting it, written even while it is hidden or squeezed.

use crabshell_reactive::Signal;

use super::{Counter, Harness};
// Through the prelude, as a config reaches it.
use crate::prelude::{Rect, Size};
use crate::{Align, Column, Icon, Row, Style, Text};

fn size_signal(h: &Harness) -> Signal<Size> {
  h.cx.signal(Size::default())
}

/// Counts the changes `signal` notifies, from an effect that reads it.
fn watch(h: &Harness, signal: Signal<Size>) -> Counter {
  let runs = Counter::default();
  let counter = runs.clone();
  h.cx.effect(move || {
    signal.get();
    counter.hit();
  });
  h.runtime.flush();
  runs
}

#[test]
fn a_stretched_row_measures_what_its_content_takes() {
  let mut h = Harness::new();
  let (measured, geometry) = (size_signal(&h), h.cx.signal(Rect::default()));
  let row = Row::new()
    .padding(4, 8)
    .gap(2)
    .child(Icon::new("a").size(10))
    .child(Icon::new("b").size(12))
    .measured(measured)
    .geometry(geometry);
  h.window(h.panel().child(row), 200.0, 30.0);
  assert_eq!(geometry.get_untracked(), Rect::new(0.0, 0.0, 200.0, 30.0));
  assert_eq!(measured.get_untracked(), Size::new(40.0, 20.0));
}

#[test]
fn a_squeezed_text_measures_its_whole_line() {
  let mut h = Harness::new();
  let (measured, free) = (size_signal(&h), h.cx.signal(Rect::default()));
  const LINE: &str = "a line far longer than the box it sits in";
  let row = Row::new()
    .align(Align::Start)
    .child(Text::new(LINE).ellipsis(true).measured(measured));
  let window = h.window(h.panel().child(row), 50.0, 30.0);
  let shown = super::rect_at(&window, &[0, 0]);
  assert_eq!(shown.width, 50.0, "squeezed to the box");
  // The same line with room to spare, for its width.
  let wide = Row::new()
    .align(Align::Start)
    .child(Text::new(LINE).geometry(free));
  h.window(h.panel().child(wide), 2000.0, 30.0);
  let line = free.get_untracked();
  assert!(line.width > 50.0);
  assert_eq!(measured.get_untracked(), Size::new(line.width, line.height));
}

#[test]
fn a_hidden_widget_measures_and_follows_its_content() {
  let mut h = Harness::new();
  let measured = size_signal(&h);
  let (side, shown) = (h.cx.signal(20), h.cx.signal(false));
  let column = Column::new()
    .padding(5, 5)
    .child(Icon::new("a").size(move || side.get()))
    // A hidden child inside takes no room, as when shown.
    .child(Icon::new("b").size(40).visible(false))
    .visible(move || shown.get())
    .measured(measured);
  let window = h.window(h.panel().child(column), 200.0, 200.0);
  assert_eq!(measured.get_untracked(), Size::new(30.0, 30.0));
  let runs = watch(&h, measured);
  side.set(30);
  h.frame(&window);
  assert_eq!(
    measured.get_untracked(),
    Size::new(40.0, 40.0),
    "hidden still"
  );
  assert_eq!(runs.get(), 2);
  // Showing it changes nothing it measures.
  shown.set(true);
  h.frame(&window);
  assert_eq!(runs.get(), 2);
}

#[test]
fn a_layout_that_changes_nothing_inside_writes_nothing() {
  let mut h = Harness::new();
  let measured = size_signal(&h);
  let (width, faded) = (h.cx.signal(10), h.cx.signal(false));
  let row = Row::new()
    .align(Align::Start)
    .child(Icon::new("a").size(move || width.get()))
    .child(
      Row::new()
        .child(Icon::new("b").size(12))
        .style(move || {
          let opacity = if faded.get() { 0.5 } else { 1.0 };
          Style::new().opacity(opacity)
        })
        .measured(measured),
    );
  let window = h.window(h.panel().child(row), 200.0, 30.0);
  let runs = watch(&h, measured);
  // A sibling moves it, and a style that lays nothing out changes.
  width.set(20);
  h.frame(&window);
  faded.set(true);
  h.frame(&window);
  assert_eq!(runs.get(), 1);
  assert_eq!(measured.get_untracked(), Size::new(12.0, 12.0));
}

#[test]
fn a_removed_widget_writes_no_more() {
  let mut h = Harness::new();
  let measured = size_signal(&h);
  let (on, side) = (h.cx.signal(true), h.cx.signal(10));
  let row = Row::new().children_keyed(
    move || if on.get() { vec![1] } else { Vec::new() },
    |n| *n,
    move |_cx, _| Icon::new("a").size(move || side.get()).measured(measured),
  );
  let window = h.window(h.panel().child(row), 200.0, 30.0);
  assert_eq!(measured.get_untracked(), Size::new(10.0, 10.0));
  on.set(false);
  h.frame(&window);
  side.set(30);
  h.frame(&window);
  assert_eq!(measured.get_untracked(), Size::new(10.0, 10.0));
}

#[test]
fn a_removed_measured_widget_with_a_hidden_sibling_does_not_panic() {
  let mut h = Harness::new();
  let measured = size_signal(&h);
  let on = h.cx.signal(true);
  let row = Row::new()
    .child(Row::new().visible(false).child(Text::new("hidden")))
    .child_when(
      move || on.get(),
      move |_cx| Icon::new("a").size(16).measured(measured),
    );
  let window = h.window(h.panel().child(row), 200.0, 30.0);
  assert_eq!(measured.get_untracked(), Size::new(16.0, 16.0));
  on.set(false);
  h.frame(&window);
}
