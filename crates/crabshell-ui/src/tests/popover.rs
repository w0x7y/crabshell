//! A popover panel: its motion, keys, focus and clicks while open and
//! closed, and a panicking key handler.

use std::time::{Duration, Instant};

use crabshell_reactive::Signal;

use super::{Harness, capture_logs};
use crate::{
  Color, Edge, IntoProp, Key, KeyEvent, KeyboardFocus, Modifiers, Output, PanelWindow, Region,
  Reveal, Style, Text, Transition, Window, advance_animations,
};

const PANEL: Style = Style::new().background(Color::rgb(0x20, 0x20, 0x20));

fn key(key: Key) -> KeyEvent {
  KeyEvent {
    key,
    text: None,
    modifiers: Modifiers::default(),
    repeat: false,
  }
}

/// A 300 by 200 popover, open, laid out once.
fn popover(
  h: &mut Harness,
  reveal: impl IntoProp<Reveal>,
  panel: PanelWindow,
) -> (Window, Signal<bool>) {
  let open = h.cx.signal(true);
  let panel = panel
    .width(300)
    .height(200)
    .style(PANEL)
    .popover(open, reveal)
    .child(Text::new("hello"));
  let window = h.window(panel, 300.0, 200.0);
  h.frame(&window);
  (window, open)
}

/// The moving body around the panel's child.
fn body(window: &Window) -> Style {
  window
    .view()
    .root()
    .children()
    .next()
    .expect("the body")
    .style()
}

/// Ticks the animation clock `ms` on from `start`; its first tick is
/// time 0.
fn after(h: &mut Harness, window: &Window, start: Instant, ms: u64) {
  advance_animations(start + Duration::from_millis(ms));
  h.frame(window);
}

#[test]
fn a_popover_slides_in_from_its_edge_with_its_style_and_back_out() {
  let mut h = Harness::new();
  let start = Instant::now();
  let (window, open) = popover(
    &mut h,
    Reveal::slide(Edge::Top),
    PanelWindow::new(&Output::new("DP-1")),
  );
  assert_eq!(
    body(&window).background,
    PANEL.background,
    "the style moves with it"
  );
  assert_eq!(window.view().root().style().background, None);
  let ty = |window: &Window| body(window).translate.map(|at| at.y);
  assert_eq!(ty(&window), Some(-200.0), "starts above the panel");
  after(&mut h, &window, start, 0);
  after(&mut h, &window, start, 100);
  let halfway = ty(&window).expect("moving");
  assert!(halfway > -200.0 && halfway < 0.0, "{halfway}");
  after(&mut h, &window, start, 400);
  assert_eq!(ty(&window), Some(0.0));

  open.set(false);
  h.frame(&window);
  let start = Instant::now();
  after(&mut h, &window, start, 0);
  after(&mut h, &window, start, 400);
  assert_eq!(ty(&window), Some(-200.0), "back out");
}

#[test]
fn a_pop_fades_and_grows_in() {
  let mut h = Harness::new();
  let start = Instant::now();
  let (window, _) = popover(
    &mut h,
    Reveal::pop(),
    PanelWindow::new(&Output::new("DP-1")),
  );
  assert_eq!(body(&window).opacity, Some(0.0));
  assert_eq!(body(&window).scale, Some(0.9));
  after(&mut h, &window, start, 0);
  after(&mut h, &window, start, 400);
  assert_eq!(body(&window).opacity, Some(1.0));
  assert_eq!(body(&window).scale, Some(1.0));
}

#[test]
fn open_it_holds_the_keys_and_grabs_closed_it_lets_everything_through() {
  let mut h = Harness::new();
  let (window, open) = popover(
    &mut h,
    Reveal::pop(),
    PanelWindow::new(&Output::new("DP-1")),
  );
  assert_eq!(window.surface().keyboard_focus, KeyboardFocus::Exclusive);
  assert_eq!(window.surface().mask, None);
  assert_eq!(window.focus_grab(), Some(open), "a click outside closes it");
  open.set(false);
  h.frame(&window);
  assert_eq!(window.surface().keyboard_focus, KeyboardFocus::None);
  assert_eq!(window.surface().mask, Some(Region::empty()));

  // Settings of its own hold while it is open.
  let grab = h.cx.signal(false);
  let own = h
    .panel()
    .keyboard_focus(KeyboardFocus::OnDemand)
    .mask(Some(Region::rect(0, 0, 10, 10)))
    .focus_grab(grab);
  let (window, _) = popover(&mut h, Reveal::pop(), own);
  assert_eq!(window.surface().keyboard_focus, KeyboardFocus::OnDemand);
  assert_eq!(window.surface().mask, Some(Region::rect(0, 0, 10, 10)));
  assert_eq!(window.focus_grab(), Some(grab));
}

#[test]
fn escape_closes_it_and_other_keys_reach_the_panels_on_key() {
  let mut h = Harness::new();
  let keys = std::rc::Rc::new(std::cell::RefCell::new(Vec::new()));
  let seen = keys.clone();
  let panel = h.panel().on_key(move |_, key| {
    seen.borrow_mut().push(key.key.clone());
    true
  });
  let (window, open) = popover(&mut h, Reveal::pop(), panel);
  window.keyboard_enter();
  window.key(&key(Key::Character('a')));
  window.key(&key(Key::Escape));
  assert!(!open.get_untracked());
  assert_eq!(*keys.borrow(), [Key::Character('a')]);
}

#[test]
fn a_panicking_on_key_is_logged_with_its_path_and_escape_still_closes() {
  let mut h = Harness::new();
  let panel = h.panel().on_key(|_, _| panic!("boom"));
  let (window, open) = popover(&mut h, Reveal::pop(), panel);
  window.keyboard_enter();
  let logs = capture_logs(|| {
    window.key(&key(Key::Character('a')));
  });
  assert!(
    logs.contains("handler PanelWindow[DP-1].on_key panicked and is disabled: boom"),
    "{logs}"
  );
  window.key(&key(Key::Escape));
  assert!(!open.get_untracked());
}

#[test]
fn dropping_a_popover_frees_everything_it_made() {
  let mut h = Harness::new();
  let nodes = h.runtime.node_count();
  let (window, _) = popover(
    &mut h,
    Reveal::slide(Edge::Left),
    PanelWindow::new(&Output::new("DP-1")),
  );
  drop(window);
  h.runtime.flush();
  assert_eq!(h.runtime.node_count(), nodes + 1, "all but the open signal");
}

#[test]
fn a_reveal_given_as_a_closure_follows_its_signal_and_a_panic_in_it_is_logged() {
  let mut h = Harness::new();
  let how = h.cx.signal(Reveal::pop());
  let panel = PanelWindow::new(&Output::new("DP-1"));
  let (window, _) = popover(&mut h, move || how.get(), panel);
  assert_eq!(body(&window).opacity, Some(0.0));
  how.set(Reveal::slide(Edge::Right));
  h.frame(&window);
  assert_eq!(body(&window).translate.map(|at| at.x), Some(300.0));

  let panel = PanelWindow::new(&Output::new("DP-1"));
  let logs = capture_logs(|| {
    popover(&mut h, || -> Reveal { panic!("reveal failure") }, panel);
  });
  assert!(logs.contains("PanelWindow[DP-1].reveal panicked"), "{logs}");
}

#[test]
fn a_popover_moves_in_and_out_over_its_own_transitions() {
  let mut h = Harness::new();
  let start = Instant::now();
  let reveal = Reveal::slide(Edge::Top)
    .enter(Transition::new(100))
    .exit(Transition::new(0));
  let (window, open) = popover(&mut h, reveal, PanelWindow::new(&Output::new("DP-1")));
  let ty = |window: &Window| body(window).translate.map(|at| at.y);
  after(&mut h, &window, start, 0);
  after(&mut h, &window, start, 50);
  let halfway = ty(&window).expect("moving");
  assert!(halfway > -200.0 && halfway < 0.0, "{halfway}");
  after(&mut h, &window, start, 100);
  assert_eq!(ty(&window), Some(0.0), "in after its 100 ms");
  open.set(false);
  h.frame(&window);
  assert_eq!(ty(&window), Some(-200.0), "out at once, with no clock");
  assert_eq!(window.surface().mask, Some(Region::empty()));
  assert_eq!(window.surface().keyboard_focus, KeyboardFocus::None);

  // `transition` sets both.
  let both = Reveal::pop().transition(Transition::new(0));
  assert_eq!(
    (both.enter, both.exit),
    (Transition::new(0), Transition::new(0))
  );
  assert_eq!(Reveal::pop().enter, Reveal::TRANSITION);
}
