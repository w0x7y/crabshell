//! The current MPRIS player: art, title, artist · album, progress and
//! controls. A quiet "Nothing playing" at the same height otherwise.

use std::time::Duration;

use crabshell::prelude::*;

use super::card::{IconButton, dash_card, icon_button, paint};
use crate::components::{Shell, boxed, glyph, label, text_style};
use crate::services::Services;
use crate::services::media::mmss;
use crate::theme::{self, Theme};

const TNUM: &[FontFeature] = &[FontFeature::TABULAR_NUMBERS];
const ART_SIZE: f32 = 92.0;
const ART_MAX_TILT: f32 = 8.0;

/// Subtle 3D tilt `(rotate_x, rotate_y)` for the album art under the pointer,
/// returning `(0.0, 0.0)` when unhovered or in power saver.
fn art_tilt(hovered: bool, solid: bool, pointer: Option<Point>) -> (f32, f32) {
  if !hovered || solid {
    return (0.0, 0.0);
  }
  let Some(pt) = pointer else {
    return (0.0, 0.0);
  };
  let nx = ((pt.x / ART_SIZE) * 2.0 - 1.0).clamp(-1.0, 1.0);
  let ny = ((pt.y / ART_SIZE) * 2.0 - 1.0).clamp(-1.0, 1.0);
  (-ny * ART_MAX_TILT, nx * ART_MAX_TILT)
}

/// Album art stand-in: the mockup's .art, a soft conic blend of violet,
/// blue, cyan and pink with a highlight in the upper right.
fn art_tile(t: Theme) -> Stack {
  Stack::new()
    .style(Style::new().width(92.0).height(92.0))
    .child(Row::new().style(move || {
      let p = t.pal.get();
      // Qt's 250° counter-clockwise start is 200° clockwise from 12 o'clock
      let sweep = Gradient::sweep(200.0, p.violet, p.violet)
        .stop(0.25, p.blue)
        .stop(0.5, p.cyan)
        .stop(0.75, p.pink);
      Style::new().gradient(sweep.center(0.35, 0.65))
    }))
    .child(Row::new().style(move || {
      let p = t.pal.get();
      let glow = if p.dark { p.bright } else { p.mantle };
      Style::new().gradient(
        Gradient::radial(glow.with_alpha(0.35), glow.with_alpha(0.0))
          .center(0.7, 0.3)
          .radius(42.0),
      )
    }))
}

pub fn card(cx: &Cx, shell: Shell, order: u32, width: f32) -> Column {
  let (t, media) = (Theme::get(cx), Services::get(cx).media);
  let p = move || t.pal.get();
  let player = media.player;

  let position = cx
    .mpris()
    .position(move || player.with(|p| p.as_ref().map(|p| p.id.clone())));
  let length = move || player.with(|p| p.as_ref().and_then(|p| p.length)).unwrap_or_default();
  let progress = move || {
    let length = length().as_secs_f32();
    if length > 0.0 {
      (position.get().as_secs_f32() / length).clamp(0.0, 1.0)
    } else {
      0.0
    }
  };
  let shown_progress = cx.animate(progress, move || Transition::new(t.ms(900)).easing(Easing::Linear));
  let active = cx.animate(
    move || if media.active.get() { 1.0 } else { 0.0 },
    move || Transition::new(t.ms(220)).easing(Easing::Linear),
  );

  let art = media.art_path(cx);
  let art_status = cx.signal(ImageStatus::Empty);
  let art_fade = cx.animate(
    move || {
      if art_status.get() == ImageStatus::Ready {
        1.0
      } else {
        0.0
      }
    },
    move || Transition::new(t.ms(220)).easing(Easing::Linear),
  );
  let text_w = width - 2.0 * 14.0 - 108.0;
  let track = cx.signal(Rect::new(0.0, 0.0, 0.0, 0.0));
  let can = move |f: fn(&Player) -> bool| player.with(|p| p.as_ref().is_some_and(f));
  let side = IconButton {
    size: 36.0,
    radius: 10.0,
    glyph_size: 20.0,
    fg: paint(|p| p.fg),
    press_scale: 0.88,
    ..IconButton::default()
  };
  let play = IconButton {
    size: 44.0,
    radius: 12.0,
    glyph_size: 22.0,
    bg: paint(|p| p.blue),
    hover_bg: paint(|p| p.blue),
    fg: paint(|p| p.on_accent),
    hover_fg: paint(|p| p.on_accent),
    hover_scale: 1.06,
    press_scale: 0.88,
  };
  let art_hovered = cx.signal(false);
  let art_pointer = cx.signal(None::<Point>);
  let art_rx = cx.animate(
    move || art_tilt(art_hovered.get(), t.solid.get(), art_pointer.get()).0,
    move || Transition::new(t.ms(160)).easing(Easing::OutCubic),
  );
  let art_ry = cx.animate(
    move || art_tilt(art_hovered.get(), t.solid.get(), art_pointer.get()).1,
    move || Transition::new(t.ms(160)).easing(Easing::OutCubic),
  );
  let art_scale = cx.animate(
    move || if art_hovered.get() && !t.solid.get() { 1.03 } else { 1.0 },
    move || Transition::new(t.ms(160)).easing(Easing::OutCubic),
  );
  let playing = Row::new()
    .gap(16)
    .align(Align::Center)
    .visible(move || active.get() > 0.0)
    .style(move || Style::new().opacity(active.get()))
    .child(
      Button::new(
        Stack::new()
          .style(move || {
            let (rx, ry) = (art_rx.get(), art_ry.get());
            let mut style = Style::new()
              .width(ART_SIZE)
              .height(ART_SIZE)
              .radius(9.0)
              .clip(true)
              .scale(art_scale.get());
            if rx.abs() > 0.01 || ry.abs() > 0.01 {
              style = style.perspective(420.0).rotate_x(rx).rotate_y(ry);
            }
            style
          })
          .child(art_tile(t))
          .child(
            Image::new(move || art.get().unwrap_or_default())
              .width(ART_SIZE as u32)
              .height(ART_SIZE as u32)
              .fit(Fit::Cover)
              .status(art_status)
              .style(move || Style::new().opacity(art_fade.get())),
          ),
      )
      .cursor(CursorShape::Default)
      .hovered(art_hovered)
      .pointer_position(art_pointer),
    )
    .child(
      Column::new()
        .style(Style::new().width(text_w))
        .child(boxed(
          25.0,
          label(
            move || media.title(),
            move || text_style(t, 17.0, p().fg_bright).font(theme::font(17.0).weight(theme::DEMI_BOLD)),
          ),
        ))
        .child(boxed(
          19.0,
          label(
            move || {
              [media.artist(), media.album()]
                .into_iter()
                .filter(|s| !s.is_empty())
                .collect::<Vec<_>>()
                .join(" · ")
            },
            move || text_style(t, 13.0, p().muted),
          ),
        ))
        .child(Row::new().style(Style::new().height(12.0)))
        .child(
          Row::new()
            .geometry(track)
            .style(move || {
              Style::new()
                .height(5.0)
                .radius(2.5)
                .background(p().track)
                .transition(t.canim())
            })
            .child(Row::new().style(move || {
              Style::new()
                .height(5.0)
                .radius(2.5)
                .width(track.get().width * shown_progress.get())
                .background(p().blue)
                .transition(t.canim())
            })),
        )
        .child(Row::new().style(Style::new().height(6.0)))
        .child(
          Row::new()
            .align(Align::Center)
            .style(Style::new().height(17.0))
            .child(label(
              move || mmss(position.get().as_secs()),
              move || text_style(t, 12.0, p().comment).font(theme::font(12.0).features(TNUM)),
            ))
            .child(Spacer::new())
            .child(
              label(
                move || mmss(length().as_secs()),
                move || text_style(t, 12.0, p().comment).font(theme::font(12.0).features(TNUM)),
              )
              .visible(move || length() > Duration::ZERO),
            ),
        )
        .child(Row::new().style(Style::new().height(8.0)))
        .child(
          Row::new()
            .gap(10)
            .align(Align::Center)
            .justify(Justify::Center)
            .child(
              icon_button(cx, side.clone(), || 0xF04AE, move || can(|p| p.can_go_previous))
                .on_click(move |cx| media.previous(cx)),
            )
            .child(
              icon_button(
                cx,
                play,
                move || if media.playing.get() { 0xF03E4 } else { 0xF040A },
                || true,
              )
              .on_click(move |cx| media.toggle(cx)),
            )
            .child(
              icon_button(cx, side, || 0xF04AD, move || can(|p| p.can_go_next)).on_click(move |cx| media.next(cx)),
            ),
        ),
    );
  let nothing = Row::new()
    .gap(16)
    .align(Align::Center)
    .visible(move || active.get() < 1.0)
    .style(move || Style::new().opacity(1.0 - active.get()))
    .child(
      Row::new()
        .align(Align::Center)
        .justify(Justify::Center)
        .style(move || {
          Style::new()
            .width(92.0)
            .height(92.0)
            .radius(10.0)
            .background(p().card2)
            .transition(t.canim())
        })
        .child(glyph(cx, 0xF075B, 34.0, move || p().comment)),
    )
    .child(
      Column::new()
        .style(Style::new().width(text_w))
        .child(boxed(
          25.0,
          label("Nothing playing", move || {
            text_style(t, 17.0, p().muted).font(theme::font(17.0).weight(theme::DEMI_BOLD))
          }),
        ))
        .child(boxed(
          19.0,
          label("Music from any player shows up here.", move || {
            text_style(t, 13.0, p().comment)
          }),
        )),
    );
  let content = Stack::new()
    .style(Style::new().height(136.0))
    .child(Column::new().justify(Justify::Center).child(playing))
    .child(Column::new().justify(Justify::Center).child(nothing));
  dash_card(cx, shell, order, width, content)
}

#[cfg(test)]
mod tests {
  use super::*;

  #[test]
  fn art_tilt_clears_at_rest_and_clamps_on_hover() {
    assert_eq!(art_tilt(false, false, Some(Point::new(0.0, 0.0))), (0.0, 0.0));
    assert_eq!(art_tilt(true, true, Some(Point::new(0.0, 0.0))), (0.0, 0.0));
    assert_eq!(art_tilt(true, false, None), (0.0, 0.0));
    assert_eq!(art_tilt(true, false, Some(Point::new(46.0, 46.0))), (0.0, 0.0));
    assert_eq!(
      art_tilt(true, false, Some(Point::new(92.0, 0.0))),
      (ART_MAX_TILT, ART_MAX_TILT)
    );
    assert_eq!(
      art_tilt(true, false, Some(Point::new(-20.0, 200.0))),
      (-ART_MAX_TILT, -ART_MAX_TILT)
    );
  }
}
