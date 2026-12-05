//! `cx.lazy_window` against a fake compositor: windows built only while
//! active, freed with everything in them when not.

use std::cell::Cell;
use std::rc::Rc;
use std::time::{Duration, Instant};

use crabshell_reactive::Runtime;
use crabshell_ui::{Cx, Output, PanelWindow, Text, next_timer};
use crabshell_wayland::EventLoop;
use smithay_client_toolkit::reexports::client::Connection;

use super::capture_logs;
use super::fake::{Fake, Globals};
use crate::ShellExt;
use crate::shell::Shell;

fn start() -> (Fake, Shell) {
  let (fake, stream) = Fake::start(Globals::default());
  let connection = Connection::from_socket(stream).expect("a connection");
  let event_loop = EventLoop::with_connection(connection).expect("the platform starts");
  let shell = Shell::new(event_loop, |_| {}).expect("root runs");
  (fake, shell)
}

/// Dispatches until `done`, for at most 5 s.
fn wait(shell: &mut Shell, what: &str, mut done: impl FnMut(&mut Shell) -> bool) {
  let deadline = Instant::now() + Duration::from_secs(5);
  while !done(shell) {
    assert!(Instant::now() < deadline, "timed out waiting for {what}");
    shell
      .dispatch(Some(Duration::from_millis(5)))
      .expect("the connection works");
  }
}

fn windows(shell: &mut Shell) -> usize {
  shell.platform().windows().count()
}

/// A panel on the fake's output with an hour-long timer in it.
fn panel(cx: &Cx) -> PanelWindow {
  cx.after(Duration::from_secs(3600), || {});
  PanelWindow::new(&Output::new("FAKE-1"))
    .height(30)
    .child(Text::new("lazy"))
}

#[test]
fn a_lazy_window_exists_only_while_active_and_goes_with_everything_in_it() {
  let (_fake, mut shell) = start();
  let child = shell.cx().child();
  let active = child.signal(false);
  let builds = Rc::new(Cell::new(0));
  let count = Rc::clone(&builds);
  child.lazy_window(
    move || active.get(),
    move |cx| {
      count.set(count.get() + 1);
      panel(cx)
    },
  );
  let runtime = Runtime::current();
  runtime.flush();
  let (nodes, timer) = (runtime.node_count(), next_timer());
  assert_eq!(builds.get(), 0, "nothing is built while inactive");
  assert_eq!(windows(&mut shell), 0);

  active.set(true);
  wait(&mut shell, "the window", |shell| windows(shell) == 1);
  assert_eq!(builds.get(), 1);
  assert!(runtime.node_count() > nodes);
  assert_ne!(next_timer(), timer, "its timer runs");

  active.set(false);
  wait(&mut shell, "the window to go", |shell| windows(shell) == 0);
  assert_eq!(runtime.node_count(), nodes, "everything in it is freed");
  assert_eq!(next_timer(), timer, "and its timer is gone");

  active.set(true);
  wait(&mut shell, "the window again", |shell| windows(shell) == 1);
  assert_eq!(builds.get(), 2, "built again");
  child.owner().dispose();
  wait(&mut shell, "the window to go with its context", |shell| {
    windows(shell) == 0
  });
}

#[test]
fn a_lazy_window_inside_per_output_shows_on_that_output_and_goes_with_it() {
  let (_fake, mut shell) = start();
  let runtime = Runtime::current();
  let nodes = runtime.node_count();
  let child = shell.cx().child();
  let active = child.signal(false);
  child.per_output(move |cx, output| {
    let popup = output.clone();
    cx.lazy_window(
      move || active.get(),
      move |_cx| PanelWindow::new(&popup).height(100),
    );
    PanelWindow::new(output).height(30)
  });
  wait(&mut shell, "the bar", |shell| windows(shell) == 1);
  active.set(true);
  wait(&mut shell, "the lazy window", |shell| windows(shell) == 2);
  active.set(false);
  wait(&mut shell, "the lazy window to go", |shell| {
    windows(shell) == 1
  });
  active.set(true);
  wait(&mut shell, "the lazy window again", |shell| {
    windows(shell) == 2
  });
  child.owner().dispose();
  wait(&mut shell, "every window to go", |shell| {
    windows(shell) == 0
  });
  runtime.flush();
  assert_eq!(runtime.node_count(), nodes, "everything is freed");
}

#[test]
fn a_panicking_builder_is_logged_with_its_call_site_and_the_shell_goes_on() {
  let (_fake, mut shell) = start();
  let child = shell.cx().child();
  let active = child.signal(false);
  let fail = child.signal(true);
  child.lazy_window(
    move || active.get(),
    move |cx| {
      assert!(!fail.get_untracked(), "lazy failure");
      panel(cx)
    },
  );
  child.lazy_window(move || active.get(), panel);
  let runtime = Runtime::current();
  runtime.flush();
  let nodes = runtime.node_count();
  let logs = capture_logs(|| {
    active.set(true);
    runtime.flush();
  });
  assert!(
    logs.contains("cx.lazy_window at crates/crabshell/src/tests/lazy.rs:"),
    "{logs}"
  );
  assert!(logs.contains("lazy failure"), "{logs}");
  wait(&mut shell, "the other window", |shell| windows(shell) == 1);

  active.set(false);
  wait(&mut shell, "it to go", |shell| windows(shell) == 0);
  assert_eq!(runtime.node_count(), nodes, "the failed build left nothing");
  fail.set(false);
  active.set(true);
  wait(&mut shell, "both, built again", |shell| windows(shell) == 2);
  child.owner().dispose();
}

#[test]
fn a_panicking_active_is_logged_and_builds_nothing() {
  let (_fake, mut shell) = start();
  let child = shell.cx().child();
  let logs = capture_logs(|| {
    child.lazy_window(|| -> bool { panic!("active failure") }, panel);
    Runtime::current().flush();
  });
  assert!(
    logs.contains("memo cx.lazy_window at crates/crabshell/src/tests/lazy.rs:")
      && logs.contains(": active panicked and is disabled: active failure"),
    "{logs}"
  );
  shell
    .dispatch(Some(Duration::from_millis(20)))
    .expect("the connection works");
  assert_eq!(windows(&mut shell), 0);
  child.owner().dispose();
}
