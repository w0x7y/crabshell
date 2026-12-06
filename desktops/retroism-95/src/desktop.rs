//! The wallpaper, or the flat teal, and a column of desktop icons over it.

use crabshell::prelude::*;

use crate::theme::{self, TEAL, UI};
use crate::{Ui, WALLPAPER, Win, icons, startmenu};

const TEAL_SVG: &[u8] = br##"<svg xmlns="http://www.w3.org/2000/svg" width="16" height="9"><rect width="16" height="9" fill="#77baac"/></svg>"##;

#[derive(Clone, Copy, PartialEq)]
enum Item {
  Computer,
  Files,
  Terminal,
  Settings,
}

const ITEMS: [(Item, &str, &str); 4] = [
  (Item::Computer, "computer", "Your Computer"),
  (Item::Files, "folder", "Files"),
  (Item::Terminal, "terminal", "Terminal"),
  (Item::Settings, "gear", "Settings"),
];

fn open(cx: &Cx, ui: Ui, item: Item) {
  match item {
    Item::Computer => ui.computer.set(Win::Open),
    Item::Settings => ui.settings.set(Win::Open),
    Item::Files => startmenu::launch_kind(cx, "FileManager"),
    Item::Terminal => startmenu::launch_kind(cx, "TerminalEmulator"),
  }
}

/// The picture, or the flat teal under it when the picture is off.
pub fn wallpaper(cx: &Cx, output: &Output, ui: Ui) -> PanelWindow {
  let picture = cx.memo(move || ui.prefs.with(|p| p.desktop != "teal"));
  Wallpaper::from_source(move || picture.get().then_some(IconSource::Bytes(WALLPAPER)))
    .window(cx, output)
    .namespace("retroism-95-desktop")
    .style(Style::new().background(TEAL))
}

/// The desktop icons, in a panel only as big as their column, above the wallpaper.
pub fn icons(cx: &Cx, output: &Output, ui: Ui) -> PanelWindow {
  let picture = cx.memo(move || ui.prefs.with(|p| p.desktop != "teal"));
  let selected = cx.signal(None::<usize>);

  let mut column = Column::new().gap(18);
  for (i, &(item, icon, label)) in ITEMS.iter().enumerate() {
    let is_sel = move || selected.get() == Some(i);
    column = column.child(
      Button::new(
        Column::new()
          .align(Align::Center)
          .gap(4)
          .child(icons::icon(icon, 2))
          .child(theme::shadowed(
            label,
            move || {
              let s = Style::new().padding(1, 3).color(Color::hex("#ffffff"));
              if is_sel() {
                s.background(ui.pal().select)
              } else {
                s
              }
            },
            move || (picture.get() && !is_sel()).then(|| Color::hex("#000000")),
          )),
      )
      .style(Style::new().width(96.0))
      .cursor(CursorShape::Default)
      .on_click(move |_| selected.set(Some(i)))
      .on_double_click(move |cx| {
        selected.set(None);
        open(cx, ui, item);
      }),
    );
  }

  PanelWindow::new(output)
    .anchors(Edge::Top | Edge::Left)
    .layer(Layer::Bottom)
    .exclusive_zone(0)
    .margins(Margins::new(14, 0, 0, 14))
    .fit_content(true)
    .namespace("retroism-95-icons")
    .style(Style::new().font(UI))
    .child(column)
}

/// Shares the desktop with the greeter: the picture, or a teal SVG for the classic
/// desktop, straight from memory.
pub fn share(cx: &Cx, ui: Ui) {
  cx.share_wallpaper_source(move || {
    Some(if ui.prefs.with(|p| p.desktop == "teal") {
      IconSource::Bytes(TEAL_SVG)
    } else {
      IconSource::Bytes(WALLPAPER)
    })
  });
}
