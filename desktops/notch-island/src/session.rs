//! The session menu. Lock runs at once; the others ask for a second click.

use crate::State;
use crate::theme::*;
use crabshell::prelude::*;

/// The session actions.
#[derive(Clone, Copy)]
struct Action {
  glyph: &'static str,
  label: &'static str,
  /// Asks for a second click first.
  confirm: bool,
  run: fn(&Cx, State),
}

const ACTIONS: [Action; 5] = [
  Action {
    glyph: "lock-simple-fill",
    label: "Lock",
    confirm: false,
    run: |_, s| s.locked.set(true),
  },
  Action {
    glyph: "sign-out-fill",
    label: "Log Out",
    confirm: true,
    run: |cx, _| cx.hyprland().exit(),
  },
  Action {
    glyph: "moon-fill",
    label: "Sleep",
    confirm: true,
    run: |cx, _| cx.logind().suspend(),
  },
  Action {
    glyph: "arrow-clockwise-fill",
    label: "Restart",
    confirm: true,
    run: |cx, _| cx.logind().reboot(),
  },
  Action {
    glyph: "power-fill",
    label: "Shut Down",
    confirm: true,
    run: |cx, _| cx.logind().power_off(),
  },
];

pub fn power(s: State) -> Column {
  let row = ACTIONS.iter().enumerate().fold(
    Row::new().gap(26).justify(Justify::Center),
    |row, (i, a)| {
      let a = *a;
      let armed = move || s.armed.get() == Some(i);
      row.child(
        Column::new()
          .gap(9)
          .align(Align::Center)
          .style(Style::new().width(72.0))
          .child(
            Button::new(Text::glyph(a.glyph).style(Style::new().font(Font::new(SYMBOLS, 22.0))))
              .accessible_name(a.label)
              .style(move || {
                Style::new()
                  .width(60.0)
                  .height(60.0)
                  .radius(30.0)
                  .background(if armed() { RED } else { FILL })
                  .color(TEXT)
                  .transition(Transition::new(160))
              })
              .hover_style(Style::new().background(FILL2))
              .pressed_style(Style::new().scale(0.94))
              .on_click(move |cx| {
                if !a.confirm || s.armed.get_untracked() == Some(i) {
                  s.close();
                  (a.run)(cx, s);
                } else {
                  s.armed.set(Some(i));
                }
              }),
          )
          .child(
            Text::new(move || if armed() { "Confirm" } else { a.label }.to_string()).style(
              move || {
                if armed() {
                  BODY.font(text(12.0, 600))
                } else {
                  SECONDARY
                }
              },
            ),
          ),
      )
    },
  );
  Column::new().gap(14).child(row).child(
    Text::new("Click again to confirm · Esc to cancel")
      .style(CAPTION.color(TEXT3).text_align(TextAlign::Center))
      .visible(move || s.armed.get().is_some()),
  )
}
