//! How often animations wake the shell: stepped easing, frame caps and
//! the global speed.

use std::cell::RefCell;
use std::rc::Rc;
use std::time::{Duration, Instant};

use super::{Harness, capture_logs, node_at};
use crate::{
  Button, Color, Easing, Icon, Point, Row, Step, Style, Transition, advance_animations, animating,
  fire_timers, next_timer,
};

/// Plays the platform's loop at 144 Hz from `start` for `ms`: each frame
/// wakes what sleeps and is due, ticks the clock while it runs, and then
/// calls `seen`. Returns how many frames woke the loop.
fn display(start: Instant, ms: u64, mut seen: impl FnMut()) -> usize {
  let frame = Duration::from_secs(1) / 144;
  let mut wakeups = 0;
  let mut now = start;
  while now <= start + Duration::from_millis(ms) {
    let due = next_timer().is_some_and(|deadline| deadline <= now);
    if due {
      fire_timers(now);
    }
    if due || animating() {
      wakeups += 1;
      if animating() {
        advance_animations(now);
      }
      seen();
    }
    now += frame;
  }
  wakeups
}

/// The values `values` took, each once, in order.
fn distinct<T: PartialEq + Clone>(values: &RefCell<Vec<T>>, value: T) {
  let mut values = values.borrow_mut();
  if values.last() != Some(&value) {
    values.push(value);
  }
}

#[test]
fn steps_hold_then_jump_a_step_at_each_step_of_the_time() {
  let steps = Easing::Steps(4);
  let at = |t: f32| steps.value_at(t);
  assert_eq!(
    [at(0.0), at(0.2), at(0.25), at(0.6), at(0.99)],
    [0.0, 0.0, 0.25, 0.5, 0.75]
  );
  assert_eq!(at(1.0), 1.0, "it lands at the end");
  assert_eq!(Easing::Steps(0).value_at(0.5), 0.0, "0 counts as 1");
  assert_eq!(Easing::Steps(0).value_at(1.0), 1.0);
}

#[test]
fn a_stepped_animation_wakes_once_a_step_not_every_frame() {
  let h = Harness::new();
  let target = h.cx.signal(0.0_f32);
  let value = h.cx.animate(
    move || target.get(),
    Transition::new(400).easing(Easing::Steps(4)),
  );
  h.runtime.flush();
  target.set(100.0);
  h.runtime.flush();
  let seen = RefCell::new(Vec::new());
  let wakeups = display(Instant::now(), 600, || distinct(&seen, value.get()));
  assert_eq!(*seen.borrow(), [0.0, 25.0, 50.0, 75.0, 100.0]);
  assert!(wakeups <= 6, "{wakeups} wakeups for 4 jumps");
  assert!(!animating() && next_timer().is_none());
}

#[test]
fn a_frame_cap_shows_and_wakes_that_many_frames_a_second() {
  let h = Harness::new();
  let target = h.cx.signal(0.0_f32);
  let capped = h.cx.animate(
    move || target.get(),
    Transition::new(1000).easing(Easing::Linear).max_fps(30),
  );
  let free = h.cx.animate(
    move || target.get(),
    Transition::new(1000).easing(Easing::Linear),
  );
  h.runtime.flush();
  target.set(100.0);
  h.runtime.flush();
  let (capped_seen, free_seen) = (RefCell::new(Vec::new()), RefCell::new(Vec::new()));
  display(Instant::now(), 1100, || {
    distinct(&capped_seen, capped.get());
    distinct(&free_seen, free.get());
  });
  let (capped_frames, free_frames) = (capped_seen.borrow().len(), free_seen.borrow().len());
  assert!(
    (25..=32).contains(&capped_frames),
    "{capped_frames} frames at 30 fps"
  );
  assert!(free_frames > 130, "{free_frames} frames uncapped");
  assert_eq!(capped.get(), 100.0, "it still lands");
  assert!(!animating() && next_timer().is_none());
}

#[test]
fn a_capped_animation_alone_wakes_only_at_its_frames() {
  let h = Harness::new();
  let target = h.cx.signal(0.0_f32);
  let value = h.cx.animate(
    move || target.get(),
    Transition::new(1000).easing(Easing::Linear).max_fps(20),
  );
  h.runtime.flush();
  target.set(1.0);
  h.runtime.flush();
  let wakeups = display(Instant::now(), 1100, || {});
  assert!((18..=23).contains(&wakeups), "{wakeups} wakeups at 20 fps");
  assert_eq!(value.get(), 1.0);
}

#[test]
fn a_stepped_cycle_and_sequence_wake_once_a_step() {
  let h = Harness::new();
  let on = h.cx.signal(true);
  let blink = h.cx.cycle(
    move || on.get(),
    Transition::new(500).easing(Easing::Steps(2)),
  );
  let pulse = Transition::new(400).easing(Easing::Steps(4));
  let walk = h
    .cx
    .sequence_now(0.0_f32, [Step::to(4.0, pulse), Step::to(0.0, pulse)]);
  h.runtime.flush();
  let (blinks, walked) = (RefCell::new(Vec::new()), RefCell::new(Vec::new()));
  let wakeups = display(Instant::now(), 1100, || {
    distinct(&blinks, blink.get());
    distinct(&walked, walk.value().get());
  });
  assert_eq!(
    *walked.borrow(),
    [0.0, 1.0, 2.0, 3.0, 4.0, 3.0, 2.0, 1.0, 0.0]
  );
  assert_eq!(*blinks.borrow(), [0.0, 0.5, 0.0, 0.5, 0.0]);
  // 8 jumps of the walk and 4 of the blink, give or take a frame's luck.
  assert!(wakeups <= 16, "{wakeups} wakeups");
  on.set(false);
  h.runtime.flush();
}

#[test]
fn a_stepped_controller_wakes_once_a_step() {
  let h = Harness::new();
  let controller = h
    .cx
    .animation_controller(Transition::new(400).easing(Easing::Steps(4)));
  controller.play();
  let seen = RefCell::new(Vec::new());
  let wakeups = display(Instant::now(), 600, || {
    distinct(&seen, controller.value().get())
  });
  assert_eq!(*seen.borrow(), [0.0, 0.25, 0.5, 0.75, 1.0]);
  assert!(wakeups <= 6, "{wakeups} wakeups");
}

#[test]
fn a_capped_style_fade_repaints_that_many_frames_a_second() {
  const NORMAL: Style = Style::new()
    .background(Color::rgb(0, 0, 0))
    .transition(Transition::new(1000).easing(Easing::Linear).max_fps(20));
  let mut h = Harness::new();
  let row = Row::new().child(
    Button::new(Icon::new("x").size(20))
      .style(NORMAL)
      .hover_style(Style::new().background(Color::rgb(200, 0, 0))),
  );
  let window = h.window(h.panel().child(row), 200.0, 30.0);
  window.take_damage();
  window.pointer_motion(Point::new(10.0, 10.0));
  let repaints = Rc::new(RefCell::new(0));
  let wakeups = display(Instant::now(), 1100, || {
    if !window.take_damage().is_empty() {
      *repaints.borrow_mut() += 1;
    }
  });
  let repaints = *repaints.borrow();
  assert!((18..=23).contains(&repaints), "{repaints} repaints");
  assert!(wakeups <= 23, "{wakeups} wakeups");
  let shown = node_at(window.view().root(), &[0, 0]).style().background;
  assert_eq!(shown, Some(Color::rgb(200, 0, 0)));
}

#[test]
fn a_slower_speed_stretches_every_animation_and_its_delay() {
  let h = Harness::new();
  let target = h.cx.signal(0.0_f32);
  let late = h.cx.animate(move || target.get(), LINEAR.delay(100));
  let spin = h.cx.cycle(|| true, LINEAR);
  let start = Instant::now();
  crate::animation::set_speed(0.5, start);
  h.runtime.flush();
  target.set(100.0);
  h.runtime.flush();
  assert!(advance_animations(start), "the cycle ticks");
  let woken = next_timer().expect("the delay sleeps") - start;
  assert_eq!(
    woken,
    Duration::from_millis(200),
    "a 100 ms delay at half speed"
  );
  tick(start, 100);
  assert!((spin.get() - 0.5).abs() < 0.01, "{}", spin.get());
  tick(start, 150);
  let still = next_timer().map(|deadline| deadline - start);
  assert_eq!(still, Some(Duration::from_millis(200)), "not woken early");
  tick(start, 200);
  tick(start, 300);
  assert!((late.get() - 50.0).abs() < 0.5, "{}", late.get());
  tick(start, 400);
  assert_eq!(late.get(), 100.0);
}

#[test]
fn a_new_speed_carries_on_from_where_a_moving_value_is() {
  let h = Harness::new();
  let target = h.cx.signal(0.0_f32);
  let value = h.cx.animate(move || target.get(), LINEAR);
  h.runtime.flush();
  target.set(100.0);
  h.runtime.flush();
  let start = Instant::now();
  tick(start, 0);
  tick(start, 50);
  assert!((value.get() - 50.0).abs() < 0.5);
  crate::animation::set_speed(0.25, start + Duration::from_millis(50));
  tick(start, 90);
  assert!((value.get() - 60.0).abs() < 0.5, "{}", value.get());
  assert!(tick(start, 240), "50 ms of time left take 200 at a quarter");
  assert!(!tick(start, 251));
  assert_eq!(value.get(), 100.0);
}

#[test]
fn a_frame_cap_keeps_real_time_in_slow_motion() {
  let h = Harness::new();
  let target = h.cx.signal(0.0_f32);
  let value = h.cx.animate(
    move || target.get(),
    Transition::new(1000).easing(Easing::Linear).max_fps(20),
  );
  crate::animation::set_speed(0.5, Instant::now());
  h.runtime.flush();
  target.set(1.0);
  h.runtime.flush();
  let seen = RefCell::new(Vec::new());
  let wakeups = display(Instant::now(), 2100, || distinct(&seen, value.get()));
  assert!(
    (37..=44).contains(&wakeups),
    "{wakeups} wakeups over 2 s at 20 fps"
  );
  assert_eq!(value.get(), 1.0);
}

#[test]
fn a_speed_that_isnt_above_0_is_logged_and_ignored() {
  let h = Harness::new();
  for speed in [0.0, -1.0, f32::NAN, f32::INFINITY] {
    let logs = capture_logs(|| h.cx.set_animation_speed(speed));
    assert!(logs.contains("ignored"), "{speed}: {logs}");
  }
  let target = h.cx.signal(0.0_f32);
  let value = h.cx.animate(move || target.get(), LINEAR);
  h.runtime.flush();
  target.set(100.0);
  h.runtime.flush();
  let start = Instant::now();
  tick(start, 0);
  tick(start, 50);
  assert!((value.get() - 50.0).abs() < 0.5, "still real time");
}

const LINEAR: Transition = Transition::new(100).easing(Easing::Linear);

/// Wakes what sleeps until `ms` past `start` and ticks the clock there.
fn tick(start: Instant, ms: u64) -> bool {
  let at = start + Duration::from_millis(ms);
  fire_timers(at);
  advance_animations(at)
}

#[test]
fn a_sleeper_in_slow_motion_wakes_at_its_real_deadline_not_before() {
  let h = Harness::new();
  let target = h.cx.signal(0.0_f32);
  h.cx.animate(move || target.get(), LINEAR.delay(100));
  let start = Instant::now();
  crate::animation::set_speed(0.5, start);
  h.runtime.flush();
  target.set(1.0);
  h.runtime.flush();
  assert!(!advance_animations(start));
  fire_timers(start + Duration::from_millis(150));
  assert!(!animating(), "still asleep at 150 ms");
  fire_timers(start + Duration::from_millis(200));
  assert!(animating(), "woken at 200 ms");
}
