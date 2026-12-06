//! The window switcher: a drawer out of the bar's middle listing the open
//! windows, the focused one first. Crabshell's `cx.window_switcher()` keeps
//! the order and the pick: Alt+Tab steps down, Shift+Tab up, and letting
//! Alt go, Enter or `switcher accept` focuses the pick.

use crate::shape::BAR;
use crate::theme::*;
use crate::{Motion, State};
use crabshell::prelude::*;

/// The drawer's width beside the bar.
pub const BODY: f32 = 228.0;
const THUMB_W: f32 = 192.0;
const THUMB_H: f32 = 108.0;
const ROW: f32 = 148.0;
const ROWS: usize = 4;
const PAD: f32 = 10.0;

/// The drawer's height for the current window count.
pub fn height(cx: &Cx, s: State) -> ReadSignal<f32> {
  cx.animate(
    move || s.switcher.windows().with(Vec::len).clamp(1, ROWS) as f32 * ROW + 2.0 * PAD,
    MORPH,
  )
}

fn row(cx: &Cx, s: State, window: Memo<Toplevel>) -> Button {
  let entries = cx.desktop_entries();
  let name = move || {
    window.with(|t| match entries.lookup(&t.app_id) {
      Some(e) => e.name,
      None if t.app_id.is_empty() => t.title.clone(),
      None => t.app_id.clone(),
    })
  };
  let app = cx.clone();
  let glyph = move || {
    window
      .with(|t| app.app_icon(&t.app_id, 16))
      .unwrap_or_else(|| named("application-x-executable"))
  };
  let id = window.with_untracked(|t| t.id);
  let preview = Stack::new()
    .style(
      Style::new()
        .width(THUMB_W)
        .height(THUMB_H)
        .radius(10.0)
        .clip(true)
        .background(PILL),
    )
    .child(
      ScreencopyView::new(CaptureSource::Toplevel(id))
        .live(true)
        .fit(Fit::Contain)
        .style(Style::new().width(THUMB_W).height(THUMB_H)),
    );
  Button::new(
    Column::new()
      .gap(6)
      .style(Style::new().width(THUMB_W))
      .child(preview)
      .child(
        Row::new()
          .align(Align::Center)
          .gap(8)
          .style(Style::new().width(THUMB_W).height(20.0))
          .child(Icon::new(glyph).size(16))
          .child(
            Text::new(name).elide(Elide::End).style(
              Style::new()
                .font(sans(12.5))
                .color(INK)
                .max_width(THUMB_W - 16.0 - 8.0),
            ),
          ),
      ),
  )
  .style(Style::new().height(ROW).padding(7, 8).radius(14.0))
  .hover_style(Style::new().background(CARD))
  .on_click(move |_| {
    s.switcher.picked().set(Some(id));
    s.switcher.accept();
  })
}

/// The box stays put beside the bar and the list slides out of the bar
/// inside it.
pub fn drawer(cx: &Cx, s: State, m: Motion) -> Button {
  let (windows, picked) = (s.switcher.windows(), s.switcher.picked());
  let alive = cx.memo(move || s.switcher.open().get() || m.switcher.get() > 0.001);
  Button::new(
    Column::new()
      .padding(PAD as u32, PAD as u32)
      .style(move || {
        let p = m.switcher.get();
        Style::new()
          .width(BODY)
          .height(m.switcher_h.get())
          .translate(-(1.0 - p) * BODY, 0.0)
          .opacity((p * 1.4 - 0.2).clamp(0.0, 1.0))
      })
      // Tiles mount only while the drawer shows, so closed switchers capture zero frames.
      .child_when(
        move || alive.get(),
        move |_cx| {
          ListView::new(
            move || windows.get(),
            |t: &Toplevel| t.id,
            move |cx, window| row(cx, s, window),
          )
          .row_height(ROW as u32)
          .height(move || (windows.with(Vec::len).clamp(1, ROWS) as f32 * ROW) as u32)
          .current(move || {
            let id = picked.get()?;
            windows.with(|all| all.iter().position(|t| t.id == id))
          })
          .highlight(
            Style::new()
              .background(SELECTED)
              .radius(14.0)
              .transition(Transition::new(160)),
          )
        },
      ),
  )
  .cursor(CursorShape::Default)
  .style(move || {
    let (_, h) = m.size.get();
    let sh = m.switcher_h.get();
    Style::new()
      .left(BAR)
      .top((h - sh) / 2.0)
      .width(BODY)
      .height(sh)
      .clip(true)
  })
  .visible(move || alive.get())
}
