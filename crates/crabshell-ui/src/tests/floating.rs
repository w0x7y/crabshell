//! Floating windows: settings, closing, hiding and what widgets ask.

use super::{Counter, Harness, capture_logs};
use crate::{
  Button, CursorShape, Edge, FloatingConfig, FloatingWindow, Icon, Point, PointerButton, Row, Size,
  Spacer, Style, Text, Window, WindowRequest,
};
use crate::{Key, KeyEvent, Modifiers};

fn shown(window: &Window) -> FloatingConfig {
  window.floating_config().expect("a floating window")
}

/// Builds `floating`, runs its bindings and lays it out at 200 by 100.
fn build(h: &mut Harness, floating: FloatingWindow) -> Window {
  let window = Window::floating(&h.cx, floating);
  window.set_size(Size::new(200.0, 100.0));
  h.frame(&window);
  window
}

#[test]
fn settings_reach_the_config_and_changes_are_reported() {
  let mut h = Harness::new();
  let big = h.cx.signal(false);
  let window = build(
    &mut h,
    FloatingWindow::new()
      .title("About")
      .width(move || if big.get() { 600 } else { 320 })
      .height(200)
      .min_size((100, 50))
      .max_size((800, 0))
      .fullscreen(move || big.get()),
  );
  assert!(window.take_surface_changed());
  assert_eq!(
    shown(&window),
    FloatingConfig {
      title: String::from("About"),
      width: 320,
      height: 200,
      min_size: (100, 50),
      max_size: (800, 0),
      maximized: false,
      fullscreen: false,
      shown: true,
      title_bar: false,
      app_id: String::from("crabshell"),
      fits: (false, false),
    }
  );
  big.set(true);
  h.frame(&window);
  assert!(window.take_surface_changed());
  assert_eq!(
    (shown(&window).width, shown(&window).fullscreen),
    (600, true)
  );
  // A panel has none.
  let panel = h.window(h.panel(), 200.0, 30.0);
  assert_eq!(panel.floating_config(), None);
}

#[test]
fn closing_runs_on_close_or_hides_until_visible_turns_false() {
  let mut h = Harness::new();
  let open = h.cx.signal(true);
  let handled = build(
    &mut h,
    FloatingWindow::new()
      .visible(move || open.get())
      .on_close(move |_| open.set(false)),
  );
  handled.request_close();
  h.frame(&handled);
  assert!(!shown(&handled).shown, "on_close hid it");

  let open = h.cx.signal(true);
  let plain = build(&mut h, FloatingWindow::new().visible(move || open.get()));
  plain.take_surface_changed();
  plain.request_close();
  assert!(plain.take_surface_changed());
  assert!(!shown(&plain).shown, "closed without on_close");
  open.set(false);
  h.frame(&plain);
  open.set(true);
  h.frame(&plain);
  assert!(shown(&plain).shown, "shown again");
}

#[test]
fn a_panicking_on_close_is_logged_with_its_path() {
  let mut h = Harness::new();
  let window = build(
    &mut h,
    FloatingWindow::new().on_close(|_| panic!("close failure")),
  );
  let logs = capture_logs(|| window.request_close());
  assert!(
    logs.contains("handler FloatingWindow.on_close panicked and is disabled"),
    "{logs}"
  );
}

#[test]
fn widgets_ask_the_window_to_move_resize_and_minimize() {
  let mut h = Harness::new();
  let clicks = Counter::default();
  let c = clicks.clone();
  let window = build(
    &mut h,
    FloatingWindow::new().child(Button::new(Icon::new("x").size(20)).on_press(move |cx| {
      c.hit();
      cx.start_move();
      cx.start_resize(Edge::Bottom | Edge::Right);
      cx.minimize();
    })),
  );
  window.pointer_motion(Point::new(100.0, 50.0));
  // On the press itself, before any release.
  window.pointer_button(PointerButton::Left, true);
  assert_eq!(clicks.get(), 1);
  window.pointer_button(PointerButton::Left, false);
  assert_eq!(clicks.get(), 1, "not again on release");
  assert_eq!(
    window.take_requests(),
    [
      WindowRequest::Move,
      WindowRequest::Resize(Edge::Bottom | Edge::Right),
      WindowRequest::Minimize
    ]
  );
  assert!(window.take_requests().is_empty());
}

#[test]
fn a_panel_logs_window_requests_and_ignores_them() {
  let mut h = Harness::new();
  let row = crate::Row::new().child(Button::new(Text::new("x")).on_click(|cx| cx.start_move()));
  let window = h.window(h.panel().child(row), 200.0, 30.0);
  let logs = capture_logs(|| {
    window.pointer_motion(Point::new(2.0, 10.0));
    window.pointer_button(PointerButton::Left, true);
    window.pointer_button(PointerButton::Left, false);
  });
  assert!(logs.contains("works only in a floating window"), "{logs}");
  assert!(window.take_requests().is_empty());
}

#[test]
fn dropping_a_floating_window_frees_what_it_made() {
  let mut h = Harness::new();
  let before = h.runtime.node_count();
  let window = build(
    &mut h,
    FloatingWindow::new()
      .on_close(|_| {})
      .title_bar(Text::new("title"))
      .child(Text::new("x")),
  );
  drop(window);
  assert_eq!(h.runtime.node_count(), before);
}

#[test]
fn a_floating_window_takes_a_blur_region_too() {
  let mut h = Harness::new();
  let frosted = h.cx.signal(false);
  let window = build(
    &mut h,
    FloatingWindow::new().blur(move || frosted.get().then(|| crate::Region::rect(0, 0, 50, 50))),
  );
  assert_eq!(window.blur(), None);
  window.take_surface_changed();
  frosted.set(true);
  h.frame(&window);
  assert!(window.take_surface_changed());
  assert_eq!(window.blur(), Some(crate::Region::rect(0, 0, 50, 50)));
}

#[test]
fn a_floating_window_takes_a_mask_too() {
  let mut h = Harness::new();
  let masked = h.cx.signal(true);
  let window = build(
    &mut h,
    FloatingWindow::new().mask(move || masked.get().then(|| crate::Region::rect(0, 0, 50, 50))),
  );
  assert!(window.take_surface_changed());
  assert_eq!(
    window.surface().mask,
    Some(crate::Region::rect(0, 0, 50, 50))
  );
  masked.set(false);
  h.frame(&window);
  assert!(window.take_surface_changed());
  assert_eq!(window.surface().mask, None);

  // A mask that panics is logged with its path, and the window goes on.
  let title = h.cx.signal(String::from("one"));
  let logs = capture_logs(|| {
    let floating = FloatingWindow::new()
      .title(move || title.get())
      .mask(|| -> Option<crate::Region> { panic!("no mask") });
    let window = build(&mut h, floating);
    title.set(String::from("two"));
    h.frame(&window);
    assert_eq!(window.surface().mask, None);
    assert_eq!(shown(&window).title, "two");
  });
  assert!(
    logs.contains("FloatingWindow.mask panicked and is disabled"),
    "{logs}"
  );
}

#[test]
fn a_floating_window_can_inhibit_idle_too() {
  let mut h = Harness::new();
  let window = build(&mut h, FloatingWindow::new().inhibit_idle(true));
  assert!(window.inhibits_idle());
}

#[test]
fn a_floating_window_can_inhibit_shortcuts_and_grab_focus_too() {
  let mut h = Harness::new();
  let inhibited = h.cx.signal(false);
  let grabbed = h.cx.signal(false);
  let window = build(
    &mut h,
    FloatingWindow::new()
      .inhibit_shortcuts(true)
      .shortcuts_inhibited(inhibited)
      .focus_grab(grabbed),
  );
  assert!(window.inhibits_shortcuts());
  assert_eq!(window.shortcuts_inhibited(), Some(inhibited));
  assert_eq!(window.focus_grab(), Some(grabbed));
}

#[test]
fn a_floating_window_takes_a_compositor_opacity_and_visible_mask_too() {
  let mut h = Harness::new();
  let faded = h.cx.signal(false);
  let window = build(
    &mut h,
    FloatingWindow::new()
      .compositor_opacity(move || if faded.get() { 0.5 } else { 1.0 })
      .visible_mask(move || faded.get().then(|| crate::Region::rect(0, 0, 50, 50))),
  );
  assert_eq!(
    (window.compositor_opacity(), window.visible_mask()),
    (1.0, None)
  );
  window.take_surface_changed();
  faded.set(true);
  h.frame(&window);
  assert!(window.take_surface_changed());
  assert_eq!(window.compositor_opacity(), 0.5);
  assert_eq!(
    window.visible_mask(),
    Some(crate::Region::rect(0, 0, 50, 50))
  );

  let logs = capture_logs(|| {
    let floating = FloatingWindow::new()
      .compositor_opacity(|| -> f32 { panic!("no opacity") })
      .visible_mask(|| -> Option<crate::Region> { panic!("no mask") });
    assert_eq!(build(&mut h, floating).compositor_opacity(), 1.0);
  });
  for name in ["compositor_opacity", "visible_mask"] {
    assert!(
      logs.contains(&format!("FloatingWindow.{name} panicked and is disabled")),
      "{logs}"
    );
  }
}

/// A 20-pixel title bar: the title, then an X at 180..200 that runs `x`.
fn title_bar(x: impl Fn(&crate::Cx) + 'static) -> Row {
  const SQUARE: Style = Style::new().width(20.0).height(20.0);
  Row::new()
    .child(Text::new("Notepad"))
    .child(Spacer::new())
    .child(Button::new(Text::new("X")).style(SQUARE).on_click(x))
}

fn click(window: &Window, x: f32, y: f32) {
  window.pointer_motion(Point::new(x, y));
  window.pointer_button(PointerButton::Left, true);
  window.pointer_button(PointerButton::Left, false);
}

#[test]
fn a_title_bar_press_starts_a_move_and_its_x_closes_the_window() {
  let mut h = Harness::new();
  let open = h.cx.signal(true);
  let window = build(
    &mut h,
    FloatingWindow::new()
      .visible(move || open.get())
      .on_close(move |_| open.set(false))
      .title_bar(title_bar(|cx| cx.close_window()))
      .child(Text::new("body")),
  );
  assert!(shown(&window).title_bar, "it asks for no server title bar");
  // Pressing the title moves the window; the press alone asks.
  window.pointer_motion(Point::new(10.0, 10.0));
  assert_eq!(
    window.cursor(),
    CursorShape::Default,
    "an arrow, not a hand"
  );
  window.pointer_button(PointerButton::Left, true);
  assert_eq!(window.take_requests(), [WindowRequest::Move]);
  window.pointer_button(PointerButton::Left, false);
  // The body below the bar doesn't.
  click(&window, 10.0, 40.0);
  assert!(window.take_requests().is_empty());
  // The X takes its own press, so it closes without a move.
  click(&window, 190.0, 10.0);
  assert!(window.take_requests().is_empty());
  h.frame(&window);
  assert!(!shown(&window).shown, "on_close hid it");

  // Without an on_close, the X hides it as the compositor's close does.
  let plain = build(
    &mut h,
    FloatingWindow::new().title_bar(title_bar(|cx| cx.close_window())),
  );
  click(&plain, 190.0, 10.0);
  assert!(!shown(&plain).shown);
}

#[test]
fn a_panic_behind_the_x_is_logged_and_the_title_bar_still_moves() {
  let mut h = Harness::new();
  let window = build(
    &mut h,
    FloatingWindow::new()
      .on_close(|_| panic!("close failure"))
      .title_bar(title_bar(|cx| cx.close_window())),
  );
  let logs = capture_logs(|| click(&window, 190.0, 10.0));
  assert!(
    logs.contains("handler FloatingWindow.on_close panicked and is disabled"),
    "{logs}"
  );
  let window = build(
    &mut h,
    FloatingWindow::new().title_bar(title_bar(|_| panic!("x failure"))),
  );
  let logs = capture_logs(|| click(&window, 190.0, 10.0));
  assert!(
    logs
      .contains("handler FloatingWindow/Column/Button[0]/Stack/Row[0]/Button[2].on_click panicked"),
    "{logs}"
  );
  window.pointer_motion(Point::new(10.0, 10.0));
  window.pointer_button(PointerButton::Left, true);
  assert_eq!(window.take_requests(), [WindowRequest::Move]);
  assert!(shown(&window).shown);
}

#[test]
fn close_window_outside_a_floating_window_is_logged() {
  let mut h = Harness::new();
  let row = Row::new().child(Button::new(Text::new("x")).on_click(|cx| cx.close_window()));
  let window = h.window(h.panel().child(row), 200.0, 30.0);
  let logs = capture_logs(|| click(&window, 2.0, 10.0));
  assert!(
    logs.contains("close_window works only in a floating window"),
    "{logs}"
  );
}

#[test]
fn the_app_id_defaults_to_crabshells_and_follows_its_binding() {
  let mut h = Harness::new();
  let plain = build(&mut h, FloatingWindow::new());
  assert_eq!(shown(&plain).app_id, "crabshell");
  let dialog = h.cx.signal(false);
  let window = build(
    &mut h,
    FloatingWindow::new().app_id(move || {
      if dialog.get() {
        "shell.dialog".to_owned()
      } else {
        "shell.notes".to_owned()
      }
    }),
  );
  assert_eq!(shown(&window).app_id, "shell.notes");
  window.take_surface_changed();
  dialog.set(true);
  h.frame(&window);
  assert!(window.take_surface_changed());
  assert_eq!(shown(&window).app_id, "shell.dialog");
}

fn key(key: Key) -> KeyEvent {
  KeyEvent {
    key,
    text: None,
    modifiers: Modifiers::default(),
    repeat: false,
  }
}

#[test]
fn escape_reaches_a_floating_windows_on_key_and_releases_its_on_key_release() {
  let mut h = Harness::new();
  let open = h.cx.signal(true);
  let released = h.cx.signal(Vec::new());
  let window = build(
    &mut h,
    FloatingWindow::new()
      .visible(move || open.get())
      .on_close(move |_| open.set(false))
      .on_key(|cx, event| {
        let escape = event.key == Key::Escape;
        if escape {
          cx.close_window();
        }
        escape
      })
      .on_key_release(move |_, event| released.update(|keys| keys.push(event.key.clone())))
      .child(Button::new(Text::new("OK"))),
  );
  window.keyboard_enter();
  window.key(&key(Key::Character('a')));
  assert!(open.get_untracked(), "only Escape closes");
  window.key_release(&key(Key::Character('a')));
  window.key(&key(Key::Escape));
  h.frame(&window);
  assert!(!open.get_untracked(), "Escape closed it");
  assert_eq!(released.get_untracked(), [Key::Character('a')]);
}

#[test]
fn focused_follows_the_keyboard_and_turns_false_when_hidden() {
  let mut h = Harness::new();
  let focused = h.cx.signal(false);
  let window = build(
    &mut h,
    FloatingWindow::new()
      .focused(focused)
      .child(Button::new(Text::new("OK"))),
  );
  assert!(!focused.get_untracked());
  window.keyboard_enter();
  assert!(focused.get_untracked(), "the keyboard came in");
  window.keyboard_leave();
  assert!(!focused.get_untracked(), "the keyboard went elsewhere");
  // Written only on a change: a second leave leaves a value set from
  // outside alone.
  focused.set(true);
  window.keyboard_leave();
  assert!(focused.get_untracked());
  focused.set(false);
  // Hiding drops the surface, and the compositor tells no leave for it.
  window.keyboard_enter();
  window.unmapped();
  assert!(!focused.get_untracked(), "hidden, it has no keyboard");
}

#[test]
fn panicking_floating_key_handlers_are_logged_with_their_path() {
  let mut h = Harness::new();
  let window = build(
    &mut h,
    FloatingWindow::new()
      .on_key(|_, _| panic!("key failure"))
      .on_key_release(|_, _| panic!("release failure"))
      .child(Button::new(Text::new("OK"))),
  );
  window.keyboard_enter();
  let logs = capture_logs(|| {
    window.key(&key(Key::Tab));
    window.key_release(&key(Key::Tab));
  });
  for name in ["on_key", "on_key_release"] {
    assert!(
      logs.contains(&format!(
        "handler FloatingWindow.{name} panicked and is disabled"
      )),
      "{logs}"
    );
  }
  // The window keeps running: Tab still moves the focus.
  window.key(&key(Key::Tab));
  assert!(window.focused().is_some());
}

#[test]
fn fit_content_sizes_the_window_from_its_content_and_pins_its_limits() {
  let mut h = Harness::new();
  let wide = h.cx.signal(false);
  let fit = h.cx.signal(true);
  let body = move || {
    let width = if wide.get() { 150.0 } else { 120.0 };
    Style::new().width(width).height(40.0)
  };
  let window = build(
    &mut h,
    FloatingWindow::new()
      .fit_content(move || fit.get())
      .min_size((10, 10))
      .title_bar(Row::new().style(Style::new().height(20.0)))
      .child(Row::new().style(body)),
  );
  let config = shown(&window);
  assert_eq!((config.width, config.height), (120, 60), "the bar's 20 too");
  assert_eq!((config.min_size, config.max_size), ((120, 60), (120, 60)));
  assert_eq!(config.fits, (true, true));
  assert_eq!(window.size(), Size::new(120.0, 60.0));

  window.take_surface_changed();
  wide.set(true);
  h.frame(&window);
  assert!(window.take_surface_changed(), "the content grew");
  assert_eq!(
    (shown(&window).width, shown(&window).max_size),
    (150, (150, 60))
  );

  // Turned off, it asks for the default size and its own limits again.
  fit.set(false);
  h.frame(&window);
  let config = shown(&window);
  assert_eq!((config.width, config.height), FloatingWindow::DEFAULT_SIZE);
  assert_eq!(
    (config.min_size, config.max_size, config.fits),
    ((10, 10), (0, 0), (false, false))
  );
}

#[test]
fn fit_content_fits_only_the_unset_sides_and_not_a_maximized_window() {
  let mut h = Harness::new();
  let maximized = h.cx.signal(false);
  let window = build(
    &mut h,
    FloatingWindow::new()
      .fit_content(true)
      .width(300)
      .max_size((500, 0))
      .maximized(move || maximized.get())
      .child(Row::new().style(Style::new().width(120.0).height(40.0))),
  );
  let config = shown(&window);
  assert_eq!(
    (config.width, config.height, config.fits),
    (300, 40, (false, true))
  );
  assert_eq!((config.min_size, config.max_size), ((0, 40), (500, 40)));

  maximized.set(true);
  h.frame(&window);
  let config = shown(&window);
  assert_eq!(
    (config.height, config.fits, config.max_size),
    (300, (false, false), (500, 0))
  );
}

#[test]
fn panicking_app_id_and_fit_content_bindings_are_logged_and_the_window_stays() {
  let mut h = Harness::new();
  let logs = capture_logs(|| {
    let floating = FloatingWindow::new()
      .app_id(|| -> String { panic!("no id") })
      .fit_content(|| -> bool { panic!("no fit") })
      .child(Row::new().style(Style::new().width(120.0).height(40.0)));
    let window = build(&mut h, floating);
    // The defaults stand: the shared app id and the default size.
    let config = shown(&window);
    assert_eq!(config.app_id, "crabshell");
    assert_eq!((config.width, config.height), FloatingWindow::DEFAULT_SIZE);
  });
  for name in ["app_id", "fit_content"] {
    assert!(
      logs.contains(&format!("FloatingWindow.{name} panicked and is disabled")),
      "{logs}"
    );
  }
}
