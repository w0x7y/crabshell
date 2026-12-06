//! Zenities Pixel: a Crabshell recreation of the Zenities Hyprland rice's
//! desktop, set on a pixel-art wallpaper with a pixel font.

mod bar;
mod cc;
mod controls;
mod dialogs;
mod lock;
mod notifs;
mod osd;
mod panels;
mod pixel;
mod sys;
mod theme;
mod walls;

use controls::{PANELS, Shell};
use crabshell::prelude::*;

const FONT: &[u8] = include_bytes!("assets/DepartureMono-Regular.otf");

fn main() {
  crabshell::run(|cx| {
    cx.add_font(FONT);
    cx.set_text_hinting(TextHinting::Normal);
    let caffeine = cx.session_state("zenities caffeine", false);
    let wallpaper = cx.saved_state("zenities wallpaper", walls::WALLS[0].to_owned());
    let weather_location = cx.saved_state("weather_location", String::from("UNSET"));
    cx.share_wallpaper(move || walls::path(wallpaper.with(|w| walls::find(w))));
    cx.provide(Shell {
      panels: cx.popover_group(PANELS),
      caffeine,
      wallpaper,
      weather_location,
      dnd: cx.session_state("zenities dnd", false),
      locked: lock::setup(cx, wallpaper),
    });
    notifs::serve(cx);
    dialogs::host(cx);
    osd::setup(cx);
    // Recording starts with the first call, so copies before the
    // clipboard panel first opens are kept too.
    cx.clipboard().history();
    cx.per_output(move |cx, output| {
      vec![
        Wallpaper::new(move || walls::path(wallpaper.with(|w| walls::find(w))))
          // Blocks grow and shrink back instead of the default crossfade.
          .transition(ImageTransition::pixelate(
            Transition::new(480).easing(Easing::Linear),
          ))
          .window(cx, output),
        bar::bar(cx, output),
        notifs::toasts(cx, output),
      ]
    });
    panels::host(cx);
    controls::keybinds(cx);
  });
}
