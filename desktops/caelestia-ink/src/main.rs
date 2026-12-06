mod bar;
mod control;
mod dashboard;
mod dialog;
mod launcher;
mod lock;
mod shape;
mod side;
mod switcher;
mod theme;
mod wallpaper;

use crabshell::prelude::*;
use shape::{BAR, BORDER, Frame, Span};
use theme::*;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Tab {
  Dashboard,
  Media,
  Performance,
}

impl Tab {
  pub const ALL: [Tab; 3] = [Tab::Dashboard, Tab::Media, Tab::Performance];

  pub fn name(self) -> &'static str {
    match self {
      Tab::Dashboard => "Dashboard",
      Tab::Media => "Media",
      Tab::Performance => "Performance",
    }
  }

  /// The drawer's full size for this page, border band included.
  pub fn size(self) -> (f32, f32) {
    match self {
      Tab::Dashboard => (800.0, 446.0),
      Tab::Media => (800.0, 392.0),
      Tab::Performance => (800.0, 360.0),
    }
  }
}

/// A menu a hot edge can open.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Menu {
  Dashboard,
  Launcher,
  Session,
  Notifications,
}

/// Which drawers are open. One modal drawer at a time takes the keyboard.
#[derive(Clone, Copy)]
pub struct State {
  pub dashboard: Signal<bool>,
  /// The menu a hot edge opened, if it is still open that way. A peek
  /// lets clicks through around it and closes when the pointer leaves it.
  pub peek: Signal<Option<Menu>>,
  pub tab: Signal<Tab>,
  pub launcher: Signal<bool>,
  pub session: Signal<bool>,
  pub notifications: Signal<bool>,
  /// Do not disturb: new notifications skip the popups, critical ones
  /// aside, and wait in the center. Persisted across restarts.
  pub dnd: Signal<bool>,
  /// The weather location, or `"UNSET"` when none is configured.
  pub weather_location: Signal<String>,
  /// Whether the weather location field in the dashboard is being edited.
  pub weather_editing: Signal<bool>,
  pub osd: Signal<bool>,
  pub osd_pinned: Signal<bool>,
  pub query: Signal<String>,
  /// The launcher lists the clipboard history instead of apps.
  pub clip: Signal<bool>,
  pub picked: Signal<usize>,
  pub session_pick: Signal<usize>,
  pub switcher: WindowSwitcher,
  /// The wallpaper's file name, kept across restarts.
  pub wall: Signal<String>,
  pub wall_open: Signal<bool>,
  pub wall_pick: Signal<isize>,
  /// The control center beside the bar's status pill.
  pub cc: Signal<bool>,
  /// The session is locked; only a right password unlocks it.
  pub locked: Signal<bool>,
  /// Polkit or BlueZ waits on a dialog.
  pub pending: Memo<bool>,
}

impl State {
  pub fn open(self, menu: Menu) -> Signal<bool> {
    match menu {
      Menu::Dashboard => self.dashboard,
      Menu::Launcher => self.launcher,
      Menu::Session => self.session,
      Menu::Notifications => self.notifications,
    }
  }

  /// A drawer opened from the bar, a key or IPC: it takes the keyboard
  /// and a click anywhere else closes it.
  pub fn modal(self) -> bool {
    self.switcher.open().get()
      || self.pending.get()
      || self.wall_open.get()
      || self.cc.get()
      || (self.dashboard.get()
        || self.launcher.get()
        || self.session.get()
        || self.notifications.get())
        && self.peek.get().is_none()
  }

  pub fn close_all(self) {
    self.close_others();
    self.switcher.cancel();
  }

  /// Every drawer but the switcher, which closes them as it opens.
  fn close_others(self) {
    self.peek.set(None);
    self.weather_editing.set(false);
    self.notifications.set(false);
    self.dashboard.set(false);
    self.launcher.set(false);
    self.session.set(false);
    self.wall_open.set(false);
    self.cc.set(false);
  }

  fn only(self, which: Signal<bool>, open: bool) {
    self.close_all();
    which.set(open);
  }
}

fn main() {
  crabshell::run(|cx| {
    cx.add_font(include_bytes!("assets/fonts/Rubik-VF.ttf"));
    cx.add_font(include_bytes!("assets/fonts/CascadiaCode-VF.ttf"));
    cx.set_icon_theme("Adwaita");

    let s = State {
      dashboard: cx.signal(false),
      peek: cx.signal(None),
      tab: cx.signal(Tab::Dashboard),
      launcher: cx.signal(false),
      session: cx.signal(false),
      notifications: cx.signal(false),
      dnd: cx.saved_state("silent", false),
      weather_location: cx.saved_state("weather_location", dashboard::WEATHER_UNSET.to_owned()),
      weather_editing: cx.signal(false),
      osd: cx.signal(false),
      osd_pinned: cx.signal(false),
      query: cx.signal(String::new()),
      clip: cx.signal(false),
      picked: cx.signal(0),
      session_pick: cx.signal(0),
      switcher: cx.window_switcher(),
      wall: cx.saved_state("wallpaper", wallpaper::WALLS[0].file.to_string()),
      wall_open: cx.signal(false),
      wall_pick: cx.signal(0),
      cc: cx.signal(false),
      locked: lock::locked(cx),
      pending: dialog::pending(cx),
    };
    ipc(cx, s);
    cx.effect(move || {
      if s.switcher.open().get() {
        untrack(|| s.close_others());
      }
    });
    cx.effect(move || {
      if s.pending.get() {
        untrack(|| s.close_all());
      }
    });
    side::watch_volume(cx, s);
    side::serve_notifications(cx, s);
    lock::lock_screen(cx, s);
    wallpaper::share(cx, s);

    let outputs = cx.outputs();
    let primary = cx.memo(move || outputs.with(|all| all.first().map(|o| o.name.clone())));
    cx.per_output(move |cx, o| {
      let wall = move || {
        let i = wallpaper::find(&s.wall.get());
        Some(IconSource::Bytes(wallpaper::WALLS[i].bytes))
      };
      let name = o.name().to_owned();
      let output = o.clone();
      cx.lazy_window(
        move || primary.get().as_deref() == Some(name.as_str()),
        move |cx| {
          let mut windows = reservations(&output);
          windows.extend(overlay(cx, &output, s));
          windows
        },
      );
      Wallpaper::from_source(wall).window(cx, o)
    });
  });
}

fn output_size(cx: &Cx, o: &Output) -> Memo<(f32, f32)> {
  let info = cx.output_info(o.name());
  cx.memo(move || {
    info.with(|i| {
      i.as_ref()
        .map_or((1920.0, 1080.0), |i| (i.width as f32, i.height as f32))
    })
  })
}

/// Keeps application windows inside the frame.
fn reservations(o: &Output) -> Vec<PanelWindow> {
  vec![
    PanelWindow::reserve_edge(o, Edge::Left, BAR as u32),
    PanelWindow::reserve_edge(o, Edge::Top, BORDER as u32),
    PanelWindow::reserve_edge(o, Edge::Right, BORDER as u32),
    PanelWindow::reserve_edge(o, Edge::Bottom, BORDER as u32),
  ]
}

/// Drawer progress values the frame and the contents share.
#[derive(Clone, Copy)]
pub struct Motion {
  pub dash: ReadSignal<f32>,
  pub dash_w: ReadSignal<f32>,
  pub dash_h: ReadSignal<f32>,
  pub launcher: ReadSignal<f32>,
  pub launcher_h: ReadSignal<f32>,
  pub notes: ReadSignal<f32>,
  pub notes_h: ReadSignal<f32>,
  pub session: ReadSignal<f32>,
  pub osd: ReadSignal<f32>,
  pub switcher: ReadSignal<f32>,
  pub switcher_h: ReadSignal<f32>,
  pub wall: ReadSignal<f32>,
  pub cc: ReadSignal<f32>,
  pub cc_h: ReadSignal<f32>,
  pub dialog: ReadSignal<f32>,
  pub size: Memo<(f32, f32)>,
}

fn toward(cx: &Cx, open: impl Fn() -> bool + Copy + 'static) -> ReadSignal<f32> {
  cx.animate(
    move || if open() { 1.0 } else { 0.0 },
    move || if open() { OPEN } else { CLOSE },
  )
}

impl Motion {
  fn mid(&self) -> f32 {
    (self.size.get().0 + BAR - BORDER) / 2.0
  }

  pub fn top(&self) -> Span {
    let dw = self.dash_w.get();
    Span {
      from: self.mid() - dw / 2.0,
      to: self.mid() + dw / 2.0,
      depth: self.dash.get() * self.dash_h.get(),
    }
  }

  /// The launcher or the wallpaper switcher, whichever reaches further,
  /// and its corner radius; opening one closes the other.
  pub fn bottom(&self) -> (Span, f32) {
    let launcher = self.launcher.get() * self.launcher_h.get();
    let wall = self.wall.get() * wallpaper::DEPTH;
    let (width, depth, radius) = if launcher >= wall {
      (launcher::WIDTH, launcher, launcher::RADIUS)
    } else {
      (wallpaper::WIDTH, wall, shape::RADIUS)
    };
    let span = Span {
      from: self.mid() - width / 2.0,
      to: self.mid() + width / 2.0,
      depth,
    };
    (span, radius)
  }

  pub fn right(&self) -> Span {
    let (_, h) = self.size.get();
    let (sd, od) = (self.session.get(), self.osd.get());
    if sd * side::SESSION.0 >= od * side::OSD.0 {
      Span {
        from: (h - side::SESSION.1) / 2.0,
        to: (h + side::SESSION.1) / 2.0,
        depth: sd * side::SESSION.0,
      }
    } else {
      let top = self.osd_top();
      Span {
        from: top,
        to: top + side::OSD.1,
        depth: od * side::OSD.0,
      }
    }
  }

  /// The switcher or the control center, whichever reaches further;
  /// opening one closes the other.
  pub fn left(&self) -> Span {
    let (_, h) = self.size.get();
    let switcher = self.switcher.get() * switcher::BODY;
    let cc = self.cc.get() * control::BODY;
    if switcher >= cc {
      let sh = self.switcher_h.get();
      Span {
        from: (h - sh) / 2.0,
        to: (h + sh) / 2.0,
        depth: BAR + switcher,
      }
    } else {
      let to = h - control::BOTTOM;
      Span {
        from: to - self.cc_h.get(),
        to,
        depth: BAR + cc,
      }
    }
  }

  pub fn frame(&self) -> Frame {
    let (bottom, bottom_radius) = self.bottom();
    Frame {
      left: self.left(),
      top: self.top(),
      corner: self.frame_corner(),
      right: self.right(),
      bottom,
      bottom_radius,
      width: self.size.get().0,
      height: self.size.get().1,
    }
  }

  /// The OSD sits mid-edge, pushed down just enough to keep two full
  /// fillets between it and the notification drawer.
  pub fn osd_top(&self) -> f32 {
    let (_, h) = self.size.get();
    let below_notes = self.frame_corner().1 + 2.0 * shape::RADIUS + 8.0;
    ((h - side::OSD.1) / 2.0).max(below_notes)
  }

  /// Width and depth of the notification drawer in the top-right corner.
  pub fn frame_corner(&self) -> (f32, f32) {
    let n = self.notes.get().max(0.0);
    (side::NOTES_W * n.min(1.0).sqrt(), n * self.notes_h.get())
  }
}

/// The frame: one screen-sized canvas, which repaints only around a drawer
/// that moves.
fn paper(size: Memo<(f32, f32)>, frame: Memo<Frame>) -> Canvas {
  Canvas::new(move |pen| frame.with(|f| shape::paint(pen, &f.hole(), size.get_untracked()))).style(
    move || {
      let (w, h) = size.get();
      Style::new().left(0.0).top(0.0).width(w).height(h)
    },
  )
}

/// Opens `menu` as a peek and closes it `LEAVE` after the pointer leaves
/// its drawer (`hovered`) or leaves the hot edge without reaching the
/// drawer. A pointer resting on the edge does neither, so the peek stays.
/// Gives the functions a hot edge calls on enter and on leave.
fn peek(
  cx: &Cx,
  s: State,
  menu: Menu,
  hovered: Signal<bool>,
) -> (impl Fn() + Copy + 'static, impl Fn() + Copy + 'static) {
  let leave = cx
    .after(LEAVE, move || {
      if s.peek.get_untracked() == Some(menu) {
        s.peek.set(None);
        s.open(menu).set(false);
      }
    })
    .stopped();
  cx.effect(move || {
    if hovered.get() {
      leave.stop();
    } else if s.peek.get_untracked() == Some(menu) {
      leave.restart();
    }
  });
  let left = move || {
    if !hovered.get_untracked() && s.peek.get_untracked() == Some(menu) {
      leave.restart();
    }
  };
  let open = move || {
    if s.modal() {
      return;
    }
    if let Some(other) = s.peek.get_untracked() {
      s.open(other).set(false);
    }
    s.only(s.open(menu), true);
    s.peek.set(Some(menu));
    leave.stop();
  };
  (open, left)
}

/// A hot edge that opens a menu. It is off while the menu is open, so the
/// drawer under it sees the pointer at the very edge.
fn hot_edge(
  cx: &Cx,
  o: &Output,
  s: State,
  menu: Menu,
  edge: Edge,
  span: impl Fn() -> (u32, u32) + 'static,
  (open, left): (impl Fn() + 'static, impl Fn() + 'static),
) -> PanelWindow {
  HotEdge::new(o, edge)
    .span(span)
    .on_enter(move |_| open())
    .on_leave(move |_| left())
    .enabled(move || !s.open(menu).get())
    .window(cx)
    // Under fullscreen windows, as the bar is.
    .layer(Layer::Top)
}

fn overlay(cx: &Cx, o: &Output, s: State) -> Vec<PanelWindow> {
  let size = output_size(cx, o);
  let note_cards = cx.signal(Size::default());
  let notes_h = side::notes_height(cx, s, note_cards);
  let apps = launcher::results(cx, s);
  let cc_page = cx.signal(Size::default());
  let cc = toward(cx, move || s.cc.get());
  let m = Motion {
    dash: toward(cx, move || s.dashboard.get()),
    dash_w: cx.animate(move || s.tab.get().size().0, MORPH),
    dash_h: cx.animate(move || s.tab.get().size().1, MORPH),
    launcher: toward(cx, move || s.launcher.get()),
    launcher_h: launcher::height(cx, apps),
    notes: toward(cx, move || notes_h.get() > 0.0),
    notes_h: cx.animate(move || notes_h.get().max(1.0), MORPH),
    session: toward(cx, move || s.session.get()),
    osd: toward(cx, move || s.osd.get() || s.osd_pinned.get()),
    switcher: toward(cx, move || s.switcher.open().get()),
    switcher_h: switcher::height(cx, s),
    wall: toward(cx, move || s.wall_open.get()),
    cc,
    // Takes the page's height at once while opening, so it doesn't grow
    // out of nothing, and morphs once open.
    cc_h: cx.animate(
      move || control::height(cc_page.get()),
      move || {
        if cc.get() > 0.999 {
          MORPH
        } else {
          Transition::new(0)
        }
      },
    ),
    dialog: toward(cx, move || s.pending.get()),
    size,
  };
  let frame = cx.memo(move || m.frame());
  // The drawers draw on the GPU. They share this window with the bar, so
  // it moves there only while one shows, and the GPU device closes once
  // the last one has closed.
  let drawers = cx.memo(move || {
    [
      m.dash, m.launcher, m.notes, m.session, m.osd, m.switcher, m.wall, m.cc, m.dialog,
    ]
    .iter()
    .any(|p| p.get() > 0.001)
  });
  let scrim = Button::new(Row::new())
    .cursor(CursorShape::Default)
    .style(move || {
      let (w, h) = size.get();
      Style::new().left(0.0).top(0.0).width(w).height(h)
    })
    .visible(move || s.modal())
    .on_any_press(move |_, _| s.close_all());

  // Whether the pointer is over each drawer.
  let [dash_hover, launcher_hover, session_hover, notes_hover] = [(); 4].map(|_| cx.signal(false));
  let dash = peek(cx, s, Menu::Dashboard, dash_hover);
  let launcher = peek(cx, s, Menu::Launcher, launcher_hover);
  let session = peek(cx, s, Menu::Session, session_hover);
  let notes = peek(cx, s, Menu::Notifications, notes_hover);
  // A peeked launcher turns modal once something is typed, so the
  // search stays while the pointer wanders.
  cx.effect(move || {
    if s.query.with(|q| !q.is_empty()) && s.peek.get_untracked() == Some(Menu::Launcher) {
      s.peek.set(None);
    }
  });

  let panel = PanelWindow::new(o)
    .anchors(Edge::Top | Edge::Bottom | Edge::Left | Edge::Right)
    .layer(Layer::Top)
    .exclusive_zone(-1)
    .namespace("caelestia-ink")
    .renderer(move || {
      if drawers.get() {
        RenderBackend::Gpu
      } else {
        RenderBackend::Cpu
      }
    })
    .keyboard_focus(move || {
      if s.modal() || (s.launcher.get() && s.peek.get() == Some(Menu::Launcher)) {
        KeyboardFocus::Exclusive
      } else {
        KeyboardFocus::None
      }
    })
    .mask(move || {
      if s.modal() {
        None
      } else {
        let mut region = frame.get().region();
        // Keep the full session drawer area accepting hover from the
        // moment it starts opening so moving onto a button mid-slide
        // never drops hover and oscillates with the right hot edge.
        if s.session.get() {
          let (w, h) = size.get();
          region = region.union(Region::rect(
            (w - side::SESSION.0) as i32,
            ((h - side::SESSION.1) / 2.0) as i32,
            side::SESSION.0.ceil() as u32,
            side::SESSION.1.ceil() as u32,
          ));
        }
        Some(region)
      }
    })
    .on_key(move |cx, event| {
      if s.pending.get_untracked() {
        return dialog::key(cx, event);
      }
      if event.key == Key::Escape {
        if s.weather_editing.get_untracked() {
          s.weather_editing.set(false);
          return true;
        }
        s.close_all();
        return true;
      }
      if s.switcher.key(event) {
        return true;
      }
      if s.wall_open.get_untracked() {
        return wallpaper::key(s, event);
      }
      if s.launcher.get_untracked() {
        return launcher::key(cx, s, apps, event);
      }
      if s.session.get_untracked() {
        return side::session_key(cx, s, event);
      }
      if s.dashboard.get_untracked() {
        return dashboard::key(s, event);
      }
      false
    })
    .style(ROOT)
    .child(
      Stack::new()
        .style(move || {
          let (w, h) = size.get();
          Style::new().width(w).height(h)
        })
        .child(paper(size, frame))
        .child(scrim)
        .child(bar::bar(cx, s, size))
        .child(dashboard::drawer(cx, s, m, dash_hover))
        .child(launcher::drawer(cx, s, m, apps, launcher_hover))
        .child(side::notifications(cx, s, m, note_cards, notes_hover))
        .child(side::osd(cx, m))
        .child(side::session(cx, s, m, session_hover))
        .child(switcher::drawer(cx, s, m))
        .child(control::drawer(cx, s, m, cc_page))
        .child(wallpaper::drawer(cx, s, m))
        .child(dialog::view(cx, s, m)),
    );

  let mid = move |width: f32| {
    let (w, _) = size.get();
    (((w + BAR - BORDER - width) / 2.0) as u32, width as u32)
  };
  vec![
    panel,
    // Top edge over the dashboard.
    hot_edge(
      cx,
      o,
      s,
      Menu::Dashboard,
      Edge::Top,
      move || mid(s.tab.get().size().0),
      dash,
    ),
    // Top-left corner, over the bar: the dashboard on its Media tab.
    hot_edge(
      cx,
      o,
      s,
      Menu::Dashboard,
      Edge::Top,
      || (0, BAR as u32),
      (
        move || {
          if !s.modal() {
            s.tab.set(Tab::Media);
          }
          dash.0();
        },
        dash.1,
      ),
    ),
    // Top-right corner, over the notification drawer.
    hot_edge(
      cx,
      o,
      s,
      Menu::Notifications,
      Edge::Top,
      move || {
        let w = size.get().0 as u32;
        (w - side::NOTES_W as u32, side::NOTES_W as u32)
      },
      notes,
    ),
    // Bottom edge under the launcher.
    hot_edge(
      cx,
      o,
      s,
      Menu::Launcher,
      Edge::Bottom,
      move || mid(launcher::WIDTH),
      launcher,
    ),
    // Right edge beside the session menu.
    hot_edge(
      cx,
      o,
      s,
      Menu::Session,
      Edge::Right,
      move || {
        let h = size.get().1;
        (((h - side::SESSION.1) / 2.0) as u32, side::SESSION.1 as u32)
      },
      session,
    ),
  ]
}

fn ipc(cx: &Cx, s: State) {
  let toggle = |target: &'static str, which: Signal<bool>| {
    cx.ipc(target, "toggle", move |_| {
      let open = !which.get_untracked();
      s.only(which, open);
      Ok(String::new())
    });
    cx.ipc(target, "open", move |_| {
      s.only(which, true);
      Ok(String::new())
    });
    cx.ipc(target, "close", move |_| {
      which.set(false);
      Ok(String::new())
    });
  };
  toggle("dashboard", s.dashboard);
  toggle("launcher", s.launcher);
  toggle("session", s.session);
  toggle("controls", s.cc);
  cx.ipc("dashboard", "tab", move |args| {
    let tab = Tab::ALL
      .into_iter()
      .find(|t| args.len() == 1 && t.name().eq_ignore_ascii_case(&args[0]))
      .ok_or("expected dashboard, media or performance")?;
    s.tab.set(tab);
    s.only(s.dashboard, true);
    Ok(tab.name().into())
  });
  cx.ipc("launcher", "search", move |args| {
    s.only(s.launcher, true);
    s.query.set(args.join(" "));
    Ok(String::new())
  });
  cx.ipc("media", "open", move |_| {
    s.tab.set(Tab::Media);
    s.only(s.dashboard, true);
    Ok(String::new())
  });
  cx.ipc("weather", "set", move |args| {
    let value = dashboard::normalize_weather_location(&args.join(" "));
    s.weather_location.set(value.clone());
    Ok(value)
  });
  cx.ipc("weather", "clear", move |_| {
    s.weather_location.set(dashboard::WEATHER_UNSET.to_owned());
    Ok(dashboard::WEATHER_UNSET.to_owned())
  });
  cx.ipc("weather", "get", move |_| {
    Ok(s.weather_location.get_untracked())
  });
  // The maintainer's Hyprland binds: `shell toggle dash|cc|notifs|picker`,
  // `shell launcher apps` and `shell switcher next|prev|toggle`.
  cx.ipc("shell", "toggle", move |args| {
    match args.first().map(String::as_str) {
      Some("wallpaper" | "picker") => wallpaper::toggle(s),
      Some("dash") => s.only(s.dashboard, !s.dashboard.get_untracked()),
      Some("cc") => s.only(s.cc, !s.cc.get_untracked()),
      Some("notifs") => s.only(s.notifications, !s.notifications.get_untracked()),
      _ => return Err("expected dash, cc, notifs, picker or wallpaper".into()),
    }
    Ok(String::new())
  });
  cx.ipc("shell", "launcher", move |args| {
    let clip = match args.first().map(String::as_str) {
      Some("apps") | None => false,
      Some("clip") => true,
      _ => return Err("expected apps or clip".into()),
    };
    if s.launcher.get_untracked() && s.clip.get_untracked() == clip {
      s.launcher.set(false);
    } else {
      s.only(s.launcher, true);
      s.clip.set(clip);
    }
    Ok(String::new())
  });
  cx.ipc("shell", "switcher", move |args| {
    match args.first().map(String::as_str) {
      Some("next") => s.switcher.step(1),
      Some("prev") => s.switcher.step(-1),
      Some("toggle") if s.switcher.open().get_untracked() => s.switcher.cancel(),
      Some("toggle") => s.switcher.step(1),
      _ => return Err("expected next, prev or toggle".into()),
    }
    Ok(String::new())
  });
  // No unlock: only the password unlocks.
  cx.ipc("lock", "lock", move |_| {
    s.close_all();
    s.locked.set(true);
    Ok(String::new())
  });
  cx.ipc("shell", "close", move |_| {
    s.close_all();
    Ok(String::new())
  });
  cx.ipc("drawers", "close", move |_| {
    s.close_all();
    s.notifications.set(false);
    s.osd_pinned.set(false);
    Ok(String::new())
  });
  toggle("notifications", s.notifications);
  let parent = cx.clone();
  cx.ipc("notifications", "demo", move |_| {
    side::demo_notifications(&parent);
    Ok("sent three sample notifications".into())
  });
  let parent = cx.clone();
  cx.ipc("notifications", "clear-demo", move |_| {
    Ok(format!(
      "dismissed {} sample notifications",
      side::clear_demo(&parent)
    ))
  });
  cx.ipc("osd", "pin", move |_| {
    s.osd_pinned.set(true);
    Ok(String::new())
  });
  cx.ipc("osd", "unpin", move |_| {
    s.osd_pinned.set(false);
    Ok(String::new())
  });
  let parent = cx.clone();
  cx.ipc("showcase", "side", move |_| {
    side::demo_notifications(&parent);
    s.osd_pinned.set(true);
    Ok("sample notifications sent, volume OSD pinned".into())
  });
}
