//! The control center, the `actions` panel: toggles, levels, the power
//! profile and the session.

use crate::controls;
use crate::panels::{self, EDGE, TOP};
use crate::pixel::{self, Bitmap};
use crate::theme::*;
use crabshell::prelude::*;

/// The panel's inside: two 86 px toggles and their gap, before the zoom.
const INNER: f32 = pxf(176.0);

/// A toggle or an action: a pixel icon and a word, lit while on.
fn action(
  bitmap: impl Fn() -> Bitmap + 'static,
  text: impl Fn() -> String + 'static,
  on: impl Fn() -> bool + Copy + 'static,
  click: impl Fn(&Cx) + 'static,
) -> Button {
  Button::new(
    Row::new()
      .style(Style::new().width(pxf(76.0)))
      .gap(px(5))
      .align(Align::Center)
      .child(pixel::icon(
        bitmap,
        pxf(1.0),
        move || if on() { TEXT } else { OFF },
      ))
      .child(
        Text::new(text)
          .elide(Elide::End)
          .style(move || ink(if on() { TEXT } else { MUTED }).max_width(pxf(64.0))),
      ),
  )
  .style(TILE_BOX.padding(px(4), px(5)))
  .hover_style(TILE_HOVER_STYLE)
  .on_click(click)
}

pub fn actions(cx: &Cx, output: &Output, open: Signal<bool>) -> PanelWindow {
  let wifi = controls::wifi_on(cx);
  let bt = controls::bluetooth_on(cx);
  let muted = controls::muted(cx);
  let source = cx.audio().default_source();
  let mic_muted = cx.memo(move || source.with(|s| s.as_ref().is_some_and(|s| s.muted)));
  let shell = controls::shell(cx);
  let (caffeine, dnd) = (shell.caffeine, shell.dnd);
  let name = output.name();

  let toggles = Grid::new()
    .columns(2)
    .gap(px(4))
    .child(action(
      move || {
        if wifi.get() {
          pixel::WIFI
        } else {
          pixel::WIFI_OFF
        }
      },
      move || if wifi.get() { "wi-fi" } else { "wi-fi off" }.into(),
      move || wifi.get(),
      controls::toggle_wifi,
    ))
    .child(action(
      || pixel::BLUETOOTH,
      move || if bt.get() { "bt" } else { "bt off" }.into(),
      move || bt.get(),
      controls::toggle_bluetooth,
    ))
    .child(action(
      move || {
        if muted.get() {
          pixel::MUTED
        } else {
          pixel::VOLUME
        }
      },
      move || if muted.get() { "muted" } else { "sound" }.into(),
      move || !muted.get(),
      |cx| cx.audio().toggle_mute(),
    ))
    .child(action(
      || pixel::MIC,
      move || if mic_muted.get() { "mic off" } else { "mic" }.into(),
      move || !mic_muted.get(),
      toggle_mic,
    ))
    .child(action(
      || pixel::EYE,
      move || if caffeine.get() { "awake" } else { "caffeine" }.into(),
      move || caffeine.get(),
      move |_| caffeine.update(|on| *on = !*on),
    ))
    .child(action(
      move || {
        if dnd.get() {
          pixel::BELL_OFF
        } else {
          pixel::BELL
        }
      },
      move || if dnd.get() { "quiet" } else { "alerts" }.into(),
      move || !dnd.get(),
      move |_| dnd.update(|on| *on = !*on),
    ))
    .child(action(
      || pixel::CAMERA,
      || "snapshot".into(),
      || true,
      move |cx| {
        open.set(false);
        let name = name.clone();
        cx.after_hidden(open, move |cx| controls::screenshot(cx, Some(&name)));
      },
    ))
    .child(action(
      || pixel::CROP,
      || "region".into(),
      || true,
      move |cx| {
        open.set(false);
        cx.after_hidden(open, |cx| controls::screenshot(cx, None));
      },
    ));

  let card = Column::new()
    .style(CARD)
    .padding(px(6), px(6))
    .gap(px(5))
    .child(toggles)
    .child(levels(cx))
    .child(drawers(cx))
    .child(profiles(cx))
    .child(session(cx, open));
  panels::window(
    output,
    Edge::Top | Edge::Right,
    Margins::new(TOP, EDGE, 0, 0),
    card,
  )
}

fn toggle_mic(cx: &Cx) {
  let audio = cx.audio();
  if let Some(s) = audio.default_source().get_untracked() {
    audio.set_source_mute(&s.name, !s.muted);
  }
}

// ------------------------------------------------------------------ levels

/// A block slider on a level the system holds: `read` gives it, or `None`
/// while there is nothing to set, and `write` sets it. A set shows in
/// `read` at once and its late echoes are passed over, so a held handle
/// isn't pulled back.
pub fn level(
  cx: &Cx,
  read: impl Fn() -> Option<u32> + Copy + 'static,
  write: impl Fn(&Cx, u32) + 'static,
  width: f32,
) -> Row {
  let value = cx.signal(0.0_f32);
  cx.effect(move || {
    if let Some(v) = read() {
      value.set(v as f32);
    }
  });
  let parent = cx.clone();
  cx.effect(move || {
    let v = value.get().round() as u32;
    if untrack(read).is_some_and(|now| now != v) {
      write(&parent, v);
    }
  });
  Row::new()
    .gap(px(4))
    .align(Align::Center)
    .child(
      Slider::new(value)
        .range(0.0, 100.0)
        .step(1.0)
        .wheel_step(5.0)
        .enabled(move || read().is_some())
        .style(
          Style::new()
            .background(TRACK_DARK)
            .width(width)
            .height(pxf(3.0)),
        )
        .fill_style(Style::new().background(TEAL))
        .handle_style(
          Style::new()
            .background(PEACH)
            .width(pxf(4.0))
            .height(pxf(7.0)),
        ),
    )
    .child(
      Text::new(move || read().map_or("--".into(), |v| format!("{v}")))
        .style(ink(TEXT_SOFT).width(pxf(20.0)).text_align(TextAlign::End)),
    )
}

/// An icon that toggles a mute, then a level.
fn level_row(icon: Button, level: Row) -> Row {
  Row::new()
    .gap(px(5))
    .align(Align::Center)
    .child(icon)
    .child(level)
}

fn icon_button(
  bitmap: impl Fn() -> Bitmap + 'static,
  lit: impl Fn() -> bool + 'static,
  click: impl Fn(&Cx) + 'static,
) -> Button {
  Button::new(pixel::icon(bitmap, pxf(1.0), move || {
    if lit() { TEXT } else { OFF }
  }))
  .style(Style::new().padding(px(2), px(2)).radius(TILE_RADIUS))
  .hover_style(TILE_HOVER_STYLE)
  .on_click(click)
}

/// The slider's width: the inside less an icon button and the number.
const SLIDER_W: f32 = INNER - pxf(11.0 + 5.0 + 4.0 + 20.0);

/// Speaker, microphone and, with a backlight, screen brightness.
fn levels(cx: &Cx) -> Column {
  let audio = cx.audio();
  let sink = audio.default_sink();
  let source = audio.default_source();
  let backlights = cx.brightness().devices();
  let speaker = level(
    cx,
    move || sink.with(|s| s.as_ref().map(|s| s.volume_percent)),
    move |cx, v| {
      if let Some(s) = sink.get_untracked() {
        cx.audio().set_sink_volume(&s.name, v);
      }
    },
    SLIDER_W,
  );
  let mic = level(
    cx,
    move || source.with(|s| s.as_ref().map(|s| s.volume_percent)),
    move |cx, v| {
      if let Some(s) = source.get_untracked() {
        cx.audio().set_source_volume(&s.name, v);
      }
    },
    SLIDER_W,
  );
  let screen = level(
    cx,
    move || backlights.with(|all| controls::backlight_percent(all)),
    move |cx, v| {
      if let Some(b) = backlights.with_untracked(|all| all.first().cloned()) {
        let raw = (v as u64 * b.max_brightness as u64 / 100) as u32;
        // Never fully dark, so the screen stays usable.
        cx.brightness().set(&b.name, raw.max(1));
      }
    },
    SLIDER_W,
  );
  let muted = move || sink.with(|s| s.as_ref().is_some_and(|s| s.muted));
  let mic_muted = move || source.with(|s| s.as_ref().is_some_and(|s| s.muted));
  Column::new()
    .gap(px(2))
    .child(level_row(
      icon_button(
        move || if muted() { pixel::MUTED } else { pixel::VOLUME },
        move || !muted(),
        |cx| cx.audio().toggle_mute(),
      )
      .accessible_name("Mute"),
      speaker,
    ))
    .child(level_row(
      icon_button(|| pixel::MIC, move || !mic_muted(), toggle_mic)
        .accessible_name("Mute the microphone"),
      mic,
    ))
    .child(
      level_row(
        icon_button(|| pixel::SUN, || true, |_| {}).accessible_name("Brightness"),
        screen,
      )
      .visible(move || backlights.with(|all| !all.is_empty())),
    )
}

// ----------------------------------------------------------------- drawers

/// The lists a tab opens under the levels, one at a time.
#[derive(Clone, Copy, PartialEq, Eq, Hash)]
enum Drawer {
  Networks,
  Devices,
  Mixer,
}

/// A small text tile, lit while `on`.
fn chip(label: impl Fn() -> String + 'static, on: impl Fn() -> bool + Copy + 'static) -> Button {
  Button::new(Text::new(label).style(move || ink(if on() { INK } else { TEXT_SOFT })))
    .style(move || {
      TILE_BOX
        .padding(px(2), px(5))
        .background(if on() { TEAL } else { TILE })
    })
    .hover_style(move || if on() { Style::new() } else { TILE_HOVER_STYLE })
}

/// Three tabs and the drawer of the one picked. A drawer exists only
/// while it shows, so Wi-Fi scans and Bluetooth discovery stop with it.
fn drawers(cx: &Cx) -> Column {
  let shown = cx.signal(None::<Drawer>);
  let tab = |drawer: Drawer, label: &'static str| {
    let on = move || shown.get() == Some(drawer);
    chip(move || label.into(), on)
      .style(move || {
        TILE_BOX
          .padding(px(2), 0)
          .grow(1.0)
          .background(if on() { TEAL } else { TILE })
      })
      .on_click(move |_| {
        shown.update(|s| {
          *s = if *s == Some(drawer) {
            None
          } else {
            Some(drawer)
          }
        })
      })
  };
  Column::new()
    .gap(px(4))
    .child(
      Row::new()
        .gap(px(4))
        .style(Style::new().width(INNER))
        .child(tab(Drawer::Networks, "networks"))
        .child(tab(Drawer::Devices, "devices"))
        .child(tab(Drawer::Mixer, "mixer")),
    )
    .child(Column::new().children_keyed(
      move || shown.get().into_iter().collect(),
      |d| *d,
      |cx, drawer| match drawer.get_untracked() {
        Drawer::Networks => networks(cx),
        Drawer::Devices => devices(cx),
        Drawer::Mixer => mixer(cx),
      },
    ))
}

/// A list row: an icon, a name and a tag at the right.
fn list_row(
  icon: Image,
  name: impl Fn() -> String + 'static,
  tag: impl Fn() -> String + 'static,
  lit: impl Fn() -> bool + Copy + 'static,
) -> Button {
  Button::new(
    Row::new()
      .gap(px(5))
      .align(Align::Center)
      // Room on the right for the list's scroll bar.
      .style(Style::new().width(INNER - pxf(14.0)))
      .child(icon)
      .child(
        Text::new(name)
          .elide(Elide::End)
          .style(move || ink(if lit() { TEAL } else { TEXT_SOFT }).max_width(pxf(110.0))),
      )
      .child(Spacer::new())
      .child(Text::new(tag).style(ink(MUTED))),
  )
  .style(Style::new().padding(px(2), px(5)).radius(TILE_RADIUS))
  .hover_style(PLAIN_HOVER)
}

/// A list that scrolls past four rows.
fn scroll(list: Column) -> ScrollView {
  ScrollView::new(list).style(Style::new().max_height(pxf(76.0)).width(INNER))
}

/// Ethernet's state, the Wi-Fi networks in reach, and a password field for
/// a secured one joined the first time. Networks are scanned for while
/// this drawer shows.
fn networks(cx: &Cx) -> Column {
  let network = cx.network();
  network.scanner();
  let devices = network.devices();
  let saved = network.saved_connections();
  let found = network.wifi_networks();
  let asking = cx.signal(None::<WifiNetwork>);
  let password = cx.signal(String::new());
  let wired = cx.memo(move || {
    devices.with(|all| {
      let d = all.iter().find(|d| d.kind == NetworkKind::Ethernet)?;
      Some(match d.state {
        NetworkState::Connected if d.link_speed > 0 => {
          format!("wired: {} Mb/s", d.link_speed)
        }
        NetworkState::Connected => "wired: connected".into(),
        NetworkState::Connecting => "wired: connecting".into(),
        _ if !d.has_link => "wired: unplugged".into(),
        _ => "wired: off".into(),
      })
    })
  });
  let failed = cx.memo(move || {
    devices.with(|all| {
      let d = all.iter().find(|d| d.kind == NetworkKind::Wifi)?;
      if d.state == NetworkState::Connected {
        return None;
      }
      Some(match d.fail_reason? {
        ConnectionFailReason::NoSecrets => "a password is needed",
        ConnectionFailReason::WifiAuthTimeout => "no answer: check the password",
        ConnectionFailReason::WifiNetworkLost => "the network went out of reach",
        ConnectionFailReason::WifiClientFailed | ConnectionFailReason::WifiClientDisconnected => {
          "wi-fi failed to connect"
        }
        ConnectionFailReason::Unknown => "couldn't connect",
      })
    })
  });
  let sorted = cx.memo(move || {
    let mut all: Vec<WifiNetwork> =
      found.with(|all| all.iter().filter(|w| !w.ssid.is_empty()).cloned().collect());
    all.sort_by(|a, b| {
      b.connected
        .cmp(&a.connected)
        .then(b.strength.cmp(&a.strength))
    });
    all
  });
  let join = move |cx: &Cx| {
    if let Some(w) = asking.get_untracked() {
      cx.network().connect(&w, Some(&password.get_untracked()));
      password.set(String::new());
      asking.set(None);
    }
  };
  let rows = Column::new().children_keyed(
    move || sorted.get(),
    |w| (w.device.clone(), w.ssid.clone()),
    move |_cx, w| {
      let known = move || {
        let ssid = w.with(|w| w.ssid.clone());
        saved.with(|all| all.iter().any(|c| c.ssid.as_deref() == Some(ssid.as_str())))
      };
      let connected = move || w.with(|w| w.connected);
      list_row(
        pixel::icon(
          || pixel::WIFI,
          pxf(1.0),
          move || match w.with(|w| w.strength) {
            67.. => TEXT,
            34.. => TEXT_SOFT,
            _ => MUTED,
          },
        ),
        move || w.with(|w| w.ssid.clone()),
        move || {
          if connected() {
            "on"
          } else if known() {
            "saved"
          } else if w.with(|w| w.secured) {
            "lock"
          } else {
            "open"
          }
          .into()
        },
        connected,
      )
      .on_click(move |cx| {
        let w = w.get_untracked();
        if w.connected {
          asking.set(None);
          cx.network().disconnect(&w.device);
        } else if !w.secured || untrack(known) {
          asking.set(None);
          cx.network().connect(&w, None);
        } else {
          password.set(String::new());
          asking.set(Some(w));
        }
      })
    },
  );
  Column::new()
    .gap(px(3))
    .child(
      Text::new(move || wired.get().unwrap_or_default())
        .style(ink(TAN))
        .visible(move || wired.with(Option::is_some)),
    )
    .child(scroll(rows).visible(move || !sorted.with(Vec::is_empty)))
    .child(
      Text::new("no networks in reach")
        .style(ink(MUTED))
        .visible(move || sorted.with(Vec::is_empty)),
    )
    .child(
      Column::new()
        .gap(px(2))
        .visible(move || asking.with(Option::is_some))
        .child(
          Text::new(move || {
            asking
              .with(|w| w.as_ref().map(|w| format!("password for {}", w.ssid)))
              .unwrap_or_default()
          })
          .elide(Elide::End)
          .style(ink(TAN).max_width(INNER)),
        )
        .child(
          Row::new()
            .gap(px(4))
            .align(Align::Center)
            .child(
              TextInput::new(password)
                .password(true)
                .focus(true)
                .selection_color(TEAL.with_alpha(0.4))
                .on_accept(move |cx, _| join(cx))
                .style(
                  TILE_BOX
                    .padding(px(2), px(5))
                    .width(pxf(40.0))
                    .grow(1.0)
                    .color(TEXT),
                ),
            )
            .child(chip(|| "join".into(), || true).on_click(join)),
        ),
    )
    .child(
      Text::new(move || failed.get().unwrap_or_default().to_owned())
        .max_lines(2)
        .style(ink(PEACH).width(INNER))
        .visible(move || failed.with(Option::is_some)),
    )
}

/// Bluetooth devices, paired first. A click connects, disconnects or
/// pairs; the pairing dialog takes it from there. Scan looks for new ones
/// while this drawer shows.
fn devices(cx: &Cx) -> Column {
  let bluetooth = cx.bluetooth();
  let adapters = bluetooth.adapters();
  let all = bluetooth.devices();
  let scanning = cx.signal(false);
  let sorted = cx.memo(move || {
    let mut list: Vec<BluetoothDevice> =
      all.with(|all| all.iter().filter(|d| !d.name.is_empty()).cloned().collect());
    list.sort_by(|a, b| {
      b.connected
        .cmp(&a.connected)
        .then(b.paired.cmp(&a.paired))
        .then(a.name.cmp(&b.name))
    });
    list
  });
  let rows = Column::new().children_keyed(
    move || sorted.get(),
    |d| d.path.clone(),
    |_cx, d| {
      let connected = move || d.with(|d| d.connected);
      list_row(
        pixel::fixed(pixel::BLUETOOTH, pxf(1.0), TEXT_SOFT),
        move || d.with(|d| d.name.clone()),
        move || {
          d.with(|d| match d.state {
            BluetoothDeviceState::Connecting => "…".into(),
            BluetoothDeviceState::Disconnecting => "…".into(),
            _ if d.connected => d.battery.map_or("on".into(), |b| format!("{b}%")),
            _ if d.paired => "paired".into(),
            _ => "new".into(),
          })
        },
        connected,
      )
      .on_click(move |cx| {
        let d = d.get_untracked();
        let bluetooth = cx.bluetooth();
        if d.connected {
          bluetooth.disconnect(&d.path);
        } else if d.paired {
          bluetooth.connect(&d.path);
        } else {
          bluetooth.pair(&d.path);
        }
      })
    },
  );
  let powered = move || adapters.with(|all| all.iter().any(|a| a.powered));
  Column::new()
    .gap(px(3))
    .child(
      Row::new()
        .align(Align::Center)
        .style(Style::new().width(INNER))
        .child_when(
          move || scanning.get(),
          |cx| {
            cx.bluetooth().discovery();
            Row::new()
          },
        )
        .child(
          Text::new(move || {
            if powered() {
              "bluetooth"
            } else {
              "bluetooth is off"
            }
            .into()
          })
          .style(ink(TAN)),
        )
        .child(Spacer::new())
        .child(
          chip(
            move || if scanning.get() { "stop" } else { "scan" }.into(),
            move || scanning.get(),
          )
          .visible(powered)
          .on_click(move |_| scanning.update(|on| *on = !*on)),
        ),
    )
    .child(scroll(rows).visible(move || !sorted.with(Vec::is_empty)))
}

/// The output device, then each app's volume.
fn mixer(cx: &Cx) -> Column {
  let audio = cx.audio();
  let sinks = audio.sinks();
  let default = audio.default_sink();
  let streams = audio.streams();
  let outputs = Column::new().children_keyed(
    move || sinks.get(),
    |s| s.name.clone(),
    move |_cx, sink| {
      let on = move || {
        let name = sink.with(|s| s.name.clone());
        default.with(|d| d.as_ref().is_some_and(|d| d.name == name))
      };
      list_row(
        pixel::fixed(pixel::VOLUME, pxf(1.0), TEXT_SOFT),
        move || sink.with(|s| s.description.clone()),
        move || if on() { "on" } else { "" }.into(),
        on,
      )
      .on_click(move |cx| {
        cx.audio()
          .set_default_sink(&sink.with_untracked(|s| s.name.clone()))
      })
    },
  );
  let apps = Column::new().gap(px(2)).children_keyed(
    move || streams.get(),
    |s| s.index,
    |cx, stream| {
      let index = stream.get_untracked().index;
      Row::new()
        .gap(px(4))
        .align(Align::Center)
        .child(
          Text::new(move || {
            stream
              .with(|s| {
                if s.app_name.is_empty() {
                  s.title.clone()
                } else {
                  s.app_name.clone()
                }
              })
              .to_lowercase()
          })
          .elide(Elide::End)
          .style(ink(TEXT_SOFT).width(pxf(50.0))),
        )
        .child(level(
          cx,
          move || Some(stream.with(|s| s.volume_percent)),
          move |cx, v| cx.audio().set_stream_volume(index, v),
          INNER - pxf(50.0 + 4.0 + 4.0 + 20.0),
        ))
    },
  );
  Column::new()
    .gap(px(3))
    .child(Text::new("output").style(ink(TAN)))
    .child(scroll(outputs))
    .child(
      Text::new("apps")
        .style(ink(TAN))
        .visible(move || !streams.with(Vec::is_empty)),
    )
    .child(apps)
}

// ------------------------------------------------------- power and session

/// power-profiles-daemon's profiles, when it runs.
fn profiles(cx: &Cx) -> Row {
  let power = cx.power_profiles();
  let (active, available) = (power.active(), power.available());
  let names = [
    (PowerProfile::PowerSaver, "saver"),
    (PowerProfile::Balanced, "balanced"),
    (PowerProfile::Performance, "speed"),
  ];
  names
    .into_iter()
    .fold(Row::new().gap(px(4)), |row, (profile, label)| {
      let on = move || active.get() == Some(profile);
      row.child(
        Button::new(Text::new(label).style(move || ink(if on() { INK } else { MUTED })))
          .style(move || {
            TILE_BOX
              .padding(px(2), 0)
              .grow(1.0)
              .background(if on() { TEAL } else { TILE })
          })
          .hover_style(move || if on() { Style::new() } else { TILE_HOVER_STYLE })
          .visible(move || available.with(|all| all.contains(&profile)))
          .on_click(move |cx| cx.power_profiles().set(profile)),
      )
    })
    .style(Style::new().width(INNER))
    .visible(move || !available.with(Vec::is_empty))
}

/// What a session button does, and whether it asks for a second click.
#[derive(Clone, Copy, PartialEq)]
enum Act {
  Lock,
  LogOut,
  Suspend,
  Restart,
  PowerOff,
}

impl Act {
  fn name(self) -> &'static str {
    match self {
      Act::Lock => "lock",
      Act::LogOut => "log out",
      Act::Suspend => "suspend",
      Act::Restart => "restart",
      Act::PowerOff => "power off",
    }
  }

  fn run(self, cx: &Cx) {
    let locked = controls::shell(cx).locked;
    match self {
      Act::Lock => locked.set(true),
      Act::LogOut => cx.hyprland().exit(),
      Act::Suspend => {
        locked.set(true);
        cx.logind().suspend();
      }
      Act::Restart => cx.logind().reboot(),
      Act::PowerOff => cx.logind().power_off(),
    }
  }
}

/// Lock, log out, suspend, restart and power off. All but lock take a
/// second click; the first lights the button and names what it will do.
fn session(cx: &Cx, open: Signal<bool>) -> Column {
  let armed = cx.signal(None::<Act>);
  let acts = [
    (Act::Lock, pixel::LOCK),
    (Act::LogOut, pixel::LOGOUT),
    (Act::Suspend, pixel::MOON),
    (Act::Restart, pixel::RESTART),
    (Act::PowerOff, pixel::POWER),
  ];
  let row = acts
    .into_iter()
    .fold(Row::new().gap(px(4)), |row, (act, bitmap)| {
      let lit = move || armed.get() == Some(act);
      row.child(
        Button::new(pixel::icon(
          move || bitmap,
          pxf(1.0),
          move || if lit() { INK } else { TEXT_SOFT },
        ))
        .style(move || {
          TILE_BOX
            .padding(px(4), 0)
            .grow(1.0)
            .background(if lit() { PEACH } else { TILE })
        })
        .hover_style(move || {
          if lit() {
            Style::new()
          } else {
            TILE_HOVER_STYLE
          }
        })
        .accessible_name(act.name())
        .on_click(move |cx| {
          if act == Act::Lock || armed.get_untracked() == Some(act) {
            armed.set(None);
            open.set(false);
            act.run(cx);
          } else {
            armed.set(Some(act));
          }
        }),
      )
    })
    .style(Style::new().width(INNER));
  Column::new().gap(px(2)).child(row).child(
    Text::new(move || {
      armed
        .get()
        .map_or(String::new(), |act| format!("again to {}", act.name()))
    })
    .style(ink(PEACH))
    .visible(move || armed.get().is_some()),
  )
}
