//! `cx.after_hidden` against a fake compositor: waiting for popovers,
//! lazy windows, signals, memos and closures to hide and for a frame
//! without them to be presented, panic isolation with widget paths, and
//! clean cancellation when an owner goes.

use std::cell::Cell;
use std::rc::Rc;
use std::time::{Duration, Instant};

use crabshell_reactive::{Runtime, Signal};
use crabshell_ui::{
  Button, Color, Cx, Edge, Layer, Output, PanelWindow, Point, PointerButton, Reveal, Style, Text,
  Transition,
};
use crabshell_wayland::EventLoop;
use smithay_client_toolkit::reexports::client::Connection;

use super::capture_logs;
use super::fake::{Fake, Globals};
use crate::ShellExt;
use crate::shell::Shell;

fn start(globals: Globals, root: impl FnOnce(&Cx)) -> (Fake, Shell) {
  let (fake, stream) = Fake::start(globals);
  let connection = Connection::from_socket(stream).expect("a connection");
  let event_loop = EventLoop::with_connection(connection).expect("the platform starts");
  let shell = Shell::new(event_loop, root).expect("root runs");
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

fn run_for(shell: &mut Shell, time: Duration) {
  let until = Instant::now() + time;
  while Instant::now() < until {
    shell
      .dispatch(Some(Duration::from_millis(5)))
      .expect("the connection works");
  }
}

fn bar(_cx: &Cx, output: &Output) -> PanelWindow {
  PanelWindow::new(output)
    .anchors(Edge::Top | Edge::Left | Edge::Right)
    .layer(Layer::Top)
    .height(30)
    .style(Style::new().background(Color::rgb(0x1e, 0x1e, 0x2e)))
}

fn committed_count(shell: &mut Shell) -> usize {
  let platform = shell.platform();
  platform
    .windows()
    .filter(|(id, _)| {
      platform
        .window_info(*id)
        .is_some_and(|info| info.commits > 0)
    })
    .count()
}

/// Clicks at `(x, y)` on the `index`th window held by the platform.
fn click_window(shell: &mut Shell, index: usize, x: f32, y: f32) {
  let (_, window) = shell
    .platform()
    .windows()
    .nth(index)
    .expect("the target window exists");
  window.pointer_motion(Point::new(x, y));
  window.pointer_button(PointerButton::Left, true);
  window.pointer_button(PointerButton::Left, false);
}

#[test]
fn popover_after_hidden_from_inside_button_waits_for_exit_destroy_and_vblank() {
  let ran = Rc::new(Cell::new(0_u32));
  let live_cx = Rc::new(Cell::new(false));
  let open_slot: Rc<Cell<Option<Signal<bool>>>> = Rc::default();
  let (r, live, hold) = (Rc::clone(&ran), Rc::clone(&live_cx), Rc::clone(&open_slot));
  let (fake, mut shell) = start(
    Globals {
      toplevels: true,
      vblank: Some(Duration::from_millis(60)),
      ..Globals::default()
    },
    move |cx| {
      cx.per_output(bar);
      let open = cx.signal(false);
      hold.set(Some(open));
      let reveal = Reveal::pop().exit(Transition::new(90));
      cx.popover(open, reveal, move |_cx, output| {
        let (r, live) = (Rc::clone(&r), Rc::clone(&live));
        PanelWindow::new(output)
          .anchors(Edge::Top)
          .width(200)
          .height(100)
          .child(
            Button::new(Text::new("Screenshot"))
              .style(Style::new().width(200.0).height(100.0))
              .on_click(move |cx| {
                let (r, live) = (Rc::clone(&r), Rc::clone(&live));
                open.set(false);
                cx.after_hidden(open, move |cx| {
                  live.set(!cx.owner().is_disposed());
                  r.set(r.get() + 1);
                });
              }),
          )
      });
    },
  );
  let open = open_slot.get().expect("root ran");
  wait(&mut shell, "bar committed", |shell| {
    committed_count(shell) == 1
  });
  let runtime = Runtime::current();
  runtime.flush();
  let idle_nodes = runtime.node_count();

  open.set(true);
  wait(&mut shell, "popover committed", |shell| {
    committed_count(shell) == 2
  });
  let settled = fake.vblanks().len() + 2;
  wait(&mut shell, "settled", |_| fake.vblanks().len() >= settled);
  fake.clear();

  let clicked = Instant::now();
  click_window(&mut shell, 1, 50.0, 50.0);

  // During the 90 ms exit transition, the popover stays and callback waits.
  run_for(&mut shell, Duration::from_millis(40));
  assert_eq!(ran.get(), 0, "must not fire during exit transition");

  // Wait until the popover's layer surface is destroyed.
  wait(&mut shell, "popover destroyed", |_| {
    fake.log().iter().any(|line| line == "layer destroyed")
  });
  assert!(
    clicked.elapsed() >= Duration::from_millis(80),
    "exit transition finished before destroy"
  );

  wait(&mut shell, "after_hidden callback", |_| ran.get() == 1);
  assert!(live_cx.get(), "callback received a live outer Cx");
  assert_eq!(shell.platform().after_frame_waits(), 0);
  runtime.flush();
  assert_eq!(
    runtime.node_count(),
    idle_nodes,
    "all temporary wait nodes freed"
  );
  let log = fake.log();
  let destroyed = log
    .iter()
    .position(|line| line == "layer destroyed")
    .expect("destroy logged");
  let probed = log
    .iter()
    .enumerate()
    .find(|&(i, line)| i > destroyed && line == "layer commit");
  assert!(
    probed.is_some(),
    "a staying surface was probed after the destroy: {log:?}"
  );
}

#[test]
fn lazy_window_after_hidden_from_inside_button_survives_panel_disposal() {
  let ran = Rc::new(Cell::new(0_u32));
  let live_cx = Rc::new(Cell::new(false));
  let open_slot: Rc<Cell<Option<Signal<bool>>>> = Rc::default();
  let (r, live, hold) = (Rc::clone(&ran), Rc::clone(&live_cx), Rc::clone(&open_slot));
  let (fake, mut shell) = start(
    Globals {
      toplevels: true,
      vblank: Some(Duration::from_millis(60)),
      ..Globals::default()
    },
    move |cx| {
      cx.per_output(bar);
      let open = cx.signal(false);
      hold.set(Some(open));
      cx.lazy_window(
        move || open.get(),
        move |_cx| {
          let (r, live) = (Rc::clone(&r), Rc::clone(&live));
          PanelWindow::new(&Output::new("FAKE-1"))
            .anchors(Edge::Top)
            .width(200)
            .height(100)
            .child(
              Button::new(Text::new("Shot"))
                .style(Style::new().width(200.0).height(100.0))
                .on_click(move |cx| {
                  let (r, live) = (Rc::clone(&r), Rc::clone(&live));
                  open.set(false);
                  cx.after_hidden(open, move |cx| {
                    live.set(!cx.owner().is_disposed());
                    r.set(r.get() + 1);
                  });
                }),
            )
        },
      );
    },
  );
  let open = open_slot.get().expect("root ran");
  wait(&mut shell, "bar committed", |shell| {
    committed_count(shell) == 1
  });
  let runtime = Runtime::current();
  runtime.flush();
  let idle_nodes = runtime.node_count();

  open.set(true);
  wait(&mut shell, "lazy window committed", |shell| {
    committed_count(shell) == 2
  });
  fake.clear();

  click_window(&mut shell, 1, 50.0, 50.0);
  wait(&mut shell, "lazy after_hidden callback", |_| ran.get() == 1);
  assert!(live_cx.get(), "callback received a live outer Cx");
  assert!(
    fake.log().iter().any(|line| line == "layer destroyed"),
    "lazy window was destroyed first: {:?}",
    fake.log()
  );
  assert_eq!(shell.platform().after_frame_waits(), 0);
  runtime.flush();
  assert_eq!(runtime.node_count(), idle_nodes);
}

#[test]
fn after_hidden_accepts_popover_memo_read_signal_bool_and_closure() {
  let (_fake, mut shell) = start(
    Globals {
      vblank: Some(Duration::from_millis(30)),
      ..Globals::default()
    },
    |cx| cx.per_output(bar),
  );
  wait(&mut shell, "bar committed", |shell| {
    committed_count(shell) == 1
  });
  let runtime = Runtime::current();
  let child = shell.cx().child();
  let open = child.signal(false);
  let pop = child.popover(
    open,
    Reveal::pop().exit(Transition::new(0)),
    |_cx, output| PanelWindow::new(output).width(100).height(50),
  );
  let memo = child.memo(move || open.get());
  let read = open.read_only();
  runtime.flush();
  let idle_nodes = runtime.node_count();

  open.set(true);
  wait(&mut shell, "popover committed", |shell| {
    committed_count(shell) == 2
  });

  let hits = Rc::new(Cell::new(0_u32));
  let bump = || {
    let h = Rc::clone(&hits);
    move |_: &Cx| h.set(h.get() + 1)
  };
  child.after_hidden(pop, bump());
  child.after_hidden(memo, bump());
  child.after_hidden(read, bump());
  child.after_hidden(move || open.get(), bump());
  child.after_hidden(false, bump());

  // The `false` wait runs immediately after the next vblank; the other four
  // wait while `open` is still true.
  wait(&mut shell, "plain false wait", |_| hits.get() == 1);
  run_for(&mut shell, Duration::from_millis(70));
  assert_eq!(hits.get(), 1, "the four true conditions still wait");

  open.set(false);
  wait(&mut shell, "all five waits", |_| hits.get() == 5);
  runtime.flush();
  assert_eq!(runtime.node_count(), idle_nodes, "all waits freed");
  assert_eq!(shell.platform().after_frame_waits(), 0);
  child.owner().dispose();
}

#[test]
fn reopening_before_frame_cancels_until_hidden_again() {
  let (_fake, mut shell) = start(
    Globals {
      vblank: Some(Duration::from_millis(80)),
      ..Globals::default()
    },
    |cx| cx.per_output(bar),
  );
  wait(&mut shell, "bar committed", |shell| {
    committed_count(shell) == 1
  });
  let child = shell.cx().child();
  let open = child.signal(true);
  let ran = Rc::new(Cell::new(0_u32));
  let r = Rc::clone(&ran);
  child.after_hidden(open, move |_| r.set(r.get() + 1));
  open.set(false);
  wait(&mut shell, "frame wait armed", |shell| {
    shell.platform().after_frame_waits() == 1
  });
  // Re-open before the 80 ms vblank arrives.
  open.set(true);
  run_for(&mut shell, Duration::from_millis(120));
  assert_eq!(ran.get(), 0, "must not run after reopening");

  open.set(false);
  wait(&mut shell, "runs once hidden again", |_| ran.get() == 1);
  assert_eq!(shell.platform().after_frame_waits(), 0);
  child.owner().dispose();
}

#[test]
fn disposing_owner_or_dropping_shell_never_runs_and_leaks_nothing() {
  let (_fake, mut shell) = start(
    Globals {
      vblank: Some(Duration::from_millis(150)),
      ..Globals::default()
    },
    |cx| cx.per_output(bar),
  );
  wait(&mut shell, "bar committed", |shell| {
    committed_count(shell) == 1
  });
  let runtime = Runtime::current();
  runtime.flush();
  let base_nodes = runtime.node_count();

  // Case A: owner disposed while condition is still true.
  let open_a = shell.cx().signal(true);
  let ran_a = Rc::new(Cell::new(false));
  let r_a = Rc::clone(&ran_a);
  let child_a = shell.cx().child();
  child_a.after_hidden(open_a, move |_| r_a.set(true));
  runtime.flush();
  child_a.owner().dispose();
  open_a.set(false);
  run_for(&mut shell, Duration::from_millis(40));
  assert!(!ran_a.get(), "disposed before hidden never runs");

  // Case B: owner disposed while waiting for the compositor's frame.
  let ran_b = Rc::new(Cell::new(false));
  let r_b = Rc::clone(&ran_b);
  let child_b = shell.cx().child();
  child_b.after_hidden(false, move |_| r_b.set(true));
  wait(&mut shell, "frame wait in flight", |shell| {
    shell.platform().after_frame_waits() == 1
  });
  child_b.owner().dispose();
  wait(&mut shell, "frame wait cancelled", |shell| {
    shell.platform().after_frame_waits() == 0
  });
  run_for(&mut shell, Duration::from_millis(180));
  assert!(!ran_b.get(), "disposed mid-frame never runs");

  // Case C: popover's outer scope disposed while waiting out its exit.
  let ran_c = Rc::new(Cell::new(false));
  let r_c = Rc::clone(&ran_c);
  let child_c = shell.cx().child();
  let open_c = child_c.signal(true);
  child_c.popover(
    open_c,
    Reveal::pop().exit(Transition::new(100)),
    move |_cx, output| {
      let r_c = Rc::clone(&r_c);
      PanelWindow::new(output)
        .anchors(Edge::Top)
        .width(100)
        .height(50)
        .child(
          Button::new(Text::new("Shot"))
            .style(Style::new().width(100.0).height(50.0))
            .on_click(move |cx| {
              let r_c = Rc::clone(&r_c);
              open_c.set(false);
              cx.after_hidden(open_c, move |_| r_c.set(true));
            }),
        )
    },
  );
  wait(&mut shell, "popover c committed", |shell| {
    committed_count(shell) == 2
  });
  click_window(&mut shell, 1, 20.0, 20.0);
  run_for(&mut shell, Duration::from_millis(20));
  child_c.owner().dispose();
  run_for(&mut shell, Duration::from_millis(140));
  assert!(!ran_c.get(), "disposing popover's outer owner cancels wait");

  runtime.flush();
  // Only `open_a` stays on root (+1 node).
  assert_eq!(runtime.node_count(), base_nodes + 1);

  // Case D: dropping the shell while waiting never runs or panics.
  let ran_d = Rc::new(Cell::new(false));
  let r_d = Rc::clone(&ran_d);
  shell.cx().after_hidden(false, move |_| r_d.set(true));
  drop(shell);
  assert!(!ran_d.get());
}

#[test]
fn panicking_callback_and_condition_log_widget_path_and_shell_keeps_running() {
  let ok_ran = Rc::new(Cell::new(false));
  let cond_ran = Rc::new(Cell::new(false));
  let open_slot: Rc<Cell<Option<Signal<bool>>>> = Rc::default();
  let (ok, cond, hold) = (
    Rc::clone(&ok_ran),
    Rc::clone(&cond_ran),
    Rc::clone(&open_slot),
  );
  let (_fake, mut shell) = start(
    Globals {
      vblank: Some(Duration::from_millis(40)),
      ..Globals::default()
    },
    move |cx| {
      let open = cx.signal(true);
      hold.set(Some(open));
      cx.per_output(move |_cx, output| {
        let (ok, cond) = (Rc::clone(&ok), Rc::clone(&cond));
        PanelWindow::new(output)
          .anchors(Edge::Top | Edge::Left | Edge::Right)
          .height(60)
          .child(
            Button::new(Text::new("Trigger"))
              .style(Style::new().width(200.0).height(60.0))
              .on_click(move |cx| {
                let (ok, cond) = (Rc::clone(&ok), Rc::clone(&cond));
                cx.after_hidden(open, |_| panic!("shot boom"));
                cx.after_hidden(|| -> bool { panic!("cond boom") }, move |_| cond.set(true));
                cx.after_hidden(open, move |_| ok.set(true));
              }),
          )
      });
    },
  );
  let open = open_slot.get().expect("root ran");
  wait(&mut shell, "panel committed", |shell| {
    committed_count(shell) == 1
  });
  let runtime = Runtime::current();
  runtime.flush();
  let before = runtime.node_count();

  let logs = capture_logs(|| {
    click_window(&mut shell, 0, 50.0, 20.0);
    open.set(false);
    wait(&mut shell, "healthy callback after panics", |_| {
      ok_ran.get()
    });
  });
  assert!(
    logs.contains("cx.after_hidden at crates/crabshell/src/tests/hidden.rs:")
      && logs.contains("PanelWindow[FAKE-1]/Button")
      && logs.contains("shot boom"),
    "callback panic logged with widget path and call site: {logs}"
  );
  assert!(
    logs.contains("cond boom") && logs.contains("PanelWindow[FAKE-1]/Button"),
    "condition panic logged with widget path and call site: {logs}"
  );
  assert!(!cond_ran.get(), "panicking condition never runs callback");
  assert!(ok_ran.get(), "shell keeps running after both panics");
  runtime.flush();
  assert_eq!(runtime.node_count(), before, "panics leak no nodes");
}

#[test]
fn after_hidden_without_a_shell_or_on_a_disposed_context_logs_and_does_nothing() {
  let runtime = Runtime::current();
  let standalone = Cx::new(runtime.new_owner());
  let ran = Rc::new(Cell::new(false));
  let r = Rc::clone(&ran);
  let logs = capture_logs(|| {
    standalone.after_hidden(false, move |_| r.set(true));
  });
  assert!(
    logs.contains("needs the shell crabshell::run starts"),
    "{logs}"
  );
  assert!(!ran.get());
  standalone.owner().dispose();

  let (_fake, mut shell) = start(Globals::default(), |_| {});
  let dead = shell.cx().child();
  dead.owner().dispose();
  let ran2 = Rc::new(Cell::new(false));
  let r2 = Rc::clone(&ran2);
  let logs = capture_logs(|| {
    dead.after_hidden(false, move |_| r2.set(true));
  });
  assert!(logs.contains("context that is gone"), "{logs}");
  run_for(&mut shell, Duration::from_millis(30));
  assert!(!ran2.get());
}
