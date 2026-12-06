//! `cx.lazy_window`: windows that exist only while a condition holds, as
//! Quickshell's `LazyLoader`.

use std::cell::Cell;
use std::panic::{self, AssertUnwindSafe, Location};
use std::rc::Rc;

use crabshell_reactive::{Owner, untrack};
use crabshell_ui::{Cx, FloatingWindow, PanelWindow, Prop, SessionLock, Window};

use crate::ShellExt;
use crate::hidden::Scopes;
use crate::shell::{Service, panic_message, show_window};

/// What a [`cx.lazy_window`](crate::ShellExt::lazy_window) builder gives:
/// the windows to show while it is active. `()` shows nothing itself, for
/// a builder that calls `cx.per_output`, `cx.popover` or `cx.floating`.
pub trait IntoWindows {
  /// Shows them for as long as `cx`'s owner lives.
  fn show(self, cx: &Cx);
}

impl IntoWindows for () {
  fn show(self, _: &Cx) {}
}

impl IntoWindows for PanelWindow {
  fn show(self, cx: &Cx) {
    let names = ["cx.lazy_window", "cx.lazy_window's cleanup"];
    show_window(cx, names, || Window::new(cx, self));
  }
}

impl IntoWindows for Vec<PanelWindow> {
  fn show(self, cx: &Cx) {
    for panel in self {
      panel.show(cx);
    }
  }
}

impl IntoWindows for FloatingWindow {
  fn show(self, cx: &Cx) {
    cx.floating(self);
  }
}

impl IntoWindows for SessionLock {
  fn show(self, cx: &Cx) {
    cx.session_lock(self);
  }
}

/// Builds `build`'s windows under a child of `cx` each time `active`
/// turns true, and disposes it, with the windows, when it turns false.
pub(crate) fn lazy_window<W: IntoWindows>(
  cx: &Cx,
  active: Prop<bool>,
  build: impl Fn(&Cx) -> W + 'static,
  at: &'static Location<'static>,
) {
  let active = active.shared();
  let active = cx
    .memo(move || active())
    .named(format!("cx.lazy_window at {at}: active"));
  let parent = cx.clone();
  let built_owner: Rc<Cell<Option<Owner>>> = Rc::default();
  if let Some(service) = cx.service::<Service>() {
    Scopes::register(&service.scopes, cx, Rc::clone(&built_owner), None);
  }
  let mut built: Option<Cx> = None;
  cx.effect(move || {
    // A panicking `active` is logged by its memo and counts as false.
    let on = active.try_get().unwrap_or(false);
    if on == built.is_some() {
      return;
    }
    if let Some(old) = built.take() {
      built_owner.set(None);
      old.owner().dispose();
      return;
    }
    let child = parent.child();
    built_owner.set(Some(child.owner()));
    let made = panic::catch_unwind(AssertUnwindSafe(|| {
      untrack(|| build(&child).show(&child));
    }));
    match made {
      Ok(()) => built = Some(child),
      Err(payload) => {
        let message = panic_message(payload.as_ref());
        tracing::error!(
          "cx.lazy_window at {at} panicked and shows nothing until it is active again: {message}"
        );
        built_owner.set(None);
        child.owner().dispose();
      }
    }
  });
}
