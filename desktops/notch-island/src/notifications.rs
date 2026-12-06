//! The shell is the notification server. A new notification opens the
//! island for a few seconds; the history lives on its own page.

use crate::State;
use crate::theme::*;
use crabshell::prelude::*;
use std::time::{Duration, SystemTime};

/// Sample notifications for screenshots, sent over D-Bus like any app's.
const DEMO: &[(&str, &str, &str, &str)] = &[
  (
    "Calendar",
    "x-office-calendar",
    "Design review",
    "In 15 minutes · Studio 4 with Mara and Ken",
  ),
  (
    "Messages",
    "internet-chat",
    "Aiko",
    "The light over the field is unreal tonight. Bring the camera?",
  ),
  (
    "Weather",
    "weather-few-clouds",
    "Clearing this evening",
    "Wind from the west, 12 km/h. Sunset at 16:41.",
  ),
];

pub fn watch(cx: &Cx, s: State) {
  let n = cx.notifications();
  n.set_default_timeout(Duration::from_secs(5));
  let quiet = n.clone();
  n.on_notification(move |note| {
    s.unseen
      .set(!untrack(|| s.showing(crate::View::Notifications)));
    if s.dnd.get_untracked() {
      quiet.hide_popup(note.id);
      return;
    }
    if !s.open.get_untracked() {
      s.toast.set(Some(note.id));
      s.toast_timer.restart();
    }
  });
}

pub fn demo(cx: &Cx) {
  for (app, icon, summary, body) in DEMO {
    cx.exec_detached([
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
      "[]",
      "{}",
      "6000",
    ]);
  }
}

pub fn clear_demo(cx: &Cx) -> usize {
  let n = cx.notifications();
  let ids: Vec<u32> = n.list().with_untracked(|all| {
    all
      .iter()
      .filter(|note| {
        DEMO
          .iter()
          .any(|d| d.0 == note.app_name && d.2 == note.summary)
      })
      .map(|note| note.id)
      .collect()
  });
  for id in &ids {
    n.dismiss(*id);
  }
  ids.len()
}

/// The notification with this id, from the history or the popups.
pub fn by_id(cx: &Cx, id: impl Fn() -> Option<u32> + 'static) -> Memo<Option<Notification>> {
  let n = cx.notifications();
  let (list, popups) = (n.list(), n.popups());
  cx.memo(move || {
    let id = id()?;
    let find = |all: &Vec<Notification>| all.iter().find(|n| n.id == id).cloned();
    list.with(find).or_else(|| popups.with(find))
  })
}

fn age(at: SystemTime) -> String {
  let secs = SystemTime::now()
    .duration_since(at)
    .map_or(0, |d| d.as_secs());
  match secs {
    0..60 => "now".into(),
    60..3600 => format!("{}m", secs / 60),
    3600..86400 => format!("{}h", secs / 3600),
    _ => format!("{}d", secs / 86400),
  }
}

fn picture(cx: &Cx, note: Memo<Option<Notification>>, size: u32) -> Stack {
  let status = cx.signal(ImageStatus::Empty);
  let icons = cx.clone();
  let source = move || {
    note.with(|n| {
      let n = n.as_ref()?;
      n.image
        .clone()
        .or_else(|| icons.app_icon(&n.app_icon, size))
    })
  };
  // An icon name the theme lacks shows the bell instead of an empty tile.
  let has = move || status.get() == ImageStatus::Ready;
  Stack::new()
    .style(
      Style::new()
        .width(size as f32)
        .height(size as f32)
        .radius(size as f32 * 0.26)
        .background(FILL2)
        .clip(true),
    )
    .child(
      Row::new()
        .align(Align::Center)
        .justify(Justify::Center)
        .visible(move || !has())
        .child(
          Text::glyph("bell-fill").style(
            Style::new()
              .font(Font::new(SYMBOLS, size as f32 * 0.45))
              .color(TEXT2),
          ),
        ),
    )
    .child(
      Image::from_source(source)
        .width(size)
        .height(size)
        .fit(Fit::Cover)
        .status(status)
        // Hidden by opacity, not visibility, so it still loads.
        .style(move || Style::new().opacity(if has() { 1.0 } else { 0.0 })),
    )
}

/// The toast's content: picture, app, summary and one line of body.
pub fn toast_row(cx: &Cx, note: Memo<Option<Notification>>) -> Row {
  let clock = cx.clock(Precision::Minute);
  let field = move |f: fn(&Notification) -> String| {
    move || note.with(|n| n.as_ref().map(f).unwrap_or_default())
  };
  Row::new()
    .gap(12)
    .padding(0, 18)
    .align(Align::Center)
    .child(picture(cx, note, 42))
    .child(
      Column::new()
        .gap(2)
        .style(Style::new().grow(1.0).shrink(1.0).min_width(0.0))
        .child(
          Row::new()
            .child(Text::new(field(|n| n.app_name.clone())).style(CAPTION))
            .child(Spacer::new())
            .child(
              Text::new(move || {
                clock.get();
                note.with(|n| n.as_ref().map(|n| age(n.received)).unwrap_or_default())
              })
              .style(CAPTION.color(TEXT3)),
            ),
        )
        .child(
          Text::new(field(|n| n.summary.clone()))
            .ellipsis(true)
            .style(Style::new().font(text(14.0, 600))),
        )
        .child(
          Text::new(field(|n| n.body.clone()))
            .ellipsis(true)
            .style(SECONDARY.font(text(13.0, 400))),
        ),
    )
}

pub fn view(cx: &Cx, s: State) -> Column {
  let n = cx.notifications();
  let list = n.list();
  let clock = cx.clock(Precision::Minute);
  let empty = move || list.with(Vec::is_empty);
  const W: f32 = 600.0;

  let cards = Column::new().gap(8).children_keyed(
    move || list.with(|all| all.iter().rev().cloned().collect::<Vec<_>>()),
    |note: &Notification| note.id,
    move |cx, note| {
      let hovered = cx.signal(false);
      let shown = cx.memo(move || Some(note.get()));
      Button::new(
        Row::new()
          .gap(12)
          .align(Align::Start)
          .style(Style::new().width(W - 28.0))
          .child(picture(cx, shown, 34))
          .child(
            Column::new()
              .gap(2)
              .style(Style::new().grow(1.0).shrink(1.0).min_width(0.0))
              .child(
                Row::new()
                  .gap(6)
                  .align(Align::Center)
                  .child(Text::new(move || note.with(|n| n.app_name.clone())).style(CAPTION))
                  .child(Spacer::new())
                  .child(
                    Text::new(move || {
                      clock.get();
                      age(note.with(|n| n.received))
                    })
                    .style(CAPTION.color(TEXT3))
                    .visible(move || !hovered.get()),
                  )
                  .child(
                    Button::new(
                      Text::glyph("x-bold").style(Style::new().font(Font::new(SYMBOLS_LINE, 10.0))),
                    )
                    .accessible_name("Dismiss")
                    .style(
                      Style::new()
                        .width(18.0)
                        .height(18.0)
                        .radius(9.0)
                        .background(FILL2)
                        .color(TEXT2),
                    )
                    .hover_style(Style::new().background(FILL3).color(TEXT))
                    .visible(move || hovered.get())
                    .on_click(move |cx| cx.notifications().dismiss(note.get().id)),
                  ),
              )
              .child(
                Text::new(move || note.with(|n| n.summary.clone()))
                  .ellipsis(true)
                  .style(Style::new().font(text(13.0, 600))),
              )
              .child(
                Text::new(move || note.with(|n| n.body.clone()))
                  .max_lines(2)
                  .ellipsis(true)
                  .style(SECONDARY.font(text(12.0, 400))),
              ),
          ),
      )
      .hovered(hovered)
      .style(TILE.padding(12, 14))
      .hover_style(TILE_HOVER)
      .on_click(move |cx| {
        let note = note.get();
        if note.actions.iter().any(|(k, _)| k == "default") {
          cx.notifications().invoke(note.id, "default");
        } else {
          cx.notifications().dismiss(note.id);
        }
      })
      .on_middle_click(move |cx| cx.notifications().dismiss(note.get().id))
    },
  );

  Column::new()
    .gap(10)
    .child(
      Row::new()
        .align(Align::Center)
        .style(Style::new().height(24.0))
        .child(Text::new("Notifications").style(TITLE))
        .child(Spacer::new())
        .child(
          Button::new(Text::new("Clear all").style(SECONDARY.font(text(12.0, 600))))
            .style(
              Style::new()
                .padding(4, 10)
                .radius(10.0)
                .transition(Transition::new(120)),
            )
            .hover_style(Style::new().background(FILL))
            .visible(move || !empty())
            .on_click(|cx| cx.notifications().clear()),
        ),
    )
    .child(
      ScrollView::new(cards)
        .style(Style::new().max_height(256.0))
        .scroll_bar(Style::new().background(FILL2).radius(2.0).width(4.0))
        .visible(move || !empty()),
    )
    .child(
      Column::new()
        .gap(10)
        .align(Align::Center)
        .justify(Justify::Center)
        .style(Style::new().height(160.0))
        .visible(empty)
        .child(
          Text::glyph(move || {
            if s.dnd.get() {
              "moon-fill"
            } else {
              "bell-slash-fill"
            }
            .to_string()
          })
          .style(Style::new().font(Font::new(SYMBOLS, 30.0)).color(TEXT3)),
        )
        .child(
          Text::new(move || {
            if s.dnd.get() {
              "Do Not Disturb is on"
            } else {
              "No notifications"
            }
            .to_string()
          })
          .style(SECONDARY.font(text(14.0, 500))),
        ),
    )
}

#[cfg(test)]
mod tests {
  use super::*;

  #[test]
  fn ages_read_short() {
    let now = SystemTime::now();
    assert_eq!(age(now), "now");
    assert_eq!(age(now - Duration::from_secs(125)), "2m");
    assert_eq!(age(now - Duration::from_secs(7300)), "2h");
    assert_eq!(age(now - Duration::from_secs(200_000)), "2d");
    assert_eq!(age(now + Duration::from_secs(5)), "now");
  }
}
