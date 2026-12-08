use super::*;

/// What an idle watch said, in order.
fn watch_idle(shell: &mut Shell, timeout: Duration) -> Rc<RefCell<Vec<bool>>> {
  let said = Rc::new(RefCell::new(Vec::new()));
  let log = Rc::clone(&said);
  shell
    .event_loop
    .platform()
    .watch_idle(timeout, move |idle| log.borrow_mut().push(idle))
    .expect("Sway has ext-idle-notify-v1 and a seat");
  said
}

#[test]
#[ignore = "needs headless Sway"]
fn an_idle_watch_fires_after_its_timeout_and_input_ends_it() {
  let sway = Sway::start();
  let mut pointer = VirtualPointer::new(&sway);
  let mut shell = Shell::build(&sway, PLAIN);
  shell.wait_for_bar("HEADLESS-1");
  settle(&mut shell.event_loop);
  let said = watch_idle(&mut shell, Duration::from_millis(400));
  let started = Instant::now();
  run_until(&mut shell.event_loop, "idle", |_| {
    said.borrow().as_slice() == [true]
  });
  assert!(
    started.elapsed() >= Duration::from_millis(350),
    "{:?}",
    started.elapsed()
  );

  // Idle, nothing wakes the shell: one dispatch sleeps the whole time.
  let started = Instant::now();
  shell
    .event_loop
    .dispatch(Some(Duration::from_secs(2)))
    .expect("the connection works");
  let slept = started.elapsed();
  assert!(slept >= Duration::from_millis(1900), "woke after {slept:?}");

  pointer.move_to(900, 500, (1920, 1080));
  run_until(&mut shell.event_loop, "back", |_| {
    said.borrow().as_slice() == [true, false]
  });
}

#[test]
#[ignore = "needs headless Sway"]
fn a_bar_that_inhibits_idle_holds_the_watch_off_until_it_stops() {
  let sway = Sway::start();
  let mut shell = Shell::build(&sway, PLAIN);
  shell.knobs.awake.set(true);
  shell.wait_for_bar("HEADLESS-1");
  settle(&mut shell.event_loop);
  let said = watch_idle(&mut shell, Duration::from_millis(300));
  let until = Instant::now() + Duration::from_millis(1200);
  while Instant::now() < until {
    shell
      .event_loop
      .dispatch(Some(Duration::from_millis(100)))
      .expect("the connection works");
  }
  assert!(
    said.borrow().is_empty(),
    "idle while inhibited: {:?}",
    said.borrow()
  );

  shell.knobs.awake.set(false);
  run_until(&mut shell.event_loop, "idle once uninhibited", |_| {
    said.borrow().as_slice() == [true]
  });
}

#[test]
#[ignore = "needs headless Sway"]
fn an_ended_idle_watch_says_nothing_more() {
  let sway = Sway::start();
  let mut shell = Shell::build(&sway, PLAIN);
  shell.wait_for_bar("HEADLESS-1");
  settle(&mut shell.event_loop);
  let said = Rc::new(RefCell::new(Vec::new()));
  let log = Rc::clone(&said);
  let platform = shell.event_loop.platform();
  let watch = platform
    .watch_idle(Duration::from_millis(300), move |idle| {
      log.borrow_mut().push(idle)
    })
    .expect("a watch");
  platform.unwatch_idle(watch);
  platform.unwatch_idle(watch);
  let until = Instant::now() + Duration::from_millis(900);
  while Instant::now() < until {
    shell
      .event_loop
      .dispatch(Some(Duration::from_millis(100)))
      .expect("the connection works");
  }
  assert!(said.borrow().is_empty());
}

#[test]
#[ignore = "needs headless Sway"]
fn an_idle_watch_that_panics_is_logged_and_the_shell_goes_on() {
  let (logs, _logging) = capture_logs();
  let sway = Sway::start();
  let mut shell = Shell::build(&sway, PLAIN);
  let id = shell.wait_for_bar("HEADLESS-1");
  settle(&mut shell.event_loop);
  shell
    .event_loop
    .platform()
    .watch_idle(Duration::from_millis(200), |_| panic!("idle panic"))
    .expect("a watch");
  run_until(&mut shell.event_loop, "the panic logged", |_| {
    logs.text().contains("an idle watch panicked: idle panic")
  });
  // Still drawing.
  let before = shell
    .event_loop
    .platform()
    .window_info(id)
    .expect("held")
    .commits;
  shell.knobs.label.set(String::from("after"));
  run_until(&mut shell.event_loop, "a frame", |platform| {
    platform
      .window_info(id)
      .is_some_and(|info| info.commits > before)
  });
}

/// What a toplevel watch heard: the last list, and how many lists came.
type Heard = Rc<RefCell<(Vec<Toplevel>, u32)>>;

fn watch_toplevels(shell: &mut Shell) -> Heard {
  let heard = Heard::default();
  let log = Rc::clone(&heard);
  shell.event_loop.platform().watch_toplevels(move |list, _| {
    let mut log = log.borrow_mut();
    *log = (list.to_vec(), log.1 + 1);
  });
  heard
}

/// The toplevel titled `title` in the last list heard.
fn titled(heard: &Heard, title: &str) -> Option<Toplevel> {
  let heard = heard.borrow();
  heard
    .0
    .iter()
    .find(|toplevel| toplevel.title == title)
    .cloned()
}

/// Shows a floating window titled `title`, which hides when asked to
/// close, and its title and visibility.
fn show_floating(shell: &mut Shell, title: &str) -> (Signal<String>, Signal<bool>) {
  let cx = Cx::new(shell.runtime.new_owner());
  let (title, open) = (cx.signal(title.to_owned()), cx.signal(true));
  let window = FloatingWindow::new()
    .title(move || title.get())
    .width(300)
    .height(200)
    .visible(move || open.get())
    .on_close(move |_| open.set(false))
    .child(Text::new("floating"));
  shell
    .event_loop
    .platform()
    .add_window(Window::floating(&cx, window));
  (title, open)
}

#[test]
#[ignore = "needs headless Sway"]
fn toplevels_are_listed_with_their_title_app_id_and_outputs() {
  let sway = Sway::start();
  let mut shell = Shell::new(&sway);
  shell.wait_for_bar("HEADLESS-1");
  let (title, open) = show_floating(&mut shell, "crabshell-floating");
  let heard = watch_toplevels(&mut shell);
  // Sway lists a window before it says which output it is on.
  run_until(&mut shell.event_loop, "the floating window", |_| {
    titled(&heard, "crabshell-floating").is_some_and(|toplevel| toplevel.outputs == ["HEADLESS-1"])
  });
  let ours = titled(&heard, "crabshell-floating").expect("listed");
  // A floating window is listed with its default app id, and the bar is
  // no toplevel.
  assert_eq!(ours.app_id, "crabshell");
  assert_eq!(heard.borrow().0.len(), 1);

  title.set(String::from("renamed"));
  run_until(&mut shell.event_loop, "the new title", |_| {
    titled(&heard, "renamed").is_some_and(|toplevel| toplevel.id == ours.id)
  });
  sway.msg(&["create_output"]);
  sway.msg(&[
    "[title=renamed]",
    "move",
    "container",
    "to",
    "output",
    "HEADLESS-2",
  ]);
  run_until(
    &mut shell.event_loop,
    "the window on the new output",
    |_| titled(&heard, "renamed").is_some_and(|toplevel| toplevel.outputs == ["HEADLESS-2"]),
  );

  let _app = AppWindow::new(&sway, "org.example.App", "another program");
  run_until(&mut shell.event_loop, "the other program's window", |_| {
    titled(&heard, "another program").is_some_and(|toplevel| toplevel.app_id == "org.example.App")
  });
  // Hidden, the floating window's toplevel goes.
  open.set(false);
  run_until(&mut shell.event_loop, "the floating window gone", |_| {
    titled(&heard, "renamed").is_none() && heard.borrow().0.len() == 1
  });
}

#[test]
#[ignore = "needs headless Sway"]
fn toplevel_requests_reach_the_window() {
  let sway = Sway::start();
  let mut shell = Shell::new(&sway);
  shell.wait_for_bar("HEADLESS-1");
  let (_, open) = show_floating(&mut shell, "crabshell-floating");
  let heard = watch_toplevels(&mut shell);
  run_until(&mut shell.event_loop, "the floating window", |_| {
    titled(&heard, "crabshell-floating").is_some()
  });
  // Opened last, the other program's window takes the focus.
  let _app = AppWindow::new(&sway, "org.example.App", "another program");
  run_until(&mut shell.event_loop, "the other window focused", |_| {
    titled(&heard, "another program").is_some_and(|toplevel| toplevel.activated)
  });
  let ours = || titled(&heard, "crabshell-floating").expect("listed");
  let id = ours().id;
  assert!(!ours().activated);

  shell.event_loop.platform().activate_toplevel(id);
  run_until(&mut shell.event_loop, "activated", |_| ours().activated);
  shell
    .event_loop
    .platform()
    .set_toplevel_fullscreen(id, true);
  run_until(&mut shell.event_loop, "fullscreen", |_| {
    ours().fullscreen
      && fullscreen_mode(&sway_tree(&sway), "crabshell-floating").as_deref() == Some("1")
  });
  shell
    .event_loop
    .platform()
    .set_toplevel_fullscreen(id, false);
  run_until(&mut shell.event_loop, "not fullscreen", |_| {
    !ours().fullscreen
  });
  // Sway ignores maximize and minimize; labwc's test below has them.

  // An unknown id is ignored.
  shell.event_loop.platform().close_toplevel(u64::MAX);
  shell.event_loop.platform().close_toplevel(id);
  run_until(&mut shell.event_loop, "the window to close", |_| {
    !open.get_untracked()
  });
}

#[test]
#[ignore = "needs headless labwc"]
fn on_labwc_maximize_and_minimize_reach_the_window() {
  let labwc = Sway::start_labwc();
  let mut shell = Shell::new(&labwc);
  shell.wait_for_bar("HEADLESS-1");
  show_floating(&mut shell, "crabshell-floating");
  let heard = watch_toplevels(&mut shell);
  run_until(&mut shell.event_loop, "the floating window", |_| {
    titled(&heard, "crabshell-floating").is_some()
  });
  let ours = || titled(&heard, "crabshell-floating").expect("listed");
  let id = ours().id;
  for maximized in [true, false] {
    let platform = shell.event_loop.platform();
    platform.set_toplevel_maximized(id, maximized);
    run_until(&mut shell.event_loop, "maximized", |_| {
      ours().maximized == maximized
    });
  }
  for minimized in [true, false] {
    let platform = shell.event_loop.platform();
    platform.set_toplevel_minimized(id, minimized);
    run_until(&mut shell.event_loop, "minimized", |_| {
      ours().minimized == minimized
    });
  }
}

#[test]
#[ignore = "needs headless Sway"]
fn nothing_hears_of_toplevels_until_a_watch_asks() {
  let sway = Sway::start();
  let mut shell = Shell::new(&sway);
  shell.wait_for_bar("HEADLESS-1");
  settle(&mut shell.event_loop);
  let wakeups = shell.event_loop.platform().stats().wayland_wakeups;
  let mut app = AppWindow::new(&sway, "org.example.App", "before");
  app.set_title("after");
  let until = Instant::now() + Duration::from_millis(500);
  while Instant::now() < until {
    shell
      .event_loop
      .dispatch(Some(Duration::from_millis(100)))
      .expect("the connection works");
  }
  assert_eq!(shell.event_loop.platform().stats().wayland_wakeups, wakeups);

  let heard = watch_toplevels(&mut shell);
  run_until(&mut shell.event_loop, "the other program's window", |_| {
    titled(&heard, "after").is_some()
  });
}

#[test]
#[ignore = "needs headless Sway"]
fn a_toplevel_watch_wakes_nothing_while_nothing_changes() {
  let sway = Sway::start();
  let mut shell = Shell::new(&sway);
  shell.wait_for_bar("HEADLESS-1");
  show_floating(&mut shell, "crabshell-floating");
  let heard = watch_toplevels(&mut shell);
  run_until(&mut shell.event_loop, "the floating window", |_| {
    titled(&heard, "crabshell-floating").is_some()
  });
  settle(&mut shell.event_loop);
  let lists = heard.borrow().1;
  // One dispatch is one iteration however soon it wakes, so it is timed.
  let started = Instant::now();
  shell
    .event_loop
    .dispatch(Some(Duration::from_secs(2)))
    .expect("the connection works");
  let slept = started.elapsed();
  assert!(slept >= Duration::from_millis(1900), "woke after {slept:?}");
  assert_eq!(heard.borrow().1, lists, "a list came with nothing changed");
}

#[test]
#[ignore = "needs headless Sway"]
fn a_toplevel_watch_that_panics_is_logged_and_the_shell_goes_on() {
  let (logs, _logging) = capture_logs();
  let sway = Sway::start();
  let mut shell = Shell::new(&sway);
  let id = shell.wait_for_bar("HEADLESS-1");
  shell
    .event_loop
    .platform()
    .watch_toplevels(|_, _| panic!("toplevel panic"));
  run_until(&mut shell.event_loop, "the panic logged", |_| {
    logs
      .text()
      .contains("a toplevel watch panicked: toplevel panic")
  });
  let before = shell
    .event_loop
    .platform()
    .window_info(id)
    .expect("held")
    .commits;
  shell.knobs.label.set(String::from("after"));
  run_until(&mut shell.event_loop, "a frame", |platform| {
    platform
      .window_info(id)
      .is_some_and(|info| info.commits > before)
  });
}

#[test]
#[ignore = "needs headless Sway"]
fn on_labwc_a_dialog_names_its_parent_until_the_parent_closes() {
  // Sway never says a window's parent; labwc does.
  let labwc = Sway::start_labwc();
  let mut shell = Shell::new(&labwc);
  shell.wait_for_bar("HEADLESS-1");
  let heard = watch_toplevels(&mut shell);
  let mut app = AppWindow::new(&labwc, "org.example.App", "main");
  app.open_child("dialog");
  run_until(&mut shell.event_loop, "the dialog and its parent", |_| {
    let main = titled(&heard, "main").map(|toplevel| toplevel.id);
    main.is_some() && titled(&heard, "dialog").is_some_and(|dialog| dialog.parent == main)
  });
  app.close_first();
  run_until(&mut shell.event_loop, "the dialog without a parent", |_| {
    titled(&heard, "main").is_none()
      && titled(&heard, "dialog").is_some_and(|dialog| dialog.parent.is_none())
  });
}

/// What a windowset watch heard: the last lists, and how many came.
type HeardSets = Rc<RefCell<(Vec<Windowset>, Vec<WindowsetProjection>, u32)>>;

fn watch_windowsets(shell: &mut Shell) -> HeardSets {
  let heard = HeardSets::default();
  let log = Rc::clone(&heard);
  shell
    .event_loop
    .platform()
    .watch_windowsets(move |sets, projections| {
      let mut log = log.borrow_mut();
      *log = (sets.to_vec(), projections.to_vec(), log.2 + 1);
    });
  heard
}

/// The windowset named `name` in the last list heard.
fn named(heard: &HeardSets, name: &str) -> Option<Windowset> {
  let heard = heard.borrow();
  heard.0.iter().find(|set| set.name == name).cloned()
}

/// The projection shown on `output` in the last list heard.
fn projection_on(heard: &HeardSets, output: &str) -> Option<WindowsetProjection> {
  let heard = heard.borrow();
  let mut found = heard
    .1
    .iter()
    .filter(|projection| projection.outputs == [output]);
  found.next().cloned()
}

#[test]
#[ignore = "needs headless Sway"]
fn sway_lists_each_outputs_windowsets_and_follows_its_outputs() {
  let sway = Sway::start();
  let mut shell = Shell::new(&sway);
  shell.wait_for_bar("HEADLESS-1");
  let heard = watch_windowsets(&mut shell);
  run_until(&mut shell.event_loop, "HEADLESS-1's windowset", |_| {
    let first = projection_on(&heard, "HEADLESS-1").map(|projection| projection.id);
    first.is_some() && named(&heard, "1").is_some_and(|set| set.active && set.projection == first)
  });
  // Sway creates, activates and moves workspaces, and can't deactivate
  // or remove them.
  let first = projection_on(&heard, "HEADLESS-1").expect("listed");
  let one = named(&heard, "1").expect("listed");
  assert!(first.can_create);
  assert!(one.can_activate && one.can_assign && !one.can_deactivate && !one.can_remove);
  assert_ne!(one.id, first.id, "ids name one thing each");

  sway.msg(&["create_output"]);
  run_until(&mut shell.event_loop, "HEADLESS-2's windowset", |_| {
    let second = projection_on(&heard, "HEADLESS-2").map(|projection| projection.id);
    second.is_some() && named(&heard, "2").is_some_and(|set| set.projection == second)
  });
  let second = projection_on(&heard, "HEADLESS-2").expect("listed");
  // Announced again under the same name, an output gets a new projection.
  sway.msg(&["output", "HEADLESS-2", "disable"]);
  run_until(
    &mut shell.event_loop,
    "HEADLESS-2's projection gone",
    |_| projection_on(&heard, "HEADLESS-2").is_none() && named(&heard, "2").is_none(),
  );
  sway.msg(&["output", "HEADLESS-2", "enable"]);
  run_until(
    &mut shell.event_loop,
    "HEADLESS-2's projection back",
    |_| {
      let again = projection_on(&heard, "HEADLESS-2").filter(|again| again.id != second.id);
      let again = again.map(|again| again.id);
      again.is_some() && named(&heard, "2").is_some_and(|set| set.projection == again)
    },
  );
  sway.msg(&["output", "HEADLESS-2", "unplug"]);
  run_until(
    &mut shell.event_loop,
    "only HEADLESS-1's projection",
    |_| heard.borrow().1 == [first.clone()],
  );
}

#[test]
#[ignore = "needs headless Sway"]
fn windowset_requests_reach_sway() {
  let (logs, _logging) = capture_logs();
  let sway = Sway::start();
  let mut shell = Shell::new(&sway);
  shell.wait_for_bar("HEADLESS-1");
  let heard = watch_windowsets(&mut shell);
  // A window keeps workspace 1 once another shows.
  let _app = AppWindow::new(&sway, "org.example.App", "another program");
  sway.msg(&["workspace", "two"]);
  run_until(&mut shell.event_loop, "workspace two", |_| {
    named(&heard, "two").is_some_and(|set| set.active)
      && named(&heard, "1").is_some_and(|set| !set.active)
  });
  let one = named(&heard, "1").expect("listed").id;
  let first = projection_on(&heard, "HEADLESS-1").expect("listed").id;

  shell.event_loop.platform().activate_windowset(one);
  // Sway deletes the empty workspace it left.
  run_until(&mut shell.event_loop, "workspace 1 shown", |_| {
    named(&heard, "1").is_some_and(|set| set.active) && named(&heard, "two").is_none()
  });
  shell
    .event_loop
    .platform()
    .create_windowset(first, String::from("made"));
  run_until(&mut shell.event_loop, "a new workspace", |_| {
    named(&heard, "made").is_some_and(|set| set.active && set.projection == Some(first))
  });
  sway.msg(&["create_output"]);
  run_until(&mut shell.event_loop, "HEADLESS-2's projection", |_| {
    projection_on(&heard, "HEADLESS-2").is_some()
  });
  let second = projection_on(&heard, "HEADLESS-2").expect("listed").id;
  shell.event_loop.platform().assign_windowset(one, second);
  run_until(&mut shell.event_loop, "workspace 1 on HEADLESS-2", |_| {
    named(&heard, "1").is_some_and(|set| set.projection == Some(second))
  });

  // Unknown ids, and a windowset's id where a projection's goes, are
  // ignored; names the protocol can't carry are refused and logged.
  let lists = heard.borrow().2;
  let platform = shell.event_loop.platform();
  platform.activate_windowset(u64::MAX);
  platform.create_windowset(one, String::from("nowhere"));
  platform.assign_windowset(one, one);
  platform.create_windowset(first, String::from("nul\0inside"));
  platform.create_windowset(first, "long".repeat(1001));
  settle(&mut shell.event_loop);
  assert_eq!(
    heard.borrow().2,
    lists,
    "an ignored request changed something"
  );
  let refused = "a windowset's name must be at most 4000 bytes and hold no NUL";
  assert_eq!(logs.text().matches(refused).count(), 2, "{}", logs.text());
}

#[test]
#[ignore = "needs headless Sway"]
fn nothing_hears_of_windowsets_until_a_watch_asks() {
  let sway = Sway::start();
  let mut shell = Shell::new(&sway);
  shell.wait_for_bar("HEADLESS-1");
  settle(&mut shell.event_loop);
  let wakeups = shell.event_loop.platform().stats().wayland_wakeups;
  sway.msg(&["workspace", "two"]);
  let until = Instant::now() + Duration::from_millis(500);
  while Instant::now() < until {
    shell
      .event_loop
      .dispatch(Some(Duration::from_millis(100)))
      .expect("the connection works");
  }
  assert_eq!(shell.event_loop.platform().stats().wayland_wakeups, wakeups);

  let heard = watch_windowsets(&mut shell);
  run_until(&mut shell.event_loop, "workspace two", |_| {
    named(&heard, "two").is_some_and(|set| set.active)
  });
}

#[test]
#[ignore = "needs headless Sway"]
fn a_windowset_watch_wakes_nothing_while_nothing_changes() {
  let sway = Sway::start();
  let mut shell = Shell::new(&sway);
  shell.wait_for_bar("HEADLESS-1");
  let heard = watch_windowsets(&mut shell);
  run_until(&mut shell.event_loop, "workspace 1", |_| {
    named(&heard, "1").is_some()
  });
  settle(&mut shell.event_loop);
  let lists = heard.borrow().2;
  // One dispatch is one iteration however soon it wakes, so it is timed.
  let started = Instant::now();
  shell
    .event_loop
    .dispatch(Some(Duration::from_secs(2)))
    .expect("the connection works");
  let slept = started.elapsed();
  assert!(slept >= Duration::from_millis(1900), "woke after {slept:?}");
  assert_eq!(heard.borrow().2, lists, "a list came with nothing changed");
}

#[test]
#[ignore = "needs headless Sway"]
fn a_windowset_watch_that_panics_is_logged_and_the_shell_goes_on() {
  let (logs, _logging) = capture_logs();
  let sway = Sway::start();
  let mut shell = Shell::new(&sway);
  let id = shell.wait_for_bar("HEADLESS-1");
  shell
    .event_loop
    .platform()
    .watch_windowsets(|_, _| panic!("windowset panic"));
  run_until(&mut shell.event_loop, "the panic logged", |_| {
    logs
      .text()
      .contains("a windowset watch panicked: windowset panic")
  });
  let before = shell
    .event_loop
    .platform()
    .window_info(id)
    .expect("held")
    .commits;
  shell.knobs.label.set(String::from("after"));
  run_until(&mut shell.event_loop, "a frame", |platform| {
    platform
      .window_info(id)
      .is_some_and(|info| info.commits > before)
  });
}
