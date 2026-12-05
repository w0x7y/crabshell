//! `cx.night_light` against a fake compositor with gamma control.

use std::time::{Duration, Instant};

use crabshell_reactive::Runtime;
use crabshell_ui::Cx;
use crabshell_wayland::EventLoop;
use smithay_client_toolkit::reexports::client::Connection;

use super::capture_logs;
use super::fake::{Fake, Globals};
use crate::ShellExt;
use crate::shell::Shell;

/// A shell on a fake with gamma control, with nothing in its root, and a
/// child context `build` was called with, made after the root.
fn start(build: impl FnOnce(&Cx)) -> (Fake, Shell, Cx) {
  let (fake, stream) = Fake::start(Globals {
    gamma: Some(false),
    ..Globals::default()
  });
  let connection = Connection::from_socket(stream).expect("a connection");
  let event_loop = EventLoop::with_connection(connection).expect("the platform starts");
  let shell = Shell::new(event_loop, |_| {}).expect("root runs");
  let child = shell.cx().child();
  build(&child);
  (fake, shell, child)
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

fn gamma_lines(fake: &Fake) -> Vec<String> {
  let log = fake.log().into_iter();
  log.filter(|line| line.starts_with("gamma")).collect()
}

#[test]
fn night_light_follows_its_closure_and_ends_with_its_context() {
  let (fake, mut shell, child) = start(|_| {});
  let nodes = Runtime::current().node_count();
  let on = child.signal(true);
  child.night_light(move || on.get().then_some(4500));
  wait(&mut shell, "the tint", |shell| {
    shell.platform().night_light_outputs() == 1
  });
  on.set(false);
  wait(&mut shell, "the gamma back", |_| {
    gamma_lines(&fake).contains(&String::from("gamma destroyed FAKE-1"))
  });
  on.set(true);
  wait(&mut shell, "the tint again", |shell| {
    shell.platform().night_light_outputs() == 1
  });
  fake.clear();
  child.owner().dispose();
  wait(&mut shell, "the gamma back with the context", |_| {
    gamma_lines(&fake).contains(&String::from("gamma destroyed FAKE-1"))
  });
  assert_eq!(
    Runtime::current().node_count(),
    nodes - 1,
    "all but the child's owner"
  );
}

#[test]
fn a_night_light_at_rest_wakes_nothing() {
  let (fake, mut shell, _child) = start(|cx| cx.night_light(Some(4000)));
  wait(&mut shell, "the tint", |shell| {
    shell.platform().night_light_outputs() == 1
  });
  // Let the first frame's answers come in.
  let settle = Instant::now() + Duration::from_millis(100);
  while Instant::now() < settle {
    shell
      .dispatch(Some(Duration::from_millis(5)))
      .expect("works");
  }
  let before = shell.platform().stats().wayland_wakeups;
  shell
    .dispatch(Some(Duration::from_millis(500)))
    .expect("works");
  assert_eq!(
    shell.platform().stats().wayland_wakeups,
    before,
    "nothing came"
  );
  assert_eq!(gamma_lines(&fake).len(), 2, "one control, one set");
}

#[test]
fn a_panic_in_the_night_lights_closure_is_logged_and_the_shell_goes_on() {
  let logs = capture_logs(|| {
    let (_fake, mut shell, _child) = start(|cx| {
      cx.night_light(|| -> Option<u32> { panic!("no kelvin") });
    });
    let until = Instant::now() + Duration::from_millis(100);
    while Instant::now() < until {
      shell
        .dispatch(Some(Duration::from_millis(5)))
        .expect("the shell goes on");
    }
    assert_eq!(shell.platform().night_light_outputs(), 0);
  });
  assert!(
    logs.contains("effect cx.night_light panicked and is disabled: no kelvin"),
    "{logs}"
  );
}
