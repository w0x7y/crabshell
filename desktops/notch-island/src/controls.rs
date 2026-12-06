//! Quick controls: network, Bluetooth, focus and the microphone as tiles,
//! the volume and output, and brightness where the screen has a backlight.
//! A tile's glyph switches it; the rest of the tile opens its pane.

use crate::panes::{self, Pane};
use crate::theme::*;
use crate::{State, View};
use crabshell::prelude::*;

const TILE_W: f32 = 145.0;
const TILE_H: f32 = 76.0;
const SIDE_W: f32 = 280.0;

/// The main pane and the detail panes; one shows at a time, built lazily
/// when opened, and the island springs to its height.
pub fn view(cx: &Cx, s: State, shoot_cx: Cx, expanded: Memo<bool>) -> Column {
  Column::new()
    .child(pane(cx, s, Pane::Main, move |cx| {
      main(cx, s, shoot_cx.clone(), expanded)
    }))
    .child(pane(cx, s, Pane::Wifi, move |cx| panes::wifi(cx, s)))
    .child(pane(cx, s, Pane::Bluetooth, move |cx| {
      panes::bluetooth(cx, s)
    }))
    .child(pane(cx, s, Pane::Sound, move |cx| panes::sound(cx, s)))
}

fn pane(cx: &Cx, s: State, p: Pane, build: impl Fn(&Cx) -> Column + 'static) -> Column {
  let on = move || s.pane.get() == p;
  let a = cx.animate(
    move || if on() { 1.0 } else { 0.0 },
    move || if on() { fade_in() } else { fade_out() },
  );
  Column::new()
    .style(move || Style::new().opacity(a.get()))
    .visible(on)
    .child_when(on, build)
}

/// Whether pane `p` is on screen.
pub fn showing(s: State, p: Pane) -> bool {
  s.showing(View::Controls) && s.pane.get() == p
}

fn main(cx: &Cx, s: State, shoot_cx: Cx, expanded: Memo<bool>) -> Column {
  let tiles = Grid::new()
    .columns(2)
    .gap(10)
    .style(Style::new().width(2.0 * TILE_W + 10.0))
    .child(network_tile(cx, s))
    .child(bluetooth_tile(cx, s))
    .child(tile(
      move || "moon-fill",
      "Focus",
      move || {
        if s.dnd.get() {
          "Do Not Disturb".into()
        } else {
          "Off".into()
        }
      },
      move || s.dnd.get().then_some(INDIGO),
      move |_| s.dnd.update(|d| *d = !*d),
      None,
    ))
    .child(mic_tile(cx));

  Column::new()
    .gap(10)
    .child(
      Row::new().gap(20).child(tiles).child(
        Column::new()
          .gap(10)
          .style(Style::new().width(SIDE_W))
          .child(sound(cx, s))
          .child(brightness(cx)),
      ),
    )
    .child(power_mode(cx))
    .child(
      Row::new()
        .gap(10)
        .child(corners(s))
        .child(shot_button(
          s,
          shoot_cx.clone(),
          expanded,
          "camera-fill",
          "Screen",
          false,
        ))
        .child(shot_button(
          s,
          shoot_cx,
          expanded,
          "selection-fill",
          "Region",
          true,
        )),
    )
}

const SHOT_W: f32 = 110.0;

/// Closes the island and takes a screenshot once it settles at rest and the
/// compositor presents that frame.
fn shot_button(
  s: State,
  shoot_cx: Cx,
  expanded: Memo<bool>,
  glyph: &'static str,
  label: &'static str,
  region: bool,
) -> Button {
  Button::new(
    Row::new()
      .gap(8)
      .align(Align::Center)
      .child(symbol(glyph, 15.0))
      .child(Text::new(label).style(BODY)),
  )
  .accessible_name(if region {
    "Screenshot of a region"
  } else {
    "Screenshot"
  })
  .style(TILE.width(SHOT_W).height(44.0))
  .hover_style(TILE_HOVER)
  .pressed_style(TILE_PRESSED)
  .on_click(move |_| {
    s.close();
    shoot_cx.after_hidden(expanded, move |cx| screenshot(cx, region));
  })
}

/// Saves a screenshot of the screen, or of a region picked with slurp, to
/// ~/Pictures/Screenshots, copies it, and says so in a notification.
pub fn screenshot(cx: &Cx, region: bool) {
  let grab = if region {
    r#"g=$(slurp) || exit 0; grim -g "$g" "$f""#
  } else {
    r#"grim "$f""#
  };
  let script = format!(
    r#"d="$HOME/Pictures/Screenshots"; mkdir -p "$d"; f="$d/$(date +%Y-%m-%d_%H-%M-%S).png"; {grab} && wl-copy --type image/png < "$f" && notify-send -a Screenshot -i "$f" "Screenshot saved" "$f""#
  );
  cx.exec_detached(["sh", "-c", script.as_str()]);
}

/// The full width inside the page.
const FULL_W: f32 = 2.0 * TILE_W + 10.0 + 20.0 + SIDE_W;

/// power-profiles-daemon's profiles as three segments, when it runs.
fn power_mode(cx: &Cx) -> Row {
  let profiles = cx.power_profiles();
  let (active, available) = (profiles.active(), profiles.available());
  let segments = [
    (PowerProfile::PowerSaver, "Saver"),
    (PowerProfile::Balanced, "Balanced"),
    (PowerProfile::Performance, "Performance"),
  ]
  .into_iter()
  .fold(
    Row::new()
      .gap(2)
      .padding(2, 2)
      .style(Style::new().radius(10.0).background(FILL)),
    |row, (p, label)| {
      let on = move || active.get() == Some(p);
      row.child(
        Button::new(Text::new(label).style(Style::new().font(text(12.0, 600))))
          .accessible_name(label)
          .style(move || {
            Style::new()
              .width(96.0)
              .height(28.0)
              .radius(8.0)
              .color(if on() { TEXT } else { TEXT2 })
              .background(if on() { FILL3 } else { Color::rgba(0, 0, 0, 0) })
              .transition(Transition::new(160))
          })
          .hover_style(Style::new().color(TEXT))
          .on_click(move |cx| cx.power_profiles().set(p))
          .visible(move || available.with(|a| a.contains(&p))),
      )
    },
  );
  Row::new()
    .align(Align::Center)
    .style(
      Style::new()
        .width(FULL_W)
        .height(44.0)
        .padding(0, 8)
        .padding_left(14)
        .radius(13.0)
        .background(FILL),
    )
    .child(Text::new("Power mode").style(BODY))
    .child(Spacer::new())
    .child(segments)
    .visible(move || available.with(|a| !a.is_empty()))
}

/// A full-width row with a switch for the rounded screen corners.
fn corners(s: State) -> Button {
  Button::new(
    Row::new()
      .align(Align::Center)
      .style(Style::new().width(FULL_W - 2.0 * (SHOT_W + 10.0) - 28.0))
      .child(Text::new("Rounded screen corners").style(BODY))
      .child(Spacer::new())
      .child(switch(move || s.corners.get())),
  )
  .accessible_name("Rounded screen corners")
  .style(
    Style::new()
      .height(44.0)
      .padding(0, 14)
      .radius(13.0)
      .background(FILL),
  )
  .hover_style(Style::new().background(FILL2))
  .on_click(move |_| s.corners.update(|c| *c = !*c))
}

/// An on/off switch, blue when on.
pub fn switch(on: impl Fn() -> bool + Copy + 'static) -> Row {
  let knob = Row::new().style(move || {
    Style::new()
      .width(18.0)
      .height(18.0)
      .radius(9.0)
      .background(TEXT)
      .translate(if on() { 16.0 } else { 0.0 }, 0.0)
      .transition(Transition::new(160))
  });
  Row::new()
    .align(Align::Center)
    .padding(0, 2)
    .style(move || {
      Style::new()
        .width(38.0)
        .height(22.0)
        .radius(11.0)
        .background(if on() { BLUE } else { FILL3 })
        .transition(Transition::new(160))
    })
    .child(knob)
}

/// A round glyph that fills with `on`'s color, a title and a status line.
/// The glyph runs `click`; the rest opens `open`'s pane, or runs `click`
/// too without one.
fn tile(
  icon: impl Fn() -> &'static str + 'static,
  title: &'static str,
  status: impl Fn() -> String + 'static,
  on: impl Fn() -> Option<Color> + Copy + 'static,
  click: impl Fn(&Cx) + 'static,
  open: Option<(State, Pane)>,
) -> Button {
  let click = std::rc::Rc::new(click);
  let toggle = click.clone();
  Button::new(
    Row::new()
      .gap(10)
      .align(Align::Center)
      .style(Style::new().width(TILE_W - 24.0))
      .child(
        Button::new(
          Text::glyph(move || icon().to_string())
            .style(Style::new().font(Font::new(SYMBOLS, 17.0))),
        )
        .accessible_name(title)
        .style(move || {
          Style::new()
            .width(34.0)
            .height(34.0)
            .radius(17.0)
            .background(on().unwrap_or(FILL2))
            .color(TEXT)
            .transition(Transition::new(180))
        })
        .hover_style(Style::new().scale(1.06))
        .on_click(move |cx| toggle(cx)),
      )
      .child(
        Column::new()
          .gap(2)
          .style(Style::new().grow(1.0).shrink(1.0).min_width(0.0))
          .child(Text::new(title).style(Style::new().font(text(13.0, 600))))
          .child(Text::new(status).ellipsis(true).style(CAPTION)),
      )
      .child(
        line_symbol("caret-right-bold", 11.0)
          .style(
            Style::new()
              .font(Font::new(SYMBOLS_LINE, 11.0))
              .color(TEXT3),
          )
          .visible(open.is_some()),
      ),
  )
  .accessible_name(title)
  .style(TILE.width(TILE_W).height(TILE_H).padding(0, 12))
  .hover_style(TILE_HOVER)
  .pressed_style(TILE_PRESSED)
  .on_click(move |cx| match open {
    Some((s, p)) => s.pane.set(p),
    None => click(cx),
  })
}

fn network_tile(cx: &Cx, s: State) -> Button {
  let net = cx.network();
  let (devices, enabled, networks) = (net.devices(), net.wifi_enabled(), net.wifi_networks());
  let has_wifi = move || devices.with(|d| d.iter().any(|d| d.kind == NetworkKind::Wifi));
  let wired = move || {
    devices.with(|d| {
      d.iter()
        .any(|d| d.kind == NetworkKind::Ethernet && d.state == NetworkState::Connected)
    })
  };
  let ssid = move || networks.with(|n| n.iter().find(|n| n.connected).map(|n| n.ssid.clone()));
  tile(
    move || match (has_wifi(), enabled.get()) {
      (true, true) => "wifi-high-fill",
      (true, false) => "wifi-slash-fill",
      _ => "network-fill",
    },
    "Network",
    move || {
      if has_wifi() {
        match (enabled.get(), ssid()) {
          (false, _) => "Wi-Fi off".into(),
          (true, Some(name)) => name,
          (true, None) if wired() => "Ethernet".into(),
          (true, None) => "Not connected".into(),
        }
      } else if wired() {
        "Ethernet".into()
      } else {
        "Offline".into()
      }
    },
    move || {
      let on = if has_wifi() { enabled.get() } else { wired() };
      on.then_some(BLUE)
    },
    move |cx| {
      if has_wifi() {
        cx.network().set_wifi_enabled(!enabled.get_untracked());
      }
    },
    Some((s, Pane::Wifi)),
  )
}

fn bluetooth_tile(cx: &Cx, s: State) -> Button {
  let bt = cx.bluetooth();
  let (adapters, devices) = (bt.adapters(), bt.devices());
  let adapter = move || adapters.with(|a| a.first().map(|a| (a.path.clone(), a.powered)));
  tile(
    move || match adapter() {
      Some((_, true)) => "bluetooth-fill",
      _ => "bluetooth-slash-fill",
    },
    "Bluetooth",
    move || match adapter() {
      None => "Unavailable".into(),
      Some((_, false)) => "Off".into(),
      Some((_, true)) => devices.with(|d| {
        let names: Vec<&str> = d
          .iter()
          .filter(|d| d.connected)
          .map(|d| d.name.as_str())
          .collect();
        if names.is_empty() {
          "On".into()
        } else {
          names.join(", ")
        }
      }),
    },
    move || adapter().is_some_and(|(_, on)| on).then_some(BLUE),
    move |cx| {
      if let Some((path, on)) = adapter() {
        cx.bluetooth().set_powered(&path, !on);
      }
    },
    Some((s, Pane::Bluetooth)),
  )
}

fn mic_tile(cx: &Cx) -> Button {
  let source = cx.audio().default_source();
  let state = move || source.with(|s| s.as_ref().map(|s| (s.name.clone(), s.muted)));
  tile(
    move || match state() {
      Some((_, false)) => "microphone-fill",
      _ => "microphone-slash-fill",
    },
    "Microphone",
    move || match state() {
      None => "None found".into(),
      Some((_, true)) => "Muted".into(),
      Some((_, false)) => "On".into(),
    },
    move || matches!(state(), Some((_, false))).then_some(ORANGE),
    move |cx| {
      if let Some((name, muted)) = state() {
        cx.audio().set_source_mute(&name, !muted);
      }
    },
    None,
  )
}

/// A slider's value that follows `outside` and sends the user's changes.
pub fn synced(
  cx: &Cx,
  outside: impl Fn() -> Option<f32> + Copy + 'static,
  send: impl Fn(&Cx, f32) + 'static,
) -> Signal<f32> {
  let value = cx.signal(0.0_f32);
  // The slider leaves out an outside value while it is held; send the
  // slider's value out only when it differs.
  cx.effect(move || {
    if let Some(v) = outside() {
      value.set(v);
    }
  });
  let parent = cx.clone();
  cx.effect(move || {
    let v = value.get().round();
    let theirs = untrack(outside);
    if theirs.is_some_and(|t| (t - v).abs() >= 1.0) {
      send(&parent, v);
    }
  });
  value
}

/// A white pill slider from 0 to 100, `w` wide.
pub fn slider(value: Signal<f32>, w: f32) -> Slider {
  Slider::new(value)
    .range(0.0, 100.0)
    .step(1.0)
    .wheel_step(5.0)
    .style(
      Style::new()
        .width(w)
        .height(24.0)
        .radius(12.0)
        .background(FILL2),
    )
    .fill_style(Style::new().radius(12.0).background(TEXT))
    .handle_style(
      Style::new()
        .width(24.0)
        .height(24.0)
        .radius(12.0)
        .background(TEXT)
        .shadow(Shadow::new(0.0, 1.0, 4.0, Color::rgba(0, 0, 0, 90))),
    )
}

/// A card with a level's glyph, label and slider. With `open`, the label
/// opens that pane.
fn slider_card(
  cx: &Cx,
  icon: impl Fn() -> &'static str + 'static,
  label: &'static str,
  outside: impl Fn() -> Option<f32> + Copy + 'static,
  send: impl Fn(&Cx, f32) + 'static,
  open: Option<(State, Pane)>,
) -> Column {
  let value = synced(cx, outside, send);
  Column::new()
    .gap(10)
    .padding(12, 14)
    .style(Style::new().background(FILL).radius(13.0))
    .child(
      Row::new()
        .gap(8)
        .align(Align::Center)
        .child(
          Text::glyph(move || icon().to_string())
            .style(Style::new().font(Font::new(SYMBOLS, 14.0)).color(TEXT2)),
        )
        .child(
          Button::new(
            Row::new()
              .gap(4)
              .align(Align::Center)
              .child(Text::new(label).style(SECONDARY.font(text(12.0, 600))))
              .child(
                line_symbol("caret-right-bold", 10.0)
                  .style(
                    Style::new()
                      .font(Font::new(SYMBOLS_LINE, 10.0))
                      .color(TEXT3),
                  )
                  .visible(open.is_some()),
              ),
          )
          .accessible_name(label)
          .style(Style::new().radius(6.0).padding(2, 4))
          .hover_style(Style::new().background(FILL))
          .on_click(move |_| {
            if let Some((s, p)) = open {
              s.pane.set(p);
            }
          }),
        )
        .child(Spacer::new())
        .child(
          Text::new(move || format!("{:.0}%", value.get())).style(CAPTION.font(digits(12.0, 600))),
        ),
    )
    .child(slider(value, SIDE_W - 28.0))
}

fn sound(cx: &Cx, s: State) -> Column {
  let audio = cx.audio();
  let (sink, sinks) = (audio.default_sink(), audio.sinks());
  let outside = move || sink.with(|s| s.as_ref().map(|s| s.volume_percent as f32));
  let card = slider_card(
    cx,
    move || match sink.with(|s| s.as_ref().map(|s| (s.muted, s.volume_percent))) {
      Some((true, _)) | None => "speaker-x-fill",
      Some((false, v)) if v < 50 => "speaker-low-fill",
      _ => "speaker-high-fill",
    },
    "Sound",
    outside,
    move |cx, v| {
      if let Some(name) = sink.with_untracked(|s| s.as_ref().map(|s| s.name.clone())) {
        cx.audio().set_sink_volume(&name, v as u32);
      }
    },
    Some((s, Pane::Sound)),
  );
  let outputs = Column::new().gap(2).children_keyed(
    move || {
      sinks.with(|all| {
        all
          .iter()
          .take(3)
          .map(|n| (n.name.clone(), n.description.clone()))
          .collect::<Vec<_>>()
      })
    },
    |(name, _): &(String, String)| name.clone(),
    move |_cx, node| {
      let current = move || {
        let name = node.with(|(n, _)| n.clone());
        sink.with(|s| s.as_ref().is_some_and(|s| s.name == name))
      };
      Button::new(
        Row::new()
          .gap(8)
          .align(Align::Center)
          .style(Style::new().width(SIDE_W - 28.0 - 4.0))
          .child(
            Text::glyph(move || {
              if current() {
                "check-bold"
              } else {
                "speaker-high-fill"
              }
              .to_string()
            })
            .style(move || {
              Style::new()
                // The filled check is boxed; the bold one is a plain tick.
                .font(Font::new(
                  if current() { SYMBOLS_LINE } else { SYMBOLS },
                  13.0,
                ))
                .color(if current() { BLUE } else { TEXT3 })
                .width(16.0)
            }),
          )
          .child(
            Text::new(move || node.with(|(_, d)| d.clone()))
              .ellipsis(true)
              .style(move || {
                if current() {
                  BODY.font(text(12.0, 600))
                } else {
                  SECONDARY
                }
              }),
          ),
      )
      .style(
        Style::new()
          .height(26.0)
          .radius(8.0)
          .padding(0, 2)
          .transition(Transition::new(120)),
      )
      .hover_style(Style::new().background(FILL))
      .on_click(move |cx| cx.audio().set_default_sink(&node.get().0))
    },
  );
  card.child(outputs)
}

fn brightness(cx: &Cx) -> Column {
  let lights = cx.brightness().devices();
  let first = move || {
    lights.with(|all| {
      all
        .first()
        .map(|b| (b.name.clone(), b.max_brightness.max(1)))
    })
  };
  slider_card(
    cx,
    || "sun-fill",
    "Display",
    move || {
      lights.with(|all| {
        all
          .first()
          .map(|b| b.brightness as f32 * 100.0 / b.max_brightness.max(1) as f32)
      })
    },
    move |cx, v| {
      if let Some((name, max)) = untrack(first) {
        cx.brightness()
          .set(&name, (v / 100.0 * max as f32).round() as u32);
      }
    },
    None,
  )
  .visible(move || lights.with(|all| !all.is_empty()))
}
