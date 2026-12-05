//! `cx.output_info` and `cx.focused_output` against a fake compositor.

use std::time::{Duration, Instant};

use crabshell_reactive::Runtime;
use crabshell_wayland::EventLoop;
use smithay_client_toolkit::reexports::client::Connection;

use super::capture_logs;
use super::fake::{Fake, Globals};
use crate::ShellExt;
use crate::desktop::{Ipc, focused_output};
use crate::shell::Shell;

fn start(globals: Globals) -> (Fake, Shell) {
  let (fake, stream) = Fake::start(globals);
  let connection = Connection::from_socket(stream).expect("a connection");
  let event_loop = EventLoop::with_connection(connection).expect("the platform starts");
  let shell = Shell::new(event_loop, |_| {}).expect("root runs");
  (fake, shell)
}

/// Dispatches until `done`, for at most 5 s.
fn wait(shell: &mut Shell, what: &str, mut done: impl FnMut() -> bool) {
  let deadline = Instant::now() + Duration::from_secs(5);
  while !done() {
    assert!(Instant::now() < deadline, "timed out waiting for {what}");
    shell
      .dispatch(Some(Duration::from_millis(5)))
      .expect("the connection works");
  }
}

#[test]
fn output_info_follows_its_name_and_the_outputs() {
  let (_fake, mut shell) = start(Globals {
    late_output: true,
    ..Globals::default()
  });
  let cx = shell.cx().child();
  let nodes = Runtime::current().node_count();
  let name = cx.signal(String::from("FAKE-2"));
  let info = cx.output_info(move || name.get());
  let fixed = cx.output_info("FAKE-1");
  wait(&mut shell, "FAKE-2", || info.get_untracked().is_some());
  let fake_1 = fixed.get_untracked().expect("FAKE-1");
  assert_eq!((fake_1.width, fake_1.height, fake_1.scale), (640, 480, 1));
  name.set(String::from("DP-9"));
  Runtime::current().flush();
  assert_eq!(info.get_untracked(), None, "no such output");
  cx.owner().dispose();
  assert_eq!(
    Runtime::current().node_count(),
    nodes - 1,
    "all but the child's owner"
  );
}

#[test]
fn a_panic_choosing_the_output_is_logged_where_output_info_was_called() {
  let (_fake, shell) = start(Globals::default());
  let logs = capture_logs(|| {
    let info = shell.cx().output_info(|| -> String { panic!("no name") });
    Runtime::current().flush();
    assert_eq!(info.try_get().flatten(), None);
  });
  assert!(
    logs.contains("cx.output_info (called at crates/crabshell/src/tests/outputs.rs:"),
    "{logs}"
  );
}

#[test]
fn without_a_compositors_ipc_the_focused_window_names_the_focused_output() {
  let (fake, mut shell) = start(Globals {
    toplevels: true,
    late_output: true,
    ..Globals::default()
  });
  let focused = focused_output(shell.cx(), Ipc::None);
  let (list, outputs) = (shell.cx().toplevels().list(), shell.cx().outputs());
  wait(&mut shell, "the editor listed", || {
    !list.get_untracked().is_empty()
  });
  wait(&mut shell, "FAKE-2", || outputs.get_untracked().len() == 2);
  fake.run(|state| {
    state.open_toplevel("mail");
    state.enter_output("editor", 0);
    state.enter_output("mail", 1);
    state.focus_toplevel("mail");
  });
  wait(&mut shell, "mail focused", || {
    focused.get_untracked().as_deref() == Some("FAKE-2")
  });
  fake.run(|state| state.focus_toplevel("editor"));
  wait(&mut shell, "the editor focused", || {
    focused.get_untracked().as_deref() == Some("FAKE-1")
  });
  fake.run(|state| state.close_toplevel("editor"));
  wait(&mut shell, "nothing focused", || {
    focused.get_untracked().is_none()
  });
}
