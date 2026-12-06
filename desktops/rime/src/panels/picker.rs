//! The wallpaper picker: crabshell's slanted `WallPicker`. Left/h and
//! Right/l browse, Enter or a click on a card applies and closes, Esc closes.

use crabshell::prelude::*;

use crate::services::Services;
use crate::theme::{Palette, Theme};
use crate::ui::{Panel, Ui};

/// Browse with the arrows or h/l only: no wheel, no a/d.
/// Colors and transitions are layered reactively from `Theme` in `slanted_style`.
const SLANTED: WallPickerStyle = WallPickerStyle {
  keys: WallPickerKeys {
    previous: &[Key::Left, Key::Character('h')],
    next: &[Key::Right, Key::Character('l')],
    ..WallPickerKeys::DEFAULT
  },
  wheel: false,
  ..WallPickerStyle::DEFAULT
};

fn slanted_style(pal: Palette, solid: bool, base: WallPickerStyle) -> WallPickerStyle {
  let ms = |d: u32| if solid { 0 } else { d };
  WallPickerStyle {
    backdrop: pal.base.with_alpha(if pal.dark { 0.35 } else { 0.25 }),
    placeholder: pal.base,
    dim: if pal.dark {
      Color::rgba(0, 0, 0, 140)
    } else {
      Color::rgba(24, 28, 35, 95)
    },
    border: if pal.dark {
      pal.bright.with_alpha(0.32)
    } else {
      pal.fg.with_alpha(0.35)
    },
    focused_border: pal.blue,
    scroll: Transition::new(ms(base.scroll.ms)).easing(base.scroll.easing),
    open: Transition::new(ms(base.open.ms)).easing(base.open.easing),
    close: Transition::new(ms(base.close.ms)).easing(base.close.easing),
    ..base
  }
}

pub fn picker(cx: &Cx, output: &Output) {
  let (t, ui, walls) = (Theme::get(cx), Ui::get(cx), Services::get(cx).walls);
  let list = walls.list;
  let index = cx.signal(0_usize);
  let shown = cx.memo(move || ui.is_open(Panel::Picker));

  // Start at the current wallpaper on open.
  cx.effect(move || {
    if shown.get() {
      let current = walls.current.get_untracked();
      index.set(list.with_untracked(|all| all.iter().position(|p| Some(p) == current.as_ref()).unwrap_or(0)));
    }
  });

  // Kept while it blooms out after closing.
  let alive = cx.signal(false);
  let output = output.clone();
  cx.lazy_window(
    move || shown.get() || alive.get(),
    move |cx| {
      let output = &output;
      WallPicker::new(output, move || list.get())
        .style(move || slanted_style(t.pal.get(), t.solid.get(), SLANTED))
        .open(move || shown.get())
        .shown(alive)
        .selected(index)
        // The picker sets `index` to a clicked card before this runs.
        .on_apply(move |_, _| {
          if let Some(path) = list.with_untracked(|all| all.get(index.get_untracked()).cloned()) {
            walls.set(path);
          }
          ui.close();
        })
        .on_close(move |_| ui.close())
        .window(cx)
        .namespace("rime-picker")
        // The only window whose look needs the GPU; the rest stay on the
        // CPU, so no GPU device is open while the picker is closed.
        .renderer(RenderBackend::Gpu)
    },
  );
}

#[cfg(test)]
mod tests {
  use super::*;

  #[test]
  fn slanted_style_tracks_palette_and_power_saver() {
    let dark_pal = Palette::new(true, false);
    let frost_pal = Palette::new(false, false);
    let dark = slanted_style(dark_pal, false, SLANTED);
    let frost = slanted_style(frost_pal, false, SLANTED);
    assert_eq!(dark.focused_border, dark_pal.blue);
    assert_eq!(frost.focused_border, frost_pal.blue);
    assert_ne!(dark.placeholder, frost.placeholder);
    assert!(dark.scroll.ms > 0 && dark.open.ms > 0 && dark.close.ms > 0);

    let saver = slanted_style(Palette::new(true, true), true, SLANTED);
    assert_eq!((saver.scroll.ms, saver.open.ms, saver.close.ms), (0, 0, 0));
  }
}
