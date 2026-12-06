//! Notifications: popups at the top right, at most three, newest first and
//! held while the pointer is on them, and the notification center at the
//! right, the whole history with do not disturb and CLEAR ALL.

use crate::quick::{age, note_card};
use crate::theme::*;
use crate::{Panel, State, bar};
use crabshell::prelude::*;
use std::time::Duration;

const MAX_POPUPS: usize = 3;
const TOAST_W: f32 = 360.0;
const SLIDE_MS: u64 = 260;
/// The center sits where quick settings does, as wide.
pub const W: f32 = crate::quick::W;
pub const FRAME: Style = crate::quick::FRAME;
const INNER: f32 = W - 36.0;
const CARD_H: f32 = 54.0;

/// Serves notifications: do not disturb and the open center keep new ones
/// out of the popups, and only the newest three stay up.
pub fn serve(cx: &Cx, s: State) {
  let server = cx.notifications();
  let quiet = server.clone();
  server.on_notification(move |n| {
    let silenced = s.dnd.get_untracked() && n.urgency != Urgency::Critical;
    if silenced {
      quiet.hide_popup(n.id);
    }
  });
  let popups = server.popups();
  let trim = server.clone();
  cx.effect(move || {
    // The open center lists them all already.
    let keep = if s.is(Panel::Notifs) { 0 } else { MAX_POPUPS };
    for id in popups.with(|all| all.iter().skip(keep).map(|n| n.id).collect::<Vec<_>>()) {
      trim.hide_popup(id);
    }
  });
}

/// Runs a notification's default action, or dismisses one without it.
fn open(cx: &Cx, n: &Notification) {
  if n.actions.iter().any(|(k, _)| k == "default") {
    cx.notifications().invoke(n.id, "default");
  } else {
    cx.notifications().dismiss(n.id);
  }
}

// ------------------------------------------------------------------ popups

pub fn toasts(cx: &Cx, o: &Output, s: State) -> PanelWindow {
  let popups = cx.notifications().popups();
  // Out of the way of quick settings at the right.
  let right = cx.animate(
    move || {
      if s.is(Panel::Quick) { W + 20.0 } else { 10.0 }
    },
    OPEN,
  );
  PanelWindow::new(o)
    .visible(move || !popups.with(Vec::is_empty))
    .exit(Duration::from_millis(SLIDE_MS))
    .anchors(Edge::Top | Edge::Right)
    .layer(Layer::Overlay)
    .exclusive_zone(-1)
    .namespace("glyph-dots-toasts")
    .margins(move || Margins::new(bar::HEIGHT as i32 + 8, right.get().round() as i32, 0, 0))
    .width(TOAST_W as u32)
    .fit_content(true)
    .mask_content(true)
    .style(ROOT)
    .child(
      Column::new()
        .gap(8)
        .children_keyed(move || popups.get(), |n: &Notification| n.id, toast)
        .exit(Duration::from_millis(SLIDE_MS))
        .displaced(Transition::new(220)),
    )
}

fn toast(cx: &Cx, n: Memo<Notification>) -> Button {
  let id = n.with_untracked(|n| n.id);
  let hovered = cx.signal(false);
  let server = cx.notifications();
  cx.effect(move || server.hold_popup(id, hovered.get()));
  let leaving = cx.leaving();
  let x = cx.animate_from(
    40.0,
    move || if leaving.get() { 40.0 } else { 0.0 },
    Transition::new(SLIDE_MS as u32).easing(Easing::OutCubic),
  );
  let icons = cx.clone();
  let glyph = move || {
    n.with(|n| icons.app_icon(&n.app_icon, 16))
      .unwrap_or_else(|| named("preferences-system-notifications-symbolic"))
  };
  let critical = move || n.with(|n| n.urgency == Urgency::Critical);
  let head = Row::new()
    .align(Align::Center)
    .gap(12)
    .child(
      Stack::new()
        .style(move || {
          Style::new()
            .width(32.0)
            .height(32.0)
            .radius(16.0)
            .shrink(0.0)
            .background(if critical() { RED } else { RAISED })
        })
        .child(
          Icon::new(glyph)
            .size(16)
            .tint(INK)
            .style(Style::new().left(8.0).top(8.0)),
        ),
    )
    .child(
      Column::new()
        .gap(2)
        .style(Style::new().grow(1.0).basis(0.0).min_width(0.0))
        .child(
          Text::new(move || {
            n.with(|n| format!("{} · {}", n.app_name.to_uppercase(), age(n.received)))
          })
          .elide(Elide::End)
          .style(Style::new().font(caps(9.5, 1.6)).color(MUTED)),
        )
        .child(
          Text::new(move || n.with(|n| n.summary.clone()))
            .elide(Elide::End)
            .style(Style::new().font(medium(14.5)).color(INK)),
        ),
    )
    .child(
      Button::new(icon("window-close-symbolic", 12, MUTED))
        .accessible_name("Dismiss")
        .style(
          Style::new()
            .width(26.0)
            .height(26.0)
            .radius(13.0)
            .shrink(0.0),
        )
        .hover_style(Style::new().background(LINE))
        .on_click(move |cx| cx.notifications().dismiss(id)),
    );
  let body = Text::new(move || n.with(|n| n.body.clone()))
    .max_lines(3)
    .elide(Elide::End)
    .visible(move || n.with(|n| !n.body.is_empty()))
    .style(Style::new().font(sans(13.5)).color(MUTED));
  let actions = Row::new().gap(6).children_keyed(
    move || {
      n.with(|n| {
        n.actions
          .iter()
          .filter(|(k, _)| k != "default")
          .cloned()
          .collect::<Vec<_>>()
      })
    },
    |(k, _): &(String, String)| k.clone(),
    move |_, action| {
      Button::new(
        Text::new(move || action.with(|a| a.1.to_uppercase()))
          .style(Style::new().font(caps(10.0, 1.6)).color(INK)),
      )
      .style(
        Style::new()
          .padding(0, 14)
          .height(30.0)
          .radius(15.0)
          .background(RAISED),
      )
      .hover_style(Style::new().background(LINE))
      .on_click(move |cx| {
        cx.notifications()
          .invoke(id, &action.with_untracked(|a| a.0.clone()))
      })
    },
  );
  Button::new(
    Column::new()
      .gap(10)
      .style(Style::new().width(TOAST_W - 32.0))
      .child(head)
      .child(body)
      .child(actions),
  )
  .hovered(hovered)
  .style(move || {
    Style::new()
      .width(TOAST_W)
      .padding(14, 16)
      .radius(26.0)
      .background(CARD)
      .border(1.0, if hovered.get() { LINE } else { RAISED })
      .opacity(1.0 - x.get() / 40.0)
      .translate(x.get(), 0.0)
      .transition(FADE)
  })
  .on_click(move |cx| open(cx, &n.get_untracked()))
}

// ------------------------------------------------------------------ center

pub fn panel(cx: &Cx, s: State, screen: Memo<(f32, f32)>) -> Column {
  let list = cx.notifications().list();
  let count = cx.memo(move || list.with(Vec::len));
  let offset = cx.signal(0.0_f32);
  // Below the header, down to 18 px above the screen's bottom.
  let room = move || screen.get().1 - bar::HEIGHT - 8.0 - 18.0 - 2.0 * 18.0 - 54.0;
  let dnd = Button::new(
    Row::new()
      .gap(8)
      .align(Align::Center)
      .child(
        Icon::new(move || {
          named(if s.dnd.get() {
            "notifications-disabled-symbolic"
          } else {
            "preferences-system-notifications-symbolic"
          })
        })
        .size(14)
        .tint(move || Some(if s.dnd.get() { BLACK } else { INK })),
      )
      .child(Text::new("DND").style(move || {
        Style::new()
          .font(caps(10.5, 1.8))
          .color(if s.dnd.get() { BLACK } else { INK })
      })),
  )
  .accessible_name("Do not disturb")
  .style(move || {
    Style::new()
      .padding(0, 14)
      .height(34.0)
      .radius(17.0)
      .background(if s.dnd.get() { INK } else { RAISED })
      .transition(FADE)
  })
  .hover_style(Style::new().background(LINE))
  .on_click(move |_| s.dnd.update(|d| *d = !*d));
  let clear =
    Button::new(Text::new("CLEAR ALL").style(Style::new().font(caps(10.5, 1.8)).color(INK)))
      .visible(move || count.get() > 0)
      .style(
        Style::new()
          .padding(0, 14)
          .height(34.0)
          .radius(17.0)
          .background(RAISED),
      )
      .hover_style(Style::new().background(LINE))
      .on_click(|cx| cx.notifications().clear());
  let header = Row::new()
    .align(Align::Center)
    .gap(10)
    .style(Style::new().width(INNER).height(44.0))
    .child(
      Text::new(move || count.get().to_string()).style(Style::new().font(doto(30.0)).color(INK)),
    )
    .child(Text::new("NOTIFICATIONS").style(LABEL.font(caps(10.5, 2.0)).padding_top(4)))
    .child(Spacer::new())
    .child(dnd)
    .child(clear);
  let cards = Column::new()
    .gap(8)
    .children_keyed(
      move || list.with(|l| l.iter().rev().cloned().collect::<Vec<_>>()),
      |n: &Notification| n.id,
      note_card,
    )
    .exit(Duration::from_millis(200))
    .displaced(Transition::new(220));
  Column::new()
    .gap(10)
    .child(header)
    .child(
      Text::new("Nothing new.")
        .style(Style::new().font(sans(13.5)).color(FAINT).padding(10, 4))
        .visible(move || count.get() == 0),
    )
    .child(
      ScrollView::new(cards)
        .offset(offset)
        .overshoot(false)
        .visible(move || count.get() > 0)
        .style(move || {
          let tall = count.get() as f32 * (CARD_H + 8.0) - 8.0;
          Style::new().width(INNER).height(tall.min(room()).max(0.0))
        }),
    )
}
