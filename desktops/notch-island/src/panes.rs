//! The panes Controls' tiles and cards open in place of its main pane:
//! Wi-Fi with its networks, Bluetooth with its devices, and Sound with the
//! microphone and each app's volume.

use crate::State;
use crate::controls::{self, switch};
use crate::theme::*;
use crabshell::prelude::*;

/// What Controls shows.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Pane {
  Main,
  Wifi,
  Bluetooth,
  Sound,
}

/// The page's width inside its padding.
const W: f32 = crate::OPEN_W - 40.0;
const ROW_H: f32 = 40.0;
/// The most rows a list shows, so the island stays under its tallest.
const ROWS: usize = 6;

/// A back button, the pane's title and, on the right, `trailing`.
fn header(s: State, title: &'static str, trailing: impl Widget + 'static) -> Row {
  Row::new()
    .gap(8)
    .align(Align::Center)
    .style(Style::new().width(W).height(32.0))
    .child(
      Button::new(line_symbol("caret-left-bold", 14.0))
        .accessible_name("Back")
        .style(
          Style::new()
            .width(28.0)
            .height(28.0)
            .radius(9.0)
            .color(TEXT2),
        )
        .hover_style(Style::new().background(FILL).color(TEXT))
        .on_click(move |_| s.pane.set(Pane::Main)),
    )
    .child(Text::new(title).style(TITLE))
    .child(Spacer::new())
    .child(trailing)
}

/// A list row: a glyph, a title, a status on the right, and a click.
fn row(
  glyph: impl Fn() -> &'static str + 'static,
  title: impl Fn() -> String + 'static,
  status: impl Fn() -> String + 'static,
  strong: impl Fn() -> bool + Copy + 'static,
  click: impl Fn(&Cx) + 'static,
) -> Button {
  Button::new(
    Row::new()
      .gap(12)
      .align(Align::Center)
      .style(Style::new().width(W - 24.0))
      .child(Text::glyph(move || glyph().to_string()).style(move || {
        Style::new()
          .font(Font::new(SYMBOLS, 16.0))
          .color(if strong() { BLUE } else { TEXT2 })
          .width(18.0)
      }))
      .child(Text::new(title).ellipsis(true).style(move || {
        Style::new()
          .font(text(13.0, if strong() { 600 } else { 500 }))
          .grow(1.0)
          .shrink(1.0)
          .min_width(0.0)
      }))
      .child(Text::new(status).style(CAPTION)),
  )
  .style(
    TILE
      .radius(10.0)
      .height(ROW_H)
      .padding(0, 12)
      .background(Color::rgba(0, 0, 0, 0)),
  )
  .hover_style(TILE_HOVER)
  .pressed_style(TILE_PRESSED)
  .on_click(click)
}

fn caption(text: impl Fn() -> String + 'static) -> Text {
  Text::new(text).style(CAPTION.color(TEXT3).padding(2, 4))
}

/// The networks to list: the connected one first, then by strength, each
/// name once.
fn wifi_rows(mut all: Vec<WifiNetwork>) -> Vec<WifiNetwork> {
  all.sort_by_key(|n| (!n.connected, std::cmp::Reverse(n.strength)));
  // One row per name, the best access point's, as a network often has two bands.
  let mut seen = std::collections::HashSet::new();
  all.retain(|n| !n.ssid.is_empty() && seen.insert(n.ssid.clone()));
  all.truncate(ROWS);
  all
}

/// Wi-Fi: the switch, the networks nearby, and a password field for a
/// secured network with no saved connection.
pub fn wifi(cx: &Cx, s: State) -> Column {
  let net = cx.network();
  let (enabled, networks, devices) = (net.wifi_enabled(), net.wifi_networks(), net.devices());
  let saved = net.saved_connections();
  // The network a password is being typed for, and the one last joined.
  let asking = cx.signal(None::<WifiNetwork>);
  let tried = cx.signal(None::<String>);
  let password = cx.signal(String::new());
  let list = cx.memo(move || wifi_rows(networks.get()));
  let wifi_device = move || {
    devices.with(|d| {
      d.iter()
        .find(|d| d.kind == NetworkKind::Wifi)
        .map(|d| (d.state, d.fail_reason))
    })
  };
  // Why the last join from here failed, if it did.
  let failure = move || {
    tried.get()?;
    let (state, reason) = wifi_device()?;
    if state != NetworkState::Disconnected {
      return None;
    }
    Some(match reason? {
      ConnectionFailReason::NoSecrets => "The network needs a password",
      ConnectionFailReason::WifiAuthTimeout
      | ConnectionFailReason::WifiClientFailed
      | ConnectionFailReason::WifiClientDisconnected => "Couldn't join. Check the password",
      ConnectionFailReason::WifiNetworkLost => "The network is out of range",
      ConnectionFailReason::Unknown => "Couldn't connect",
    })
  };
  // A wrong or missing password asks for it again.
  cx.effect(move || {
    if failure().is_some_and(|f| f != "The network is out of range") {
      let ssid = tried.get_untracked();
      let again =
        list.with_untracked(|l| l.iter().find(|n| Some(&n.ssid) == ssid.as_ref()).cloned());
      if again.is_some() {
        asking.set(again);
      }
    }
  });
  let join = move |cx: &Cx, n: &WifiNetwork, pw: Option<&str>| {
    tried.set(Some(n.ssid.clone()));
    asking.set(None);
    password.set(String::new());
    cx.network().connect(n, pw);
  };

  let rows = Column::new().gap(2).children_keyed(
    move || list.get(),
    |n: &WifiNetwork| n.ssid.clone(),
    move |_cx, n| {
      let connected = move || n.with(|n| n.connected);
      let connecting = move || {
        !connected()
          && tried.get() == Some(n.with(|n| n.ssid.clone()))
          && wifi_device().is_some_and(|(st, _)| st == NetworkState::Connecting)
      };
      row(
        move || match n.with(|n| n.strength) {
          0..=33 => "wifi-low-fill",
          34..=66 => "wifi-medium-fill",
          _ => "wifi-high-fill",
        },
        move || n.with(|n| n.ssid.clone()),
        move || {
          if connected() {
            "Connected"
          } else if connecting() {
            "Joining…"
          } else if n.with(|n| n.secured) {
            "Secured"
          } else {
            ""
          }
          .into()
        },
        connected,
        move |cx| {
          let net = n.get();
          let known = saved.with(|all| all.iter().any(|c| c.ssid.as_ref() == Some(&net.ssid)));
          if net.connected {
            cx.network().disconnect(&net.device);
          } else if net.secured && !known {
            password.set(String::new());
            asking.set(Some(net));
          } else {
            join(cx, &net, None);
          }
        },
      )
    },
  );

  let field = Row::new()
    .gap(10)
    .align(Align::Center)
    .padding(0, 14)
    .style(
      Style::new()
        .width(W)
        .height(42.0)
        .radius(12.0)
        .background(FILL),
    )
    .child(
      symbol("lock-simple-fill", 14.0)
        .style(Style::new().font(Font::new(SYMBOLS, 14.0)).color(TEXT2)),
    )
    .child(
      TextInput::new(password)
        .password(true)
        .max_length(Some(63))
        .placeholder(move || {
          asking.with(|n| {
            format!(
              "Password for {}",
              n.as_ref().map_or("", |n| n.ssid.as_str())
            )
          })
        })
        .focus(move || controls::showing(s, Pane::Wifi) && asking.with(Option::is_some))
        .on_accept(move |cx, pw| {
          if let Some(n) = asking.get_untracked()
            && !pw.is_empty()
          {
            join(cx, &n, Some(pw));
          }
        })
        .style(Style::new().grow(1.0).font(text(14.0, 500)).color(TEXT)),
    )
    .child(
      Button::new(Text::new("Cancel").style(SECONDARY))
        .style(Style::new().height(28.0).padding(0, 8).radius(8.0))
        .hover_style(Style::new().background(FILL))
        .on_click(move |_| asking.set(None)),
    )
    .visible(move || asking.with(Option::is_some));

  let ssid = move || networks.with(|n| n.iter().find(|n| n.connected).map(|n| n.ssid.clone()));
  let wired = move || {
    devices.with(|d| {
      d.iter()
        .any(|d| d.kind == NetworkKind::Ethernet && d.state == NetworkState::Connected)
    })
  };
  Column::new()
    .gap(8)
    .child_when(
      move || controls::showing(s, Pane::Wifi) && enabled.get(),
      |cx| {
        cx.network().scanner();
        Row::new()
      },
    )
    .child(header(
      s,
      "Wi-Fi",
      Button::new(switch(move || enabled.get()))
        .accessible_name("Wi-Fi")
        .on_click(move |cx| cx.network().set_wifi_enabled(!enabled.get_untracked())),
    ))
    .child(
      Text::new(move || failure().unwrap_or_default().to_string())
        .style(CAPTION.color(RED).padding(0, 4))
        .visible(move || failure().is_some()),
    )
    .child(rows.visible(move || enabled.get()))
    .child(field)
    .child(
      caption(move || {
        match (enabled.get(), list.with(Vec::is_empty)) {
          (false, _) => "Wi-Fi is off",
          (true, true) => "Looking for networks…",
          _ => "",
        }
        .into()
      })
      .visible(move || !enabled.get() || list.with(Vec::is_empty)),
    )
    .child(
      caption(move || {
        if ssid().is_some() {
          "Ethernet is connected too"
        } else {
          "Connected over Ethernet"
        }
        .into()
      })
      .visible(wired),
    )
}

/// A glyph for BlueZ's icon name, such as `audio-headset`.
fn device_glyph(icon: &str) -> &'static str {
  match icon {
    i if i.starts_with("audio-head") => "headphones-fill",
    i if i.starts_with("audio") => "speaker-high-fill",
    i if i.contains("keyboard") => "keyboard-fill",
    i if i.contains("mouse") || i.contains("tablet") => "mouse-fill",
    i if i.contains("gaming") => "game-controller-fill",
    i if i.starts_with("phone") => "device-mobile-fill",
    i if i.starts_with("computer") => "monitor-fill",
    _ => "bluetooth-fill",
  }
}

/// Bluetooth: the switch, the paired devices to connect or disconnect, and
/// the devices found nearby to pair while the pane shows.
pub fn bluetooth(cx: &Cx, s: State) -> Column {
  let bt = cx.bluetooth();
  let (adapters, devices) = (bt.adapters(), bt.devices());
  let adapter = cx.memo(move || {
    adapters.with(|a| {
      a.first()
        .map(|a| (a.path.clone(), a.powered, a.discovering))
    })
  });
  let powered = move || adapter.with(|a| a.as_ref().is_some_and(|a| a.1));
  let list = cx.memo(move || {
    devices.with(|all| {
      let mut paired: Vec<BluetoothDevice> = all.iter().filter(|d| d.paired).cloned().collect();
      paired.sort_by_key(|d| !d.connected);
      let found = all
        .iter()
        .filter(|d| !d.paired && !d.name.is_empty())
        .cloned();
      paired
        .into_iter()
        .chain(found)
        .take(ROWS)
        .collect::<Vec<_>>()
    })
  });
  let rows = Column::new().gap(2).children_keyed(
    move || list.get(),
    |d: &BluetoothDevice| d.path.clone(),
    move |_cx, d| {
      let connected = move || d.with(|d| d.connected);
      row(
        move || d.with(|d| device_glyph(&d.icon)),
        move || {
          d.with(|d| {
            if d.name.is_empty() {
              d.address.clone()
            } else {
              d.name.clone()
            }
          })
        },
        move || {
          d.with(|d| match (d.paired, d.state, d.battery) {
            (false, _, _) => "Pair".into(),
            (_, BluetoothDeviceState::Connecting, _) => "Connecting…".into(),
            (_, BluetoothDeviceState::Disconnecting, _) => "Disconnecting…".into(),
            (_, BluetoothDeviceState::Connected, Some(b)) => {
              format!("Connected · {b}%")
            }
            (_, BluetoothDeviceState::Connected, None) => "Connected".into(),
            _ => "Not connected".into(),
          })
        },
        connected,
        move |cx| {
          let (path, paired, on) = d.with_untracked(|d| (d.path.clone(), d.paired, d.connected));
          let bt = cx.bluetooth();
          match (paired, on) {
            // The pairing agent shows any code the device asks about.
            (false, _) => bt.pair(&path),
            (true, true) => bt.disconnect(&path),
            (true, false) => bt.connect(&path),
          }
        },
      )
    },
  );
  Column::new()
    .gap(8)
    .child_when(
      move || controls::showing(s, Pane::Bluetooth),
      |cx| {
        cx.bluetooth().discovery();
        Row::new()
      },
    )
    .child(header(
      s,
      "Bluetooth",
      Button::new(switch(powered))
        .accessible_name("Bluetooth")
        .on_click(move |cx| {
          if let Some((path, on, _)) = adapter.get_untracked() {
            cx.bluetooth().set_powered(&path, !on);
          }
        }),
    ))
    .child(rows.visible(powered))
    .child(
      caption(move || {
        match adapter.get() {
          None => "No Bluetooth adapter",
          Some((_, false, _)) => "Bluetooth is off",
          Some((_, true, true)) => "Looking for devices…",
          Some(_) => "",
        }
        .into()
      })
      .visible(move || !powered() || adapter.with(|a| a.as_ref().is_some_and(|a| a.2))),
    )
}

/// A level on one line: a glyph that mutes, a name, a slider and the percent.
fn level(
  cx: &Cx,
  glyph: impl Widget + 'static,
  name: impl Fn() -> String + 'static,
  outside: impl Fn() -> Option<f32> + Copy + 'static,
  send: impl Fn(&Cx, f32) + 'static,
  muted: impl Fn() -> bool + 'static,
  mute: impl Fn(&Cx) + 'static,
) -> Row {
  let value = controls::synced(cx, outside, send);
  Row::new()
    .gap(12)
    .align(Align::Center)
    .style(Style::new().width(W).height(ROW_H).padding(0, 6))
    .child(
      Button::new(glyph)
        .accessible_name("Mute")
        .style(move || {
          Style::new()
            .width(30.0)
            .height(30.0)
            .radius(9.0)
            .color(TEXT2)
            .opacity(if muted() { 0.45 } else { 1.0 })
        })
        .hover_style(Style::new().background(FILL).color(TEXT))
        .on_click(mute),
    )
    .child(Text::new(name).ellipsis(true).style(BODY.width(170.0)))
    .child(controls::slider(
      value,
      W - 12.0 - 30.0 - 170.0 - 40.0 - 3.0 * 12.0,
    ))
    .child(
      Text::new(move || format!("{:.0}%", value.get())).style(
        CAPTION
          .font(digits(12.0, 600))
          .width(40.0)
          .text_align(TextAlign::End),
      ),
    )
}

fn glyph(name: impl Fn() -> &'static str + 'static) -> Text {
  Text::glyph(move || name().to_string()).style(Style::new().font(Font::new(SYMBOLS, 16.0)))
}

/// Sound: the output and the microphone, then each app playing.
pub fn sound(cx: &Cx, s: State) -> Column {
  let audio = cx.audio();
  let (sink, source, streams) = (
    audio.default_sink(),
    audio.default_source(),
    audio.streams(),
  );
  let sinks = audio.sinks();
  let sink_name = move || {
    sink
      .with(|s| s.as_ref().map(|s| s.name.clone()))
      .and_then(|n| {
        sinks.with(|all| {
          all
            .iter()
            .find(|d| d.name == n)
            .map(|d| d.description.clone())
        })
      })
      .unwrap_or_else(|| "Output".into())
  };
  let output = level(
    cx,
    glyph(move || match sink.with(|s| s.as_ref().map(|s| s.muted)) {
      Some(false) => "speaker-high-fill",
      _ => "speaker-x-fill",
    }),
    sink_name,
    move || sink.with(|s| s.as_ref().map(|s| s.volume_percent as f32)),
    move |cx, v| {
      if let Some(name) = sink.with_untracked(|s| s.as_ref().map(|s| s.name.clone())) {
        cx.audio().set_sink_volume(&name, v as u32);
      }
    },
    move || sink.with(|s| s.as_ref().is_some_and(|s| s.muted)),
    |cx| cx.audio().toggle_mute(),
  );
  let mic = level(
    cx,
    glyph(move || match source.with(|s| s.as_ref().map(|s| s.muted)) {
      Some(false) => "microphone-fill",
      _ => "microphone-slash-fill",
    }),
    move || {
      source.with(|s| {
        s.as_ref()
          .map_or("No microphone".into(), |s| s.description.clone())
      })
    },
    move || source.with(|s| s.as_ref().map(|s| s.volume_percent as f32)),
    move |cx, v| {
      if let Some(name) = source.with_untracked(|s| s.as_ref().map(|s| s.name.clone())) {
        cx.audio().set_source_volume(&name, v as u32);
      }
    },
    move || source.with(|s| s.as_ref().is_some_and(|s| s.muted)),
    move |cx| {
      if let Some((name, muted)) =
        source.with_untracked(|s| s.as_ref().map(|s| (s.name.clone(), s.muted)))
      {
        cx.audio().set_source_mute(&name, !muted);
      }
    },
  );
  let apps = Column::new().gap(6).children_keyed(
    // Four at most, so the island stays under its tallest.
    move || streams.with(|all| all.iter().take(4).map(|s| s.index).collect::<Vec<_>>()),
    |i: &u32| *i,
    move |cx, i| {
      let i = i.get_untracked();
      let stream = move || streams.with(|all| all.iter().find(|s| s.index == i).cloned());
      let icons = cx.clone();
      level(
        cx,
        Icon::new(move || {
          let name = stream().map(|s| s.icon_name).unwrap_or_default();
          icons
            .app_icon(&name, 20)
            .unwrap_or_else(|| IconSource::Name("audio-volume-high".into()))
        })
        .size(20),
        move || {
          stream().map_or_else(String::new, |s| {
            if s.app_name.is_empty() {
              s.title
            } else {
              s.app_name
            }
          })
        },
        move || stream().map(|s| s.volume_percent as f32),
        move |cx, v| cx.audio().set_stream_volume(i, v as u32),
        move || stream().is_some_and(|s| s.muted),
        move |cx| {
          if let Some(muted) = untrack(stream).map(|s| s.muted) {
            cx.audio().set_stream_mute(i, !muted);
          }
        },
      )
    },
  );
  Column::new()
    .gap(6)
    .child(header(s, "Sound", Row::new()))
    .child(output)
    .child(mic)
    .child(caption(|| "Apps".into()))
    .child(apps)
    .child(caption(|| "Nothing is playing".into()).visible(move || streams.with(Vec::is_empty)))
}

#[cfg(test)]
mod tests {
  use super::*;

  fn net(ssid: &str, strength: u8, connected: bool) -> WifiNetwork {
    WifiNetwork {
      ssid: ssid.into(),
      strength,
      secured: true,
      security: WifiSecurity::Wpa2Psk,
      connected,
      device: String::new(),
      access_point: String::new(),
    }
  }

  #[test]
  fn wifi_rows_list_each_name_once_connected_first() {
    let all = vec![
      net("Home", 80, false),
      net("", 90, false),
      net("Cafe", 70, false),
      net("Home", 60, true),
    ];
    let names: Vec<_> = wifi_rows(all)
      .into_iter()
      .map(|n| (n.ssid, n.connected))
      .collect();
    assert_eq!(names, [("Home".into(), true), ("Cafe".into(), false)]);
  }
}
