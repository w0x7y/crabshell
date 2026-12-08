use super::*;

/// The test lock screens' background.
const MAGENTA: Color = Color::rgb(0xff, 0x00, 0xff);

/// A magenta lock screen showing each output's name, locked while `on`.
pub(super) fn lock_screen(on: impl Fn() -> bool + 'static) -> SessionLock {
  SessionLock::new()
    .locked(on)
    .style(Style::new().background(MAGENTA))
    .surface(|_, output| Text::new(output.name()))
}

/// The lock surfaces the platform holds, by output.
fn lock_surfaces(platform: &Platform) -> Vec<String> {
  platform
    .windows()
    .filter(|(_, window)| window.view().root().path().starts_with("SessionLock["))
    .map(|(_, window)| window.output().name())
    .collect()
}

#[test]
#[ignore = "needs headless Sway"]
fn cx_session_lock_follows_the_compositor_and_ends_with_its_context() {
  let sway = Sway::start();
  let runtime = Runtime::current();
  type Kept = Option<(Cx, Signal<bool>, ReadSignal<bool>, usize)>;
  let kept: std::rc::Rc<std::cell::RefCell<Kept>> = Default::default();
  let hold = std::rc::Rc::clone(&kept);
  let mut shell = Shell::new(sway.connect(), move |cx| {
    let before = Runtime::current().node_count();
    let child = cx.child();
    let on = child.signal(false);
    let locked = child.session_lock(lock_screen(move || on.get()));
    *hold.borrow_mut() = Some((child, on, locked, before));
  })
  .expect("the root closure runs");
  let (on, locked) = kept
    .borrow()
    .as_ref()
    .map(|(_, on, locked, _)| (*on, *locked))
    .expect("the root ran");
  settle(&mut shell);
  assert!(!locked.get_untracked());
  assert!(lock_surfaces(shell.platform()).is_empty());

  on.set(true);
  run_until(&mut shell, "the compositor to lock", |_| {
    locked.get_untracked()
  });
  assert_eq!(lock_surfaces(shell.platform()), ["HEADLESS-1"]);
  on.set(false);
  run_until(&mut shell, "the unlock", |platform| {
    !locked.get_untracked() && lock_surfaces(platform).is_empty()
  });

  let (child, _, _, before) = kept.borrow_mut().take().expect("the root ran");
  child.owner().dispose();
  run_until(&mut shell, "the lock to go", |platform| {
    platform.session_locks() == 0
  });
  runtime.flush();
  assert_eq!(runtime.node_count(), before, "everything it made is freed");
}

#[test]
#[ignore = "needs headless Sway"]
fn a_surface_builder_that_panics_is_logged_and_its_output_is_still_covered() {
  let sway = Sway::start();
  sway.msg(&["output", "HEADLESS-1", "mode", "1280x720", "scale", "1"]);
  sway.msg(&["create_output"]);
  let logs = Logs::default();
  let _guard = logs.install();
  type Kept = Option<(Signal<bool>, ReadSignal<bool>)>;
  let kept: std::rc::Rc<std::cell::Cell<Kept>> = Default::default();
  let hold = std::rc::Rc::clone(&kept);
  let mut shell = Shell::new(sway.connect(), move |cx| {
    let on = cx.signal(true);
    cx.per_output(counter::bar);
    let locked = cx.session_lock(
      SessionLock::new()
        .locked(move || on.get())
        .style(Style::new().background(MAGENTA))
        .surface(|_, output| {
          if output.name() == "HEADLESS-1" {
            panic!("no lock screen here");
          }
          Text::new(output.name())
        }),
    );
    hold.set(Some((on, locked)));
  })
  .expect("the root closure runs");
  let (on, locked) = kept.get().expect("the root ran");
  run_until(&mut shell, "the compositor to lock", |_| {
    locked.get_untracked()
  });
  let text = logs.text();
  assert!(
    text.contains(
      "SessionLock[HEADLESS-1] panicked while it was built, so it shows only the lock's style: no lock screen here"
    ),
    "{text}"
  );
  assert_eq!(
    lock_surfaces(shell.platform()),
    ["HEADLESS-1", "HEADLESS-2"]
  );
  // The style still covers HEADLESS-1.
  let deadline = Instant::now() + TIMEOUT;
  while !sway
    .screenshot("HEADLESS-1")
    .rgba
    .as_chunks::<4>()
    .0
    .iter()
    .all(|pixel| pixel[..3] == [0xff, 0x00, 0xff])
  {
    assert!(
      Instant::now() < deadline,
      "HEADLESS-1 never showed the style"
    );
    shell
      .dispatch(Some(Duration::from_millis(50)))
      .expect("the connection works");
  }

  // The shell goes on: it unlocks, and its bars are there.
  on.set(false);
  run_until(&mut shell, "the unlock", |platform| {
    !locked.get_untracked() && lock_surfaces(platform).is_empty()
  });
  let platform = shell.platform();
  assert!(shown_on(platform, "HEADLESS-1").is_some() && shown_on(platform, "HEADLESS-2").is_some());
}

/// While a shell holds a session lock, it tells the supervisor `locked`,
/// refuses `handoff` and `exit` instead of leaving the compositor locked,
/// tells `unlocked` once the compositor confirms the unlock, and only
/// then hands off and exits.
#[test]
#[ignore = "needs headless Sway"]
fn a_locked_shell_tells_the_supervisor_and_defers_handoff_until_unlocked() {
  use std::io::{BufRead, BufReader, Write};

  run_as_child();
  let sway = Sway::start();
  let socket = sway.runtime_dir().join("control.sock");
  let listener = std::os::unix::net::UnixListener::bind(&socket).expect("the control socket");
  let control = socket.to_str().expect("a UTF-8 path");
  let test = "a_locked_shell_tells_the_supervisor_and_defers_handoff_until_unlocked";
  let env = [(CHILD, "lock"), ("CRABSHELL_CONTROL", control)];

  let mut shell = ExampleBar::spawn(&sway, this_as_shell(module_path!(), test), &env);
  let mut supervisor = accept_ready(&listener);
  supervisor
    .set_read_timeout(Some(Duration::from_secs(5)))
    .expect("timeout");
  let mut lines = BufReader::new(supervisor.try_clone().expect("clone")).lines();
  let mut next_line = || lines.next().expect("a line").expect("readable");

  assert_eq!(ipc_call(&sway, "lock", "on"), "{\"ok\":\"\"}\n");
  shell.wait_for("the session is locked: true");
  assert_eq!(next_line(), "locked");

  // Both `handoff` and `exit` are deferred while locked.
  supervisor.write_all(b"handoff\n").expect("sent handoff");
  assert_eq!(next_line(), "locked");
  supervisor.write_all(b"exit\n").expect("sent exit");
  assert_eq!(next_line(), "locked");
  assert_eq!(
    ipc_call(&sway, "lock", "off"),
    "{\"ok\":\"\"}\n",
    "shell is still alive and serving IPC while locked"
  );
  shell.wait_for("the session is locked: false");
  assert_eq!(next_line(), "unlocked");

  // Unlocked: handoff and exit now succeed normally.
  supervisor.write_all(b"handoff\n").expect("sent handoff");
  assert_eq!(next_line(), "saved");
  supervisor.write_all(b"exit\n").expect("sent exit");
  assert_eq!(
    shell.exit_status().and_then(|status| status.code()),
    Some(0)
  );
}

/// Phase 11's exit check: the lock example, locked over IPC, matches its
/// goldens at scales 1, 1.5 and 2, shows typing as dots, says a refused
/// password was wrong, and sleeps while locked. Its PAM service is
/// `other`, which refuses everyone without asking, so no real account is
/// reached.
#[test]
#[ignore = "needs headless Sway"]
fn the_lock_screen_locks_over_ipc_refuses_a_wrong_password_and_sleeps() {
  const TEST: &str = "the_lock_screen_locks_over_ipc_refuses_a_wrong_password_and_sleeps";
  run_as_child();
  for (scale, suffix) in [("1", "1x"), ("1.5", "1.5x"), ("2", "2x")] {
    let sway = Sway::start();
    sway.msg(&["output", "HEADLESS-1", "mode", "1920x1080", "scale", scale]);
    let shell = ExampleBar::spawn(
      &sway,
      this_as_shell(module_path!(), TEST),
      &[(CHILD, "lock example")],
    );
    assert_eq!(ipc_call(&sway, "lock", "on"), "{\"ok\":\"\"}\n");
    shell.wait_for(FIRST_FRAME);
    let shot = steady_shot(&sway, "HEADLESS-1");
    check_golden(&format!("lock@{suffix}"), &shot, shot.height);
  }

  let sway = Sway::start();
  sway.msg(&["output", "HEADLESS-1", "mode", "1920x1080", "scale", "1"]);
  // The seat needs a keyboard for the lock surface to take.
  let mut keyboard = VirtualKeyboard::new(&sway);
  let shell = ExampleBar::spawn(
    &sway,
    this_as_shell(module_path!(), TEST),
    &[(CHILD, "lock example")],
  );
  assert_eq!(ipc_call(&sway, "lock", "on"), "{\"ok\":\"\"}\n");
  shell.wait_for(FIRST_FRAME);
  let locked = steady_shot(&sway, "HEADLESS-1");
  for key in [keys::I, keys::C, keys::E] {
    keyboard.tap(key);
  }
  wait_for_shot(&sway, "HEADLESS-1", "the dots", |shot| {
    shot.rgba != locked.rgba
  });
  let dots = steady_shot(&sway, "HEADLESS-1");
  check_golden("lock-typed@1x", &dots, dots.height);
  // PAM's answer empties the field and shows the notice in one frame.
  keyboard.tap(keys::ENTER);
  wait_for_shot(&sway, "HEADLESS-1", "the refusal", |shot| {
    shot.rgba != dots.rgba
  });
  let refused = steady_shot(&sway, "HEADLESS-1");
  check_golden("lock-refused@1x", &refused, refused.height);

  let wakeups = shell.wakeups_for(Duration::from_secs(10));
  assert!(wakeups.is_empty(), "woke while locked: {wakeups:?}");
  assert_eq!(
    sway.screenshot("HEADLESS-1").rgba,
    refused.rgba,
    "still locked"
  );
}

/// Whether more than half of `shot` is `rgb`.
fn mostly(shot: &Image, rgb: [u8; 3]) -> bool {
  let pixels = shot.rgba.as_chunks::<4>().0;
  pixels.iter().filter(|pixel| pixel[..3] == rgb).count() > pixels.len() / 2
}

/// A shell that exits once its lock's signal says unlocked leaves the
/// session unlocked: the signal waits for the compositor to have the
/// unlock.
#[test]
#[ignore = "needs headless Sway"]
fn a_shell_that_exits_once_unlocked_leaves_the_session_unlocked() {
  run_as_child();
  let sway = Sway::start();
  sway.msg(&["output", "HEADLESS-1", "mode", "1280x720", "scale", "1"]);
  let test = "a_shell_that_exits_once_unlocked_leaves_the_session_unlocked";
  let mut shell = ExampleBar::spawn(
    &sway,
    this_as_shell(module_path!(), test),
    &[(CHILD, "lock and exit")],
  );
  assert_eq!(ipc_call(&sway, "lock", "on"), "{\"ok\":\"\"}\n");
  shell.wait_for("the session is locked: true");
  assert_eq!(ipc_call(&sway, "lock", "off"), "{\"ok\":\"\"}\n");
  assert_eq!(
    shell.exit_status().and_then(|status| status.code()),
    Some(0)
  );
  // Locked, Sway shows the lock's magenta, and its red once the locker is
  // gone; unlocked, neither.
  wait_for_shot(&sway, "HEADLESS-1", "the unlocked desktop", |shot| {
    !mostly(shot, [0xff, 0x00, 0x00]) && !mostly(shot, [0xff, 0x00, 0xff])
  });
}

/// The lock example keeps `locked` under `$XDG_RUNTIME_DIR`, so a shell
/// restarted after a crash while locked locks again and can unlock.
#[test]
#[ignore = "needs headless Sway"]
fn the_lock_example_locks_again_after_a_crash() {
  run_as_child();
  let sway = Sway::start();
  sway.msg(&["output", "HEADLESS-1", "mode", "1920x1080", "scale", "1"]);
  let test = "the_lock_example_locks_again_after_a_crash";
  let mut first = ExampleBar::spawn(
    &sway,
    this_as_shell(module_path!(), test),
    &[(CHILD, "lock example")],
  );
  assert_eq!(ipc_call(&sway, "lock", "on"), "{\"ok\":\"\"}\n");
  first.wait_for(FIRST_FRAME);
  let locked = steady_shot(&sway, "HEADLESS-1");
  first.child.kill().expect("killed, as a crash");
  let _ = first.child.wait();
  wait_for_shot(&sway, "HEADLESS-1", "Sway's red", |shot| {
    mostly(shot, [0xff, 0x00, 0x00])
  });
  let second = ExampleBar::spawn(
    &sway,
    this_as_shell(module_path!(), test),
    &[(CHILD, "lock example")],
  );
  second.wait_for(FIRST_FRAME);
  wait_for_shot(&sway, "HEADLESS-1", "the lock screen again", |shot| {
    shot.rgba == locked.rgba
  });
}

/// The lock example's background, which fills a locked screen.
const LOCK_SCREEN: [u8; 3] = [0x11, 0x11, 0x1b];
/// What the shell logs when the compositor says the session is locked.
const LOCKED: &str = "the compositor locked the session";

/// Phase 18's exit check for logind: the lock example holds a delay
/// inhibitor from a fake logind, and when logind says the machine is
/// about to sleep, it lets go only after the compositor said the session
/// is locked, and its lock screen shows.
#[test]
#[ignore = "needs headless Sway"]
fn the_lock_example_locks_before_the_machine_sleeps() {
  const TEST: &str = "the_lock_example_locks_before_the_machine_sleeps";
  run_as_child();
  let sway = Sway::start();
  sway.msg(&["output", "HEADLESS-1", "mode", "1280x720", "scale", "1"]);
  let bus = PrivateBus::start();
  let logind = FakeLogind::start(&bus);
  let shell = ExampleBar::spawn(
    &sway,
    this_as_shell(module_path!(), TEST),
    &[
      (CHILD, "lock example"),
      ("DBUS_SYSTEM_BUS_ADDRESS", &bus.address),
    ],
  );
  let inhibitor = logind
    .inhibitors
    .recv_timeout(Duration::from_secs(10))
    .expect("the lock example asks for an inhibitor");
  let let_go = hung_up(inhibitor);
  std::thread::sleep(Duration::from_millis(500));
  assert!(let_go.try_recv().is_err(), "let go before any sleep");
  let early = shell.drain();
  assert!(!early.iter().any(|line| line.contains(LOCKED)), "{early:?}");

  logind.prepare_for_sleep(&bus, true);
  let let_go_at = let_go
    .recv_timeout(Duration::from_secs(10))
    .expect("the inhibitor let go");
  let line = shell.wait_for(LOCKED);
  let locked_at: crabshell::jiff::Timestamp = line
    .split_whitespace()
    .next()
    .and_then(|time| time.parse().ok())
    .unwrap_or_else(|| panic!("no time in {line:?}"));
  assert!(
    locked_at <= let_go_at,
    "let go at {let_go_at}, before the lock at {locked_at}"
  );
  wait_for_shot(&sway, "HEADLESS-1", "the lock screen", |shot| {
    mostly(shot, LOCK_SCREEN)
  });
  // After the resume, it holds sleep off again.
  logind.prepare_for_sleep(&bus, false);
  logind
    .inhibitors
    .recv_timeout(Duration::from_secs(10))
    .expect("a new inhibitor after the resume");
}

/// A channel that gets the time once every write end of `pipe` is
/// closed, as logind sees an inhibitor go.
fn hung_up(mut pipe: std::io::PipeReader) -> mpsc::Receiver<crabshell::jiff::Timestamp> {
  use std::io::Read;

  let (sender, receiver) = mpsc::channel();
  std::thread::spawn(move || {
    let mut byte = [0];
    while pipe.read(&mut byte).is_ok_and(|read| read > 0) {}
    let _ = sender.send(crabshell::jiff::Timestamp::now());
  });
  receiver
}

/// A stand-in for logind on a private system bus, answering on a thread
/// of its own until the bus goes. `Inhibit` hands out a pipe's write end
/// and sends its read end to [`inhibitors`](Self::inhibitors).
struct FakeLogind {
  inhibitors: mpsc::Receiver<std::io::PipeReader>,
}

impl FakeLogind {
  fn start(bus: &PrivateBus) -> FakeLogind {
    let (sender, inhibitors) = mpsc::channel();
    let (up, started) = mpsc::channel();
    let address = bus.address.clone();
    std::thread::spawn(move || zbus::block_on(fake_logind(address, sender, up)));
    started
      .recv_timeout(Duration::from_secs(5))
      .expect("the fake logind on the bus");
    FakeLogind { inhibitors }
  }

  /// Has it send `PrepareForSleep(start)`. Only logind's own connection
  /// counts, so a test method of its own asks it to.
  fn prepare_for_sleep(&self, bus: &PrivateBus, start: bool) {
    let output = Command::new("gdbus")
      .args(["call", "--address", &bus.address])
      .args(["--dest", "org.freedesktop.login1"])
      .args(["--object-path", "/org/freedesktop/login1"])
      .args(["--method", "org.example.FakeLogind.PrepareForSleep"])
      .arg(start.to_string())
      .output()
      .expect("gdbus runs");
    assert!(output.status.success(), "gdbus: {output:?}");
  }
}

/// The fake logind: `Inhibit`, `Get` of `PreparingForSleep`, which is
/// false, and the test's `PrepareForSleep`.
async fn fake_logind(
  address: String,
  inhibitors: mpsc::Sender<std::io::PipeReader>,
  up: mpsc::Sender<()>,
) {
  use std::future::poll_fn;
  use std::os::fd::OwnedFd;
  use std::pin::Pin;

  use zbus::export::futures_core::Stream;

  let connection = zbus::connection::Builder::address(address.as_str())
    .name("org.freedesktop.login1")
    .build()
    .await
    .expect("the fake logind joins the bus");
  let mut messages = zbus::MessageStream::from(&connection);
  let _ = up.send(());
  while let Some(Ok(call)) = poll_fn(|cx| Pin::new(&mut messages).poll_next(cx)).await {
    let header = call.header();
    if header.message_type() != zbus::message::Type::MethodCall {
      continue;
    }
    let reply = zbus::Message::method_return(&header);
    let reply = match header.member().map(|member| member.as_str()) {
      Some("Inhibit") => {
        let (read, write) = std::io::pipe().expect("a pipe");
        let _ = inhibitors.send(read);
        reply.build(&zbus::Fd::from(OwnedFd::from(write)))
      }
      Some("Get") => reply.build(&zbus::Variant::from(false)),
      Some("PrepareForSleep") => {
        let start: bool = call.body().deserialize().expect("a bool");
        let (path, interface) = ("/org/freedesktop/login1", "org.freedesktop.login1.Manager");
        connection
          .emit_signal(None::<&str>, path, interface, "PrepareForSleep", &start)
          .await
          .expect("PrepareForSleep sent");
        reply.build(&())
      }
      _ => zbus::Message::error(&header, "org.freedesktop.DBus.Error.UnknownMethod")
        .build(&"the fake logind has no such method"),
    };
    if connection.send(&reply.expect("a reply")).await.is_err() {
      return;
    }
  }
}
