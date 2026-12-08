use super::*;

/// A shell whose bar's button opens a [`menu`], and a virtual pointer to
/// click with.
pub(super) struct Menus {
  pub(super) shell: Shell,
  pub(super) pointer: VirtualPointer,
  pub(super) bar: WindowId,
  /// Where the bar's output is in the layout, in logical pixels.
  pub(super) offset: (f32, f32),
  /// The layout's size in logical pixels.
  pub(super) layout: (u32, u32),
}

impl Menus {
  /// HEADLESS-1, 1920 by 1080 pixels at `scale`, with a bar across the
  /// top.
  pub(super) fn start(sway: &Sway, scale: &str) -> Menus {
    let setup = Setup {
      popups: true,
      ..PLAIN
    };
    Menus::start_with(sway, scale, setup)
  }

  fn start_with(sway: &Sway, scale: &str, setup: Setup) -> Menus {
    sway.msg(&["output", "HEADLESS-1", "mode", "1920x1080", "scale", scale]);
    let factor: f32 = scale.parse().expect("a scale");
    let mut shell = Shell::build(sway, setup);
    let pointer = VirtualPointer::new(sway);
    let bar = shell.wait_for_bar("HEADLESS-1");
    let layout = ((1920.0 / factor) as u32, (1080.0 / factor) as u32);
    let offset = match setup.edge {
      Edge::Bottom => (0.0, layout.1 as f32 - 30.0),
      Edge::Right => (layout.0 as f32 - 100.0, 0.0),
      Edge::Top | Edge::Left => (0.0, 0.0),
    };
    Menus {
      shell,
      pointer,
      bar,
      offset,
      layout,
    }
  }

  /// On a labwc from [`Sway::start_labwc`], at its output's own size and
  /// scale 1.
  fn start_on_labwc(labwc: &Sway) -> Menus {
    let setup = Setup {
      popups: true,
      ..PLAIN
    };
    let mut shell = Shell::build(labwc, setup);
    let pointer = VirtualPointer::new(labwc);
    let bar = shell.wait_for_bar("HEADLESS-1");
    let output = shell
      .event_loop
      .platform()
      .outputs()
      .find(|output| output.name == "HEADLESS-1")
      .cloned()
      .expect("labwc announced HEADLESS-1");
    let mode = output.mode.expect("a headless output has a mode");
    assert_eq!(output.scale, 1, "{output:?}");
    Menus {
      shell,
      pointer,
      bar,
      offset: (0.0, 0.0),
      layout: (mode.width, mode.height),
    }
  }

  /// Clicks at `(x, y)` in logical pixels from the bar's top left.
  fn click(&mut self, (x, y): (f32, f32)) {
    let (x, y) = (self.offset.0 + x, self.offset.1 + y);
    self.pointer.move_to(x as u32, y as u32, self.layout);
    self.pointer.click();
  }

  /// Clicks the bar's button and waits for its new menu.
  pub(super) fn open_from_bar(&mut self) -> WindowId {
    let platform = self.shell.event_loop.platform();
    let before = popups(platform).first().copied();
    let button = button_rect(platform, self.bar);
    self.click(center(button, (0.0, 0.0)));
    self.wait_for("the bar's menu", |open| {
      open.len() == 1 && Some(open[0]) != before
    })[0]
  }

  /// Clicks entry `index` of `popup`.
  pub(super) fn click_entry(&mut self, popup: WindowId, index: usize) {
    let platform = self.shell.event_loop.platform();
    let at = center(entry_rect(platform, popup, index), origin(platform, popup));
    self.click(at);
  }

  /// Waits until the open popups pass `done` and the last has drawn, then
  /// until drawing stops. Returns them.
  pub(super) fn wait_for(
    &mut self,
    what: &str,
    done: impl Fn(&[WindowId]) -> bool,
  ) -> Vec<WindowId> {
    run_until(&mut self.shell.event_loop, what, |platform| {
      let open = popups(platform);
      done(&open)
        && open.last().is_none_or(|id| {
          platform
            .window_info(*id)
            .is_some_and(|info| info.commits > 0)
        })
    });
    settle(&mut self.shell.event_loop);
    popups(self.shell.event_loop.platform())
  }

  pub(super) fn info(&mut self, popup: WindowId) -> crabshell_wayland::WindowInfo {
    self
      .shell
      .event_loop
      .platform()
      .window_info(popup)
      .expect("the popup is held")
  }
}

#[test]
#[ignore = "needs headless Sway"]
fn a_click_opens_a_menu_below_the_button_at_each_scale() {
  for scale in ["1", "1.25", "1.5", "1.75", "2"] {
    let sway = Sway::start();
    let mut menus = Menus::start(&sway, scale);
    let popup = menus.open_from_bar();
    let info = menus.info(popup);
    let platform = menus.shell.event_loop.platform();
    let button = button_rect(platform, menus.bar);
    let below = (
      button.x.floor() as i32,
      (button.y + button.height).ceil() as i32,
    );
    assert_eq!(info.position, Some(below), "at {scale}");
    // Laid out after its bindings ran, at its opener's scale.
    assert_eq!(info.commits, 1, "the first frame was the last at {scale}");
    let (_, window) = platform
      .windows()
      .find(|(id, _)| *id == popup)
      .expect("held");
    let size = window.size();
    assert_eq!(
      info.size,
      Some((size.width as u32, size.height as u32)),
      "at {scale}"
    );
    let factor: f64 = scale.parse().expect("a scale");
    let pixels = |side: f32| (f64::from(side) * factor).round() as u32;
    assert_eq!(
      info.buffer_size,
      Some((pixels(size.width), pixels(size.height))),
      "at {scale}"
    );
    // At fractional scales the compositor rounds the place to pixels.
    if scale == "1" || scale == "2" {
      let snapshot = platform.snapshot(popup).expect("the menu draws offscreen");
      let at = (
        (f64::from(below.0) * factor) as u32,
        (f64::from(below.1) * factor) as u32,
      );
      assert_matches_at(
        &format!("menu@{scale}"),
        &sway.screenshot("HEADLESS-1"),
        &snapshot,
        at,
      );
    }
  }
}

#[test]
#[ignore = "needs headless Sway"]
fn a_menu_an_effect_opens_is_shown_in_the_same_iteration() {
  let sway = Sway::start();
  let mut menus = Menus::start(&sway, "1");
  menus.shell.knobs.from_effect.set(true);
  let first = menus.open_from_bar();
  assert_eq!(
    menus.info(first).commits,
    1,
    "laid out after its bindings ran"
  );

  // Nothing else wakes the loop, so the iteration whose flush opens the
  // menu must also show it.
  menus.shell.knobs.reopen.update(|count| *count += 1);
  menus
    .shell
    .event_loop
    .dispatch(Some(Duration::ZERO))
    .expect("the connection works");
  let platform = menus.shell.event_loop.platform();
  let open = popups(platform);
  assert_eq!(open.len(), 1);
  assert_ne!(open[0], first, "the new menu replaced the first");
  assert!(
    platform
      .window_info(open[0])
      .is_some_and(|info| info.size.is_some()),
    "its surface was created"
  );
}

#[test]
#[ignore = "needs headless Sway"]
fn clicking_outside_a_menu_dismisses_it_and_frees_its_nodes() {
  let sway = Sway::start();
  let mut menus = Menus::start(&sway, "1");
  menus.shell.runtime.flush();
  let nodes = menus.shell.runtime.node_count();
  let menu = menus.open_from_bar();
  menus.click_entry(menu, 0);
  menus.wait_for("a submenu", |open| open.len() == 2);
  assert!(menus.shell.runtime.node_count() > nodes);
  // The compositor dismisses the whole chain.
  menus.click((900.0, 600.0));
  menus.wait_for("the compositor to dismiss the menu", <[_]>::is_empty);
  menus.shell.runtime.flush();
  assert_eq!(menus.shell.runtime.node_count(), nodes);
}

#[test]
#[ignore = "needs headless Sway"]
fn a_menu_hangs_from_its_anchor_and_runs_on_close_once_dismissed() {
  let sway = Sway::start();
  let mut menus = Menus::start(&sway, "1");
  // Under the bar's whole height, 300 pixels in, and not under the button.
  let anchor = Rect::new(300.0, 0.0, 40.0, 30.0);
  menus.shell.knobs.anchor.set(Some(anchor));
  let menu = menus.open_from_bar();
  assert_eq!(menus.info(menu).position, Some((300, 30)));
  assert_eq!(menus.shell.knobs.closed.get_untracked(), 0);
  menus.click((900.0, 600.0));
  menus.wait_for("the compositor to dismiss the menu", <[_]>::is_empty);
  assert_eq!(menus.shell.knobs.closed.get_untracked(), 1);
}

#[test]
#[ignore = "needs headless Sway"]
fn submenus_open_beside_their_entry_and_only_one_chain_stays_open() {
  let (logs, _logging) = capture_logs();
  let sway = Sway::start();
  let mut menus = Menus::start(&sway, "1");
  menus.shell.runtime.flush();
  let nodes = menus.shell.runtime.node_count();
  let first = menus.open_from_bar();
  menus.click_entry(first, 0);
  let chain = menus.wait_for("a submenu", |open| open.len() == 2);
  let entry = entry_rect(menus.shell.event_loop.platform(), first, 0);
  let beside = (
    (entry.x + entry.width).ceil() as i32,
    entry.y.floor() as i32,
  );
  assert_eq!(menus.info(chain[1]).position, Some(beside));

  // The entry again: the open submenu goes before a new one opens, or
  // the compositor would end the connection.
  menus.click_entry(first, 0);
  let again = menus.wait_for("a new submenu", |open| {
    open.len() == 2 && open[1] != chain[1]
  });
  assert_eq!(again[0], first);

  // The bar's button again: the whole chain goes, topmost first.
  let menu = menus.open_from_bar();
  menus.click_entry(menu, 0);
  let chain = menus.wait_for("a submenu", |open| open.len() == 2);
  // `close` in the submenu closes it and the menu that opened it.
  menus.click_entry(chain[1], 1);
  menus.wait_for("every menu to close", <[_]>::is_empty);
  menus.shell.runtime.flush();
  assert_eq!(menus.shell.runtime.node_count(), nodes);
  // A popup has no layer-shell settings to refuse.
  assert!(!logs.text().contains("isn't shown"), "{}", logs.text());
}

#[test]
#[ignore = "needs headless Sway"]
fn menus_open_toward_the_output_from_bars_on_the_other_edges() {
  for edge in [Edge::Bottom, Edge::Left, Edge::Right] {
    let sway = Sway::start();
    let setup = Setup {
      popups: true,
      edge,
      ..PLAIN
    };
    let mut menus = Menus::start_with(&sway, "1", setup);
    // Too wide to fit beside the button in a bar on the right.
    menus
      .shell
      .knobs
      .entry
      .set(String::from("a much longer first entry"));
    let popup = menus.open_from_bar();
    let platform = menus.shell.event_loop.platform();
    let button = button_rect(platform, menus.bar);
    let (_, window) = platform
      .windows()
      .find(|(id, _)| *id == popup)
      .expect("held");
    let size = window.size();
    let (width, height) = (size.width as i32, size.height as i32);
    let (left, top) = (button.x.floor() as i32, button.y.floor() as i32);
    let right = (button.x + button.width).ceil() as i32;
    let expected = match edge {
      // Below would leave the output, so it flips above the button.
      Edge::Bottom => (left, top - height),
      Edge::Left => (right, top),
      // Beside would leave the output, so it flips to the left.
      Edge::Right => (left - width, top),
      Edge::Top => unreachable!("tested above"),
    };
    assert_eq!(menus.info(popup).position, Some(expected), "{edge:?}");
  }
}

#[test]
#[ignore = "needs headless Sway"]
fn a_menu_opened_before_the_bar_draws_waits_for_it_and_grabs_nothing() {
  let sway = Sway::start();
  let setup = Setup {
    popups: true,
    at_start: true,
    ..PLAIN
  };
  let mut menus = Menus::start_with(&sway, "1", setup);
  let open = menus.wait_for("the menu opened at start", |open| open.len() == 1);
  assert_eq!(menus.info(open[0]).commits, 1);
  // Below the bar's row, which opened it, as laid out: not at the corner
  // where the row was before its first layout.
  assert_eq!(menus.info(open[0]).position, Some((0, 30)));
  // No button was pressed, so it took no grab, and a submenu may take
  // none either: a grab under it would end the connection.
  menus.click_entry(open[0], 0);
  let chain = menus.wait_for("a submenu", |open| open.len() == 2);
  // With no grab, a click outside dismisses nothing.
  menus.click((900.0, 600.0));
  settle(&mut menus.shell.event_loop);
  assert_eq!(popups(menus.shell.event_loop.platform()), chain);
}

#[test]
#[ignore = "needs headless Sway"]
fn a_menu_opened_after_the_seat_loses_its_pointer_grabs_nothing() {
  let sway = Sway::start();
  let mut menus = Menus::start(&sway, "1");
  menus.shell.knobs.from_effect.set(true);
  let first = menus.open_from_bar();
  // The only pointer goes, and the last button's serial with it.
  menus.pointer.unplug();
  settle(&mut menus.shell.event_loop);
  menus.shell.knobs.reopen.update(|count| *count += 1);
  let open = menus.wait_for("the reopened menu", |open| {
    open.len() == 1 && open[0] != first
  });
  menus.pointer = VirtualPointer::new(&sway);
  menus.click((900.0, 600.0));
  settle(&mut menus.shell.event_loop);
  assert_eq!(
    popups(menus.shell.event_loop.platform()),
    open,
    "with no grab, a click outside dismisses nothing"
  );
}

#[test]
#[ignore = "needs headless Sway"]
fn unplugging_an_output_with_open_menus_drops_them_first() {
  let sway = Sway::start();
  let mut menus = Menus::start(&sway, "1");
  menus.shell.runtime.flush();
  let nodes = menus.shell.runtime.node_count();
  sway.msg(&["create_output"]);
  // Placing one output moves the others Sway placed itself, so both.
  sway.msg(&["output", "HEADLESS-1", "position", "0", "0"]);
  sway.msg(&[
    "output",
    "HEADLESS-2",
    "mode",
    "1920x1080",
    "position",
    "1920",
    "0",
  ]);
  menus.bar = menus.shell.wait_for_bar("HEADLESS-2");
  menus.offset = (1920.0, 0.0);
  menus.layout = (3840, 1080);
  let menu = menus.open_from_bar();
  menus.click_entry(menu, 0);
  menus.wait_for("a submenu", |open| open.len() == 2);

  sway.msg(&["output", "HEADLESS-2", "unplug"]);
  run_until(
    &mut menus.shell.event_loop,
    "HEADLESS-2's windows to go",
    |platform| {
      platform.windows().count() == 1
        && platform.outputs().all(|output| output.name != "HEADLESS-2")
    },
  );
  menus.shell.runtime.flush();
  assert_eq!(menus.shell.runtime.node_count(), nodes);
}

#[test]
#[ignore = "needs headless Sway"]
fn a_menu_that_grows_is_resized_where_it_was() {
  let sway = Sway::start();
  let mut menus = Menus::start(&sway, "1");
  let popup = menus.open_from_bar();
  let before = menus.info(popup);
  menus
    .shell
    .knobs
    .entry
    .set(String::from("a much longer first entry"));
  let width = |info: &crabshell_wayland::WindowInfo| info.buffer_size.map(|(width, _)| width);
  run_until(&mut menus.shell.event_loop, "a wider menu", |platform| {
    platform
      .window_info(popup)
      .is_some_and(|info| width(&info) > width(&before))
  });
  settle(&mut menus.shell.event_loop);
  let after = menus.info(popup);
  assert_eq!(after.position, before.position);
  let (x, y) = after.position.expect("placed");
  let snapshot = menus
    .shell
    .event_loop
    .platform()
    .snapshot(popup)
    .expect("the menu draws offscreen");
  assert_matches_at(
    "grown menu",
    &sway.screenshot("HEADLESS-1"),
    &snapshot,
    (x as u32, y as u32),
  );

  // Wider than the output: the compositor slides it back on.
  menus.shell.knobs.entry.set("wide ".repeat(400));
  run_until(
    &mut menus.shell.event_loop,
    "the menu to slide",
    |platform| {
      platform
        .window_info(popup)
        .and_then(|info| info.position)
        .is_some_and(|(x, _)| x == 0)
    },
  );
}

#[test]
#[ignore = "needs headless Sway"]
fn a_menu_that_grows_before_its_first_frame_is_placed_again() {
  let sway = Sway::start();
  let mut menus = Menus::start(&sway, "1");
  let button = button_rect(menus.shell.event_loop.platform(), menus.bar);
  menus.click(center(button, (0.0, 0.0)));
  // Created and placed at its first size, not yet configured.
  run_until(&mut menus.shell.event_loop, "the menu", |platform| {
    popups(platform).len() == 1
  });
  let popup = popups(menus.shell.event_loop.platform())[0];
  assert!(!menus.info(popup).configured);
  // Wider than the output by its first frame: once mapped, the
  // compositor must hear the new size and slide it back on.
  menus.shell.knobs.entry.set("wide ".repeat(400));
  run_until(
    &mut menus.shell.event_loop,
    "the menu to slide",
    |platform| {
      platform
        .window_info(popup)
        .and_then(|info| info.position)
        .is_some_and(|(x, _)| x == 0)
    },
  );
}

/// The menu the bar's button opens, wider than the output, as `adjust`
/// lets it fit, and the size its content wants.
fn wide_menu(menus: &mut Menus, adjust: Adjust) -> (WindowId, (u32, u32)) {
  menus.shell.knobs.adjust.set(adjust);
  // About 3300 logical pixels: wider than the output at scale 1, and
  // inside the largest buffer at scale 2.
  menus.shell.knobs.entry.set("wide ".repeat(100));
  let popup = menus.open_from_bar();
  let (_, window) = menus
    .shell
    .event_loop
    .platform()
    .windows()
    .find(|(id, _)| *id == popup)
    .expect("held");
  let wanted = window.wanted_size();
  (popup, (wanted.width as u32, wanted.height as u32))
}

#[test]
#[ignore = "needs headless Sway"]
fn a_menu_too_wide_for_the_output_is_drawn_at_the_width_sway_resizes_it_to() {
  for scale in ["1", "1.25", "1.5", "1.75", "2"] {
    let sway = Sway::start();
    let mut menus = Menus::start(&sway, scale);
    let (popup, wanted) = wide_menu(&mut menus, Adjust::RESIZE);
    let info = menus.info(popup);
    let (x, y) = info.position.expect("placed");
    // Not slid: cut at the output's right edge, at its first frame.
    let width = menus.layout.0 - x as u32;
    assert!(wanted.0 > width, "{wanted:?} at {scale}");
    assert_eq!(info.size, Some((width, wanted.1)), "at {scale}");
    assert_eq!(info.commits, 1, "at {scale}");
    let factor: f64 = scale.parse().expect("a scale");
    let pixels = |side: u32| (f64::from(side) * factor).round() as u32;
    assert_eq!(
      info.buffer_size,
      Some((pixels(width), pixels(wanted.1))),
      "at {scale}"
    );
    // At fractional scales the compositor rounds the place to pixels.
    if scale == "1" || scale == "2" {
      let snapshot = menus
        .shell
        .event_loop
        .platform()
        .snapshot(popup)
        .expect("the menu draws offscreen");
      assert_matches_at(
        &format!("resized menu@{scale}"),
        &sway.screenshot("HEADLESS-1"),
        &snapshot,
        (pixels(x as u32), pixels(y as u32)),
      );
    }
  }

  // Without resizing it slides to the output's left edge and keeps its
  // size, most of it off the output.
  let sway = Sway::start();
  let mut menus = Menus::start(&sway, "1");
  let (popup, wanted) = wide_menu(&mut menus, Adjust::FLIP | Adjust::SLIDE);
  let info = menus.info(popup);
  assert_eq!(info.position.map(|(x, _)| x), Some(0));
  assert_eq!(info.size, Some(wanted));
  assert_eq!(info.buffer_size, Some(wanted));
}

#[test]
#[ignore = "needs headless Sway"]
fn a_menus_mask_lets_clicks_through_to_the_shells_own_window_below() {
  // The mask is in logical pixels, whatever the scale.
  for scale in ["1", "1.5", "2"] {
    let sway = Sway::start();
    let mut menus = Menus::start(&sway, scale);
    let cx = Cx::new(menus.shell.runtime.new_owner());
    let below = add_floor(&mut menus.shell, &cx);
    let menu = menus.open_from_bar();
    // Only the first entry's rows take clicks, as wide as the menu gets.
    let first = entry_rect(menus.shell.event_loop.platform(), menu, 0);
    let rows = (first.y + first.height).ceil() as u32;
    menus
      .shell
      .knobs
      .menu_mask
      .set(Some(Region::rect(0, 0, 100_000, rows)));
    settle(&mut menus.shell.event_loop);
    // `close` is outside the mask: the floor gets the click, and the menu
    // stays.
    menus.click_entry(menu, 1);
    run_until(
      &mut menus.shell.event_loop,
      "a click outside the mask",
      |_| below.get_untracked() == 1,
    );
    settle(&mut menus.shell.event_loop);
    assert_eq!(
      popups(menus.shell.event_loop.platform()),
      [menu],
      "at {scale}"
    );

    // Grown wider, the menu's new part takes clicks too: the first entry's
    // far end opens a submenu.
    let narrow = menus.info(menu).size.expect("sized").0;
    menus
      .shell
      .knobs
      .entry
      .set(String::from("a much longer first entry"));
    run_until(&mut menus.shell.event_loop, "a wider menu", |platform| {
      platform
        .window_info(menu)
        .and_then(|info| info.size)
        .is_some_and(|(width, _)| width > narrow + 20)
    });
    settle(&mut menus.shell.event_loop);
    let platform = menus.shell.event_loop.platform();
    let first = entry_rect(platform, menu, 0);
    let (x, y) = origin(platform, menu);
    menus.click((
      x + first.x + first.width - 5.0,
      y + first.y + first.height / 2.0,
    ));
    menus.wait_for("a submenu", |open| open.len() == 2);

    // Without a mask, `close` takes the click.
    menus.shell.knobs.menu_mask.set(None);
    settle(&mut menus.shell.event_loop);
    menus.click_entry(menu, 1);
    menus.wait_for("every menu to close", <[_]>::is_empty);
    assert_eq!(below.get_untracked(), 1, "at {scale}");
  }
}

#[test]
#[ignore = "needs headless Sway"]
fn an_open_menu_commits_nothing_while_idle() {
  let sway = Sway::start();
  let mut menus = Menus::start(&sway, "1");
  menus.open_from_bar();
  let stats = menus.shell.event_loop.platform().stats();
  for _ in 0..20 {
    menus
      .shell
      .event_loop
      .dispatch(Some(Duration::from_millis(100)))
      .expect("the connection works");
  }
  let now = menus.shell.event_loop.platform().stats();
  assert_eq!(now.commits, stats.commits);
  assert_eq!(
    now.wayland_wakeups, stats.wayland_wakeups,
    "the compositor sent nothing in two idle seconds"
  );
}

/// The grab and the popup rules on another wlroots compositor: menus,
/// submenus, a sibling submenu and a new menu from the bar replace the
/// open chain without a protocol error, and a click outside dismisses it.
#[test]
#[ignore = "needs labwc"]
fn on_labwc_menus_open_close_and_a_click_outside_dismisses_them() {
  let labwc = Sway::start_labwc();
  let mut menus = Menus::start_on_labwc(&labwc);
  menus.shell.runtime.flush();
  let nodes = menus.shell.runtime.node_count();
  let first = menus.open_from_bar();
  let button = button_rect(menus.shell.event_loop.platform(), menus.bar);
  let below = (
    button.x.floor() as i32,
    (button.y + button.height).ceil() as i32,
  );
  assert_eq!(menus.info(first).position, Some(below));

  menus.click_entry(first, 0);
  let chain = menus.wait_for("a submenu", |open| open.len() == 2);
  menus.click_entry(first, 0);
  menus.wait_for("a new submenu", |open| {
    open.len() == 2 && open[1] != chain[1]
  });
  let menu = menus.open_from_bar();
  menus.click_entry(menu, 0);
  menus.wait_for("a submenu", |open| open.len() == 2);

  // The grab: labwc dismisses the whole chain on a click outside it.
  let (width, height) = menus.layout;
  menus.click((width as f32 / 2.0, height as f32 / 2.0));
  menus.wait_for("labwc to dismiss the menus", <[_]>::is_empty);
  menus.shell.runtime.flush();
  assert_eq!(menus.shell.runtime.node_count(), nodes);
}
