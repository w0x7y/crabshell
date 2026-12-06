//! Notch Island: a calm wallpaper on every output and one black island at the
//! top of the primary output that holds every menu.

mod alttab;
mod calendar;
mod controls;
mod launcher;
mod lock;
mod media;
mod notch;
mod notifications;
mod panes;
mod prompts;
mod session;
mod status;
mod switcher;
mod theme;
mod wallpaper;

use crabshell::prelude::*;
use std::time::Duration;

/// The pages the island opens to, in tab order.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum View {
  Launcher,
  Media,
  Controls,
  Notifications,
  Calendar,
  Status,
  Wallpaper,
  Power,
}

impl View {
  pub const ALL: [View; 8] = [
    View::Launcher,
    View::Media,
    View::Controls,
    View::Notifications,
    View::Calendar,
    View::Status,
    View::Wallpaper,
    View::Power,
  ];

  pub fn name(self) -> &'static str {
    match self {
      View::Launcher => "launcher",
      View::Media => "media",
      View::Controls => "controls",
      View::Notifications => "notifications",
      View::Calendar => "calendar",
      View::Status => "status",
      View::Wallpaper => "wallpaper",
      View::Power => "power",
    }
  }

  pub fn glyph(self) -> &'static str {
    match self {
      View::Launcher => "magnifying-glass-fill",
      View::Media => "music-note-fill",
      View::Controls => "sliders-horizontal-fill",
      View::Notifications => "bell-fill",
      View::Calendar => "calendar-blank-fill",
      View::Status => "squares-four-fill",
      View::Wallpaper => "image-fill",
      View::Power => "power-fill",
    }
  }

  pub fn index(self) -> usize {
    View::ALL.iter().position(|v| *v == self).unwrap_or(0)
  }

  pub fn step(self, by: isize) -> View {
    let n = View::ALL.len() as isize;
    View::ALL[(self.index() as isize + by).rem_euclid(n) as usize]
  }

  pub fn parse(name: &str) -> Option<View> {
    if name.eq_ignore_ascii_case("tray") {
      return Some(View::Status);
    }
    View::ALL
      .into_iter()
      .find(|v| v.name().eq_ignore_ascii_case(name))
  }
}

/// The open island's width on every page.
pub const OPEN_W: f32 = 640.0;
/// The screen corners' radius, near the resting island's 13.
const CORNER_R: u32 = 12;

/// What a short-lived expansion shows.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Osd {
  Volume,
  Brightness,
}

/// The island's shape follows exactly one of these at a time.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Mode {
  Rest,
  Osd,
  Toast,
  Open(View),
  /// Alt+Tab's window switcher.
  Switcher,
  /// polkit asks for a password.
  Polkit,
  /// Bluetooth asks about a pairing.
  Pairing,
}

#[derive(Clone, Copy)]
pub struct State {
  pub open: Signal<bool>,
  pub view: Signal<View>,
  pub hovered: Signal<bool>,
  pub osd: Signal<Osd>,
  pub osd_timer: Timer,
  pub toast: Signal<Option<u32>>,
  pub toast_timer: Timer,
  pub dnd: Signal<bool>,
  /// Rounded screen corners, kept across restarts.
  pub corners: Signal<bool>,
  pub unseen: Signal<bool>,
  pub query: Signal<String>,
  /// The launcher lists the clipboard history instead of apps.
  pub clip: Signal<bool>,
  /// The pane Controls shows.
  pub pane: Signal<panes::Pane>,
  pub picked: Signal<usize>,
  pub armed: Signal<Option<usize>>,
  /// The wallpaper on screen, an index into `wallpaper::catalog::ALL`.
  pub wallpaper: Signal<usize>,
  /// The thumbnail the arrow keys rest on in the wallpaper view.
  pub wall_focus: Signal<usize>,
  /// Persisted weather location, or `"UNSET"`.
  pub weather_location: Signal<String>,
  /// Whether the inline weather location editor is open.
  pub weather_editing: Signal<bool>,
  /// Pinned transient, for screenshots: keeps the OSD out.
  pub osd_pinned: Signal<bool>,
  /// Alt+Tab, shown in the island in place of a page.
  pub sw: WindowSwitcher,
  /// The lock screen shows while this is true.
  pub locked: Signal<bool>,
  pub polkit: ReadSignal<Option<AuthRequest>>,
  pub pairing: ReadSignal<Option<PairingRequest>>,
}

impl State {
  pub fn mode(self) -> Mode {
    if self.polkit.with(Option::is_some) {
      Mode::Polkit
    } else if self.pairing.with(Option::is_some) {
      Mode::Pairing
    } else if self.sw.open().get() {
      Mode::Switcher
    } else if self.open.get() {
      Mode::Open(self.view.get())
    } else if self.osd_timer.running() || self.osd_pinned.get() {
      Mode::Osd
    } else if self.toast.with(Option::is_some) {
      Mode::Toast
    } else {
      Mode::Rest
    }
  }

  /// Whether the island shows `view`'s page.
  pub fn showing(self, view: View) -> bool {
    self.mode() == Mode::Open(view)
  }

  pub fn show(self, view: View) {
    self.sw.cancel();
    self.toast.set(None);
    self.armed.set(None);
    self.weather_editing.set(false);
    self.wall_focus.set(self.wallpaper.get_untracked());
    if view == View::Notifications {
      self.unseen.set(false);
    }
    self.view.set(view);
    self.open.set(true);
  }

  /// Opens `view`, or closes the island if it already shows it.
  pub fn toggle(self, view: View) {
    if self.mode_untracked() == Mode::Open(view) {
      self.close();
    } else {
      self.show(view);
    }
  }

  pub fn close(self) {
    self.open.set(false);
    self.sw.cancel();
    self.armed.set(None);
    self.weather_editing.set(false);
    self.query.set(String::new());
    self.clip.set(false);
    self.pane.set(panes::Pane::Main);
  }

  pub fn mode_untracked(self) -> Mode {
    untrack(|| self.mode())
  }

  pub fn flash(self, kind: Osd) {
    self.osd.set(kind);
    self.osd_timer.restart();
  }
}

fn main() {
  crabshell::run(|cx| {
    cx.add_font(include_bytes!("../assets/fonts/Inter-VF.ttf"));
    cx.add_font(include_bytes!("../assets/fonts/Phosphor-Fill.ttf"));
    cx.add_font(include_bytes!("../assets/fonts/Phosphor-Bold.ttf"));
    cx.set_text_hinting(TextHinting::Normal);
    theme::slowmo(cx);

    let toast = cx.signal(None);
    let hovered = cx.signal(false);
    let s = State {
      open: cx.signal(false),
      view: cx.signal(View::Calendar),
      hovered,
      osd: cx.signal(Osd::Volume),
      osd_timer: cx.after(Duration::from_millis(1600), || {}).stopped(),
      toast,
      // A toast stays while the pointer rests on it.
      toast_timer: cx
        .after(Duration::from_millis(4200), move || {
          if !hovered.get_untracked() {
            toast.set(None);
          }
        })
        .stopped(),
      dnd: cx.session_state("notch-island dnd", false),
      corners: cx.saved_state("corners", true),
      unseen: cx.signal(false),
      query: cx.signal(String::new()),
      clip: cx.signal(false),
      pane: cx.signal(panes::Pane::Main),
      picked: cx.signal(0),
      armed: cx.signal(None),
      wallpaper: wallpaper::chosen(cx),
      wall_focus: cx.signal(0),
      weather_location: calendar::location(cx),
      weather_editing: cx.signal(false),
      osd_pinned: cx.signal(false),
      sw: cx.window_switcher(),
      locked: lock::locked(cx),
      polkit: cx.polkit_agent().request(),
      pairing: cx.bluetooth_agent().request(),
    };
    // Alt+Tab takes the island from a page or a toast.
    cx.effect(move || {
      if s.sw.open().get() {
        s.open.set(false);
        s.toast.set(None);
      }
    });
    cx.effect(move || {
      if !s.hovered.get() && s.toast.get_untracked().is_some() {
        s.toast_timer.restart();
      }
    });
    watch_levels(cx, s);
    notifications::watch(cx, s);
    lock::setup(cx, s);
    calendar::ipc(cx, s.weather_location);
    ipc(cx, s);
    // A change from IPC moves the switcher's caption and ring too.
    cx.effect(move || s.wall_focus.set(s.wallpaper.get()));
    // For rendering loops: the wallpaper alone, without the island.
    let bare = std::env::var_os("NOTCH_ISLAND_WALLPAPER_ONLY").is_some();

    let outputs = cx.outputs();
    let primary = cx.memo(move || outputs.with(|all| all.first().map(|o| o.name.clone())));
    cx.per_output(move |cx, o| {
      let name = o.name().to_string();
      let out = o.clone();
      cx.lazy_window(
        move || primary.get().as_deref() == Some(name.as_str()),
        move |cx| {
          let mut windows = ScreenCorners::new(move || if s.corners.get() { CORNER_R } else { 0 })
            .windows(cx, &out);
          if !bare {
            windows.push(notch::window(cx, &out, s));
          }
          windows
        },
      );
      wallpaper::window(cx, o, s.wallpaper)
    });
  });
}

/// Volume and brightness changes open the island for a moment, as on iOS.
fn watch_levels(cx: &Cx, s: State) {
  let sink = cx.audio().default_sink();
  cx.on_change(
    move || sink.with(|s| s.as_ref().map(|s| (s.volume_percent, s.muted))),
    move |_, _| s.flash(Osd::Volume),
  );
  let lights = cx.brightness().devices();
  cx.on_change(
    move || lights.with(|all| all.first().map(|b| b.brightness)),
    move |_, _| s.flash(Osd::Brightness),
  );
}

fn ipc(cx: &Cx, s: State) {
  let view_arg = |args: &[String]| -> Result<Option<View>, String> {
    match args {
      [] => Ok(None),
      [name] => View::parse(name)
        .map(Some)
        .ok_or_else(|| format!("unknown view `{name}`; try {}", view_names())),
      _ => Err("give at most one view".into()),
    }
  };
  cx.ipc("notch", "open", move |args| {
    let view = view_arg(args)?.unwrap_or(s.view.get_untracked());
    s.show(view);
    Ok(view.name().into())
  });
  cx.ipc("notch", "toggle", move |args| {
    let view = view_arg(args)?;
    let current = s.mode_untracked();
    match view {
      Some(v) => s.toggle(v),
      None if !matches!(current, Mode::Open(_)) => s.show(s.view.get_untracked()),
      _ => s.close(),
    }
    Ok(String::new())
  });
  cx.ipc("notch", "close", move |_| {
    s.close();
    s.osd_pinned.set(false);
    s.toast.set(None);
    Ok(String::new())
  });
  cx.ipc("notch", "views", move |_| Ok(view_names()));
  // The names rime's Alt+Tab bind already calls; `crabshell ipc switcher
  // next` works as well.
  cx.ipc("shell", "switcher", move |args| {
    match args {
      [a] if a == "next" => s.sw.step(1),
      [a] if a == "prev" => s.sw.step(-1),
      [a] if a == "toggle" && s.sw.open().get_untracked() => s.sw.cancel(),
      [a] if a == "toggle" => s.sw.step(1),
      [a] if a == "accept" => {
        s.sw.accept();
      }
      _ => return Err("give next, prev, toggle or accept".into()),
    }
    Ok(String::new())
  });
  cx.ipc("shell", "close", move |_| {
    s.close();
    Ok(String::new())
  });
  // The panels rime's Super binds name, mapped to the nearest page.
  cx.ipc("shell", "toggle", move |args| {
    let view = match args {
      [a] if a == "dash" => View::Calendar,
      [a] if a == "cc" => View::Controls,
      [a] if a == "picker" => View::Wallpaper,
      [a] if a == "notifs" => View::Notifications,
      [a] if a == "status" || a == "tray" => View::Status,
      _ => return Err("give dash, cc, picker, notifs or status".into()),
    };
    s.toggle(view);
    Ok(String::new())
  });
  cx.ipc("shell", "launcher", move |args| {
    match launcher_action(s.mode_untracked(), s.clip.get_untracked(), args)? {
      LauncherAction::Close => s.close(),
      LauncherAction::Open { clip } => {
        s.clip.set(clip);
        s.show(View::Launcher);
      }
    }
    Ok(String::new())
  });
  cx.ipc("launcher", "toggle", move |_| {
    s.toggle(View::Launcher);
    Ok(String::new())
  });
  cx.ipc("launcher", "search", move |args| {
    s.show(View::Launcher);
    s.query.set(args.join(" "));
    Ok(String::new())
  });
  cx.ipc("osd", "show", move |args| {
    let kind = match args.first().map(String::as_str) {
      Some("brightness") => Osd::Brightness,
      _ => Osd::Volume,
    };
    s.flash(kind);
    Ok(String::new())
  });
  cx.ipc("osd", "pin", move |_| {
    s.osd_pinned.set(true);
    Ok(String::new())
  });
  cx.ipc("osd", "unpin", move |_| {
    s.osd_pinned.set(false);
    Ok(String::new())
  });
  cx.ipc("notch", "corners", move |args| {
    match args {
      [a] if a == "on" => s.corners.set(true),
      [a] if a == "off" => s.corners.set(false),
      [a] if a == "toggle" => s.corners.update(|c| *c = !*c),
      _ => return Err("give on, off or toggle".into()),
    }
    Ok(
      if s.corners.get_untracked() {
        "on"
      } else {
        "off"
      }
      .into(),
    )
  });
  cx.ipc("dnd", "toggle", move |_| {
    s.dnd.update(|d| *d = !*d);
    Ok(if s.dnd.get_untracked() { "on" } else { "off" }.into())
  });
  let parent = cx.clone();
  cx.ipc("notifications", "demo", move |_| {
    notifications::demo(&parent);
    Ok("sent three sample notifications".into())
  });
  let parent = cx.clone();
  cx.ipc("notifications", "clear-demo", move |_| {
    Ok(format!(
      "dismissed {} sample notifications",
      notifications::clear_demo(&parent)
    ))
  });
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum LauncherAction {
  Close,
  Open { clip: bool },
}

fn launcher_action(
  mode: Mode,
  current_clip: bool,
  args: &[String],
) -> Result<LauncherAction, String> {
  let clip = match args {
    [] => false,
    [a] if a == "apps" => false,
    [a] if a == "clip" => true,
    _ => return Err("give apps or clip".into()),
  };
  if mode == Mode::Open(View::Launcher) && current_clip == clip {
    Ok(LauncherAction::Close)
  } else {
    Ok(LauncherAction::Open { clip })
  }
}

fn view_names() -> String {
  View::ALL.map(View::name).join(", ")
}

#[cfg(test)]
mod tests {
  use super::*;

  #[test]
  fn views_step_and_parse() {
    assert_eq!(View::Launcher.step(-1), View::Power);
    assert_eq!(View::Power.step(1), View::Launcher);
    assert_eq!(View::Media.step(2), View::Notifications);
    assert_eq!(View::Calendar.step(1), View::Status);
    for v in View::ALL {
      assert_eq!(View::parse(v.name()), Some(v));
    }
    assert_eq!(View::parse("CALENDAR"), Some(View::Calendar));
    assert_eq!(View::parse("tray"), Some(View::Status));
    assert_eq!(View::parse("bar"), None);
  }

  #[test]
  fn shell_launcher_toggles_and_switches_modes() {
    let args = |s: &[&str]| s.iter().map(|a| (*a).to_string()).collect::<Vec<_>>();
    assert_eq!(
      launcher_action(Mode::Rest, false, &args(&[])),
      Ok(LauncherAction::Open { clip: false })
    );
    assert_eq!(
      launcher_action(Mode::Rest, false, &args(&["apps"])),
      Ok(LauncherAction::Open { clip: false })
    );
    assert_eq!(
      launcher_action(Mode::Rest, false, &args(&["clip"])),
      Ok(LauncherAction::Open { clip: true })
    );
    assert_eq!(
      launcher_action(Mode::Open(View::Calendar), false, &args(&["apps"])),
      Ok(LauncherAction::Open { clip: false })
    );
    assert_eq!(
      launcher_action(Mode::Open(View::Launcher), false, &args(&["apps"])),
      Ok(LauncherAction::Close)
    );
    assert_eq!(
      launcher_action(Mode::Open(View::Launcher), false, &args(&[])),
      Ok(LauncherAction::Close)
    );
    assert_eq!(
      launcher_action(Mode::Open(View::Launcher), true, &args(&["clip"])),
      Ok(LauncherAction::Close)
    );
    assert_eq!(
      launcher_action(Mode::Open(View::Launcher), false, &args(&["clip"])),
      Ok(LauncherAction::Open { clip: true })
    );
    assert_eq!(
      launcher_action(Mode::Open(View::Launcher), true, &args(&["apps"])),
      Ok(LauncherAction::Open { clip: false })
    );
    assert_eq!(
      launcher_action(Mode::Open(View::Launcher), true, &args(&[])),
      Ok(LauncherAction::Open { clip: false })
    );
    assert!(launcher_action(Mode::Rest, false, &args(&["other"])).is_err());
    assert!(launcher_action(Mode::Rest, false, &args(&["apps", "clip"])).is_err());
  }
}
