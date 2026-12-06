//! The wallpaper: a still picture that crossfades when another is chosen.

pub mod catalog;

use catalog::ALL;
use crabshell::prelude::*;

/// The crossfade to a newly chosen wallpaper, in ms.
const CROSSFADE: u32 = 700;

pub fn window(cx: &Cx, o: &Output, chosen: Signal<usize>) -> PanelWindow {
  Wallpaper::from_source(move || Some(IconSource::Bytes(ALL[chosen.get()].jpeg)))
    .transition(ImageTransition::crossfade(
      Transition::new(CROSSFADE).easing(Easing::InOutCubic),
    ))
    .window(cx, o)
    .namespace("notch-island-wallpaper")
    .style(Style::new().background(Color::hex("#5b8fe6")))
}

/// The wallpaper on screen, an index into `ALL`. It is kept across
/// restarts in `cx.saved_state` by file name, so adding or reordering
/// wallpapers keeps the choice; a name not in the list falls back to the
/// first.
pub fn chosen(cx: &Cx) -> Signal<usize> {
  let saved = cx.saved_state("wallpaper-file", ALL[0].file.to_string());
  let chosen = cx.signal(saved.with_untracked(|f| catalog::by_file(f)));
  cx.effect(move || saved.set(ALL[chosen.get()].file.to_string()));
  cx.share_wallpaper_source(move || Some(IconSource::Bytes(ALL[chosen.get()].jpeg)));
  ipc(cx, chosen);
  chosen
}

fn ipc(cx: &Cx, chosen: Signal<usize>) {
  cx.ipc("wallpaper", "list", move |_| {
    Ok(
      ALL
        .iter()
        .map(|w| format!("{} ({} by {})", w.id, w.title, w.artist))
        .collect::<Vec<_>>()
        .join("\n"),
    )
  });
  cx.ipc("wallpaper", "set", move |args| {
    let i = args
      .first()
      .and_then(|a| catalog::find(a))
      .ok_or_else(|| format!("give one of: {}", ALL.map(|w| w.id).join(", ")))?;
    chosen.set(i);
    Ok(ALL[i].id.into())
  });
}
