//! The notification daemon (replaces mako). Every notification is kept as
//! history until dismissed; the popups are what the toast stack shows.

use std::time::Duration;

use crabshell::prelude::*;

use crate::ui::{Panel, Ui};

const MAX_POPUPS: usize = 3;

#[derive(Clone, Copy)]
pub struct Notifs {
  pub dnd: Signal<bool>,
  pub history: ReadSignal<Vec<Notification>>,
  pub popups: ReadSignal<Vec<Notification>>,
}

impl Notifs {
  pub fn new(cx: &Cx) -> Notifs {
    let server = cx.notifications();
    // a popup stays for the app's timeout if it set one, else 6 s; critical stays
    server.set_default_timeout(Duration::from_secs(6));
    server.set_body_markup(false);
    let dnd = cx.signal(false);
    let ui = Ui::get(cx);
    let quiet = server.clone();
    server.on_notification(move |n| {
      let silenced = dnd.get_untracked() && n.urgency != Urgency::Critical;
      // the open notification center lists it already
      if silenced || ui.open.get_untracked() == Panel::Notifs {
        quiet.hide_popup(n.id);
      }
    });
    let popups = server.popups();
    let trim = server.clone();
    cx.effect(move || {
      // newest first: the oldest beyond three leave the stack
      for n in popups.with(|all| all.iter().skip(MAX_POPUPS).map(|n| n.id).collect::<Vec<_>>()) {
        trim.hide_popup(n);
      }
    });
    Notifs {
      dnd,
      history: server.list(),
      popups,
    }
  }

  // md-bell F009A, md-bell_off F009B (dnd), md-bell_badge F116B (unread)
  pub fn glyph(self) -> u32 {
    if self.dnd.get() { 0xF009B } else { 0xF009A }
  }
}

/// Focuses the open window that sent `n`. Returns `true` if one was activated.
pub fn focus_app(cx: &Cx, n: &Notification) -> bool {
  let id = cx.notification_toplevel(n);
  if let Some(id) = id {
    cx.toplevels().activate(id);
  }
  id.is_some()
}
