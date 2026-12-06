//! The tray popup: a volume slider with mute, the time over a month calendar, and the
//! dashboard's weather, player and system meters.

use crabshell::jiff::civil::Date;
use crabshell::prelude::*;

use crate::theme::{self, BIG, Bevel, UI};
use crate::{Ui, icons};

/// The calendar's cells: blanks before the 1st (Sunday first), then the days.
pub fn month_cells(today: Date) -> Vec<Option<i8>> {
  let first = today.first_of_month();
  let blanks = first.weekday().to_sunday_zero_offset() as usize;
  let mut cells = vec![None; blanks];
  cells.extend((1..=today.days_in_month()).map(Some));
  cells
}

fn volume(cx: &Cx, ui: Ui) -> Column {
  let sink = cx.audio().default_sink();
  let value =
    cx.signal(sink.with_untracked(|s| s.as_ref().map_or(0.0, |s| s.volume_percent as f32)));
  // Follow the server, and send only real changes back.
  cx.effect(move || {
    if let Some(v) = sink.with(|s| s.as_ref().map(|s| s.volume_percent as f32)) {
      value.set(v.min(100.0));
    }
  });
  let parent = cx.clone();
  cx.effect(move || {
    let want = value.get().round() as u32;
    let current = sink.with_untracked(|s| s.as_ref().map(|s| (s.name.clone(), s.volume_percent)));
    if let Some((name, now)) = current
      && now.min(100) != want
    {
      parent.audio().set_sink_volume(&name, want);
    }
  });
  let muted = move || sink.with(|s| s.as_ref().is_some_and(|s| s.muted));
  let pal = move || ui.pal();
  Column::new()
    .gap(8)
    .align(Align::Center)
    .style(Style::new().width(64.0))
    .child(Text::new(move || {
      if sink.with(Option::is_none) {
        "--".to_string()
      } else {
        format!("{:.0}%", value.get())
      }
    }))
    .child(
      Slider::new(value)
        .range(0.0, 100.0)
        .step(1.0)
        .wheel_step(5.0)
        .vertical(true)
        .enabled(move || sink.with(Option::is_some))
        .accessible_name("Volume")
        .style(move || {
          Style::new()
            .width(4.0)
            .height(112.0)
            .background(pal().dark)
            .border(1.0, pal().shadow)
        })
        .fill_style(Style::new())
        .handle_style(move || {
          let p = pal();
          Style::new()
            .width(22.0)
            .height(11.0)
            .background(p.face)
            .border(1.0, p.dark)
            .shadow(Shadow::new(1.0, 1.0, 0.0, p.hilite).inset())
        }),
    )
    .child(
      Button::new(
        Row::new()
          .gap(5)
          .align(Align::Center)
          .child(icons::icon_dyn(
            move || if muted() { "check-on" } else { "check-off" },
            1,
          ))
          .child(Text::new("Mute")),
      )
      .cursor(CursorShape::Default)
      .on_click(|cx| cx.audio().toggle_mute()),
    )
}

fn clock(cx: &Cx, ui: Ui) -> Column {
  let now = cx.clock(Precision::Minute);
  let day = cx.memo(move || now.get().date());
  let pal = move || ui.pal();
  let mut head = Row::new();
  for d in ["S", "M", "T", "W", "T", "F", "S"] {
    head = head.child(Text::new(d).style(Style::new().width(32.0).text_align(TextAlign::Center)));
  }
  let grid = Grid::new().columns(7).children_keyed(
    move || {
      month_cells(day.get())
        .into_iter()
        .enumerate()
        .collect::<Vec<_>>()
    },
    |(i, d)| (*i, *d),
    move |_cx, cell| {
      let (_, d) = cell.get_untracked();
      let today = move || d.is_some_and(|d| d == day.get().day());
      Text::new(d.map(|d| d.to_string()).unwrap_or_default()).style(move || {
        let p = pal();
        let s = Style::new()
          .width(32.0)
          .height(22.0)
          .text_align(TextAlign::Center);
        if today() {
          s.background(p.select).color(p.select_text)
        } else {
          s
        }
      })
    },
  );
  Column::new()
    .gap(6)
    .child(
      Row::new()
        .align(Align::End)
        .gap(10)
        .child(
          Text::new(move || now.get().strftime("%H:%M").to_string()).style(Style::new().font(BIG)),
        )
        .child(
          Text::new(move || now.get().strftime("%A").to_string())
            .style(Style::new().padding_bottom(5)),
        ),
    )
    .child(Text::new(move || {
      now.get().strftime("%B %-d, %Y").to_string()
    }))
    .child(theme::bevel(
      pal,
      || Bevel::Sunken,
      move || pal().field,
      (4, 4),
      Column::new()
        .child(head.style(move || Style::new().color(pal().select)))
        .child(theme::line(move || pal().shadow, 0.0, 1.0))
        .child(Row::new().style(Style::new().height(3.0)))
        .child(grid),
    ))
}

pub fn popup(cx: &Cx, output: &Output, ui: Ui) -> PanelWindow {
  PanelWindow::new(output)
    .anchors(Edge::Top | Edge::Right)
    .layer(Layer::Overlay)
    .exclusive_zone(0)
    .margins(Margins::new(0, 2, 0, 0))
    .fit_content(true)
    .namespace("retroism-95-tray")
    .style(move || Style::new().font(UI).color(ui.pal().text))
    .child(theme::bevel(
      move || ui.pal(),
      || Bevel::Window,
      move || ui.pal().face,
      (8, 8),
      Row::new()
        .gap(8)
        .child(theme::group(move || ui.pal(), "Volume", volume(cx, ui)))
        .child(theme::group(move || ui.pal(), "Date & Time", clock(cx, ui)))
        .child(crate::dash::column(cx, ui)),
    ))
}

#[cfg(test)]
mod tests {
  use super::*;

  #[test]
  fn december_2026_starts_on_tuesday() {
    let cells = month_cells(Date::new(2026, 12, 4).unwrap());
    assert_eq!(&cells[..3], &[None, None, Some(1)]);
    assert_eq!(cells.len(), 2 + 31);
  }
}
