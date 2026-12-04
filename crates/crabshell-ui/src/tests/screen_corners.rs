//! `ScreenCorners`: the four windows' settings, what they draw, when they
//! draw again, a panicking property and what disposing frees.

use super::{Harness, capture_logs, node_at};
use crate::{
  CanvasOp, Color, Content, Edge, KeyboardFocus, Layer, Output, PathCommand, Point, Region,
  ScreenCorners, Window,
};

const PINK: Color = Color::rgb(0xf5, 0xc2, 0xe7);

fn windows(h: &mut Harness, corners: ScreenCorners) -> Vec<Window> {
  corners
    .windows(&h.cx, &Output::new("DP-1"))
    .into_iter()
    .map(|panel| h.window(panel, 0.0, 0.0))
    .collect()
}

/// What the corner window drew at its last run.
fn ops(window: &Window) -> Vec<CanvasOp> {
  match node_at(window.view().root(), &[0]).content() {
    Content::Canvas(canvas) => canvas.ops.to_vec(),
    _ => panic!("the window's child is a canvas"),
  }
}

/// Lays `window` out at the size it asks for, as the compositor gives it.
fn configure(h: &mut Harness, window: &Window) {
  let surface = window.surface();
  window.set_size(crate::Size::new(
    surface.width as f32,
    surface.height as f32,
  ));
  h.frame(window);
}

#[test]
fn four_overlay_squares_sit_in_the_corners_and_take_no_space_keys_or_clicks() {
  let mut h = Harness::new();
  let windows = windows(&mut h, ScreenCorners::new(12));
  let anchors: Vec<_> = windows.iter().map(|w| w.surface().anchors).collect();
  assert_eq!(
    anchors,
    [
      Edge::Top | Edge::Left,
      Edge::Top | Edge::Right,
      Edge::Bottom | Edge::Right,
      Edge::Bottom | Edge::Left,
    ]
  );
  for window in &windows {
    let surface = window.surface();
    assert_eq!((surface.width, surface.height), (12, 12));
    assert_eq!(surface.layer, Layer::Overlay);
    assert_eq!(surface.exclusive_zone, -1);
    assert_eq!(surface.keyboard_focus, KeyboardFocus::None);
    assert_eq!(surface.namespace, "crabshell-corners");
    assert_eq!(surface.mask, Some(Region::empty()));
  }
}

#[test]
fn each_corner_fills_the_outside_of_its_quarter_circle_in_black() {
  let mut h = Harness::new();
  let windows = windows(&mut h, ScreenCorners::new(10));
  // Each path starts at the window's corner on the screen's corner, then
  // follows the circle around the opposite corner of the window.
  let expected = [
    ((0.0, 0.0), (10.0, 10.0), 180.0),
    ((10.0, 0.0), (0.0, 10.0), 270.0),
    ((10.0, 10.0), (0.0, 0.0), 0.0),
    ((0.0, 10.0), (10.0, 0.0), 90.0),
  ];
  for (window, (corner, center, start)) in windows.iter().zip(expected) {
    configure(&mut h, window);
    let drawn = ops(window);
    let [CanvasOp::Fill(path, paint)] = drawn.as_slice() else {
      panic!("one fill");
    };
    assert_eq!(*paint, Color::rgb(0, 0, 0).into());
    assert_eq!(
      path.commands(),
      [
        PathCommand::MoveTo(Point::new(corner.0, corner.1)),
        PathCommand::Arc {
          center: Point::new(center.0, center.1),
          radius: 10.0,
          start,
          sweep: 90.0,
        },
        PathCommand::Close,
      ]
    );
  }
}

#[test]
fn radius_and_color_follow_their_signals_and_nothing_else_redraws() {
  let mut h = Harness::new();
  let radius = h.cx.signal(12);
  let color = h.cx.signal(PINK);
  let other = h.cx.signal(0);
  let corners = ScreenCorners::new(move || {
    other.get();
    radius.get()
  })
  .color(move || color.get());
  let window = windows(&mut h, corners).remove(0);
  configure(&mut h, &window);
  assert!(matches!(&ops(&window)[..], [CanvasOp::Fill(_, paint)] if *paint == PINK.into()));
  window.take_damage();

  other.set(1);
  h.frame(&window);
  assert!(!window.has_damage(), "an equal radius draws nothing again");

  color.set(Color::rgb(0, 0, 0));
  h.frame(&window);
  assert!(window.has_damage(), "a new color repaints");
  window.take_damage();

  // 0 turns the corners off: a one-pixel window that draws nothing.
  radius.set(0);
  configure(&mut h, &window);
  assert_eq!((window.surface().width, window.surface().height), (1, 1));
  assert!(ops(&window).is_empty());

  radius.set(20);
  configure(&mut h, &window);
  assert_eq!(window.surface().width, 20);
  assert_eq!(ops(&window).len(), 1);
}

#[test]
fn a_panicking_radius_is_logged_with_its_path_and_draws_nothing() {
  let mut h = Harness::new();
  let logs = capture_logs(|| {
    let corners = ScreenCorners::new(|| -> u32 { panic!("boom") });
    let windows = windows(&mut h, corners);
    for window in &windows {
      configure(&mut h, window);
      assert_eq!(window.surface().width, 1);
      assert!(ops(window).is_empty());
    }
  });
  assert!(
    logs.contains("memo PanelWindow[DP-1].radius panicked and is disabled: boom"),
    "{logs}"
  );
}

#[test]
fn a_panicking_color_is_logged_with_its_path_and_draws_nothing() {
  let mut h = Harness::new();
  let logs = capture_logs(|| {
    let corners = ScreenCorners::new(8).color(|| -> Color { panic!("boom") });
    let window = windows(&mut h, corners).remove(0);
    configure(&mut h, &window);
    assert!(ops(&window).is_empty());
  });
  assert!(
    logs.contains("memo PanelWindow[DP-1].color panicked and is disabled: boom"),
    "{logs}"
  );
}

#[test]
fn disposing_the_context_frees_everything_the_corners_made() {
  let mut h = Harness::new();
  let before = h.runtime.node_count();
  let scope = h.cx.child();
  let radius = scope.signal(12);
  let windows: Vec<Window> = ScreenCorners::new(move || radius.get())
    .windows(&scope, &Output::new("DP-1"))
    .into_iter()
    .map(|panel| Window::new(&scope, panel))
    .collect();
  for window in &windows {
    configure(&mut h, window);
  }
  drop(windows);
  scope.owner().dispose();
  h.runtime.flush();
  assert_eq!(h.runtime.node_count(), before);
}
