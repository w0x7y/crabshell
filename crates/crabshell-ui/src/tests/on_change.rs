//! `cx.on_change`: a handler for changes, not for the value at startup.

use std::cell::RefCell;
use std::rc::Rc;

use crabshell_reactive::Runtime;

use super::capture_logs;
use crate::Cx;

#[test]
fn on_change_skips_the_first_value_and_none() {
  let rt = Runtime::current();
  let cx = Cx::new(rt.new_owner());
  let level = cx.signal(None::<u32>);
  let seen = Rc::new(RefCell::new(Vec::new()));
  let log = Rc::clone(&seen);
  cx.on_change(
    move || level.get(),
    move |_, now| log.borrow_mut().push(*now),
  );
  rt.flush();
  level.set(Some(40));
  rt.flush();
  assert!(seen.borrow().is_empty(), "the value at startup");
  level.set(Some(40));
  rt.flush();
  assert!(seen.borrow().is_empty(), "the same value again");
  level.set(Some(45));
  rt.flush();
  level.set(None);
  rt.flush();
  level.set(Some(47));
  rt.flush();
  assert_eq!(*seen.borrow(), [45, 47], "None neither runs nor resets it");
}

#[test]
fn a_panicking_on_change_is_logged_with_its_context() {
  let rt = Runtime::current();
  let cx = Cx::new(rt.new_owner().named("PanelWindow[DP-1]"));
  let level = cx.signal(Some(1));
  let other = cx.signal(0);
  let runs = Rc::new(RefCell::new(0));
  let count = Rc::clone(&runs);
  cx.on_change(move || level.get(), |_, _| panic!("osd failure"));
  cx.effect(move || {
    other.get();
    *count.borrow_mut() += 1;
  });
  rt.flush();
  let logs = capture_logs(|| {
    level.set(Some(2));
    rt.flush();
  });
  assert!(logs.contains("PanelWindow[DP-1].on_change"), "{logs}");
  assert!(logs.contains("osd failure"), "{logs}");
  other.set(1);
  rt.flush();
  assert_eq!(*runs.borrow(), 2, "the rest runs on");
}
