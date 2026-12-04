//! `cx.desktop_visible`: whether anything covers the desktop on an output.

use std::rc::Rc;
use std::time::Duration;

use crabshell_reactive::{ReadSignal, untrack};
use crabshell_services::ServicesExt;
use crabshell_ui::Cx;

use crate::ShellExt;

/// How long without input counts as idle for `cx.desktop_visible`.
pub(crate) const IDLE: Duration = Duration::from_secs(300);

/// `true` while nothing covers: not `covered()`, not `idle` and not
/// `locked`. Its effect writes only a change, and wakes nothing itself.
pub(crate) fn visible(
  cx: &Cx,
  covered: Rc<dyn Fn() -> bool>,
  idle: ReadSignal<bool>,
  locked: ReadSignal<bool>,
) -> ReadSignal<bool> {
  let now = move || !locked.get() && !idle.get() && !covered();
  let shown = cx.signal(untrack(&now));
  cx.effect(move || {
    let now = now();
    if untrack(|| shown.get()) != now {
      shown.set(now);
    }
  });
  shown.read_only()
}

/// Whether a window covers `output`'s desktop, from the compositor's own
/// IPC when the shell runs under Hyprland, niri or Sway, told apart by
/// the variables each sets, and from wlr-foreign-toplevel-management
/// elsewhere. It reads signals, so a binding that calls it follows them.
pub(crate) fn covered(cx: &Cx, output: &str) -> Rc<dyn Fn() -> bool> {
  let output = output.to_owned();
  let set = |name: &str| std::env::var_os(name).is_some_and(|value| !value.is_empty());
  if set("HYPRLAND_INSTANCE_SIGNATURE") {
    let workspaces = cx.hyprland().workspaces();
    return Rc::new(move || {
      workspaces.with(|list| {
        let mut shown = list.iter().filter(|ws| ws.monitor == output && ws.active);
        shown.any(|ws| ws.windows > 0)
      })
    });
  }
  if set("NIRI_SOCKET") {
    let niri = cx.niri();
    let (workspaces, windows) = (niri.workspaces(), niri.windows());
    return Rc::new(move || {
      let shown = workspaces.with(|list| {
        let mut shown = list.iter().filter(|ws| ws.is_active);
        shown
          .find(|ws| ws.output.as_deref() == Some(&output))
          .map(|ws| ws.id)
      });
      shown.is_some_and(|id| windows.with(|list| list.iter().any(|w| w.workspace_id == Some(id))))
    });
  }
  if set("SWAYSOCK") {
    let sway = cx.sway();
    let (workspaces, occupied) = (sway.workspaces(), sway.occupied_workspaces());
    return Rc::new(move || {
      workspaces.with(|list| {
        let mut shown = list.iter().filter(|ws| ws.visible && ws.output == output);
        shown.any(|ws| occupied.with(|names| names.contains(&ws.name)))
      })
    });
  }
  // shortcut: a compositor that keeps a hidden workspace's windows on its
  // output counts them as covering it; give such a compositor's IPC a branch above.
  let toplevels = cx.toplevels().list();
  Rc::new(move || {
    toplevels.with(|list| {
      list
        .iter()
        .any(|window| !window.minimized && window.outputs.contains(&output))
    })
  })
}
