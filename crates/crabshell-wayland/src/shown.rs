//! A panel's `visible` and `shown`: its layer surface goes while it is
//! hidden, and its `shown` signal follows what the compositor shows.

use crabshell_reactive::Signal;

use crate::platform::Platform;
use crate::windows::WindowId;

/// The `shown` signals the platform writes.
#[derive(Default)]
pub(crate) struct Shown {
  /// The windows whose `shown` was written `true`, while their surface
  /// lasts.
  on: Vec<(WindowId, Signal<bool>)>,
  /// Those whose surface went, with the sync after its destroy.
  going: Vec<(u64, Signal<bool>)>,
}

impl Platform {
  /// Drops the surface of each panel that wants none now, as its
  /// `visible` and `exit` say, with the popups it opened. The window
  /// stays, and gets a new surface when it wants one again.
  pub(crate) fn hide_panels(&mut self) {
    let mut index = 0;
    while index < self.windows.entries.len() {
      let entry = &self.windows.entries[index];
      if entry.opener.is_none() && entry.surface.is_some() && !entry.window.wants_surface() {
        let id = entry.id;
        // Its popups come later in the list.
        self.windows.remove_popups_of(id);
        let entry = &mut self.windows.entries[index];
        // Its pointer events stop with its surface.
        entry.window.pointer_leave();
        entry.window.unmapped();
        entry.surface = None;
        entry.output = None;
        tracing::debug!(?id, "a hidden panel's surface went");
      }
      index += 1;
    }
  }

  /// Window `id` had a frame shown: its `shown` turns `true`.
  pub(crate) fn frame_shown(&mut self, id: WindowId, signal: Option<Signal<bool>>) {
    let Some(signal) = signal else {
      return;
    };
    if self.shown.on.iter().any(|&(on, _)| on == id) {
      return;
    }
    self.shown.on.push((id, signal));
    if signal.try_with(|shown| !*shown) == Some(true) {
      signal.set(true);
    }
  }

  /// Sends a sync for each window shown whose surface went since the
  /// last call, so its `shown` turns false once the compositor handled
  /// the destroy. Call it after everything this iteration sends.
  pub(crate) fn sync_gone(&mut self) {
    let windows = &self.windows;
    let mut gone = Vec::new();
    self.shown.on.retain(|&(id, signal)| {
      let kept = windows.get(id).is_some_and(|entry| entry.surface.is_some());
      if !kept {
        gone.push(signal);
      }
      kept
    });
    for signal in gone {
      let ticket = self.sync();
      self.shown.going.push((ticket, signal));
    }
  }

  /// Writes `false` to the `shown` of each window whose surface's end
  /// the compositor answered. A surface made since comes after that
  /// answer, so its first frame writes `true` again.
  pub(crate) fn answer_gone(&mut self) {
    let done = self.syncs_done;
    self.shown.going.retain(|&(ticket, signal)| {
      if ticket > done {
        return true;
      }
      if signal.try_with(|shown| *shown) == Some(true) {
        signal.set(false);
      }
      false
    });
  }
}
