//! The Control Panel: a property sheet with Network, Bluetooth, Sound and System tabs.

use crabshell::prelude::*;

use crate::session::Session;
use crate::theme::{self, Bevel};
use crate::{Dialog, Ui, Win, frame, settings};

const W: f32 = 540.0;
/// Every page has this height, so the window keeps its size across tabs.
const PAGE_H: f32 = 330.0;
const ROW_H: f32 = 22.0;
const RED: Color = Color::hex("#c00000");

/// A horizontal slider: a sunken groove and a raised handle.
fn slider(ui: Ui, value: Signal<f32>, name: &'static str, width: f32) -> Slider {
  let pal = move || ui.pal();
  Slider::new(value)
    .range(0.0, 100.0)
    .step(1.0)
    .wheel_step(5.0)
    .accessible_name(name)
    .style(move || {
      Style::new()
        .width(width)
        .height(4.0)
        .background(pal().dark)
        .border(1.0, pal().shadow)
    })
    .fill_style(Style::new())
    .handle_style(Style::new().width(11.0).height(21.0))
    .handle(move |_| {
      theme::bevel(
        pal,
        || Bevel::Raised,
        move || pal().face,
        (0, 0),
        Row::new(),
      )
    })
}

/// A level that follows `current` and sends what the user sets back through `set`,
/// only when it differs.
fn level(
  cx: &Cx,
  current: impl Fn() -> Option<u32> + Copy + 'static,
  set: impl Fn(&Cx, u32) + 'static,
) -> Signal<f32> {
  let value = cx.signal(untrack(current).unwrap_or(0) as f32);
  cx.effect(move || {
    if let Some(v) = current() {
      value.set(v.min(100) as f32);
    }
  });
  let parent = cx.clone();
  cx.effect(move || {
    let want = value.get().round() as u32;
    if untrack(current).is_some_and(|now| now.min(100) != want) {
      set(&parent, want);
    }
  });
  value
}

/// A row in a white list: lit while picked.
fn pick_row(ui: Ui, picked: impl Fn() -> bool + Copy + 'static, content: Row) -> Button {
  Button::new(content.padding(0, 4).style(move || {
    let p = ui.pal();
    let s = Style::new().grow(1.0).height(ROW_H);
    if picked() {
      s.background(p.select).color(p.select_text)
    } else {
      s
    }
  }))
  .cursor(CursorShape::Default)
}

/// A sunken white list `rows` tall.
fn list(
  ui: Ui,
  rows: u32,
  child: impl Widget,
  empty: impl Fn() -> Option<String> + 'static,
) -> Row {
  let pal = move || ui.pal();
  let h = rows as f32 * ROW_H;
  let empty = std::rc::Rc::new(empty);
  let shown = empty.clone();
  theme::bevel(
    pal,
    || Bevel::Sunken,
    move || pal().field,
    (0, 0),
    Stack::new()
      .style(Style::new().grow(1.0).height(h))
      .child(theme::scroll(pal, child).style(Style::new().grow(1.0).height(h)))
      .child(
        Text::new(move || empty().unwrap_or_default())
          .style(move || Style::new().color(pal().muted).padding(4, 6))
          .visible(move || shown().is_some()),
      ),
  )
  .style(Style::new().grow(1.0))
}

/// Four signal bars, lit up to `strength` (0 to 100).
pub fn bars(
  ui: Ui,
  strength: impl Fn() -> u8 + 'static,
  lit: impl Fn() -> bool + 'static,
) -> Canvas {
  Canvas::new(move |pen| {
    let p = ui.pal();
    let on = if lit() { p.select_text } else { p.text };
    let n = (strength() as f32 / 25.0).ceil() as usize;
    for i in 0..4 {
      let h = 3.0 + 3.0 * i as f32;
      let color = if i < n { on } else { p.shadow };
      pen.fill(
        &Path::rect(Rect::new(i as f32 * 4.0, 12.0 - h, 3.0, h)),
        color,
      );
    }
  })
  .style(Style::new().width(15.0).height(12.0).shrink(0.0))
}

fn status(text: impl IntoProp<String>) -> Text {
  Text::new(text).style(Style::new().width(90.0).text_align(TextAlign::End))
}

fn grow_text(text: impl IntoProp<String>) -> Text {
  Text::new(text)
    .ellipsis(true)
    .style(Style::new().grow(1.0).shrink(1.0).min_width(0.0))
}

fn fail_text(reason: ConnectionFailReason) -> &'static str {
  match reason {
    ConnectionFailReason::NoSecrets => "The network needs a password.",
    ConnectionFailReason::WifiAuthTimeout => "The network didn't let it in. Check the password.",
    ConnectionFailReason::WifiNetworkLost => "The network went out of range.",
    ConnectionFailReason::WifiClientFailed | ConnectionFailReason::WifiClientDisconnected => {
      "The Wi-Fi connection failed."
    }
    ConnectionFailReason::Unknown => "It couldn't connect.",
  }
}

fn network(cx: &Cx, ui: Ui) -> Column {
  let pal = move || ui.pal();
  let net = cx.network();
  // NetworkManager looks for networks while the panel is open.
  let _scanner = net.scanner();
  let enabled = net.wifi_enabled();
  let devices = net.devices();
  let networks = net.wifi_networks();
  let saved = net.saved_connections();
  let sorted = cx.memo(move || {
    let mut all = if enabled.get() {
      networks.get()
    } else {
      Vec::new()
    };
    all.sort_by(|a, b| {
      b.connected
        .cmp(&a.connected)
        .then(b.strength.cmp(&a.strength))
    });
    all.dedup_by(|a, b| a.ssid == b.ssid);
    all
  });
  let picked = cx.signal(None::<String>);
  let asking = cx.signal(None::<WifiNetwork>);
  let password = cx.signal(String::new());
  let chosen = move || {
    picked
      .with(|ssid| sorted.with(|all| all.iter().find(|n| Some(&n.ssid) == ssid.as_ref()).cloned()))
  };
  let is_saved =
    move |ssid: &str| saved.with(|all| all.iter().any(|c| c.ssid.as_deref() == Some(ssid)));
  let connect = move |cx: &Cx| {
    let Some(n) = untrack(chosen) else { return };
    if !n.secured || untrack(|| is_saved(&n.ssid)) {
      cx.network().connect(&n, None);
    } else {
      password.set(String::new());
      asking.set(Some(n));
    }
  };
  let send = move |cx: &Cx| {
    let Some(n) = asking.get_untracked() else {
      return;
    };
    let pw = password.get_untracked();
    if !pw.is_empty() {
      cx.network().connect(&n, Some(&pw));
      password.set(String::new());
      asking.set(None);
    }
  };
  let rows = Column::new().children_keyed(
    move || sorted.get(),
    |n: &WifiNetwork| n.ssid.clone(),
    move |cx, n| {
      let ssid = n.get_untracked().ssid;
      let here = {
        let ssid = ssid.clone();
        cx.memo(move || picked.with(|p| p.as_deref() == Some(ssid.as_str())))
      };
      let here = move || here.get();
      let state = move || {
        n.with(|n| {
          if n.connected {
            "Connected"
          } else if is_saved(&n.ssid) {
            "Saved"
          } else if n.secured {
            "Secured"
          } else {
            "Open"
          }
          .to_string()
        })
      };
      pick_row(
        ui,
        here,
        Row::new()
          .gap(6)
          .align(Align::Center)
          .child(bars(ui, move || n.with(|n| n.strength), here))
          .child(grow_text(move || n.get().ssid))
          .child(status(state)),
      )
      .on_click(move |_| picked.set(Some(ssid.clone())))
      .on_double_click(connect)
    },
  );
  let wifi_dev =
    cx.memo(move || devices.with(|all| all.iter().find(|d| d.kind == NetworkKind::Wifi).cloned()));
  let failed = move || wifi_dev.with(|d| d.as_ref().and_then(|d| d.fail_reason).map(fail_text));
  let wired = cx.memo(move || {
    devices.with(|all| {
      all
        .iter()
        .find(|d| d.kind == NetworkKind::Ethernet)
        .map(|d| {
          let state = match d.state {
            NetworkState::Connected => "connected",
            NetworkState::Connecting => "connecting",
            NetworkState::Disconnecting => "disconnecting",
            _ if !d.has_link => "cable unplugged",
            _ => "not connected",
          };
          format!("Wired ({}): {state}", d.interface)
        })
    })
  });
  let ask = Row::new()
    .gap(6)
    .align(Align::Center)
    .visible(move || asking.with(Option::is_some))
    .child(Text::new(move || {
      asking.with(|a| {
        a.as_ref()
          .map(|n| format!("Password for {}:", n.ssid))
          .unwrap_or_default()
      })
    }))
    .child(theme::field(
      pal,
      TextInput::new(password)
        .password(true)
        .max_length(Some(64))
        .focus(move || asking.with(Option::is_some))
        .on_accept(move |cx, _| send(cx)),
      150.0,
    ))
    .child(theme::button(cx, pal, "OK", true).on_click(send))
    .child(theme::button(cx, pal, "Cancel", false).on_click(move |_| asking.set(None)));
  let picked_connected = move || chosen().is_some_and(|n| n.connected);
  Column::new()
    .gap(8)
    .child(
      Row::new()
        .align(Align::Center)
        .child(
          theme::check(move || enabled.get(), "Wi-Fi")
            .on_click(move |cx| cx.network().set_wifi_enabled(!enabled.get_untracked())),
        )
        .child(Spacer::new())
        .child(
          Text::new(move || wired.get().unwrap_or_default())
            .visible(move || wired.with(Option::is_some)),
        ),
    )
    .child(list(ui, 8, rows, move || {
      if !enabled.get() {
        Some("Wi-Fi is off.".into())
      } else if sorted.with(Vec::is_empty) {
        Some("Looking for networks...".into())
      } else {
        None
      }
    }))
    .child(ask)
    .child(
      Text::new(move || failed().unwrap_or_default().to_string())
        .style(Style::new().color(RED))
        .visible(move || failed().is_some()),
    )
    .child(
      Row::new()
        .gap(6)
        .justify(Justify::End)
        .child(
          theme::button(cx, pal, "Connect", false)
            .enabled(move || chosen().is_some_and(|n| !n.connected))
            .on_click(connect),
        )
        .child(
          theme::button(cx, pal, "Disconnect", false)
            .enabled(picked_connected)
            .on_click(move |cx| {
              if let Some(n) = untrack(chosen) {
                cx.network().disconnect(&n.device);
              }
            }),
        ),
    )
}

fn bluetooth(cx: &Cx, ui: Ui) -> Column {
  let pal = move || ui.pal();
  let bt = cx.bluetooth();
  let adapters = bt.adapters();
  let devices = bt.devices();
  let adapter = cx.memo(move || adapters.with(|a| a.first().cloned()));
  let powered = move || adapter.with(|a| a.as_ref().is_some_and(|a| a.powered));
  let searching = cx.signal(false);
  let shown = cx.memo(move || {
    if !powered() {
      return Vec::new();
    }
    let mut all: Vec<BluetoothDevice> = devices.with(|d| {
      d.iter()
        .filter(|d| d.paired || searching.get())
        .cloned()
        .collect()
    });
    all.sort_by(|a, b| b.paired.cmp(&a.paired).then(a.name.cmp(&b.name)));
    all
  });
  let picked = cx.signal(None::<String>);
  let chosen = move || {
    picked
      .with(|path| shown.with(|all| all.iter().find(|d| Some(&d.path) == path.as_ref()).cloned()))
  };
  let rows = Column::new().children_keyed(
    move || shown.get(),
    |d: &BluetoothDevice| d.path.clone(),
    move |cx, d| {
      let path = d.get_untracked().path;
      let here = {
        let path = path.clone();
        cx.memo(move || picked.with(|p| p.as_deref() == Some(path.as_str())))
      };
      let here = move || here.get();
      let state = move || {
        d.with(|d| match (d.connected, d.paired) {
          (true, _) => "Connected",
          (false, true) => "Paired",
          _ => "Not paired",
        })
        .to_string()
      };
      pick_row(
        ui,
        here,
        Row::new()
          .gap(6)
          .align(Align::Center)
          .child(grow_text(move || d.get().name))
          .child(status(state)),
      )
      .on_click(move |_| picked.set(Some(path.clone())))
    },
  );
  let act = move |f: fn(&Bluetooth, &str)| {
    move |cx: &Cx| {
      if let Some(d) = untrack(chosen) {
        f(&cx.bluetooth(), &d.path);
      }
    }
  };
  Column::new()
    .child(
      Column::new()
        .gap(8)
        .style(Style::new().grow(1.0))
        .child(
          Row::new()
            .gap(16)
            .align(Align::Center)
            .child(theme::check(powered, "Bluetooth").on_click(move |cx| {
              if let Some(a) = adapter.get_untracked() {
                cx.bluetooth().set_powered(&a.path, !a.powered);
              }
            }))
            .child(
              theme::check(move || searching.get(), "Search for new devices")
                .enabled(powered)
                .on_click(move |_| searching.update(|on| *on = !*on)),
            ),
        )
        .child(list(ui, 10, rows, move || {
          if adapter.with(Option::is_none) {
            Some("No Bluetooth adapter found.".into())
          } else if !powered() {
            Some("Bluetooth is off.".into())
          } else if shown.with(Vec::is_empty) {
            Some("No devices. Search to find new ones.".into())
          } else {
            None
          }
        }))
        .child(
          Row::new()
            .gap(6)
            .justify(Justify::End)
            .child(
              theme::button(cx, pal, "Pair", false)
                .enabled(move || chosen().is_some_and(|d| !d.paired))
                .on_click(act(Bluetooth::pair)),
            )
            .child(
              theme::button(cx, pal, "Connect", false)
                .enabled(move || chosen().is_some_and(|d| d.paired && !d.connected))
                .on_click(act(Bluetooth::connect)),
            )
            .child(
              theme::button(cx, pal, "Disconnect", false)
                .enabled(move || chosen().is_some_and(|d| d.connected))
                .on_click(act(Bluetooth::disconnect)),
            ),
        ),
    )
    .child_when(
      move || searching.get() && ui.control_tab.get() == 1,
      |cx| {
        let _discovery = cx.bluetooth().discovery();
        Row::new()
      },
    )
}

/// A level's line: its label, slider, percent and Mute box.
fn level_row(
  ui: Ui,
  label: impl IntoProp<String>,
  value: Signal<f32>,
  muted: impl Fn() -> bool + 'static,
  toggle: impl Fn(&Cx) + 'static,
  enabled: impl Fn() -> bool + Copy + 'static,
) -> Row {
  Row::new()
    .gap(8)
    .align(Align::Center)
    .child(
      Text::new(label)
        .ellipsis(true)
        .style(Style::new().width(120.0)),
    )
    .child(slider(ui, value, "Volume", 170.0).enabled(enabled))
    .child(
      Text::new(move || format!("{:.0}%", value.get()))
        .style(Style::new().width(40.0).text_align(TextAlign::End)),
    )
    .child(
      theme::check(muted, "Mute")
        .enabled(enabled)
        .on_click(toggle),
    )
}

fn sound(cx: &Cx, ui: Ui) -> Column {
  let audio = cx.audio();
  let sink = audio.default_sink();
  let sinks = audio.sinks();
  let source = audio.default_source();
  let streams = audio.streams();
  let speaker = level(
    cx,
    move || sink.with(|s| s.as_ref().map(|s| s.volume_percent)),
    move |cx, v| {
      if let Some(name) = sink.with_untracked(|s| s.as_ref().map(|s| s.name.clone())) {
        cx.audio().set_sink_volume(&name, v);
      }
    },
  );
  let mic = level(
    cx,
    move || source.with(|s| s.as_ref().map(|s| s.volume_percent)),
    move |cx, v| {
      if let Some(name) = source.with_untracked(|s| s.as_ref().map(|s| s.name.clone())) {
        cx.audio().set_source_volume(&name, v);
      }
    },
  );
  let outputs = Column::new().align(Align::Start).children_keyed(
    move || sinks.get(),
    |n: &AudioNode| n.name.clone(),
    move |_, node| {
      let name = node.get_untracked().name;
      let on = {
        let name = name.clone();
        move || sink.with(|s| s.as_ref().is_some_and(|s| s.name == name))
      };
      Button::new(
        Row::new()
          .gap(6)
          .align(Align::Center)
          .style(Style::new().height(20.0))
          .child(crate::icons::icon_dyn(
            move || if on() { "radio-on" } else { "radio-off" },
            1,
          ))
          .child(Text::new(move || node.get().description).ellipsis(true)),
      )
      .cursor(CursorShape::Default)
      .on_click(move |cx| cx.audio().set_default_sink(&name))
    },
  );
  let apps = Column::new().gap(4).children_keyed(
    move || streams.get(),
    |s: &AudioStream| s.index,
    move |cx, stream| {
      let index = stream.get_untracked().index;
      let value = level(
        cx,
        move || stream.with(|s| Some(s.volume_percent)),
        move |cx, v| cx.audio().set_stream_volume(index, v),
      );
      level_row(
        ui,
        move || {
          stream.with(|s| {
            if s.app_name.is_empty() {
              s.title.clone()
            } else {
              s.app_name.clone()
            }
          })
        },
        value,
        move || stream.with(|s| s.muted),
        move |cx| {
          let muted = stream.with_untracked(|s| s.muted);
          cx.audio().set_stream_mute(index, !muted);
        },
        || true,
      )
      .padding(0, 4)
    },
  );
  let has_sink = move || sink.with(Option::is_some);
  let has_source = move || source.with(Option::is_some);
  Column::new()
    .gap(6)
    .child(theme::group(
      move || ui.pal(),
      "Speakers",
      Column::new().gap(6).child(outputs).child(level_row(
        ui,
        "Volume",
        speaker,
        move || sink.with(|s| s.as_ref().is_some_and(|s| s.muted)),
        |cx| cx.audio().toggle_mute(),
        has_sink,
      )),
    ))
    .child(theme::group(
      move || ui.pal(),
      "Microphone",
      level_row(
        ui,
        move || source.with(|s| s.as_ref().map_or("None".into(), |s| s.description.clone())),
        mic,
        move || source.with(|s| s.as_ref().is_some_and(|s| s.muted)),
        move |cx| {
          if let Some((name, muted)) =
            source.with_untracked(|s| s.as_ref().map(|s| (s.name.clone(), s.muted)))
          {
            cx.audio().set_source_mute(&name, !muted);
          }
        },
        has_source,
      ),
    ))
    .child(Text::new("Applications"))
    .child(list(ui, 4, apps, move || {
      streams
        .with(Vec::is_empty)
        .then(|| "No application is playing sound.".into())
    }))
}

fn profile_name(p: PowerProfile) -> &'static str {
  match p {
    PowerProfile::PowerSaver => "Power saver",
    PowerProfile::Balanced => "Balanced",
    PowerProfile::Performance => "Performance",
  }
}

/// `grim` and `slurp` save to ~/Pictures/Screenshots, and `wl-copy` copies it.
const SHOOT: &str = r#"dir="$HOME/Pictures/Screenshots"
mkdir -p "$dir"
file="$dir/$(date +%Y-%m-%d_%H-%M-%S).png"
if [ "$1" = region ]; then
    geom=$(slurp) || exit 0
    grim -g "$geom" "$file" || exit 1
else
    grim "$file" || exit 1
fi
wl-copy --type image/png < "$file""#;

fn system(cx: &Cx, ui: Ui) -> Column {
  let pal = move || ui.pal();
  let lights = cx.brightness().devices();
  let has_light = move || lights.with(|l| !l.is_empty());
  let light = level(
    cx,
    move || {
      lights.with(|l| {
        l.first()
          .map(|b| (b.brightness as u64 * 100 / b.max_brightness.max(1) as u64) as u32)
      })
    },
    move |cx, v| {
      if let Some((name, max)) =
        lights.with_untracked(|l| l.first().map(|b| (b.name.clone(), b.max_brightness)))
      {
        // Never quite dark: the screen must stay readable.
        let raw = (max as u64 * v.max(1) as u64 / 100).max(1) as u32;
        cx.brightness().set(&name, raw);
      }
    },
  );
  let profiles = cx.power_profiles();
  let (active, available) = (profiles.active(), profiles.available());
  let plans = Row::new().gap(14).children_keyed(
    move || available.get(),
    |p: &PowerProfile| profile_name(*p),
    move |_, p| {
      let p = p.get_untracked();
      Button::new(
        Row::new()
          .gap(6)
          .align(Align::Center)
          .child(crate::icons::icon_dyn(
            move || {
              if active.get() == Some(p) {
                "radio-on"
              } else {
                "radio-off"
              }
            },
            1,
          ))
          .child(Text::new(profile_name(p))),
      )
      .cursor(CursorShape::Default)
      .on_click(move |cx| cx.power_profiles().set(p))
    },
  );
  let shoot = move |region: bool| {
    move |cx: &Cx| {
      ui.control.set(Win::Closed);
      let mode = if region { "region" } else { "screen" };
      cx.after_hidden(
        move || ui.control.get() == Win::Open,
        move |cx| {
          cx.exec_detached(["sh", "-c", SHOOT, "sh", mode]);
        },
      );
    }
  };
  let session = Session::ALL.into_iter().fold(
    Row::new()
      .gap(6)
      .child(theme::button(cx, pal, "Lock", false).on_click(move |_| {
        ui.control.set(Win::Closed);
        ui.locked.set(true);
      })),
    |row, s| row.child(theme::button(cx, pal, s.label(), false).on_click(move |_| ui.ask(s))),
  );
  Column::new()
    .gap(6)
    .child(
      theme::group(
        pal,
        "Brightness",
        Row::new()
          .gap(8)
          .align(Align::Center)
          .child(slider(ui, light, "Brightness", 300.0))
          .child(Text::new(move || format!("{:.0}%", light.get()))),
      )
      .visible(has_light),
    )
    .child(
      theme::group(pal, "Power plan", plans).visible(move || available.with(|a| !a.is_empty())),
    )
    .child(theme::group(
      pal,
      "Screen shot",
      Row::new()
        .gap(6)
        .child(theme::button(cx, pal, "Whole Screen", false).on_click(shoot(false)))
        .child(theme::button(cx, pal, "Region...", false).on_click(shoot(true))),
    ))
    .child(theme::group(pal, "Session", session))
}

pub fn window(cx: &Cx, ui: Ui) -> FloatingWindow {
  let pal = move || ui.pal();
  let tab = ui.control_tab;
  let page = |i: usize, content: Column| {
    Row::new()
      .visible(move || tab.get() == i)
      .style(Style::new().grow(1.0))
      .child(content.style(Style::new().grow(1.0)))
  };
  let sheet = theme::bevel(
    pal,
    || Bevel::Window,
    move || pal().face,
    (10, 10),
    Stack::new()
      .style(Style::new().grow(1.0).height(PAGE_H))
      .child(page(0, network(cx, ui)))
      .child(page(1, bluetooth(cx, ui)))
      .child(page(2, sound(cx, ui)))
      .child(page(3, system(cx, ui))),
  );
  let body = Column::new()
    .padding(8, 8)
    .style(Style::new().width(W))
    .child(
      Row::new()
        .align(Align::End)
        .style(Style::new().padding_left(2).z(1))
        .child(settings::tab(ui, tab, 0, "Network"))
        .child(settings::tab(ui, tab, 1, "Bluetooth"))
        .child(settings::tab(ui, tab, 2, "Sound"))
        .child(settings::tab(ui, tab, 3, "System")),
    )
    .child(sheet)
    .child(
      Row::new()
        .justify(Justify::End)
        .style(Style::new().padding_top(8))
        .child(theme::button(cx, pal, "Close", true).on_click(|cx| cx.close_window())),
    );
  let buttons = Row::new()
    .child(
      frame::caption_button(cx, ui, "btn-min", "Minimize")
        .on_click(move |_| ui.control.set(Win::Min)),
    )
    .child(frame::caption_button(cx, ui, "btn-close", "Close").on_click(|cx| cx.close_window()));
  frame::floating(
    ui,
    Dialog::Control,
    "Control Panel",
    frame::title_bar("control", "Control Panel", ui, buttons),
    body,
  )
}
