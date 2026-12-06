//! Now playing: the live glyphs at rest and the media page.

use crate::State;
use crate::theme::*;
use crabshell::prelude::*;
use std::time::Duration;

/// What the resting island shows about the world: the player, its art and
/// a color from it, the output's level while music plays, and whether a
/// microphone or the screen is being recorded.
#[derive(Clone, Copy)]
pub struct Live {
  pub player: Memo<Option<Player>>,
  pub playing: Memo<bool>,
  pub art: ReadSignal<Option<std::path::PathBuf>>,
  pub accent: Memo<Color>,
  /// The output's spectrum, low bands first, while music plays.
  pub bands: ReadSignal<Vec<f32>>,
  pub mic: Memo<bool>,
  pub rec: Memo<bool>,
}

impl Live {
  pub fn new(cx: &Cx) -> Live {
    let players = cx.mpris().players();
    let player = cx.memo(move || {
      players.with(|all| {
        all
          .iter()
          .find(|p| p.status == PlaybackStatus::Playing)
          .or(all.first())
          .cloned()
      })
    });
    let playing = cx.memo(move || {
      player.with(|p| {
        p.as_ref()
          .is_some_and(|p| p.status == PlaybackStatus::Playing)
      })
    });
    let art = cx.cover_art(move || {
      player.with(|p| p.as_ref().map(|p| p.art_url.clone()).unwrap_or_default())
    });
    let colors = cx.quantize_colors(move || art.get().unwrap_or_default(), 3);
    let accent = cx.memo(move || colors.with(|all| vivid(all)));

    // The output's spectrum drives the waveform, only while something plays.
    let sink = cx.audio().default_sink();
    let bands = cx.audio().spectrum(
      move || {
        if playing.get() {
          sink.with(|s| s.as_ref().map(|s| PeakTarget::Sink(s.name.clone())))
        } else {
          None
        }
      },
      BANDS,
    );

    let pw = cx.pipewire();
    let (sources, casts) = (pw.sources_in_use(), pw.screencasts());
    let mic = cx.memo(move || sources.with(|s| !s.is_empty()));
    let rec = cx.memo(move || casts.with(|c| !c.is_empty()));
    Live {
      player,
      playing,
      art,
      accent,
      bands,
      mic,
      rec,
    }
  }
}

/// The most colorful of a picture's main colors, lifted so it reads on black.
pub fn vivid(colors: &[Color]) -> Color {
  let score = |c: &Color| {
    let (r, g, b) = (c.r as f32 / 255.0, c.g as f32 / 255.0, c.b as f32 / 255.0);
    let max = r.max(g).max(b);
    let min = r.min(g).min(b);
    (max - min) * (0.4 + max)
  };
  let best = colors
    .iter()
    .copied()
    .max_by(|a, b| score(a).total_cmp(&score(b)));
  match best {
    Some(c) if score(&c) > 0.12 => {
      let max = c.r.max(c.g).max(c.b) as f32 / 255.0;
      if max < 0.75 { c.lighter(0.75 - max) } else { c }
    }
    _ => TEXT,
  }
}

/// The track's cover as a small rounded square, or a note without one.
pub fn cover_dot(live: Live, size: f32) -> Stack {
  Stack::new()
    .visible(move || live.playing.get())
    .style(
      Style::new()
        .width(size)
        .height(size)
        .radius(size * 0.3)
        .background(FILL2)
        .clip(true),
    )
    .child(
      Row::new()
        .align(Align::Center)
        .justify(Justify::Center)
        .child(Text::glyph("music-note-fill").style(move || {
          Style::new()
            .font(Font::new(SYMBOLS, size * 0.55))
            .color(live.accent.get())
        })),
    )
    .child(
      Image::new(move || live.art.get().unwrap_or_default())
        .width(size as u32)
        .height(size as u32)
        .fit(Fit::Cover)
        .visible(move || live.art.with(Option::is_some)),
    )
}

/// Spectrum bands the waveforms draw from, low to high.
const BANDS: usize = 5;

/// Bars that follow the output's spectrum, tinted with the art's color. With
/// fewer bars than bands, the highest bands are left out.
pub fn waveform(live: Live, bars: usize, bar_w: f32, max_h: f32) -> Row {
  (0..bars.min(BANDS)).fold(Row::new().gap(2).align(Align::Center), |row, k| {
    row.child(Row::new().style(move || {
      let level = live.bands.with(|b| b.get(k).copied().unwrap_or(0.0));
      Style::new()
        .width(bar_w)
        .height((3.0 + (max_h - 3.0) * level.clamp(0.0, 1.0)).round())
        .radius(bar_w / 2.0)
        .background(live.accent.get())
    }))
  })
}

fn clock_text(d: Duration) -> String {
  let s = d.as_secs();
  format!("{}:{:02}", s / 60, s % 60)
}

pub fn view(cx: &Cx, s: State, live: Live) -> Column {
  // Position ticks only while this page shows.
  let at = cx.mpris().position(move || {
    let id = live.player.with(|p| p.as_ref().map(|p| p.id.clone()));
    id.filter(|_| s.showing(crate::View::Media))
  });
  let progress = cx.memo(move || {
    (
      at.get(),
      live.player.with(|p| p.as_ref().and_then(|p| p.length)),
    )
  });
  let has = move || live.player.with(Option::is_some);
  let id = move || {
    live
      .player
      .with_untracked(|p| p.as_ref().map(|p| p.id.clone()))
  };
  const W: f32 = 600.0;

  let art = Stack::new()
    .style(
      Style::new()
        .width(68.0)
        .height(68.0)
        .radius(13.0)
        .background(FILL2)
        .clip(true),
    )
    .child(
      Row::new()
        .align(Align::Center)
        .justify(Justify::Center)
        .child(
          Text::glyph("music-note-fill")
            .style(Style::new().font(Font::new(SYMBOLS, 28.0)).color(TEXT3)),
        ),
    )
    .child(
      Image::new(move || live.art.get().unwrap_or_default())
        .width(68)
        .height(68)
        .fit(Fit::Cover)
        .visible(move || live.art.with(Option::is_some)),
    );
  let title = Column::new()
    .gap(4)
    .style(Style::new().grow(1.0).shrink(1.0).min_width(0.0))
    .justify(Justify::Center)
    .child(
      Text::new(move || {
        live
          .player
          .with(|p| p.as_ref().map(|p| p.title.clone()).unwrap_or_default())
      })
      .ellipsis(true)
      .style(Style::new().font(text(16.0, 600))),
    )
    .child(
      Text::new(move || {
        live.player.with(|p| {
          p.as_ref()
            .map(|p| {
              let artists = p.artists.join(", ");
              if p.album.is_empty() {
                artists
              } else {
                format!("{artists} — {}", p.album)
              }
            })
            .unwrap_or_default()
        })
      })
      .ellipsis(true)
      .style(SECONDARY.font(text(13.0, 500))),
    )
    .child(
      Text::new(move || {
        live
          .player
          .with(|p| p.as_ref().map(|p| p.identity.clone()).unwrap_or_default())
      })
      .ellipsis(true)
      .style(CAPTION.color(TEXT3)),
    );

  let bar = Stack::new()
    .style(
      Style::new()
        .width(W)
        .height(5.0)
        .radius(2.5)
        .background(FILL2)
        .clip(true),
    )
    .child(Row::new().style(move || {
      let (at, len) = progress.get();
      let f = len.map_or(0.0, |l| at.as_secs_f32() / l.as_secs_f32().max(1.0));
      Style::new()
        .left(0.0)
        .top(0.0)
        .height(5.0)
        .width((W * f.clamp(0.0, 1.0)).round())
        .background(TEXT)
    }));
  let times = Row::new()
    .child(Text::new(move || clock_text(progress.get().0)).style(CAPTION.font(digits(11.0, 500))))
    .child(Spacer::new())
    .child(
      Text::new(move || {
        let (at, len) = progress.get();
        len
          .map(|l| format!("-{}", clock_text(l.saturating_sub(at))))
          .unwrap_or_default()
      })
      .style(CAPTION.font(digits(11.0, 500))),
    );

  let control = |code: &'static str, size: f32, name: &'static str, act: fn(&Cx, &str)| {
    Button::new(Text::glyph(code).style(Style::new().font(Font::new(SYMBOLS, size))))
      .accessible_name(name)
      .style(
        Style::new()
          .width(size + 22.0)
          .height(size + 22.0)
          .radius((size + 22.0) / 2.0)
          .color(TEXT)
          .transition(Transition::new(120)),
      )
      .hover_style(Style::new().background(FILL))
      .pressed_style(Style::new().background(FILL2).scale(0.92))
      .on_click(move |cx| {
        if let Some(id) = id() {
          act(cx, &id);
        }
      })
  };
  let play = Button::new(
    Text::glyph(move || {
      if live.playing.get() {
        "pause-fill"
      } else {
        "play-fill"
      }
      .to_string()
    })
    .style(Style::new().font(Font::new(SYMBOLS, 30.0))),
  )
  .accessible_name("Play or pause")
  .style(
    Style::new()
      .width(54.0)
      .height(54.0)
      .radius(27.0)
      .color(TEXT)
      .transition(Transition::new(120)),
  )
  .hover_style(Style::new().background(FILL))
  .pressed_style(Style::new().background(FILL2).scale(0.92))
  .on_click(move |cx| {
    if let Some(id) = id() {
      cx.mpris().play_pause(&id);
    }
  });

  let playing = Column::new()
    .gap(14)
    .visible(has)
    .child(
      Row::new()
        .gap(14)
        .align(Align::Center)
        .child(art)
        .child(title)
        .child(waveform(live, 5, 3.0, 22.0)),
    )
    .child(
      Column::new()
        .gap(14)
        .child(Column::new().gap(6).child(bar).child(times))
        .child(
          // As tall as the play glyph: the buttons' round hover
          // fills spill past it, so the glyphs set the padding.
          Row::new()
            .gap(28)
            .align(Align::Center)
            .justify(Justify::Center)
            .style(Style::new().height(30.0))
            .child(control("skip-back-fill", 22.0, "Previous", |cx, id| {
              cx.mpris().previous(id)
            }))
            .child(play)
            .child(control("skip-forward-fill", 22.0, "Next", |cx, id| {
              cx.mpris().next(id)
            })),
        ),
    );

  Column::new().child(playing).child(
    Column::new()
      .gap(10)
      .align(Align::Center)
      .justify(Justify::Center)
      .style(Style::new().height(120.0))
      .visible(move || !has())
      .child(
        Text::glyph("headphones-fill")
          .style(Style::new().font(Font::new(SYMBOLS, 30.0)).color(TEXT3)),
      )
      .child(Text::new("Nothing playing").style(SECONDARY.font(text(14.0, 500)))),
  )
}

#[cfg(test)]
mod tests {
  use super::*;

  #[test]
  fn picks_a_vivid_readable_accent() {
    let gray = Color::rgb(120, 120, 120);
    let teal = Color::rgb(20, 140, 150);
    let a = vivid(&[gray, teal]);
    assert!(a.g > a.r && a.b > a.r, "keeps the teal hue");
    assert!(a.r.max(a.g).max(a.b) >= 180, "lifted to read on black");
    assert_eq!(vivid(&[gray]), TEXT, "no color in a gray picture");
    assert_eq!(vivid(&[]), TEXT);
  }

  #[test]
  fn formats_times() {
    assert_eq!(clock_text(Duration::from_secs(71)), "1:11");
    assert_eq!(clock_text(Duration::from_secs(5)), "0:05");
  }
}
