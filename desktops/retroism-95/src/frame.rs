//! The window frame shared by the dialogs: a raised border, a navy title bar with a bold
//! caption and small square caption buttons. The dialogs are Crabshell floating windows,
//! so the compositor moves them when the title bar is dragged.

use crabshell::prelude::*;

use crate::theme::{self, Bevel, UI};
use crate::{Dialog, Ui, icons};

const TITLE_H: f32 = 22.0;

/// A caption button: 16 by 14, raised, with an 8 by 7 glyph.
pub fn caption_button(cx: &Cx, ui: Ui, glyph: &'static str, name: &'static str) -> Button {
  theme::push(
    cx,
    move || ui.pal(),
    || false,
    (0, 0),
    icons::icon(glyph, 1),
  )
  .style(Style::new().width(16.0).height(14.0))
  .accessible_name(name)
}

/// Engraved pinstripes: four pairs of a light line over a dark one, three pixels apart.
fn stripes(ui: Ui) -> Canvas {
  Canvas::new(move |pen| {
    let p = ui.pal();
    let w = pen.size().width;
    for k in 0..4 {
      let y = 5.0 + 3.0 * k as f32;
      pen.fill(&Path::rect(Rect::new(0.0, y, w, 1.0)), p.hilite);
      pen.fill(
        &Path::rect(Rect::new(0.0, y + 1.0, w, 1.0)),
        p.shadow.darker(0.12),
      );
    }
  })
  .style(
    Style::new()
      .height(TITLE_H)
      .grow(1.0)
      .shrink(1.0)
      .min_width(0.0),
  )
}

/// A title bar, with the top half of the window's bevel around it: a navy gradient with
/// the caption at the left, or, in the pinstriped schemes, the caption centered between
/// stripes. Crabshell drags the window from it.
pub fn title_bar(icon: &'static str, title: &'static str, ui: Ui, buttons: Row) -> Row {
  let striped = move || ui.pal().stripes;
  let bar = Row::new()
    .gap(3)
    .align(Align::Center)
    .style(move || {
      let p = ui.pal();
      let s = Style::new()
        .height(TITLE_H)
        .grow(1.0)
        .padding_left(2)
        .padding_right(2);
      if p.stripes {
        s.background(p.face).color(p.text)
      } else {
        s.gradient(Gradient::linear(90.0, p.title_a, p.title_b))
          .color(p.title_text)
      }
    })
    .child(stripes(ui).visible(striped))
    .child(icons::icon(icon, 1))
    .child(theme::bold(title))
    .child(stripes(ui).visible(striped))
    .child(Spacer::new().visible(move || !striped()))
    .child(buttons.gap(2));
  half_bevel(ui, true, bar)
}

/// One half of the window's raised bevel: the top half (above the title bar) or the bottom
/// half (around the body). Stacked, they draw the same two-pixel bevel as `theme::bevel`,
/// corners included, with one pixel of face inside.
fn half_bevel(ui: Ui, top: bool, child: impl Widget) -> Row {
  Row::new()
    .style(move || {
      let p = ui.pal();
      let [t, r, b, l] = Bevel::Window.sides(&p);
      let open = BorderSide::new(0.0, p.face);
      // A border takes no room, so the padding holds its 2 px and the pixel of face.
      let s = Style::new()
        .background(p.face)
        .padding_left(3)
        .padding_right(3)
        .grow(1.0);
      if top {
        s.border_sides([t, r, open, l]).padding_top(3)
      } else {
        s.border_sides([open, r, b, l]).padding_bottom(3)
      }
    })
    .child(child)
}

/// In the pinstriped schemes the body sits in a groove: a dark outline over two steps of
/// shading, a few pixels in from the frame. Elsewhere it is only the face.
fn groove(ui: Ui, body: impl Widget) -> Row {
  let ring = Row::new().style(move || {
    let p = ui.pal();
    let s = Style::new().grow(1.0);
    if p.stripes {
      let side = BorderSide::new(2.0, p.dark).inner(p.shadow.darker(0.12));
      s.border_sides([side; 4])
        .background(p.shadow.lighter(0.06))
        .padding(3, 3)
    } else {
      s
    }
  });
  let inner = Row::new()
    .style(move || Style::new().grow(1.0).background(ui.pal().face))
    .child(body);
  Row::new()
    .style(move || {
      let s = Style::new().grow(1.0);
      if ui.pal().stripes {
        s.padding(0, 3).padding_bottom(3).padding_top(1)
      } else {
        s
      }
    })
    .child(ring.child(inner))
}

/// A dialog drawn in a layer panel rather than a window of its own: `title_bar` over
/// `body`, in the same frame the floating dialogs get.
pub fn panel(ui: Ui, title_bar: Row, body: impl Widget) -> Column {
  Column::new()
    .child(title_bar)
    .child(half_bevel(ui, false, groove(ui, body)))
}

/// A dialog: a floating window with `title_bar` above `body`, sized to its content, which
/// also floats it on Hyprland. Escape closes it. It is the active dialog while it has the
/// keyboard.
pub fn floating(
  ui: Ui,
  dialog: Dialog,
  title: &'static str,
  title_bar: Row,
  body: impl Widget,
) -> FloatingWindow {
  let win = ui.win(dialog);
  FloatingWindow::new()
    .title(title)
    .app_id(dialog.app_id())
    .fit_content(true)
    .on_close(move |_| win.set(crate::Win::Closed))
    .on_key(|cx, event| {
      let escape = event.key == Key::Escape;
      if escape {
        cx.close_window();
      }
      escape
    })
    .style(move || {
      let p = ui.pal();
      Style::new().font(UI).color(p.text).background(p.face)
    })
    .focused(ui.focused(dialog))
    .title_bar(title_bar)
    .child(half_bevel(ui, false, groove(ui, body)))
}
