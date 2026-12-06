//! Waiting for the compositor to present a frame after destroys and
//! commits in this turn: through `wl_surface.frame` on one staying mapped
//! surface per output (highest layer first), or `wl_display.sync` when no
//! staying mapped surface exists.

use std::panic::{self, AssertUnwindSafe};

use crabshell_ui::Layer;
use smithay_client_toolkit::reexports::client::protocol::wl_callback::{self, WlCallback};
use smithay_client_toolkit::reexports::client::protocol::wl_output::WlOutput;
use smithay_client_toolkit::reexports::client::protocol::wl_surface::WlSurface;
use smithay_client_toolkit::reexports::client::{Connection, Dispatch, QueueHandle};

use crate::outputs::OutputInfo;
use crate::platform::Platform;
use crate::surface::{Role, Surface};
use crate::windows::{WindowId, Windows};

/// A pending [`Platform::after_frame`] request, to cancel it with
/// [`Platform::cancel_after_frame`] if its caller goes first.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct FrameWait(u64);

/// `wl_callback` user data for a frame callback sent on a staying
/// surface, kept apart from `Surface`'s own frame pacing callbacks.
pub(crate) struct FrameProbe(u64);

/// All pending [`Platform::after_frame`] waiters.
#[derive(Default)]
pub(crate) struct AfterFrames {
  next_wait: u64,
  next_probe: u64,
  waiters: Vec<Waiter>,
}

struct Waiter {
  id: u64,
  stage: Stage,
  on_frame: Box<dyn FnOnce()>,
}

enum Stage {
  /// Waiting for the end of the turn, and for any windows that already
  /// had pending draws to commit their frame before probing.
  Pending {
    checked: bool,
    wait_draw: Vec<WindowId>,
  },
  /// Waiting for `wl_surface.frame` callbacks on staying surfaces.
  Probing(Vec<(WindowId, u64)>),
  /// Fallback when no staying mapped surface exists, or every probed
  /// surface went away before answering.
  Syncing(u64),
}

impl AfterFrames {
  fn frame_done(&mut self, probe: u64) {
    for waiter in &mut self.waiters {
      if let Stage::Probing(probes) = &mut waiter.stage {
        probes.retain(|&(_, id)| id != probe);
      }
    }
  }
}

impl Platform {
  /// Runs `on_frame` once after every surface destroy and frame commit
  /// in this turn has reached the compositor and the compositor has since
  /// presented a frame.
  ///
  /// It probes one staying mapped surface per output (highest layer
  /// first) with `wl_surface.frame`, or falls back to `wl_display.sync`
  /// when no staying mapped surface exists. If a configured window has
  /// uncommitted damage waiting on an in-flight frame callback, the probe
  /// waits until that window commits first. A panic in `on_frame` is
  /// logged and the shell runs on.
  pub fn after_frame(&mut self, on_frame: impl FnOnce() + 'static) -> FrameWait {
    let id = self.after_frames.next_wait;
    self.after_frames.next_wait += 1;
    self.after_frames.waiters.push(Waiter {
      id,
      stage: Stage::Pending {
        checked: false,
        wait_draw: Vec::new(),
      },
      on_frame: Box::new(on_frame),
    });
    FrameWait(id)
  }

  /// Cancels `wait` so its callback never runs and drops it now.
  pub fn cancel_after_frame(&mut self, wait: FrameWait) {
    let Some(index) = self
      .after_frames
      .waiters
      .iter()
      .position(|waiter| waiter.id == wait.0)
    else {
      return;
    };
    let waiter = self.after_frames.waiters.remove(index);
    drop_isolated(waiter.on_frame);
  }

  /// How many [`after_frame`](Self::after_frame) waits are pending.
  pub fn after_frame_waits(&self) -> usize {
    self.after_frames.waiters.len()
  }

  /// Runs the callbacks whose frame probes or sync fallbacks have all
  /// answered, before this iteration's reactive flush.
  pub(crate) fn fire_after_frames(&mut self) {
    if self.after_frames.waiters.is_empty() {
      return;
    }
    let done = self.syncs_done;
    let mut ready = Vec::new();
    let mut kept = Vec::with_capacity(self.after_frames.waiters.len());
    for waiter in self.after_frames.waiters.drain(..) {
      let finished = match &waiter.stage {
        Stage::Probing(probes) => probes.is_empty(),
        Stage::Syncing(ticket) => *ticket <= done,
        Stage::Pending { .. } => false,
      };
      if finished {
        ready.push(waiter.on_frame);
      } else {
        kept.push(waiter);
      }
    }
    self.after_frames.waiters = kept;
    for on_frame in ready {
      if let Err(payload) = panic::catch_unwind(AssertUnwindSafe(on_frame)) {
        let message = crate::events::panic_message(payload.as_ref());
        tracing::error!("an after_frame callback panicked: {message}");
      }
    }
  }

  /// Arms newly ready waiters after all destroys and commits in this
  /// iteration, and moves any probing waiter whose probed surfaces all
  /// disappeared onto a `wl_display.sync` fallback.
  pub(crate) fn arm_after_frames(&mut self, drawn: &[WindowId]) {
    if self.after_frames.waiters.is_empty() {
      return;
    }
    let mut needs_sync = Vec::new();
    let mut to_arm = Vec::new();
    for (index, waiter) in self.after_frames.waiters.iter_mut().enumerate() {
      match &mut waiter.stage {
        Stage::Probing(probes) => {
          probes.retain(|&(win, _)| {
            self
              .windows
              .get(win)
              .is_some_and(|entry| entry.surface.is_some())
          });
          // Still here after `fire_after_frames`, so becoming empty here
          // means every probed surface went away before answering.
          if probes.is_empty() {
            needs_sync.push(index);
          }
        }
        Stage::Pending { checked, wait_draw } => {
          if !*checked {
            *checked = true;
            *wait_draw = pending_draws(&self.windows);
          } else {
            wait_draw.retain(|&id| {
              !drawn.contains(&id)
                && self.windows.get(id).is_some_and(|entry| {
                  entry
                    .surface
                    .as_ref()
                    .is_some_and(|surface| surface.frames.pacing.pending(entry.window.has_damage()))
                })
            });
          }
          if wait_draw.is_empty() {
            to_arm.push(index);
          }
        }
        Stage::Syncing(_) => {}
      }
    }
    for index in needs_sync {
      let ticket = self.sync();
      self.after_frames.waiters[index].stage = Stage::Syncing(ticket);
    }
    if to_arm.is_empty() {
      return;
    }
    let targets = probe_surfaces(&self.known, &self.windows);
    if targets.is_empty() {
      for index in to_arm {
        let ticket = self.sync();
        self.after_frames.waiters[index].stage = Stage::Syncing(ticket);
      }
      return;
    }
    for index in to_arm {
      let mut probes = Vec::with_capacity(targets.len());
      for (win, surface) in &targets {
        let probe = self.after_frames.next_probe;
        self.after_frames.next_probe += 1;
        surface.frame(&self.qh, FrameProbe(probe));
        probes.push((*win, probe));
      }
      self.after_frames.waiters[index].stage = Stage::Probing(probes);
    }
    // One commit per probed surface carries every newly armed callback.
    for (_, surface) in targets {
      surface.commit();
    }
  }
}

/// Configured windows that still have uncommitted damage or a pending
/// redraw waiting on an in-flight frame callback.
fn pending_draws(windows: &Windows<Surface, WlOutput>) -> Vec<WindowId> {
  windows
    .entries
    .iter()
    .filter(|entry| {
      entry
        .surface
        .as_ref()
        .is_some_and(|surface| surface.frames.pacing.pending(entry.window.has_damage()))
    })
    .map(|entry| entry.id)
    .collect()
}

/// One staying mapped non-popup surface per output (highest layer first),
/// or the first mapped floating toplevel when no layer surface exists.
fn probe_surfaces(
  known: &[(WlOutput, OutputInfo)],
  windows: &Windows<Surface, WlOutput>,
) -> Vec<(WindowId, WlSurface)> {
  let mut targets = Vec::new();
  for (output, _) in known {
    let best = windows
      .entries
      .iter()
      .filter(|entry| entry.opener.is_none() && entry.output.as_ref() == Some(output))
      .filter_map(|entry| {
        let surface = entry
          .surface
          .as_ref()
          .filter(|surface| surface.commits > 0)?;
        Some((layer_rank(surface)?, entry.id, surface.wl_surface().clone()))
      })
      .max_by_key(|&(rank, _, _)| rank);
    if let Some((_, id, surface)) = best {
      targets.push((id, surface));
    }
  }
  if targets.is_empty()
    && let Some((id, surface)) = windows.entries.iter().find_map(|entry| {
      if entry.opener.is_some() {
        return None;
      }
      let surface = entry
        .surface
        .as_ref()
        .filter(|surface| surface.commits > 0)?;
      matches!(surface.role, Role::Toplevel(_)).then(|| (entry.id, surface.wl_surface().clone()))
    })
  {
    targets.push((id, surface));
  }
  targets
}

/// Higher-layer surfaces are less likely to be occluded by app windows.
fn layer_rank(surface: &Surface) -> Option<u8> {
  match &surface.role {
    Role::Lock(_) => Some(4),
    Role::Layer(_) => Some(
      match surface.layer_sent.as_ref().map(|config| config.layer) {
        Some(Layer::Overlay) => 3,
        Some(Layer::Top) => 2,
        Some(Layer::Bottom) => 1,
        Some(Layer::Background) | None => 0,
      },
    ),
    Role::Toplevel(_) | Role::Popup(_) => None,
  }
}

fn drop_isolated(on_frame: Box<dyn FnOnce()>) {
  if let Err(payload) = panic::catch_unwind(AssertUnwindSafe(move || drop(on_frame))) {
    let message = crate::events::panic_message(payload.as_ref());
    tracing::error!("dropping an after_frame callback panicked: {message}");
  }
}

impl Dispatch<WlCallback, FrameProbe> for Platform {
  fn event(
    platform: &mut Platform,
    _: &WlCallback,
    event: wl_callback::Event,
    probe: &FrameProbe,
    _: &Connection,
    _: &QueueHandle<Platform>,
  ) {
    if let wl_callback::Event::Done { .. } = event {
      platform.after_frames.frame_done(probe.0);
    }
  }
}
