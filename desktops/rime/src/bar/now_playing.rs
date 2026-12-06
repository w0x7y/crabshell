//! Sits right of the workspaces island while a player has a track; it fades
//! and slides in. Hover reveals previous / play-pause / next; click the title
//! for the dashboard.

use crabshell::prelude::*;

use crate::components::{Grow, Island, glyph, text_style};
use crate::services::Services;
use crate::theme::{self, Theme};
use crate::ui::{Panel, Ui};

pub fn island(cx: &Cx, output: &Output, left_edge: impl Fn() -> i32 + 'static) -> Memo<Option<Rect>> {
  let (t, ui, media) = (Theme::get(cx), Ui::get(cx), Services::get(cx).media);
  Island::new(Grow::Left)
    .side(Edge::Left, left_edge)
    .shown(move || media.active.get())
    .padding(11.0)
    .spacing(8)
    .build(cx, output, move |cx, hovered| {
      // a still music note (animated bars would redraw 60 times a second for as
      // long as music plays); dimmed while paused
      let note = glyph(cx, 0xF075A, theme::GLYPH_SIZE, move || {
        let p = t.pal.get();
        if media.playing.get() { p.blue } else { p.comment }
      });
      let title = Button::new(
        Text::rich(move || {
          let mut spans = vec![Span::new(media.title()).bold()];
          let artist = media.artist();
          if !artist.is_empty() {
            spans.push(Span::new(format!(" · {artist}")));
          }
          spans
        })
        .elide(Elide::End)
        .style(move || text_style(t, theme::FONT_SIZE, t.pal.get().fg).max_width(240.0)),
      )
      .on_click(move |_| ui.toggle(Panel::Dash));

      let width = cx.animate(
        move || if hovered.get() { 3.0 * 24.0 + 2.0 * 2.0 } else { 0.0 },
        move || t.ease(280),
      );
      let fade = cx.animate(
        move || if hovered.get() { 1.0 } else { 0.0 },
        move || Transition::new(t.ms(180)).easing(Easing::Linear),
      );
      let controls = Row::new()
        .gap(2)
        .align(Align::Center)
        .style(move || Style::new().width(width.get()).clip(true).opacity(fade.get()))
        .child(control(cx, t, || 0xF04AE, move |cx| media.previous(cx)))
        .child(control(
          cx,
          t,
          move || if media.playing.get() { 0xF03E4 } else { 0xF040A },
          move |cx| media.toggle(cx),
        ))
        .child(control(cx, t, || 0xF04AD, move |cx| media.next(cx)));
      Row::new().child(note).child(title).child(controls)
    })
    .0
}

fn control(cx: &Cx, t: Theme, code: impl Fn() -> u32 + 'static, act: impl Fn(&Cx) + 'static) -> Button {
  let (hovered, held) = (cx.signal(false), cx.signal(false));
  let scale = cx.animate(move || if held.get() { 0.82 } else { 1.0 }, move || t.bouncy());
  Button::new(
    Row::new()
      .style(move || Style::new().scale(scale.get()))
      .child(glyph(cx, code, 15.0, move || t.pal.get().fg)),
  )
  .style(move || {
    let bg = if hovered.get() {
      t.pal.get().card2
    } else {
      Color::rgba(0, 0, 0, 0)
    };
    Style::new()
      .width(24.0)
      .height(24.0)
      .radius(7.0)
      .shrink(0.0)
      .background(bg)
  })
  .hovered(hovered)
  .pressed(held)
  .on_click(move |cx| act(cx))
}
