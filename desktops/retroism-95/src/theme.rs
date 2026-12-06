//! Color schemes, the pixel font and the beveled boxes every surface is built from.

use crabshell::prelude::*;

pub const FAMILY: &str = "Ark Pixel 16px Prop latin";
/// The font is drawn on a 16 px grid, so it stays sharp only at 16 and 32.
pub const UI: Font = Font::new(FAMILY, 16.0);
pub const BIG: Font = Font::new(FAMILY, 32.0);
/// The font has one weight. Asking for 700 widens each stroke by a pixel,
/// as bitmap toolkits made bold, and keeps it on the grid.
pub const BOLD: Font = UI.weight(700);

#[derive(Clone, Copy, PartialEq, Debug)]
pub struct Palette {
  pub name: &'static str,
  /// Button and window face.
  pub face: Color,
  /// Outer top-left edge of a raised box.
  pub light: Color,
  /// Inner top-left edge, the brightest line.
  pub hilite: Color,
  /// Inner bottom-right edge.
  pub shadow: Color,
  /// Outer bottom-right edge and outlines.
  pub dark: Color,
  pub text: Color,
  /// Text fields and lists.
  pub field: Color,
  pub title_a: Color,
  pub title_b: Color,
  pub title_text: Color,
  /// Menu highlight and the active day.
  pub select: Color,
  pub select_text: Color,
  /// Grayed-out text.
  pub muted: Color,
  /// Title bars in the face color with engraved pinstripes, as the reference draws them,
  /// instead of a colored gradient.
  pub stripes: bool,
}

const fn hex(s: &str) -> Color {
  Color::hex(s)
}

pub const THEMES: [Palette; 4] = [
  Palette {
    name: "Silver",
    face: hex("#c0c0c0"),
    light: hex("#dfdfdf"),
    hilite: hex("#ffffff"),
    shadow: hex("#808080"),
    dark: hex("#0a0a0a"),
    text: hex("#000000"),
    field: hex("#ffffff"),
    title_a: hex("#000080"),
    title_b: hex("#1084d0"),
    title_text: hex("#ffffff"),
    select: hex("#000080"),
    select_text: hex("#ffffff"),
    stripes: false,
    muted: hex("#808080"),
  },
  // The reference's own gray, a little lighter, with its teal accent.
  Palette {
    name: "Platinum",
    face: hex("#d8d8d8"),
    light: hex("#efefef"),
    hilite: hex("#ffffff"),
    shadow: hex("#9b9b9b"),
    dark: hex("#000000"),
    text: hex("#000000"),
    field: hex("#efefef"),
    title_a: hex("#1d6f6b"),
    title_b: hex("#5fb3a8"),
    title_text: hex("#ffffff"),
    select: hex("#207874"),
    select_text: hex("#ffffff"),
    stripes: true,
    muted: hex("#8a8a8a"),
  },
  Palette {
    name: "Cherry",
    face: hex("#f4c9ef"),
    light: hex("#fbe3f8"),
    hilite: hex("#fff5fd"),
    shadow: hex("#bb97b8"),
    dark: hex("#321d32"),
    text: hex("#321d32"),
    field: hex("#fff0fc"),
    title_a: hex("#6e1f63"),
    title_b: hex("#c950bb"),
    title_text: hex("#fff5fd"),
    select: hex("#9a2f8c"),
    select_text: hex("#fff5fd"),
    stripes: true,
    muted: hex("#9a7997"),
  },
  Palette {
    name: "Sand",
    face: hex("#d9caba"),
    light: hex("#ebe1d5"),
    hilite: hex("#f8f2ea"),
    shadow: hex("#a89b8c"),
    dark: hex("#3e3d38"),
    text: hex("#2e2d29"),
    field: hex("#f3ece3"),
    title_a: hex("#4b4c27"),
    title_b: hex("#8c8d55"),
    title_text: hex("#f8f2ea"),
    select: hex("#626335"),
    select_text: hex("#f8f2ea"),
    stripes: true,
    muted: hex("#93877a"),
  },
];

/// The flat desktop color the reference uses.
pub const TEAL: Color = hex("#77baac");

pub fn palette(name: &str) -> Palette {
  THEMES
    .iter()
    .find(|p| p.name.eq_ignore_ascii_case(name))
    .copied()
    .unwrap_or(THEMES[0])
}

#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Bevel {
  /// Windows and menus.
  Window,
  /// A button at rest.
  Raised,
  /// A held or toggled-on button.
  Pressed,
  /// Text fields, lists and picture wells.
  Sunken,
  /// The one-pixel well around the tray.
  Shallow,
  /// Group boxes and separators.
  Etched,
}

impl Bevel {
  /// Each side's two rings, clockwise from the top: the outer ring's color with the
  /// inner's inside it, light at the top left. Crabshell cuts the corners where a 1990s
  /// toolkit put them.
  pub fn sides(self, p: &Palette) -> [BorderSide; 4] {
    let [(outer_tl, outer_br), (inner_tl, inner_br)] = match self {
      Bevel::Window => [(p.light, p.dark), (p.hilite, p.shadow)],
      Bevel::Raised => [(p.hilite, p.dark), (p.light, p.shadow)],
      Bevel::Pressed => [(p.dark, p.hilite), (p.shadow, p.light)],
      Bevel::Sunken => [(p.shadow, p.hilite), (p.dark, p.light)],
      Bevel::Shallow => [(p.shadow, p.hilite), (p.face, p.face)],
      Bevel::Etched => [(p.shadow, p.hilite), (p.hilite, p.shadow)],
    };
    let lit = BorderSide::new(2.0, outer_tl).inner(inner_tl);
    let shaded = BorderSide::new(2.0, outer_br).inner(inner_br);
    [lit, shaded, shaded, lit]
  }
}

/// A box with a two-pixel bevel, `pad` inside it. A border takes no room, so the padding
/// holds the bevel too.
pub fn bevel(
  pal: impl Fn() -> Palette + Copy + 'static,
  kind: impl Fn() -> Bevel + Copy + 'static,
  fill: impl Fn() -> Color + 'static,
  pad: (u32, u32),
  child: impl Widget,
) -> Row {
  Row::new()
    .style(move || {
      Style::new()
        .border_sides(kind().sides(&pal()))
        .background(fill())
        .padding(pad.0 + 2, pad.1 + 2)
    })
    .child(child)
}

/// A bevel that also takes the leftover space of the row, column or button around it.
pub fn bevel_fill(
  pal: impl Fn() -> Palette + Copy + 'static,
  kind: impl Fn() -> Bevel + Copy + 'static,
  fill: impl Fn() -> Color + 'static,
  pad: (u32, u32),
  child: impl Widget,
) -> Row {
  bevel(pal, kind, fill, pad, child).style(Style::new().grow(1.0))
}

/// A push button: raised at rest, pressed while held or while `on` holds. The label moves a
/// pixel down and right when pressed, as on the real thing.
pub fn push(
  cx: &Cx,
  pal: impl Fn() -> Palette + Copy + 'static,
  on: impl Fn() -> bool + Copy + 'static,
  pad: (u32, u32),
  child: impl Widget,
) -> Button {
  let held = cx.signal(false);
  let down = move || on() || held.get();
  Button::new(bevel_fill(
    pal,
    move || {
      if down() {
        Bevel::Pressed
      } else {
        Bevel::Raised
      }
    },
    move || pal().face,
    pad,
    Row::new()
      .align(Align::Center)
      .justify(Justify::Center)
      .style(move || {
        let s = Style::new().grow(1.0);
        if down() { s.translate(1.0, 1.0) } else { s }
      })
      .child(child),
  ))
  .pressed(held)
  .cursor(CursorShape::Default)
}

/// Text over a hard copy of itself a pixel down and right, the way bitmap toolkits drew
/// shadowed and embossed labels. `under` is None for plain text.
pub fn shadowed(
  text: &'static str,
  top: impl Fn() -> Style + 'static,
  under: impl Fn() -> Option<Color> + 'static,
) -> Text {
  Text::new(text).style(move || match under() {
    Some(color) => top().shadow(Shadow::new(1.0, 1.0, 0.0, color).follow_content()),
    None => top(),
  })
}

/// Bold text in the UI size.
pub fn bold(text: &'static str) -> Text {
  Text::new(text).style(Style::new().font(BOLD))
}

/// A one-pixel line in a color, for separators.
pub fn line(color: impl Fn() -> Color + 'static, w: f32, h: f32) -> Row {
  Row::new().style(move || {
    let s = Style::new().background(color());
    let s = if w > 0.0 { s.width(w) } else { s };
    if h > 0.0 { s.height(h) } else { s }
  })
}

/// A horizontal etched separator: a shadow line over a highlight line.
pub fn hsep(pal: impl Fn() -> Palette + Copy + 'static) -> Column {
  Column::new()
    .style(Style::new().padding(3, 2))
    .child(line(move || pal().shadow, 0.0, 1.0))
    .child(line(move || pal().hilite, 0.0, 1.0))
}

/// A vertical etched separator.
pub fn vsep(pal: impl Fn() -> Palette + Copy + 'static, h: f32) -> Row {
  Row::new()
    .style(Style::new().height(h))
    .child(line(move || pal().shadow, 1.0, h))
    .child(line(move || pal().hilite, 1.0, h))
}

/// A labelled etched frame, the label sitting on the top edge.
pub fn group(
  pal: impl Fn() -> Palette + Copy + 'static,
  label: &'static str,
  child: impl Widget,
) -> Stack {
  Stack::new()
    .child(
      Column::new()
        .style(Style::new().padding_top(7).grow(1.0))
        .child(bevel(
          pal,
          || Bevel::Etched,
          move || pal().face,
          (12, 10),
          child,
        )),
    )
    .child(Text::new(label).style(move || {
      Style::new()
        .left(8.0)
        .top(0.0)
        .padding(0, 3)
        .background(pal().face)
    }))
}

/// A dialog's push button, 75 by 23 as the period's were. The default one, which Enter
/// presses, has a dark outline.
pub fn button(
  cx: &Cx,
  pal: impl Fn() -> Palette + Copy + 'static,
  label: impl IntoProp<String>,
  default: bool,
) -> Button {
  push(cx, pal, || false, (0, 6), Text::new(label)).style(move || {
    let s = Style::new().min_width(75.0).height(23.0);
    if default {
      s.border(1.0, pal().dark)
    } else {
      s
    }
  })
}

/// A check box with its label.
pub fn check(on: impl Fn() -> bool + 'static, label: impl IntoProp<String>) -> Button {
  Button::new(
    Row::new()
      .gap(5)
      .align(Align::Center)
      .child(crate::icons::icon_dyn(
        move || if on() { "check-on" } else { "check-off" },
        1,
      ))
      .child(Text::new(label)),
  )
  .cursor(CursorShape::Default)
}

/// A one-line text field in a sunken well.
pub fn field(pal: impl Fn() -> Palette + Copy + 'static, input: TextInput, width: f32) -> Row {
  bevel(
    pal,
    || Bevel::Sunken,
    move || pal().field,
    (1, 3),
    input.style(move || {
      let p = pal();
      Style::new().width(width).color(p.text).padding(2, 0)
    }),
  )
}

/// A list that scrolls by whole wheel notches and never glides, with a gray thumb.
pub fn scroll(pal: impl Fn() -> Palette + 'static, child: impl Widget) -> ScrollView {
  ScrollView::new(child)
    .kinetic(false)
    .overshoot(false)
    .mouse_drag(false)
    .wheel_step(22.0)
    .scroll_bar(move || Some(Style::new().width(8.0).background(pal().shadow)))
}

#[cfg(test)]
mod tests {
  use super::*;

  #[test]
  fn unknown_theme_falls_back_to_silver() {
    assert_eq!(palette("nope").name, "Silver");
    assert_eq!(palette("cherry").name, "Cherry");
  }
}
