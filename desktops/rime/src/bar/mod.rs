//! The top bar: workspaces, clock and status islands, plus a now-playing island
//! right of the workspaces while music plays. The first surface reserves the
//! strip so tiled windows start below the islands, and (unblurred, click-
//! through) draws each island's soft shadow under its glass.

mod clock;
mod now_playing;
mod status;
mod workspaces;

use crabshell::prelude::*;

use crate::components::{ShadowLook, panel_shadow};
use crate::theme::{self, Theme};

pub fn bar(cx: &Cx, output: &Output) -> PanelWindow {
  let t = Theme::get(cx);
  let (ws, ws_width) = workspaces::island(cx, output);
  let clock = clock::island(cx, output);
  let playing = now_playing::island(cx, output, move || {
    (theme::GAP as f32 + ws_width.get() + theme::GAP as f32).round() as i32
  });
  let status = status::island(cx, output);

  // the island shapes are cut out of their shadows, so it doesn't matter
  // whether this surface ends up stacked above or below the islands
  let shadows = [ws, clock, playing, status].into_iter().fold(Row::new(), |row, rect| {
    row.child(panel_shadow(
      t,
      move || rect.get(),
      ShadowLook {
        radius: theme::ISLAND_RADIUS,
        blur: 22.0,
        offset_y: 5.0,
        dark_alpha: 0.42,
        light_alpha: 0.18,
      },
      || 1.0,
    ))
  });
  PanelWindow::new(output)
    .anchors(Edge::Top | Edge::Left | Edge::Right)
    .height(theme::BAR_ZONE as u32 + 34)
    .exclusive_zone(theme::BAR_ZONE)
    .layer(Layer::Top)
    .namespace("rime-shadows")
    .mask(Some(Region::empty()))
    .child(shadows)
}
