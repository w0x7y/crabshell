//! A soft shadow around a rounded rectangle, with the rectangle itself cut out:
//! the islands and panels above are translucent glass, so a filled shadow
//! would darken them (and, stacked above them, cover them).

use crabshell::prelude::*;

use crate::theme::Theme;

pub struct ShadowLook {
  pub radius: f32,
  pub blur: f32,
  pub offset_y: f32,
  pub dark_alpha: f32,
  pub light_alpha: f32,
}

/// A shadow box placed at `rect` (in its window's pixels), faded by `strength`.
pub fn panel_shadow(
  t: Theme,
  rect: impl Fn() -> Option<Rect> + 'static,
  look: ShadowLook,
  strength: impl Fn() -> f32 + 'static,
) -> Row {
  let rect = std::rc::Rc::new(rect);
  let shown = std::rc::Rc::clone(&rect);
  Row::new().visible(move || shown().is_some()).style(move || {
    let r = rect().unwrap_or(Rect::new(0.0, 0.0, 0.0, 0.0));
    let p = t.pal.get();
    let color = if p.dark {
      Color::rgb(0, 0, 0).with_alpha(look.dark_alpha)
    } else {
      Color::rgb(40, 46, 58).with_alpha(look.light_alpha)
    };
    Style::new()
      .left(r.x)
      .top(r.y)
      .width(r.width)
      .height(r.height)
      .radius(look.radius)
      .shadow(Shadow::new(0.0, look.offset_y, look.blur, color).cut_out())
      .opacity(strength())
  })
}
