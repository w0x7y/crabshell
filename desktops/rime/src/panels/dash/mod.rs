//! The dashboard: click the clock island (ui.open == Dash). Clock and
//! weather, calendar, media and system rings in a 1.12fr / 1fr grid (the
//! mockup's #dash), centered under the clock. Notifications have their own
//! panel (notif_center.rs).

mod calendar;
mod card;
mod media;
mod now;
mod system;

pub use card::{IconButton, icon_button, paint};

use crabshell::prelude::*;

use crate::components::{PanelShell, Panels};
use crate::ui::Panel;

const WIDTH: u32 = 780;

pub fn dashboard(cx: &Cx, output: &Output, panels: Panels) {
  PanelShell::new(Panel::Dash, WIDTH).build(cx, output, panels, move |cx, shell| {
    let gap = 12;
    let inner = WIDTH as f32 - 28.0;
    let col_a = ((inner - gap as f32) * 1.12 / 2.12).round();
    let col_b = inner - gap as f32 - col_a;
    Column::new()
      .gap(gap)
      .child(
        Row::new()
          .gap(gap)
          .child(now::card(cx, shell, 0, col_a))
          .child(calendar::card(cx, shell, 1, col_b)),
      )
      .child(
        Row::new()
          .gap(gap)
          .child(media::card(cx, shell, 2, col_a))
          .child(system::card(cx, shell, 3, col_b)),
      )
  });
}
