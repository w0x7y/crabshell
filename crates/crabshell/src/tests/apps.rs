//! An app's icon and a notification's window, from realistic app ids,
//! desktop entries and notifications.

use crabshell_ui::IconSource;
use crabshell_wayland::Toplevel;

use crate::apps::notification_toplevel;

/// `cx.app_icon` for an app whose desktop entry's icon is `entry`.
fn app_icon(name: &str, entry: Option<&str>, in_theme: fn(&str) -> bool) -> Option<IconSource> {
  crate::apps::app_icon(
    name,
    |_| entry.map(str::to_owned),
    in_theme,
    |path| path.is_file() && !path.ends_with("refused.svg"),
  )
}

fn window(id: u64, app_id: &str, title: &str) -> Toplevel {
  Toplevel {
    id,
    title: title.into(),
    app_id: app_id.into(),
    outputs: vec!["DP-1".into()],
    activated: false,
    maximized: false,
    minimized: false,
    fullscreen: false,
    parent: None,
    hyprland_address: None,
    workspace: None,
    rect: None,
    hidden: false,
  }
}

fn name(name: &str) -> Option<IconSource> {
  Some(IconSource::Name(name.into()))
}

/// The icon theme the icon tests look names up in.
fn theme(name: &str) -> bool {
  [
    "firefox",
    "org.gnome.Nautilus",
    "spotify",
    "steam-symbolic",
    "dialog-information",
  ]
  .contains(&name)
}

#[test]
fn an_app_icon_comes_from_its_desktop_entry_then_its_own_names() {
  // The entry's icon, when the theme has it.
  assert_eq!(app_icon("firefox", Some("firefox"), theme), name("firefox"));
  assert_eq!(
    app_icon("org.gnome.Nautilus", Some("org.gnome.Nautilus"), theme),
    name("org.gnome.Nautilus")
  );
  // An X11 class, before the desktop entries load or without one.
  assert_eq!(app_icon("Spotify", None, theme), name("spotify"));
  // The entry names an icon the theme lacks, and the app id is there.
  assert_eq!(
    app_icon("spotify", Some("spotify-client"), theme),
    name("spotify")
  );
  // Only the symbolic icon is installed.
  assert_eq!(
    app_icon("Steam", Some("steam"), theme),
    name("steam-symbolic")
  );
  // A theme icon's own name, as a notification sends it.
  assert_eq!(
    app_icon("dialog-information", None, theme),
    name("dialog-information")
  );
  assert_eq!(app_icon("unknown-app", Some("unknown-app"), theme), None);
  assert_eq!(app_icon("", None, theme), None);
  assert_eq!(app_icon("  ", Some("firefox"), theme), None);
  assert_eq!(app_icon("icons/x.png", None, |_| true), None);
}

#[test]
fn an_app_icon_may_be_a_file() {
  let dir = std::env::temp_dir().join(format!("crabshell-app-icon-{}", std::process::id()));
  std::fs::create_dir_all(&dir).expect("a temporary directory");
  let file = dir.join("my app.png");
  std::fs::write(&file, b"png").expect("a temporary file");
  let missing = dir.join("missing.png");
  let shown = file.to_str().expect("a UTF-8 path");
  let file_icon = Some(IconSource::File(file.clone()));

  // A desktop entry whose `Icon` is a path.
  assert_eq!(app_icon("my-app", Some(shown), theme), file_icon);
  // A notification's icon, as a path or a `file://` URI.
  assert_eq!(app_icon(shown, None, theme), file_icon);
  let uri = format!("file://{}", shown.replace(' ', "%20"));
  assert_eq!(app_icon(&uri, None, theme), file_icon);
  // A file that isn't there gives nothing, or the app's own names.
  let gone = missing.to_str().expect("a UTF-8 path");
  assert_eq!(app_icon(gone, None, |_| true), None);
  assert_eq!(app_icon("firefox", Some(gone), theme), name("firefox"));
  assert_eq!(
    app_icon("/nonexistent/x.png", None, theme),
    None::<IconSource>
  );
  // A file an `Icon` would refuse counts as missing, as a theme's does.
  let refused = dir.join("refused.svg");
  std::fs::write(&refused, b"svg").expect("a temporary file");
  let refused = refused.to_str().expect("a UTF-8 path");
  assert_eq!(app_icon(refused, None, |_| true), None);
  assert_eq!(app_icon("firefox", Some(refused), theme), name("firefox"));
  std::fs::remove_dir_all(&dir).expect("removing the temporary directory");
}

/// The desktop entry each key names, as `DesktopEntries::lookup` and a
/// match on an entry's name find it, for the entries the tests have.
fn entries(key: &str) -> Option<String> {
  let entry = match key.to_lowercase().as_str() {
    "code" | "visual studio code" => "code",
    "signal" | "signal-desktop" => "signal-desktop",
    "org.telegram.desktop" | "telegram" | "telegramdesktop" => "org.telegram.desktop",
    "firefox" | "org.mozilla.firefox" => "firefox",
    "librewolf" => "librewolf",
    _ => return None,
  };
  Some(entry.to_owned())
}

fn no_entries(_: &str) -> Option<String> {
  None
}

fn desktop() -> Vec<Toplevel> {
  vec![
    window(1, "kitty", "~/src/crabshell"),
    window(2, "firefox", "Crabshell docs — Mozilla Firefox"),
    window(3, "librewolf", "GitHub — LibreWolf"),
    window(4, "discord", "#general | Discord"),
    window(5, "code", "apps.rs - crabshell - Visual Studio Code"),
    window(6, "signal", "Signal"),
    window(7, "org.telegram.desktop", "Telegram"),
    window(8, "com.mitchellh.ghostty", "nvim"),
    window(9, "org.mozilla.Thunderbird", "Inbox - Mozilla Thunderbird"),
    window(10, "foot", "aerc"),
  ]
}

#[test]
fn browsers_find_their_own_window() {
  let list = desktop();
  for lookup in [entries, no_entries] {
    let found = |hint, name| notification_toplevel(&list, hint, name, lookup);
    assert_eq!(found("firefox", "Firefox"), Some(2));
    assert_eq!(found("", "Firefox"), Some(2));
    assert_eq!(found("librewolf.desktop", "LibreWolf"), Some(3));
    assert_eq!(found("", "LibreWolf"), Some(3));
  }
  // A Flatpak Firefox's app id.
  let flatpak = vec![window(1, "org.mozilla.firefox", "Mozilla Firefox")];
  assert_eq!(
    notification_toplevel(&flatpak, "", "Firefox", no_entries),
    Some(1)
  );
  assert_eq!(
    notification_toplevel(&flatpak, "firefox", "Firefox", entries),
    Some(1)
  );
}

#[test]
fn electron_apps_find_their_window() {
  let list = desktop();
  for lookup in [entries, no_entries] {
    let found = |hint, name| notification_toplevel(&list, hint, name, lookup);
    assert_eq!(found("discord", "Discord"), Some(4));
    assert_eq!(found("code", "Code"), Some(5));
    // Signal's entry is `signal-desktop` and its window `signal`.
    assert_eq!(found("signal-desktop", "Signal"), Some(6));
  }
  // An app id that says nothing, so the title names the app.
  let generic = vec![
    window(1, "kitty", "~"),
    window(2, "electron", "notes - Obsidian v1.5.3"),
  ];
  assert_eq!(
    notification_toplevel(&generic, "", "Obsidian", no_entries),
    Some(2)
  );
}

#[test]
fn terminals_find_their_window() {
  let list = desktop();
  let found = |hint, name| notification_toplevel(&list, hint, name, no_entries);
  assert_eq!(found("com.mitchellh.ghostty", "Ghostty"), Some(8));
  assert_eq!(found("", "kitty"), Some(1));
  // A program in a terminal, named in the terminal's title.
  assert_eq!(found("", "aerc"), Some(10));
  // `notify-send` from a shell has no window of its own.
  assert_eq!(found("", "notify-send"), None);
}

#[test]
fn an_app_id_unlike_the_app_name_still_finds_its_window() {
  // Only the desktop entries tie these names to the app ids: VS Code's
  // title is set to leave its name out, and Telegram's shows the chat.
  let list = vec![
    window(1, "kitty", "~"),
    window(2, "code", "apps.rs - crabshell"),
    window(3, "org.telegram.desktop", "Saved Messages"),
  ];
  let found = |hint, name| notification_toplevel(&list, hint, name, entries);
  assert_eq!(found("", "Visual Studio Code"), Some(2));
  assert_eq!(found("", "Telegram"), Some(3));
  let found = |hint, name| notification_toplevel(&list, hint, name, no_entries);
  assert_eq!(found("", "Visual Studio Code"), None);
  assert_eq!(found("", "Telegram"), None);
  let list = desktop();
  // These need no entries.
  let found = |hint, name| notification_toplevel(&list, hint, name, no_entries);
  assert_eq!(found("org.telegram.desktop", "Telegram Desktop"), Some(7));
  assert_eq!(found("org.telegram.desktop.desktop", ""), Some(7));
  assert_eq!(found("", "Thunderbird"), Some(9));
  // Telegram's X11 class, which has no dots or spaces.
  let x11 = vec![window(1, "TelegramDesktop", "Telegram")];
  assert_eq!(
    notification_toplevel(&x11, "", "Telegram Desktop", no_entries),
    Some(1)
  );
}

#[test]
fn a_generic_last_part_or_a_short_name_matches_nothing() {
  let list = vec![
    window(1, "remote-desktop", "Desktop Viewer"),
    window(2, "org.kde.desktop", "Desktop"),
    window(3, "kitty", "make && ./a.out"),
  ];
  let found = |hint, name| notification_toplevel(&list, hint, name, no_entries);
  assert_eq!(found("org.telegram.desktop", "Telegram Desktop"), None);
  // "a" is in the title, but too short to say anything.
  assert_eq!(found("", "a"), None);
  // A name that is only part of a word in a title.
  assert_eq!(found("", "mak"), None);
  assert_eq!(found("", ""), None);
  assert_eq!(found(".desktop", " "), None);
}

#[test]
fn the_focused_window_wins_among_an_apps_windows() {
  let mut list = vec![
    window(1, "firefox", "One — Mozilla Firefox"),
    window(2, "firefox", "Two — Mozilla Firefox"),
    window(3, "firefox", "Three — Mozilla Firefox"),
  ];
  let found = |list: &[Toplevel]| notification_toplevel(list, "firefox", "Firefox", entries);
  assert_eq!(found(&list), Some(1));
  list[1].activated = true;
  assert_eq!(found(&list), Some(2));
}

#[test]
fn a_stronger_rule_beats_an_earlier_window() {
  // The terminal's title names Firefox, but the browser's app id does.
  let list = vec![
    window(1, "kitty", "man firefox"),
    window(2, "firefox", "Mozilla Firefox"),
  ];
  assert_eq!(
    notification_toplevel(&list, "", "Firefox", no_entries),
    Some(2)
  );
}
