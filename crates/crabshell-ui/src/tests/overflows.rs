//! `Text::overflows`: layout writes whether a text fits its box.

use std::cell::Cell;
use std::rc::Rc;

use super::{Counter, Harness};
use crate::{Align, Elide, Row, Style, Text};

const NARROW: Style = Style::new().width(40.0);

#[test]
fn a_line_wider_than_its_box_overflows_until_it_fits() {
  let mut h = Harness::new();
  let overflows = h.cx.signal(false);
  let content = h.cx.signal(String::from("far too long to fit"));
  let text = Text::new(move || content.get())
    .style(NARROW)
    .overflows(overflows);
  let row = Row::new().align(Align::Start).child(text);
  let window = h.window(h.panel().child(row), 200.0, 30.0);
  assert!(overflows.get_untracked());
  content.set(String::from("ok"));
  h.frame(&window);
  assert!(!overflows.get_untracked());
}

#[test]
fn an_elided_text_overflows_while_its_ellipsis_shows() {
  let mut h = Harness::new();
  let overflows = h.cx.signal(false);
  let width = h.cx.signal(40.0);
  let text = Text::new("far too long to fit")
    .elide(Elide::End)
    .style(move || Style::new().width(width.get()))
    .overflows(overflows);
  let row = Row::new().align(Align::Start).child(text);
  let window = h.window(h.panel().child(row), 400.0, 30.0);
  assert!(overflows.get_untracked());
  width.set(300.0);
  h.frame(&window);
  assert!(!overflows.get_untracked());
}

#[test]
fn a_wrapped_text_overflows_past_its_last_line() {
  let mut h = Harness::new();
  let overflows = h.cx.signal(false);
  let lines = h.cx.signal(2);
  let text = Text::new("one two three four five six")
    .max_lines(move || lines.get())
    .style(NARROW)
    .overflows(overflows);
  let row = Row::new().align(Align::Start).child(text);
  let window = h.window(h.panel().child(row), 200.0, 200.0);
  assert!(overflows.get_untracked());
  lines.set(20);
  h.frame(&window);
  assert!(!overflows.get_untracked());
}

#[test]
fn only_a_change_is_written() {
  let mut h = Harness::new();
  let overflows = h.cx.signal(false);
  let content = h.cx.signal(String::from("far too long to fit"));
  let writes = Counter(Rc::new(Cell::new(0)));
  let counted = Counter(Rc::clone(&writes.0));
  h.cx.effect(move || {
    overflows.get();
    counted.hit();
  });
  let text = Text::new(move || content.get())
    .style(NARROW)
    .overflows(overflows);
  let row = Row::new().align(Align::Start).child(text);
  let window = h.window(h.panel().child(row), 200.0, 30.0);
  let after_first = writes.get();
  assert_eq!(after_first, 2, "the first run, then true");
  content.set(String::from("still far too long to fit"));
  h.frame(&window);
  assert_eq!(
    writes.get(),
    after_first,
    "still overflowing writes nothing"
  );
}
