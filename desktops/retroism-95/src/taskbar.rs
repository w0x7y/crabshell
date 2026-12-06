//! The taskbar along the top: Start, workspaces, window buttons and the tray with its clock.

use crabshell::prelude::*;

use crate::theme::{self, BOLD, Bevel, UI};
use crate::{Dialog, TASKBAR_H, Ui, Win, icons};

const BUTTON_H: f32 = 26.0;

fn start_button(cx: &Cx, ui: Ui) -> Button {
  let pal = move || ui.pal();
  theme::push(
    cx,
    pal,
    move || ui.start.get(),
    (0, 4),
    Row::new()
      .gap(4)
      .align(Align::Center)
      .child(icons::icon("penguin", 1))
      .child(theme::bold("Start")),
  )
  .style(Style::new().height(BUTTON_H))
  .accessible_name("Start")
  .on_press(move |_| ui.start.update(|o| *o = !*o))
}

fn workspaces(cx: &Cx, output: &Output, ui: Ui) -> Row {
  let on = cx.hyprland().workspaces_on(&output.name());
  Row::new().gap(2).children_keyed(
    move || {
      on.with(|all| {
        all
          .iter()
          .filter(|w| w.number().is_some())
          .cloned()
          .collect()
      })
    },
    |w| w.id,
    move |cx, ws| {
      let label = move || ws.get().number().unwrap_or_default().to_string();
      theme::push(
        cx,
        move || ui.pal(),
        move || ws.get().active,
        (0, 0),
        Text::new(label),
      )
      .style(Style::new().width(BUTTON_H).height(BUTTON_H))
      .accessible_name(move || format!("Workspace {}", label()))
      .on_click(move |cx| {
        if let Some(id) = ws.get().number() {
          cx.hyprland().focus_workspace(&id.to_string());
        }
      })
    },
  )
}

/// One taskbar button: a small icon and the window's title.
fn task(
  cx: &Cx,
  ui: Ui,
  on: impl Fn() -> bool + Copy + 'static,
  icon: impl Widget,
  title: impl Fn() -> String + 'static,
) -> Button {
  let label = Text::new(title).ellipsis(true).style(move || {
    Style::new()
      .font(if on() { BOLD } else { UI })
      .grow(1.0)
      .shrink(1.0)
      .min_width(0.0)
  });
  theme::push(
    cx,
    move || ui.pal(),
    on,
    (0, 4),
    Row::new()
      .gap(4)
      .align(Align::Center)
      .style(Style::new().grow(1.0).min_width(0.0))
      .child(icon)
      .child(label),
  )
  .style(
    Style::new()
      .width(200.0)
      .height(BUTTON_H)
      .shrink(1.0)
      .min_width(48.0),
  )
}

/// A dialog's button. Only the active dialog's looks pressed.
fn shell_task(cx: &Cx, ui: Ui, dialog: Dialog, icon: &'static str, title: &'static str) -> Button {
  let win = ui.win(dialog);
  task(
    cx,
    ui,
    move || ui.active() == Some(dialog),
    icons::icon(icon, 1),
    move || title.to_string(),
  )
  .visible(move || win.get() != Win::Closed)
  .on_click(move |cx| ui.task_click(cx, dialog))
}

fn tasks(cx: &Cx, ui: Ui) -> Row {
  let toplevels = cx.toplevels();
  let list = toplevels.list();
  Row::new()
    .gap(3)
    .style(Style::new().grow(1.0).shrink(1.0).min_width(0.0).clip(true))
    .child(shell_task(
      cx,
      ui,
      Dialog::Computer,
      "computer",
      "Your Computer",
    ))
    .child(shell_task(cx, ui, Dialog::Settings, "gear", "Settings"))
    .child(shell_task(
      cx,
      ui,
      Dialog::Control,
      "control",
      "Control Panel",
    ))
    .children_keyed(
      // The dialogs have their own buttons above.
      move || list.with(|all| all.iter().filter(|t| !own_window(t)).cloned().collect()),
      |t: &Toplevel| t.id,
      move |cx, t| {
        let app = cx.clone();
        let icon = Icon::new(move || {
          app
            .app_icon(&t.get().app_id, 16)
            .unwrap_or_else(|| IconSource::Name("application-x-executable".into()))
        })
        .size(16);
        task(
          cx,
          ui,
          move || t.get().activated,
          icon,
          move || t.get().title,
        )
        .on_click(move |_| toplevels.activate(t.get().id))
        .on_middle_click(move |_| toplevels.close(t.get().id))
      },
    )
}

/// Whether a window is one of this shell's dialogs.
fn own_window(t: &Toplevel) -> bool {
  Dialog::ALL.iter().any(|d| d.app_id() == t.app_id)
}

/// Opens the Control Panel at `tab`.
fn panel_at(ui: Ui, tab: usize) -> impl Fn(&Cx) + 'static {
  move |_| {
    ui.control_tab.set(tab);
    ui.control.set(Win::Open);
  }
}

/// The battery as a small outlined cell filled to its charge.
fn battery_cell(ui: Ui, charge: impl Fn() -> f32 + 'static) -> Canvas {
  Canvas::new(move |pen| {
    let p = ui.pal();
    let fill = |pen: &mut Pen, x: f32, y: f32, w: f32, h: f32, c: Color| {
      pen.fill(&Path::rect(Rect::new(x, y, w, h)), c)
    };
    fill(pen, 0.0, 2.0, 18.0, 10.0, p.text);
    fill(pen, 18.0, 5.0, 2.0, 4.0, p.text);
    fill(pen, 1.0, 3.0, 16.0, 8.0, p.field);
    let level = charge().clamp(0.0, 1.0);
    let color = if level < 0.15 {
      Color::hex("#c00000")
    } else {
      p.select
    };
    fill(pen, 2.0, 4.0, (14.0 * level).round(), 6.0, color);
  })
  .style(Style::new().width(20.0).height(14.0))
}

/// The indicators before the clock: what plays, the keyboard layout, the network,
/// Bluetooth and the battery, each only when it has something to say.
fn status(cx: &Cx, ui: Ui) -> Row {
  let net = cx.network();
  let (devices, networks, wifi_on) = (net.devices(), net.wifi_networks(), net.wifi_enabled());
  let wired = cx.memo(move || {
    devices.with(|d| {
      d.iter()
        .any(|d| d.kind == NetworkKind::Ethernet && d.state == NetworkState::Connected)
    })
  });
  let wifi = cx.memo(move || {
    networks.with(|n| {
      n.iter()
        .find(|n| n.connected)
        .map(|n| (n.ssid.clone(), n.strength))
    })
  });
  let has_net = move || devices.with(|d| !d.is_empty());
  let bt = cx.bluetooth();
  let adapters = bt.adapters();
  let bt_on = move || adapters.with(|a| a.first().is_some_and(|a| a.powered));
  let battery = cx.upower().display_device();
  let battery = cx.memo(move || {
    battery.with(|b| {
      b.as_ref()
        .filter(|b| b.present && b.kind == DeviceKind::Battery)
        .map(|b| b.percent as f32 / 100.0)
    })
  });
  let layouts = cx.hyprland().keyboard_layouts();
  let layout = cx.memo(move || {
    layouts.with(|l| {
      let l = l.as_ref().filter(|l| l.layouts.len() > 1)?;
      let code = l.layouts.get(l.current_idx? as usize)?;
      Some(code.chars().take(2).collect::<String>().to_uppercase())
    })
  });
  let players = cx.mpris().players();
  let playing = cx.memo(move || {
    players.with(|all| {
      all
        .iter()
        .find(|p| p.status == PlaybackStatus::Playing && !p.title.is_empty())
        .map(|p| match p.artists.first() {
          Some(artist) => format!("{} - {artist}", p.title),
          None => p.title.clone(),
        })
    })
  });
  let plain = |child: Box<dyn Widget>, name: &'static str| {
    Button::new(Row::new().align(Align::Center).child(child))
      .cursor(CursorShape::Default)
      .accessible_name(name)
  };
  Row::new()
    .gap(6)
    .align(Align::Center)
    .child(
      plain(
        Box::new(
          Row::new()
            .gap(4)
            .align(Align::Center)
            .child(icons::icon("play", 1))
            .child(
              Text::new(move || playing.get().unwrap_or_default())
                .ellipsis(true)
                .style(Style::new().max_width(220.0)),
            ),
        ),
        "Now playing",
      )
      .visible(move || playing.with(Option::is_some))
      .on_press(move |_| ui.tray.update(|o| *o = !*o)),
    )
    .child(
      plain(
        Box::new(Text::new(move || layout.get().unwrap_or_default())),
        "Keyboard layout",
      )
      .visible(move || layout.with(Option::is_some))
      .on_click(|cx| cx.hyprland().next_keyboard_layout()),
    )
    .child(
      plain(
        Box::new(
          Stack::new()
            .child(
              crate::control::bars(
                ui,
                move || {
                  if wifi_on.get() {
                    wifi.with(|w| w.as_ref().map_or(0, |w| w.1))
                  } else {
                    0
                  }
                },
                || false,
              )
              .visible(move || !wired.get()),
            )
            .child(icons::icon("wired", 1).visible(move || wired.get())),
        ),
        "Network",
      )
      .visible(has_net)
      .on_click(panel_at(ui, 0)),
    )
    .child(
      plain(
        Box::new(icons::icon_dyn(
          move || {
            if bt_on() {
              "bluetooth"
            } else {
              "bluetooth-off"
            }
          },
          1,
        )),
        "Bluetooth",
      )
      .visible(move || adapters.with(|a| !a.is_empty()))
      .on_click(panel_at(ui, 1)),
    )
    .child(
      plain(
        Box::new(
          Row::new()
            .gap(3)
            .align(Align::Center)
            .child(battery_cell(ui, move || battery.get().unwrap_or(0.0)))
            .child(Text::new(move || {
              format!("{:.0}%", battery.get().unwrap_or(0.0) * 100.0)
            })),
        ),
        "Battery",
      )
      .visible(move || battery.with(Option::is_some))
      .on_press(move |_| ui.tray.update(|o| *o = !*o)),
    )
}

fn tray(cx: &Cx, ui: Ui) -> Row {
  let clock = cx.clock(Precision::Minute);
  let sink = cx.audio().default_sink();
  let muted = move || sink.with(|s| s.as_ref().is_none_or(|s| s.muted));
  theme::bevel(
    move || ui.pal(),
    || Bevel::Shallow,
    move || ui.pal().face,
    (0, 6),
    Row::new()
      .gap(6)
      .align(Align::Center)
      .child(status(cx, ui))
      .child(Tray::new().icon_size(16))
      .child(
        Button::new(icons::icon_dyn(
          move || if ui.dnd.get() { "mail-dnd" } else { "mail" },
          1,
        ))
        .cursor(CursorShape::Default)
        .accessible_name("Messages")
        .on_press(move |_| ui.notifs.update(|o| *o = !*o)),
      )
      .child(
        Button::new(icons::icon_dyn(
          move || if muted() { "speaker-mute" } else { "speaker" },
          1,
        ))
        .cursor(CursorShape::Default)
        .accessible_name("Volume")
        .on_press(move |_| ui.tray.update(|o| *o = !*o))
        .on_scroll(|cx, steps| cx.audio().change_volume(steps * 5)),
      )
      .child(
        Button::new(Text::new(move || {
          clock.get().strftime("%b %-d %Y | %H:%M").to_string()
        }))
        .cursor(CursorShape::Default)
        .style(Style::new().padding(0, 2))
        .on_press(move |_| ui.tray.update(|o| *o = !*o)),
      ),
  )
  .style(Style::new().height(BUTTON_H).shrink(0.0))
}

pub fn taskbar(cx: &Cx, output: &Output, ui: Ui) -> PanelWindow {
  let pal = move || ui.pal();
  let on = cx.hyprland().workspaces_on(&output.name());
  let has_ws = cx.memo(move || on.with(|all| !all.is_empty()));
  PanelWindow::new(output)
    .anchors(Edge::Top | Edge::Left | Edge::Right)
    .height(TASKBAR_H)
    .exclusive_zone(TASKBAR_H as i32)
    .namespace("retroism-95-taskbar")
    .style(move || {
      Style::new()
        .background(pal().face)
        .color(pal().text)
        .font(UI)
    })
    .child(
      Column::new()
        .child(
          Row::new()
            .padding(3, 2)
            .gap(4)
            .align(Align::Center)
            .child(start_button(cx, ui))
            .child(theme::vsep(pal, BUTTON_H))
            .child(workspaces(cx, output, ui).visible(move || has_ws.get()))
            .child(theme::vsep(pal, BUTTON_H).visible(move || has_ws.get()))
            .child(tasks(cx, ui))
            .child(tray(cx, ui)),
        )
        // A raised bar's lower edge, facing the desktop.
        .child(theme::line(move || pal().shadow, 0.0, 1.0))
        .child(theme::line(move || pal().dark, 0.0, 1.0)),
    )
}
