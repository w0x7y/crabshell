//! A `HotEdge`: its strip's settings, the dwell, and a panicking
//! handler.

use std::time::Duration;

use super::{Counter, Harness, capture_logs};
use crate::{
  Edge, HotEdge, KeyboardFocus, Layer, Margins, Output, Point, Window, fire_timers, next_timer,
};

fn strip(h: &mut Harness, edge: HotEdge, count: &Counter) -> Window {
  let count = count.clone();
  let panel = edge.on_enter(move |_| count.hit()).window(&h.cx);
  h.window(panel, 1920.0, 1.0)
}

fn top() -> HotEdge {
  HotEdge::new(&Output::new("DP-1"), Edge::Top)
}

#[test]
fn the_strip_is_one_pixel_on_the_edge_itself_and_reserves_nothing() {
  let mut h = Harness::new();
  let window = strip(&mut h, top(), &Counter::default());
  let surface = window.surface();
  assert_eq!(surface.anchors, Edge::Top | Edge::Left | Edge::Right);
  assert_eq!((surface.width, surface.height), (0, 1));
  // -1, so a bar's zone on the same edge doesn't push it off the edge.
  assert_eq!(surface.exclusive_zone, -1);
  assert_eq!(surface.layer, Layer::Overlay);
  assert_eq!(surface.keyboard_focus, KeyboardFocus::None);
  assert_eq!(surface.namespace, "crabshell-hot-edge");

  let left = HotEdge::new(&Output::new("DP-1"), Edge::Left).span((100, 300));
  let window = strip(&mut h, left, &Counter::default());
  let surface = window.surface();
  assert_eq!(surface.anchors, Edge::Left | Edge::Top);
  assert_eq!((surface.width, surface.height), (1, 300));
  assert_eq!(surface.margins, Margins::new(100, 0, 0, 0));
}

#[test]
fn a_span_given_as_a_closure_follows_its_signal() {
  let mut h = Harness::new();
  let span = h.cx.signal((600, 720));
  let window = strip(&mut h, top().span(move || span.get()), &Counter::default());
  assert_eq!(window.surface().anchors, Edge::Top | Edge::Left);
  assert_eq!(window.surface().width, 720);
  assert_eq!(window.surface().margins, Margins::new(0, 0, 0, 600));
  span.set((0, 100));
  h.frame(&window);
  assert_eq!(window.surface().width, 100);
  assert_eq!(window.surface().margins, Margins::default());
}

#[test]
fn touching_the_edge_runs_on_enter_once_per_touch() {
  let mut h = Harness::new();
  let count = Counter::default();
  let window = strip(&mut h, top(), &count);
  window.pointer_motion(Point::new(400.0, 0.5));
  h.frame(&window);
  assert_eq!(count.get(), 1);
  window.pointer_motion(Point::new(900.0, 0.5));
  h.frame(&window);
  assert_eq!(count.get(), 1, "moving along the edge is the same touch");
  window.pointer_leave();
  h.frame(&window);
  window.pointer_motion(Point::new(900.0, 0.5));
  h.frame(&window);
  assert_eq!(count.get(), 2);
  assert_eq!(next_timer(), None, "without a dwell nothing waits");
}

#[test]
fn a_dwell_waits_and_leaving_sooner_runs_nothing_and_frees_its_timer() {
  let mut h = Harness::new();
  let count = Counter::default();
  let window = strip(&mut h, top().dwell(Duration::from_millis(200)), &count);
  let nodes = h.runtime.node_count();

  window.pointer_motion(Point::new(400.0, 0.5));
  h.frame(&window);
  assert_eq!(count.get(), 0, "not yet");
  let due = next_timer().expect("the dwell is armed");
  window.pointer_leave();
  h.frame(&window);
  assert_eq!(next_timer(), None, "leaving stops the dwell");
  fire_timers(due);
  assert_eq!(count.get(), 0);
  assert_eq!(h.runtime.node_count(), nodes, "the touch's timer is freed");

  window.pointer_motion(Point::new(400.0, 0.5));
  h.frame(&window);
  fire_timers(next_timer().expect("armed again"));
  h.frame(&window);
  assert_eq!(count.get(), 1, "a whole dwell runs it");
  assert_eq!(next_timer(), None);
}

#[test]
fn a_panicking_on_enter_is_logged_with_its_path_and_the_strip_runs_on() {
  let mut h = Harness::new();
  let panel = top().on_enter(|_| panic!("boom")).window(&h.cx);
  let window = h.window(panel, 1920.0, 1.0);
  let logs = capture_logs(|| {
    window.pointer_motion(Point::new(400.0, 0.5));
    h.frame(&window);
  });
  assert!(
    logs.contains("handler PanelWindow[DP-1].on_enter panicked and is disabled: boom"),
    "{logs}"
  );
  // Later touches run nothing and log nothing.
  let logs = capture_logs(|| {
    window.pointer_leave();
    h.frame(&window);
    window.pointer_motion(Point::new(400.0, 0.5));
    h.frame(&window);
  });
  assert!(logs.is_empty(), "{logs}");
}

#[test]
fn dropping_the_strip_frees_everything_it_made() {
  let mut h = Harness::new();
  let nodes = h.runtime.node_count();
  let child = h.cx.child();
  let panel = top()
    .dwell(Duration::from_millis(200))
    .on_enter(|_| {})
    .window(&child);
  let window = Window::new(&child, panel);
  h.frame(&window);
  window.pointer_motion(Point::new(400.0, 0.5));
  h.frame(&window);
  drop(window);
  child.owner().dispose();
  h.runtime.flush();
  assert_eq!(h.runtime.node_count(), nodes);
  assert_eq!(next_timer(), None);
}

#[test]
fn a_panicking_dwell_or_span_is_logged_with_its_path_and_the_strip_still_fires() {
  let mut h = Harness::new();
  let count = Counter::default();
  let edge = top()
    .dwell(|| -> Duration { panic!("dwell failure") })
    .span(|| -> (u32, u32) { panic!("span failure") });
  let logs = capture_logs(|| {
    let window = strip(&mut h, edge, &count);
    window.pointer_motion(Point::new(400.0, 0.5));
    h.frame(&window);
    // Without a span it covers the whole edge.
    assert_eq!(
      window.surface().anchors,
      Edge::Top | Edge::Left | Edge::Right
    );
  });
  for name in ["dwell", "span"] {
    assert!(
      logs.contains(&format!(
        "memo PanelWindow[DP-1].{name} panicked and is disabled"
      )),
      "{logs}"
    );
  }
  assert_eq!(count.get(), 1, "a dwell that never gave a value is 0");
}
