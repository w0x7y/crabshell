//! `cx.popover`: popover panels that exist only while open or moving out,
//! and `cx.ipc_toggle`, the command line's way to open and close one.

use std::panic::Location;
use std::rc::Rc;
use std::time::Duration;

use crabshell_reactive::{Signal, untrack};
use crabshell_ui::{Cx, Output, Prop, Reveal};

use crate::per_output::IntoPanels;
use crate::shell::{ipc_at, per_output_at};

/// Builds `build`'s panels on every output as popovers while `open` is
/// true, and frees them once they have moved out after it turns false.
pub(crate) fn show<W: IntoPanels>(
  cx: &Cx,
  open: Signal<bool>,
  reveal: Prop<Reveal>,
  build: impl Fn(&Cx, &Output) -> W + 'static,
  at: &'static Location<'static>,
) {
  let reveal = reveal.shared();
  let out = Reveal::TRANSITION;
  let out = Duration::from_millis(u64::from(out.ms) + u64::from(out.delay));
  let closing = cx.after(out, || {}).stopped();
  // A set notifies even with the value it has; the memo passes only a
  // change on.
  let opened = cx.memo(move || open.get());
  let mut was = false;
  cx.effect(move || {
    let now = opened.get();
    if now {
      closing.stop();
    } else if was {
      closing.restart();
    }
    was = now;
  });
  let shown = cx.memo(move || opened.get() || closing.running());
  let (parent, build) = (cx.clone(), Rc::new(build));
  let mut built: Option<Cx> = None;
  cx.effect(move || {
    if let Some(old) = built.take() {
      old.owner().dispose();
    }
    if !shown.get() {
      return;
    }
    let child = parent.child();
    let (build, reveal) = (Rc::clone(&build), Rc::clone(&reveal));
    untrack(|| {
      per_output_at(
        &child,
        move |cx: &Cx, output: &Output| {
          let panels = build(cx, output).into_panels();
          let popovers = panels.into_iter().map(|panel| {
            let reveal = Rc::clone(&reveal);
            panel.popover(open, move || reveal())
          });
          popovers.collect::<Vec<_>>()
        },
        at,
      );
    });
    built = Some(child);
  });
}

/// Registers `toggle`, `open` and `close` under `target` for `open`.
pub(crate) fn ipc_toggle(
  cx: &Cx,
  target: &str,
  open: Signal<bool>,
  at: &'static Location<'static>,
) {
  let set = move |to: bool| {
    if open.get_untracked() != to {
      open.set(to);
    }
    Ok(String::new())
  };
  ipc_at(
    cx,
    target,
    "toggle",
    move |_| set(!open.get_untracked()),
    at,
  );
  ipc_at(cx, target, "open", move |_| set(true), at);
  ipc_at(cx, target, "close", move |_| set(false), at);
}
