//! "Your Computer": a picture, the machine's vital statistics, two meters and four shortcuts.

use std::time::Duration;

use crabshell::prelude::*;

use crate::frame;
use crate::startmenu::{self, Main};
use crate::theme::{self, Bevel};
use crate::{Dialog, Ui, Win, icons};

const ROW: f32 = 22.0;

/// "AMD Ryzen 9 5900X 12-Core Processor" becomes "AMD Ryzen 9 5900X".
pub fn tidy_cpu(model: &str) -> String {
  model
    .replace("(R)", "")
    .replace("(TM)", "")
    .split_whitespace()
    .filter(|w| !w.ends_with("-Core") && *w != "Processor" && *w != "CPU")
    .take_while(|w| *w != "with" && *w != "@")
    .collect::<Vec<_>>()
    .join(" ")
}

pub fn uptime_text(secs: u64) -> String {
  let (d, h, m) = (secs / 86_400, secs / 3600 % 24, secs / 60 % 60);
  match (d, h) {
    (0, 0) => format!("up {m} min"),
    (0, _) => format!("up {h} h {m} min"),
    _ => format!("up {d} d {h} h"),
  }
}

const GIB: f64 = 1024.0 * 1024.0 * 1024.0;

fn stat(icon: &'static str, text: impl Fn() -> String + 'static) -> Row {
  Row::new()
    .gap(8)
    .align(Align::Center)
    .style(Style::new().height(ROW))
    .child(icons::icon(icon, 1))
    .child(
      Text::new(text)
        .ellipsis(true)
        .style(Style::new().shrink(1.0).min_width(0.0)),
    )
}

/// A block meter: segments in the highlight color, as progress bars drew them.
fn meter(ui: Ui, value: impl Fn() -> f32 + 'static) -> Row {
  theme::bevel(
    move || ui.pal(),
    || Bevel::Shallow,
    move || ui.pal().field,
    (1, 1),
    Canvas::new(move |pen| {
      let size = pen.size();
      let (block, gap) = (5.0, 1.0);
      let count = ((size.width + gap) / (block + gap)).floor() as usize;
      let lit = (value().clamp(0.0, 1.0) * count as f32).round() as usize;
      let color = ui.pal().select;
      for i in 0..lit {
        pen.fill(
          &Path::rect(Rect::new(i as f32 * (block + gap), 0.0, block, size.height)),
          color,
        );
      }
    })
    .style(Style::new().width(59.0).height(10.0)),
  )
}

fn big_button(
  cx: &Cx,
  ui: Ui,
  icon: &'static str,
  name: &'static str,
  act: impl Fn(&Cx) + 'static,
) -> Button {
  theme::push(cx, move || ui.pal(), || false, (0, 0), icons::icon(icon, 2))
    .style(Style::new().width(64.0).height(56.0))
    .accessible_name(name)
    .on_click(act)
}

pub fn window(cx: &Cx, ui: Ui) -> FloatingWindow {
  let info = cx.system_info();
  let gpu = move || {
    info.with(|i| {
      i.gpus
        .first()
        .map_or("Graphics adapter", |g| g.trim_start_matches("NVIDIA "))
        .to_owned()
    })
  };
  // These run only while the window is open: its context goes when it closes.
  let clock = cx.clock(Precision::Minute);
  let stats = cx.system_stats(Duration::from_secs(2));
  let mem = move || {
    stats.with(|s| {
      let total = s.memory_total as f64;
      let used = total - s.memory_available as f64;
      (used, total)
    })
  };
  let pal = move || ui.pal();

  let picture = theme::bevel(
    pal,
    || Bevel::Sunken,
    move || pal().dark,
    (0, 0),
    Image::from_source(IconSource::Bytes(crate::CABIN))
      .width(144)
      .height(144),
  );
  let facts = theme::bevel(
    pal,
    || Bevel::Sunken,
    move || pal().field,
    (2, 8),
    Column::new()
      .style(Style::new().width(260.0))
      .child(stat("s-os", move || {
        info.with(|i| i.os_pretty_name.clone())
      }))
      .child(stat("s-kernel", move || {
        info.with(|i| format!("Linux {}", i.kernel))
      }))
      .child(stat("s-cpu", move || {
        info.with(|i| i.cpu.as_deref().map_or("Unknown CPU".into(), tidy_cpu))
      }))
      .child(stat("s-gpu", gpu))
      .child(stat("s-ram", move || {
        let (used, total) = mem();
        if total == 0.0 {
          "Memory: reading...".into()
        } else {
          format!("{:.1} of {:.0} GB in use", used / GIB, total / GIB)
        }
      }))
      .child(stat("s-uptime", move || {
        info.with(|i| i.boot_time).map_or(String::new(), |boot| {
          let secs = clock.get().timestamp().duration_since(boot).as_secs();
          uptime_text(secs.max(0) as u64)
        })
      })),
  );
  let meter_row = |label: &'static str, value: fn(&SystemStats) -> f32| {
    Row::new()
      .gap(6)
      .align(Align::Center)
      .child(Text::new(label).style(Style::new().width(24.0)))
      .child(meter(ui, move || stats.with(value)))
      .child(
        Text::new(move || format!("{:.0}%", stats.with(value) * 100.0))
          .style(Style::new().width(28.0).text_align(TextAlign::End)),
      )
  };
  // As wide as the picture above it, so the two columns line up.
  let meters = Row::new()
    .style(Style::new().width(148.0))
    .child(theme::bevel_fill(
      pal,
      || Bevel::Sunken,
      move || pal().face,
      (8, 7),
      Column::new()
        .gap(8)
        .justify(Justify::Center)
        .child(meter_row("CPU", |s| s.cpu))
        .child(meter_row("RAM", |s| {
          if s.memory_total == 0 {
            0.0
          } else {
            1.0 - s.memory_available as f32 / s.memory_total as f32
          }
        })),
    ));
  let shortcuts = Row::new()
    .gap(8)
    .child(big_button(cx, ui, "folder", "Files", |cx| {
      startmenu::launch_kind(cx, "FileManager")
    }))
    .child(big_button(cx, ui, "terminal", "Terminal", |cx| {
      startmenu::launch_kind(cx, "TerminalEmulator")
    }))
    .child(big_button(cx, ui, "gear", "Settings", move |_| {
      ui.settings_tab.set(0);
      ui.settings.set(Win::Open);
    }))
    .child(big_button(cx, ui, "power", "Shut down", move |_| {
      ui.start.set(true);
      ui.cascade.set(Some(Main::Power));
    }));

  let body = Column::new()
    .padding(8, 8)
    .gap(8)
    .child(Row::new().gap(8).child(picture).child(facts))
    .child(Row::new().gap(8).child(meters).child(shortcuts));

  let buttons = Row::new()
    .child(
      frame::caption_button(cx, ui, "btn-min", "Minimize")
        .on_click(move |_| ui.computer.set(Win::Min)),
    )
    .child(frame::caption_button(cx, ui, "btn-close", "Close").on_click(|cx| cx.close_window()));
  frame::floating(
    ui,
    Dialog::Computer,
    "Your Computer",
    frame::title_bar("computer", "Your Computer", ui, buttons),
    body,
  )
}

#[cfg(test)]
mod tests {
  use super::*;

  #[test]
  fn cpu_names_lose_marketing() {
    assert_eq!(
      tidy_cpu("AMD Ryzen 9 5900X 12-Core Processor"),
      "AMD Ryzen 9 5900X"
    );
    assert_eq!(
      tidy_cpu("Intel(R) Core(TM) i7-8700K CPU @ 3.70GHz"),
      "Intel Core i7-8700K"
    );
    assert_eq!(
      tidy_cpu("AMD Ryzen 7 7840U w/ Radeon 780M Graphics"),
      "AMD Ryzen 7 7840U w/ Radeon 780M Graphics"
    );
  }

  #[test]
  fn uptime_reads_naturally() {
    assert_eq!(uptime_text(59), "up 0 min");
    assert_eq!(uptime_text(3 * 3600 + 12 * 60), "up 3 h 12 min");
    assert_eq!(uptime_text(2 * 86_400 + 4 * 3600), "up 2 d 4 h");
  }
}
