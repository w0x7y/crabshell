use crabshell::prelude::*;

use crate::components::{Shell, glyph, rise};
use crate::theme::{self, Theme};

pub const PAD_X: u32 = 14;
pub const PAD_Y: u32 = 13;

/// A dashboard card: a card with the mockup's 16/18 px padding. Each open
/// fades it in and lifts it 14 px with the panel spring; `order` sets the stagger.
pub fn dash_card(cx: &Cx, shell: Shell, order: u32, width: f32, content: impl Widget) -> Column {
  let t = Theme::get(cx);
  let delay = move || t.ms(40 + order * 38);
  let opacity = rise(cx, move || shell.opened.get(), true, delay, move || t.ease(240));
  let lift = rise(cx, move || shell.opened.get(), true, delay, move || t.panel());
  let lift = move || 14.0 * (1.0 - lift());
  Column::new()
    .style(move || {
      Style::new()
        .width(width)
        .padding(PAD_Y, PAD_X)
        .radius(theme::CARD_RADIUS)
        .background(t.pal.get().card)
        .opacity(opacity())
        .translate(0.0, lift())
    })
    .child(content)
}

/// Square glyph button: hover tints it, a press springs it down.
type Paint = std::rc::Rc<dyn Fn(&theme::Palette) -> Color>;

#[derive(Clone)]
pub struct IconButton {
  pub size: f32,
  pub radius: f32,
  pub glyph_size: f32,
  pub fg: Paint,
  pub hover_fg: Paint,
  pub bg: Paint,
  pub hover_bg: Paint,
  pub hover_scale: f32,
  pub press_scale: f32,
}

pub fn paint(f: impl Fn(&theme::Palette) -> Color + 'static) -> Paint {
  std::rc::Rc::new(f)
}

impl Default for IconButton {
  fn default() -> IconButton {
    IconButton {
      size: 30.0,
      radius: 8.0,
      glyph_size: 18.0,
      fg: paint(|p| p.muted),
      hover_fg: paint(|p| p.fg_bright),
      bg: paint(|_| Color::rgba(0, 0, 0, 0)),
      hover_bg: paint(|p| p.card2),
      hover_scale: 1.0,
      press_scale: 0.92,
    }
  }
}

pub fn icon_button(
  cx: &Cx,
  look: IconButton,
  code: impl Fn() -> u32 + 'static,
  enabled: impl Fn() -> bool + 'static,
) -> Button {
  let t = Theme::get(cx);
  let (hovered, held) = (cx.signal(false), cx.signal(false));
  let enabled = std::rc::Rc::new(enabled);
  let on = enabled.clone();
  let (press_scale, hover_scale, size, radius) = (look.press_scale, look.hover_scale, look.size, look.radius);
  let (bg, hover_bg, fg, hover_fg) = (
    look.bg.clone(),
    look.hover_bg.clone(),
    look.fg.clone(),
    look.hover_fg.clone(),
  );
  let scale = cx.animate(
    move || {
      if held.get() {
        press_scale
      } else if hovered.get() {
        hover_scale
      } else {
        1.0
      }
    },
    move || t.bouncy(),
  );
  let fade = cx.animate(
    move || if on() { 1.0 } else { 0.4 },
    move || Transition::new(t.ms(160)).easing(Easing::Linear),
  );
  let face = Row::new()
    .align(Align::Center)
    .justify(Justify::Center)
    .style(move || {
      let p = t.pal.get();
      Style::new()
        .width(size)
        .height(size)
        .radius(radius)
        .background(if hovered.get() { hover_bg(&p) } else { bg(&p) })
        .scale(scale.get())
        .transition(t.canim())
        .transition_for(Property::Transform, Transition::new(0))
    })
    .child(glyph(cx, code, look.glyph_size, move || {
      let p = t.pal.get();
      if hovered.get() { hover_fg(&p) } else { fg(&p) }
    }));
  let on = enabled.clone();
  Button::new(face)
    .style(move || Style::new().opacity(fade.get()))
    .enabled(move || on())
    .hovered(hovered)
    .pressed(held)
}
