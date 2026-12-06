//! The right edge: notifications from the top corner, the volume OSD and
//! the session menu from the middle.

use crate::control::switch;
use crate::dashboard::seal;
use crate::shape::BORDER;
use crate::theme::*;
use crate::{Motion, State};
use crabshell::prelude::*;
use std::time::{Duration, SystemTime};

/// Depth from the right edge and height, border band included.
pub const SESSION: (f32, f32) = (88.0, 488.0);
pub const OSD: (f32, f32) = (72.0, 344.0);
pub const NOTES_W: f32 = 372.0;
const CARD_W: f32 = NOTES_W - 14.0 - 20.0;
/// The body's width: the card less its padding, picture, dismiss button and gaps.
const BODY_W: f32 = CARD_W - 24.0 - 34.0 - 10.0 - 22.0 - 10.0;
/// Lines of body an expanded card shows; more is elided.
const BODY_LINES: u32 = 8;
const SHOWN: usize = 3;
/// The center's list scrolls past this height, which leaves the volume OSD
/// room below the drawer.
const LIST_MAX: f32 = 480.0;

// ------------------------------------------------------------ notifications

/// Be the notification server. Do not disturb, or the open center, keeps
/// new notifications out of the popups; opening the center ends the
/// popups showing, since it lists them.
pub fn serve_notifications(cx: &Cx, s: State) {
  let server = cx.notifications();
  let quiet = server.clone();
  server.on_notification(move |n| {
    let silenced = s.dnd.get_untracked() && n.urgency != Urgency::Critical;
    if silenced || s.notifications.get_untracked() {
      quiet.hide_popup(n.id);
    }
  });
  let popups = server.popups();
  cx.effect(move || {
    if s.notifications.get() {
      for id in untrack(|| popups.with(|p| p.iter().map(|n| n.id).collect::<Vec<_>>())) {
        server.hide_popup(id);
      }
    }
  });
}

/// The notifications the drawer shows: live popups, or the whole history,
/// newest first, while it is the notification center.
fn shown(cx: &Cx, s: State) -> Memo<Vec<Notification>> {
  let n = cx.notifications();
  let (popups, history) = (n.popups(), n.list());
  cx.memo(move || {
    if s.notifications.get() {
      history.with(|h| h.iter().rev().cloned().collect())
    } else {
      popups.with(|p| p.iter().take(SHOWN).cloned().collect())
    }
  })
}

fn visible_actions(n: &Notification) -> Vec<(String, String)> {
  n.actions
    .iter()
    .filter(|(k, _)| k != "default")
    .take(3)
    .cloned()
    .collect()
}

/// The drawer's depth: the card column's size (`cards`, measured by
/// `notifications`) plus a margin, or 0 with nothing to show. Measured, not
/// added up, because an expanded card is as tall as its wrapped body.
pub fn notes_height(cx: &Cx, s: State, cards: Signal<Size>) -> Memo<f32> {
  let items = shown(cx, s);
  cx.memo(move || {
    if items.with(Vec::is_empty) && !s.notifications.get() {
      0.0
    } else {
      cards.get().height + 16.0
    }
  })
}

fn ago(received: SystemTime) -> String {
  let secs = received.elapsed().map_or(0, |d| d.as_secs());
  match secs {
    0..60 => "now".into(),
    60..3600 => format!("{}m", secs / 60),
    _ => format!("{}h", secs / 3600),
  }
}

fn note_card(cx: &Cx, note: Memo<Notification>) -> Button {
  let clock = cx.clock(Precision::Minute);
  let app = cx.clone();
  let glyph = move || {
    note.with(|n| {
      n.image.clone().or_else(|| {
        app
          .app_icon(&n.app_icon, 18)
          .or_else(|| Some(named("preferences-system-notifications-symbolic")))
      })
    })
  };
  let symbolic = move || {
    note.with(|n| n.image.is_none() && (n.app_icon.is_empty() || n.app_icon.ends_with("-symbolic")))
  };
  let actions = cx.memo(move || note.with(visible_actions));
  // A body that runs past one line gets a chevron that shows all of it.
  let expanded = cx.signal(false);
  let overflows = cx.signal(false);
  let body = move || note.with(|n| n.body.trim().to_owned());
  let long = cx.memo(move || expanded.get() || overflows.get() || body().contains('\n'));
  Button::new(
    Column::new()
      .gap(8)
      .style(Style::new().width(CARD_W - 24.0))
      .child(
        Row::new()
          .gap(10)
          .align(Align::Center)
          .child(
            Stack::new()
              .style(
                Style::new()
                  .width(34.0)
                  .height(34.0)
                  .radius(17.0)
                  .background(PILL)
                  .clip(true),
              )
              .child(
                Image::from_source(glyph)
                  .width(18)
                  .height(18)
                  .tint(move || if symbolic() { Some(INK) } else { None })
                  .style(
                    Style::new()
                      .align_self(Align::Center)
                      .justify_self(Align::Center),
                  ),
              ),
          )
          .child(
            Column::new()
              .gap(2)
              .style(Style::new().grow(1.0).shrink(1.0))
              .child(
                Row::new()
                  .gap(5)
                  .align(Align::Center)
                  .child(
                    Text::new(move || note.with(|n| n.summary.clone()))
                      .elide(Elide::End)
                      .style(Style::new().font(medium(13.5)).color(INK).shrink(1.0)),
                  )
                  .child(
                    Text::new(move || {
                      clock.get();
                      format!("•  {}", ago(note.with(|n| n.received)))
                    })
                    .style(Style::new().font(sans(11.5)).color(MUTED).shrink(0.0)),
                  ),
              )
              .child(
                Text::new(move || {
                  if expanded.get() {
                    body()
                  } else {
                    body().replace('\n', " ")
                  }
                })
                .elide(Elide::End)
                .overflows(overflows)
                .max_lines(move || if expanded.get() { BODY_LINES } else { 1 })
                // Narrower by the chevron and its gap when it shows,
                // so the row keeps the other cards' left edge.
                .style(move || {
                  let chevron = if long.get() { 32.0 } else { 0.0 };
                  Style::new()
                    .font(sans(12.5))
                    .color(MUTED)
                    .max_width(BODY_W - chevron)
                }),
              ),
          )
          .child(
            Button::new(
              Icon::new(move || {
                named(if expanded.get() {
                  "pan-up-symbolic"
                } else {
                  "pan-down-symbolic"
                })
              })
              .size(13)
              .tint(MUTED),
            )
            .accessible_name(move || {
              if expanded.get() {
                "Show less"
              } else {
                "Show all"
              }
              .to_owned()
            })
            .visible(move || long.get())
            .style(Style::new().padding(4, 4).radius(10.0))
            .hover_style(Style::new().background(HOVER))
            .on_click(move |_| expanded.update(|e| *e = !*e)),
          )
          .child(
            Button::new(icon("window-close-symbolic", 13, MUTED))
              .accessible_name("Dismiss")
              .style(Style::new().padding(4, 4).radius(10.0))
              .hover_style(Style::new().background(HOVER))
              .on_click(move |cx| cx.notifications().dismiss(note.with(|n| n.id))),
          ),
      )
      .child(
        Row::new()
          .gap(6)
          .style(Style::new().padding_left(44))
          .visible(move || actions.with(|a| !a.is_empty()))
          .children_keyed(
            move || actions.get(),
            |a: &(String, String)| a.0.clone(),
            move |_cx, action| {
              Button::new(
                Text::new(move || action.with(|a| a.1.clone()))
                  .style(Style::new().font(sans(12.5)).color(INK)),
              )
              .style(
                Style::new()
                  .padding(5, 11)
                  .radius(12.0)
                  .background(SURFACE)
                  .transition(FADE),
              )
              .hover_style(Style::new().background(BLUSH))
              .on_click(move |cx| {
                cx.notifications()
                  .invoke(note.with(|n| n.id), &action.with(|a| a.0.clone()))
              })
            },
          ),
      ),
  )
  .style(CARD_STYLE.width(CARD_W).padding(12, 12))
  .hover_style(Style::new().background(HOVER))
  .on_click(move |cx| {
    let (id, default) = note.with(|n| (n.id, n.actions.iter().any(|(k, _)| k == "default")));
    if default {
      cx.notifications().invoke(id, "default");
    } else {
      cx.notifications().dismiss(id);
    }
  })
  .on_middle_click(move |cx| cx.notifications().dismiss(note.with(|n| n.id)))
}

/// The center's header: the count, do not disturb and "Clear all".
fn center_header(cx: &Cx, s: State) -> Row {
  let history = cx.notifications().list();
  let count = cx.memo(move || history.with(Vec::len));
  Row::new()
    .align(Align::Center)
    .gap(8)
    .style(Style::new().width(CARD_W).height(32.0).padding(0, 4))
    .child(Text::new("Notifications").style(Style::new().font(medium(14.5)).color(INK)))
    .child(
      Text::new(move || count.get().to_string())
        .style(CAPTION)
        .visible(move || count.get() > 0),
    )
    .child(Spacer::new())
    .child(Text::new("Silent").style(CAPTION))
    .child(switch(
      "Do not disturb",
      move || s.dnd.get(),
      move |_, on| s.dnd.set(on),
    ))
    .child(
      Button::new(Text::new("Clear all").style(Style::new().font(sans(12.5)).color(INK)))
        .style(Style::new().padding(5, 10).radius(12.0).transition(FADE))
        .hover_style(Style::new().background(HOVER))
        .visible(move || count.get() > 0)
        .on_click(|cx| cx.notifications().clear()),
    )
}

/// The box stays put at the corner and the cards slide in from it, so
/// opening moves a layer instead of laying the cards out. Opened from IPC,
/// it is the notification center: the whole history, scrolling past
/// `LIST_MAX`, under a header.
pub fn notifications(
  cx: &Cx,
  s: State,
  m: Motion,
  cards: Signal<Size>,
  hovered: Signal<bool>,
) -> Button {
  let items = shown(cx, s);
  // The popups wait while the pointer is on them.
  let server = cx.notifications();
  let popups = server.popups();
  cx.effect(move || {
    let held = hovered.get() && !s.notifications.get();
    for id in popups.with(|p| p.iter().map(|n| n.id).collect::<Vec<_>>()) {
      server.hold_popup(id, held);
    }
  });
  let empty = Row::new()
    .align(Align::Center)
    .gap(10)
    .padding(0, 12)
    .style(CARD_STYLE.width(CARD_W).height(48.0))
    .visible(move || items.with(Vec::is_empty))
    .child(icon("preferences-system-notifications-symbolic", 16, MUTED))
    .child(Text::new("No notifications").style(CAPTION));
  let list_size = cx.signal(Size::default());
  let list = Column::new()
    .gap(8)
    .measured(list_size)
    .children_keyed(move || items.get(), |n: &Notification| n.id, note_card)
    .displaced(MORPH)
    .exit(Duration::from_millis(1));
  Button::new(
    Column::new()
      .gap(8)
      .style(move || {
        let f = m.frame_corner();
        let h = m.notes_h.get();
        Style::new()
          .left(0.0)
          .top(0.0)
          .width(NOTES_W)
          .padding_top(BORDER as u32 + 12)
          .padding_left(14)
          .translate(NOTES_W - f.0, f.1 - h)
          .opacity((m.notes.get() * 1.4 - 0.2).clamp(0.0, 1.0))
      })
      .measured(cards)
      .child(center_header(cx, s).visible(move || s.notifications.get()))
      .child(empty)
      .child(
        ScrollView::new(list)
          .style(move || {
            Style::new()
              .width(CARD_W)
              .height(list_size.get().height.min(LIST_MAX))
          })
          .visible(move || items.with(|i| !i.is_empty())),
      ),
  )
  .cursor(CursorShape::Default)
  .hovered(hovered)
  .style(move || {
    let (w, _) = m.size.get();
    Style::new()
      .left(w - NOTES_W)
      .top(0.0)
      .width(NOTES_W)
      .height(m.notes_h.get())
      .clip(true)
  })
  .visible(move || s.notifications.get() || m.notes.get() > 0.001)
}

const DEMO: [(&str, &str, &str, &str, &str); 3] = [
  (
    "Calendar",
    "x-office-calendar-symbolic",
    "Ink study at 18:00",
    "Bring the long-haired brush, a fresh sheet of Xuan paper and the inkstone. We start with bamboo, then mist over the mountains.",
    r#"["default","Open","snooze","Snooze"]"#,
  ),
  (
    "Music",
    "audio-x-generic-symbolic",
    "Rain on the Lake",
    "The Quiet Brush Quartet · Mountain Hours",
    "[]",
  ),
  (
    "Updates",
    "software-update-available-symbolic",
    "System is up to date",
    "214 packages were upgraded overnight.",
    "[]",
  ),
];

/// Dismisses only the sample notifications, leaving real ones alone.
pub fn clear_demo(cx: &Cx) -> usize {
  let n = cx.notifications();
  let ids: Vec<u32> = n.list().with_untracked(|all| {
    all
      .iter()
      .filter(|x| DEMO.iter().any(|d| d.0 == x.app_name && d.2 == x.summary))
      .map(|x| x.id)
      .collect()
  });
  for id in &ids {
    n.dismiss(*id);
  }
  ids.len()
}

pub fn demo_notifications(cx: &Cx) {
  // 150 ms apart, so they always stack in the same order (Calendar last).
  for (i, (app, icon, summary, body, actions)) in DEMO.into_iter().enumerate() {
    let send = cx.clone();
    cx.after(Duration::from_millis(150 * i as u64), move || {
      send.exec_detached([
        "gdbus",
        "call",
        "--session",
        "--dest",
        "org.freedesktop.Notifications",
        "--object-path",
        "/org/freedesktop/Notifications",
        "--method",
        "org.freedesktop.Notifications.Notify",
        app,
        "0",
        icon,
        summary,
        body,
        actions,
        "{}",
        "20000",
      ]);
    });
  }
}

// ---------------------------------------------------------------------- OSD

/// The first backlight's brightness as a percentage, or `None` without one,
/// as on a desktop monitor.
pub fn backlight(cx: &Cx) -> impl Fn() -> Option<(String, u32, u32)> + Copy + 'static {
  let devices = cx.brightness().devices();
  move || {
    devices.with(|d| {
      d.first().map(|b| {
        let max = b.max_brightness.max(1);
        (b.name.clone(), (b.brightness * 100 + max / 2) / max, max)
      })
    })
  }
}

/// Shows the OSD for 1.5 s after each change to the default output or the
/// backlight, unless the control center, with its own sliders, is open.
pub fn watch_volume(cx: &Cx, s: State) {
  let sink = cx.audio().default_sink();
  let light = backlight(cx);
  let hide = cx
    .after(Duration::from_millis(1500), move || s.osd.set(false))
    .stopped();
  let show = move || {
    if !s.cc.get_untracked() {
      s.osd.set(true);
      hide.restart();
    }
  };
  cx.on_change(
    move || sink.with(|s| s.as_ref().map(|s| (s.volume_percent, s.muted))),
    move |_, _| show(),
  );
  cx.on_change(move || light().map(|l| l.1), move |_, _| show());
}

fn level_slider(
  cx: &Cx,
  value: impl Fn() -> Option<(u32, bool)> + Copy + 'static,
  send: impl Fn(&Cx, u32) + 'static,
  glyph: impl Fn(u32, bool) -> &'static str + Copy + 'static,
) -> Stack {
  const H: f32 = 150.0;
  const W: f32 = 34.0;
  // Follow the outside value, and send only real changes back: the audio
  // setters pass over their own late echoes, so a held handle stays put.
  let v = cx.signal(value().map_or(0.0, |v| v.0 as f32));
  cx.effect(move || v.set(value().map_or(0.0, |v| v.0 as f32)));
  let out = cx.clone();
  cx.effect(move || {
    let now = v.get().round() as u32;
    if untrack(value).is_some_and(|(cur, _)| cur != now) {
      send(&out, now);
    }
  });
  let shown = cx.animate(move || v.get(), Transition::new(160));
  // Where the handle's top sits; the fill runs from there to the bottom,
  // so its round top holds the handle concentrically.
  let top = move || (1.0 - (shown.get() / 100.0).clamp(0.0, 1.0)) * (H - W);
  let clear = Color::rgba(0, 0, 0, 0);
  Stack::new()
    .style(
      Style::new()
        .width(W)
        .height(H)
        .radius(W / 2.0)
        .background(PILL),
    )
    .child(Row::new().style(move || {
      Style::new()
        .left(0.0)
        .top(top())
        .width(W)
        .height(H - top())
        .radius(W / 2.0)
        .background(UMBER)
    }))
    .child(
      Slider::new(v)
        .range(0.0, 100.0)
        .step(1.0)
        .wheel_step(5.0)
        .vertical(true)
        .style(Style::new().width(W).height(H).radius(W / 2.0))
        .fill_style(Style::new().background(clear))
        .handle_style(
          Style::new()
            .width(W)
            .height(W)
            .radius(W / 2.0)
            .background(clear),
        ),
    )
    .child(
      Stack::new()
        .style(move || {
          Style::new()
            .left(2.0)
            .top(2.0 + top())
            .width(W - 4.0)
            .height(W - 4.0)
            .radius((W - 4.0) / 2.0)
            .background(ACCENT_DEEP)
        })
        .child(
          Icon::new(move || {
            let (p, muted) = value().unwrap_or((0, true));
            named(glyph(p, muted))
          })
          .size(16)
          .tint(ON_ACCENT)
          .style(
            Style::new()
              .align_self(Align::Center)
              .justify_self(Align::Center),
          ),
        ),
    )
}

pub fn osd(cx: &Cx, m: Motion) -> Column {
  let audio = cx.audio();
  let (sink, source) = (audio.default_sink(), audio.default_source());
  let volume = move || sink.with(|s| s.as_ref().map(|s| (s.volume_percent, s.muted)));
  let mic = move || source.with(|s| s.as_ref().map(|s| (s.volume_percent, s.muted)));
  let speaker = |p: u32, muted: bool| match (muted, p) {
    (true, _) | (_, 0) => "audio-volume-muted-symbolic",
    (_, ..34) => "audio-volume-low-symbolic",
    (_, ..67) => "audio-volume-medium-symbolic",
    _ => "audio-volume-high-symbolic",
  };
  let microphone = |p: u32, muted: bool| {
    if muted || p == 0 {
      "microphone-sensitivity-muted-symbolic"
    } else {
      "audio-input-microphone-symbolic"
    }
  };
  let light = backlight(cx);
  let alive =
    cx.memo(move || m.osd.get() > 0.001 && m.session.get() * SESSION.0 < m.osd.get() * OSD.0);
  Column::new()
    .align(Align::Center)
    .justify(Justify::Center)
    .gap(14)
    .style(move || {
      let (w, _) = m.size.get();
      Style::new()
        .left(w - OSD.0)
        .top(m.osd_top())
        .width(OSD.0 - BORDER)
        .height(OSD.1)
        .translate((1.0 - m.osd.get()) * OSD.0, 0.0)
        .opacity((m.osd.get() * 1.4 - 0.2).clamp(0.0, 1.0))
    })
    .visible(move || alive.get())
    .child(
      Button::new(level_slider(
        cx,
        volume,
        |cx, p| {
          if let Some(name) = cx
            .audio()
            .default_sink()
            .with_untracked(|s| s.as_ref().map(|s| s.name.clone()))
          {
            cx.audio().set_sink_volume(&name, p);
          }
        },
        speaker,
      ))
      .cursor(CursorShape::Default)
      .on_scroll(|cx, steps| cx.audio().change_volume(steps * 5)),
    )
    // The backlight's level where there is one, else the microphone's.
    .child(
      level_slider(
        cx,
        move || light().map(|l| (l.1, false)),
        move |cx, p| {
          if let Some((name, _, max)) = untrack(light) {
            cx.brightness().set(&name, (p * max + 50) / 100);
          }
        },
        |_, _| "display-brightness-symbolic",
      )
      .visible(move || light().is_some()),
    )
    .child(
      level_slider(
        cx,
        mic,
        |cx, p| {
          if let Some(name) = cx
            .audio()
            .default_source()
            .with_untracked(|s| s.as_ref().map(|s| s.name.clone()))
          {
            cx.audio().set_source_volume(&name, p);
          }
        },
        microphone,
      )
      .visible(move || light().is_none()),
    )
}

// ------------------------------------------------------------------ session

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Action {
  Lock,
  Logout,
  Shutdown,
  Suspend,
  Hibernate,
  Reboot,
}

pub const ACTIONS: [(Action, &str, &str); 6] = [
  (Action::Lock, "system-lock-screen-symbolic", "Lock"),
  (Action::Logout, "system-log-out-symbolic", "Log out"),
  (Action::Shutdown, "system-shutdown-symbolic", "Shut down"),
  (Action::Suspend, "weather-clear-night-symbolic", "Suspend"),
  (Action::Hibernate, "weather-snow-symbolic", "Hibernate"),
  (Action::Reboot, "system-reboot-symbolic", "Restart"),
];

pub fn act(cx: &Cx, s: State, action: Action) {
  s.close_all();
  let logind = cx.logind();
  match action {
    Action::Lock => s.locked.set(true),
    // Sent in the syntax the running Hyprland reads, Lua on 0.57.
    Action::Logout => cx.hyprland().exit(),
    Action::Shutdown => logind.power_off(),
    Action::Suspend => logind.suspend(),
    Action::Hibernate => logind.hibernate(),
    Action::Reboot => logind.reboot(),
  }
}

pub fn session_key(cx: &Cx, s: State, event: &KeyEvent) -> bool {
  match event.key {
    Key::Down | Key::Tab => s.session_pick.update(|i| *i = (*i + 1) % ACTIONS.len()),
    Key::Up => s
      .session_pick
      .update(|i| *i = (*i + ACTIONS.len() - 1) % ACTIONS.len()),
    Key::Enter => act(cx, s, ACTIONS[s.session_pick.get_untracked()].0),
    _ => return false,
  }
  true
}

/// A session button's side; seven slots (three above and three below the seal)
/// and six gaps fill the menu.
const KEY: f32 = 56.0;

pub fn session(cx: &Cx, s: State, m: Motion, hovered: Signal<bool>) -> Button {
  cx.effect(move || {
    if s.session.get() {
      untrack(|| s.session_pick.set(0));
    }
  });
  let button = |index: usize| {
    let (action, glyph, name) = ACTIONS[index];
    let hovered = cx.signal(false);
    cx.effect(move || {
      if hovered.get() {
        s.session_pick.set(index);
      }
    });
    Button::new(icon(glyph, 22, INK))
      .accessible_name(name)
      .hovered(hovered)
      .style(move || {
        let on = s.session_pick.get() == index;
        Style::new()
          .width(KEY)
          .height(KEY)
          .radius(if on { 19.0 } else { 16.0 })
          .background(if on { BLUSH } else { CARD })
          .transition(Transition::new(180))
      })
      .on_click(move |cx| act(cx, s, action))
  };
  let alive = cx.memo(move || {
    (s.session.get() || m.session.get() > 0.001)
      && (s.session.get() || m.session.get() * SESSION.0 >= m.osd.get() * OSD.0)
  });
  let menu = Column::new()
    .align(Align::Center)
    .gap(12)
    .style(move || {
      Style::new()
        .width(SESSION.0)
        .height(SESSION.1)
        .padding_top(12)
        .padding_bottom(12)
        .padding_right(BORDER as u32)
        .translate((1.0 - m.session.get()) * SESSION.0, 0.0)
        .opacity((m.session.get() * 1.4 - 0.2).clamp(0.0, 1.0))
    })
    .child(button(0))
    .child(button(1))
    .child(button(2))
    .child(
      Stack::new()
        .style(Style::new().width(KEY).height(KEY))
        .child(
          Stack::new()
            .style(
              Style::new()
                .align_self(Align::Center)
                .justify_self(Align::Center),
            )
            .child(seal("休", 40.0)),
        ),
    )
    .child(button(3))
    .child(button(4))
    .child(button(5));
  // The box spans all the way to the screen edge so hovering at the right
  // border keeps the peeked drawer open without oscillating with the hot edge.
  Button::new(menu)
    .cursor(CursorShape::Default)
    .hovered(hovered)
    .style(move || {
      let (w, h) = m.size.get();
      Style::new()
        .left(w - SESSION.0)
        .top((h - SESSION.1) / 2.0)
        .width(SESSION.0)
        .height(SESSION.1)
        .clip(true)
    })
    .visible(move || alive.get())
}
