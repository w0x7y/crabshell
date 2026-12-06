//! `cx.after_hidden`: run one-shot code once a closing panel has left the
//! screen and the compositor has presented a frame without it.

use std::cell::{Cell, RefCell};
use std::panic::{self, AssertUnwindSafe, Location};
use std::rc::Rc;

use crabshell_reactive::{Memo, Owner, ReadSignal, Signal, untrack};
use crabshell_ui::Cx;
use crabshell_wayland::FrameWait;

use crate::popover::Popover;
use crate::shell::{OnDispose, Service, panic_message, schedule};

/// What [`cx.after_hidden`](crate::ShellExt::after_hidden) waits on:
/// `true` while the panel is still showing, and `false` once it is gone.
///
/// Implemented for `Signal<bool>`, `ReadSignal<bool>`, `Memo<bool>`,
/// [`Popover`], `bool`, and any `FnMut() -> bool + 'static` closure.
/// Passing the `Signal<bool>` that drives a [`cx.popover`](crate::ShellExt::popover)
/// waits out that popover's exit transition too, not just for the signal
/// to turn `false`.
pub trait IntoHidden {
  /// Turns this condition into the form
  /// [`after_hidden`](crate::ShellExt::after_hidden) reads.
  fn into_hidden(self) -> Hidden;
}

/// The condition [`IntoHidden`] builds for
/// [`cx.after_hidden`](crate::ShellExt::after_hidden).
#[doc(hidden)]
pub struct Hidden(pub(crate) Kind);

pub(crate) enum Kind {
  Signal(Signal<bool>),
  ReadSignal(ReadSignal<bool>),
  Memo(Memo<bool>),
  Bool(bool),
  Fn(Box<dyn FnMut() -> bool>),
}

impl IntoHidden for Signal<bool> {
  fn into_hidden(self) -> Hidden {
    Hidden(Kind::Signal(self))
  }
}

impl IntoHidden for ReadSignal<bool> {
  fn into_hidden(self) -> Hidden {
    Hidden(Kind::ReadSignal(self))
  }
}

impl IntoHidden for Memo<bool> {
  fn into_hidden(self) -> Hidden {
    Hidden(Kind::Memo(self))
  }
}

impl IntoHidden for Popover {
  fn into_hidden(self) -> Hidden {
    Hidden(Kind::Memo(self.shown()))
  }
}

impl IntoHidden for bool {
  fn into_hidden(self) -> Hidden {
    Hidden(Kind::Bool(self))
  }
}

impl<F: FnMut() -> bool + 'static> IntoHidden for F {
  fn into_hidden(self) -> Hidden {
    Hidden(Kind::Fn(Box::new(self)))
  }
}

/// Active transient panel scopes (`cx.popover` and `cx.lazy_window`), so
/// `cx.after_hidden` called from inside a closing panel can attach to its
/// enclosing scope and follow a popover's exit transition.
#[derive(Default)]
pub(crate) struct Scopes {
  next: u64,
  entries: Vec<Scope>,
}

struct Scope {
  id: u64,
  parent: Cx,
  built: Rc<Cell<Option<Owner>>>,
  popover: Option<(Signal<bool>, Memo<bool>)>,
}

impl Scopes {
  /// Registers a `cx.popover` or `cx.lazy_window` scope under `parent`,
  /// removing it automatically when `parent`'s owner is disposed.
  pub(crate) fn register(
    scopes: &Rc<RefCell<Scopes>>,
    parent: &Cx,
    built: Rc<Cell<Option<Owner>>>,
    popover: Option<(Signal<bool>, Memo<bool>)>,
  ) {
    let id = {
      let mut guard = scopes.borrow_mut();
      guard.next += 1;
      let id = guard.next;
      guard.entries.push(Scope {
        id,
        parent: parent.clone(),
        built,
        popover,
      });
      id
    };
    let weak = Rc::downgrade(scopes);
    let gone = OnDispose(Some(Box::new(move || {
      let Some(scopes) = weak.upgrade() else {
        return;
      };
      // Drop the removed `Scope` (and its `parent: Cx`) outside the borrow.
      let removed = {
        let mut guard = scopes.borrow_mut();
        guard
          .entries
          .iter()
          .position(|scope| scope.id == id)
          .map(|index| guard.entries.swap_remove(index))
      };
      drop(removed);
    })));
    parent.owner().signal(gone);
  }

  /// If `cx` lives inside an active `cx.popover` or `cx.lazy_window` build,
  /// lifts it to the enclosing parent context that survives the close.
  pub(crate) fn enclosing_parent(&self, cx: &Cx) -> Cx {
    let mut target = cx.clone();
    loop {
      let owner = target.owner();
      let enclosing = self
        .entries
        .iter()
        .find(|scope| scope.built.get().is_some_and(|built| owner.is_under(built)));
      match enclosing {
        Some(scope) if scope.parent.owner() != owner => {
          target = scope.parent.clone();
        }
        _ => break,
      }
    }
    target
  }

  /// Every live `cx.popover` `shown` memo driven by `open`.
  pub(crate) fn popover_shown_for(&self, open: Signal<bool>) -> Vec<Memo<bool>> {
    self
      .entries
      .iter()
      .filter_map(|scope| match scope.popover {
        Some((signal, shown)) if signal == open => Some(shown),
        _ => None,
      })
      .collect()
  }
}

type AfterCallback = Box<dyn FnOnce(&Cx)>;

struct WaitState {
  /// Bumped on every reopen, cancel or completion so stale callbacks ignore
  /// themselves.
  generation: u64,
  /// Armed `Platform::after_frame` handle, cleared once cancelled or fired.
  in_flight: Option<Rc<Cell<Option<FrameWait>>>>,
  /// Reactive condition (`true` while showing), taken out across every call.
  check: Option<Box<dyn FnMut() -> bool>>,
  /// One-shot user callback, taken out across every call and drop.
  callback: Option<AfterCallback>,
}

/// [`ShellExt::after_hidden`](crate::ShellExt::after_hidden), with `at` for
/// the call site its logs name.
pub(crate) fn after_hidden(
  cx: &Cx,
  shown: Hidden,
  f: impl FnOnce(&Cx) + 'static,
  at: &'static Location<'static>,
) {
  let Some(service) = cx.service::<Service>() else {
    tracing::error!(
      "cx.after_hidden at {at} needs the shell crabshell::run starts; nothing will run"
    );
    drop_isolated(shown);
    drop_isolated(f);
    return;
  };
  let origin = cx.owner().name();
  let target = service.scopes.borrow().enclosing_parent(cx);
  if cx.owner().is_disposed() || target.owner().is_disposed() {
    tracing::warn!(
      "cx.after_hidden at {at} was called with a context that is gone; nothing will run"
    );
    drop_isolated(shown);
    drop_isolated(f);
    return;
  }
  let check: Box<dyn FnMut() -> bool> = match shown.0 {
    // A constant `true` can never turn false, so leave no nodes or wakeups.
    Kind::Bool(true) => {
      drop_isolated(f);
      return;
    }
    Kind::Bool(false) => Box::new(|| false),
    Kind::Signal(open) => {
      let popovers = service.scopes.borrow().popover_shown_for(open);
      Box::new(move || {
        // A disposed signal counts as true so a dead signal never fires `f`.
        open.try_get().unwrap_or(true)
          || popovers
            .iter()
            .any(|shown| shown.try_get().unwrap_or(false))
      })
    }
    Kind::ReadSignal(signal) => Box::new(move || signal.try_get().unwrap_or(true)),
    Kind::Memo(memo) => Box::new(move || memo.try_get().unwrap_or(true)),
    Kind::Fn(check) => check,
  };
  let label: Rc<str> = match origin {
    Some(path) => format!("cx.after_hidden at {at} ({path})").into(),
    None => format!("cx.after_hidden at {at}").into(),
  };

  let wait = target.child();
  let wait_owner = wait.owner();
  let state = Rc::new(RefCell::new(WaitState {
    generation: 0,
    in_flight: None,
    check: Some(check),
    callback: Some(Box::new(f)),
  }));

  // When `wait_owner` is disposed (either with `target` or on failure),
  // cancel any armed frame wait and drop user closures outside any borrow.
  let (idle_drop, signal_drop, state_drop) = (
    Rc::clone(&service.idle),
    service.signal.clone(),
    Rc::clone(&state),
  );
  let gone = OnDispose(Some(Box::new(move || {
    let (in_flight, check, callback) = {
      let mut st = state_drop.borrow_mut();
      st.generation += 1;
      (st.in_flight.take(), st.check.take(), st.callback.take())
    };
    if let Some(slot) = in_flight {
      schedule(
        &idle_drop,
        &signal_drop,
        "cx.after_hidden's cleanup",
        move |platform| {
          if let Some(id) = slot.take() {
            platform.cancel_after_frame(id);
          }
        },
      );
    }
    drop_isolated(check);
    drop_isolated(callback);
  })));
  wait_owner.signal(gone);

  let (idle, signal, state_fx, label_fx) = (
    Rc::clone(&service.idle),
    service.signal.clone(),
    Rc::clone(&state),
    Rc::clone(&label),
  );
  wait
    .effect(move || {
      let Some(mut check) = state_fx.borrow_mut().check.take() else {
        return;
      };
      let result = panic::catch_unwind(AssertUnwindSafe(&mut check));
      let still_shown = match result {
        Ok(still_shown) => {
          let mut st = state_fx.borrow_mut();
          if st.callback.is_some() {
            st.check = Some(check);
          } else {
            drop(st);
            drop_isolated(check);
            return;
          }
          still_shown
        }
        Err(payload) => {
          tracing::error!(
            "{label_fx} condition panicked and is cancelled: {}",
            panic_message(payload.as_ref())
          );
          drop_isolated(check);
          drop_isolated(payload);
          wait_owner.dispose();
          return;
        }
      };

      if still_shown {
        let cancel = {
          let mut st = state_fx.borrow_mut();
          if st.in_flight.is_some() {
            st.generation += 1;
            st.in_flight.take()
          } else {
            None
          }
        };
        if let Some(slot) = cancel {
          schedule(
            &idle,
            &signal,
            "cx.after_hidden's cancel",
            move |platform| {
              if let Some(id) = slot.take() {
                platform.cancel_after_frame(id);
              }
            },
          );
        }
        return;
      }

      let (generation, slot) = {
        let mut st = state_fx.borrow_mut();
        if st.in_flight.is_some() || st.callback.is_none() {
          return;
        }
        st.generation += 1;
        let slot = Rc::new(Cell::new(None));
        st.in_flight = Some(Rc::clone(&slot));
        (st.generation, slot)
      };

      let state_arm = Rc::clone(&state_fx);
      let target_arm = target.clone();
      let label_arm = Rc::clone(&label_fx);
      schedule(&idle, &signal, "cx.after_hidden", move |platform| {
        if state_arm.borrow().generation != generation || wait_owner.is_disposed() {
          return;
        }
        let state_fire = Rc::clone(&state_arm);
        let target_fire = target_arm.clone();
        let label_fire = Rc::clone(&label_arm);
        let id = platform.after_frame(move || {
          fire(
            wait_owner,
            &target_fire,
            &state_fire,
            generation,
            &label_fire,
          );
        });
        slot.set(Some(id));
      });
    })
    .named(label.to_string());
}

/// Runs when the compositor has presented a frame after the hide. Re-checks
/// the condition in case the panel reopened earlier in this wakeup, then
/// frees the temporary wait owner and invokes the user callback isolated.
fn fire(
  wait_owner: Owner,
  target: &Cx,
  state: &Rc<RefCell<WaitState>>,
  generation: u64,
  label: &str,
) {
  if wait_owner.is_disposed() || target.owner().is_disposed() {
    return;
  }
  let check = {
    let mut st = state.borrow_mut();
    if st.generation != generation || st.callback.is_none() {
      return;
    }
    // The platform already removed this `FrameWait` before calling us.
    st.in_flight = None;
    st.check.take()
  };
  let Some(mut check) = check else {
    return;
  };
  let result = panic::catch_unwind(AssertUnwindSafe(|| untrack(&mut check)));
  match result {
    Ok(true) => {
      // Reopened before this wakeup's flush: keep waiting for the next hide.
      let mut st = state.borrow_mut();
      if st.generation == generation && st.callback.is_some() {
        st.check = Some(check);
      } else {
        drop(st);
        drop_isolated(check);
      }
      return;
    }
    Ok(false) => drop_isolated(check),
    Err(payload) => {
      tracing::error!(
        "{label} condition panicked and is cancelled: {}",
        panic_message(payload.as_ref())
      );
      drop_isolated(check);
      drop_isolated(payload);
      wait_owner.dispose();
      return;
    }
  }
  let callback = {
    let mut st = state.borrow_mut();
    if st.generation != generation {
      return;
    }
    st.generation += 1;
    st.callback.take()
  };
  // Free the wait's reactive nodes first; `in_flight` is already `None`, so
  // `OnDispose` schedules no extra wakeup.
  wait_owner.dispose();
  let Some(callback) = callback else {
    return;
  };
  if let Err(payload) = panic::catch_unwind(AssertUnwindSafe(|| untrack(|| callback(target)))) {
    tracing::error!("{label} panicked: {}", panic_message(payload.as_ref()));
    drop_isolated(payload);
  }
}

/// Drops `value` inside `catch_unwind` so a panicking `Drop` never takes
/// the shell down.
fn drop_isolated<T>(value: T) {
  if let Err(payload) = panic::catch_unwind(AssertUnwindSafe(move || drop(value))) {
    tracing::error!(
      "cx.after_hidden cleanup panicked: {}",
      panic_message(payload.as_ref())
    );
    let _ = panic::catch_unwind(AssertUnwindSafe(move || drop(payload)));
  }
}
