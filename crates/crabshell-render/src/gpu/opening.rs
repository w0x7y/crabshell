//! Opening the GPU device on a helper thread, which takes from 0.2 s to
//! seconds, so the shell's thread draws on the CPU meanwhile.

use std::sync::{Arc, Mutex, MutexGuard};
use std::thread::JoinHandle;
use std::time::{Duration, Instant};

use super::GpuRenderer;

type Opened = Result<GpuRenderer, String>;
type Wake = Box<dyn FnOnce() + Send>;

/// What the helper leaves for the shell's thread: the device, once
/// opened, and the wake to call then.
#[derive(Default)]
pub(crate) struct Slot {
  opened: Option<Opened>,
  wake: Option<Wake>,
}

/// A device being opened. Dropping it gives up on the device, which the
/// helper then closes on its own thread before it ends.
pub(crate) struct Opening {
  /// `Arc` and `Mutex`: the helper thread fills it and the shell's
  /// thread takes from it.
  slot: Arc<Mutex<Slot>>,
}

/// Every helper started and not yet joined, for [`join_threads`].
static HELPERS: Mutex<Vec<JoinHandle<()>>> = Mutex::new(Vec::new());

fn helpers() -> MutexGuard<'static, Vec<JoinHandle<()>>> {
  HELPERS.lock().expect("nothing panics holding the helpers")
}

/// Joins the helpers that ended, so their stacks don't pile up over a
/// long session, and counts the ones still running.
fn reap() -> usize {
  let (ended, running): (Vec<_>, Vec<_>) = std::mem::take(&mut *helpers())
    .into_iter()
    .partition(JoinHandle::is_finished);
  let count = running.len();
  helpers().extend(running);
  for thread in ended {
    let _ = thread.join();
  }
  count
}

/// Waits up to `limit` for every helper, opening a device or closing one
/// given up on, and says whether they all ended. A helper that outlives
/// the process's exit creates or destroys its device while the driver's
/// libraries unload, which crashes or hangs the exit.
pub(crate) fn join_threads(limit: Duration) -> bool {
  let deadline = Instant::now() + limit;
  loop {
    let count = reap();
    if count == 0 {
      return true;
    }
    if Instant::now() >= deadline {
      tracing::warn!(count, ?limit, "a thread still opens or closes a GPU device");
      return false;
    }
    std::thread::sleep(Duration::from_millis(5));
  }
}

impl Opening {
  /// Starts a helper thread opening a device, or says why it couldn't.
  pub(crate) fn start() -> Result<Opening, String> {
    let slot = Arc::new(Mutex::new(Slot::default()));
    let theirs = Arc::clone(&slot);
    let thread = std::thread::Builder::new()
      .name("crabshell-gpu-open".into())
      .spawn(move || {
        let opened = std::panic::catch_unwind(GpuRenderer::try_new)
          .unwrap_or_else(|_| Err("opening the GPU device panicked".into()));
        let wake = {
          let mut slot = lock(&theirs);
          slot.opened = Some(opened);
          slot.wake.take()
        };
        if let Some(wake) = wake {
          wake();
        }
        // Given up on, this held the last handle, so the device closes
        // here, off the shell's thread.
      })
      .map_err(|error| format!("couldn't start a thread to open it: {error}"))?;
    helpers().push(thread);
    reap();
    Ok(Opening { slot })
  }

  /// The device or the error, once the helper is done.
  pub(crate) fn take(&self) -> Option<Opened> {
    lock(&self.slot).opened.take()
  }

  /// Calls `wake` once, from the helper, when it is done, or at once if
  /// it already is. It replaces a `wake` given before.
  pub(crate) fn wake_when_done(&self, wake: Wake) {
    let mut slot = lock(&self.slot);
    if slot.opened.is_some() {
      drop(slot);
      wake();
    } else {
      slot.wake = Some(wake);
    }
  }

  /// Blocks until the helper is done, which it always is: a panic while
  /// opening is caught and counts as an error.
  pub(crate) fn wait(self) -> Opened {
    loop {
      if let Some(opened) = self.take() {
        return opened;
      }
      std::thread::sleep(Duration::from_millis(2));
    }
  }

  /// Dies once the helper and the shell are both done with the device,
  /// for tests.
  #[cfg(test)]
  pub(crate) fn watch(&self) -> std::sync::Weak<Mutex<Slot>> {
    Arc::downgrade(&self.slot)
  }
}

fn lock(slot: &Mutex<Slot>) -> MutexGuard<'_, Slot> {
  slot
    .lock()
    .expect("nothing panics while holding the GPU slot")
}
