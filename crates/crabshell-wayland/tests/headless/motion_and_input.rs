use super::*;

/// Runs one dispatch of `time` and checks nothing woke it: it waited the
/// whole time, in one iteration.
pub(super) fn sleeps_through(event_loop: &mut EventLoop, time: Duration) {
  let iterations = event_loop.platform().stats().iterations;
  let started = Instant::now();
  event_loop
    .dispatch(Some(time))
    .expect("the connection works");
  let waited = started.elapsed();
  assert!(
    waited >= time - Duration::from_millis(50),
    "woken after {waited:?}"
  );
  assert_eq!(event_loop.platform().stats().iterations, iterations + 1);
}

#[test]
#[ignore = "needs headless Sway"]
fn timers_wake_the_loop_only_while_one_runs() {
  let sway = Sway::start();
  let mut event_loop = sway.connect();
  let cx = Cx::new(Runtime::current().new_owner());
  settle(&mut event_loop);
  let fires = Rc::new(std::cell::Cell::new(0_u32));
  let count = |fires: &Rc<std::cell::Cell<u32>>| {
    let fires = Rc::clone(fires);
    move || fires.set(fires.get() + 1)
  };
  // Timers made outside the loop are armed at its next turn, as `run`'s
  // first one does for the root closure's.
  let arm = |event_loop: &mut EventLoop| {
    event_loop
      .dispatch(Some(Duration::ZERO))
      .expect("the connection works");
  };

  // A one-shot wakes the loop once, at its time, then nothing does.
  let started = Instant::now();
  cx.after(Duration::from_millis(300), count(&fires));
  arm(&mut event_loop);
  event_loop
    .dispatch(Some(Duration::from_secs(3)))
    .expect("the connection works");
  let woke = started.elapsed();
  assert_eq!(fires.get(), 1);
  assert!(
    woke >= Duration::from_millis(290) && woke < Duration::from_secs(1),
    "fired after {woke:?}"
  );
  sleeps_through(&mut event_loop, Duration::from_secs(2));

  // An interval of 100 ms wakes it about ten times a second, once a fire.
  fires.set(0);
  let ticking = cx.interval(Duration::from_millis(100), count(&fires));
  arm(&mut event_loop);
  let iterations = event_loop.platform().stats().iterations;
  let started = Instant::now();
  while started.elapsed() < Duration::from_secs(1) {
    event_loop
      .dispatch(Some(Duration::from_secs(5)))
      .expect("the connection works");
  }
  let woke = event_loop.platform().stats().iterations - iterations;
  assert!(
    (8..=11).contains(&fires.get()),
    "{} fires in a second",
    fires.get()
  );
  assert!(
    woke <= u64::from(fires.get()) + 2,
    "{woke} wakeups for {} fires",
    fires.get()
  );

  // Stopped, it wakes nothing.
  ticking.stop();
  arm(&mut event_loop);
  sleeps_through(&mut event_loop, Duration::from_secs(2));

  // Nor does one whose context is gone.
  let child = cx.child();
  child.interval(Duration::from_millis(50), count(&fires));
  child.owner().dispose();
  let before = fires.get();
  arm(&mut event_loop);
  sleeps_through(&mut event_loop, Duration::from_secs(2));
  assert_eq!(fires.get(), before);

  // When the earliest stops, the loop sleeps until the next one instead.
  fires.set(0);
  let early = cx.interval(Duration::from_millis(100), count(&fires));
  let started = Instant::now();
  cx.after(Duration::from_millis(1500), count(&fires));
  arm(&mut event_loop);
  early.stop();
  arm(&mut event_loop);
  event_loop
    .dispatch(Some(Duration::from_secs(3)))
    .expect("the connection works");
  let woke = started.elapsed();
  assert_eq!(fires.get(), 1, "only the later one fired");
  assert!(woke >= Duration::from_millis(1450), "woken after {woke:?}");
  sleeps_through(&mut event_loop, Duration::from_secs(1));
}

/// The width of the box an overlay sizes from the bar's geometry, and
/// whether the overlay waits for a layout.
fn follower(platform: &Platform, id: WindowId) -> (f32, bool) {
  let (_, window) = platform
    .windows()
    .find(|(held, _)| *held == id)
    .expect("the overlay is held");
  let view = window.view();
  let row = view
    .root()
    .children()
    .next()
    .expect("the overlay has a row");
  let follower = row.children().next().expect("the row holds the box");
  (follower.rect().width, window.needs_layout())
}

/// An overlay along the top of `output`, 10 pixels tall.
fn overlay(output: &str) -> PanelWindow {
  PanelWindow::new(&Output::new(output))
    .anchors(Edge::Top | Edge::Left | Edge::Right)
    .height(10)
    .exclusive_zone(0)
    .layer(Layer::Overlay)
}

#[test]
#[ignore = "needs headless Sway"]
fn a_window_laid_out_from_another_windows_geometry_catches_up_in_the_same_iteration() {
  follow_the_bar(true);
}

#[test]
#[ignore = "needs headless Sway"]
fn a_window_whose_margins_follow_another_windows_geometry_sends_them_in_the_same_iteration() {
  follow_the_bar(false);
}

/// A bar whose icon's rectangle an overlay before it follows: with
/// `sized`, by laying out a box that wide, and always by its margins.
/// Nothing else wakes the loop, so the iteration whose flush moves the
/// icon must also catch the overlays up.
fn follow_the_bar(sized: bool) {
  let sway = Sway::start();
  let runtime = Runtime::current();
  let cx = Cx::new(runtime.new_owner());
  let rect = cx.signal(Rect::default());
  let size = cx.signal(10);
  let mut event_loop = sway.connect();
  let ids = Rc::new(RefCell::new(None));
  let built = Rc::clone(&ids);
  event_loop
    .platform()
    .on_event(move |platform: &mut Platform, event| {
      if let Event::OutputAdded(output) = event {
        // The overlays come first, so the loop has passed them before the
        // bar's layout writes the rectangle they follow.
        let boxed = sized.then(|| {
          overlay(&output.name).child(Row::new().align(Align::Start).child(
            crabshell_ui::Stack::new().style(move || {
              Style::new()
                .background(Color::rgb(200, 0, 0))
                .width(rect.get().right())
                .height(4.0)
            }),
          ))
        });
        let moved = overlay(&output.name)
          .margins(move || Margins {
            left: rect.get().right() as i32,
            ..Margins::all(0)
          })
          .style(Style::new().background(Color::rgb(0, 0, 200)));
        let bar = PanelWindow::new(&Output::new(&output.name))
          .anchors(Edge::Top | Edge::Left | Edge::Right)
          .height(30)
          .child(
            Row::new().align(Align::Start).child(
              crabshell_ui::Icon::new("x")
                .size(move || size.get())
                .geometry(rect),
            ),
          );
        let boxed = boxed.map(|boxed| platform.add_window(Window::new(&cx, boxed)));
        let moved = platform.add_window(Window::new(&cx, moved));
        let bar = platform.add_window(Window::new(&cx, bar));
        *built.borrow_mut() = Some((boxed, moved, bar));
      }
    });
  run_until(&mut event_loop, "every window's first frame", |platform| {
    ids.borrow().is_some_and(|(boxed, moved, bar)| {
      boxed.iter().chain([&moved, &bar]).all(|id| {
        platform
          .window_info(*id)
          .is_some_and(|info| info.commits > 0)
      })
    })
  });
  settle(&mut event_loop);
  let (boxed, moved, _) = ids.borrow().expect("every window was built");
  if let Some(boxed) = boxed {
    assert_eq!(follower(event_loop.platform(), boxed), (10.0, false));
  }
  let width = |platform: &Platform| {
    let info = platform.window_info(moved).expect("the overlay is held");
    info.size.expect("the overlay was configured").0
  };
  let before = width(event_loop.platform());

  size.set(30);
  event_loop
    .dispatch(Some(Duration::ZERO))
    .expect("the connection works");
  let platform = event_loop.platform();
  if let Some(boxed) = boxed {
    assert_eq!(follower(platform, boxed), (30.0, false));
  }
  let (_, window) = platform
    .windows()
    .find(|(held, _)| *held == moved)
    .expect("the overlay is held");
  assert!(!window.surface_changed(), "its margins were sent");
  // Sway answers them with a size 20 pixels narrower.
  run_until(&mut event_loop, "the overlay's new size", |platform| {
    width(platform) == before - 20
  });
}

/// A bar along the bottom of `output`, 40 pixels tall, with four
/// 100-pixel buttons 10 apart that write what they get to `log`: one
/// that drags, one held for a long press, one that double-clicks, and
/// one for the side buttons and scrolling.
fn pointer_bar(cx: &Cx, output: &str, log: &Rc<RefCell<Vec<String>>>) -> Window {
  let note = |name: &'static str| {
    let log = Rc::clone(log);
    move |_: &Cx| log.borrow_mut().push(name.to_owned())
  };
  let (drags, wheels) = (Rc::clone(log), Rc::clone(log));
  let size = Style::new()
    .width(100.0)
    .height(30.0)
    .background(Color::hex("#89b4fa"));
  let panel = PanelWindow::new(&Output::new(output))
    .anchors(Edge::Bottom | Edge::Left | Edge::Right)
    .height(40)
    .style(Style::new().background(Color::hex("#1e1e2e")))
    .child(
      Row::new()
        .gap(10)
        .align(Align::Start)
        .child(
          Button::new(Spacer::new())
            .style(size)
            .on_click(note("drag click"))
            .on_drag(move |_, drag| {
              let (start, at) = (drag.start, drag.position);
              drags.borrow_mut().push(format!(
                "{:?} {},{} {},{}",
                drag.phase, start.x, start.y, at.x, at.y
              ));
            }),
        )
        .child(
          Button::new(Spacer::new())
            .style(size)
            .on_click(note("long click"))
            .on_long_press(note("long")),
        )
        .child(
          Button::new(Spacer::new())
            .style(size)
            .on_click(note("click"))
            .on_double_click(note("double")),
        )
        .child(
          Button::new(Spacer::new())
            .style(size)
            .on_back(note("back"))
            .on_forward(note("forward"))
            .on_wheel(move |_, wheel| {
              wheels.borrow_mut().push(format!(
                "wheel {:?} {} {} {} {}",
                wheel.source, wheel.x.pixels, wheel.y.pixels, wheel.x.stop, wheel.y.stop
              ));
            }),
        ),
    );
  Window::new(cx, panel)
}

/// The test bar on top and a [`pointer_bar`] below on a 1920×1080 output
/// at scale 1, with a virtual pointer.
struct Pointing {
  shell: Shell,
  pointer: VirtualPointer,
  log: Rc<RefCell<Vec<String>>>,
  /// The middle of each of the bottom bar's buttons, on the output.
  spots: Vec<(u32, u32)>,
  _cx: Cx,
}

fn pointing(sway: &Sway) -> Pointing {
  sway.msg(&["output", "HEADLESS-1", "mode", "1920x1080", "scale", "1"]);
  let mut shell = Shell::new(sway);
  let pointer = VirtualPointer::new(sway);
  shell.wait_for_bar("HEADLESS-1");
  let cx = Cx::new(shell.runtime.new_owner());
  let log = Rc::new(RefCell::new(Vec::new()));
  let id = shell
    .event_loop
    .platform()
    .add_window(pointer_bar(&cx, "HEADLESS-1", &log));
  run_until(
    &mut shell.event_loop,
    "the bottom bar's frame",
    |platform| {
      platform
        .window_info(id)
        .is_some_and(|info| info.commits > 0)
    },
  );
  settle(&mut shell.event_loop);
  let platform = shell.event_loop.platform();
  let (_, window) = platform
    .windows()
    .find(|(held, _)| *held == id)
    .expect("the bottom bar is held");
  let view = window.view();
  let row = view.root().children().next().expect("the bar has a row");
  let spots = row
    .children()
    .map(|button| {
      let (x, y) = center(button.rect(), (0.0, 1040.0));
      (x as u32, y as u32)
    })
    .collect();
  drop(view);
  Pointing {
    shell,
    pointer,
    log,
    spots,
    _cx: cx,
  }
}

const OUTPUT: (u32, u32) = (1920, 1080);

#[test]
#[ignore = "needs headless Sway"]
fn a_virtual_pointer_drags_a_button_out_of_the_window_and_back() {
  let sway = Sway::start();
  let mut p = pointing(&sway);
  let (x, y) = p.spots[0];
  assert_eq!((x, y), (50, 1055));
  p.pointer.move_to(x, y, OUTPUT);
  p.pointer.press(VirtualPointer::LEFT);
  p.pointer.move_to(x + 30, y, OUTPUT);
  // Far outside the bar: the compositor keeps sending the motion here
  // while the button is held.
  p.pointer.move_to(400, 800, OUTPUT);
  p.pointer.move_to(60, y, OUTPUT);
  p.pointer.release(VirtualPointer::LEFT);
  let log = Rc::clone(&p.log);
  run_until(&mut p.shell.event_loop, "the drag's end", |_| {
    log.borrow().iter().any(|line| line.starts_with("End"))
  });
  settle(&mut p.shell.event_loop);
  assert_eq!(
    *log.borrow(),
    [
      "Start 50,15 80,15",
      "Move 50,15 400,-240",
      "Move 50,15 60,15",
      "End 50,15 60,15",
    ]
  );
}

#[test]
#[ignore = "needs headless Sway"]
fn holding_the_button_runs_the_long_press_and_then_nothing_wakes() {
  let sway = Sway::start();
  let mut p = pointing(&sway);
  let (x, y) = p.spots[1];
  p.pointer.move_to(x, y, OUTPUT);
  settle(&mut p.shell.event_loop);
  p.pointer.press(VirtualPointer::LEFT);
  let pressed = Instant::now();
  let log = Rc::clone(&p.log);
  run_until(&mut p.shell.event_loop, "the long press", |_| {
    !log.borrow().is_empty()
  });
  let held = pressed.elapsed();
  assert!(held >= Duration::from_millis(790), "after {held:?}");
  p.pointer.release(VirtualPointer::LEFT);
  settle(&mut p.shell.event_loop);
  assert_eq!(*log.borrow(), ["long"], "the release doesn't click");
  // Its timer isn't left armed: one dispatch sleeps the whole time.
  sleeps_through(&mut p.shell.event_loop, Duration::from_secs(2));
}

#[test]
#[ignore = "needs headless Sway"]
fn a_double_click_side_buttons_and_a_sideways_swipe_reach_their_buttons() {
  let sway = Sway::start();
  let mut p = pointing(&sway);
  let (x, y) = p.spots[2];
  p.pointer.move_to(x, y, OUTPUT);
  p.pointer.click();
  p.pointer.click();
  let log = Rc::clone(&p.log);
  run_until(&mut p.shell.event_loop, "the double click", |_| {
    log.borrow().len() == 2
  });
  assert_eq!(*log.borrow(), ["click", "double"]);
  log.borrow_mut().clear();

  let (x, y) = p.spots[3];
  p.pointer.move_to(x, y, OUTPUT);
  for button in [VirtualPointer::SIDE, VirtualPointer::EXTRA] {
    p.pointer.press(button);
    p.pointer.release(button);
  }
  p.pointer.swipe(30.0, 0.0, false);
  p.pointer.swipe(0.0, 0.0, true);
  run_until(&mut p.shell.event_loop, "the swipe's end", |_| {
    log.borrow().len() == 4
  });
  assert_eq!(
    *log.borrow(),
    [
      "back",
      "forward",
      "wheel Finger 30 0 false false",
      "wheel Finger 0 0 true true",
    ]
  );
}

/// A bottom bar of three 100-pixel chips 10 apart, keyed by number, that
/// slide aside as one goes, with a trash target after them that takes a
/// chip dropped on it, and whether a drop waits over the trash.
fn chips_bar(cx: &Cx, output: &str, chips: Signal<Vec<u32>>, over: Signal<bool>) -> Window {
  let size = Style::new()
    .width(100.0)
    .height(30.0)
    .background(Color::hex("#89b4fa"));
  let panel = PanelWindow::new(&Output::new(output))
    .anchors(Edge::Bottom | Edge::Left | Edge::Right)
    .height(40)
    .style(Style::new().background(Color::hex("#1e1e2e")))
    .child(
      Row::new()
        .gap(10)
        .align(Align::Start)
        .children_keyed(
          move || chips.get(),
          |n| *n,
          move |cx, n| {
            // The chip follows the pointer while it is dragged.
            let moved = cx.signal(crabshell_ui::Point::default());
            Button::new(Spacer::new())
              .style(move || {
                let at = moved.get();
                size.translate(at.x, at.y)
              })
              .drag_data(move || Some(n.get()))
              .on_drag(move |_, drag| {
                let gone = drag.phase == crabshell_ui::DragPhase::End;
                moved.set(if gone {
                  crabshell_ui::Point::default()
                } else {
                  crabshell_ui::Point::new(
                    drag.position.x - drag.start.x,
                    drag.position.y - drag.start.y,
                  )
                });
              })
          },
        )
        .displaced(Transition::new(150))
        .child(
          Button::new(Spacer::new())
            .style(size.background(Color::hex("#f38ba8")))
            .drop_hovered(over)
            .on_drop(move |_, n: u32| chips.update(|chips| chips.retain(|kept| *kept != n))),
        ),
    );
  Window::new(cx, panel)
}

#[test]
#[ignore = "needs headless Sway"]
fn a_virtual_pointer_drops_a_chip_on_the_trash_and_the_rest_slide_then_sleep() {
  let sway = Sway::start();
  sway.msg(&["output", "HEADLESS-1", "mode", "1920x1080", "scale", "1"]);
  let mut shell = Shell::new(&sway);
  let mut pointer = VirtualPointer::new(&sway);
  shell.wait_for_bar("HEADLESS-1");
  let cx = Cx::new(shell.runtime.new_owner());
  let chips = cx.signal(vec![1, 2, 3]);
  let over = cx.signal(false);
  let id = shell
    .event_loop
    .platform()
    .add_window(chips_bar(&cx, "HEADLESS-1", chips, over));
  run_until(&mut shell.event_loop, "the chips' frame", |platform| {
    platform
      .window_info(id)
      .is_some_and(|info| info.commits > 0)
  });
  settle(&mut shell.event_loop);

  // Chip 1 is at 0 to 100 and the trash at 330 to 430, 1040 down.
  pointer.move_to(50, 1055, OUTPUT);
  pointer.press(VirtualPointer::LEFT);
  pointer.move_to(200, 1055, OUTPUT);
  pointer.move_to(380, 1055, OUTPUT);
  run_until(&mut shell.event_loop, "the drag over the trash", |_| {
    over.get_untracked()
  });
  let commits = shell
    .event_loop
    .platform()
    .window_info(id)
    .map_or(0, |info| info.commits);
  pointer.release(VirtualPointer::LEFT);
  run_until(&mut shell.event_loop, "the drop", |_| {
    chips.get_untracked() == [2, 3]
  });
  assert!(!over.get_untracked(), "the drag ended");
  run_until(&mut shell.event_loop, "the slide's end", |_| {
    !crabshell_ui::animating()
  });
  settle(&mut shell.event_loop);
  let platform = shell.event_loop.platform();
  let slid = platform.window_info(id).map_or(0, |info| info.commits) - commits;
  assert!(slid > 2, "the slide drew frames as it went: {slid}");
  let (_, window) = platform
    .windows()
    .find(|(held, _)| *held == id)
    .expect("the chips are held");
  let view = window.view();
  let row = view.root().children().next().expect("the bar has a row");
  let placed: Vec<_> = row
    .children()
    .map(|child| (child.rect().x, child.transform()))
    .collect();
  assert_eq!(placed, [(0.0, None), (110.0, None), (220.0, None)]);
  drop(view);
  sleeps_through(&mut shell.event_loop, Duration::from_secs(2));
}

/// A bar along the bottom with a 120-pixel slider over 0 to 104, so its
/// value is where its handle's left edge is, and a 40-pixel square view of
/// 30 rows 20 tall.
fn slider_bar(cx: &Cx, value: Signal<f32>, dragging: Signal<bool>, offset: Signal<f32>) -> Window {
  let rows = (0..30).fold(Column::new(), |column, n| {
    let shade = if n % 2 == 0 { "#45475a" } else { "#585b70" };
    column.child(Row::new().style(Style::new().height(20.0).background(Color::hex(shade))))
  });
  let panel = PanelWindow::new(&Output::new("HEADLESS-1"))
    .anchors(Edge::Bottom | Edge::Left | Edge::Right)
    .height(40)
    .style(Style::new().background(Color::hex("#1e1e2e")))
    .child(
      Row::new()
        .gap(10)
        .align(Align::Start)
        .child(
          Slider::new(value)
            .range(0.0, 104.0)
            .dragging(dragging)
            .style(Style::new().background(Color::hex("#45475a")))
            .fill_style(Style::new().background(Color::hex("#89b4fa")))
            .handle_style(Style::new().radius(8.0).background(Color::hex("#cdd6f4"))),
        )
        .child(
          ScrollView::new(rows)
            .offset(offset)
            .style(Style::new().width(40.0).height(40.0)),
        ),
    );
  Window::new(cx, panel)
}

#[test]
#[ignore = "needs headless Sway"]
fn a_virtual_pointer_drags_a_slider_and_a_touchpad_flings_a_view_to_rest() {
  let sway = Sway::start();
  sway.msg(&["output", "HEADLESS-1", "mode", "1920x1080", "scale", "1"]);
  let mut shell = Shell::new(&sway);
  let mut pointer = VirtualPointer::new(&sway);
  shell.wait_for_bar("HEADLESS-1");
  let cx = Cx::new(shell.runtime.new_owner());
  let (value, dragging, offset) = (cx.signal(0.0), cx.signal(false), cx.signal(0.0));
  let id = shell
    .event_loop
    .platform()
    .add_window(slider_bar(&cx, value, dragging, offset));
  run_until(&mut shell.event_loop, "the bar's frame", |platform| {
    platform
      .window_info(id)
      .is_some_and(|info| info.commits > 0)
  });
  settle(&mut shell.event_loop);

  // The handle is 16 tall at the bar's top; its middle follows the
  // pointer from the press, with no threshold.
  pointer.move_to(60, 1048, OUTPUT);
  pointer.press(VirtualPointer::LEFT);
  run_until(&mut shell.event_loop, "the press", |_| value.get() == 52.0);
  assert!(dragging.get());
  pointer.move_to(400, 900, OUTPUT);
  run_until(&mut shell.event_loop, "the drag to the end", |_| {
    value.get() == 104.0
  });
  pointer.move_to(30, 1048, OUTPUT);
  pointer.release(VirtualPointer::LEFT);
  run_until(&mut shell.event_loop, "the release", |_| !dragging.get());
  assert_eq!(value.get(), 22.0);

  // Five 10-pixel moves 10 ms apart lift at 1000 pixels a second.
  pointer.move_to(150, 1060, OUTPUT);
  pointer.fling(5, 10.0);
  run_until(&mut shell.event_loop, "the fling's rest", |_| {
    offset.get() > 50.0 && !crabshell_ui::animating()
  });
  assert!(offset.get() > 150.0, "it flung on to {}", offset.get());
  settle(&mut shell.event_loop);
  sleeps_through(&mut shell.event_loop, Duration::from_secs(2));
}

/// A 1 by 1 GIF that loops for ever between red and green, 100 ms each.
fn blinking_gif() -> Vec<u8> {
  let mut gif = b"GIF89a\x01\x00\x01\x00\x80\x00\x00".to_vec();
  gif.extend_from_slice(&[255, 0, 0, 0, 255, 0]);
  gif.extend_from_slice(b"\x21\xff\x0bNETSCAPE2.0\x03\x01\x00\x00\x00");
  // Each frame: a 100 ms delay, then index 0 or 1 in two bytes of LZW.
  for data in [[0x44, 0x01], [0x4c, 0x01]] {
    gif.extend_from_slice(&[0x21, 0xf9, 4, 0, 10, 0, 0, 0]);
    gif.extend_from_slice(&[0x2c, 0, 0, 0, 0, 1, 0, 1, 0, 0, 2, 2]);
    gif.extend_from_slice(&data);
    gif.push(0);
  }
  gif.push(0x3b);
  gif
}

/// Applies what the test set, then runs the loop for `time` and returns
/// how many iterations and commits that took.
fn run_for(event_loop: &mut EventLoop, time: Duration) -> (u64, u64) {
  event_loop
    .dispatch(Some(Duration::ZERO))
    .expect("the connection works");
  let stats = event_loop.platform().stats();
  let end = Instant::now() + time;
  while let Some(left) = end.checked_duration_since(Instant::now()) {
    event_loop
      .dispatch(Some(left))
      .expect("the connection works");
  }
  let after = event_loop.platform().stats();
  (
    after.iterations - stats.iterations,
    after.commits - stats.commits,
  )
}

#[test]
#[ignore = "needs headless Sway"]
fn a_shown_gif_wakes_only_at_its_frames_and_a_still_paused_or_hidden_one_wakes_nothing() {
  let sway = Sway::start();
  let dir = std::env::temp_dir().join(format!("crabshell-gif-{}", std::process::id()));
  std::fs::create_dir_all(&dir).expect("a directory for the GIF");
  let path = dir.join("blink.gif");
  std::fs::write(&path, blinking_gif()).expect("write the GIF");
  let still = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
    .join("../crabshell-render/tests/fixtures/stripes.png");
  let runtime = Runtime::current();
  let cx = Cx::new(runtime.new_owner());
  let playing = cx.signal(true);
  let shown = cx.signal(true);
  let bar = PanelWindow::new(&Output::new("HEADLESS-1"))
    .anchors(Edge::Top | Edge::Left | Edge::Right)
    .height(30)
    .child(
      Row::new()
        .child(crabshell_ui::Image::new(still).width(40).height(20))
        .child(
          crabshell_ui::Image::new(path.clone())
            .width(20)
            .height(20)
            .playing(move || playing.get())
            .visible(move || shown.get()),
        ),
    );
  let mut event_loop = sway.connect();
  let id = event_loop.platform().add_window(Window::new(&cx, bar));
  run_until(&mut event_loop, "the bar's first frame", |platform| {
    platform
      .window_info(id)
      .is_some_and(|info| info.commits > 0)
  });

  // Shown, it draws a frame each 100 ms and wakes for little else.
  let (iterations, commits) = run_for(&mut event_loop, Duration::from_secs(2));
  assert!((14..=24).contains(&commits), "{commits} frames in 2 s");
  assert!(iterations <= commits * 2 + 4, "{iterations} wakeups");

  // Paused, it stays on its frame and nothing wakes.
  playing.set(false);
  settle(&mut event_loop);
  assert_eq!(run_for(&mut event_loop, Duration::from_secs(2)), (1, 0));

  // Hidden while it plays, it may wake once for the frame it waited for,
  // and then nothing.
  playing.set(true);
  let (_, commits) = run_for(&mut event_loop, Duration::from_millis(500));
  assert!(commits >= 2, "{commits} frames in 500 ms");
  shown.set(false);
  settle(&mut event_loop);
  assert_eq!(run_for(&mut event_loop, Duration::from_secs(2)), (1, 0));

  // Shown again, it plays again.
  shown.set(true);
  let (_, commits) = run_for(&mut event_loop, Duration::from_secs(1));
  assert!(commits >= 5, "{commits} frames in 1 s");
  let _ = std::fs::remove_dir_all(&dir);
}

/// The threads of this process named `name`.
fn threads_named(name: &str) -> usize {
  std::fs::read_dir("/proc/self/task")
    .expect("this process's threads")
    .filter_map(|task| std::fs::read_to_string(task.ok()?.path().join("comm")).ok())
    .filter(|comm| comm.trim_end() == name)
    .count()
}

#[test]
#[ignore = "needs headless Sway"]
fn a_picture_decoded_off_the_loop_repaints_its_box_and_then_nothing_wakes() {
  let sway = Sway::start();
  let fixtures =
    std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../crabshell-render/tests/fixtures");
  let runtime = Runtime::current();
  let cx = Cx::new(runtime.new_owner());
  let name = cx.signal("stripes.png");
  // Blurred, so it is decoded on the worker thread.
  let bar = PanelWindow::new(&Output::new("HEADLESS-1"))
    .anchors(Edge::Top | Edge::Left | Edge::Right)
    .height(30)
    .child(
      Row::new().child(
        crabshell_ui::Image::new(move || fixtures.join(name.get()))
          .width(40)
          .height(20)
          .blur(2.0),
      ),
    );
  let mut event_loop = sway.connect();
  let id = event_loop.platform().add_window(Window::new(&cx, bar));
  run_until(&mut event_loop, "the bar's first frame", |platform| {
    platform
      .window_info(id)
      .is_some_and(|info| info.commits > 0)
  });
  settle(&mut event_loop);
  // A new source shows the old picture at once, then the new one when it
  // comes in: two frames, each repainting the image's box alone.
  let before = event_loop
    .platform()
    .window_info(id)
    .expect("the bar")
    .commits;
  name.set("bands.png");
  run_until(&mut event_loop, "the new picture's frame", |platform| {
    platform.window_info(id).is_some_and(|info| {
      let damage = info.last_damage;
      info.commits >= before + 2
        && !damage.is_empty()
        && damage.iter().all(|rect| rect.x + rect.width <= 48)
    })
  });
  settle(&mut event_loop);
  sleeps_through(&mut event_loop, Duration::from_secs(2));
  assert_eq!(threads_named("decode"), 0, "the decoding thread ended");
}

#[test]
#[ignore = "needs headless Sway"]
fn an_images_status_reaches_its_effects_in_the_iteration_that_drew_it() {
  use crabshell_ui::ImageStatus;
  let sway = Sway::start();
  let fixtures =
    std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../crabshell-render/tests/fixtures");
  let runtime = Runtime::current();
  let cx = Cx::new(runtime.new_owner());
  let (good, bad) = (cx.signal(ImageStatus::Empty), cx.signal(ImageStatus::Empty));
  let blur = cx.signal(0.0_f32);
  let card = cx.signal(fixtures.join("missing.png"));
  // What the effects saw, which only a flush after the draw updates.
  let seen = Rc::new(RefCell::new((ImageStatus::Empty, ImageStatus::Empty)));
  let s = Rc::clone(&seen);
  cx.effect(move || *s.borrow_mut() = (good.get(), bad.get()));
  let still = fixtures.join("stripes.png");
  let bar = PanelWindow::new(&Output::new("HEADLESS-1"))
    .anchors(Edge::Top | Edge::Left | Edge::Right)
    .height(30)
    .child(
      Row::new()
        .child(
          // Drawn only once Ready, as rime's album art fades in.
          crabshell_ui::Image::new(still)
            .width(40)
            .height(20)
            .blur(move || blur.get())
            .style(move || {
              Style::new().opacity(if good.get() == ImageStatus::Ready {
                1.0
              } else {
                0.0
              })
            })
            .status(good),
        )
        .child(
          // Shown only once Ready, as a notification card's picture.
          crabshell_ui::Image::new(move || card.get())
            .width(20)
            .height(20)
            .visible(move || bad.get() == ImageStatus::Ready)
            .status(bad),
        ),
    );
  let mut event_loop = sway.connect();
  let id = event_loop.platform().add_window(Window::new(&cx, bar));
  run_until(&mut event_loop, "the bar's first frame", |platform| {
    platform
      .window_info(id)
      .is_some_and(|info| info.commits > 0)
  });
  assert_eq!(
    *seen.borrow(),
    (ImageStatus::Ready, ImageStatus::Failed),
    "seen in the iteration that drew them"
  );
  settle(&mut event_loop);
  // Blurred, it is decoded on the worker thread at a new size, and stays
  // Ready while it is.
  blur.set(2.0);
  settle(&mut event_loop);
  assert_eq!(seen.borrow().0, ImageStatus::Ready);
  // A hidden picture that failed loads the next source with nothing to
  // draw, and shows once it is Ready.
  let before = event_loop
    .platform()
    .window_info(id)
    .expect("the bar")
    .commits;
  card.set(fixtures.join("bands.png"));
  run_until(&mut event_loop, "the card's picture shown", |platform| {
    platform
      .window_info(id)
      .is_some_and(|info| info.commits > before)
  });
  assert_eq!(seen.borrow().1, ImageStatus::Ready);
  settle(&mut event_loop);
  sleeps_through(&mut event_loop, Duration::from_secs(2));
}

#[test]
#[ignore = "needs headless Sway"]
fn a_windows_first_commit_waits_for_the_pictures_its_first_draw_asked_for() {
  let sway = Sway::start();
  let dir = std::env::temp_dir().join(format!("crabshell-first-{}", std::process::id()));
  std::fs::create_dir_all(&dir).expect("a directory for the picture");
  let path = dir.join("red.png");
  let file = std::fs::File::create(&path).expect("create the picture");
  let mut encoder = png::Encoder::new(file, 64, 64);
  encoder.set_color(png::ColorType::Rgba);
  let mut writer = encoder.write_header().expect("a PNG header");
  writer
    .write_image_data(&[255, 0, 0, 255].repeat(64 * 64))
    .expect("the pixels");
  writer.finish().expect("the PNG");
  let runtime = Runtime::current();
  let cx = Cx::new(runtime.new_owner());
  // Blurred, so it is decoded on the worker thread.
  let bar = PanelWindow::new(&Output::new("HEADLESS-1"))
    .anchors(Edge::Top | Edge::Left | Edge::Right)
    .height(30)
    .child(
      Row::new().child(
        crabshell_ui::Image::new(path)
          .width(40)
          .height(30)
          .blur(1.0),
      ),
    );
  let mut event_loop = sway.connect();
  let id = event_loop.platform().add_window(Window::new(&cx, bar));
  run_until(&mut event_loop, "the bar's first frame", |platform| {
    platform
      .window_info(id)
      .is_some_and(|info| info.commits > 0)
  });
  // Nothing more is dispatched, so the screen shows the first commit.
  let shot = sway.screenshot("HEADLESS-1");
  let at = ((15 * shot.width + 20) * 4) as usize;
  assert_eq!(
    &shot.rgba[at..at + 4],
    &[255, 0, 0, 255],
    "the first commit shows the picture"
  );
  let _ = std::fs::remove_dir_all(&dir);
}

#[test]
#[ignore = "needs headless Sway"]
fn an_image_transition_draws_while_it_runs_and_then_nothing_wakes() {
  let sway = Sway::start();
  let fixtures =
    std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../crabshell-render/tests/fixtures");
  let (stripes, bands) = (fixtures.join("stripes.png"), fixtures.join("bands.png"));
  let runtime = Runtime::current();
  let cx = Cx::new(runtime.new_owner());
  let next = cx.signal(false);
  let bar = PanelWindow::new(&Output::new("HEADLESS-1"))
    .anchors(Edge::Top | Edge::Left | Edge::Right)
    .height(30)
    .child(
      Row::new().child(
        crabshell_ui::Image::new(move || {
          if next.get() {
            bands.clone()
          } else {
            stripes.clone()
          }
        })
        .width(60)
        .height(30)
        .transition(crabshell_ui::ImageTransition::crossfade(Transition::new(
          500,
        ))),
      ),
    );
  let mut event_loop = sway.connect();
  let id = event_loop.platform().add_window(Window::new(&cx, bar));
  run_until(&mut event_loop, "the bar's first frame", |platform| {
    platform
      .window_info(id)
      .is_some_and(|info| info.commits > 0)
  });
  settle(&mut event_loop);
  assert_eq!(run_for(&mut event_loop, Duration::from_secs(1)), (1, 0));

  // While it runs, it draws on the animation clock; once it ends,
  // nothing wakes.
  next.set(true);
  let (_, commits) = run_for(&mut event_loop, Duration::from_millis(500));
  assert!(commits >= 10, "{commits} frames in the 500 ms it runs");
  settle(&mut event_loop);
  assert_eq!(run_for(&mut event_loop, Duration::from_secs(2)), (1, 0));
}

/// Dispatches for `ms` milliseconds, whatever comes.
fn pump(event_loop: &mut EventLoop, ms: u64) {
  let until = Instant::now() + Duration::from_millis(ms);
  while Instant::now() < until {
    event_loop
      .dispatch(Some(Duration::from_millis(10)))
      .expect("the connection works");
  }
}

/// A virtual pointer drags a button's value out of a bar along the top
/// and drops it on a button in a bar along the bottom: Sway's own data
/// device carries the drag between the two windows.
#[test]
#[ignore = "needs headless Sway"]
fn a_typed_drag_crosses_from_the_top_bar_to_the_bottom_bar_through_sway() {
  let sway = Sway::start();
  sway.msg(&["output", "HEADLESS-1", "mode", "1920x1080", "scale", "1"]);
  let mut pointer = VirtualPointer::new(&sway);
  let mut event_loop = sway.connect();
  let cx = Cx::new(Runtime::current().new_owner());
  let drops: Rc<RefCell<Vec<u32>>> = Rc::default();
  let ends: Rc<RefCell<Vec<bool>>> = Rc::default();
  let hovered = cx.signal(false);
  let size = Style::new().width(100.0).height(30.0);
  let (kept, ended) = (Rc::clone(&drops), Rc::clone(&ends));
  let source = Button::new(Text::new("drag"))
    .style(size)
    .drag_data(Some(7_u32))
    .on_drag(move |_, drag| {
      if drag.phase == crabshell_ui::DragPhase::End {
        ended.borrow_mut().push(drag.dropped);
      }
    });
  let target = Button::new(Text::new("in"))
    .style(size)
    .on_drop(move |_, value: u32| kept.borrow_mut().push(value))
    .drop_hovered(hovered);
  for (edge, button) in [(Edge::Top, source), (Edge::Bottom, target)] {
    let bar = PanelWindow::new(&Output::new("HEADLESS-1"))
      .anchors(edge | Edge::Left | Edge::Right)
      .height(30)
      .child(Row::new().child(button));
    event_loop.platform().add_window(Window::new(&cx, bar));
  }
  settle(&mut event_loop);

  pointer.move_to(50, 15, (1920, 1080));
  pump(&mut event_loop, 100);
  pointer.press(VirtualPointer::LEFT);
  pump(&mut event_loop, 100);
  // Out of the top bar: the shell starts Sway's drag.
  pointer.move_to(50, 500, (1920, 1080));
  pump(&mut event_loop, 200);
  pointer.move_to(50, 1065, (1920, 1080));
  run_until(&mut event_loop, "the target lit", |_| hovered.get());
  pointer.release(VirtualPointer::LEFT);
  run_until(&mut event_loop, "the drop", |_| !drops.borrow().is_empty());
  assert_eq!(*drops.borrow(), [7]);
  run_until(&mut event_loop, "the end", |_| !ends.borrow().is_empty());
  assert_eq!(*ends.borrow(), [true]);
  assert!(!hovered.get());
  cx.owner().dispose();
}
