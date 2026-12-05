//! A second `.style()` call lays its fields over the first's instead of
//! replacing it.

use super::{Harness, capture_logs, node_at, rect_at};
use crate::{Canvas, Color, Row, Style, Text, Transition, Window};

fn style_at(window: &Window, path: &[usize]) -> Style {
  node_at(window.view().root(), path).style()
}

const SIZE: Style = Style::new().width(40.0).height(20.0);
const RED: Color = Color::rgb(200, 0, 0);
const BLUE: Color = Color::rgb(0, 0, 200);

#[test]
fn a_second_style_keeps_the_fields_it_doesnt_set() {
  let mut h = Harness::new();
  let row = Row::new()
    .style(SIZE.background(RED))
    .style(Style::new().background(BLUE).radius(4.0));
  let window = h.window(h.panel().child(row), 200.0, 30.0);
  let style = style_at(&window, &[0]);
  assert_eq!(style.background, Some(BLUE), "the later call wins");
  assert_eq!(style.width, Some(40.0), "the earlier call's size stays");
  assert!(style.radius.is_some());
  assert_eq!(rect_at(&window, &[0]).width, 40.0);
}

#[test]
fn a_binding_over_a_value_and_a_value_over_a_binding_both_follow_their_signals() {
  let mut h = Harness::new();
  let hot = h.cx.signal(false);
  let wide = h.cx.signal(40.0_f32);
  let canvas = Canvas::new(|_| {})
    .style(move || Style::new().width(wide.get()).height(20.0).background(BLUE))
    .style(Style::new().background(RED));
  // Both set a background, so the order shows.
  let row = Row::new()
    .style(SIZE.background(Color::rgb(9, 9, 9)))
    .style(move || Style::new().background(if hot.get() { RED } else { BLUE }));
  let window = h.window(
    h.panel().child(Row::new().child(row).child(canvas)),
    200.0,
    30.0,
  );
  assert_eq!(style_at(&window, &[0, 0]).background, Some(BLUE));
  hot.set(true);
  wide.set(60.0);
  h.frame(&window);
  assert_eq!(style_at(&window, &[0, 0]).background, Some(RED));
  assert_eq!(style_at(&window, &[0, 0]).width, Some(40.0));
  let canvas = style_at(&window, &[0, 1]);
  assert_eq!((canvas.width, canvas.background), (Some(60.0), Some(RED)));
}

#[test]
fn a_second_style_sets_transition_out_too() {
  let fast = Transition::new(50);
  let slow = Transition::new(400);
  let mut h = Harness::new();
  let text = Text::new("x")
    .style(Style::new().transition_out(fast))
    .style(Style::new().transition_out(slow));
  let window = h.window(h.panel().child(text), 200.0, 30.0);
  assert_eq!(style_at(&window, &[0]).transition_out, Some(slow));
}

#[test]
fn a_panic_in_either_style_binding_is_logged_with_the_widget_path() {
  let mut h = Harness::new();
  let boom = h.cx.signal(false);
  let row = Row::new().style(SIZE).style(move || {
    if boom.get() {
      panic!("bad style");
    }
    Style::new().background(RED)
  });
  let window = h.window(h.panel().child(row), 200.0, 30.0);
  let logs = capture_logs(|| {
    boom.set(true);
    h.frame(&window);
  });
  assert!(logs.contains("bad style"), "{logs}");
  assert!(logs.contains("Row.style"), "{logs}");
  assert_eq!(
    style_at(&window, &[0]).background,
    Some(RED),
    "it keeps the last"
  );
}
