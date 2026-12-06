//! While a panel is open: a transparent full-screen surface that catches clicks
//! outside it and closes it (sway has no focus-grab protocol), dims the whole
//! screen behind the launcher, and draws the panels' shadows (unblurred, so
//! they stay soft). Panels sit on the overlay layer, this on the top layer.
//! Clicks are caught everywhere behind the launcher, else only below the bar so
//! the islands stay clickable, and not at all while a panel is closing.

use crabshell::prelude::*;

use crate::components::{Panels, ShadowLook, panel_shadow, screen_size};
use crate::theme::{self, Theme};
use crate::ui::{Panel, Ui};

pub fn catcher(cx: &Cx, output: &Output, panels: Panels) {
  let (t, ui) = (Theme::get(cx), Ui::get(cx));
  let scrim = cx.animate(
    move || {
      if ui.is_open(Panel::Launcher) || ui.is_open(Panel::Switcher) || ui.is_open(Panel::Picker) {
        1.0
      } else {
        0.0
      }
    },
    move || t.ease(220),
  );
  let visible = move || !ui.is_open(Panel::None) || panels.animating() || scrim.get() > 0.01;
  let size = screen_size(cx, output);
  let output = output.clone();
  cx.lazy_window(visible, move |_| {
    let output = &output;
    let zone = theme::BAR_ZONE as f32;
    // shadows, kept below the bar so they don't darken the islands
    let shadows = [Panel::Dash, Panel::Cc, Panel::Notifs, Panel::Launcher]
      .into_iter()
      .fold(
        Row::new().style(move || {
          Style::new()
            .left(0.0)
            .top(zone)
            .width(size.get().0)
            .height(size.get().1 - zone)
            .clip(true)
        }),
        |row, name| {
          let glass = move || panels.glass.with(|all| all.get(&name).copied());
          row.child(panel_shadow(
            t,
            move || {
              glass()
                .filter(|(r, p)| *p > 0.002 && r.height > 2.0)
                .map(|(r, _)| Rect::new(r.x, r.y - zone, r.width, r.height))
            },
            ShadowLook {
              radius: theme::PANEL_RADIUS,
              blur: 32.0,
              offset_y: 10.0,
              dark_alpha: 0.5,
              light_alpha: 0.22,
            },
            move || glass().map_or(0.0, |(_, p)| (p * 1.5).min(1.0)),
          ))
        },
      );
    PanelWindow::new(output)
      .anchors(Edge::Top | Edge::Bottom | Edge::Left | Edge::Right)
      .exclusive_zone(-1)
      .layer(Layer::Top)
      .namespace("rime-catcher")
      .mask(move || match ui.open.get() {
        Panel::None => Some(Region::empty()),
        Panel::Launcher | Panel::Switcher | Panel::Picker => None,
        _ => Some(Region::rect(0, theme::BAR_ZONE, u32::MAX / 2, u32::MAX / 2)),
      })
      .child(
        Button::new(
          Stack::new()
            .style(move || Style::new().width(size.get().0).height(size.get().1))
            .child(Row::new().style(move || Style::new().background(t.pal.get().scrim).opacity(scrim.get())))
            .child(shadows),
        )
        .cursor(CursorShape::Default)
        .enabled(move || !ui.is_open(Panel::None))
        // rime closes on the press of any button
        .on_any_press(move |_, _| ui.close()),
      )
  });
}
