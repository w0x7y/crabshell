use super::*;

/// The `fullscreen_mode` Sway gives the window titled `title`: it comes
/// after the window's name in its object.
pub(super) fn fullscreen_mode(tree: &str, title: &str) -> Option<String> {
  let view = &tree[tree.find(&format!("\"name\":\"{title}\""))?..];
  let mode = &view[view.find("\"fullscreen_mode\":")? + "\"fullscreen_mode\":".len()..];
  Some(mode.chars().take_while(char::is_ascii_digit).collect())
}

#[test]
#[ignore = "needs headless Sway"]
fn an_animation_draws_frames_while_it_moves_and_then_nothing_wakes() {
  let sway = Sway::start();
  sway.msg(&["output", "HEADLESS-1", "mode", "1920x1080", "scale", "1"]);
  let setup = Setup {
    animated: true,
    ..PLAIN
  };
  let mut shell = Shell::build(&sway, setup);
  let id = shell.wait_for_bar("HEADLESS-1");
  let commits = |shell: &mut Shell| {
    shell
      .event_loop
      .platform()
      .window_info(id)
      .expect("the bar is held")
      .commits
  };
  let before = commits(&mut shell);
  let woke = shell.event_loop.platform().stats().iterations;
  shell.knobs.wide.set(true);
  settle(&mut shell.event_loop);
  // A tick a frame, not a busy loop: settling's own 20 ms dispatches and
  // the frames come to well under 400 iterations.
  let iterations = shell.event_loop.platform().stats().iterations - woke;
  assert!(
    iterations < 400,
    "{iterations} loop iterations for one animation"
  );
  // 300 ms at 60 Hz is about 18 frames; frame callbacks may merge some.
  let frames = commits(&mut shell) - before;
  assert!(
    (6..=40).contains(&frames),
    "{frames} frames for a 300 ms animation"
  );
  let (_, window) = shell
    .event_loop
    .platform()
    .windows()
    .find(|(held, _)| *held == id)
    .expect("the bar is held");
  // The animated box is the row's one child 10 pixels tall.
  let wide = window
    .view()
    .root()
    .children()
    .next()
    .and_then(|row| row.children().find(|child| child.rect().height == 10.0))
    .map(|animated| animated.rect().width);
  assert_eq!(wide, Some(200.0));

  // Ended: one dispatch sleeps the whole time.
  let iterations = shell.event_loop.platform().stats().iterations;
  let started = std::time::Instant::now();
  shell
    .event_loop
    .dispatch(Some(Duration::from_secs(2)))
    .expect("the connection works");
  assert!(
    started.elapsed() >= Duration::from_millis(1900),
    "{:?}",
    started.elapsed()
  );
  assert_eq!(
    shell.event_loop.platform().stats().iterations,
    iterations + 1
  );
}

/// Sway's tree, without whitespace, for looking up windows in.
pub(super) fn sway_tree(sway: &Sway) -> String {
  sway.msg(&["-t", "get_tree"]).split_whitespace().collect()
}

#[test]
#[ignore = "needs headless Sway"]
fn a_floating_window_shows_closes_comes_back_and_opens_popups() {
  let sway = Sway::start();
  sway.msg(&["output", "HEADLESS-1", "mode", "1920x1080", "scale", "1"]);
  let mut pointer = VirtualPointer::new(&sway);
  let mut shell = Shell::new(&sway);
  shell.wait_for_bar("HEADLESS-1");
  let cx = Cx::new(shell.runtime.new_owner());
  let (open, full) = (cx.signal(true), cx.signal(false));
  let floating = FloatingWindow::new()
    .title("crabshell-floating")
    .width(300)
    .height(200)
    .visible(move || open.get())
    .fullscreen(move || full.get())
    .on_close(move |_| open.set(false))
    .style(Style::new().background(Color::hex("#313244")))
    .child(Button::new(Text::new("menu")).on_click(|cx| {
      cx.open_popup(|_| {
        PopupWindow::new()
          .edges(Edge::Top)
          .gravity(Edge::Top)
          .child(Text::new("up"))
      })
    }));
  let id = shell
    .event_loop
    .platform()
    .add_window(Window::floating(&cx, floating));
  run_until(&mut shell.event_loop, "the floating window", |platform| {
    platform
      .window_info(id)
      .is_some_and(|info| info.commits > 0)
  });
  assert!(sway_tree(&sway).contains("\"name\":\"crabshell-floating\""));

  // The window fills the workspace below the bar; its button fills it.
  // A virtual pointer's clicks never reached a toplevel on Sway, so
  // Sway's own cursor clicks.
  pointer.move_to(960, 600, (1920, 1080));
  settle(&mut shell.event_loop);
  sway.msg(&["seat", "-", "cursor", "set", "960", "600"]);
  sway.msg(&["seat", "-", "cursor", "press", "button1"]);
  sway.msg(&["seat", "-", "cursor", "release", "button1"]);
  run_until(
    &mut shell.event_loop,
    "a popup from the floating window",
    |platform| {
      popups(platform)
        .first()
        .and_then(|popup| platform.window_info(*popup))
        .is_some_and(|info| info.commits > 0)
    },
  );

  full.set(true);
  run_until(&mut shell.event_loop, "fullscreen", |_| {
    fullscreen_mode(&sway_tree(&sway), "crabshell-floating").as_deref() == Some("1")
  });
  full.set(false);
  settle(&mut shell.event_loop);

  // Sway's kill asks the window to close; on_close hides it.
  sway.msg(&["[title=crabshell-floating]", "kill"]);
  run_until(&mut shell.event_loop, "the window to close", |_| {
    !open.get_untracked()
  });
  settle(&mut shell.event_loop);
  assert!(!sway_tree(&sway).contains("crabshell-floating"));
  open.set(true);
  run_until(&mut shell.event_loop, "the window again", |platform| {
    platform
      .window_info(id)
      .is_some_and(|info| info.commits > 0)
      && sway_tree(&sway).contains("crabshell-floating")
  });
}

/// The Sway node titled `title`: its type and its rectangle as x, y,
/// width and height, which Sway lists before the name.
fn sway_node(sway: &Sway, title: &str) -> (String, [i32; 4]) {
  let tree = sway_tree(sway);
  let name = tree
    .find(&format!("\"name\":\"{title}\""))
    .expect("the node");
  let node = &tree[..name];
  let value = |from: &str, key: &str| {
    let value = &from[from.rfind(&format!("\"{key}\":")).expect("the key") + key.len() + 3..];
    value[..value.find([',', '}']).expect("its end")]
      .trim_matches('"')
      .to_string()
  };
  let rect = &node[node.rfind("\"rect\":{").expect("its rect")..];
  let rect = &rect[..=rect.find('}').expect("its end")];
  let side = |key| value(rect, key).parse().expect("a number");
  (
    value(node, "type"),
    [side("x"), side("y"), side("width"), side("height")],
  )
}

#[test]
#[ignore = "needs headless Sway"]
fn a_title_bar_drags_the_window_and_its_x_closes_it() {
  const TITLE: &str = "crabshell-title-bar";
  let sway = Sway::start();
  sway.msg(&["output", "HEADLESS-1", "mode", "1920x1080", "scale", "1"]);
  // Sway would draw its title bar on this window, but for ours.
  sway.msg(&["default_floating_border", "normal"]);
  let mut pointer = VirtualPointer::new(&sway);
  let mut shell = Shell::new(&sway);
  shell.wait_for_bar("HEADLESS-1");
  let cx = Cx::new(shell.runtime.new_owner());
  let open = cx.signal(true);
  let square = Style::new().width(20.0).height(20.0);
  let floating = FloatingWindow::new()
    .title(TITLE)
    .width(300)
    .height(200)
    // A fixed size floats it on Sway and Hyprland.
    .min_size((300, 200))
    .max_size((300, 200))
    .visible(move || open.get())
    .on_close(move |_| open.set(false))
    .style(Style::new().background(Color::hex("#c0c0c0")))
    .title_bar(
      Row::new()
        .style(Style::new().background(Color::hex("#000080")))
        .child(Text::new("title"))
        .child(Spacer::new())
        .child(
          Button::new(Text::new("X"))
            .style(square)
            .on_click(|cx| cx.close_window()),
        ),
    )
    .child(Text::new("body"));
  let id = shell
    .event_loop
    .platform()
    .add_window(Window::floating(&cx, floating));
  run_until(&mut shell.event_loop, "the floating window", |platform| {
    platform
      .window_info(id)
      .is_some_and(|info| info.commits > 0)
  });
  // Sway floats it and, asked for none, draws no title bar or border
  // around it, which would make it 304 by 227.
  let (kind, [x, y, width, height]) = sway_node(&sway, TITLE);
  assert_eq!((kind.as_str(), width, height), ("floating_con", 300, 200));

  // A press on the title starts a drag. A virtual pointer's clicks never
  // reached a toplevel on Sway, so Sway's own cursor presses.
  pointer.move_to(960, 600, (1920, 1080));
  settle(&mut shell.event_loop);
  let at = |x: i32, y: i32| {
    sway.msg(&["seat", "-", "cursor", "set", &x.to_string(), &y.to_string()]);
  };
  at(x + 10, y + 10);
  sway.msg(&["seat", "-", "cursor", "press", "button1"]);
  settle(&mut shell.event_loop);
  // Sway's cursor commands warp without dragging; the virtual pointer's
  // motion drags.
  pointer.move_to((x + 110) as u32, (y + 60) as u32, (1920, 1080));
  // The virtual pointer's position may round a pixel off.
  let near = |at: i32, to: i32| (to - 1..=to + 1).contains(&at);
  run_until(&mut shell.event_loop, "the window to move", |_| {
    let [at_x, at_y, ..] = sway_node(&sway, TITLE).1;
    near(at_x, x + 100) && near(at_y, y + 50)
  });
  sway.msg(&["seat", "-", "cursor", "release", "button1"]);
  settle(&mut shell.event_loop);

  // The X closes it: on_close hides it.
  let [x, y, ..] = sway_node(&sway, TITLE).1;
  at(x + 290, y + 10);
  sway.msg(&["seat", "-", "cursor", "press", "button1"]);
  sway.msg(&["seat", "-", "cursor", "release", "button1"]);
  run_until(&mut shell.event_loop, "the window to close", |_| {
    !open.get_untracked()
  });
  settle(&mut shell.event_loop);
  assert!(!sway_tree(&sway).contains(TITLE));
}

#[test]
#[ignore = "needs headless Sway"]
fn a_fitted_dialog_has_its_app_id_and_closes_on_escape() {
  const TITLE: &str = "crabshell-fitted-dialog";
  let sway = Sway::start();
  sway.msg(&["output", "HEADLESS-1", "mode", "1920x1080", "scale", "1"]);
  let mut keyboard = VirtualKeyboard::new(&sway);
  let mut shell = Shell::new(&sway);
  shell.wait_for_bar("HEADLESS-1");
  let cx = Cx::new(shell.runtime.new_owner());
  let open = cx.signal(true);
  let wide = cx.signal(false);
  let released = cx.signal(Vec::new());
  let focused = cx.signal(false);
  let body = move || {
    let width = if wide.get() { 300.0 } else { 240.0 };
    Style::new().width(width).height(90.0)
  };
  let floating = FloatingWindow::new()
    .title(TITLE)
    .app_id("crabshell-test.dialog")
    .fit_content(true)
    .visible(move || open.get())
    .focused(focused)
    .on_close(move |_| open.set(false))
    .on_key(|cx, event| {
      let escape = event.key == Key::Escape;
      if escape {
        cx.close_window();
      }
      escape
    })
    .on_key_release(move |_, event| released.update(|keys| keys.push(event.key.clone())))
    .style(Style::new().background(Color::hex("#c0c0c0")))
    .title_bar(Row::new().style(Style::new().height(20.0)))
    .child(Row::new().style(body));
  let id = shell
    .event_loop
    .platform()
    .add_window(Window::floating(&cx, floating));
  run_until(&mut shell.event_loop, "the floating window", |platform| {
    platform
      .window_info(id)
      .is_some_and(|info| info.commits > 0)
  });
  // Its content's size, title bar included, pins its limits, so Sway
  // floats it from the start.
  let (kind, [.., width, height]) = sway_node(&sway, TITLE);
  assert_eq!((kind.as_str(), width, height), ("floating_con", 240, 110));
  assert!(
    sway_tree(&sway).contains("\"app_id\":\"crabshell-test.dialog\""),
    "{}",
    sway_tree(&sway)
  );

  let info = |shell: &mut Shell| {
    shell
      .event_loop
      .platform()
      .window_info(id)
      .expect("its info")
  };
  let commits = info(&mut shell).commits;
  wide.set(true);
  run_until(&mut shell.event_loop, "a frame", |platform| {
    platform
      .window_info(id)
      .is_some_and(|info| info.commits > commits)
  });
  // Its first frame after the change is already drawn at the new size.
  assert_eq!(info(&mut shell).buffer_size, Some((300, 110)));
  run_until(&mut shell.event_loop, "the window to grow", |_| {
    sway_node(&sway, TITLE).1[2] == 300
  });
  assert_eq!(sway_node(&sway, TITLE).1[3], 110);

  // Sway gave the new window the keyboard.
  run_until(&mut shell.event_loop, "focused", |_| {
    focused.get_untracked()
  });
  keyboard.tap(keys::A);
  run_until(&mut shell.event_loop, "a's release", |_| {
    !released.with_untracked(Vec::is_empty)
  });
  assert!(open.get_untracked(), "only Escape closes it");
  keyboard.tap(keys::ESC);
  run_until(&mut shell.event_loop, "Escape to close it", |_| {
    !open.get_untracked()
  });
  settle(&mut shell.event_loop);
  assert!(!sway_tree(&sway).contains(TITLE));
  assert!(!focused.get_untracked(), "hidden, it has no keyboard");
  // Escape's release may come before the window hides.
  assert_eq!(released.get_untracked()[0], Key::Character('a'));
}

/// Adds a panel covering HEADLESS-1 in the bottom layer, below every
/// other window, and waits for it. Returns how many clicks reached it.
pub(super) fn add_floor(shell: &mut Shell, cx: &Cx) -> Signal<u32> {
  let clicks = cx.signal(0);
  let floor = PanelWindow::new(&Output::new("HEADLESS-1"))
    .anchors(Edge::Top | Edge::Bottom | Edge::Left | Edge::Right)
    .layer(Layer::Bottom)
    .exclusive_zone(-1)
    .child(Button::new(Text::new("floor")).on_click(move |_| clicks.update(|count| *count += 1)));
  let id = shell
    .event_loop
    .platform()
    .add_window(Window::new(cx, floor));
  run_until(&mut shell.event_loop, "the floor", |platform| {
    platform
      .window_info(id)
      .is_some_and(|info| info.commits > 0)
  });
  clicks
}

#[test]
#[ignore = "needs headless Sway"]
fn a_floating_windows_mask_lets_clicks_through_to_what_is_below() {
  let sway = Sway::start();
  sway.msg(&["output", "HEADLESS-1", "mode", "1920x1080", "scale", "1"]);
  let mut pointer = VirtualPointer::new(&sway);
  let mut shell = Shell::new(&sway);
  shell.wait_for_bar("HEADLESS-1");
  let cx = Cx::new(shell.runtime.new_owner());
  let below = add_floor(&mut shell, &cx);
  let (masked, clicks) = (cx.signal(true), cx.signal(0));
  let floating = FloatingWindow::new()
    .title("crabshell-masked")
    // The window fills the workspace; only its left 400 pixels take
    // clicks.
    .mask(move || masked.get().then(|| Region::rect(0, 0, 400, 100_000)))
    .child(Button::new(Text::new("window")).on_click(move |_| clicks.update(|count| *count += 1)));
  let id = shell
    .event_loop
    .platform()
    .add_window(Window::floating(&cx, floating));
  run_until(&mut shell.event_loop, "the floating window", |platform| {
    platform
      .window_info(id)
      .is_some_and(|info| info.commits > 0)
  });
  pointer.move_to(960, 600, (1920, 1080));
  settle(&mut shell.event_loop);
  // A virtual pointer's clicks never reached a toplevel on Sway.
  let click = |x: u32| {
    sway.msg(&["seat", "-", "cursor", "set", &x.to_string(), "600"]);
    sway.msg(&["seat", "-", "cursor", "press", "button1"]);
    sway.msg(&["seat", "-", "cursor", "release", "button1"]);
  };
  click(1500);
  run_until(&mut shell.event_loop, "a click outside the mask", |_| {
    below.get_untracked() == 1
  });
  click(100);
  run_until(&mut shell.event_loop, "a click inside the mask", |_| {
    clicks.get_untracked() == 1
  });

  // Without a mask the whole window takes clicks, and with one again
  // they pass.
  masked.set(false);
  settle(&mut shell.event_loop);
  click(1500);
  run_until(&mut shell.event_loop, "a click once unmasked", |_| {
    clicks.get_untracked() == 2
  });
  masked.set(true);
  settle(&mut shell.event_loop);
  click(1500);
  run_until(&mut shell.event_loop, "a click once masked again", |_| {
    below.get_untracked() == 2
  });
  assert_eq!(clicks.get_untracked(), 2);
}
