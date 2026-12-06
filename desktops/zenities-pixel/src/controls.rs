//! State shared by the bar and the panels.

use crate::pixel::{self, Bitmap};
use crate::theme::*;
use crabshell::prelude::*;

/// The panels that drop from the bar, at most one open at a time.
#[derive(Clone, Copy)]
pub enum Panel {
  Launcher,
  Actions,
  System,
  Music,
  Calendar,
  Wallpaper,
  Notifs,
  Clipboard,
  Dashboard,
}

/// Each panel's IPC name, in `Panel` order: `crabshell ipc launcher open`.
pub const PANELS: [&str; 9] = [
  "launcher",
  "actions",
  "system",
  "music",
  "calendar",
  "wallpaper",
  "notifs",
  "clipboard",
  "dashboard",
];

/// Provided once from the root closure.
#[derive(Clone, Copy)]
pub struct Shell {
  /// Each panel's open signal, from `cx.popover_group`.
  pub panels: [Signal<bool>; 9],
  /// Keeps the screen awake through the bar's idle inhibitor.
  pub caffeine: Signal<bool>,
  /// The wallpaper's file name, kept across restarts.
  pub wallpaper: Signal<String>,
  /// The weather location, or `"UNSET"` when no forecast should be fetched.
  pub weather_location: Signal<String>,
  /// Do Not Disturb: notifications skip their popups.
  pub dnd: Signal<bool>,
  /// Whether the session is locked.
  pub locked: Signal<bool>,
}

impl Shell {
  pub fn panel(&self, which: Panel) -> Signal<bool> {
    self.panels[which as usize]
  }
}

pub fn shell(cx: &Cx) -> Shell {
  *cx
    .service::<Shell>()
    .expect("the root closure provides Shell")
}

pub fn toggle(cx: &Cx, which: Panel) {
  shell(cx).panel(which).update(|open| *open = !*open);
}

/// The desktop's Hyprland binds call the `shell` IPC names of the
/// maintainer's main config; each opens the nearest thing here.
pub fn keybinds(cx: &Cx) {
  let shell = shell(cx);
  let switcher = cx.window_switcher();
  let arg = |args: &[String]| args.first().cloned().unwrap_or_default();
  cx.ipc("shell", "toggle", move |args| {
    let which = match arg(args).as_str() {
      "dash" => Panel::Dashboard,
      "cc" => Panel::Actions,
      "picker" => Panel::Wallpaper,
      "notifs" => Panel::Notifs,
      other => return Err(format!("no panel {other:?}")),
    };
    shell.panel(which).update(|open| *open = !*open);
    Ok(String::new())
  });
  cx.ipc("shell", "launcher", move |args| {
    let which = match arg(args).as_str() {
      "" | "apps" => Panel::Launcher,
      "clip" => Panel::Clipboard,
      other => return Err(format!("no launcher mode {other:?}")),
    };
    shell.panel(which).update(|open| *open = !*open);
    Ok(String::new())
  });
  cx.ipc("shell", "switcher", move |args| {
    match arg(args).as_str() {
      "next" => switcher.step(1),
      "prev" => switcher.step(-1),
      "toggle" if switcher.open().get_untracked() => switcher.cancel(),
      "toggle" => switcher.step(1),
      other => return Err(format!("no switcher function {other:?}")),
    }
    Ok(String::new())
  });
  cx.ipc("shell", "close", move |_| {
    for open in shell.panels {
      open.set(false);
    }
    switcher.cancel();
    Ok(String::new())
  });
  let location = shell.weather_location;
  cx.ipc("weather", "set", move |args| {
    let next = normalize_weather_location(&args.join(" "));
    location.set(next.clone());
    Ok(next)
  });
  cx.ipc("weather", "clear", move |_| {
    location.set(WEATHER_UNSET.to_owned());
    Ok(WEATHER_UNSET.to_owned())
  });
  cx.ipc("weather", "get", move |_| {
    Ok(normalize_weather_location(&location.get_untracked()))
  });
}

pub const WEATHER_UNSET: &str = "UNSET";

/// The trimmed place to fetch weather for, or `None` when empty or `"UNSET"`
/// (case-insensitive).
pub fn weather_place(raw: &str) -> Option<String> {
  let trimmed = raw.trim();
  if trimmed.is_empty() || trimmed.eq_ignore_ascii_case(WEATHER_UNSET) {
    None
  } else {
    Some(trimmed.to_owned())
  }
}

/// Normalizes a user-supplied place for storage: trimmed, or `"UNSET"` when unset.
pub fn normalize_weather_location(raw: &str) -> String {
  weather_place(raw).unwrap_or_else(|| WEATHER_UNSET.to_owned())
}

pub fn muted(cx: &Cx) -> Memo<bool> {
  let sink = cx.audio().default_sink();
  cx.memo(move || sink.with(|s| s.as_ref().is_some_and(|s| s.muted)))
}

pub fn wifi_on(cx: &Cx) -> ReadSignal<bool> {
  cx.network().wifi_enabled()
}

pub fn toggle_wifi(cx: &Cx) {
  let network = cx.network();
  let on = network.wifi_enabled().get_untracked();
  network.set_wifi_enabled(!on);
}

pub fn bluetooth_on(cx: &Cx) -> Memo<bool> {
  let adapters = cx.bluetooth().adapters();
  cx.memo(move || adapters.with(|all| all.iter().any(|a| a.powered)))
}

pub fn toggle_bluetooth(cx: &Cx) {
  let bluetooth = cx.bluetooth();
  let first = bluetooth
    .adapters()
    .with_untracked(|all| all.first().map(|a| (a.path.clone(), a.powered)));
  if let Some((path, powered)) = first {
    bluetooth.set_powered(&path, !powered);
  }
}

/// The first backlight's brightness in percent, or `None` without one.
pub fn backlight_percent(all: &[Backlight]) -> Option<u32> {
  let b = all.first()?;
  Some((b.brightness as u64 * 100 / b.max_brightness.max(1) as u64) as u32)
}

/// Saves a shot of `output`, or of a region picked with slurp, into
/// `~/Pictures/Screenshots` and copies it.
pub fn screenshot(cx: &Cx, output: Option<&str>) {
  cx.exec_detached([
        "sh",
        "-c",
        "d=\"${XDG_PICTURES_DIR:-$HOME/Pictures}/Screenshots\"; mkdir -p \"$d\" || exit; \
         f=\"$d/$(date +%Y-%m-%d_%H-%M-%S).png\"; \
         if [ -n \"$1\" ]; then grim -o \"$1\" \"$f\"; else g=$(slurp) && grim -g \"$g\" \"$f\"; fi \
         && wl-copy --type image/png < \"$f\"",
        "sh",
        output.unwrap_or_default(),
    ]);
}

/// The player to show: a playing one first, then any.
pub fn player(cx: &Cx) -> Memo<Option<Player>> {
  let players = cx.mpris().players();
  cx.memo(move || {
    players.with(|all| {
      all
        .iter()
        .find(|p| p.status == PlaybackStatus::Playing)
        .or(all.first())
        .cloned()
    })
  })
}

pub fn art(cx: &Cx, player: Memo<Option<Player>>) -> Memo<Option<std::path::PathBuf>> {
  let url =
    cx.memo(move || player.with(|p| p.as_ref().map(|p| p.art_url.clone()).unwrap_or_default()));
  let file = cx.cover_art(move || url.get());
  cx.memo(move || file.get())
}

/// A tile holding one icon.
pub fn tile(
  bitmap: impl Fn() -> Bitmap + 'static,
  on: impl Fn() -> bool + 'static,
  width: f32,
  height: f32,
  click: impl Fn(&Cx) + 'static,
) -> Button {
  Button::new(pixel::icon(
    bitmap,
    pxf(1.0),
    move || if on() { TEXT } else { OFF },
  ))
  .style(TILE_BOX.width(width).height(height))
  .hover_style(TILE_HOVER_STYLE)
  .on_click(click)
}

#[cfg(test)]
mod tests {
  use super::*;

  #[test]
  fn backlight_percent_rounds_down_and_survives_a_zero_max() {
    let light = |brightness, max_brightness| Backlight {
      name: "intel_backlight".into(),
      brightness,
      max_brightness,
    };
    assert_eq!(backlight_percent(&[]), None);
    assert_eq!(backlight_percent(&[light(19200, 19200)]), Some(100));
    assert_eq!(backlight_percent(&[light(9599, 19200)]), Some(49));
    assert_eq!(backlight_percent(&[light(0, 0)]), Some(0));
  }

  #[test]
  fn weather_location_treats_blank_and_unset_as_none() {
    assert_eq!(weather_place(""), None);
    assert_eq!(weather_place("   "), None);
    assert_eq!(weather_place("UNSET"), None);
    assert_eq!(weather_place(" unset "), None);
    assert_eq!(weather_place("  Tokyo  "), Some("Tokyo".into()));
    assert_eq!(normalize_weather_location(""), "UNSET");
    assert_eq!(normalize_weather_location("unset"), "UNSET");
    assert_eq!(normalize_weather_location(" Tel Aviv "), "Tel Aviv");
  }
}
