use super::*;

/// The motion example's output: 1680 by 1050 is a whole number of logical
/// pixels at every scale from 1 to 2 in quarters.
const MOTION_MODE: &str = "1680x1050";

/// A sink at `percent`, for the motion example's OSD.
fn sink_at(percent: u32) -> Sink {
  Sink {
    name: String::from("test"),
    volume_percent: percent,
    muted: false,
  }
}

/// A notification with only an id and a summary.
pub(super) fn notification(id: u32, summary: &str) -> Notification {
  Notification {
    id,
    app_name: String::new(),
    app_icon: String::new(),
    summary: summary.to_owned(),
    body: String::from("from the test"),
    actions: Vec::new(),
    urgency: Urgency::Normal,
    timeout: Timeout::Never,
    image: None,
    desktop_entry: String::new(),
    category: String::new(),
    resident: false,
    transient: false,
    received: SystemTime::now(),
  }
}

/// The window whose namespace is `namespace`.
pub(super) fn window_named(platform: &Platform, namespace: &str) -> WindowId {
  platform
    .windows()
    .find(|(_, window)| window.surface().namespace == namespace)
    .map(|(id, _)| id)
    .unwrap_or_else(|| panic!("no {namespace} window"))
}

/// What `id` takes pointer input in, as its mask says.
fn mask_of(platform: &Platform, id: WindowId) -> Option<Region> {
  let (_, window) = platform
    .windows()
    .find(|(held, _)| *held == id)
    .expect("the window is held");
  window.surface().mask
}

/// How many toasts the motion example's toasts window holds, leaving
/// ones included.
fn toast_count(platform: &Platform, id: WindowId) -> usize {
  let (_, window) = platform
    .windows()
    .find(|(held, _)| *held == id)
    .expect("the toasts are held");
  let view = window.view();
  let column = view.root().children().next().expect("the toasts' column");
  column.children().count()
}

/// Dispatches until `at`, 20 ms at a time, so a signal set from here is
/// flushed at once.
fn dispatch_until(shell: &mut Shell, at: Instant) {
  while Instant::now() < at {
    let left = at.saturating_duration_since(Instant::now());
    shell
      .dispatch(Some(left.min(Duration::from_millis(20))))
      .expect("the connection works");
  }
}

/// Part of Phase 14's exit check, in this process with plain signals for
/// the services: the motion example's spinner draws only while it turns,
/// at scale 2, and rests where it started; its OSD shows on a change,
/// hides 1.5 s after the last one, slides out and then lets the pointer
/// through; and a toast slides in, leaves over its exit and frees
/// everything it made.
#[test]
#[ignore = "needs headless Sway"]
fn the_motion_windows_draw_only_while_they_move() {
  type Handles = (
    Signal<bool>,
    Signal<Option<Sink>>,
    Signal<Vec<Notification>>,
  );
  let sway = Sway::start();
  sway.msg(&["output", "HEADLESS-1", "mode", MOTION_MODE, "scale", "2"]);
  let runtime = Runtime::current();
  let handles: Rc<std::cell::Cell<Option<Handles>>> = Rc::default();
  let held = Rc::clone(&handles);
  let mut shell = Shell::new(sway.connect(), move |cx| {
    let busy = cx.signal(false);
    let sink = cx.signal(Some(sink_at(50)));
    let popups = cx.signal(Vec::new());
    let pinned = cx.signal(false);
    held.set(Some((busy, sink, popups)));
    cx.per_output(move |cx, output| {
      vec![
        motion::bar(cx, output, busy.read_only()),
        motion::osd(cx, output, sink.read_only(), pinned.read_only()),
        motion::toasts(output, popups.read_only()),
      ]
    });
  })
  .expect("the root closure runs");
  let (busy, sink, popups) = handles.take().expect("the root closure ran");
  run_until(&mut shell, "every window's first frame", |platform| {
    platform.windows().all(|(id, _)| {
      platform
        .window_info(id)
        .is_some_and(|info| info.commits > 0)
    }) && platform.windows().count() == 3
  });
  settle(&mut shell);
  let platform = shell.platform();
  let osd = window_named(platform, "osd");
  let toasts = window_named(platform, "toasts");
  let bar = platform
    .windows()
    .map(|(id, _)| id)
    .find(|id| ![osd, toasts].contains(id))
    .expect("the bar");
  // Hidden from the start, and never taking space.
  assert_eq!(mask_of(platform, osd), Some(Region::empty()));
  let (_, window) = platform.windows().find(|(id, _)| *id == osd).expect("held");
  assert_eq!(window.surface().exclusive_zone, 0);

  // The spinner turns while busy, and only then.
  let resting = shell.platform().snapshot(bar).expect("the bar draws");
  let before = shell.platform().stats();
  busy.set(true);
  dispatch_until(&mut shell, Instant::now() + Duration::from_secs(2));
  let turning = shell.platform().stats();
  let frames = turning.commits - before.commits;
  // 2 s at 60 Hz is 120 frames.
  assert!(frames >= 60, "{frames} frames in 2 s of turning");
  eprintln!(
    "the spinner drew {frames} frames in 2 s at scale 2, in {:.3} ms each",
    (turning.drawing - before.drawing).as_secs_f64() * 1000.0 / frames as f64
  );
  busy.set(false);
  settle(&mut shell);
  let rested = shell.platform().snapshot(bar).expect("the bar draws");
  assert!(
    rested.rgba == resting.rgba,
    "the spinner rests where it began"
  );
  // Asleep: one dispatch sleeps the whole time.
  let before = shell.platform().stats().iterations;
  let started = Instant::now();
  shell
    .dispatch(Some(Duration::from_secs(2)))
    .expect("the connection works");
  let slept = started.elapsed();
  assert!(slept >= Duration::from_millis(1900), "woke after {slept:?}");
  assert_eq!(shell.platform().stats().iterations, before + 1);

  // A change shows the OSD; a second one 1 s later keeps it 1.5 s more.
  let changed = Instant::now();
  let before = shell.platform().stats().commits;
  sink.set(Some(sink_at(60)));
  run_until(&mut shell, "the OSD to show", |platform| {
    mask_of(platform, osd).is_none()
  });
  // A slide's first frame draws where it starts, so it draws that and
  // where it ends however slowly a busy machine draws, about 18 at 60 Hz;
  // a jump draws once.
  // ui's animation tests check the frames in between on a fixed clock.
  settle(&mut shell);
  let shown = shell.platform().stats().commits;
  assert!(
    shown - before >= 2,
    "it slid in over {} frames",
    shown - before
  );
  dispatch_until(&mut shell, changed + Duration::from_millis(1000));
  assert_eq!(shell.platform().stats().commits, shown, "still while shown");
  // Timed from the second change, however late a busy machine makes it.
  let changed = Instant::now();
  sink.set(Some(sink_at(70)));
  run_until(&mut shell, "the OSD to hide and slide out", |platform| {
    mask_of(platform, osd) == Some(Region::empty())
  });
  let hidden = changed.elapsed();
  // 1.5 s, then the 300 ms slide.
  assert!(
    (Duration::from_millis(1800)..Duration::from_millis(2600)).contains(&hidden),
    "hidden after {hidden:?}"
  );
  let empty = shell.platform().snapshot(osd).expect("the OSD draws");
  assert!(empty.rgba.iter().all(|byte| *byte == 0), "nothing shows");

  // A toast slides in, then out over its exit, and frees what it made.
  settle(&mut shell);
  let nodes = runtime.node_count();
  let before = shell.platform().stats().commits;
  popups.set(vec![notification(1, "Hello")]);
  run_until(&mut shell, "the toast", |platform| {
    toast_count(platform, toasts) == 1
  });
  settle(&mut shell);
  let slid = shell.platform().stats().commits - before;
  assert!(slid >= 2, "it slid in over {slid} frames");
  let shot = shell.platform().snapshot(toasts).expect("the toasts draw");
  // 6 logical pixels into the toast, at scale 2.
  let at = (12 * shot.width as usize + 12) * 4;
  assert_eq!(
    &shot.rgba[at..at + 4],
    &[0x31, 0x32, 0x44, 0xff],
    "in place"
  );
  let left = Instant::now();
  let before = shell.platform().stats().commits;
  popups.set(Vec::new());
  run_until(&mut shell, "the toast to go", |platform| {
    toast_count(platform, toasts) == 0
  });
  let stayed = left.elapsed();
  let frames = shell.platform().stats().commits - before;
  assert!(
    stayed >= Duration::from_millis(250),
    "it left after {stayed:?}"
  );
  assert!(frames >= 2, "it slid out over {frames} frames");
  settle(&mut shell);
  assert_eq!(runtime.node_count(), nodes, "the toast freed what it made");
  let empty = shell.platform().snapshot(toasts).expect("the toasts draw");
  assert!(empty.rgba.iter().all(|byte| *byte == 0), "nothing shows");
}

/// The motion example's OSD card color, from examples/motion.rs.
const OSD_CARD: [u8; 3] = [0x31, 0x32, 0x44];

/// The motion example's accent color, which fills the OSD's volume bar.
const ACCENT: [u8; 3] = [0x89, 0xb4, 0xfa];

/// Whether a screenshot at `scale` shows the motion example's OSD with a
/// volume, so not "no audio", and its first toast in place: a point in
/// the volume bar's fill at 25% and one 6 pixels into the toast.
fn motion_settled(shot: &Image, scale: f32) -> bool {
  let at = |x: f32, y: f32| rgb(shot, x as u32, y as u32);
  let (width, height) = (shot.width as f32, shot.height as f32);
  at(width / 2.0 - 50.0 * scale, height - 37.0 * scale) == ACCENT
    && at(width - 342.0 * scale, 42.0 * scale) == OSD_CARD
}

/// Whether the motion example's OSD card shows at the bottom middle of a
/// screenshot at scale 1.
fn osd_shows(shot: &Image) -> bool {
  let middle = shot.width / 2;
  (middle - 140..middle + 140).any(|x| rgb(shot, x, shot.height - 48) == OSD_CARD)
}

/// Phase 14's exit check: the motion example, on a private audio server
/// and session bus, matches its goldens at all five scales with its OSD
/// pinned up and a toast shown; a volume change shows the OSD until 1.5 s
/// after it; a program run over IPC turns the spinner until it ends; a
/// notification shows as a toast and goes when it expires; and then the
/// shell sleeps for a minute.
#[test]
#[ignore = "needs headless Sway and pipewire"]
fn the_motion_example_slides_spins_and_sleeps() {
  let desktop = Desktop::new("motion");
  desktop
    .server
    .pactl(&["set-sink-volume", "@DEFAULT_SINK@", "50%"]);
  for scale in ["1", "1.25", "1.5", "1.75", "2"] {
    let sway = Sway::start();
    sway.msg(&["output", "HEADLESS-1", "mode", MOTION_MODE, "scale", scale]);
    let shell = desktop.run(&sway, "motion");
    shell.wait_for(FIRST_FRAME);
    steady_shot(&sway, "HEADLESS-1");
    // Settled states only: a toast that never expires, the OSD held up.
    desktop.notify("Hello", 0);
    assert_eq!(ipc_call(&sway, "osd", "pin"), "{\"ok\":\"\"}\n");
    // Both replies come before the shell draws, so wait to see both.
    let factor: f32 = scale.parse().expect("a scale");
    wait_for_shot(&sway, "HEADLESS-1", "the toast and the OSD", |shot| {
      motion_settled(shot, factor)
    });
    let shot = steady_shot(&sway, "HEADLESS-1");
    check_golden(&format!("motion@{scale}x"), &shot, shot.height);
  }

  let sway = Sway::start();
  sway.msg(&["output", "HEADLESS-1", "mode", MOTION_MODE, "scale", "1"]);
  // A headless seat has no pointer until a program gives it one.
  let mut pointer = VirtualPointer::new(&sway);
  let shell = desktop.run(&sway, "motion");
  shell.wait_for(FIRST_FRAME);
  let idle = steady_shot(&sway, "HEADLESS-1");
  assert!(!osd_shows(&idle), "no OSD at startup");

  let changed = Instant::now();
  desktop
    .server
    .pactl(&["set-sink-volume", "@DEFAULT_SINK@", "60%"]);
  wait_for_shot(&sway, "HEADLESS-1", "the OSD", osd_shows);
  wait_for_shot(&sway, "HEADLESS-1", "the OSD to hide", |shot| {
    !osd_shows(shot)
  });
  let hidden = changed.elapsed();
  assert!(
    hidden >= Duration::from_millis(1500),
    "hid after {hidden:?}"
  );
  eprintln!("the OSD was gone {hidden:?} after the volume changed");
  assert!(
    steady_shot(&sway, "HEADLESS-1").rgba == idle.rgba,
    "all gone"
  );

  assert_eq!(
    ipc_call_with(&sway, "motion", "run", &["sleep", "2"]),
    "{\"ok\":\"\"}\n"
  );
  wait_for_shot(&sway, "HEADLESS-1", "the spinner", |shot| {
    shot.rgba != idle.rgba
  });
  let one = sway.screenshot("HEADLESS-1");
  std::thread::sleep(Duration::from_millis(150));
  assert!(sway.screenshot("HEADLESS-1").rgba != one.rgba, "it turns");
  assert!(
    steady_shot(&sway, "HEADLESS-1").rgba == idle.rgba,
    "it stopped once the program ended"
  );

  // Inside the toast: 8 in from the right edge, 36 down.
  let inside = (1680 - 8 - 340 + 6, 36 + 6);
  desktop.notify("Bye", 1500);
  wait_for_shot(&sway, "HEADLESS-1", "the toast", |shot| {
    rgb(shot, inside.0, inside.1) == OSD_CARD
  });
  wait_for_shot(&sway, "HEADLESS-1", "the toast to go", |shot| {
    shot.rgba == idle.rgba
  });

  // One that never expires goes when clicked.
  desktop.notify("Click me", 0);
  wait_for_shot(&sway, "HEADLESS-1", "the toast to click", |shot| {
    rgb(shot, inside.0, inside.1) == OSD_CARD
  });
  pointer.move_to(1680 - 8 - 170, 36 + 20, (1680, 1050));
  pointer.click();
  wait_for_shot(&sway, "HEADLESS-1", "the clicked toast to go", |shot| {
    shot.rgba == idle.rgba
  });

  // Asleep: no wakeups for ten seconds.
  shell.wait_until_quiet();
  let wakeups = shell.wakeups_for(Duration::from_secs(10));
  assert!(wakeups.is_empty(), "woke while idle: {wakeups:?}");
}

/// The date the control example's calendar is pinned to in its tests, a
/// Monday in a month that starts on a Sunday, so the first week is all
/// blanks but one.
const CONTROL_TODAY: &str = "2026-11-16";

/// The control example's slider handle color, from examples/control.rs.
const HANDLE: [u8; 3] = [0xcd, 0xd6, 0xf4];

/// The middle of the control example's slider handle in a screenshot at
/// scale 1: the middle of the longest run of its color in the panel's
/// top part. Glyphs never draw 10 pixels of one color in a row.
fn slider_handle(shot: &Image) -> Option<(u32, u32)> {
  let left = shot.width - 8 - control::WIDTH;
  let mut best: Option<(u32, u32, u32)> = None;
  for y in 8..120 {
    let mut start = left;
    for x in left..=shot.width - 8 {
      if x < shot.width - 8 && rgb(shot, x, y) == HANDLE {
        continue;
      }
      let run = x - start;
      if run >= 10 && best.is_none_or(|(_, _, longest)| run > longest) {
        best = Some(((start + x) / 2, y, run));
      }
      start = x + 1;
    }
  }
  best.map(|(x, y, _)| (x, y))
}

/// The default sink's volume in percent, as `pactl` says: its first
/// channel's.
fn pactl_volume(server: &PrivateServer) -> u32 {
  let out = server.pactl(&["get-sink-volume", "@DEFAULT_SINK@"]);
  out
    .split('%')
    .next()
    .and_then(|before| before.rsplit(' ').next())
    .and_then(|percent| percent.parse().ok())
    .unwrap_or_else(|| panic!("no volume in {out:?}"))
}

/// Waits until `pactl` says the default sink's volume is within a
/// percent of `percent`.
fn wait_for_volume(server: &PrivateServer, percent: u32) {
  let deadline = Instant::now() + TIMEOUT;
  loop {
    let now = pactl_volume(server);
    if now.abs_diff(percent) <= 1 {
      return;
    }
    assert!(
      Instant::now() < deadline,
      "the volume stayed at {now}%, not {percent}%"
    );
    std::thread::sleep(Duration::from_millis(50));
  }
}

/// The control center's day comes from a day clock, which wakes nothing
/// before midnight, and the date read from it goes with its context.
#[test]
#[ignore = "needs headless Sway"]
fn the_control_centers_day_sleeps_until_midnight_and_goes_with_its_context() {
  type Held = (Cx, Memo<crabshell::jiff::civil::Date>, usize);
  let sway = Sway::start();
  let runtime = Runtime::current();
  let held: Rc<std::cell::RefCell<Option<Held>>> = Rc::default();
  let into = Rc::clone(&held);
  let mut shell = Shell::new(sway.connect(), move |cx| {
    // The day clock is the root's, shared by every caller.
    cx.clock(Precision::Day);
    let nodes = Runtime::current().node_count();
    let child = cx.child();
    let today = control::today(&child);
    *into.borrow_mut() = Some((child, today, nodes));
  })
  .expect("the root closure runs");
  let (child, today, nodes) = held.borrow_mut().take().expect("the root closure ran");
  // Until the first frame, and the clock's system bus watch, which
  // starts a second after the clock, are done.
  let began = Instant::now();
  let settled = (0..50).any(|_| {
    let started = Instant::now();
    shell
      .dispatch(Some(Duration::from_millis(300)))
      .expect("the connection works");
    began.elapsed() > Duration::from_millis(1500) && started.elapsed() >= Duration::from_millis(290)
  });
  assert!(settled, "the loop never slept");
  assert_eq!(today.get_untracked(), crabshell::jiff::Zoned::now().date());
  let before = shell.platform().stats().iterations;
  let started = Instant::now();
  shell
    .dispatch(Some(Duration::from_secs(2)))
    .expect("the connection works");
  let slept = started.elapsed();
  assert!(slept >= Duration::from_millis(1950), "woke after {slept:?}");
  assert_eq!(shell.platform().stats().iterations, before + 1);
  child.owner().dispose();
  runtime.flush();
  assert_eq!(runtime.node_count(), nodes, "the date was freed");
}

/// The control example's highlight and panel colors, from
/// examples/control.rs.
const HIGHLIGHTED: [u8; 4] = [0x31, 0x32, 0x44, 0xff];
const PANEL_BACKGROUND: [u8; 4] = [0x1e, 0x1e, 0x2e, 0xff];

/// The notifications the in-process control panel lists, oldest first:
/// every other one without a body, so the rows differ in height.
fn twelve_notifications() -> Vec<Notification> {
  (1..=12)
    .map(|id| {
      let mut notification = notification(id, &format!("Message {id}"));
      if id % 2 == 0 {
        notification.body.clear();
      }
      notification
    })
    .collect()
}

/// The control panel's list and the rectangles of its rows built, in
/// the window's logical pixels, top first.
fn control_rows(platform: &Platform, id: WindowId) -> (Rect, Vec<Rect>) {
  let (list, rows) = control_rows_named(platform, id);
  (list, rows.into_iter().map(|(_, rect)| rect).collect())
}

/// [`control_rows`] with each row's first line, its summary.
fn control_rows_named(platform: &Platform, id: WindowId) -> (Rect, Vec<(String, Rect)>) {
  fn first_text(node: NodeView<'_>) -> Option<String> {
    if let Content::Text(text) = node.content() {
      return Some(text.runs().map(|run| run.text).collect());
    }
    node.children().find_map(first_text)
  }
  fn walk(node: NodeView<'_>, list: &mut Option<Rect>, rows: &mut Vec<(String, Rect)>) {
    if node.name() == "ListView" {
      *list = Some(node.rect());
    }
    if node.name() == "Button" && node.path().contains("/ListView") {
      rows.push((first_text(node).unwrap_or_default(), node.rect()));
    }
    for child in node.children() {
      walk(child, list, rows);
    }
  }
  let (_, window) = platform
    .windows()
    .find(|(held, _)| *held == id)
    .expect("the panel is held");
  let view = window.view();
  let (mut list, mut rows) = (None, Vec::new());
  walk(view.root(), &mut list, &mut rows);
  rows.sort_by(|a, b| a.1.y.total_cmp(&b.1.y));
  (list.expect("the panel has a list"), rows)
}

/// How far the control panel's list of [`twelve_notifications`] is
/// scrolled, from where its first row built is: newest first, the rows
/// are 36 pixels tall without a body and 46 with one.
fn control_offset(platform: &Platform, id: WindowId) -> f32 {
  let (list, rows) = control_rows_named(platform, id);
  let (summary, rect) = rows.first().expect("a row is built");
  let n: u32 = summary
    .strip_prefix("Message ")
    .and_then(|n| n.parse().ok())
    .unwrap_or_else(|| panic!("a row's summary is {summary:?}"));
  let index = 12 - n;
  let start = (index / 2) * 82 + (index % 2) * 36;
  list.y + start as f32 - rect.y
}

/// The pixel of a snapshot at scale 2 just inside the left of `row`,
/// halfway down: the highlight's color when it is behind the row.
fn left_of(shot: &crabshell_wayland::Snapshot, row: Rect) -> [u8; 4] {
  let (x, y) = ((row.x + 3.0) * 2.0, (row.y + row.height / 2.0) * 2.0);
  let at = (y as usize * shot.width as usize + x as usize) * 4;
  shot.rgba[at..at + 4].try_into().expect("four bytes")
}

/// Part of Phase 15's exit check, in this process with plain signals for
/// the services, at scale 2: the control panel's highlight slides to the
/// row the pointer is over, and its frames end; a touchpad fling on the
/// list runs on after the fingers lift and comes to rest; and then the
/// loop sleeps.
#[test]
#[ignore = "needs headless Sway"]
fn the_control_centers_highlight_follows_the_pointer_and_its_fling_rests() {
  let sway = Sway::start();
  sway.msg(&["output", "HEADLESS-1", "mode", CONTROL_MODE, "scale", "2"]);
  let mut pointer = VirtualPointer::new(&sway);
  let mut shell = Shell::new(sway.connect(), move |cx| {
    let sink = cx.signal(Some(sink_at(50)));
    let date = CONTROL_TODAY.parse().expect("a date");
    let today = cx.memo(move || date);
    let notifications = cx.signal(twelve_notifications());
    cx.per_output(move |cx, output| {
      control::panel(
        cx,
        output,
        sink.read_only(),
        today,
        notifications.read_only(),
      )
    });
  })
  .expect("the root closure runs");
  run_until(&mut shell, "the panel's first frame", |platform| {
    shown_on(platform, "HEADLESS-1").is_some()
  });
  settle(&mut shell);
  let id = window_named(shell.platform(), "control");
  let (list, rows) = control_rows(shell.platform(), id);
  eprintln!("the list is at {list:?}, its rows at {rows:?}");
  // Where the out-of-process check points.
  let bottom = (control::HEIGHT - control::PADDING) as f32;
  assert_eq!(list.y + list.height, bottom, "the list ends at the padding");
  assert!(
    rows[0].height < rows[1].height,
    "a row with a body is taller"
  );
  // Logical pixels at scale 2: half the mode.
  let layout = (CONTROL_LAYOUT.0 / 2, CONTROL_LAYOUT.1 / 2);
  let origin = (layout.0 - 8 - control::WIDTH, 8);
  let on_screen = |row: Rect| {
    let (x, y) = middle(row);
    (origin.0 + x, origin.1 + y)
  };

  // Over the first row, the highlight shows behind it.
  let (x, y) = on_screen(rows[0]);
  pointer.move_to(x, y, layout);
  run_until(&mut shell, "the highlight on the first row", |platform| {
    platform
      .snapshot(id)
      .is_some_and(|shot| left_of(&shot, rows[0]) == HIGHLIGHTED)
  });
  settle(&mut shell);
  // Over the third, it slides there over its transition, then stops.
  let before = shell.platform().stats().commits;
  let (x, y) = on_screen(rows[2]);
  pointer.move_to(x, y, layout);
  settle(&mut shell);
  let slid = shell.platform().stats().commits - before;
  // Where it starts and where it ends, however slowly a busy machine
  // draws; a jump draws once.
  assert!(slid >= 2, "it slid over {slid} frames");
  let shot = shell.platform().snapshot(id).expect("the panel draws");
  assert_eq!(left_of(&shot, rows[2]), HIGHLIGHTED, "on the third row");
  assert_eq!(left_of(&shot, rows[0]), PANEL_BACKGROUND, "off the first");
  sleeps(&mut shell);

  // The fifth row is cut off at the list's bottom. Over its strip that
  // shows, it is current, so the list scrolls it whole, as Qt's ListView
  // keeps its current item in view; the pointer is still over it, so
  // nothing scrolls further.
  let (list, _) = control_rows(shell.platform(), id);
  let (_, rows) = control_rows_named(shell.platform(), id);
  let (summary, clipped) = rows[4].clone();
  let bottom = list.y + list.height;
  assert!(
    clipped.y < bottom && clipped.y + clipped.height > bottom,
    "{summary} is cut off at {bottom}: {clipped:?}"
  );
  let strip = Rect {
    height: bottom - clipped.y,
    ..clipped
  };
  let (x, y) = on_screen(strip);
  pointer.move_to(x, y, layout);
  settle(&mut shell);
  let whole = clipped.y + clipped.height - bottom;
  assert_eq!(
    control_offset(shell.platform(), id),
    whole,
    "scrolled whole"
  );
  sleeps(&mut shell);
  assert_eq!(
    control_offset(shell.platform(), id),
    whole,
    "and no further"
  );
  let (_, rows) = control_rows_named(shell.platform(), id);
  let (_, now) = rows
    .into_iter()
    .find(|(name, _)| *name == summary)
    .expect("the row is still built");
  assert_eq!(now.y + now.height, bottom, "{summary} ends at the bottom");
  let shot = shell.platform().snapshot(id).expect("the panel draws");
  assert_eq!(left_of(&shot, now), HIGHLIGHTED, "still highlighted");

  // Five 10-pixel moves 10 ms apart lift at about 1000 pixels a second.
  // Each event carries the time it was sent, so the shell, which runs on
  // this thread, reads them all after the lift: drawing between them
  // would space them by a debug build's frame time.
  let before = shell.platform().stats();
  let resting = shell.platform().snapshot(id).expect("the panel draws");
  pointer.fling(5, 10.0);
  assert_eq!(control_offset(shell.platform(), id), whole, "not read yet");
  settle(&mut shell);
  let after = shell.platform().stats();
  assert!(!crabshell_ui::animating(), "at rest");
  let rested = shell.platform().snapshot(id).expect("the panel draws");
  assert!(rested.rgba != resting.rgba, "the list moved");
  // The fingers moved it 50 pixels; the fling took it on from there.
  let offset = control_offset(shell.platform(), id);
  assert!(offset > whole + 100.0, "it flung on to {offset}");
  let frames = after.commits - before.commits;
  eprintln!(
    "the fling drew {frames} frames at scale 2, in {:.3} ms each",
    (after.drawing - before.drawing).as_secs_f64() * 1000.0 / frames as f64
  );
  sleeps(&mut shell);
}

/// Asserts that one dispatch sleeps a whole 2 s: nothing wakes the loop.
pub(super) fn sleeps(shell: &mut Shell) {
  let before = shell.platform().stats().iterations;
  let started = Instant::now();
  shell
    .dispatch(Some(Duration::from_secs(2)))
    .expect("the connection works");
  let slept = started.elapsed();
  assert!(slept >= Duration::from_millis(1950), "woke after {slept:?}");
  assert_eq!(shell.platform().stats().iterations, before + 1);
}

/// The control example's output: 3360 by 2100 is a whole number of
/// logical pixels at every scale from 1 to 2 in quarters, and tall
/// enough for the panel at 2.
pub(super) const CONTROL_MODE: &str = "3360x2100";

/// Its logical size at scale 1, as the virtual pointer takes it.
pub(super) const CONTROL_LAYOUT: (u32, u32) = (3360, 2100);

/// The middle of the control example's notification list at scale 1, in
/// the output: the list ends at the panel's padding, which the in-process
/// test checks.
fn control_list_middle() -> (u32, u32) {
  let x = CONTROL_LAYOUT.0 - 8 - control::WIDTH / 2;
  let y = 8 + control::HEIGHT - control::PADDING - control::LIST_HEIGHT / 2;
  (x, y)
}

/// The bottom row of the control example's scroll bar thumb in a
/// screenshot at scale 1: the lowest of its color in the bar's column,
/// beside the list.
fn thumb_bottom(shot: &Image) -> u32 {
  let x = CONTROL_LAYOUT.0 - 8 - control::PADDING - 3;
  let end = 8 + control::HEIGHT - control::PADDING;
  (end - control::LIST_HEIGHT..end)
    .filter(|&y| rgb(shot, x, y) == [0x45, 0x47, 0x5a])
    .max()
    .expect("the scroll bar shows")
}

/// Sends the control example ten notifications, every other one without
/// a body, so its rows differ in height and its list scrolls.
fn notify_ten(desktop: &Desktop) {
  for n in 1..=10 {
    let body = if n % 2 == 0 {
      ""
    } else {
      "from the exit check"
    };
    desktop.notify_with(&format!("Message {n}"), body, 0);
  }
}

/// Phase 15's exit check: the control example, on a private audio server
/// and session bus with its date pinned and ten notifications, matches
/// its goldens at all five scales; a virtual pointer drags its slider,
/// and the sink's volume follows until `pactl` agrees; a touchpad fling
/// on its list runs on after the fingers lift and comes to rest; and then
/// the shell wakes nothing for a minute.
#[test]
#[ignore = "needs headless Sway and pipewire"]
fn the_control_center_sets_the_volume_flings_its_list_and_sleeps() {
  let mut desktop = Desktop::new("control");
  desktop
    .env
    .push(("CONTROL_TODAY", CONTROL_TODAY.to_owned()));
  desktop
    .server
    .pactl(&["set-sink-volume", "@DEFAULT_SINK@", "50%"]);
  for scale in ["1", "1.25", "1.5", "1.75", "2"] {
    let sway = Sway::start();
    sway.msg(&["output", "HEADLESS-1", "mode", CONTROL_MODE, "scale", scale]);
    let shell = desktop.run(&sway, "control");
    shell.wait_until_connected(&desktop.server);
    shell.wait_for(FIRST_FRAME);
    notify_ten(&desktop);
    let factor: f32 = scale.parse().expect("a scale");
    // The volume shows once the server answers; until then, no handle.
    wait_for_shot(&sway, "HEADLESS-1", "the volume", |shot| {
      let x = shot.width as f32 - (8 + control::WIDTH / 2) as f32 * factor;
      (0..(120.0 * factor) as u32).any(|y| rgb(shot, x as u32, y) == HANDLE)
    });
    let shot = steady_shot(&sway, "HEADLESS-1");
    check_golden(&format!("control@{scale}x"), &shot, shot.height);

    // A pointer over the list's first row makes it current, and its
    // highlight shows behind it once it rests.
    let mut pointer = VirtualPointer::new(&sway);
    let layout = (
      (CONTROL_LAYOUT.0 as f32 / factor) as u32,
      (CONTROL_LAYOUT.1 as f32 / factor) as u32,
    );
    let left = layout.0 - 8 - control::WIDTH + control::PADDING;
    let top = 8 + control::HEIGHT - control::PADDING - control::LIST_HEIGHT;
    pointer.move_to(left + control::WIDTH / 2, top + 18, layout);
    wait_for_shot(&sway, "HEADLESS-1", "the highlight", |shot| {
      let at = |n: u32| (n as f32 * factor) as u32;
      rgb(shot, at(left + 3), at(top + 18)) == HIGHLIGHTED[..3]
    });
    let shot = steady_shot(&sway, "HEADLESS-1");
    check_golden(&format!("control-hover@{scale}x"), &shot, shot.height);
  }

  let sway = Sway::start();
  sway.msg(&["output", "HEADLESS-1", "mode", CONTROL_MODE, "scale", "1"]);
  let mut pointer = VirtualPointer::new(&sway);
  let shell = desktop.run(&sway, "control");
  shell.wait_until_connected(&desktop.server);
  shell.wait_for(FIRST_FRAME);
  notify_ten(&desktop);
  wait_for_shot(&sway, "HEADLESS-1", "the handle", |shot| {
    slider_handle(shot).is_some()
  });
  let (x, y) = slider_handle(&steady_shot(&sway, "HEADLESS-1")).expect("the handle shows");
  // The handle's middle runs from half a handle in to half a handle
  // short of the track's end.
  let track = (CONTROL_LAYOUT.0 - 8 - control::WIDTH + control::PADDING) as f32;
  let at = |percent: f32| {
    let travel = control::TRACK_WIDTH - control::HANDLE;
    (track + control::HANDLE / 2.0 + travel * percent / 100.0).round() as u32
  };
  assert!(x.abs_diff(at(50.0)) <= 1, "the handle is at {x}, not 50%");
  pointer.move_to(x, y, CONTROL_LAYOUT);
  pointer.press(VirtualPointer::LEFT);
  pointer.move_to(at(60.0), y, CONTROL_LAYOUT);
  wait_for_volume(&desktop.server, 60);
  // Off the track, it follows along it.
  pointer.move_to(at(75.0), y + 40, CONTROL_LAYOUT);
  wait_for_volume(&desktop.server, 75);
  pointer.release(VirtualPointer::LEFT);
  // Asleep, not between two slow frames that look alike.
  shell.wait_until_quiet();
  steady_shot(&sway, "HEADLESS-1");
  let volume = pactl_volume(&desktop.server);
  assert!(volume.abs_diff(75) <= 1, "pactl says {volume}%");
  eprintln!("pactl says {volume}% after the drag to 75%");
  let (x, _) = slider_handle(&steady_shot(&sway, "HEADLESS-1")).expect("the handle shows");
  assert!(x.abs_diff(at(75.0)) <= 1, "the handle rests at {x}");
  // A tap's press and release arrive together, as a touchpad sends them.
  pointer.move_to(at(40.0), y, CONTROL_LAYOUT);
  pointer.click();
  wait_for_volume(&desktop.server, 40);

  // Five 10-pixel moves 10 ms apart lift at about 1000 pixels a second.
  let (x, y) = control_list_middle();
  pointer.move_to(x, y, CONTROL_LAYOUT);
  let before = steady_shot(&sway, "HEADLESS-1");
  pointer.fling(5, 10.0);
  shell.wait_until_quiet();
  let rest = steady_shot(&sway, "HEADLESS-1");
  assert!(rest.rgba != before.rgba, "the list scrolled");
  // Ten rows, 5 × 46 + 5 × 36 tall in a list 180 tall, scroll 230
  // pixels. The fingers moved it 50; only the fling after
  // their lift takes it to the end, where it springs back and rests.
  let bottom = thumb_bottom(&rest);
  let end = 8 + control::HEIGHT - control::PADDING;
  assert!(
    bottom + 2 >= end,
    "the scroll bar rests at {bottom}, not {end}"
  );

  // Asleep: no wakeups for ten seconds.
  shell.wait_until_quiet();
  let wakeups = shell.wakeups_for(Duration::from_secs(10));
  assert!(wakeups.is_empty(), "woke while idle: {wakeups:?}");
}
