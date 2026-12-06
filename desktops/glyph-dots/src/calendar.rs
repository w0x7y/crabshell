//! A small month calendar under the bar's clock: the month in dots, the
//! week's letters, the days on a seven-column grid with today lit, and how
//! far through the year we are.

use crate::theme::*;
use crate::{Panel, State, dots};
use crabshell::jiff::civil::Date;
use crabshell::prelude::*;

pub const W: f32 = 300.0;
const PAD: f32 = 16.0;
const CELL: f32 = (W - 2.0 * PAD) / 7.0;
const ROW_H: f32 = 32.0;
/// Centered across the screen by the panels window.
pub const FRAME: Style = Style::new()
  .top(crate::bar::HEIGHT + 8.0)
  .width(W)
  .padding(PAD as u32, PAD as u32)
  .radius(28.0)
  .background(CARD)
  .border(1.0, RAISED);

/// The first of the month `offset` months away from `today`'s.
pub fn month(today: Date, offset: i32) -> Date {
  let m = today.year() as i32 * 12 + today.month() as i32 - 1 + offset;
  Date::new(m.div_euclid(12) as i16, (m.rem_euclid(12) + 1) as i8, 1).unwrap_or(today)
}

/// The month's days on a grid of weeks from Monday, `None` for the blanks.
pub fn cells(first: Date) -> Vec<Option<i8>> {
  let lead = first.weekday().to_monday_zero_offset() as usize;
  let mut v = vec![None; lead];
  v.extend((1..=first.days_in_month()).map(Some));
  v.resize(v.len().div_ceil(7) * 7, None);
  v
}

fn step(offset: Signal<i32>, by: i32) -> Button {
  let (glyph, name) = if by < 0 {
    ("go-previous-symbolic", "Previous month")
  } else {
    ("go-next-symbolic", "Next month")
  };
  Button::new(icon(glyph, 14, MUTED))
    .accessible_name(name)
    .style(
      Style::new()
        .width(30.0)
        .height(30.0)
        .radius(15.0)
        .background(RAISED)
        .transition(FADE),
    )
    .hover_style(Style::new().background(LINE))
    .on_click(move |_| offset.update(|o| *o += by))
}

pub fn panel(cx: &Cx, s: State) -> Column {
  let day = cx.clock(Precision::Day);
  let offset = cx.signal(0_i32);
  // Each open starts on this month.
  cx.effect(move || {
    if !s.is(Panel::Calendar) {
      offset.set(0);
    }
  });
  let today = cx.memo(move || day.get().date());
  let first = cx.memo(move || month(today.get(), offset.get()));
  let grid = cx.memo(move || cells(first.get()));

  let head = Row::new()
    .align(Align::Center)
    .gap(6)
    .child(
      Column::new()
        .gap(2)
        .child(Text::new(move || first.get().year().to_string()).style(LABEL.font(caps(10.0, 2.0))))
        .child(
          Text::new(move || first.get().strftime("%B").to_string().to_uppercase())
            .style(Style::new().font(doto(24.0)).color(INK)),
        ),
    )
    .child(Spacer::new())
    .child(step(offset, -1))
    .child(step(offset, 1));

  let letters =
    ["M", "T", "W", "T", "F", "S", "S"]
      .iter()
      .enumerate()
      .fold(Row::new(), |row, (i, l)| {
        row.child(
          Text::new(*l).style(
            Style::new()
              .font(caps(9.5, 0.0))
              .color(if i < 5 { MUTED } else { FAINT })
              .text_align(TextAlign::Center)
              .width(CELL),
          ),
        )
      });

  // Six fixed weeks of fixed cells; each reads its day from the grid.
  let weeks = (0..6).fold(Column::new(), |col, w| {
    let row = (0..7).fold(Row::new(), |row, d| {
      let i = w * 7 + d;
      let date = move || grid.with(|g| g.get(i).copied().flatten());
      let is_today = move || {
        let t = today.get();
        offset.get() == 0 && date() == Some(t.day())
      };
      row.child(
        Stack::new()
          .style(Style::new().width(CELL).height(ROW_H))
          .child(
            Row::new()
              .style(
                Style::new()
                  .left((CELL - 30.0) / 2.0)
                  .top(1.0)
                  .width(30.0)
                  .height(30.0)
                  .radius(15.0)
                  .background(INK),
              )
              .visible(is_today),
          )
          .child(
            Text::new(move || date().map_or(String::new(), |n| n.to_string())).style(move || {
              Style::new()
                .font(doto(17.0))
                .color(if is_today() {
                  BLACK
                } else if d < 5 {
                  INK
                } else {
                  MUTED
                })
                .text_align(TextAlign::Center)
                .width(CELL)
                .top(5.0)
            }),
          ),
      )
    });
    col.child(row.visible(move || grid.with(|g| g.len() > w * 7)))
  });

  let year_part = move || {
    let t = today.get();
    let days = if t.in_leap_year() { 366.0 } else { 365.0 };
    (t.day_of_year() as f32 - 1.0) / (days - 1.0)
  };
  let foot = Row::new()
    .align(Align::Center)
    .child(
      Text::new(move || {
        let t = today.get();
        format!(
          "WEEK {} · DAY {}",
          t.iso_week_date().week(),
          t.day_of_year()
        )
      })
      .style(LABEL.font(caps(9.5, 1.8))),
    )
    .child(Spacer::new())
    .child(
      Button::new(Text::new("TODAY").style(Style::new().font(caps(9.5, 1.8)).color(INK)))
        .visible(move || offset.get() != 0)
        .on_click(move |_| offset.set(0)),
    );

  Column::new()
    .gap(10)
    .child(head)
    .child(letters.style(Style::new().padding_top(4)))
    .child(weeks)
    .child(
      dots::line(year_part, 8.0, INK, LINE).style(Style::new().width(W - 2.0 * PAD).height(10.0)),
    )
    .child(foot)
}

#[cfg(test)]
mod tests {
  use super::*;

  #[test]
  fn months_and_grid() {
    let d = Date::new(2026, 12, 4).unwrap();
    assert_eq!(month(d, 0), Date::new(2026, 12, 1).unwrap());
    assert_eq!(month(d, 1), Date::new(2027, 1, 1).unwrap());
    assert_eq!(month(d, -12), Date::new(2025, 12, 1).unwrap());
    // December 2026 starts on a Tuesday: one blank, 31 days, five weeks.
    let g = cells(month(d, 0));
    assert_eq!(g.len(), 35);
    assert_eq!(g[0], None);
    assert_eq!(g[1], Some(1));
    assert_eq!(g[31], Some(31));
    // February 2027 starts on a Monday and fills exactly four weeks.
    assert_eq!(cells(Date::new(2027, 2, 1).unwrap()).len(), 28);
  }
}
