//! The platform on a real compositor: headless Sway, one per test.
//!
//! They need `sway`, `swaymsg` and `grim`, and `labwc` for the one test
//! on another wlroots compositor, so they are ignored by default. Run them without the session's `SWAYSOCK`, which
//! `Sway::start()` refuses:
//!
//! ```text
//! env -u SWAYSOCK cargo test -p crabshell-wayland --test headless -- --ignored --test-threads=4
//! ```

#[path = "../sway/mod.rs"]
mod sway;

mod bar;
mod clipboard;
mod content_size;
mod floating;
mod keyboard;
mod lock;
mod menus;
mod motion_and_input;
mod protocols;
mod screencopy;

use bar::button_rect;
use floating::{add_floor, fullscreen_mode, sway_tree};
use keyboard::output_of;
use lock::{BAR, MAGENTA};
use menus::Menus;
use motion_and_input::sleeps_through;
use screencopy::{all_of, area, wait_for_color};

use std::cell::RefCell;
use std::io;
use std::process::Command;
use std::rc::Rc;
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use crabshell_reactive::{ReadSignal, Runtime, Signal};
use crabshell_ui::{
  Adjust, Align, Button, Color, Column, Content, Cx, Edge, Key, KeyEvent, KeyboardFocus, Margins,
  Output, PanelWindow, PopupWindow, Rect, Region, Row, ScrollView, Slider, Spacer, Style, Text,
  TextArea, TextInput, Window,
};
use crabshell_ui::{CaptureFrame, CaptureSource, FloatingWindow, ScreencopyView, Transition};
use crabshell_ui::{Layer, Lock, SessionLock};
use crabshell_wayland::{
  Event, EventLoop, LockId, OutputInfo, Platform, Selection, Toplevel, WindowId, Windowset,
  WindowsetProjection,
};
use sway::{
  AppWindow, Image, InputMethod, Sway, VirtualKeyboard, VirtualPointer, keys, run_until, settle,
};

/// Set in the child that [`sway_refuses_to_start_beside_a_swaysock`] runs.
const GUARD_CHILD: &str = "CRABSHELL_GUARD_CHILD";

/// Needs no Sway: the refusal comes first. So it runs by default too.
#[test]
fn sway_refuses_to_start_beside_a_swaysock() {
  if std::env::var_os(GUARD_CHILD).is_some() {
    Sway::start();
    return;
  }
  // This test again, as its own process with a SWAYSOCK that names
  // nothing, and no PATH, so a missing refusal can't find sway either.
  let output = Command::new(std::env::current_exe().expect("the test binary"))
    .args(["--exact", "sway_refuses_to_start_beside_a_swaysock"])
    .args(["--nocapture"])
    .env_clear()
    .env(GUARD_CHILD, "1")
    .env("SWAYSOCK", "/nonexistent/sway.sock")
    .output()
    .expect("the test binary runs");
  let printed = format!(
    "{}{}",
    String::from_utf8_lossy(&output.stdout),
    String::from_utf8_lossy(&output.stderr)
  );
  assert!(!output.status.success(), "Sway started: {printed}");
  assert!(
        printed.contains(
            "env -u SWAYSOCK cargo test -p crabshell-wayland --test headless -- --ignored --test-threads=4"
        ),
        "{printed}"
    );
}

/// How the test bar is built.
#[derive(Clone, Copy)]
struct Setup {
  /// Whether the bar's button opens a [`menu`].
  popups: bool,
  /// Whether the bar opens a menu as it is built, before it draws or any
  /// button is pressed.
  at_start: bool,
  /// The edge the bar runs along.
  edge: Edge,
  /// The bar's margins.
  margins: Margins,
  /// When the bar takes the keyboard.
  keyboard: KeyboardFocus,
  /// Whether the bar's text field takes the focus as it is built.
  field: bool,
  /// Whether that field is a text area instead.
  area: bool,
  /// Whether the bar has a box whose width animates with `wide`.
  animated: bool,
}

/// A bar across the top that opens nothing.
const PLAIN: Setup = Setup {
  popups: false,
  at_start: false,
  edge: Edge::Top,
  margins: Margins::all(0),
  keyboard: KeyboardFocus::None,
  field: false,
  area: false,
  animated: false,
};

/// What the test bar's bindings read and write.
#[derive(Clone, Copy)]
struct Knobs {
  label: Signal<String>,
  clicks: Signal<u32>,
  /// The first entry of every [`menu`].
  entry: Signal<String>,
  setup: Setup,
  /// Whether the button opens its menu from an effect, which runs in a flush, as a
  /// menu waiting on its app's reply would. The effect opens another each
  /// time `reopen` changes.
  from_effect: Signal<bool>,
  reopen: Signal<u32>,
  /// Whether the bar's mask leaves out the button.
  masked: Signal<bool>,
  /// The keys the bar's `on_key` got.
  keys: Signal<Vec<KeyEvent>>,
  /// The keys the bar's `on_key_release` got.
  released: Signal<Vec<KeyEvent>>,
  /// When the bar takes the keyboard, from `setup.keyboard`.
  keyboard: Signal<KeyboardFocus>,
  /// What the bar's text field holds.
  typed: Signal<String>,
  /// The animated box's target: wide or narrow.
  wide: Signal<bool>,
  /// Whether the bar asks for a blur behind it.
  blurred: Signal<bool>,
  /// Whether the bar keeps the screen from idling.
  awake: Signal<bool>,
  /// Whether the bar asks for the compositor's shortcuts.
  inhibit: Signal<bool>,
  /// Whether the compositor says it gives them.
  inhibited: Signal<bool>,
  /// Whether every bar holds the focus, in one grab.
  grab: Signal<bool>,
  /// How every [`menu`] may move or shrink to stay on the output.
  adjust: Signal<Adjust>,
  /// The part of every [`menu`] that takes clicks.
  menu_mask: Signal<Option<Region>>,
  /// The opacity the bar and every [`menu`] ask the compositor for.
  opacity: Signal<f32>,
  /// The part of the bar and every [`menu`] said to hold anything to see.
  visible: Signal<Option<Region>>,
  /// The rectangle every [`menu`] hangs from, read as it is built, in
  /// place of its entry's or button's.
  anchor: Signal<Option<Rect>>,
  /// How many [`menu`]s have closed.
  closed: Signal<u32>,
  /// Whether the bar has the keyboard.
  focused: Signal<bool>,
}

/// A popup with two entries: the first opens another menu beside it, and
/// the second closes them all.
fn menu(knobs: Knobs) -> PopupWindow {
  let popup = match knobs.anchor.get_untracked() {
    Some(rect) => PopupWindow::new().anchor(rect),
    None => PopupWindow::new(),
  };
  popup
    .on_close(move || knobs.closed.update(|closed| *closed += 1))
    .adjustment(move || knobs.adjust.get())
    .mask(move || knobs.menu_mask.get())
    .compositor_opacity(move || knobs.opacity.get())
    .visible_mask(move || knobs.visible.get())
    .style(
      Style::new()
        .background(Color::hex("#313244"))
        .color(Color::hex("#cdd6f4"))
        .padding(4, 4),
    )
    .child(
      Column::new()
        .child(
          Button::new(Text::new(move || knobs.entry.get()))
            .style(Style::new().padding(2, 8))
            .on_click(move |cx| cx.open_popup(move |_| menu(knobs))),
        )
        .child(
          Button::new(Text::new("close"))
            .style(Style::new().padding(2, 8))
            .on_click(|cx| cx.close_popup()),
        ),
    )
}

/// A bar along one edge of `output`, 30 pixels tall or 100 wide: a
/// button at the start and a label at the end, on an opaque background.
fn bar(cx: &Cx, output: &str, knobs: Knobs) -> Window {
  let Knobs { label, clicks, .. } = knobs;
  let (anchors, width, height) = match knobs.setup.edge {
    Edge::Top => (Edge::Top | Edge::Left | Edge::Right, 0, 30),
    Edge::Bottom => (Edge::Bottom | Edge::Left | Edge::Right, 0, 30),
    Edge::Left => (Edge::Left | Edge::Top | Edge::Bottom, 100, 0),
    Edge::Right => (Edge::Right | Edge::Top | Edge::Bottom, 100, 0),
  };
  let panel = PanelWindow::new(&Output::new(output))
    .anchors(anchors)
    .width(width)
    .height(height)
    .margins(knobs.setup.margins)
    .keyboard_focus(move || knobs.keyboard.get())
    .focused(knobs.focused)
    .mask(move || {
      knobs
        .masked
        .get()
        .then(|| Region::rect(200, 0, 100_000, 100_000))
    })
    .blur(move || {
      knobs
        .blurred
        .get()
        .then(|| Region::rect(0, 0, 100_000, 100_000))
    })
    .inhibit_idle(move || knobs.awake.get())
    .inhibit_shortcuts(move || knobs.inhibit.get())
    .shortcuts_inhibited(knobs.inhibited)
    .focus_grab(knobs.grab)
    .compositor_opacity(move || knobs.opacity.get())
    .visible_mask(move || knobs.visible.get())
    .on_key(move |_, event| {
      knobs.keys.update(|keys| keys.push(event.clone()));
      false
    })
    .on_key_release(move |_, event| knobs.released.update(|keys| keys.push(event.clone())))
    .style(
      Style::new()
        .background(Color::hex("#1e1e2e"))
        .color(Color::hex("#cdd6f4")),
    )
    .child(
      Row::new()
        .padding(4, 6)
        .gap(6)
        .align(Align::Center)
        .child(
          Button::new(Text::new("+"))
            .style(
              Style::new()
                .background(Color::hex("#89b4fa"))
                .radius(4.0)
                .padding(2, 8),
            )
            .on_click(move |cx| {
              clicks.update(|count| *count += 1);
              if !knobs.setup.popups {
              } else if knobs.from_effect.get_untracked() {
                let opener = cx.clone();
                cx.effect(move || {
                  knobs.reopen.get();
                  opener.open_popup(move |_| menu(knobs));
                });
              } else {
                cx.open_popup(move |_| menu(knobs));
              }
            }),
        )
        .children_keyed(
          move || {
            if knobs.setup.at_start {
              vec![()]
            } else {
              Vec::new()
            }
          },
          |_| (),
          move |cx, _| {
            let opener = cx.clone();
            cx.effect(move || opener.open_popup(move |_| menu(knobs)));
            Spacer::new()
          },
        )
        .child(Spacer::new())
        .children_keyed(
          move || {
            if knobs.setup.animated {
              vec![()]
            } else {
              Vec::new()
            }
          },
          |_| (),
          move |cx, _| {
            let width = cx.animate(
              move || if knobs.wide.get() { 200.0 } else { 20.0 },
              Transition::new(300),
            );
            Row::new().style(move || {
              Style::new()
                .width(width.get())
                .height(10.0)
                .background(Color::hex("#a6e3a1"))
            })
          },
        )
        // Only some tests want a text field.
        .children_keyed(
          move || {
            if knobs.setup.field {
              vec![()]
            } else {
              Vec::new()
            }
          },
          |_| (),
          move |cx, _| {
            if knobs.setup.area {
              return Row::new().child(TextArea::new(knobs.typed).focus(true));
            }
            Row::new()
              .child(TextInput::new(knobs.typed).focus(true))
              .child(TextInput::new(cx.signal(String::new())).password(true))
          },
        )
        .child(Text::new(move || label.get())),
    );
  Window::new(cx, panel)
}

/// A connected loop that builds a bar on every output as it comes, and
/// the windows built, by output.
struct Shell {
  runtime: Runtime,
  knobs: Knobs,
  event_loop: EventLoop,
  built: Rc<RefCell<Vec<(String, WindowId)>>>,
  removed: Rc<RefCell<Vec<String>>>,
  /// Each output change the listener heard, in order.
  changed: Rc<RefCell<Vec<OutputInfo>>>,
}

impl Shell {
  fn new(sway: &Sway) -> Shell {
    Shell::build(sway, PLAIN)
  }

  fn build(sway: &Sway, setup: Setup) -> Shell {
    let runtime = Runtime::current();
    let cx = Cx::new(runtime.new_owner());
    let knobs = Knobs {
      label: cx.signal(String::from("12:34")),
      clicks: cx.signal(0),
      entry: cx.signal(String::from("more")),
      setup,
      from_effect: cx.signal(false),
      reopen: cx.signal(0),
      masked: cx.signal(false),
      keys: cx.signal(Vec::new()),
      released: cx.signal(Vec::new()),
      keyboard: cx.signal(setup.keyboard),
      typed: cx.signal(String::new()),
      wide: cx.signal(false),
      blurred: cx.signal(false),
      awake: cx.signal(false),
      inhibit: cx.signal(false),
      inhibited: cx.signal(false),
      grab: cx.signal(false),
      adjust: cx.signal(Adjust::FLIP | Adjust::SLIDE),
      menu_mask: cx.signal(None),
      opacity: cx.signal(1.0),
      visible: cx.signal(None),
      anchor: cx.signal(None),
      closed: cx.signal(0),
      focused: cx.signal(false),
    };
    let mut event_loop = sway.connect();
    let built = Rc::new(RefCell::new(Vec::new()));
    let removed = Rc::new(RefCell::new(Vec::new()));
    let changed = Rc::new(RefCell::new(Vec::new()));
    let (on_built, on_removed) = (Rc::clone(&built), Rc::clone(&removed));
    let on_changed = Rc::clone(&changed);
    event_loop
      .platform()
      .on_event(move |platform: &mut Platform, event| match event {
        Event::OutputAdded(output) => {
          let id = platform.add_window(bar(&cx, &output.name, knobs));
          on_built.borrow_mut().push((output.name.clone(), id));
        }
        Event::OutputChanged(output) => on_changed.borrow_mut().push(output.clone()),
        Event::OutputRemoved(output) => {
          on_removed.borrow_mut().push(output.name.clone());
        }
        Event::WindowClosed(_) => {}
        _ => {}
      });
    Shell {
      runtime,
      knobs,
      event_loop,
      built,
      removed,
      changed,
    }
  }

  /// The window built for `output`.
  fn window(&self, output: &str) -> WindowId {
    self
      .built
      .borrow()
      .iter()
      .rev()
      .find(|(name, _)| name == output)
      .map(|(_, id)| *id)
      .unwrap_or_else(|| panic!("no window was built for {output}"))
  }

  /// Dispatches until `output` has a window that committed a frame, then
  /// until drawing stops.
  fn wait_for_bar(&mut self, output: &str) -> WindowId {
    let built = Rc::clone(&self.built);
    run_until(&mut self.event_loop, "the bar's first frame", |platform| {
      built
        .borrow()
        .iter()
        .filter(|(name, _)| name == output)
        .filter_map(|(_, id)| platform.window_info(*id))
        .any(|info| info.commits > 0)
    });
    settle(&mut self.event_loop);
    self.window(output)
  }
}

/// Checks the top of `shot` against `snapshot`, within 2/255 per channel.
/// On a mismatch both are saved under the target directory.
fn assert_matches(name: &str, shot: &Image, snapshot: &crabshell_wayland::Snapshot) {
  assert_eq!(
    shot.width, snapshot.width,
    "{name}: a bar is as wide as the output"
  );
  assert_matches_at(name, shot, snapshot, (0, 0));
}

/// Checks the part of `shot` at `(x, y)` in pixels against `snapshot`,
/// within 2/255 per channel. On a mismatch both are saved under the
/// target directory.
fn assert_matches_at(
  name: &str,
  shot: &Image,
  snapshot: &crabshell_wayland::Snapshot,
  (x, y): (u32, u32),
) {
  assert!(
    shot.width >= x + snapshot.width && shot.height >= y + snapshot.height,
    "{name}: a {}x{} screenshot can't hold a {}x{} window at {x},{y}",
    shot.width,
    shot.height,
    snapshot.width,
    snapshot.height
  );
  let row = |image_y: u32| {
    let start = ((y + image_y) * shot.width + x) as usize * 4;
    &shot.rgba[start..start + snapshot.width as usize * 4]
  };
  let shown: Vec<u8> = (0..snapshot.height).flat_map(row).copied().collect();
  let differing = shown
    .as_chunks::<4>()
    .0
    .iter()
    .zip(snapshot.rgba.as_chunks::<4>().0)
    .filter(|(shot, drawn)| {
      shot
        .iter()
        .zip(drawn.iter())
        .any(|(a, b)| a.abs_diff(*b) > 2)
    })
    .count();
  if differing > 0 {
    let dir = std::path::Path::new(env!("CARGO_TARGET_TMPDIR")).join("headless");
    std::fs::create_dir_all(&dir).expect("create the failure directory");
    shot.save(&dir.join(format!("{name}-screenshot.png")));
    Image {
      rgba: snapshot.rgba.clone(),
      width: snapshot.width,
      height: snapshot.height,
    }
    .save(&dir.join(format!("{name}-offscreen.png")));
    panic!(
      "{name}: {differing} pixels differ from the offscreen render by more than 2/255; both are in {}",
      dir.display()
    );
  }
}

/// The popups held, in the order they opened. Only one chain is ever
/// open, so each opened from the one before.
fn popups(platform: &Platform) -> Vec<WindowId> {
  platform
    .windows()
    .filter(|(_, window)| window.is_popup())
    .map(|(id, _)| id)
    .collect()
}

/// The rectangle of entry `index` of the [`menu`] in `popup`, in the
/// popup's logical pixels.
fn entry_rect(platform: &Platform, popup: WindowId, index: usize) -> Rect {
  let (_, window) = platform
    .windows()
    .find(|(id, _)| *id == popup)
    .expect("the popup is held");
  let view = window.view();
  let column = view.root().children().next().expect("a menu has a column");
  column.children().nth(index).expect("the entry").rect()
}

/// Where `popup` is relative to the bar, in logical pixels: its place
/// plus the places of the popups that opened it.
fn origin(platform: &Platform, popup: WindowId) -> (f32, f32) {
  let mut origin = (0.0, 0.0);
  for id in popups(platform) {
    let (x, y) = platform
      .window_info(id)
      .and_then(|info| info.position)
      .expect("the popup was placed");
    origin = (origin.0 + x as f32, origin.1 + y as f32);
    if id == popup {
      return origin;
    }
  }
  panic!("{popup:?} isn't open")
}

/// What this thread logs while the guard lives, from `level` up.
fn capture_logs_from(level: tracing::Level) -> (Logs, tracing::subscriber::DefaultGuard) {
  static GLOBAL: std::sync::Once = std::sync::Once::new();
  GLOBAL.call_once(|| {
    let _ = tracing::subscriber::set_global_default(Undecided);
  });
  let logs = Logs::default();
  let writer = logs.clone();
  let subscriber = tracing_subscriber::fmt()
    .with_max_level(level)
    .with_writer(move || writer.clone())
    .finish();
  (logs, tracing::subscriber::set_default(subscriber))
}

/// What this thread logs while the guard lives.
fn capture_logs() -> (Logs, tracing::subscriber::DefaultGuard) {
  capture_logs_from(tracing::Level::INFO)
}

/// Keeps tracing's callsite cache from turning a log line off on a thread
/// that isn't capturing, so parallel tests see their own logs.
struct Undecided;

impl tracing::Subscriber for Undecided {
  fn register_callsite(
    &self,
    _: &'static tracing::Metadata<'static>,
  ) -> tracing::subscriber::Interest {
    tracing::subscriber::Interest::sometimes()
  }

  fn max_level_hint(&self) -> Option<tracing::level_filters::LevelFilter> {
    Some(tracing::level_filters::LevelFilter::TRACE)
  }

  fn enabled(&self, _: &tracing::Metadata<'_>) -> bool {
    false
  }

  fn new_span(&self, _: &tracing::span::Attributes<'_>) -> tracing::span::Id {
    tracing::span::Id::from_u64(1)
  }

  fn record(&self, _: &tracing::span::Id, _: &tracing::span::Record<'_>) {}

  fn record_follows_from(&self, _: &tracing::span::Id, _: &tracing::span::Id) {}

  fn event(&self, _: &tracing::Event<'_>) {}

  fn enter(&self, _: &tracing::span::Id) {}

  fn exit(&self, _: &tracing::span::Id) {}
}

#[derive(Clone, Default)]
struct Logs(Arc<Mutex<Vec<u8>>>);

impl Logs {
  fn text(&self) -> String {
    String::from_utf8_lossy(&self.0.lock().expect("log buffer lock")).into_owned()
  }
}

impl io::Write for Logs {
  fn write(&mut self, bytes: &[u8]) -> io::Result<usize> {
    self
      .0
      .lock()
      .expect("log buffer lock")
      .extend_from_slice(bytes);
    Ok(bytes.len())
  }

  fn flush(&mut self) -> io::Result<()> {
    Ok(())
  }
}

fn center(rect: Rect, (x, y): (f32, f32)) -> (f32, f32) {
  (
    x + rect.x + rect.width / 2.0,
    y + rect.y + rect.height / 2.0,
  )
}
