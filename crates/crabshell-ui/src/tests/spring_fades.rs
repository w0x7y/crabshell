//! Style fades and displaced slides on a spring keep their speed through
//! a new target, as values do.

use std::time::{Duration, Instant};

use super::spring::physics;
use super::{Harness, node_at};
use crate::{
  Align, Button, Color, Icon, Row, Spring, Style, Transition, Window, advance_animations, animating,
};

const BOUNCY: Spring = Spring::new(200.0, 0.4);
const SPRING: Transition = Transition::spring(BOUNCY);

fn shown(window: &Window) -> Style {
  node_at(window.view().root(), &[0, 0]).style()
}

fn near(got: f32, want: f64, by: f64) -> bool {
  (f64::from(got) - want).abs() < by
}

/// A button whose opacity is 0.2 while `hot` and 1 otherwise, on `SPRING`.
fn fading(h: &mut Harness, hot: crabshell_reactive::Signal<bool>) -> Window {
  let row = Row::new()
    .align(Align::Start)
    .child(Button::new(Icon::new("x").size(20)).style(move || {
      let style = Style::new()
        .background(Color::rgb(0, 0, 0))
        .transition(SPRING);
      style.opacity(if hot.get() { 0.2 } else { 1.0 })
    }));
  h.window(h.panel().child(row), 200.0, 30.0)
}

#[test]
fn a_style_fade_on_a_spring_keeps_its_speed_when_turned_back() {
  let mut h = Harness::new();
  let hot = h.cx.signal(false);
  let window = fading(&mut h, hot);
  hot.set(true);
  h.frame(&window);
  let start = Instant::now();
  advance_animations(start);
  advance_animations(start + Duration::from_millis(100));
  let (x, v) = physics(BOUNCY, 1.0, 0.0, 0.2, 0.1);
  let opacity = shown(&window).opacity.expect("an opacity");
  assert!(near(opacity, x, 1e-4), "{opacity} not {x}");
  // Turned back while it falls, it falls on a while.
  hot.set(false);
  h.frame(&window);
  advance_animations(start + Duration::from_millis(116));
  let (x2, _) = physics(BOUNCY, x, v, 1.0, 0.016);
  let opacity = shown(&window).opacity.expect("an opacity");
  assert!(x2 < x && near(opacity, x2, 1e-4), "{opacity} not {x2}");
}

#[test]
fn a_style_fade_on_a_spring_stops_the_clock_the_frame_it_settles() {
  let mut h = Harness::new();
  let hot = h.cx.signal(false);
  let window = fading(&mut h, hot);
  hot.set(true);
  h.frame(&window);
  let start = Instant::now();
  for frame in 0..200_u64 {
    let still = advance_animations(start + Duration::from_millis(frame * 16));
    let (x, v) = physics(BOUNCY, 1.0, 0.0, 0.2, frame as f64 * 0.016);
    if (x - 0.2).abs() < 0.001 && v.abs() < 0.01 {
      assert!(!still && !animating(), "stopped at frame {frame}");
      assert_eq!(shown(&window).opacity, Some(0.2), "exactly on it");
      return;
    }
    assert!(still, "still moving at frame {frame}");
  }
  panic!("it never settled");
}

const BOX: Style = Style::new()
  .width(20.0)
  .height(20.0)
  .background(Color::rgb(1, 2, 3));

fn drawn_x(window: &Window, index: usize) -> f32 {
  let view = window.view();
  let child = node_at(view.root(), &[0, index]);
  let rect = child.rect();
  child.transform().map_or(rect.x, |t| t.sx * rect.x + t.tx)
}

#[test]
fn a_displaced_slide_on_a_spring_keeps_its_speed_through_a_new_place() {
  let mut h = Harness::new();
  let items = h.cx.signal(vec![1, 2, 3]);
  let row = Row::new()
    .align(Align::Start)
    .children_keyed(move || items.get(), |n| *n, |_cx, _n| Row::new().style(BOX))
    .displaced(SPRING);
  let window = h.window(h.panel().child(row), 200.0, 30.0);
  items.set(vec![2, 3]);
  h.frame(&window);
  let start = Instant::now();
  advance_animations(start);
  h.frame(&window);
  advance_animations(start + Duration::from_millis(80));
  h.frame(&window);
  let (x, v) = physics(BOUNCY, 40.0, 0.0, 20.0, 0.08);
  assert!(
    near(drawn_x(&window, 1), x, 0.01),
    "{}",
    drawn_x(&window, 1)
  );
  // 3 is sent on to 0 while it moves toward 20, at the speed it has.
  items.set(vec![3]);
  h.frame(&window);
  advance_animations(start + Duration::from_millis(200));
  h.frame(&window);
  let (want, _) = physics(BOUNCY, x, v, 0.0, 0.12);
  assert!(
    near(drawn_x(&window, 0), want, 0.01),
    "{} not {want}",
    drawn_x(&window, 0)
  );
  let mut frame = 13;
  while advance_animations(start + Duration::from_millis(frame * 16)) {
    h.frame(&window);
    frame += 1;
    assert!(frame < 500, "it settles");
  }
  h.frame(&window);
  assert_eq!(drawn_x(&window, 0), 0.0);
  assert_eq!(node_at(window.view().root(), &[0, 0]).transform(), None);
}
