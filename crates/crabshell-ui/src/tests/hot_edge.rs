//! A `HotEdge`: its strip's settings, the dwell, the close delay, and a
//! panicking handler; and `PanelWindow::reserve_edge`'s strip.

use std::time::Duration;

use super::{Counter, Harness, capture_logs};
use crate::{
  Button, Edge, HotEdge, KeyboardFocus, Layer, Margins, Output, PanelWindow, Point, PointerButton,
  Region, Spacer, Window, fire_timers, next_timer,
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

#[test]
fn leaving_after_on_enter_runs_on_leave_once_and_leaving_sooner_runs_nothing() {
  let mut h = Harness::new();
  let (entered, left) = (Counter::default(), Counter::default());
  let (enter, leave) = (entered.clone(), left.clone());
  let panel = top()
    .dwell(Duration::from_millis(200))
    .on_enter(move |_| enter.hit())
    .on_leave(move |_| leave.hit())
    .window(&h.cx);
  let window = h.window(panel, 1920.0, 1.0);

  window.pointer_motion(Point::new(400.0, 0.5));
  h.frame(&window);
  window.pointer_leave();
  h.frame(&window);
  assert_eq!(
    (entered.get(), left.get()),
    (0, 0),
    "a touch shorter than the dwell"
  );

  window.pointer_motion(Point::new(400.0, 0.5));
  h.frame(&window);
  fire_timers(next_timer().expect("the dwell is armed"));
  h.frame(&window);
  window.pointer_motion(Point::new(500.0, 0.5));
  h.frame(&window);
  assert_eq!((entered.get(), left.get()), (1, 0));
  window.pointer_leave();
  h.frame(&window);
  assert_eq!((entered.get(), left.get()), (1, 1));
  window.pointer_leave();
  h.frame(&window);
  assert_eq!(left.get(), 1, "one leave per touch");
}

#[test]
fn a_child_given_to_the_window_keeps_the_edge_detecting_the_pointer() {
  let mut h = Harness::new();
  let (entered, left, clicked) = (Counter::default(), Counter::default(), Counter::default());
  let (enter, leave, click) = (entered.clone(), left.clone(), clicked.clone());
  // A drawer in the strip's own window: a button filling it.
  let panel = top()
    .on_enter(move |_| enter.hit())
    .on_leave(move |_| leave.hit())
    .window(&h.cx)
    .height(300)
    .child(Button::new(Spacer::new()).on_click(move |_| click.hit()));
  let window = h.window(panel, 1920.0, 300.0);
  window.pointer_motion(Point::new(400.0, 0.5));
  h.frame(&window);
  window.pointer_motion(Point::new(400.0, 200.0));
  h.frame(&window);
  window.pointer_button(PointerButton::Left, true);
  window.pointer_button(PointerButton::Left, false);
  h.frame(&window);
  assert_eq!((entered.get(), left.get(), clicked.get()), (1, 0, 1));
  window.pointer_leave();
  h.frame(&window);
  assert_eq!(left.get(), 1);
}

#[test]
fn a_panicking_on_leave_is_logged_with_its_path_and_on_enter_runs_on() {
  let mut h = Harness::new();
  let entered = Counter::default();
  let enter = entered.clone();
  let panel = top()
    .on_enter(move |_| enter.hit())
    .on_leave(|_| panic!("gone"))
    .window(&h.cx);
  let window = h.window(panel, 1920.0, 1.0);
  let logs = capture_logs(|| {
    window.pointer_motion(Point::new(400.0, 0.5));
    h.frame(&window);
    window.pointer_leave();
    h.frame(&window);
  });
  assert!(
    logs.contains("handler PanelWindow[DP-1].on_leave panicked and is disabled: gone"),
    "{logs}"
  );
  window.pointer_motion(Point::new(400.0, 0.5));
  h.frame(&window);
  assert_eq!(entered.get(), 2);
}

#[test]
fn dropping_the_window_with_the_pointer_on_it_runs_on_leave() {
  let mut h = Harness::new();
  let left = Counter::default();
  let leave = left.clone();
  let panel = top().on_leave(move |_| leave.hit()).window(&h.cx);
  let window = h.window(panel, 1920.0, 1.0);
  window.pointer_motion(Point::new(400.0, 0.5));
  h.frame(&window);
  drop(window);
  h.runtime.flush();
  assert_eq!(left.get(), 1);
}

/// A strip on the top edge counting its enters and leaves.
fn counted(h: &mut Harness, edge: HotEdge) -> (Window, Counter, Counter) {
  let (entered, left) = (Counter::default(), Counter::default());
  let (enter, leave) = (entered.clone(), left.clone());
  let panel = edge
    .on_enter(move |_| enter.hit())
    .on_leave(move |_| leave.hit())
    .window(&h.cx);
  (h.window(panel, 1920.0, 1.0), entered, left)
}

#[test]
fn a_close_delay_runs_on_leave_only_once_the_pointer_stays_away() {
  let mut h = Harness::new();
  let edge = top().close_delay(Duration::from_millis(300));
  let (window, entered, left) = counted(&mut h, edge);
  let made = h.runtime.node_count();
  window.pointer_motion(Point::new(400.0, 0.5));
  h.frame(&window);
  window.pointer_leave();
  h.frame(&window);
  assert_eq!((entered.get(), left.get()), (1, 0), "not yet");
  let due = next_timer().expect("the close delay is armed");

  // Back in time: the touch goes on, with neither handler run again.
  window.pointer_motion(Point::new(500.0, 0.5));
  h.frame(&window);
  assert_eq!(next_timer(), None, "coming back stops the delay");
  fire_timers(due);
  h.frame(&window);
  assert_eq!((entered.get(), left.get()), (1, 0));
  assert_eq!(h.runtime.node_count(), made, "the delay's timer is freed");

  window.pointer_leave();
  h.frame(&window);
  fire_timers(next_timer().expect("armed again"));
  h.frame(&window);
  assert_eq!((entered.get(), left.get()), (1, 1));
  assert_eq!(next_timer(), None, "nothing waits after the leave");
  assert_eq!(h.runtime.node_count(), made);

  window.pointer_motion(Point::new(400.0, 0.5));
  h.frame(&window);
  assert_eq!(entered.get(), 2, "a new touch after the leave");
}

#[test]
fn a_disabled_edge_lets_the_pointer_through_and_runs_nothing_new() {
  let mut h = Harness::new();
  let enabled = h.cx.signal(false);
  let edge = top()
    .dwell(Duration::from_millis(200))
    .enabled(move || enabled.get());
  let (window, entered, left) = counted(&mut h, edge);
  assert_eq!(window.surface().mask, Some(Region::empty()));
  window.pointer_motion(Point::new(400.0, 0.5));
  h.frame(&window);
  assert_eq!(next_timer(), None, "no dwell while disabled");

  enabled.set(true);
  h.frame(&window);
  assert_eq!(window.surface().mask, None, "the whole strip again");
  fire_timers(next_timer().expect("the pointer on it starts the dwell"));
  h.frame(&window);
  assert_eq!((entered.get(), left.get()), (1, 0));

  // Turning it off under the pointer ends the touch as a leave.
  enabled.set(false);
  h.frame(&window);
  assert_eq!((entered.get(), left.get()), (1, 1));
  assert_eq!(window.surface().mask, Some(Region::empty()));

  // A dwell under way stops when it turns off.
  enabled.set(true);
  h.frame(&window);
  assert!(next_timer().is_some());
  enabled.set(false);
  h.frame(&window);
  assert_eq!(next_timer(), None);
  assert_eq!((entered.get(), left.get()), (1, 1));
}

#[test]
fn a_panicking_close_delay_or_enabled_is_logged_with_its_path_and_the_strip_works() {
  let mut h = Harness::new();
  let edge = top()
    .close_delay(|| -> Duration { panic!("delay failure") })
    .enabled(|| -> bool { panic!("enabled failure") });
  let logs = capture_logs(|| {
    let (window, entered, left) = counted(&mut h, edge);
    window.pointer_motion(Point::new(400.0, 0.5));
    h.frame(&window);
    window.pointer_leave();
    h.frame(&window);
    assert_eq!(
      (entered.get(), left.get()),
      (1, 1),
      "enabled, with no delay"
    );
  });
  for name in ["close_delay", "enabled"] {
    assert!(
      logs.contains(&format!(
        "memo PanelWindow[DP-1].{name} panicked and is disabled"
      )),
      "{logs}"
    );
  }
}

#[test]
fn a_reserved_edge_is_a_strip_that_holds_its_zone_and_takes_nothing() {
  let mut h = Harness::new();
  let px = h.cx.signal(40_u32);
  let panel = PanelWindow::reserve_edge(&Output::new("DP-1"), Edge::Left, move || px.get());
  let window = h.window(panel, 1.0, 1080.0);
  let surface = window.surface();
  assert_eq!(surface.anchors, Edge::Left | Edge::Top | Edge::Bottom);
  assert_eq!((surface.width, surface.height), (1, 0));
  assert_eq!(surface.exclusive_zone, 40);
  assert_eq!(surface.layer, Layer::Bottom);
  assert_eq!(surface.mask, Some(Region::empty()));
  assert_eq!(surface.keyboard_focus, KeyboardFocus::None);
  assert_eq!(surface.namespace, "crabshell-reserve");
  px.set(12);
  h.frame(&window);
  assert_eq!(window.surface().exclusive_zone, 12);

  let bottom = PanelWindow::reserve_edge(&Output::new("DP-1"), Edge::Bottom, 8);
  let window = h.window(bottom, 1920.0, 1.0);
  let surface = window.surface();
  assert_eq!(surface.anchors, Edge::Bottom | Edge::Left | Edge::Right);
  assert_eq!((surface.width, surface.height), (0, 1));
  assert_eq!(surface.exclusive_zone, 8);
}

#[test]
fn a_panicking_reserved_size_is_logged_with_its_path() {
  let mut h = Harness::new();
  let logs = capture_logs(|| {
    let panel = PanelWindow::reserve_edge(&Output::new("DP-1"), Edge::Top, || -> u32 {
      panic!("size failure")
    });
    let window = h.window(panel, 1920.0, 1.0);
    // Without a size it reserves its own pixel.
    assert_eq!(window.surface().exclusive_zone, 1);
  });
  assert!(
    logs.contains("effect PanelWindow[DP-1].exclusive_zone panicked and is disabled"),
    "{logs}"
  );
}
