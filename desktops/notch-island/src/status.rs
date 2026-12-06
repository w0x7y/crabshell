//! Status & Tray: system tray icons, Hyprland keyboard layout switcher, and a
//! compact at-a-glance summary of volume, network, Bluetooth and battery.

use crate::panes::Pane;
use crate::theme::*;
use crate::{State, View};
use crabshell::prelude::*;

const FULL_W: f32 = crate::OPEN_W - 40.0;

pub fn view(cx: &Cx, s: State) -> Column {
  Column::new()
    .gap(12)
    .child(tray_card(cx))
    .child(keyboard_card(cx))
    .child(summary_row(cx, s))
}

fn tray_card(cx: &Cx) -> Column {
  let items = cx.tray().items();
  let count = move || items.with(Vec::len);
  let menu_style = Style::new()
    .background(Color::hex("#1c1c1e"))
    .color(TEXT)
    .font(text(13.0, 500))
    .radius(10.0)
    .padding(6, 4)
    .border(1.0, FILL2);

  Column::new()
    .gap(8)
    .padding(12, 14)
    .style(Style::new().width(FULL_W).radius(13.0).background(FILL))
    .child(
      Row::new()
        .align(Align::Center)
        .child(Text::new("System Tray").style(TITLE.font(text(13.0, 600))))
        .child(Spacer::new())
        .child(
          Text::new(move || match count() {
            0 => "Empty".into(),
            1 => "1 app".into(),
            n => format!("{n} apps"),
          })
          .style(CAPTION.color(TEXT3)),
        ),
    )
    .child(
      Row::new()
        .align(Align::Center)
        .style(Style::new().min_height(30.0))
        .child(
          Tray::new()
            .icon_size(20)
            .menu_style(menu_style)
            .visible(move || count() > 0),
        )
        .child(
          Text::new("No tray apps running")
            .style(SECONDARY)
            .visible(move || count() == 0),
        ),
    )
}

fn layout_badge(code: &str) -> String {
  code.trim().to_ascii_uppercase()
}

fn keyboard_card(cx: &Cx) -> Row {
  let layouts = cx.hyprland().keyboard_layouts();
  let current_name = move || {
    layouts.with(|info| match info {
      Some(l) if !l.current_name.is_empty() => l.current_name.clone(),
      Some(l) => l
        .current_idx
        .and_then(|i| l.layouts.get(i as usize))
        .map(|c| layout_badge(c))
        .unwrap_or_else(|| "Default".into()),
      None => "Unavailable".into(),
    })
  };
  let entries = cx.memo(move || {
    layouts.with(|info| {
      info
        .as_ref()
        .map(|l| {
          l.layouts
            .iter()
            .enumerate()
            .map(|(i, code)| (i as u32, layout_badge(code)))
            .collect::<Vec<_>>()
        })
        .unwrap_or_default()
    })
  });
  let current_idx = move || layouts.with(|info| info.as_ref().and_then(|l| l.current_idx));

  let pills = Row::new().gap(4).align(Align::Center).children_keyed(
    move || entries.get(),
    |(i, code): &(u32, String)| (*i, code.clone()),
    move |_cx, item| {
      let idx = item.with_untracked(|(i, _)| *i);
      let active = move || current_idx() == Some(idx);
      Button::new(
        Text::new(move || item.with(|(_, code)| code.clone()))
          .style(Style::new().font(digits(11.0, 600))),
      )
      .accessible_name(move || {
        format!(
          "Switch keyboard layout to {}",
          item.with(|(_, c)| c.clone())
        )
      })
      .style(move || {
        Style::new()
          .height(26.0)
          .min_width(34.0)
          .padding(0, 10)
          .radius(8.0)
          .background(if active() { BLUE } else { FILL2 })
          .color(if active() { TEXT } else { TEXT2 })
          .transition(Transition::new(140))
      })
      .hover_style(Style::new().color(TEXT))
      .on_click(move |cx| cx.hyprland().set_keyboard_layout(idx))
    },
  );

  Row::new()
    .gap(12)
    .padding(10, 14)
    .align(Align::Center)
    .style(Style::new().width(FULL_W).radius(13.0).background(FILL))
    .child(
      Button::new(
        Row::new()
          .gap(10)
          .align(Align::Center)
          .child(
            Row::new()
              .align(Align::Center)
              .justify(Justify::Center)
              .style(
                Style::new()
                  .width(34.0)
                  .height(34.0)
                  .radius(17.0)
                  .background(FILL2),
              )
              .child(symbol("keyboard-fill", 17.0)),
          )
          .child(
            Column::new()
              .gap(2)
              .child(Text::new("Keyboard").style(Style::new().font(text(13.0, 600))))
              .child(Text::new(current_name).ellipsis(true).style(CAPTION)),
          ),
      )
      .accessible_name("Next keyboard layout")
      .style(Style::new().radius(10.0).padding(2, 4))
      .hover_style(Style::new().background(FILL))
      .on_click(|cx| cx.hyprland().next_keyboard_layout()),
    )
    .child(Spacer::new())
    .child(pills)
}

fn summary_row(cx: &Cx, s: State) -> Row {
  let audio = cx.audio();
  let sink = audio.default_sink();
  let net = cx.network();
  let (devices, wifi_on, networks) = (net.devices(), net.wifi_enabled(), net.wifi_networks());
  let bt = cx.bluetooth();
  let (adapters, bt_devices) = (bt.adapters(), bt.devices());
  let battery = cx.upower().display_device();

  let has_battery = move || battery.with(|b| b.as_ref().is_some_and(|b| b.present));
  let tile_w = move || {
    let n = if has_battery() { 4.0 } else { 3.0 };
    (FULL_W - 10.0 * (n - 1.0)) / n
  };

  let vol_tile = stat_tile(
    move || match sink.with(|s| s.as_ref().map(|s| (s.muted, s.volume_percent))) {
      Some((true, _)) | None => "speaker-x-fill",
      Some((false, v)) if v < 50 => "speaker-low-fill",
      _ => "speaker-high-fill",
    },
    "Volume",
    move || {
      sink.with(|s| match s {
        Some(s) if s.muted => "Muted".into(),
        Some(s) => format!("{}%", s.volume_percent),
        None => "–".into(),
      })
    },
    tile_w,
    move |_| {
      s.pane.set(Pane::Sound);
      s.show(View::Controls);
    },
  );

  let net_tile = stat_tile(
    move || {
      let has_wifi = devices.with(|d| d.iter().any(|d| d.kind == NetworkKind::Wifi));
      if has_wifi {
        if wifi_on.get() {
          "wifi-high-fill"
        } else {
          "wifi-slash-fill"
        }
      } else {
        "network-fill"
      }
    },
    "Network",
    move || {
      let ssid = networks.with(|n| n.iter().find(|n| n.connected).map(|n| n.ssid.clone()));
      let wired = devices.with(|d| {
        d.iter()
          .any(|d| d.kind == NetworkKind::Ethernet && d.state == NetworkState::Connected)
      });
      if let Some(name) = ssid {
        name
      } else if wired {
        "Ethernet".into()
      } else if wifi_on.get() {
        "Disconnected".into()
      } else {
        "Offline".into()
      }
    },
    tile_w,
    move |_| {
      s.pane.set(Pane::Wifi);
      s.show(View::Controls);
    },
  );

  let bt_tile = stat_tile(
    move || {
      if adapters.with(|a| a.first().is_some_and(|a| a.powered)) {
        "bluetooth-fill"
      } else {
        "bluetooth-slash-fill"
      }
    },
    "Bluetooth",
    move || {
      let powered = adapters.with(|a| a.first().map(|a| a.powered));
      match powered {
        None => "Unavailable".into(),
        Some(false) => "Off".into(),
        Some(true) => bt_devices.with(|d| {
          let count = d.iter().filter(|d| d.connected).count();
          match count {
            0 => "On".into(),
            1 => d
              .iter()
              .find(|d| d.connected)
              .map(|d| d.name.clone())
              .unwrap_or_else(|| "1 connected".into()),
            n => format!("{n} connected"),
          }
        }),
      }
    },
    tile_w,
    move |_| {
      s.pane.set(Pane::Bluetooth);
      s.show(View::Controls);
    },
  );

  let bat_tile = stat_tile(
    move || "battery-high-fill",
    "Battery",
    move || {
      battery.with(|b| match b {
        Some(b) if b.present => match b.state {
          BatteryState::Charging => format!("{:.0}% · Charging", b.percent),
          BatteryState::FullyCharged => format!("{:.0}% · Full", b.percent),
          _ => format!("{:.0}%", b.percent),
        },
        _ => "–".into(),
      })
    },
    tile_w,
    move |_| s.show(View::Calendar),
  )
  .visible(has_battery);

  Row::new()
    .gap(10)
    .child(vol_tile)
    .child(net_tile)
    .child(bt_tile)
    .child(bat_tile)
}

fn stat_tile(
  glyph: impl Fn() -> &'static str + 'static,
  label: &'static str,
  value: impl Fn() -> String + 'static,
  w: impl Fn() -> f32 + Copy + 'static,
  click: impl Fn(&Cx) + 'static,
) -> Button {
  Button::new(
    Column::new()
      .gap(4)
      .style(move || Style::new().width(w() - 24.0))
      .child(
        Row::new()
          .gap(6)
          .align(Align::Center)
          .child(
            Text::glyph(move || glyph().to_string())
              .style(Style::new().font(Font::new(SYMBOLS, 13.0)).color(TEXT2)),
          )
          .child(Text::new(label).style(CAPTION)),
      )
      .child(
        Text::new(value)
          .ellipsis(true)
          .style(Style::new().font(digits(14.0, 600)).color(TEXT)),
      ),
  )
  .accessible_name(label)
  .style(move || TILE.width(w()).padding(10, 12))
  .hover_style(TILE_HOVER)
  .pressed_style(TILE_PRESSED)
  .on_click(click)
}

#[cfg(test)]
mod tests {
  use super::*;

  #[test]
  fn layout_badge_trims_and_uppercases() {
    assert_eq!(layout_badge("us"), "US");
    assert_eq!(layout_badge(" il "), "IL");
    assert_eq!(layout_badge("de"), "DE");
  }
}
