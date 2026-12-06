//! The MPRIS player the shell shows: the one playing, else the last one that
//! played, else the first.

use crabshell::prelude::*;

#[derive(Clone, Copy)]
pub struct Media {
  pub player: Memo<Option<Player>>,
  pub active: Memo<bool>,
  pub playing: Memo<bool>,
}

impl Media {
  pub fn new(cx: &Cx) -> Media {
    let players = cx.mpris().players();
    let last_playing = cx.signal(None::<String>);
    let player = cx.memo(move || {
      players.with(|ps| {
        let playing = ps.iter().find(|p| p.status == PlaybackStatus::Playing);
        let last = last_playing.with(|id| ps.iter().find(|p| Some(&p.id) == id.as_ref()));
        playing.or(last).or(ps.first()).cloned()
      })
    });
    cx.effect(move || {
      if let Some(p) = player.get().filter(|p| p.status == PlaybackStatus::Playing)
        && last_playing.get_untracked().as_ref() != Some(&p.id)
      {
        last_playing.set(Some(p.id));
      }
    });
    Media {
      player,
      active: cx.memo(move || player.with(|p| p.as_ref().is_some_and(|p| !p.title.is_empty()))),
      playing: cx.memo(move || player.with(|p| p.as_ref().is_some_and(|p| p.status == PlaybackStatus::Playing))),
    }
  }

  pub fn title(self) -> String {
    self
      .player
      .with(|p| p.as_ref().map(|p| p.title.clone()).unwrap_or_default())
  }
  pub fn artist(self) -> String {
    self
      .player
      .with(|p| p.as_ref().map(|p| p.artists.join(", ")).unwrap_or_default())
  }
  pub fn album(self) -> String {
    self
      .player
      .with(|p| p.as_ref().map(|p| p.album.clone()).unwrap_or_default())
  }
  pub fn art(self) -> String {
    self
      .player
      .with(|p| p.as_ref().map(|p| p.art_url.clone()).unwrap_or_default())
  }
  /// The art as a file for an Image: file:// as it is, https downloaded.
  pub fn art_path(self, cx: &Cx) -> ReadSignal<Option<std::path::PathBuf>> {
    cx.cover_art(move || self.art())
  }
  fn id(self) -> Option<String> {
    self.player.with_untracked(|p| p.as_ref().map(|p| p.id.clone()))
  }
  pub fn toggle(self, cx: &Cx) {
    let can = self
      .player
      .with_untracked(|p| p.as_ref().is_some_and(|p| p.can_play || p.can_pause));
    if let (true, Some(id)) = (can, self.id()) {
      cx.mpris().play_pause(&id);
    }
  }
  pub fn next(self, cx: &Cx) {
    let can = self
      .player
      .with_untracked(|p| p.as_ref().is_some_and(|p| p.can_go_next));
    if let (true, Some(id)) = (can, self.id()) {
      cx.mpris().next(&id);
    }
  }
  pub fn previous(self, cx: &Cx) {
    let can = self
      .player
      .with_untracked(|p| p.as_ref().is_some_and(|p| p.can_go_previous));
    if let (true, Some(id)) = (can, self.id()) {
      cx.mpris().previous(&id);
    }
  }
}

pub fn mmss(s: u64) -> String {
  format!("{}:{:02}", s / 60, s % 60)
}
