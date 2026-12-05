//! `cx.popover`'s life without a compositor: `shown`, `on_close`, the exit
//! transition's wait, and `cx.popover_group`'s one open member.

use std::cell::Cell;
use std::panic::Location;
use std::rc::Rc;
use std::time::{Duration, Instant};

use crabshell_reactive::{Runtime, Signal};
use crabshell_ui::{
  Cx, Edge, IntoProp, Output, PanelWindow, Reveal, Spring, Transition, fire_timers,
};

use super::capture_logs;
use crate::popover::{Popover, group, show};

fn popover(cx: &Cx, open: Signal<bool>, reveal: Reveal) -> Popover {
  // Without a shell, per_output logs that and builds nothing.
  show(
    cx,
    open,
    reveal.into_prop(),
    |_cx: &Cx, output: &Output| PanelWindow::new(output),
    Location::caller(),
  )
}

#[test]
fn shown_stays_true_until_the_exit_ends_and_on_close_runs_then() {
  let runtime = Runtime::current();
  let nodes = runtime.node_count();
  let cx = Cx::new(runtime.new_owner());
  let open = cx.signal(false);
  let reveal = Reveal::slide(Edge::Top).exit(Transition::new(100).delay(50));
  let closed = Rc::new(Cell::new(0));
  let count = Rc::clone(&closed);
  let shown = popover(&cx, open, reveal)
    .on_close(move |_| count.set(count.get() + 1))
    .shown();
  runtime.flush();
  let idle = runtime.node_count();
  assert!(!shown.get_untracked());

  open.set(true);
  runtime.flush();
  assert!(shown.get_untracked());
  open.set(false);
  runtime.flush();
  assert!(shown.get_untracked(), "moving out");
  assert_eq!(closed.get(), 0);
  fire_timers(Instant::now() + Duration::from_millis(100));
  runtime.flush();
  assert!(shown.get_untracked(), "the delay counts too");
  fire_timers(Instant::now() + Duration::from_millis(200));
  runtime.flush();
  assert!(!shown.get_untracked());
  assert_eq!(closed.get(), 1);
  assert_eq!(runtime.node_count(), idle, "the wait is freed");

  // Opened again while moving out, it stays and nothing closes.
  open.set(true);
  runtime.flush();
  open.set(false);
  runtime.flush();
  open.set(true);
  runtime.flush();
  fire_timers(Instant::now() + Duration::from_millis(200));
  runtime.flush();
  assert!(shown.get_untracked());
  assert_eq!(closed.get(), 1);
  cx.owner().dispose();
  runtime.flush();
  assert_eq!(runtime.node_count(), nodes);
}

#[test]
fn an_instant_exit_frees_at_once() {
  let runtime = Runtime::current();
  let cx = Cx::new(runtime.new_owner());
  let open = cx.signal(true);
  let closed = Rc::new(Cell::new(0));
  let count = Rc::clone(&closed);
  let reveal = Reveal::pop().transition(Transition::new(0));
  let shown = popover(&cx, open, reveal)
    .on_close(move |_| count.set(count.get() + 1))
    .shown();
  runtime.flush();
  assert!(shown.get_untracked());
  open.set(false);
  runtime.flush();
  assert!(!shown.get_untracked());
  assert_eq!(closed.get(), 1);
  cx.owner().dispose();
}

#[test]
fn a_spring_exit_keeps_the_panels_until_the_spring_settles() {
  let runtime = Runtime::current();
  let cx = Cx::new(runtime.new_owner());
  let open = cx.signal(true);
  let exit = Transition::spring(Spring::default());
  let shown = popover(&cx, open, Reveal::pop().exit(exit)).shown();
  runtime.flush();
  open.set(false);
  runtime.flush();
  let settles = exit.duration();
  assert!(settles > Duration::from_millis(200), "{settles:?}");
  fire_timers(Instant::now() + settles - Duration::from_millis(50));
  runtime.flush();
  assert!(shown.get_untracked(), "still moving out");
  fire_timers(Instant::now() + settles + Duration::from_millis(50));
  runtime.flush();
  assert!(!shown.get_untracked());
  cx.owner().dispose();
}

#[test]
fn a_panicking_on_close_is_logged_with_its_call_site_and_the_popover_runs_on() {
  let runtime = Runtime::current();
  let cx = Cx::new(runtime.new_owner());
  let open = cx.signal(true);
  let reveal = Reveal::pop().transition(Transition::new(0));
  let shown = popover(&cx, open, reveal)
    .on_close(|_| panic!("close failure"))
    .shown();
  runtime.flush();
  let logs = capture_logs(|| {
    open.set(false);
    runtime.flush();
  });
  assert!(
    logs.contains("cx.popover at crates/crabshell/src/tests/popover.rs:")
      && logs.contains("on_close panicked and is disabled: close failure"),
    "{logs}"
  );
  open.set(true);
  runtime.flush();
  assert!(shown.get_untracked(), "it opens again");
  cx.owner().dispose();
}

#[test]
fn opening_one_member_of_a_group_closes_the_others() {
  let runtime = Runtime::current();
  let cx = Cx::new(runtime.new_owner());
  // Without a shell, ipc logs that it registers nothing.
  let [a, b, c] = group(&cx, ["a", "b", "c"], Location::caller());
  runtime.flush();
  a.set(true);
  runtime.flush();
  assert_eq!(
    [a, b, c].map(|open| open.get_untracked()),
    [true, false, false]
  );
  b.set(true);
  runtime.flush();
  assert_eq!(
    [a, b, c].map(|open| open.get_untracked()),
    [false, true, false]
  );
  b.set(false);
  runtime.flush();
  assert_eq!([a, b, c].map(|open| open.get_untracked()), [false; 3]);
  // Two opened in one turn leave one open.
  a.set(true);
  c.set(true);
  runtime.flush();
  let open = [a, b, c].iter().filter(|open| open.get_untracked()).count();
  assert_eq!(open, 1);
  cx.owner().dispose();
}

#[test]
fn a_panicking_reveal_is_logged_with_its_call_site_and_the_popover_pops() {
  let runtime = Runtime::current();
  let cx = Cx::new(runtime.new_owner());
  let open = cx.signal(true);
  let reveal = (|| -> Reveal { panic!("reveal failure") }).into_prop();
  let builds = |_cx: &Cx, output: &Output| PanelWindow::new(output);
  let logs = capture_logs(|| {
    let shown = show(&cx, open, reveal, builds, Location::caller()).shown();
    runtime.flush();
    open.set(false);
    runtime.flush();
    // `Reveal::pop()`'s 200 ms exit.
    assert!(shown.get_untracked());
    fire_timers(Instant::now() + Duration::from_millis(250));
    runtime.flush();
    assert!(!shown.get_untracked());
  });
  assert!(
    logs.contains("memo cx.popover at crates/crabshell/src/tests/popover.rs:")
      && logs.contains(": reveal panicked and is disabled: reveal failure"),
    "{logs}"
  );
  cx.owner().dispose();
}
