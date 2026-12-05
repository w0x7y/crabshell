//! A panel's `visible` and `exit`, which give it a layer surface only
//! while visible or moving out, and `shown`, which says when it is on
//! screen; and [`linger`], the wait behind `exit` and `cx.popover`.

use std::cell::RefCell;
use std::rc::Rc;
use std::time::Duration;

use crabshell_reactive::{Memo, Signal, untrack};

use crate::cx::Cx;
use crate::prop::{IntoProp, Prop};
use crate::region::Region;
use crate::window::{KeyboardFocus, PanelWindow};

impl PanelWindow {
  /// Gives the window a surface only while `visible` is `true`, and for
  /// its [`exit`](Self::exit) after it turns false. Hidden, the window
  /// keeps its widgets, bindings and state, so it shows again as it was;
  /// build it with `cx.popover`, or its content with a container's
  /// `child_when`, to free them too.
  /// While it moves out it takes no keys and lets every click through.
  /// `true` by default.
  pub fn visible(mut self, visible: impl IntoProp<bool>) -> PanelWindow {
    self.visible = Some(visible.into_prop());
    self
  }

  /// How long the window stays after `visible` turns false, so its
  /// content can move out, reading the signal `visible` reads. 0, the
  /// default, hides it at once. Read as `visible` turns false; turning
  /// true again meanwhile keeps it.
  pub fn exit(mut self, exit: impl IntoProp<Duration>) -> PanelWindow {
    self.exit = Some(exit.into_prop());
    self
  }

  /// Writes `true` to `signal` once the compositor has shown the
  /// window's first frame, and `false` once its surface is gone and the
  /// compositor has handled that: after `visible` and its exit, or when
  /// the window is dropped, its output goes or the compositor closes it.
  /// An effect on it is the place for what waits until the window is off
  /// the screen, such as a screenshot. Give each window a signal of its
  /// own.
  pub fn shown(mut self, signal: Signal<bool>) -> PanelWindow {
    self.shown = Some(signal);
    self
  }
}

/// `true` while `on` is, and for `exit` more after it turns false, read
/// as it does; turning true again meanwhile keeps it `true`. The wait's
/// timer is freed once it ran, so nothing is left to wake.
#[doc(hidden)]
pub fn linger(
  cx: &Cx,
  on: impl FnMut() -> bool + 'static,
  exit: impl Fn() -> Duration + 'static,
) -> Memo<bool> {
  // A set notifies even with the value it has; the memo passes only a
  // change on.
  let on = cx.memo(on);
  let closing = cx.signal(false);
  let wait: Rc<RefCell<Option<Cx>>> = Rc::default();
  let parent = cx.clone();
  let mut was = false;
  cx.effect(move || {
    let now = on.get();
    if let Some(old) = wait.take() {
      old.owner().dispose();
    }
    if was && !now {
      let time = untrack(&exit);
      if !time.is_zero() {
        let scope = parent.child();
        let done = Rc::clone(&wait);
        scope.after(time, move || {
          closing.set(false);
          if let Some(scope) = done.take() {
            scope.owner().dispose();
          }
        });
        *wait.borrow_mut() = Some(scope);
        closing.set(true);
      }
    } else if now && untrack(|| closing.get()) {
      closing.set(false);
    }
    was = now;
  });
  cx.memo(move || on.get() || closing.get())
}

/// Turns `panel`'s `visible` and `exit` into whether it wants a surface,
/// with the memos made under `cx`, the window's context, and holds its
/// keys and clicks while it moves out.
pub(crate) fn mount(cx: &Cx, panel: &mut PanelWindow, path: &Rc<str>) {
  if panel.visible.is_none() && panel.exit.is_none() {
    return;
  }
  let visible = panel.visible.take().map(|visible| {
    let visible = visible.shared();
    cx.memo(move || visible()).named(format!("{path}.visible"))
  });
  // A panic shows it: a window that can't say is one the user built.
  let visible = move || visible.is_none_or(|visible| visible.try_get().unwrap_or(true));
  let exit = panel.exit.take().map(|exit| {
    let exit = exit.shared();
    cx.memo(move || exit()).named(format!("{path}.exit"))
  });
  let exit = move || exit.and_then(|exit| exit.try_get()).unwrap_or_default();
  panel.mapped = Some(linger(cx, visible, exit));

  let focus = panel.keyboard_focus.take().map(Prop::shared);
  panel.keyboard_focus = Some(
    (move || match visible() {
      true => focus.as_ref().map_or(KeyboardFocus::None, |focus| focus()),
      false => KeyboardFocus::None,
    })
    .into_prop(),
  );
  let mask = panel.hints.mask.take().map(Prop::shared);
  panel.hints.mask = Some(
    (move || match visible() {
      true => mask.as_ref().and_then(|mask| mask()),
      false => Some(Region::empty()),
    })
    .into_prop(),
  );
}
