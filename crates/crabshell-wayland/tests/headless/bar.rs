use super::*;

#[test]
#[ignore = "needs headless Sway"]
fn a_bar_has_the_right_buffer_and_matches_the_offscreen_render_at_each_scale() {
  for (scale, factor) in [("1", 1.0), ("1.5", 1.5), ("2", 2.0)] {
    let sway = Sway::start();
    // 1920 pixels is a whole number of logical pixels at every scale.
    sway.msg(&["output", "HEADLESS-1", "mode", "1920x1080", "scale", scale]);
    let mut shell = Shell::new(&sway);
    let id = shell.wait_for_bar("HEADLESS-1");
    let platform = shell.event_loop.platform();
    let info = platform.window_info(id).expect("the bar is held");
    let logical_width = (1920.0 / factor) as u32;
    assert_eq!(info.size, Some((logical_width, 30)), "at {scale}");
    assert_eq!(info.scale, factor, "at {scale}");
    assert!(info.fractional, "Sway offers wp_fractional_scale_v1");
    let height = (30.0 * factor) as u32;
    assert_eq!(info.buffer_size, Some((1920, height)), "at {scale}");
    let snapshot = platform.snapshot(id).expect("the bar draws offscreen");
    assert_matches(
      &format!("bar@{scale}"),
      &sway.screenshot("HEADLESS-1"),
      &snapshot,
    );
  }
}

#[test]
#[ignore = "needs headless Sway"]
fn an_idle_bar_commits_nothing_after_its_first_frame() {
  let sway = Sway::start();
  let mut shell = Shell::new(&sway);
  let id = shell.wait_for_bar("HEADLESS-1");
  let platform = shell.event_loop.platform();
  let commits = platform.window_info(id).map(|info| info.commits);
  let wakeups = platform.stats().wayland_wakeups;
  for _ in 0..20 {
    shell
      .event_loop
      .dispatch(Some(Duration::from_millis(100)))
      .expect("the connection works");
  }
  let platform = shell.event_loop.platform();
  assert_eq!(platform.window_info(id).map(|info| info.commits), commits);
  assert_eq!(
    platform.stats().wayland_wakeups,
    wakeups,
    "the compositor sent nothing in two idle seconds"
  );
}

#[test]
#[ignore = "needs headless Sway"]
fn signal_changes_repaint_only_what_changed_and_match_a_full_draw() {
  for (scale, factor) in [("1", 1.0), ("1.5", 1.5)] {
    let sway = Sway::start();
    sway.msg(&["output", "HEADLESS-1", "mode", "1920x1080", "scale", scale]);
    let mut shell = Shell::new(&sway);
    let id = shell.wait_for_bar("HEADLESS-1");
    // A clock's labels change width, and the spacer before the label
    // with them; the spacer draws nothing, so only the label is
    // repainted. The first change lands in a new buffer, which repaints
    // whole; after that the buffers are reused and only the label is
    // repainted, which the screenshots check.
    for label in ["1:05", "10:00", "9:59", "23:59", "0:00"] {
      let before = shell
        .event_loop
        .platform()
        .window_info(id)
        .expect("the bar is held");
      shell.knobs.label.set(String::from(label));
      run_until(&mut shell.event_loop, "the new label", |platform| {
        platform
          .window_info(id)
          .is_some_and(|info| info.commits > before.commits)
      });
      let info = shell
        .event_loop
        .platform()
        .window_info(id)
        .expect("the bar is held");
      let (width, height) = info.buffer_size.expect("a buffer was committed");
      assert_eq!(height, (30.0 * factor) as u32, "at {scale}");
      let damaged: u64 = info.last_damage.iter().map(|rect| rect.area()).sum();
      assert!(damaged > 0, "{label} at {scale}: the change was reported");
      assert!(
        damaged * 10 < u64::from(width) * u64::from(height),
        "{label} at {scale}: {damaged} pixels reported of {width}x{height}: {:?}",
        info.last_damage
      );
      settle(&mut shell.event_loop);
      let snapshot = shell
        .event_loop
        .platform()
        .snapshot(id)
        .expect("the bar draws offscreen");
      assert_matches(
        &format!("{label}@{scale}"),
        &sway.screenshot("HEADLESS-1"),
        &snapshot,
      );
    }
  }
}

#[test]
#[ignore = "needs headless Sway"]
fn unplugging_an_output_drops_its_windows_and_their_nodes() {
  let sway = Sway::start();
  let mut shell = Shell::new(&sway);
  shell.wait_for_bar("HEADLESS-1");
  shell.runtime.flush();
  let nodes = shell.runtime.node_count();

  sway.msg(&["create_output"]);
  shell.wait_for_bar("HEADLESS-2");
  assert!(
    shell.runtime.node_count() > nodes,
    "the second bar has nodes"
  );

  sway.msg(&["output", "HEADLESS-2", "unplug"]);
  run_until(&mut shell.event_loop, "the second bar to go", |platform| {
    platform.windows().count() == 1 && platform.outputs().all(|output| output.name != "HEADLESS-2")
  });
  shell.runtime.flush();
  assert_eq!(shell.runtime.node_count(), nodes);
  assert_eq!(*shell.removed.borrow(), ["HEADLESS-2"]);
}

/// What the platform knows of `name`, if it is announced.
fn output_named(platform: &Platform, name: &str) -> Option<OutputInfo> {
  platform
    .outputs()
    .find(|output| output.name == name)
    .cloned()
}

#[test]
#[ignore = "needs headless Sway"]
fn outputs_tell_their_place_size_scale_and_turn_and_each_change() {
  let sway = Sway::start();
  sway.msg(&[
    "output",
    "HEADLESS-1",
    "mode",
    "1920x1080",
    "position",
    "0",
    "0",
    "scale",
    "1",
  ]);
  let mut shell = Shell::new(&sway);
  let first = shell.wait_for_bar("HEADLESS-1");
  let one = output_named(shell.event_loop.platform(), "HEADLESS-1").expect("announced");
  assert_eq!(one.description, "Headless output 1", "{one:?}");
  // What wlroots says for an output with no EDID.
  assert_eq!(
    (one.make.as_str(), one.model.as_str()),
    ("Unknown", "Unknown")
  );
  assert_eq!((one.x, one.y, one.width, one.height), (0, 0, 1920, 1080));
  assert_eq!((one.scale, one.fractional_scale), (1, 1.0));
  // A virtual output has no physical size.
  assert_eq!((one.width_mm, one.height_mm), (0, 0));
  assert_eq!(one.transform, crabshell_render::Turn::default());

  // A new scale is told as a change, and it is the scale the bar draws
  // at, past the whole one wl_output gives.
  sway.msg(&["output", "HEADLESS-1", "scale", "1.5"]);
  run_until(&mut shell.event_loop, "HEADLESS-1 at 1.5", |platform| {
    let drawn = platform.window_info(first).map(|info| info.scale);
    let told = output_named(platform, "HEADLESS-1").map(|output| output.fractional_scale);
    drawn == Some(1.5) && told == Some(1.5)
  });
  let one = output_named(shell.event_loop.platform(), "HEADLESS-1").expect("announced");
  assert_eq!((one.scale, one.width, one.height), (2, 1280, 720));
  assert_eq!(
    shell.changed.borrow().last(),
    Some(&one),
    "the change was told"
  );

  // Another, beside it and turned a quarter: its sides swap, and its
  // scale comes from the mode's height.
  sway.msg(&["create_output"]);
  let second = shell.wait_for_bar("HEADLESS-2");
  sway.msg(&[
    "output",
    "HEADLESS-2",
    "mode",
    "1280x720",
    "position",
    "1280",
    "100",
    "scale",
    "1.5",
    "transform",
    "90",
  ]);
  run_until(&mut shell.event_loop, "HEADLESS-2 turned", |platform| {
    let drawn = platform.window_info(second).map(|info| info.scale);
    // Sway turns 90 clockwise, which wl_output calls 270.
    let told = output_named(platform, "HEADLESS-2");
    drawn == Some(1.5) && told.is_some_and(|output| output.transform.quarters == 3)
  });
  let two = output_named(shell.event_loop.platform(), "HEADLESS-2").expect("announced");
  assert_eq!((two.x, two.y, two.width, two.height), (1280, 100, 480, 853));
  assert_eq!(
    two.mode.map(|mode| (mode.width, mode.height)),
    Some((1280, 720))
  );
  assert_eq!((two.scale, two.fractional_scale), (2, 1.5));
  assert!(!two.transform.flipped);
  // Each change told says something new.
  let changed = shell.changed.borrow().clone();
  for (name, told) in [("HEADLESS-1", &one), ("HEADLESS-2", &two)] {
    let of: Vec<&OutputInfo> = changed
      .iter()
      .filter(|output| output.name == name)
      .collect();
    assert_eq!(of.last(), Some(&told), "{name}'s last change");
    assert!(of.windows(2).all(|pair| pair[0] != pair[1]), "{of:#?}");
  }

  sway.msg(&["output", "HEADLESS-2", "unplug"]);
  run_until(&mut shell.event_loop, "HEADLESS-2 to go", |platform| {
    output_named(platform, "HEADLESS-2").is_none()
  });
  assert_eq!(*shell.removed.borrow(), ["HEADLESS-2"]);
}

/// `name`'s work area, once the compositor configured its probe.
fn work_area(platform: &Platform, name: &str) -> Option<(u32, u32)> {
  output_named(platform, name).and_then(|output| output.work_area)
}

/// The work area follows the bar's exclusive zone as it gives it up and
/// takes it back, and outputs plugged in, turned off and on, and
/// unplugged.
#[test]
#[ignore = "needs headless Sway"]
fn the_work_area_follows_exclusive_zones_and_outputs() {
  let sway = Sway::start();
  sway.msg(&["output", "HEADLESS-1", "mode", "1920x1080", "scale", "1"]);
  let mut shell = Shell::new(&sway);
  shell.wait_for_bar("HEADLESS-1");
  let watch = shell.event_loop.platform().watch_work_areas();
  let area = |want: (u32, u32)| {
    move |platform: &mut Platform| work_area(platform, "HEADLESS-1") == Some(want)
  };
  // The bar's zone of 30 is taken off the top.
  run_until(&mut shell.event_loop, "the work area", area((1920, 1050)));
  shell.event_loop.platform().set_alone(false);
  run_until(
    &mut shell.event_loop,
    "the zone given up",
    area((1920, 1080)),
  );
  shell.event_loop.platform().set_alone(true);
  run_until(
    &mut shell.event_loop,
    "the zone taken back",
    area((1920, 1050)),
  );

  sway.msg(&["create_output"]);
  shell.wait_for_bar("HEADLESS-2");
  run_until(
    &mut shell.event_loop,
    "HEADLESS-2's work area",
    |platform| work_area(platform, "HEADLESS-2").is_some(),
  );
  assert_eq!(shell.event_loop.platform().work_area_probes(), 2);
  // Turned off and on, it is announced again under the same name.
  sway.msg(&["output", "HEADLESS-2", "disable"]);
  run_until(&mut shell.event_loop, "HEADLESS-2 off", |platform| {
    output_named(platform, "HEADLESS-2").is_none() && platform.work_area_probes() == 1
  });
  sway.msg(&["output", "HEADLESS-2", "enable"]);
  run_until(
    &mut shell.event_loop,
    "HEADLESS-2's work area again",
    |platform| work_area(platform, "HEADLESS-2").is_some() && platform.work_area_probes() == 2,
  );
  sway.msg(&["output", "HEADLESS-2", "unplug"]);
  run_until(&mut shell.event_loop, "HEADLESS-2 unplugged", |platform| {
    output_named(platform, "HEADLESS-2").is_none() && platform.work_area_probes() == 1
  });
  assert_eq!(
    work_area(shell.event_loop.platform(), "HEADLESS-1"),
    Some((1920, 1050))
  );

  shell.event_loop.platform().unwatch_work_areas(watch);
  settle(&mut shell.event_loop);
  let platform = shell.event_loop.platform();
  assert_eq!(platform.work_area_probes(), 0);
  assert_eq!(work_area(platform, "HEADLESS-1"), None);
}

/// A probe is configured when the work area changes, and not otherwise:
/// a bar watching it at rest hears nothing.
#[test]
#[ignore = "needs headless Sway"]
fn a_work_area_watch_at_rest_wakes_nothing() {
  let sway = Sway::start();
  let mut shell = Shell::new(&sway);
  let id = shell.wait_for_bar("HEADLESS-1");
  let _watch = shell.event_loop.platform().watch_work_areas();
  run_until(&mut shell.event_loop, "the work area", |platform| {
    work_area(platform, "HEADLESS-1").is_some()
  });
  settle(&mut shell.event_loop);
  let platform = shell.event_loop.platform();
  let commits = platform.window_info(id).map(|info| info.commits);
  let wakeups = platform.stats().wayland_wakeups;
  for _ in 0..20 {
    shell
      .event_loop
      .dispatch(Some(Duration::from_millis(100)))
      .expect("the connection works");
  }
  let platform = shell.event_loop.platform();
  assert_eq!(platform.window_info(id).map(|info| info.commits), commits);
  assert_eq!(
    platform.stats().wayland_wakeups,
    wakeups,
    "the compositor sent nothing in two idle seconds"
  );
}

/// The button's rectangle in the bar, in logical pixels.
pub(super) fn button_rect(platform: &Platform, id: WindowId) -> Rect {
  let (_, window) = platform
    .windows()
    .find(|(held, _)| *held == id)
    .expect("the bar is held");
  let view = window.view();
  let row = view.root().children().next().expect("the bar has a row");
  let button = row.children().next().expect("the row starts with a button");
  button.rect()
}

/// Starts Sway at scale 1 with a virtual pointer, waits for the bar and
/// for the platform to get the seat's pointer, and returns the center of
/// the bar's button.
fn clickable(sway: &Sway) -> (Shell, VirtualPointer, (u32, u32)) {
  sway.msg(&["output", "HEADLESS-1", "mode", "1920x1080", "scale", "1"]);
  let mut shell = Shell::new(sway);
  let mut pointer = VirtualPointer::new(sway);
  let id = shell.wait_for_bar("HEADLESS-1");
  let rect = button_rect(shell.event_loop.platform(), id);
  let center = (
    (rect.x + rect.width / 2.0) as u32,
    (rect.y + rect.height / 2.0) as u32,
  );
  // Moving the pointer makes the seat send it to the bar.
  pointer.move_to(center.0, center.1, (1920, 1080));
  (shell, pointer, center)
}

#[test]
#[ignore = "needs headless Sway"]
fn a_click_from_swaymsg_reaches_the_button() {
  let sway = Sway::start();
  let (mut shell, _pointer, (x, y)) = clickable(&sway);
  let (x, y) = (x.to_string(), y.to_string());
  sway.msg(&["seat", "-", "cursor", "set", &x, &y]);
  sway.msg(&["seat", "-", "cursor", "press", "button1"]);
  sway.msg(&["seat", "-", "cursor", "release", "button1"]);
  let clicks = shell.knobs.clicks;
  run_until(&mut shell.event_loop, "a click from swaymsg", |_| {
    clicks.get_untracked() == 1
  });
}

#[test]
#[ignore = "needs headless Sway"]
fn a_click_from_a_virtual_pointer_reaches_the_button() {
  let sway = Sway::start();
  let (mut shell, mut pointer, _) = clickable(&sway);
  pointer.click();
  let clicks = shell.knobs.clicks;
  run_until(
    &mut shell.event_loop,
    "a click from the virtual pointer",
    |_| clicks.get_untracked() == 1,
  );
}

/// `rect.y` of the workspace on `output`: where the space other windows
/// get starts, below the top bars' exclusive zones and their margins.
fn workspace_top(sway: &Sway, output: &str) -> u32 {
  let json: String = sway
    .msg(&["-t", "get_workspaces"])
    .split_whitespace()
    .collect();
  // Sway writes each workspace's rect before its output.
  let before = json
    .find(&format!("\"output\":\"{output}\""))
    .map(|at| &json[..at])
    .unwrap_or_else(|| panic!("no workspace on {output}: {json}"));
  let rect = &before[before.rfind("\"rect\":").expect("a workspace has a rect")..];
  rect
    .split("\"y\":")
    .nth(1)
    .and_then(|rest| rest.split([',', '}']).next())
    .and_then(|y| y.trim().parse().ok())
    .unwrap_or_else(|| panic!("no rect.y in {rect}"))
}

#[test]
#[ignore = "needs headless Sway"]
fn margins_move_the_bar_and_count_in_its_zone() {
  let sway = Sway::start();
  sway.msg(&["output", "HEADLESS-1", "mode", "1920x1080", "scale", "1"]);
  let setup = Setup {
    margins: Margins::new(8, 8, 0, 8),
    keyboard: KeyboardFocus::OnDemand,
    ..PLAIN
  };
  let mut shell = Shell::build(&sway, setup);
  shell.wait_for_bar("HEADLESS-1");
  // The zone of 30 plus the top margin.
  assert_eq!(workspace_top(&sway, "HEADLESS-1"), 38);
  let shot = sway.screenshot("HEADLESS-1");
  let pixel = |x: u32, y: u32| {
    let at = ((y * shot.width + x) * 4) as usize;
    [shot.rgba[at], shot.rgba[at + 1], shot.rgba[at + 2]]
  };
  let bar = [0x1e, 0x1e, 0x2e];
  assert_eq!(pixel(960, 8), bar);
  assert_eq!(pixel(1911, 37), bar);
  assert_ne!(pixel(960, 7), bar, "the top margin");
  assert_ne!(pixel(7, 20), bar, "the left margin");
  assert_ne!(pixel(1912, 20), bar, "the right margin");
  assert_ne!(pixel(960, 38), bar, "below the bar");
}

/// A shell a reload starts beside the old one lays its bar over the old
/// bar, taking no space, so no other window moves, and takes its zone
/// once it runs alone.
#[test]
#[ignore = "needs headless Sway"]
fn a_shell_not_alone_takes_no_space_until_it_is() {
  let sway = Sway::start();
  sway.msg(&["output", "HEADLESS-1", "mode", "1920x1080", "scale", "1"]);
  let mut old = Shell::new(&sway);
  old.wait_for_bar("HEADLESS-1");
  assert_eq!(workspace_top(&sway, "HEADLESS-1"), 30);
  let mut new = sway.connect();
  new.platform().set_alone(false);
  let cx = Cx::new(Runtime::current().new_owner());
  let bar = PanelWindow::new(&Output::new("HEADLESS-1"))
    .anchors(Edge::Top | Edge::Left | Edge::Right)
    .height(30)
    .exclusive_zone(30)
    .style(Style::new().background(MAGENTA))
    .child(Text::new("new"));
  let id = new.platform().add_window(Window::new(&cx, bar));
  run_until(&mut new, "the new bar", |platform| {
    platform
      .window_info(id)
      .is_some_and(|info| info.commits > 0)
  });
  settle(&mut new);
  assert_eq!(workspace_top(&sway, "HEADLESS-1"), 30, "no window moves");
  let shot = sway.screenshot("HEADLESS-1");
  let at = ((5 * shot.width + 960) * 4) as usize;
  assert_eq!(
    shot.rgba[at..at + 3],
    [0xff, 0x00, 0xff],
    "over the old bar"
  );
  new.platform().set_alone(true);
  settle(&mut new);
  assert_eq!(workspace_top(&sway, "HEADLESS-1"), 60, "its own zone");
}

#[test]
#[ignore = "needs headless Sway"]
fn a_mask_lets_clicks_through_until_it_changes() {
  let sway = Sway::start();
  let (mut shell, mut pointer, (x, y)) = clickable(&sway);
  let clicks = shell.knobs.clicks;
  shell.knobs.masked.set(true);
  settle(&mut shell.event_loop);
  // The pointer has to move for the seat to look again at what is under
  // it.
  pointer.move_to(900, 500, (1920, 1080));
  pointer.move_to(x, y, (1920, 1080));
  pointer.click();
  settle(&mut shell.event_loop);
  assert_eq!(clicks.get_untracked(), 0, "a click outside the mask");

  shell.knobs.masked.set(false);
  settle(&mut shell.event_loop);
  pointer.move_to(900, 500, (1920, 1080));
  pointer.move_to(x, y, (1920, 1080));
  pointer.click();
  run_until(&mut shell.event_loop, "a click once unmasked", |_| {
    clicks.get_untracked() == 1
  });
}

/// How many frames window `id` committed.
fn commits(shell: &mut Shell, id: WindowId) -> u64 {
  let info = shell.event_loop.platform().window_info(id);
  info.expect("the window is held").commits
}

/// Runs `change`, which changes only a hint of window `id`, and checks it
/// took exactly `frames` frames to commit.
fn hint_frames(shell: &mut Shell, id: WindowId, frames: u64, change: impl FnOnce()) {
  let before = commits(shell, id);
  change();
  if frames > 0 {
    run_until(&mut shell.event_loop, "a frame with the hint", |platform| {
      platform
        .window_info(id)
        .is_some_and(|info| info.commits > before)
    });
  }
  settle(&mut shell.event_loop);
  assert_eq!(commits(shell, id), before + frames);
}

#[test]
#[ignore = "needs headless Sway"]
fn a_hint_change_rides_the_next_frame_and_an_opacity_sway_lacks_sends_nothing() {
  let sway = Sway::start();
  let mut shell = Shell::new(&sway);
  let bar = shell.wait_for_bar("HEADLESS-1");
  let knobs = shell.knobs;
  // Not a layer-shell reconfigure, which has the compositor arrange the
  // output again, and Sway answer with a configure.
  hint_frames(&mut shell, bar, 1, || knobs.masked.set(true));
  // Sway lacks hyprland-surface-v1, so there is nothing to commit.
  hint_frames(&mut shell, bar, 0, || knobs.opacity.set(0.5));

  // A floating window's hints don't commit its toplevel either.
  let cx = Cx::new(shell.runtime.new_owner());
  let (masked, faded) = (cx.signal(false), cx.signal(1.0_f32));
  let floating = FloatingWindow::new()
    .title("crabshell-hinted")
    .mask(move || masked.get().then(|| Region::rect(0, 0, 10, 10)))
    .compositor_opacity(move || faded.get())
    .child(Text::new("hinted"));
  let platform = shell.event_loop.platform();
  let id = platform.add_window(Window::floating(&cx, floating));
  run_until(&mut shell.event_loop, "the floating window", |platform| {
    platform
      .window_info(id)
      .is_some_and(|info| info.commits > 0)
  });
  settle(&mut shell.event_loop);
  hint_frames(&mut shell, id, 1, || masked.set(true));
  hint_frames(&mut shell, id, 0, || faded.set(0.5));
}

#[test]
#[ignore = "needs headless Sway"]
fn a_blur_the_compositor_cant_give_is_logged_once_and_the_bar_still_draws() {
  // Sway lacks ext-background-effect-v1.
  let (logs, _logging) = capture_logs();
  let sway = Sway::start();
  let mut shell = Shell::build(&sway, PLAIN);
  let id = shell.wait_for_bar("HEADLESS-1");
  shell.knobs.blurred.set(true);
  settle(&mut shell.event_loop);
  assert!(logs.text().contains("can't blur behind windows"));
  // Again after a resize and after asking again.
  sway.msg(&["output", "HEADLESS-1", "mode", "1280x720"]);
  settle(&mut shell.event_loop);
  shell.knobs.blurred.set(false);
  settle(&mut shell.event_loop);
  shell.knobs.blurred.set(true);
  let before = shell
    .event_loop
    .platform()
    .window_info(id)
    .expect("the bar is held")
    .commits;
  shell.knobs.label.set(String::from("still drawing"));
  run_until(
    &mut shell.event_loop,
    "a frame with the new label",
    |platform| {
      platform
        .window_info(id)
        .is_some_and(|info| info.commits > before)
    },
  );
  let text = logs.text();
  assert_eq!(
    text.matches("can't blur behind windows").count(),
    1,
    "{text}"
  );
}

#[test]
#[ignore = "needs headless Sway"]
fn global_shortcuts_without_hyprland_are_logged_once_and_the_bar_still_draws() {
  // Sway lacks hyprland-global-shortcuts-v1.
  let (logs, _logging) = capture_logs();
  let sway = Sway::start();
  let mut shell = Shell::new(&sway);
  let id = shell.wait_for_bar("HEADLESS-1");
  let platform = shell.event_loop.platform();
  for name in ["launcher", "lock"] {
    let watch = platform.watch_shortcut("crabshell", name, "a test shortcut", |_| {
      panic!("pressed without Hyprland")
    });
    assert_eq!(watch, None);
  }
  assert_eq!(platform.shortcut_watches(), 0);
  let before = platform.window_info(id).expect("the bar is held").commits;
  shell.knobs.label.set(String::from("still drawing"));
  run_until(
    &mut shell.event_loop,
    "a frame with the new label",
    |platform| {
      platform
        .window_info(id)
        .is_some_and(|info| info.commits > before)
    },
  );
  let text = logs.text();
  assert_eq!(
    text.matches("lacks hyprland-global-shortcuts-v1").count(),
    1,
    "{text}"
  );
}

#[test]
#[ignore = "needs headless Sway"]
fn a_focus_grab_without_hyprland_is_logged_once_and_left_alone() {
  // Sway lacks hyprland-focus-grab-v1.
  let (logs, _logging) = capture_logs();
  let sway = Sway::start();
  let mut shell = Shell::new(&sway);
  sway.msg(&["create_output"]);
  let first = shell.wait_for_bar("HEADLESS-1");
  shell.wait_for_bar("HEADLESS-2");
  let grab = shell.knobs.grab;
  grab.set(true);
  settle(&mut shell.event_loop);
  // Asking wakes nothing: one dispatch sleeps the whole time.
  let started = Instant::now();
  shell
    .event_loop
    .dispatch(Some(Duration::from_secs(2)))
    .expect("the connection works");
  let slept = started.elapsed();
  assert!(slept >= Duration::from_millis(1900), "woke after {slept:?}");

  // One of the bars goes with its output, and the other still draws.
  sway.msg(&["output", "HEADLESS-2", "unplug"]);
  let platform = shell.event_loop.platform();
  let before = platform.window_info(first).expect("held").commits;
  shell.knobs.label.set(String::from("still drawing"));
  run_until(&mut shell.event_loop, "a frame and one bar", |platform| {
    platform.windows().count() == 1
      && platform
        .window_info(first)
        .is_some_and(|info| info.commits > before)
  });
  assert!(grab.get_untracked(), "nothing cleared it");
  let text = logs.text();
  assert_eq!(
    text.matches("lacks hyprland-focus-grab-v1").count(),
    1,
    "{text}"
  );
}

#[test]
#[ignore = "needs headless Sway"]
fn a_compositor_opacity_and_visible_mask_without_hyprland_log_once_and_change_nothing() {
  // Sway lacks hyprland-surface-v1.
  let (logs, _logging) = capture_logs();
  let sway = Sway::start();
  let mut menus = Menus::start(&sway, "1.5");
  menus.shell.runtime.flush();
  let nodes = menus.shell.runtime.node_count();
  let knobs = menus.shell.knobs;
  knobs.opacity.set(0.5);
  knobs.visible.set(Some(Region::rect(0, 0, 100, 30)));
  let cx = Cx::new(menus.shell.runtime.new_owner());
  let floating = FloatingWindow::new()
    .title("crabshell-faded")
    .compositor_opacity(0.25)
    .visible_mask(Some(Region::rect(0, 0, 50, 50)))
    .child(Text::new("faded"));
  let platform = menus.shell.event_loop.platform();
  let id = platform.add_window(Window::floating(&cx, floating));
  run_until(
    &mut menus.shell.event_loop,
    "the floating window",
    |platform| {
      platform
        .window_info(id)
        .is_some_and(|info| info.commits > 0)
    },
  );
  settle(&mut menus.shell.event_loop);
  assert!(logs.text().contains("lacks hyprland-surface-v1"));
  // Sway shows the bar as drawn.
  let platform = menus.shell.event_loop.platform();
  let snapshot = platform.snapshot(menus.bar).expect("the bar draws");
  assert_matches("faded-bar@1.5", &sway.screenshot("HEADLESS-1"), &snapshot);
  let menu = menus.open_from_bar();

  // Changes, a new scale and the defaults again log nothing more, and
  // every window still draws.
  knobs.opacity.set(0.75);
  sway.msg(&["output", "HEADLESS-1", "scale", "2"]);
  settle(&mut menus.shell.event_loop);
  knobs.opacity.set(1.0);
  knobs.visible.set(None);
  let before = menus.info(menus.bar).commits;
  knobs.label.set(String::from("still drawing"));
  run_until(
    &mut menus.shell.event_loop,
    "a frame with the new label",
    |platform| {
      platform
        .window_info(menus.bar)
        .is_some_and(|info| info.commits > before)
    },
  );
  let text = logs.text();
  assert_eq!(
    text.matches("lacks hyprland-surface-v1").count(),
    1,
    "{text}"
  );

  // The menu and the floating window go, and so does all they made.
  sway.msg(&["output", "HEADLESS-1", "scale", "1.5"]);
  settle(&mut menus.shell.event_loop);
  menus.click_entry(menu, 1);
  menus.wait_for("the menu to close", <[_]>::is_empty);
  menus.shell.event_loop.platform().remove_window(id);
  cx.owner().dispose();
  settle(&mut menus.shell.event_loop);
  menus.shell.runtime.flush();
  assert_eq!(menus.shell.runtime.node_count(), nodes);
}
