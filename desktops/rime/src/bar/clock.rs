//! "Mon 9 Nov  14:32"; click for the dashboard.

use crabshell::prelude::*;

use crate::components::{Grow, Island, label, text_style};
use crate::theme::{self, Theme};
use crate::ui::{Panel, Ui};

pub fn island(cx: &Cx, output: &Output) -> Memo<Option<Rect>> {
  let (t, ui) = (Theme::get(cx), Ui::get(cx));
  Island::new(Grow::Center)
    .spacing(9)
    .lit(move || ui.is_open(Panel::Dash))
    .on_click(move |_| ui.toggle(Panel::Dash))
    .build(cx, output, move |cx, _| {
      let clock = cx.clock(Precision::Minute);
      Row::new()
        .child(label(
          move || clock.get().strftime("%a %-d %b").to_string(),
          move || text_style(t, theme::FONT_SIZE, t.pal.get().muted),
        ))
        .child(label(
          move || clock.get().strftime("%H:%M").to_string(),
          move || {
            let font = theme::font(theme::FONT_SIZE).weight(theme::DEMI_BOLD);
            text_style(t, theme::FONT_SIZE, t.pal.get().fg_bright).font(font)
          },
        ))
    })
    .0
}
