//! Month calendar, weeks start on Sunday (Israel), Saturday in red.

use crabshell::jiff::civil::Date;
use crabshell::prelude::*;

use super::card::{IconButton, PAD_X, dash_card, icon_button};
use crate::components::{Shell, boxed, label, text_style};
use crate::theme::{self, Theme};

const MONTHS: [&str; 12] = [
  "January",
  "February",
  "March",
  "April",
  "May",
  "June",
  "July",
  "August",
  "September",
  "October",
  "November",
  "December",
];
const WEEKDAYS: [&str; 7] = ["Su", "Mo", "Tu", "We", "Th", "Fr", "Sa"];

#[derive(Clone, Copy, PartialEq, Debug)]
struct Cell {
  n: i8,
  other: bool,
  sat: bool,
  today: bool,
}

/// 35 or 42 cells for `month` (1 to 12) of `year`.
fn cells(year: i16, month: i8, today: Date) -> Vec<Cell> {
  let first_day = Date::new(year, month, 1).expect("the first of a month exists");
  let first = first_day.weekday().to_sunday_zero_offset();
  let days = first_day.days_in_month();
  let prev_days = first_day.yesterday().map_or(31, |d| d.days_in_month());
  let this_month = today.year() == year && today.month() == month;
  let count = if first + days <= 35 { 35 } else { 42 };
  (0..count)
    .map(|i| {
      let n = i - first + 1;
      if n < 1 {
        Cell {
          n: prev_days + n,
          other: true,
          sat: false,
          today: false,
        }
      } else if n > days {
        Cell {
          n: n - days,
          other: true,
          sat: false,
          today: false,
        }
      } else {
        Cell {
          n,
          other: false,
          sat: i % 7 == 6,
          today: this_month && n == today.day(),
        }
      }
    })
    .collect()
}

pub fn card(cx: &Cx, shell: Shell, order: u32, width: f32) -> Column {
  let t = Theme::get(cx);
  let p = move || t.pal.get();
  let clock = cx.clock(Precision::Day);
  let today = cx.memo(move || clock.get().date());
  let shown = cx.signal((today.get_untracked().year(), today.get_untracked().month()));
  // back to the current month each time the dashboard opens
  let opened = shell.opened;
  cx.effect(move || {
    opened.get();
    let today = today.get_untracked();
    shown.set((today.year(), today.month()));
  });
  let steps = cx.signal((0_u32, 0_i8));
  let step = move |d: i8| {
    shown.update(|(y, m)| {
      let next = *m + d;
      (*y, *m) = match next {
        0 => (*y - 1, 12),
        13 => (*y + 1, 1),
        _ => (*y, next),
      };
    });
    steps.update(|(n, dir)| {
      *n += 1;
      *dir = d;
    });
  };
  let slide = cx.sequence(
    0.0,
    move || steps.get().0,
    move || {
      let d = steps.get_untracked().1 as f32;
      vec![Step::to(14.0 * d, Transition::new(0)), Step::to(0.0, t.snap())]
    },
  );
  let fade = cx.sequence(
    1.0,
    move || steps.get().0,
    move || vec![Step::to(0.0, Transition::new(0)), Step::to(1.0, t.snap())],
  );

  let header = Row::new()
    .align(Align::Center)
    .style(Style::new().height(30.0))
    .child(label(
      move || {
        let (y, m) = shown.get();
        format!("{} {y}", MONTHS[m as usize - 1])
      },
      move || text_style(t, 16.0, p().fg_bright).font(theme::font(16.0).weight(theme::DEMI_BOLD)),
    ))
    .child(Spacer::new())
    .child(
      Row::new()
        .gap(4)
        .child(icon_button(cx, IconButton::default(), || 0xF0141, || true).on_click(move |_| step(-1)))
        .child(icon_button(cx, IconButton::default(), || 0xF0142, || true).on_click(move |_| step(1))),
    );

  let inner = width - 2.0 * PAD_X as f32;
  let cell_w = (inner - 3.0 * 6.0) / 7.0;
  let mut grid = Grid::new().columns(7).column_gap(3).row_gap(3).style(move || {
    Style::new()
      .translate(slide.value().get(), 0.0)
      .opacity(fade.value().get())
  });
  for day in WEEKDAYS {
    grid = grid.child(boxed(
      25.0,
      label(day, move || {
        text_style(t, 12.0, p().comment)
          .width(cell_w)
          .text_align(TextAlign::Center)
      }),
    ));
  }
  let grid = grid.children_keyed(
    move || {
      let (y, m) = shown.get();
      cells(y, m, today.get()).into_iter().enumerate().collect::<Vec<_>>()
    },
    |(i, _)| *i,
    move |_, cell| {
      let cell = move || cell.get().1;
      Row::new()
        .align(Align::Center)
        .justify(Justify::Center)
        .style(move || {
          let bg = if cell().today {
            p().blue
          } else {
            p().blue.with_alpha(0.0)
          };
          Style::new()
            .width(cell_w)
            .height(28.0)
            .radius(8.0)
            .background(bg)
            .transition(t.canim())
        })
        .child(Text::new(move || cell().n.to_string()).style(move || {
          let c = cell();
          let weight = if c.today { theme::DEMI_BOLD } else { 400 };
          let color = if c.today {
            p().on_accent
          } else if c.other {
            p().comment
          } else if c.sat {
            p().red
          } else {
            p().fg
          };
          let font = theme::font(14.0)
            .weight(weight)
            .features(&[FontFeature::TABULAR_NUMBERS]);
          Style::new()
            .font(font)
            .color(color)
            .opacity(if c.other { 0.55 } else { 1.0 })
        }))
    },
  );
  dash_card(cx, shell, order, width, Column::new().gap(8).child(header).child(grid))
}

#[cfg(test)]
mod tests {
  use super::*;

  #[test]
  fn november_2026_starts_on_a_sunday() {
    let today = Date::new(2026, 11, 20).unwrap();
    let all = cells(2026, 11, today);
    assert_eq!(all.len(), 35);
    assert_eq!(
      all[0],
      Cell {
        n: 1,
        other: false,
        sat: false,
        today: false
      }
    );
    assert!(all[19].today && all[19].n == 20);
    assert!(all[6].sat);
    assert_eq!(
      all[30],
      Cell {
        n: 1,
        other: true,
        sat: false,
        today: false
      }
    );
  }

  #[test]
  fn a_month_spilling_into_a_sixth_week_gets_42_cells() {
    // August 2026 starts on a Saturday
    let all = cells(2026, 8, Date::new(2026, 1, 1).unwrap());
    assert_eq!(all.len(), 42);
    assert_eq!(all[0].n, 26);
    assert!(all[0].other);
  }
}
