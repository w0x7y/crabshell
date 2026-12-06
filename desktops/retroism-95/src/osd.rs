//! A small raised box near the bottom of the focused monitor that shows the volume or
//! the brightness for a moment after it changes. It appears and goes at once.

use std::time::Duration;

use crabshell::prelude::*;

use crate::theme::{self, Bevel, UI};
use crate::{Ui, Win, icons};

#[derive(Clone, Copy, PartialEq)]
enum Shown {
  Volume,
  Brightness,
}

const METER_W: f32 = 180.0;

pub fn setup(cx: &Cx, ui: Ui) {
  let sink = cx.audio().default_sink();
  let lights = cx.brightness().devices();
  let volume = move || {
    sink.with(|s| match s {
      Some(s) if s.muted => 0,
      Some(s) => s.volume_percent.min(100),
      None => 0,
    })
  };
  let brightness = move || {
    lights.with(|l| {
      l.first().map_or(0, |b| {
        (b.brightness as u64 * 100 / b.max_brightness.max(1) as u64) as u32
      })
    })
  };
  let what = cx.signal(Shown::Volume);
  let hide = cx.after(Duration::from_millis(1500), || {}).stopped();
  // The panel's own slider is feedback enough.
  let panel_on = move |tab: usize| {
    ui.control.get_untracked() == Win::Open && ui.control_tab.get_untracked() == tab
  };
  cx.on_change(
    move || sink.with(|s| s.as_ref().map(|s| (s.volume_percent, s.muted))),
    move |_, _| {
      if !ui.tray.get_untracked() && !panel_on(2) {
        what.set(Shown::Volume);
        hide.restart();
      }
    },
  );
  cx.on_change(
    move || lights.with(|l| l.first().map(|b| b.brightness)),
    move |_, _| {
      if !panel_on(3) {
        what.set(Shown::Brightness);
        hide.restart();
      }
    },
  );
  let focused = cx.focused_output();
  cx.per_output(move |cx, output| {
    let here = output.clone();
    let name = output.name();
    cx.lazy_window(
      move || hide.running() && focused.with(|f| f.as_deref().is_none_or(|f| f == name)),
      move |_| {
        let level = move || match what.get() {
          Shown::Volume => volume(),
          Shown::Brightness => brightness(),
        };
        panel(&here, ui, what, level)
      },
    );
    Vec::new()
  });
}

fn panel(
  output: &Output,
  ui: Ui,
  what: Signal<Shown>,
  level: impl Fn() -> u32 + Copy + 'static,
) -> PanelWindow {
  let pal = move || ui.pal();
  let muted = move || what.get() == Shown::Volume && level() == 0;
  let meter = theme::bevel(
    pal,
    || Bevel::Sunken,
    move || pal().field,
    (1, 1),
    Canvas::new(move |pen| {
      let size = pen.size();
      let (block, gap) = (6.0, 2.0);
      let count = ((size.width + gap) / (block + gap)).floor() as usize;
      let lit = (level() as f32 / 100.0 * count as f32).round() as usize;
      let color = ui.pal().select;
      for i in 0..lit {
        let x = i as f32 * (block + gap);
        pen.fill(&Path::rect(Rect::new(x, 0.0, block, size.height)), color);
      }
    })
    .style(Style::new().width(METER_W).height(14.0)),
  );
  PanelWindow::new(output)
    .anchors(Edge::Bottom)
    .layer(Layer::Overlay)
    .exclusive_zone(-1)
    .margins(Margins::new(0, 0, 96, 0))
    .fit_content(true)
    .namespace("retroism-95-osd")
    .style(move || Style::new().font(UI).color(pal().text))
    .child(theme::bevel(
      pal,
      || Bevel::Window,
      move || pal().face,
      (8, 10),
      Row::new()
        .gap(10)
        .align(Align::Center)
        .child(icons::icon_dyn(
          move || match what.get() {
            Shown::Brightness => "sun",
            Shown::Volume if muted() => "speaker-mute",
            Shown::Volume => "speaker",
          },
          2,
        ))
        .child(meter)
        .child(
          Text::new(move || format!("{}%", level()))
            .style(Style::new().width(40.0).text_align(TextAlign::End)),
        ),
    ))
}
