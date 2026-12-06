//! Logging off, standing by, restarting and shutting down, each after a "Shut Down"
//! dialog asks whether you are sure.

use crabshell::prelude::*;

use crate::theme::{self, UI};
use crate::{AT_ONCE, Ui, frame, icons};

#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Session {
  LogOff,
  StandBy,
  Restart,
  ShutDown,
}

impl Session {
  pub const ALL: [Session; 4] = [
    Session::LogOff,
    Session::StandBy,
    Session::Restart,
    Session::ShutDown,
  ];

  /// The menu's name for it; the dots say a dialog follows.
  pub fn label(self) -> &'static str {
    match self {
      Session::LogOff => "Log Off...",
      Session::StandBy => "Stand By...",
      Session::Restart => "Restart...",
      Session::ShutDown => "Shut Down...",
    }
  }

  fn question(self) -> &'static str {
    match self {
      Session::LogOff => "Are you sure you want to log off?",
      Session::StandBy => "Are you sure you want to put the computer on stand by?",
      Session::Restart => "Are you sure you want to restart the computer?",
      Session::ShutDown => "Are you sure you want to shut down the computer?",
    }
  }

  /// Stand by needs no lock of its own: the lock screen locks as the machine sleeps.
  fn run(self, cx: &Cx) {
    match self {
      Session::LogOff => cx.hyprland().exit(),
      Session::StandBy => cx.logind().suspend(),
      Session::Restart => cx.logind().reboot(),
      Session::ShutDown => cx.logind().power_off(),
    }
  }
}

pub fn setup(cx: &Cx, ui: Ui) {
  cx.popover(ui.confirm, AT_ONCE, move |cx, output| {
    dialog(cx, output, ui)
  });
}

fn dialog(cx: &Cx, output: &Output, ui: Ui) -> PanelWindow {
  let pal = move || ui.pal();
  let yes = move |cx: &Cx| {
    ui.confirm.set(false);
    ui.session.get_untracked().run(cx);
  };
  let close =
    frame::caption_button(cx, ui, "btn-close", "Close").on_click(move |_| ui.confirm.set(false));
  let body = Column::new()
    .gap(14)
    .padding(14, 14)
    .child(
      Row::new()
        .gap(14)
        .align(Align::Center)
        .child(icons::icon("power", 2))
        .child(Text::new(move || ui.session.get().question().to_string())),
    )
    .child(
      Row::new()
        .gap(6)
        .justify(Justify::Center)
        .child(theme::button(cx, pal, "Yes", true).on_click(yes))
        .child(theme::button(cx, pal, "No", false).on_click(move |_| ui.confirm.set(false))),
    );
  PanelWindow::new(output)
    .layer(Layer::Overlay)
    .fit_content(true)
    .namespace("retroism-95-shutdown")
    .on_key(move |cx, event| {
      let enter = event.key == Key::Enter;
      if enter {
        yes(cx);
      }
      enter
    })
    .style(move || Style::new().font(UI).color(pal().text))
    .child(frame::panel(
      ui,
      frame::title_bar("power", "Shut Down", ui, Row::new().child(close)),
      body,
    ))
}
