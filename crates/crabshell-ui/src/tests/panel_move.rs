//! Dragging a panel with a position by a handle.

use crabshell_reactive::Signal;

use super::{Counter, Harness, capture_logs};
use crate::{Button, Edge, Margins, Point, PointerButton, Size, Text, Window};

/// A 300 by 200 panel at `at` on a 1920 by 1080 output, whose whole body
/// is a handle that counts its clicks.
fn panel(h: &mut Harness, at: Point, clicks: &Counter) -> (Window, Signal<Point>) {
  let position = h.cx.signal(at);
  let clicks = clicks.clone();
  let handle = Button::new(Text::new("drag me"))
    .on_press(|cx| cx.start_move())
    .on_click(move |_| clicks.hit());
  let panel = h
    .panel()
    .anchors(Edge::Bottom | Edge::Right)
    .margins(Margins::all(40))
    .width(300)
    .height(200)
    .position(position)
    .child(handle);
  let window = h.window(panel, 300.0, 200.0);
  window.set_output_size(Size::new(1920.0, 1080.0));
  (window, position)
}

fn press_at(window: &Window, at: Point) {
  window.pointer_motion(at);
  window.pointer_button(PointerButton::Left, true);
}

#[test]
fn a_positioned_panel_sits_at_its_position_from_the_top_left() {
  let mut h = Harness::new();
  let (window, position) = panel(&mut h, Point::new(100.4, 60.6), &Counter::default());
  let surface = window.surface();
  // Its own anchors and margins give way to the position.
  assert_eq!(surface.anchors, Edge::Top | Edge::Left);
  assert_eq!(surface.margins, Margins::new(61, 0, 0, 100));
  assert_eq!(
    surface.exclusive_zone, -1,
    "other panels' zones don't shift it"
  );
  position.set(Point::new(200.0, 10.0));
  h.frame(&window);
  assert!(window.take_surface_changed());
  assert_eq!(window.surface().margins, Margins::new(10, 0, 0, 200));
}

#[test]
fn a_position_off_the_output_shows_inside_it() {
  let mut h = Harness::new();
  let (window, position) = panel(&mut h, Point::new(5000.0, -20.0), &Counter::default());
  assert_eq!(window.surface().margins, Margins::new(0, 0, 0, 1620));
  assert_eq!(
    position.get_untracked(),
    Point::new(5000.0, -20.0),
    "the signal keeps what the config set"
  );
  position.set(Point::new(f32::NAN, 2000.0));
  h.frame(&window);
  assert_eq!(window.surface().margins, Margins::new(880, 0, 0, 0));
  // A smaller output pulls it in.
  window.take_surface_changed();
  window.set_output_size(Size::new(1280.0, 720.0));
  assert!(window.take_surface_changed());
  assert_eq!(window.surface().margins, Margins::new(520, 0, 0, 0));
}

#[test]
fn dragging_the_handle_moves_the_panel_inside_the_output_without_a_click() {
  let mut h = Harness::new();
  let clicks = Counter::default();
  let nodes = h.runtime.node_count();
  let (window, position) = panel(&mut h, Point::new(100.0, 100.0), &clicks);
  assert!(!window.moving());
  press_at(&window, Point::new(20.0, 10.0));
  assert!(window.moving());
  window.move_by(Point::new(30.5, -20.25));
  window.move_by(Point::new(0.25, 0.0));
  assert_eq!(position.get_untracked(), Point::new(130.75, 79.75));
  h.frame(&window);
  assert_eq!(window.surface().margins, Margins::new(80, 0, 0, 131));
  // Past the edges it stops, and coming back moves it at once.
  window.move_by(Point::new(-500.0, 5000.0));
  assert_eq!(position.get_untracked(), Point::new(0.0, 880.0));
  window.move_by(Point::new(10.0, -10.0));
  assert_eq!(position.get_untracked(), Point::new(10.0, 870.0));
  window.pointer_button(PointerButton::Left, false);
  assert!(!window.moving());
  assert_eq!(clicks.get(), 0, "a drag isn't a click");
  window.move_by(Point::new(10.0, 10.0));
  assert_eq!(position.get_untracked(), Point::new(10.0, 870.0), "ended");

  // A plain click still clicks, and leaving ends a drag.
  press_at(&window, Point::new(20.0, 10.0));
  window.pointer_leave();
  assert!(!window.moving());
  drop(window);
  h.runtime.flush();
  // All but the position signal, which the test made.
  assert_eq!(h.runtime.node_count(), nodes + 1);
}

#[test]
fn a_panel_without_a_position_ignores_start_move() {
  let mut h = Harness::new();
  let panel = h
    .panel()
    .child(Button::new(Text::new("x")).on_press(|cx| cx.start_move()));
  let window = h.window(panel, 300.0, 30.0);
  let logs = capture_logs(|| press_at(&window, Point::new(5.0, 5.0)));
  assert!(logs.contains("works only in a floating window"), "{logs}");
  assert!(!window.moving());
}

#[test]
fn a_handle_that_panics_after_start_move_is_logged_and_the_drag_goes_on() {
  let mut h = Harness::new();
  let position = h.cx.signal(Point::new(100.0, 100.0));
  let handle = Button::new(Text::new("x")).on_press(|cx| {
    cx.start_move();
    panic!("boom");
  });
  let panel = h
    .panel()
    .width(300)
    .height(200)
    .position(position)
    .child(handle);
  let window = h.window(panel, 300.0, 200.0);
  let logs = capture_logs(|| press_at(&window, Point::new(5.0, 5.0)));
  assert!(
    logs.contains("handler PanelWindow[DP-1]/Button.on_press panicked and is disabled: boom"),
    "{logs}"
  );
  window.move_by(Point::new(5.0, 0.0));
  assert_eq!(position.get_untracked(), Point::new(105.0, 100.0));
}
