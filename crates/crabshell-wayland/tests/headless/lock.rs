use super::*;

/// The lock screen's background.
pub(super) const MAGENTA: Color = Color::rgb(0xff, 0x00, 0xff);

/// The bar's background.
pub(super) const BAR: Color = Color::rgb(0x1e, 0x1e, 0x2e);

/// What a test lock screen reads and writes.
#[derive(Clone, Copy)]
struct Locker {
  /// Its `locked`.
  on: Signal<bool>,
  /// What its text fields hold.
  typed: Signal<String>,
  /// What the compositor says.
  locked: ReadSignal<bool>,
  /// Its `refused`.
  refusal: Signal<bool>,
  id: LockId,
}

/// Adds a lock screen to `event_loop`'s platform, under `cx`: magenta,
/// with each output's name, a text field that takes the focus and a
/// button that unlocks. It locks once `on` turns true.
fn add_locker(event_loop: &mut EventLoop, cx: &Cx) -> Locker {
  let on = cx.signal(false);
  let typed = cx.signal(String::new());
  let refusal = cx.signal(false);
  let lock = Lock::new(
    cx,
    SessionLock::new()
      .locked(move || on.get())
      .refused(refusal)
      .style(Style::new().background(MAGENTA).color(Color::rgb(0, 0, 0)))
      .surface(move |_, output| {
        Column::new()
          .child(Text::new(output.name()))
          .child(TextInput::new(typed).focus(true))
          .child(Button::new(Text::new("unlock")).on_click(move |_| on.set(false)))
      }),
  );
  let locked = lock.locked();
  let id = event_loop.platform().add_session_lock(lock);
  Locker {
    on,
    typed,
    locked,
    refusal,
    id,
  }
}

/// The lock surfaces held, by output, in the order they came.
fn lock_surfaces(platform: &Platform) -> Vec<(String, WindowId)> {
  platform
    .windows()
    .filter(|(_, window)| window.view().root().path().starts_with("SessionLock["))
    .map(|(id, window)| (window.output().name(), id))
    .collect()
}

/// Dispatches until the compositor says the session is `locked`, as
/// `locker` hears it, and returns how long that took.
fn wait_locked(event_loop: &mut EventLoop, locker: Locker, locked: bool) -> Duration {
  let started = Instant::now();
  run_until(event_loop, &format!("locked to be {locked}"), |_| {
    locker.locked.get_untracked() == locked
  });
  started.elapsed()
}

/// Two outputs, HEADLESS-1 at 1280 by 720 and HEADLESS-2 at 640 by 360
/// and scale 2, each with the test bar.
fn two_outputs(sway: &Sway) -> Shell {
  sway.msg(&["output", "HEADLESS-1", "mode", "1280x720", "scale", "1"]);
  sway.msg(&["create_output"]);
  sway.msg(&["output", "HEADLESS-2", "mode", "640x360", "scale", "2"]);
  let mut shell = Shell::new(sway);
  shell.wait_for_bar("HEADLESS-1");
  shell.wait_for_bar("HEADLESS-2");
  shell
}

#[test]
#[ignore = "needs headless Sway"]
fn locking_covers_every_output_and_unlocking_shows_the_bars_again() {
  let sway = Sway::start();
  let mut shell = two_outputs(&sway);
  shell.runtime.flush();
  let before = shell.runtime.node_count();
  let cx = Cx::new(shell.runtime.new_owner());
  let locker = add_locker(&mut shell.event_loop, &cx);
  shell.runtime.flush();
  let nodes = shell.runtime.node_count();

  assert!(!shell.event_loop.platform().session_locked());
  locker.on.set(true);
  let took = wait_locked(&mut shell.event_loop, locker, true);
  eprintln!("the compositor locked {took:?} after the shell asked");
  assert!(shell.event_loop.platform().session_locked());
  let platform = shell.event_loop.platform();
  let surfaces = lock_surfaces(platform);
  let names: Vec<&str> = surfaces.iter().map(|(name, _)| name.as_str()).collect();
  assert_eq!(names, ["HEADLESS-1", "HEADLESS-2"]);
  let info = |id| platform.window_info(id).expect("held");
  assert_eq!(info(surfaces[0].1).size, Some((1280, 720)));
  assert_eq!(info(surfaces[1].1).size, Some((320, 180)));
  assert_eq!(info(surfaces[1].1).buffer_size, Some((640, 360)));
  // Right of the centered button there is no text: all magenta, the
  // bars' tops too.
  wait_for_color(
    &sway,
    &mut shell.event_loop,
    "HEADLESS-1",
    (700, 0, 580, 720),
    MAGENTA,
  );
  wait_for_color(
    &sway,
    &mut shell.event_loop,
    "HEADLESS-2",
    (400, 0, 240, 360),
    MAGENTA,
  );

  locker.on.set(false);
  wait_locked(&mut shell.event_loop, locker, false);
  assert!(!shell.event_loop.platform().session_locked());
  assert!(lock_surfaces(shell.event_loop.platform()).is_empty());
  wait_for_color(
    &sway,
    &mut shell.event_loop,
    "HEADLESS-1",
    (600, 0, 300, 30),
    BAR,
  );
  shell.runtime.flush();
  assert_eq!(shell.runtime.node_count(), nodes, "the surfaces are freed");

  shell.event_loop.platform().remove_session_lock(locker.id);
  assert_eq!(shell.event_loop.platform().session_locks(), 0);
  cx.owner().dispose();
  shell.runtime.flush();
  assert_eq!(shell.runtime.node_count(), before, "the lock is freed");
}

#[test]
#[ignore = "needs headless Sway"]
fn an_output_added_while_locked_gets_a_surface_and_one_unplugged_drops_it() {
  let sway = Sway::start();
  sway.msg(&["output", "HEADLESS-1", "mode", "1280x720", "scale", "1"]);
  let mut shell = Shell::new(&sway);
  shell.wait_for_bar("HEADLESS-1");
  let cx = Cx::new(shell.runtime.new_owner());
  let locker = add_locker(&mut shell.event_loop, &cx);
  locker.on.set(true);
  wait_locked(&mut shell.event_loop, locker, true);

  sway.msg(&["create_output"]);
  sway.msg(&["output", "HEADLESS-2", "mode", "640x360", "scale", "1"]);
  run_until(
    &mut shell.event_loop,
    "HEADLESS-2's lock surface",
    |platform| {
      lock_surfaces(platform).iter().any(|(name, id)| {
        name == "HEADLESS-2"
          && platform
            .window_info(*id)
            .is_some_and(|info| info.commits > 0)
      })
    },
  );
  wait_for_color(
    &sway,
    &mut shell.event_loop,
    "HEADLESS-2",
    (400, 0, 240, 360),
    MAGENTA,
  );

  sway.msg(&["output", "HEADLESS-2", "unplug"]);
  run_until(
    &mut shell.event_loop,
    "HEADLESS-2's surface to go",
    |platform| {
      lock_surfaces(platform)
        .iter()
        .all(|(name, _)| name == "HEADLESS-1")
    },
  );
  assert!(locker.locked.get_untracked(), "still locked");
}

#[test]
#[ignore = "needs headless Sway"]
fn typing_reaches_a_field_on_the_lock_surface_and_a_click_unlocks() {
  let sway = Sway::start();
  sway.msg(&["output", "HEADLESS-1", "mode", "1280x720", "scale", "1"]);
  // As on a real seat, the keyboard is there when the surface maps.
  let mut keyboard = VirtualKeyboard::new(&sway);
  let mut pointer = VirtualPointer::new(&sway);
  let mut shell = Shell::new(&sway);
  shell.wait_for_bar("HEADLESS-1");
  let cx = Cx::new(shell.runtime.new_owner());
  let locker = add_locker(&mut shell.event_loop, &cx);
  locker.on.set(true);
  wait_locked(&mut shell.event_loop, locker, true);
  settle(&mut shell.event_loop);

  keyboard.tap(keys::H);
  keyboard.tap(keys::I);
  run_until(&mut shell.event_loop, "the typing", |_| {
    locker.typed.get_untracked() == "hi"
  });

  let platform = shell.event_loop.platform();
  let (_, id) = lock_surfaces(platform)[0];
  let (_, window) = platform
    .windows()
    .find(|(held, _)| *held == id)
    .expect("held");
  let view = window.view();
  let column = view.root().children().next().expect("the column");
  let button = column.children().nth(2).expect("the unlock button").rect();
  drop(view);
  let (x, y) = center(button, (0.0, 0.0));
  pointer.move_to(x as u32, y as u32, (1280, 720));
  pointer.click();
  wait_locked(&mut shell.event_loop, locker, false);
}

#[test]
#[ignore = "needs headless Sway"]
fn escape_reaches_the_locks_on_key_and_a_panicking_one_is_contained() {
  let sway = Sway::start();
  sway.msg(&["output", "HEADLESS-1", "mode", "1280x720", "scale", "1"]);
  let mut keyboard = VirtualKeyboard::new(&sway);
  let mut shell = Shell::new(&sway);
  shell.wait_for_bar("HEADLESS-1");
  let (logs, _logging) = capture_logs();
  let cx = Cx::new(shell.runtime.new_owner());
  let on = cx.signal(false);
  let typed = cx.signal(String::new());
  let lock = Lock::new(
    &cx,
    SessionLock::new()
      .locked(move || on.get())
      .style(Style::new().background(MAGENTA))
      .surface(move |_, _| TextInput::new(typed).focus(true))
      .on_key(move |_, event| match event.key {
        Key::Escape => {
          typed.set(String::new());
          true
        }
        Key::Up => panic!("up failure"),
        _ => false,
      }),
  );
  let locked = lock.locked();
  shell.event_loop.platform().add_session_lock(lock);
  on.set(true);
  run_until(&mut shell.event_loop, "the lock", |_| {
    locked.get_untracked()
  });
  settle(&mut shell.event_loop);

  keyboard.tap(keys::H);
  keyboard.tap(keys::I);
  run_until(&mut shell.event_loop, "the typing", |_| {
    typed.get_untracked() == "hi"
  });
  keyboard.tap(keys::ESC);
  run_until(&mut shell.event_loop, "Escape to clear the field", |_| {
    typed.get_untracked().is_empty()
  });
  keyboard.tap(keys::UP);
  run_until(&mut shell.event_loop, "the panic to be logged", |_| {
    logs
      .text()
      .contains("handler SessionLock[HEADLESS-1].on_key panicked and is disabled: up failure")
  });
  keyboard.tap(keys::H);
  run_until(&mut shell.event_loop, "typing after the panic", |_| {
    typed.get_untracked() == "h"
  });
  assert!(locked.get_untracked(), "still locked");
}

#[test]
#[ignore = "needs headless Sway"]
fn a_second_lock_after_the_first_ended_locks_again() {
  let sway = Sway::start();
  let mut shell = Shell::new(&sway);
  shell.wait_for_bar("HEADLESS-1");
  let cx = Cx::new(shell.runtime.new_owner());
  let locker = add_locker(&mut shell.event_loop, &cx);
  for _ in 0..2 {
    locker.on.set(true);
    wait_locked(&mut shell.event_loop, locker, true);
    assert_eq!(lock_surfaces(shell.event_loop.platform()).len(), 1);
    locker.on.set(false);
    wait_locked(&mut shell.event_loop, locker, false);
    assert!(lock_surfaces(shell.event_loop.platform()).is_empty());
  }
}

#[test]
#[ignore = "needs headless Sway"]
fn a_new_locker_takes_over_from_one_that_died_while_locked() {
  let sway = Sway::start();
  sway.msg(&["output", "HEADLESS-1", "mode", "1280x720", "scale", "1"]);
  let runtime = Runtime::current();
  let cx = Cx::new(runtime.new_owner());
  let mut first = sway.connect();
  let locker = add_locker(&mut first, &cx);
  locker.on.set(true);
  wait_locked(&mut first, locker, true);
  // Its connection closes, as when the shell crashes or exits for a
  // reload.
  drop(first);
  // Sway keeps the session locked and shows red in its place.
  let deadline = Instant::now() + Duration::from_secs(10);
  let red = Color::rgb(0xff, 0x00, 0x00);
  while !all_of(
    &area(&sway.screenshot("HEADLESS-1"), (0, 0, 1280, 720)),
    red,
  ) {
    assert!(Instant::now() < deadline, "Sway never showed red");
    std::thread::sleep(Duration::from_millis(50));
  }

  let mut second = sway.connect();
  let locker = add_locker(&mut second, &cx);
  locker.on.set(true);
  let took = wait_locked(&mut second, locker, true);
  eprintln!("a new locker locked {took:?} after asking");
  wait_for_color(
    &sway,
    &mut second,
    "HEADLESS-1",
    (700, 0, 580, 720),
    MAGENTA,
  );
  locker.on.set(false);
  wait_locked(&mut second, locker, false);
}

#[test]
#[ignore = "needs headless Sway"]
fn a_lock_another_client_holds_is_refused_and_asked_again_later() {
  let (logs, _logging) = capture_logs();
  let sway = Sway::start();
  let runtime = Runtime::current();
  let cx = Cx::new(runtime.new_owner());
  let mut holder = sway.connect();
  let held = add_locker(&mut holder, &cx);
  held.on.set(true);
  wait_locked(&mut holder, held, true);
  assert!(!held.refusal.get_untracked(), "a lock that took");

  let mut second = sway.connect();
  let refused = add_locker(&mut second, &cx);
  refused.on.set(true);
  run_until(&mut second, "the refusal", |_| {
    refused.refusal.get_untracked()
  });
  assert!(
    logs
      .text()
      .contains("the compositor refused or ended the session lock")
  );
  assert!(!refused.locked.get_untracked());
  assert!(lock_surfaces(second.platform()).is_empty());

  held.on.set(false);
  wait_locked(&mut holder, held, false);
  assert!(!held.refusal.get_untracked(), "an unlock isn't a refusal");
  // Still true: asked again only once it turns false and true.
  settle(&mut second);
  assert!(!refused.locked.get_untracked());
  assert!(refused.refusal.get_untracked(), "until locked turns false");
  refused.on.set(false);
  settle(&mut second);
  assert!(!refused.refusal.get_untracked(), "cleared with locked");
  refused.on.set(true);
  wait_locked(&mut second, refused, true);
  assert!(!refused.refusal.get_untracked());
}

#[test]
#[ignore = "needs headless Sway"]
fn a_locked_session_wakes_nothing_while_nothing_changes() {
  let sway = Sway::start();
  let mut shell = Shell::new(&sway);
  shell.wait_for_bar("HEADLESS-1");
  let cx = Cx::new(shell.runtime.new_owner());
  let locker = add_locker(&mut shell.event_loop, &cx);
  locker.on.set(true);
  wait_locked(&mut shell.event_loop, locker, true);
  settle(&mut shell.event_loop);
  let before = shell.event_loop.platform().stats();
  let started = Instant::now();
  shell
    .event_loop
    .dispatch(Some(Duration::from_secs(2)))
    .expect("the connection works");
  let slept = started.elapsed();
  assert!(slept >= Duration::from_millis(1900), "woke after {slept:?}");
  let after = shell.event_loop.platform().stats();
  assert_eq!(after.commits, before.commits, "frames");
  assert_eq!(after.wayland_wakeups, before.wayland_wakeups, "events");
}

/// A shell beside the old one of a reload, which may hold the session,
/// asks for no lock until it runs alone.
#[test]
#[ignore = "needs headless Sway"]
fn a_shell_not_alone_locks_only_once_it_is() {
  let sway = Sway::start();
  let mut event_loop = sway.connect();
  event_loop.platform().set_alone(false);
  let cx = Cx::new(Runtime::current().new_owner());
  let locker = add_locker(&mut event_loop, &cx);
  locker.on.set(true);
  settle(&mut event_loop);
  assert!(
    !locker.locked.get_untracked(),
    "not locked beside the old shell"
  );
  event_loop.platform().set_alone(true);
  wait_locked(&mut event_loop, locker, true);
  locker.on.set(false);
  wait_locked(&mut event_loop, locker, false);
}

#[test]
#[ignore = "needs headless Sway"]
fn a_lock_dropped_while_locked_leaves_the_session_locked() {
  let (logs, _logging) = capture_logs();
  let sway = Sway::start();
  sway.msg(&["output", "HEADLESS-1", "mode", "1280x720", "scale", "1"]);
  let mut shell = Shell::new(&sway);
  shell.wait_for_bar("HEADLESS-1");
  let cx = Cx::new(shell.runtime.new_owner());
  let locker = add_locker(&mut shell.event_loop, &cx);
  locker.on.set(true);
  wait_locked(&mut shell.event_loop, locker, true);

  shell.event_loop.platform().remove_session_lock(locker.id);
  cx.owner().dispose();
  settle(&mut shell.event_loop);
  assert!(lock_surfaces(shell.event_loop.platform()).is_empty());
  assert!(
    logs.text().contains("the session stays locked"),
    "{}",
    logs.text()
  );
  // Sway blanks the output in black, the bar included.
  let black = Color::rgb(0, 0, 0);
  wait_for_color(
    &sway,
    &mut shell.event_loop,
    "HEADLESS-1",
    (0, 0, 1280, 720),
    black,
  );
  assert_eq!(shell.event_loop.platform().session_locks(), 1, "kept");
}

#[test]
#[ignore = "needs headless Sway"]
fn a_popup_from_a_lock_surface_is_logged_once_and_never_shown() {
  let (logs, _logging) = capture_logs();
  let sway = Sway::start();
  sway.msg(&["output", "HEADLESS-1", "mode", "1280x720", "scale", "1"]);
  let mut pointer = VirtualPointer::new(&sway);
  let mut event_loop = sway.connect();
  let cx = Cx::new(Runtime::current().new_owner());
  let lock = Lock::new(
    &cx,
    SessionLock::new().locked(true).surface(|_, _| {
      Row::new().child(
        Button::new(Text::new("menu"))
          .on_click(|cx| cx.open_popup(|_| PopupWindow::new().child(Text::new("entry")))),
      )
    }),
  );
  let locked = lock.locked();
  event_loop.platform().add_session_lock(lock);
  run_until(&mut event_loop, "the lock", |_| locked.get_untracked());
  settle(&mut event_loop);
  pointer.move_to(10, 8, (1280, 720));
  pointer.click();
  settle(&mut event_loop);
  let platform = event_loop.platform();
  let popups = popups(platform);
  assert_eq!(popups.len(), 1, "the click opened a popup");
  assert!(!platform.window_info(popups[0]).expect("held").shown);
  // Once, not at every turn of the loop since.
  assert_eq!(
    logs
      .text()
      .matches("a lock surface can't open popups")
      .count(),
    1,
    "{}",
    logs.text()
  );
}
