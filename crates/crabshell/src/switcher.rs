//! `cx.window_switcher()`: the Alt+Tab model, so a config only draws the
//! tiles.

use crabshell_reactive::{Memo, Signal, untrack};
use crabshell_ui::{Cx, Key, KeyEvent};
use crabshell_wayland::Toplevel;

use crate::shell::Toplevels;

/// The functions `crabshell ipc switcher <function>` takes.
pub(crate) const COMMANDS: [&str; 5] = ["next", "prev", "toggle", "accept", "close"];

/// An Alt+Tab window switcher's state, from
/// [`cx.window_switcher()`](crate::ShellExt::window_switcher): whether it is
/// open, the windows it offers and the one picked. It is `Copy`, so
/// closures capture it as they do a signal.
#[derive(Clone, Copy)]
pub struct WindowSwitcher {
  open: Signal<bool>,
  /// The ids `recent()` gave as it opened.
  order: Signal<Vec<u64>>,
  windows: Memo<Vec<Toplevel>>,
  picked: Signal<Option<u64>>,
  /// Whether `step` took the order for this opening.
  taken: Signal<bool>,
  toplevels: Toplevels,
}

impl WindowSwitcher {
  /// A closed switcher over `toplevels`, living as long as `cx`.
  pub(crate) fn new(cx: &Cx, toplevels: Toplevels) -> WindowSwitcher {
    let list = toplevels.list();
    let order = cx.signal(Vec::new());
    let windows = cx.memo(move || {
      order.with(|order| {
        list.with(|list| {
          let listed = order
            .iter()
            .filter_map(|id| list.iter().find(|t| t.id == *id));
          listed.cloned().collect()
        })
      })
    });
    let switcher = WindowSwitcher {
      open: cx.signal(false),
      order,
      windows,
      picked: cx.signal(None),
      taken: cx.signal(false),
      toplevels,
    };
    // A set notifies even with the value it has; the memo passes only a
    // change on.
    let opened = cx.memo(move || switcher.open.get());
    cx.effect(move || {
      if opened.get() {
        untrack(|| switcher.opened());
      }
    });
    cx.effect(move || {
      let live: Vec<u64> = windows.with(|windows| windows.iter().map(|t| t.id).collect());
      untrack(|| switcher.pruned(&live));
    });
    switcher
  }

  /// Whether it is open: pass it to `cx.popover`, which shows the
  /// switcher's panels while it is `true` and writes `false` on Escape.
  /// Setting it `true` opens the switcher as `toggle` does.
  pub fn open(&self) -> Signal<bool> {
    self.open
  }

  /// The windows it offers, most recently focused first, as
  /// [`Toplevels::recent`] ordered them when it opened. The order stays
  /// while it is open, but a window that closes leaves and a new title
  /// shows. It keeps the last windows after a close, so a popover moving
  /// out still draws them.
  pub fn windows(&self) -> Memo<Vec<Toplevel>> {
    self.windows
  }

  /// The id of the picked window. Stepping writes it, and so may a tile
  /// under the pointer or a click before [`accept`](Self::accept).
  pub fn picked(&self) -> Signal<Option<u64>> {
    self.picked
  }

  /// Opened, moves the pick `by` windows, around the ends. Closed, opens
  /// with the windows in focus order and picks the one `by` places from
  /// the focused one: 1, the window focused before it, as Alt+Tab does,
  /// and -1 the least recently focused. With no window, it stays closed.
  pub fn step(&self, by: isize) {
    if !self.open.get_untracked() {
      if self.take(by) {
        self.taken.set(true);
        self.open.set(true);
      }
      return;
    }
    let live = self.live();
    if live.is_empty() {
      return;
    }
    let picked = self.picked.get_untracked();
    let at = picked.and_then(|id| live.iter().position(|window| *window == id));
    let next = (at.unwrap_or(0) as isize + by).rem_euclid(live.len() as isize);
    self.picked.set(Some(live[next as usize]));
  }

  /// Closes the switcher and focuses the picked window with
  /// [`Toplevels::activate`], which waits until the switcher's window
  /// lets go of the keyboard. Gives the window's id, or `None` when it
  /// was closed or nothing was picked.
  pub fn accept(&self) -> Option<u64> {
    if self.open.try_get() != Some(true) {
      return None;
    }
    self.open.set(false);
    let id = self.picked.get_untracked()?;
    self.toplevels.activate(id);
    Some(id)
  }

  /// Closes the switcher without focusing anything, as Escape does.
  pub fn cancel(&self) {
    if self.open.try_get() == Some(true) {
      self.open.set(false);
    }
  }

  /// Handles a key pressed in the switcher's window while it is open, for
  /// its `on_key`: Enter accepts, Escape cancels, Tab and the Right and
  /// Down arrows step to the next window, Shift+Tab and the Left and Up
  /// arrows to the one before. Gives whether it used the key, so another
  /// key goes on; closed, it uses none.
  pub fn key(&self, event: &KeyEvent) -> bool {
    if untrack(|| self.open.try_get()) != Some(true) {
      return false;
    }
    match event.key {
      Key::Enter => {
        self.accept();
      }
      Key::Escape => self.cancel(),
      Key::Tab if event.modifiers.shift => self.step(-1),
      Key::Tab | Key::Right | Key::Down => self.step(1),
      Key::Left | Key::Up => self.step(-1),
      _ => return false,
    }
    true
  }

  /// Runs `crabshell ipc switcher <function>`.
  pub(crate) fn command(&self, function: &str) -> Result<String, String> {
    match function {
      "next" => self.step(1),
      "prev" => self.step(-1),
      "toggle" if self.open.get_untracked() => self.cancel(),
      "toggle" => self.step(1),
      "accept" => {
        self.accept();
      }
      "close" => self.cancel(),
      other => return Err(format!("no switcher function {other:?}")),
    }
    Ok(String::new())
  }

  /// A key let go in any of the shell's windows: Alt accepts, as the end
  /// of an Alt+Tab.
  pub(crate) fn key_released(&self, event: &KeyEvent) {
    if event.key == Key::Alt {
      self.accept();
    }
  }

  /// Takes the focus order and picks the window `by` places along it.
  /// `false` when there is none.
  fn take(&self, by: isize) -> bool {
    let order = self.toplevels.recent().get_untracked();
    if order.is_empty() {
      return false;
    }
    let at = by.rem_euclid(order.len() as isize) as usize;
    self.picked.set(Some(order[at]));
    self.order.set(order);
    true
  }

  /// It just opened: unless `step` took the order, take it now.
  fn opened(&self) {
    if self.taken.get() {
      self.taken.set(false);
    } else if !self.take(1) {
      self.open.set(false);
    }
  }

  /// The windows shown changed to `live`: while open, a picked window
  /// that left gives the pick to the next one in the order, else the
  /// last, and no window left closes it.
  fn pruned(&self, live: &[u64]) {
    if !self.open.get() {
      return;
    }
    if live.is_empty() {
      return self.open.set(false);
    }
    let Some(picked) = self.picked.get().filter(|id| !live.contains(id)) else {
      return;
    };
    let after = self.order.with(|order| {
      let at = order.iter().position(|id| *id == picked)?;
      order[at..].iter().copied().find(|id| live.contains(id))
    });
    self.picked.set(after.or(live.last().copied()));
  }

  /// The ids in the order still listed, read now rather than from the
  /// memo, which a flush hasn't caught up yet after a `step` that opened.
  fn live(&self) -> Vec<u64> {
    let list = self.toplevels.list();
    self.order.with_untracked(|order| {
      list.with_untracked(|list| {
        let listed = order.iter().filter(|id| list.iter().any(|t| t.id == **id));
        listed.copied().collect()
      })
    })
  }
}
