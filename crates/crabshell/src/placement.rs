//! What `cx.toplevels()` adds to the compositor's window list from its
//! IPC: each window's workspace and rectangle, and the focus order.

use crabshell_reactive::ReadSignal;
use crabshell_services::{HyprlandToplevel, ServicesExt, SwayWindow};
use crabshell_ui::{Cx, Rect};
use crabshell_wayland::Toplevel;

/// Where the windows' placement comes from.
#[derive(Clone, Copy)]
pub(crate) enum Placement {
  Hyprland(ReadSignal<Vec<HyprlandToplevel>>),
  Sway(ReadSignal<Vec<SwayWindow>>),
  /// niri, or a compositor without IPC the shell knows.
  Unknown,
}

impl Placement {
  /// The compositor's IPC, told apart by the variables each sets, as
  /// `cx.desktop_visible` tells them.
  pub(crate) fn new(cx: &Cx) -> Placement {
    let set = |name: &str| std::env::var_os(name).is_some_and(|value| !value.is_empty());
    if set("HYPRLAND_INSTANCE_SIGNATURE") {
      Placement::Hyprland(cx.hyprland().toplevels())
    } else if set("NIRI_SOCKET") {
      // shortcut: niri's IPC has no window rectangles here; pair its
      // windows by app id and title, as Sway's are, if a config needs them.
      Placement::Unknown
    } else if set("SWAYSOCK") {
      Placement::Sway(cx.sway().windows())
    } else {
      Placement::Unknown
    }
  }

  /// `list` with each window's workspace and rectangle, and every listed
  /// id, the most recently focused first: those in `focused`, then the
  /// rest by Hyprland's focus history, or in list order elsewhere.
  /// `previous` is the last list this gave.
  pub(crate) fn apply(
    self,
    list: &[Toplevel],
    focused: &[u64],
    previous: &[Toplevel],
  ) -> (Vec<Toplevel>, Vec<u64>) {
    let mut list = list.to_vec();
    let history = match self {
      Placement::Hyprland(windows) => windows.with(|windows| hyprland(&mut list, windows)),
      Placement::Sway(windows) => {
        windows.with(|windows| sway(&mut list, windows, previous));
        Vec::new()
      }
      Placement::Unknown => Vec::new(),
    };
    let recent = recent(&list, focused, &history);
    (list, recent)
  }
}

/// Fills each toplevel's workspace, rectangle and `hidden` from Hyprland's
/// window of the same address. Each one's place in Hyprland's focus
/// history.
fn hyprland(list: &mut [Toplevel], windows: &[HyprlandToplevel]) -> Vec<Option<u32>> {
  let history = list.iter_mut().map(|toplevel| {
    let address = toplevel.hyprland_address.as_ref()?;
    let window = windows.iter().find(|window| window.address == *address)?;
    toplevel.workspace = Some(window.workspace.clone());
    toplevel.rect = window
      .at
      .zip(window.size)
      .map(|([x, y], [width, height])| Rect::new(x as f32, y as f32, width as f32, height as f32));
    toplevel.hidden = window.hidden;
    window.focus_history_id
  });
  history.collect()
}

/// Fills each toplevel's workspace, rectangle and `hidden`, being in the
/// scratchpad, from Sway's window of the same app id and title, pairing
/// equal ones in order, since the two share no identifier. One with none
/// keeps its place in `previous`, as a new title reaches the list before
/// Sway's tree has it.
fn sway(list: &mut [Toplevel], windows: &[SwayWindow], previous: &[Toplevel]) {
  let mut taken = vec![false; windows.len()];
  for toplevel in list {
    let found = windows.iter().enumerate().position(|(index, window)| {
      !taken[index] && window.app_id == toplevel.app_id && window.title == toplevel.title
    });
    if let Some(index) = found {
      taken[index] = true;
      toplevel.workspace = Some(windows[index].workspace.clone());
      toplevel.rect = Some(windows[index].rect);
      toplevel.hidden = windows[index].workspace == "__i3_scratch";
    } else if let Some(was) = previous.iter().find(|was| was.id == toplevel.id) {
      toplevel.workspace = was.workspace.clone();
      toplevel.rect = was.rect;
      toplevel.hidden = was.hidden;
    }
  }
}

/// Every id in `list`: `focused` first, then the rest by `history`, each
/// one's place in Hyprland's, and in list order among those it doesn't
/// rank.
fn recent(list: &[Toplevel], focused: &[u64], history: &[Option<u32>]) -> Vec<u64> {
  let mut rest: Vec<(u32, u64)> = list
    .iter()
    .enumerate()
    .filter(|(_, toplevel)| !focused.contains(&toplevel.id))
    .map(|(index, toplevel)| {
      let place = history.get(index).copied().flatten();
      (place.unwrap_or(u32::MAX), toplevel.id)
    })
    .collect();
  // Stable, so equal places keep list order.
  rest.sort_by_key(|(place, _)| *place);
  let rest = rest.into_iter().map(|(_, id)| id);
  focused.iter().copied().chain(rest).collect()
}
