//! The notification server: balloons at the top right, under the tray, and a message
//! center that drops from the tray's envelope with every notification kept.

use std::time::Duration;

use crabshell::jiff::{Timestamp, tz::TimeZone};
use crabshell::prelude::*;

use crate::theme::{self, BOLD, Bevel, UI};
use crate::{AT_ONCE, Ui, frame};

const MAX_POPUPS: usize = 3;
const BALLOON_W: f32 = 320.0;
const CENTER_W: f32 = 360.0;

/// Starts serving notifications, and shows their balloons and the center.
pub fn setup(cx: &Cx, ui: Ui) {
  let server = cx.notifications();
  server.set_default_timeout(Duration::from_secs(6));
  server.set_body_markup(false);
  let quiet = server.clone();
  server.on_notification(move |n| {
    let silenced = ui.dnd.get_untracked() && n.urgency != Urgency::Critical;
    // The open center lists it already.
    if silenced || ui.notifs.get_untracked() {
      quiet.hide_popup(n.id);
    }
  });
  let popups = server.popups();
  let trim = server.clone();
  cx.effect(move || {
    // Newest first: the oldest past three leave.
    for id in popups.with(|all| {
      all
        .iter()
        .skip(MAX_POPUPS)
        .map(|n| n.id)
        .collect::<Vec<_>>()
    }) {
      trim.hide_popup(id);
    }
  });
  // Opening the center takes the balloons down: it lists them.
  let hide = server.clone();
  cx.effect(move || {
    if ui.notifs.get() {
      for id in popups.with_untracked(|all| all.iter().map(|n| n.id).collect::<Vec<_>>()) {
        hide.hide_popup(id);
      }
    }
  });
  let focused = cx.focused_output();
  cx.per_output(move |cx, output| {
    let here = output.clone();
    let name = output.name();
    let shown = move || {
      popups.with(|p| !p.is_empty()) && focused.with(|f| f.as_deref().is_none_or(|f| f == name))
    };
    cx.lazy_window(shown, move |cx| balloons(cx, &here, ui, popups));
    Vec::new()
  });
  cx.popover(ui.notifs, AT_ONCE, move |cx, output| center(cx, output, ui));
}

/// Runs the notification's default action, or brings its app forward, and lets it go.
fn open(cx: &Cx, n: &Notification) {
  if n.actions.iter().any(|(key, _)| key == "default") {
    cx.notifications().invoke(n.id, "default");
  } else if let Some(id) = cx.notification_toplevel(n) {
    cx.toplevels().activate(id);
  }
  cx.notifications().dismiss(n.id);
}

/// The time it came, as the clock shows it.
fn received(n: &Notification) -> String {
  Timestamp::try_from(n.received)
    .map(|t| t.to_zoned(TimeZone::system()).strftime("%H:%M").to_string())
    .unwrap_or_default()
}

/// The app's own picture or icon, when it sent one.
fn picture(n: &Notification) -> Option<Icon> {
  let source = n.image.clone().or_else(|| IconSource::parse(&n.app_icon))?;
  Some(Icon::new(source).size(32))
}

/// The summary in bold over the body, cut to a few lines.
fn words(n: Memo<Notification>, width: f32, lines: u32) -> Column {
  Column::new()
    .gap(2)
    .style(Style::new().width(width))
    .child(
      Text::new(move || n.get().summary)
        .ellipsis(true)
        .style(Style::new().font(BOLD)),
    )
    .child(
      Text::new(move || n.get().body)
        .max_lines(lines)
        .elide(Elide::End)
        .visible(move || n.with(|n| !n.body.is_empty())),
    )
}

/// The popups, newest first, each a small raised window.
fn balloons(
  cx: &Cx,
  output: &Output,
  ui: Ui,
  popups: ReadSignal<Vec<Notification>>,
) -> PanelWindow {
  let _ = cx;
  PanelWindow::new(output)
    .anchors(Edge::Top | Edge::Right)
    .layer(Layer::Overlay)
    .exclusive_zone(0)
    .margins(Margins::new(4, 4, 0, 0))
    // One size for up to three, so Hyprland never animates a resize; only what is
    // drawn takes clicks.
    .width(BALLOON_W as u32)
    .height(560)
    .mask_content(true)
    .namespace("retroism-95-balloons")
    .style(move || Style::new().font(UI).color(ui.pal().text))
    .child(Column::new().gap(4).align(Align::Start).children_keyed(
      move || popups.get(),
      |n| n.id,
      move |cx, n| balloon(cx, ui, n),
    ))
}

fn balloon(cx: &Cx, ui: Ui, n: Memo<Notification>) -> Button {
  let pal = move || ui.pal();
  let id = n.get_untracked().id;
  let hovered = cx.signal(false);
  let server = cx.notifications();
  cx.effect(move || server.hold_popup(id, hovered.get()));
  let title = Row::new()
    .gap(4)
    .align(Align::Center)
    .style(move || {
      let p = pal();
      Style::new()
        .height(18.0)
        .padding(0, 3)
        .gradient(Gradient::linear(90.0, p.title_a, p.title_b))
        .color(p.title_text)
    })
    .child(
      Text::new(move || {
        n.with(|n| {
          if n.app_name.is_empty() {
            "Message".to_string()
          } else {
            n.app_name.clone()
          }
        })
      })
      .ellipsis(true)
      .style(Style::new().font(BOLD).grow(1.0).shrink(1.0).min_width(0.0)),
    )
    .child(
      frame::caption_button(cx, ui, "btn-close", "Dismiss")
        .on_click(move |cx| cx.notifications().dismiss(id)),
    );
  let first = n.get_untracked();
  let pic = picture(&first);
  let text_w = BALLOON_W - 24.0 - if pic.is_some() { 40.0 } else { 0.0 };
  let mut body = Row::new().gap(8).align(Align::Start);
  if let Some(pic) = pic {
    body = body.child(pic);
  }
  let body = body.child(words(n, text_w, 3));
  let actions = Row::new()
    .gap(6)
    .justify(Justify::End)
    .visible(move || n.with(|n| n.actions.iter().any(|(k, _)| k != "default")))
    .children_keyed(
      move || {
        n.with(|n| {
          n.actions
            .iter()
            .filter(|(k, _)| k != "default")
            .cloned()
            .collect::<Vec<_>>()
        })
      },
      |(key, _)| key.clone(),
      move |cx, action| {
        let (key, label) = action.get_untracked();
        theme::button(cx, pal, label, false).on_click(move |cx| cx.notifications().invoke(id, &key))
      },
    );
  Button::new(theme::bevel(
    pal,
    || Bevel::Window,
    move || pal().face,
    (2, 2),
    Column::new()
      .style(Style::new().width(BALLOON_W - 8.0))
      .child(title)
      .child(
        Column::new()
          .gap(8)
          .padding(8, 6)
          .child(body)
          .child(actions),
      ),
  ))
  .cursor(CursorShape::Default)
  .hovered(hovered)
  .accessible_name(move || n.get().summary)
  .on_click(move |cx| open(cx, &n.get_untracked()))
}

/// The message center: every notification kept, newest first.
fn center(cx: &Cx, output: &Output, ui: Ui) -> PanelWindow {
  let pal = move || ui.pal();
  let list = cx.notifications().list();
  let any = move || list.with(|l| !l.is_empty());
  let rows = Column::new().children_keyed(
    move || list.with(|l| l.iter().rev().cloned().collect::<Vec<_>>()),
    |n: &Notification| n.id,
    move |cx, n| row(cx, ui, n),
  );
  let well = theme::bevel(
    pal,
    || Bevel::Sunken,
    move || pal().field,
    (0, 0),
    Stack::new()
      .style(Style::new().width(CENTER_W).height(320.0))
      .child(theme::scroll(pal, rows).style(Style::new().width(CENTER_W).height(320.0)))
      .child(
        Text::new("No new messages.")
          .style(move || Style::new().color(pal().muted).padding(8, 8))
          .visible(move || !any()),
      ),
  );
  let footer = Row::new()
    .align(Align::Center)
    .child(
      theme::check(move || ui.dnd.get(), "Do not disturb")
        .accessible_name("Do not disturb")
        .on_click(move |_| ui.dnd.update(|on| *on = !*on)),
    )
    .child(Spacer::new())
    .child(
      theme::button(cx, pal, "Clear All", false)
        .enabled(any)
        .on_click(|cx| cx.notifications().clear()),
    );
  let close =
    frame::caption_button(cx, ui, "btn-close", "Close").on_click(move |_| ui.notifs.set(false));
  PanelWindow::new(output)
    .anchors(Edge::Top | Edge::Right)
    .layer(Layer::Overlay)
    .exclusive_zone(0)
    .margins(Margins::new(0, 2, 0, 0))
    .fit_content(true)
    .namespace("retroism-95-messages")
    .style(move || Style::new().font(UI).color(pal().text))
    .child(frame::panel(
      ui,
      frame::title_bar("mail", "Messages", ui, Row::new().child(close)),
      Column::new().gap(8).padding(8, 8).child(well).child(footer),
    ))
}

/// One kept notification: when it came, its app, its words, and a button that drops it.
fn row(cx: &Cx, ui: Ui, n: Memo<Notification>) -> Row {
  let pal = move || ui.pal();
  let id = n.get_untracked().id;
  let hovered = cx.signal(false);
  let head = Row::new()
    .gap(6)
    .child(Text::new(move || n.with(received)).style(move || Style::new().color(pal().muted)))
    .child(
      Text::new(move || n.get().app_name)
        .ellipsis(true)
        .style(move || Style::new().color(pal().muted).shrink(1.0).min_width(0.0)),
    );
  let entry = Button::new(
    Column::new()
      .gap(2)
      .padding(6, 6)
      .style(move || {
        let s = Style::new().grow(1.0).shrink(1.0).min_width(0.0);
        if hovered.get() {
          let p = pal();
          s.background(p.select).color(p.select_text)
        } else {
          s
        }
      })
      .child(head)
      .child(words(n, CENTER_W - 52.0, 2)),
  )
  .cursor(CursorShape::Default)
  .hovered(hovered)
  .style(Style::new().grow(1.0).shrink(1.0).min_width(0.0))
  .on_click(move |cx| open(cx, &n.get_untracked()));
  Row::new()
    .align(Align::Start)
    .padding(0, 2)
    .style(Style::new().width(CENTER_W - 12.0))
    .child(entry)
    .child(
      Column::new().padding(6, 2).child(
        frame::caption_button(cx, ui, "btn-close", "Dismiss")
          .on_click(move |cx| cx.notifications().dismiss(id)),
      ),
    )
}
