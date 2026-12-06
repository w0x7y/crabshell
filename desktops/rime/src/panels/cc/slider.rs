//! The control center slider: an 8 px rail, an accent fill and a 20 px knob
//! that grows while held. Drag, click or scroll it, from 0 to 100, 5 a notch.
//! `moved` gets whole values. The audio service shows a set value at once and
//! passes over its late echoes, so the knob draws the service's value.

use std::rc::Rc;

use crabshell::prelude::*;

use crate::components::{boxed, glyph, label, text_style};
use crate::theme::Theme;

pub struct ValueSlider {
  /// The service's value, from 0 to 100.
  pub value: Rc<dyn Fn() -> f32>,
  /// E.g. muted: grey fill.
  pub dim: Rc<dyn Fn() -> bool>,
  pub moved: Rc<dyn Fn(&Cx, f32)>,
}

/// The slider, and the value it shows.
pub fn value_slider(cx: &Cx, s: ValueSlider) -> (Slider, Memo<f32>) {
  let t = Theme::get(cx);
  let ValueSlider { value, dim, moved } = s;
  let current = cx.memo(move || value());
  let level = cx.signal(current.get_untracked());
  cx.effect(move || level.set(current.get()));
  let shell = cx.clone();
  cx.effect(move || {
    let v = level.get();
    if v != current.get_untracked() {
      untrack(|| moved(&shell, v));
    }
  });
  let pressed = cx.signal(false);
  let grow = cx.animate(move || if pressed.get() { 1.2 } else { 1.0 }, move || t.bouncy());
  let p = move || t.pal.get();
  let slider = Slider::new(level)
    .range(0.0, 100.0)
    .step(1.0)
    .wheel_step(5.0)
    .dragging(pressed)
    .transition(move || t.snap())
    .style(move || {
      Style::new()
        .height(8.0)
        .radius(4.0)
        .grow(1.0)
        .background(p().track)
        .transition(t.canim())
    })
    .fill_style(move || {
      Style::new()
        .radius(4.0)
        .background(if dim() { p().comment } else { p().blue })
        .transition(t.canim())
    })
    .handle_style(move || {
      Style::new()
        .width(20.0)
        .height(20.0)
        .radius(10.0)
        .background(p().fg_bright)
        .scale(grow.get())
    });
  (slider, current)
}

/// Glyph | slider | value, laid out like the mockup's .sl grid (24px 1fr 46px,
/// 12 px gaps). The glyph can be clickable (volume: mute).
pub fn slider_row(
  cx: &Cx,
  code: impl Fn() -> u32 + 'static,
  slider: ValueSlider,
  on_glyph: Option<Rc<dyn Fn(&Cx)>>,
) -> Row {
  let t = Theme::get(cx);
  let p = move || t.pal.get();
  let dim = slider.dim.clone();
  let (hovered, held) = (cx.signal(false), cx.signal(false));
  let clickable = on_glyph.is_some();
  let scale = cx.animate(move || if held.get() { 0.85 } else { 1.0 }, move || t.bouncy());
  let icon = Row::new()
    .style(move || Style::new().scale(scale.get()))
    .child(glyph(cx, code, 19.0, move || {
      if dim() {
        p().comment
      } else if clickable && hovered.get() {
        p().fg_bright
      } else {
        p().fg
      }
    }));
  let mut area = Button::new(Row::new())
    .style(Style::new().left(-4.0).top(-4.0).right(-4.0).bottom(-4.0))
    .enabled(clickable)
    .hovered(hovered)
    .pressed(held);
  if let Some(on_glyph) = on_glyph {
    area = area.on_click(move |cx| on_glyph(cx));
  }
  let (slider, current) = value_slider(cx, slider);
  Row::new()
    .gap(12)
    .align(Align::Center)
    .style(Style::new().height(22.0))
    .child(
      Stack::new()
        .style(Style::new().width(24.0).height(22.0))
        .child(Row::new().align(Align::Center).justify(Justify::Center).child(icon))
        .child(area),
    )
    .child(slider)
    .child(boxed(
      22.0,
      label(
        move || format!("{}%", current.get().round()),
        move || text_style(t, 13.0, p().muted).width(46.0).text_align(TextAlign::End),
      ),
    ))
}
