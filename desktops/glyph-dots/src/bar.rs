//! The reference's sidebar, turned into a slim top bar: the left panel's
//! button, the dotted logo (launcher), workspaces as dots and the track
//! playing, the clock and date (the calendar), the tray, status icons
//! (quick settings) and the power button.

use crate::dots;
use crate::theme::*;
use crate::{Panel, Shared, State};
use crabshell::prelude::*;

pub const HEIGHT: f32 = 52.0;
const PILL_Y: f32 = 8.0;
const PILL_H: f32 = 40.0;
const WS_PITCH: f32 = 24.0;
/// How far behind the moving head a passed dot still glows, in slots.
const TRAIL: f32 = 2.5;

fn hit(style: Style) -> Style {
  style.radius(PILL_H / 2.0).transition(FADE)
}
const HOVER: Style = Style::new().background(RAISED);

// -------------------------------------------------------------- workspaces

#[derive(Clone, Debug, PartialEq)]
struct Slot {
  id: i64,
  busy: bool,
}

fn workspaces(cx: &Cx, output: &str) -> Button {
  let mine = cx.hyprland().workspaces_on(output);
  let active = cx.memo(move || mine.with(|all| all.iter().find(|w| w.active)?.number()));
  let slots = cx.memo(move || {
    mine.with(|all| {
      let last = all
        .iter()
        .filter_map(|w| w.number())
        .chain(active.get())
        .max()
        .unwrap_or(1)
        .max(6);
      (1..=last)
        .map(|id| Slot {
          id,
          busy: all.iter().any(|w| w.number() == Some(id) && w.windows > 0),
        })
        .collect::<Vec<_>>()
    })
  });
  // A switch walks the white pill dot by dot: the head jumps from slot to
  // slot along an eased path, and the dots it passes flare and fade behind
  // it. One animation per switch, longer for longer jumps; at rest nothing
  // runs and the canvas isn't redrawn.
  let target = cx.memo(move || (active.get().unwrap_or(1) - 1) as f32);
  let last = std::cell::Cell::new(target.get_untracked());
  let walk = cx.animation(
    move || target.get(),
    move || {
      let to = target.get();
      let steps = (to - last.replace(to)).abs();
      Transition::new((150.0 + 75.0 * steps).min(620.0) as u32)
        .easing(Easing::Bezier(0.45, 0.0, 0.25, 1.0))
    },
  );
  let pos = walk.value();
  let from = cx.signal(target.get_untracked());
  cx.effect(move || {
    target.get();
    from.set(pos.get_untracked());
  });
  let dots = Canvas::new(move |pen| {
    let (p, to, from) = (pos.get(), target.get(), from.get());
    let y = PILL_H / 2.0;
    let head = p.round();
    // The trail dies down as the head lands.
    let fading = ((to - p).abs() * 2.0).min(1.0);
    let (lo, hi) = (from.min(to) - 0.01, from.max(to) + 0.01);
    slots.with(|all| {
      for (i, slot) in all.iter().enumerate() {
        let at = Point::new(i as f32 * WS_PITCH + WS_PITCH / 2.0, y);
        pen.fill(&Path::circle(at, 3.0), if slot.busy { MUTED } else { LINE });
        let k = i as f32;
        if k >= lo && k <= hi && k != head {
          let glow = fading * (1.0 - (p - k).abs() / TRAIL).max(0.0);
          if glow > 0.02 {
            pen.fill(&Path::circle(at, 3.0 + 0.8 * glow), INK.with_alpha(glow));
          }
        }
      }
    });
    if active.get().is_some() {
      let x = head * WS_PITCH + WS_PITCH / 2.0;
      pen.fill(
        &Path::rounded_rect(Rect::new(x - 11.0, y - 3.0, 22.0, 6.0), 3.0),
        INK,
      );
    }
  })
  .style(move || {
    Style::new()
      .width(slots.with(Vec::len) as f32 * WS_PITCH)
      .height(PILL_H)
  });
  let row = Stack::new()
    .child(dots)
    .child(Row::new().align(Align::Center).children_keyed(
      move || slots.get(),
      |s: &Slot| s.id,
      move |_cx, slot| {
        let id = slot.get_untracked().id;
        Button::new(Row::new())
          .accessible_name(format!("Workspace {id}"))
          .style(Style::new().width(WS_PITCH).height(PILL_H))
          .on_click(move |cx| cx.hyprland().focus_workspace(&id.to_string()))
      },
    ));
  Button::new(row)
    .cursor(CursorShape::Default)
    .on_scroll(|cx, steps| cx.hyprland().focus_relative_workspace(-steps.signum()))
}

// ------------------------------------------------------------------ status

/// The main keyboard's layout, as two capitals ("EN"), from Hyprland, or
/// empty with only one layout to switch between.
fn layout(cx: &Cx) -> Memo<String> {
  let layouts = cx.hyprland().keyboard_layouts();
  cx.memo(move || {
    layouts.with(|l| match l {
      Some(l) if l.layouts.len() > 1 => l
        .current_name
        .chars()
        .filter(|c| c.is_alphabetic())
        .take(2)
        .collect::<String>()
        .to_uppercase(),
      _ => String::new(),
    })
  })
}

/// The battery's charge, when the machine has one.
fn battery(cx: &Cx) -> Memo<Option<(String, f64)>> {
  let device = cx.upower().display_device();
  cx.memo(move || {
    device.with(|d| {
      d.as_ref()
        .filter(|d| d.present)
        .map(|d| (d.icon_name.clone(), d.percent))
    })
  })
}

pub fn network_icon(cx: &Cx) -> impl Fn() -> &'static str + Copy + 'static {
  let net = cx.network();
  let (devices, wifi) = (net.devices(), net.wifi_networks());
  move || {
    if let Some(w) = wifi.with(|all| all.iter().find(|w| w.connected).map(|w| w.strength)) {
      return match w {
        75.. => "network-wireless-signal-excellent-symbolic",
        50.. => "network-wireless-signal-good-symbolic",
        25.. => "network-wireless-signal-ok-symbolic",
        _ => "network-wireless-signal-weak-symbolic",
      };
    }
    let wired = devices.with(|all| {
      all
        .iter()
        .any(|d| d.kind == NetworkKind::Ethernet && d.state == NetworkState::Connected)
    });
    if wired {
      "network-wired-symbolic"
    } else {
      "network-offline-symbolic"
    }
  }
}

pub fn bluetooth_icon(cx: &Cx) -> impl Fn() -> &'static str + Copy + 'static {
  let bt = cx.bluetooth();
  let (adapters, devices) = (bt.adapters(), bt.devices());
  move || {
    let powered = adapters.with(|a| a.iter().any(|a| a.powered));
    let connected = devices.with(|d| d.iter().any(|d| d.connected));
    match (powered, connected) {
      (_, true) => "bluetooth-active-symbolic",
      (true, false) => "bluetooth-symbolic",
      _ => "bluetooth-disabled-symbolic",
    }
  }
}

pub fn volume_icon(cx: &Cx) -> impl Fn() -> &'static str + Copy + 'static {
  let sink = cx.audio().default_sink();
  move || {
    sink.with(|s| match s {
      Some(s) if s.muted || s.volume_percent == 0 => "audio-volume-muted-symbolic",
      Some(s) if s.volume_percent < 34 => "audio-volume-low-symbolic",
      Some(s) if s.volume_percent < 67 => "audio-volume-medium-symbolic",
      Some(_) => "audio-volume-high-symbolic",
      None => "audio-volume-muted-symbolic",
    })
  }
}

pub fn profile_icon(cx: &Cx) -> impl Fn() -> &'static str + Copy + 'static {
  let profile = cx.power_profiles().active();
  move || match profile.get() {
    Some(PowerProfile::Performance) => "power-profile-performance-symbolic",
    Some(PowerProfile::PowerSaver) => "power-profile-power-saver-symbolic",
    _ => "power-profile-balanced-symbolic",
  }
}

fn glyph(name: impl Fn() -> &'static str + 'static) -> Icon {
  Icon::new(move || named(name())).size(16).tint(INK)
}

fn status(cx: &Cx, s: State) -> Button {
  let layout = layout(cx);
  let battery = battery(cx);
  let notes = cx.notifications().list();
  let bell = move || {
    if s.dnd.get() {
      "notifications-disabled-symbolic"
    } else {
      "preferences-system-notifications-symbolic"
    }
  };
  let row = Row::new()
    .gap(18)
    .align(Align::Center)
    .style(Style::new().padding(0, 16).height(PILL_H))
    // A click on the layout switches to the next; the rest opens quick settings.
    .child(
      Button::new(
        Text::new(move || layout.get()).style(Style::new().font(caps(11.0, 1.6)).color(MUTED)),
      )
      .accessible_name("Keyboard layout")
      .visible(move || !layout.with(String::is_empty))
      .style(Style::new().padding(4, 6).radius(10.0))
      .hover_style(Style::new().background(LINE))
      .on_click(|cx| cx.hyprland().next_keyboard_layout()),
    )
    .child(glyph(network_icon(cx)))
    .child(glyph(bluetooth_icon(cx)))
    .child(glyph(volume_icon(cx)))
    .child(
      Row::new()
        .gap(6)
        .align(Align::Center)
        .visible(move || battery.with(Option::is_some))
        .child(
          Icon::new(move || {
            named(&battery.with(|b| b.as_ref().map(|b| b.0.clone()).unwrap_or_default()))
          })
          .size(16)
          .tint(INK),
        )
        .child(
          Text::new(move || {
            battery.with(|b| b.as_ref().map_or(String::new(), |b| format!("{:.0}", b.1)))
          })
          .style(Style::new().font(caps(11.0, 1.2)).color(MUTED)),
        ),
    )
    .child(
      Stack::new().child(glyph(bell)).child(
        Row::new()
          .style(
            Style::new()
              .left(12.0)
              .top(-1.0)
              .width(5.0)
              .height(5.0)
              .radius(2.5)
              .background(INK),
          )
          .visible(move || !s.dnd.get() && notes.with(|n| !n.is_empty())),
      ),
    )
    .child(glyph(profile_icon(cx)));
  Button::new(row)
    .accessible_name("Quick settings")
    .style(move || {
      hit(if s.is(Panel::Quick) {
        HOVER
      } else {
        Style::new()
      })
    })
    .hover_style(HOVER)
    .on_click(move |_| s.toggle(Panel::Quick))
    .on_scroll(|cx, steps| cx.audio().change_volume(-steps * 5))
}

// ------------------------------------------------------------------ window

/// The track playing, after the workspaces; it opens the left panel's player.
fn playing(s: State, sh: Shared) -> Button {
  let p = sh.player;
  let on = move || {
    p.with(|p| {
      p.as_ref()
        .is_some_and(|p| p.status == PlaybackStatus::Playing)
    })
  };
  Button::new(
    Row::new()
      .gap(8)
      .align(Align::Center)
      .child(
        Canvas::new(|pen| {
          // Three dots of a still equalizer.
          for (i, h) in [2.0, 3.5, 2.5].into_iter().enumerate() {
            let x = 2.0 + i as f32 * 5.0;
            pen.fill(&Path::circle(Point::new(x, 7.0 - h), 1.6), INK);
            pen.fill(&Path::circle(Point::new(x, 7.0 + h), 1.6), INK);
          }
        })
        .style(Style::new().width(14.0).height(14.0)),
      )
      .child(
        Text::new(move || {
          p.with(|p| {
            p.as_ref()
              .map_or(String::new(), |p| match p.artists.first() {
                Some(a) => format!("{} · {a}", p.title),
                None => p.title.clone(),
              })
          })
        })
        .elide(Elide::End)
        .style(Style::new().font(sans(13.0)).color(MUTED).max_width(280.0)),
      ),
  )
  .accessible_name("Now playing")
  .visible(on)
  .style(hit(Style::new().padding(0, 14).height(PILL_H)))
  .hover_style(HOVER)
  .on_click(move |_| s.toggle(Panel::Home))
}

pub fn window(cx: &Cx, o: &Output, s: State, sh: Shared) -> PanelWindow {
  let screen = crate::screen(cx, o);
  let now = cx.clock(Precision::Minute);
  let launcher = Button::new(dots::logo(24.0, INK))
    .accessible_name("Launcher")
    .style(move || {
      hit(Style::new().width(PILL_H).height(PILL_H)).merge(if s.is(Panel::Launcher) {
        HOVER
      } else {
        Style::new()
      })
    })
    .hover_style(HOVER)
    .on_click(move |_| s.toggle(Panel::Launcher));
  // A 3 x 3 dot grid with its left column lit: the left panel.
  let home = Button::new(
    Canvas::new(move |pen| {
      for col in 0..3 {
        for row in 0..3 {
          let lit = col == 0 || s.is(Panel::Home);
          let at = Point::new(3.0 + col as f32 * 6.0, 3.0 + row as f32 * 6.0);
          pen.fill(&Path::circle(at, 2.0), if lit { INK } else { FAINT });
        }
      }
    })
    .style(Style::new().width(18.0).height(18.0)),
  )
  .accessible_name("Home panel")
  .style(move || {
    hit(Style::new().width(PILL_H).height(PILL_H)).merge(if s.is(Panel::Home) {
      HOVER
    } else {
      Style::new()
    })
  })
  .hover_style(HOVER)
  .on_click(move |_| s.toggle(Panel::Home));
  let clock = Button::new(
    Row::new()
      .gap(12)
      .align(Align::Center)
      .child(dots::clock_text(cx, now, 25.0, INK))
      .child(
        Text::new(move || now.get().strftime("%a %-d").to_string().to_uppercase()).style(
          Style::new()
            .font(caps(11.0, 2.2))
            .color(MUTED)
            .padding_top(2),
        ),
      ),
  )
  .accessible_name("Calendar")
  .style(move || {
    hit(Style::new().padding(0, 16).height(PILL_H)).merge(if s.is(Panel::Calendar) {
      HOVER
    } else {
      Style::new()
    })
  })
  .hover_style(HOVER)
  .on_click(move |_| s.toggle(Panel::Calendar));
  let power = Button::new(icon("system-shutdown-symbolic", 15, MUTED))
    .accessible_name("Power")
    .style(move || {
      hit(Style::new().width(PILL_H).height(PILL_H)).merge(if s.is(Panel::Power) {
        HOVER
      } else {
        Style::new()
      })
    })
    .hover_style(HOVER)
    .on_click(move |_| s.toggle(Panel::Power));

  let pill = Stack::new()
    .style(
      Style::new()
        .left(10.0)
        .right(10.0)
        .top(PILL_Y)
        .height(PILL_H)
        .radius(PILL_H / 2.0)
        .background(CARD),
    )
    .child(
      Row::new()
        .align(Align::Center)
        .gap(4)
        .style(Style::new().left(0.0).top(0.0).height(PILL_H))
        .child(home)
        .child(launcher)
        .child(workspaces(cx, &o.name()))
        .child(playing(s, sh)),
    )
    .child(
      Row::new()
        .justify(Justify::Center)
        .style(Style::new().left(0.0).right(0.0).top(0.0).height(PILL_H))
        .child(clock),
    )
    .child(
      Row::new()
        .align(Align::Center)
        .gap(2)
        .style(Style::new().right(0.0).top(0.0).height(PILL_H))
        .child(
          Tray::new()
            .icon_size(16)
            .icon_filters(
              ImageFilters::new()
                .saturation(0.0)
                .contrast(1.5)
                .halftone(2.0)
                .min_dot(0.8),
            )
            .menu_style(
              Style::new()
                .background(CARD)
                .border(1.0, RAISED)
                .radius(16.0)
                .padding(6, 0)
                .color(INK)
                .font(sans(13.5)),
            ),
        )
        .child(status(cx, s))
        .child(power),
    );
  PanelWindow::new(o)
    .anchors(Edge::Top | Edge::Left | Edge::Right)
    .height(HEIGHT as u32)
    .layer(Layer::Top)
    .exclusive_zone(HEIGHT as i32)
    .namespace("glyph-dots-bar")
    // Quick settings' caffeine toggle keeps the screen awake through the bar.
    .inhibit_idle(move || s.caffeine.get())
    .mask(move || {
      let width = screen.get().0 as u32;
      Some(
        Region::rect(10, PILL_Y as i32, width.saturating_sub(20), PILL_H as u32)
          .radius(PILL_H / 2.0),
      )
    })
    .style(ROOT)
    .child(
      Stack::new()
        .style(move || Style::new().width(screen.get().0).height(HEIGHT))
        .child(pill),
    )
}
