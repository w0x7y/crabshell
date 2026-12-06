//! Alt+Tab: every window, most recently focused first, as live preview tiles
//! in the island, three at a time. Crabshell's window switcher keeps the order
//! and the ring, steps on Tab and focuses the window under the ring when Alt
//! comes up or on Enter; this draws the tiles while the switcher is open.

use crate::theme::*;
use crabshell::prelude::*;

const THUMB_W: f32 = 176.0;
const THUMB_H: f32 = 99.0;
const TILE_PAD: f32 = 8.0;
const TILE_W: f32 = THUMB_W + 2.0 * TILE_PAD;
const TILE_H: f32 = TILE_PAD + THUMB_H + 7.0 + 22.0 + TILE_PAD;
const GAP: f32 = 10.0;
/// The island's padding on every side.
pub const PAD: f32 = 20.0;
const MIN_W: f32 = 320.0;
/// Three live preview tiles fit across the 640 px island; more scroll.
const MAX_W: f32 = 3.0 * (TILE_W + GAP) - GAP + 2.0 * PAD;
/// The row's full scroll width for `n` windows.
fn row_w(n: usize) -> f32 {
  if n == 0 {
    0.0
  } else {
    n as f32 * (TILE_W + GAP) - GAP + 2.0 * PAD
  }
}
pub const HEIGHT: f32 = PAD + TILE_H + PAD;

/// The switcher's width for `n` windows.
pub fn width(n: usize) -> f32 {
  row_w(n).clamp(MIN_W, MAX_W)
}

/// The live preview tiles, laid out at `width(n)`. Mounted only while the
/// switcher is active so `ScreencopyView` captures nothing at rest.
pub fn view(cx: &Cx, sw: WindowSwitcher) -> Column {
  let list = sw.windows();
  // Ids only, so title changes never rebuild `ScreencopyView` tiles.
  let ids = cx.memo(move || list.with(|all| all.iter().map(|t| t.id).collect::<Vec<_>>()));
  // Keeps the ring in view, gliding; it jumps while opening.
  let ring = move || {
    let id = sw.picked().get()?;
    let i = ids.with(|l| l.iter().position(|x| *x == id))?;
    Some(Rect::new(i as f32 * (TILE_W + GAP), 0.0, TILE_W, TILE_H))
  };
  // As wide as the view at least, so one or two tiles sit in its middle.
  let view_w = move || width(ids.with(Vec::len)) - 2.0 * PAD;
  let tiles = Row::new()
    .gap(GAP as u32)
    .justify(Justify::Center)
    .style(move || Style::new().min_width(view_w()))
    .children_keyed(
      move || ids.get(),
      |id: &u64| *id,
      move |cx, id_sig| {
        let id = id_sig.get_untracked();
        let on = move || sw.picked().get() == Some(id);
        let entries = cx.desktop_entries();
        let app_id = move || {
          list.with(|all| {
            all
              .iter()
              .find(|t| t.id == id)
              .map(|t| t.app_id.clone())
              .unwrap_or_default()
          })
        };
        let title = move || {
          list.with(|all| {
            all
              .iter()
              .find(|t| t.id == id)
              .map(|t| t.title.clone())
              .unwrap_or_default()
          })
        };
        let label = move || {
          let t = title();
          if !t.is_empty() {
            t
          } else {
            let app = app_id();
            entries.lookup(&app).map_or(app, |e| e.name)
          }
        };
        let icons = cx.clone();
        let icon = move || {
          let app = app_id();
          icons
            .app_icon(&app, 16)
            .unwrap_or_else(|| IconSource::Name(String::new()))
        };
        let preview = Stack::new()
          .style(
            Style::new()
              .width(THUMB_W)
              .height(THUMB_H)
              .radius(8.0)
              .background(FILL)
              .clip(true),
          )
          .child(
            ScreencopyView::new(CaptureSource::Toplevel(id))
              .live(true)
              .fit(Fit::Contain)
              .style(Style::new().width(THUMB_W).height(THUMB_H)),
          );
        let footer = Row::new()
          .gap(6)
          .align(Align::Center)
          .style(Style::new().width(THUMB_W).height(22.0))
          .child(Icon::new(icon).size(16))
          .child(Text::new(label).ellipsis(true).style(move || {
            CAPTION
              .font(text(11.0, if on() { 600 } else { 500 }))
              .color(if on() { TEXT } else { TEXT2 })
              .grow(1.0)
              .shrink(1.0)
              .min_width(0.0)
          }));
        Button::new(
          Column::new()
            .gap(7)
            .padding(TILE_PAD as u32, TILE_PAD as u32)
            .align(Align::Center)
            .child(preview)
            .child(footer),
        )
        .accessible_name(title)
        .style(move || {
          Style::new()
            .width(TILE_W)
            .height(TILE_H)
            .radius(13.0)
            .border(
              2.0,
              if on() {
                TEXT
              } else {
                Color::rgba(255, 255, 255, 0)
              },
            )
            .background(if on() { FILL2 } else { FILL })
            .transition(Transition::new(120))
        })
        .hover_style(Style::new().background(FILL2))
        .on_click(move |_| {
          sw.picked().set(Some(id));
          sw.accept();
        })
        .on_middle_click(move |cx| cx.toplevels().close(id))
      },
    );
  // The view ends at the tiles' edges, so no neighbor peeks in mid-scroll.
  Column::new().padding(PAD as u32, PAD as u32).child(
    ScrollView::new(tiles)
      .horizontal(true)
      .ensure_visible(ring)
      .scroll_transition(Transition::new(220).easing(Easing::OutCubic))
      .style(move || Style::new().width(view_w()).height(TILE_H)),
  )
}

#[cfg(test)]
mod tests {
  use super::*;

  #[test]
  fn the_island_fits_the_tiles() {
    assert_eq!(width(0), MIN_W);
    assert_eq!(width(1), MIN_W);
    assert_eq!(width(2), 2.0 * TILE_W + GAP + 2.0 * PAD);
    assert_eq!(width(3), MAX_W, "three live tiles fit");
    assert_eq!(width(20), MAX_W, "more windows scroll");
    const { assert!(MAX_W <= crate::OPEN_W, "fits inside the island's max width") };
    assert_eq!(width(2) % 2.0, 0.0, "even, so it centers on a pixel");
    assert_eq!(width(3) % 2.0, 0.0, "even, so it centers on a pixel");
  }
}
