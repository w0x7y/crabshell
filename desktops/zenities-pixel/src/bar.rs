//! The bar along the top edge.

use crate::controls::{self, Panel};
use crate::pixel;
use crate::theme::*;
use crabshell::prelude::*;

/// The bar is scaled to 0.8x of the 45 px design (36 px high).
pub const HEIGHT: u32 = 36;
/// The bar's gap to the screen edges, and the panels' gap to the bar and edges.
pub const GAP: u32 = 2;
const TILE_H: f32 = 30.0;
const CELL: f32 = 2.4;
const BAR_RADIUS: f32 = 5.0;
const FONT: Font = Font::new(FAMILY, 17.6);
/// Each workspace button is 29 px wide with 5 px between, so the active
/// diamond moves 34 px a slot.
const WS_PITCH: f32 = 34.0;

pub fn bar(cx: &Cx, output: &Output) -> PanelWindow {
  let caffeine = controls::shell(cx).caffeine;
  PanelWindow::new(output)
    .anchors(Edge::Top | Edge::Left | Edge::Right)
    .margins(Margins::new(GAP as i32, GAP as i32, 0, GAP as i32))
    .height(HEIGHT)
    .exclusive_zone(HEIGHT as i32)
    .namespace("zenities-bar")
    .inhibit_idle(move || caffeine.get())
    .style(Style::new().font(FONT).color(TEXT))
    .child(
      Row::new()
        .style(Style::new().background(CARD_BG).radius(BAR_RADIUS))
        .padding(0, 3)
        .gap(5)
        .align(Align::Center)
        .child(icon_tile(
          pixel::MENU,
          PEACH,
          "Applications",
          Panel::Launcher,
        ))
        .child(
          Row::new()
            .style(tile())
            .align(Align::Center)
            .child(workspaces(cx, output.name())),
        )
        .child(Spacer::new())
        .child(tray(cx))
        .child(media(cx))
        .child(keyboard(cx))
        .child(actions(cx))
        .child(battery(cx))
        .child(icon_tile(pixel::CHIP, TEAL, "System info", Panel::System))
        .child(bell(cx))
        .child(clock(cx)),
    )
}

fn tile() -> Style {
  TILE_BOX.radius(BAR_RADIUS - 1.0).height(TILE_H)
}

fn icon_tile(bitmap: pixel::Bitmap, color: Color, name: &str, panel: Panel) -> Button {
  Button::new(pixel::fixed(bitmap, CELL, color))
    .style(tile().padding(0, 7))
    .hover_style(TILE_HOVER_STYLE)
    .accessible_name(name)
    .on_click(move |cx| controls::toggle(cx, panel))
}

/// Workspaces on this monitor as rings, with a diamond on the active one. The
/// diamond moves from slot to slot in four jumps, like a sprite, rather than
/// gliding. Moving windows between workspaces is the compositor's animation.
fn workspaces(cx: &Cx, monitor: String) -> Stack {
  let all = cx.hyprland().workspaces_on(&monitor);
  let mine = cx.memo(move || {
    let mut mine: Vec<_> =
      all.with(|all| all.iter().filter(|w| !w.is_special()).cloned().collect());
    mine.sort_by_key(|w| w.number().unwrap_or(i64::MAX as _));
    mine
  });
  let slot = cx.memo(move || mine.with(|m| m.iter().position(|w| w.active)));
  let x = cx.animate(
    move || slot.get().unwrap_or(0) as f32 * WS_PITCH,
    Transition::new(160).easing(Easing::Steps(4)),
  );
  Stack::new()
    .child(pixel::fixed(pixel::DIAMOND, CELL, TEAL).style(move || {
      Style::new()
        .left(5.0)
        .top(6.0)
        .opacity(if slot.get().is_some() { 1.0 } else { 0.0 })
        .translate(x.get().round(), 0.0)
    }))
    .child(Row::new().gap(5).align(Align::Center).children_keyed(
      move || mine.get(),
      |w| w.name.clone(),
      move |_cx, ws| {
        // A ring hides while the diamond is on or next to it, so it never
        // crowds the diamond mid-jump.
        let covered = move || {
          let name = ws.with(|w| w.name.clone());
          let at = mine.with(|m| m.iter().position(|w| w.name == name));
          at.is_some_and(|i| (x.get() - i as f32 * WS_PITCH).abs() < WS_PITCH * 0.75)
        };
        Button::new(pixel::icon(
          move || pixel::RING,
          CELL,
          move || {
            if covered() {
              Color::rgba(0, 0, 0, 0)
            } else if ws.with(|w| w.urgent) {
              PEACH
            } else {
              TEAL
            }
          },
        ))
        .style(Style::new().padding(6, 5))
        .accessible_name(move || format!("Workspace {}", ws.with(|w| w.name.clone())))
        .on_click(move |cx| {
          let ws = ws.get_untracked();
          let target = match ws.number() {
            Some(n) => n.to_string(),
            None => format!("name:{}", ws.name),
          };
          cx.hyprland().focus_workspace(&target);
        })
      },
    ))
}

/// The bar's equalizer: 6 bars of four 6 x 5 px blocks, 1 px apart.
const EQ_BANDS: usize = 6;
const EQ_BLOCKS: usize = 4;

/// The music button: a block equalizer from the output's spectrum. The
/// spectrum exists only while a player plays, and wakes nothing while the
/// sound is silent, so the rest of the time the bars sit dark.
fn media(cx: &Cx) -> Button {
  let player = controls::player(cx);
  let playing = cx.memo(move || {
    player.with(|p| {
      p.as_ref()
        .is_some_and(|p| p.status == PlaybackStatus::Playing)
    })
  });
  let sink = cx.audio().default_sink();
  let levels = cx.audio().spectrum(
    move || {
      if playing.get() {
        sink.with(|s| s.as_ref().map(|s| PeakTarget::Sink(s.name.clone())))
      } else {
        None
      }
    },
    EQ_BANDS,
  );
  let eq = Canvas::new(move |pen| {
    levels.with(|bands| {
      for band in 0..EQ_BANDS {
        let level = bands.get(band).copied().unwrap_or(0.0);
        let lit = (level.clamp(0.0, 1.0) * EQ_BLOCKS as f32).ceil() as usize;
        for block in 0..EQ_BLOCKS {
          let color = match block {
            b if b >= lit => TRACK_DARK,
            b if b + 1 == lit && lit == EQ_BLOCKS => PEACH,
            _ => TEAL,
          };
          let rect = Rect::new(
            band as f32 * 6.0,
            (EQ_BLOCKS - 1 - block) as f32 * 5.0,
            5.0,
            4.0,
          );
          pen.fill(&Path::rect(rect), color);
        }
      }
    });
  })
  .style(
    Style::new()
      .width(EQ_BANDS as f32 * 6.0 - 1.0)
      .height(EQ_BLOCKS as f32 * 5.0 - 1.0),
  );
  let title =
    cx.memo(move || player.with(|p| p.as_ref().map(|p| p.title.clone()).unwrap_or_default()));
  Button::new(
    Row::new().gap(8).align(Align::Center).child(eq).child(
      Text::new(move || title.get())
        .elide(Elide::End)
        .style(MIST_TEXT.max_width(208.0))
        .visible(move || playing.get() && !title.with(String::is_empty)),
    ),
  )
  .style(tile().padding(0, 8))
  .hover_style(TILE_HOVER_STYLE)
  .accessible_name("Music")
  .on_click(|cx| controls::toggle(cx, Panel::Music))
}

/// Opens the control center. Its icons show the state of four of its
/// toggles, and scrolling on it changes the volume.
fn actions(cx: &Cx) -> Button {
  let muted = controls::muted(cx);
  let wifi = controls::wifi_on(cx);
  let bt = controls::bluetooth_on(cx);
  let caffeine = controls::shell(cx).caffeine;
  Button::new(
    Row::new()
      .gap(10)
      .align(Align::Center)
      .child(pixel::icon(
        move || {
          if wifi.get() {
            pixel::WIFI
          } else {
            pixel::WIFI_OFF
          }
        },
        CELL,
        || TEAL,
      ))
      .child(pixel::icon(
        || pixel::BLUETOOTH,
        CELL,
        move || if bt.get() { TEAL } else { OFF },
      ))
      .child(pixel::icon(
        move || {
          if muted.get() {
            pixel::MUTED
          } else {
            pixel::VOLUME
          }
        },
        CELL,
        || TEXT,
      ))
      .child(pixel::icon(
        || pixel::EYE,
        CELL,
        move || if caffeine.get() { PEACH } else { MUTED },
      )),
  )
  .style(tile().padding(0, 10))
  .hover_style(TILE_HOVER_STYLE)
  .accessible_name("Control center")
  .on_click(|cx| controls::toggle(cx, Panel::Actions))
  .on_scroll(|cx, steps| cx.audio().change_volume(steps * 5))
}

/// Opens the notification center: lit while it keeps any, an outline
/// while Do Not Disturb is on.
fn bell(cx: &Cx) -> Button {
  let dnd = controls::shell(cx).dnd;
  let list = cx.notifications().list();
  Button::new(pixel::icon(
    move || {
      if dnd.get() {
        pixel::BELL_OFF
      } else {
        pixel::BELL
      }
    },
    CELL,
    move || {
      if list.with(Vec::is_empty) {
        MUTED
      } else {
        PEACH
      }
    },
  ))
  .style(tile().padding(0, 7))
  .hover_style(TILE_HOVER_STYLE)
  .accessible_name("Notifications")
  .on_click(|cx| controls::toggle(cx, Panel::Notifs))
}

/// The tray's icons, pixelated on the 2x grid, in one tile shown while any
/// app has one.
fn tray(cx: &Cx) -> Row {
  let items = cx.tray().items();
  Row::new()
    .style(tile().padding(0, 3))
    .align(Align::Center)
    .visible(move || !items.with(Vec::is_empty))
    .child(
      Tray::new()
        .icon_size(18)
        .icon_filters(ImageFilters::new().pixelate(1.6))
        .menu_style(CARD.padding(px(3), px(3))),
    )
}

/// The keyboard layout's XKB code, shown while Hyprland has more than one.
/// A click switches to the next.
fn keyboard(cx: &Cx) -> Button {
  let layouts = cx.hyprland().keyboard_layouts();
  let label = cx.memo(move || {
    layouts.with(|l| {
      let l = l.as_ref()?;
      let code = l.current_idx.and_then(|i| l.layouts.get(i as usize));
      let name = code.map_or_else(|| l.current_name.chars().take(2).collect(), Clone::clone);
      Some(name.to_uppercase())
    })
  });
  Button::new(Text::new(move || label.get().unwrap_or_default()).style(MIST_TEXT))
    .style(tile().padding(0, 8))
    .hover_style(TILE_HOVER_STYLE)
    .accessible_name("Keyboard layout")
    .visible(move || layouts.with(|l| l.as_ref().is_some_and(|l| l.layouts.len() > 1)))
    .on_click(|cx| cx.hyprland().next_keyboard_layout())
}

/// The battery's charge, when the machine has one: peach while charging,
/// and below 15 % while not.
fn battery(cx: &Cx) -> Row {
  let battery = cx.upower().display_device();
  let present = move || battery.with(|b| b.as_ref().is_some_and(|b| b.present));
  let charging = move || {
    battery.with(|b| {
      b.as_ref()
        .is_some_and(|b| b.state == BatteryState::Charging)
    })
  };
  let percent = move || battery.with(|b| b.as_ref().map_or(0.0, |b| b.percent));
  Row::new()
    .style(tile().padding(0, 8))
    .gap(6)
    .align(Align::Center)
    .visible(present)
    .child(pixel::icon(
      || pixel::BATTERY,
      CELL,
      move || {
        if charging() || percent() < 15.0 {
          PEACH
        } else {
          TEAL
        }
      },
    ))
    .child(Text::new(move || format!("{:.0}%", percent())).style(MIST_TEXT))
}

const MIST_TEXT: Style = Style::new().color(MIST).font(FONT);

fn clock(cx: &Cx) -> Button {
  let clock = cx.clock(Precision::Minute);
  Button::new(Text::new(move || clock.get().strftime("%H:%M").to_string()).style(MIST_TEXT))
    .style(tile().padding(0, 8))
    .hover_style(TILE_HOVER_STYLE)
    .accessible_name("Calendar")
    .on_click(|cx| controls::toggle(cx, Panel::Calendar))
}
