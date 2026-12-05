//! Style fades with a transition of their own for some properties:
//! `Style::transition_for`.

use std::time::{Duration, Instant};

use super::{Harness, node_at};
use crate::{
  Align, Button, Color, Easing, Icon, Point, Property, Row, Style, Transition, Window,
  advance_animations, animating,
};

const FADE: Transition = Transition::new(100).easing(Easing::Linear);
const BLACK: Color = Color::rgb(0, 0, 0);
const ORANGE: Color = Color::rgb(200, 100, 0);
/// Its background fades, and its transform follows a spring at once.
const CARD: Style = Style::new()
  .background(BLACK)
  .transition(FADE)
  .transition_for(Property::Transform, Transition::new(0));

fn shown(window: &Window) -> Style {
  node_at(window.view().root(), &[0, 0]).style()
}

/// A button in `CARD` whose scale `scale` gives, orange while hovered.
fn card(h: &mut Harness, scale: crabshell_reactive::Signal<f32>) -> Window {
  let row = Row::new().align(Align::Start).child(
    Button::new(Icon::new("x").size(20))
      .style(move || CARD.scale(scale.get()))
      .hover_style(Style::new().background(ORANGE)),
  );
  h.window(h.panel().child(row), 200.0, 30.0)
}

#[test]
fn a_property_with_its_own_instant_transition_changes_at_once() {
  let mut h = Harness::new();
  let scale = h.cx.signal(1.0_f32);
  let window = card(&mut h, scale);
  scale.set(0.9);
  h.frame(&window);
  assert_eq!(shown(&window).scale, Some(0.9), "at once");
  assert!(!animating(), "nothing fades, so nothing ticks");
}

#[test]
fn a_spring_driven_scale_leaves_the_background_fade_under_way() {
  let mut h = Harness::new();
  let scale = h.cx.signal(1.0_f32);
  let window = card(&mut h, scale);
  window.pointer_motion(Point::new(10.0, 10.0));
  let start = Instant::now();
  advance_animations(start);
  advance_animations(start + Duration::from_millis(50));
  assert_eq!(shown(&window).background, Some(Color::rgb(100, 50, 0)));
  // A press spring moves the scale every frame.
  for (frame, value) in [(60, 0.97), (75, 0.94)] {
    scale.set(value);
    h.frame(&window);
    assert_eq!(shown(&window).scale, Some(value));
    advance_animations(start + Duration::from_millis(frame));
  }
  let background = shown(&window).background.expect("a background");
  assert_eq!(
    background,
    Color::rgb(150, 75, 0),
    "the fade kept its clock"
  );
  assert!(!advance_animations(start + Duration::from_millis(100)));
  assert_eq!(shown(&window).background, Some(ORANGE));
}

#[test]
fn each_property_fades_over_its_own_transition() {
  let mut h = Harness::new();
  let hot = h.cx.signal(false);
  const SLOW: Transition = Transition::new(200).easing(Easing::Linear);
  let row = Row::new()
    .align(Align::Start)
    .child(Button::new(Icon::new("x").size(20)).style(move || {
      let style = Style::new()
        .transition(FADE)
        .transition_for(Property::Opacity, SLOW);
      if hot.get() {
        style.background(ORANGE).opacity(0.0)
      } else {
        style.background(BLACK).opacity(1.0)
      }
    }));
  let window = h.window(h.panel().child(row), 200.0, 30.0);
  hot.set(true);
  h.frame(&window);
  let start = Instant::now();
  advance_animations(start);
  advance_animations(start + Duration::from_millis(100));
  assert_eq!(shown(&window).background, Some(ORANGE), "done at 100 ms");
  assert_eq!(shown(&window).opacity, Some(0.5), "halfway at 100 ms");
  assert!(!advance_animations(start + Duration::from_millis(200)));
  assert_eq!(shown(&window).opacity, Some(0.0));
}

#[test]
fn a_property_transition_wins_over_transition_out_on_the_way_back() {
  let mut h = Harness::new();
  const OWN: Style = Style::new()
    .background(BLACK)
    .transition(Transition::new(0))
    .transition_out(Transition::new(400))
    .transition_for(Property::Background, FADE);
  let row = Row::new().align(Align::Start).child(
    Button::new(Icon::new("x").size(20))
      .style(OWN)
      .hover_style(Style::new().background(ORANGE)),
  );
  let window = h.window(h.panel().child(row), 200.0, 30.0);
  window.pointer_motion(Point::new(10.0, 10.0));
  let start = Instant::now();
  advance_animations(start);
  assert!(!advance_animations(start + Duration::from_millis(100)));
  window.pointer_leave();
  advance_animations(start + Duration::from_millis(100));
  assert!(!advance_animations(start + Duration::from_millis(200)));
  assert_eq!(shown(&window).background, Some(BLACK), "100 ms, not 400");
}

#[test]
fn merge_keeps_each_property_transition_and_the_top_one_wins() {
  const SLOW: Transition = Transition::new(400);
  let below = Style::new()
    .transition_for(Property::Opacity, FADE)
    .transition_for(Property::Color, FADE);
  let over = Style::new().transition_for(Property::Color, SLOW);
  let merged = below.merge(over);
  assert_eq!(merged.transitions[Property::Opacity as usize], Some(FADE));
  assert_eq!(merged.transitions[Property::Color as usize], Some(SLOW));
  assert_eq!(merged.transitions[Property::Background as usize], None);
}

#[test]
fn an_overshooting_fade_passes_its_target_and_lands_on_it() {
  let mut h = Harness::new();
  let big = h.cx.signal(false);
  let row = Row::new()
    .align(Align::Start)
    .child(Button::new(Icon::new("x").size(20)).style(move || {
      let style = Style::new().transition(Transition::new(100).easing(Easing::OutBack));
      style.scale(if big.get() { 2.0 } else { 1.0 })
    }));
  let window = h.window(h.panel().child(row), 200.0, 30.0);
  big.set(true);
  h.frame(&window);
  let start = Instant::now();
  advance_animations(start);
  advance_animations(start + Duration::from_millis(70));
  let scale = shown(&window).scale.expect("a scale");
  assert!(scale > 2.0, "{scale} should overshoot");
  assert!(!advance_animations(start + Duration::from_millis(100)));
  assert_eq!(shown(&window).scale, Some(2.0));
}

#[test]
fn a_group_whose_fade_ended_shows_its_style_exactly_while_another_fades() {
  let mut h = Harness::new();
  let gone = h.cx.signal(false);
  let row = Row::new()
    .align(Align::Start)
    .child(Button::new(Icon::new("x").size(20)).style(move || {
      let style = Style::new()
        .transition(FADE)
        .transition_for(Property::Opacity, Transition::new(300));
      if gone.get() {
        style.opacity(0.0)
      } else {
        style.background(BLACK)
      }
    }));
  let window = h.window(h.panel().child(row), 200.0, 30.0);
  gone.set(true);
  h.frame(&window);
  let start = Instant::now();
  advance_animations(start);
  assert!(advance_animations(start + Duration::from_millis(150)));
  assert_eq!(shown(&window).background, None, "not a transparent black");
  assert!(shown(&window).opacity.is_some_and(|opacity| opacity > 0.0));
}
