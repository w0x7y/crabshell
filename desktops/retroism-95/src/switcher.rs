//! The Alt+Tab task switcher: a raised box holding one row of window tiles, each an icon
//! with its app's name under it, and a frame around the picked one. Nothing else: no
//! title strip, counter or hints. At most five tiles show; past that the row scrolls so
//! the picked tile stays in view. It appears, moves and goes at once.
//!
//! The order, the keys, the IPC (`crabshell ipc switcher next`) and letting go of Alt are
//! Crabshell's `cx.window_switcher()`; this file draws the tiles.

use crabshell::prelude::*;

use crate::theme::{self, Bevel, UI};
use crate::{AT_ONCE, Ui, icons};

const TILE_W: f32 = 84.0;
const TILE_H: f32 = 64.0;
const GAP: f32 = 2.0;
/// Tiles shown at once.
const SHOWN: usize = 5;

pub fn switcher(cx: &Cx, ui: Ui) {
  let switcher = cx.window_switcher();
  cx.popover(switcher.open(), AT_ONCE, move |cx, output| {
    panel(cx, output, ui, switcher)
  });
}

/// A window's tile: its app icon at 32 px (the pixel program icon when there is none) over
/// its app's name.
fn tile(cx: &Cx, window: &Toplevel) -> Column {
  let entry = cx.desktop_entries().lookup(&window.app_id);
  let name = match &entry {
    Some(e) if !e.name.is_empty() => e.name.clone(),
    _ if !window.app_id.is_empty() => window.app_id.clone(),
    _ => window.title.clone(),
  };
  let icon = match cx.app_icon(&window.app_id, 32) {
    Some(source) => Row::new().child(Icon::new(source).size(32)),
    None => Row::new().child(icons::icon("programs", 2)),
  };
  Column::new()
    .gap(4)
    .align(Align::Center)
    .justify(Justify::Center)
    .child(icon)
    .child(
      Text::new(name).ellipsis(true).style(
        Style::new()
          .width(TILE_W - 8.0)
          .text_align(TextAlign::Center),
      ),
    )
}

fn panel(cx: &Cx, output: &Output, ui: Ui, switcher: WindowSwitcher) -> PanelWindow {
  let pal = move || ui.pal();
  let windows = switcher.windows();
  let picked = switcher.picked();
  let count = cx.memo(move || windows.with(Vec::len));
  let pick_tile = move || {
    let id = picked.get()?;
    let at = windows.with(|all| all.iter().position(|w| w.id == id))?;
    Some(Rect::new(at as f32 * (TILE_W + GAP), 0.0, TILE_W, TILE_H))
  };
  let row = Row::new().gap(GAP as u32).children_keyed(
    move || windows.get(),
    |w| w.id,
    move |cx, window| {
      let window = window.get_untracked();
      let id = window.id;
      let framed = tile(cx, &window).style(move || {
        let s = Style::new().width(TILE_W).height(TILE_H);
        if picked.get() == Some(id) {
          s.border(2.0, pal().select)
        } else {
          s
        }
      });
      Button::new(framed)
        .cursor(CursorShape::Default)
        .accessible_name(window.title)
        .on_click(move |_| {
          picked.set(Some(id));
          switcher.accept();
        })
    },
  );
  let view = ScrollView::new(row)
    .horizontal(true)
    .ensure_visible(pick_tile)
    .style(move || {
      let n = count.get().clamp(1, SHOWN) as f32;
      Style::new().width(n * (TILE_W + GAP) - GAP)
    });

  PanelWindow::new(output)
    .layer(Layer::Overlay)
    .fit_content(true)
    .namespace("retroism-95-switcher")
    .on_key(move |_, event| switcher.key(event))
    .style(move || Style::new().font(UI).color(pal().text))
    .child(theme::bevel(
      pal,
      || Bevel::Window,
      move || pal().face,
      (8, 8),
      view,
    ))
}
