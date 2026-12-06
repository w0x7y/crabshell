//! Screen brightness: the backlights in sysfs, set through logind so no
//! root is needed.

#[cfg(test)]
mod tests;

use std::cell::{Cell, RefCell};
use std::collections::{BTreeMap, HashSet};
use std::io::Read;
use std::path::Path;
use std::rc::{Rc, Weak};
use std::sync::Once;
use std::time::{Duration, Instant};

use crabshell_reactive::{ReadSignal, Signal, untrack};
use crabshell_ui::Cx;
use inotify::WatchMask;

use crate::Shared;
use crate::dbus::set_changed;
use crate::logind;
use crate::watch::{self, Watch};

/// The most backlights kept.
const MAX_DEVICES: usize = 32;

/// How long a value set stands in for the kernel's reads that disagree.
const SETTLE: Duration = Duration::from_millis(250);

#[cfg(test)]
thread_local! {
  /// A test's own stand-in time, so a loaded machine's late reads stay
  /// inside it.
  static TEST_SETTLE: Cell<Duration> = const { Cell::new(SETTLE) };
}

#[cfg(not(test))]
fn settle() -> Duration {
  SETTLE
}

#[cfg(test)]
fn settle() -> Duration {
  TEST_SETTLE.with(Cell::get)
}
/// The most bytes read from one sysfs file: a number and a newline.
const MAX_READ: u64 = 64;

/// A backlight in `/sys/class/backlight`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Backlight {
  /// Its sysfs name, such as `intel_backlight`, which
  /// [`Brightness::set`] takes.
  pub name: String,
  /// How bright it is, from 0 to `max_brightness`.
  pub brightness: u32,
  /// The brightest it goes.
  pub max_brightness: u32,
}

/// Screen brightness, from `cx.brightness()`. Cloning it is cheap.
#[derive(Clone)]
pub struct Brightness {
  /// `None` when the shell provided no services.
  service: Option<Rc<Service>>,
  devices: ReadSignal<Vec<Backlight>>,
}

impl Brightness {
  /// Every backlight, by name. Empty on a machine with none.
  pub fn devices(&self) -> ReadSignal<Vec<Backlight>> {
    self.devices
  }

  /// Asks logind to set the backlight `name` to `value`, held to its
  /// `max_brightness`. It shows in [`devices`](Self::devices) at once,
  /// and the kernel's reads that disagree are passed over until one
  /// echoes it or 250 ms pass, so a slider bound to it needs no dragging
  /// flag. One call per backlight goes at a time: while it is unanswered,
  /// the latest value waits and goes when it is. Before logind is
  /// reached, as from the root closure, the latest value for each
  /// backlight waits and is sent once it is.
  /// An unknown name or a refusal is logged, and so, once, is a value
  /// waiting for a logind that isn't there.
  pub fn set(&self, name: &str, value: u32) {
    let Some(service) = &self.service else {
      return;
    };
    let max = untrack(|| {
      self.devices.try_with(|devices| {
        let device = devices.iter().find(|device| device.name == name)?;
        Some(device.max_brightness)
      })
    });
    match max.flatten() {
      Some(max) => service.set(name, value.min(max)),
      None => tracing::warn!(name, "no such backlight, so its brightness wasn't set"),
    }
  }
}

/// `cx.brightness()`.
pub(crate) fn brightness(cx: &Cx) -> Brightness {
  let Some(service) = cx.service::<Service>() else {
    static LOGGED: Once = Once::new();
    LOGGED.call_once(|| {
      tracing::warn!("cx.brightness() needs the services the shell provides; it stays empty");
    });
    return Brightness {
      service: None,
      devices: cx.signal(Vec::new()).read_only(),
    };
  };
  Brightness {
    devices: service.start(),
    service: Some(service),
  }
}

/// The backlights for one shell, read from the first ask.
pub(crate) struct Service {
  shared: Rc<Shared>,
  logind: Rc<logind::Service>,
  state: RefCell<Option<State>>,
  /// The latest value asked for each backlight before logind is reached,
  /// or while a call for it is unanswered.
  pending: RefCell<BTreeMap<String, u32>>,
  /// The backlights with a `SetBrightness` call unanswered.
  in_flight: RefCell<HashSet<String>>,
  /// The last value set for each backlight and when, shown in place of
  /// reads that disagree until one echoes it or [`SETTLE`] passes, so a
  /// slider dragged across isn't pulled back by the kernel's notices of
  /// its earlier values.
  asked: RefCell<BTreeMap<String, (u32, Instant)>>,
  /// Whether a value that couldn't go yet was logged.
  logged: Cell<bool>,
}

struct State {
  devices: Signal<Vec<Backlight>>,
  /// The backlights' names, as listed at the start.
  names: Vec<String>,
  /// Those whose files were logged as unreadable, so each logs once.
  logged: HashSet<String>,
  _watches: Vec<Watch>,
}

impl Service {
  pub(crate) fn new(shared: Rc<Shared>, logind: Rc<logind::Service>) -> Service {
    Service {
      shared,
      logind,
      state: RefCell::new(None),
      pending: RefCell::default(),
      in_flight: RefCell::default(),
      asked: RefCell::default(),
      logged: Cell::new(false),
    }
  }

  /// Shows `value` for the backlight `name` at once and sends it, or
  /// keeps it until logind is reached.
  fn set(self: &Rc<Self>, name: &str, value: u32) {
    self
      .asked
      .borrow_mut()
      .insert(name.to_owned(), (value, Instant::now()));
    if let Some(state) = &*self.state.borrow() {
      state.devices.update(|devices| {
        if let Some(device) = devices.iter_mut().find(|device| device.name == name) {
          device.brightness = value;
        }
      });
    }
    if self.logind.connection().is_some() {
      return self.send(name, value);
    }
    if self.shared.config.system_bus.is_none() {
      if !self.logged.replace(true) {
        tracing::info!("no system bus, so logind can't set a brightness");
      }
      return;
    }
    self.pending.borrow_mut().insert(name.to_owned(), value);
    if !self.logged.replace(true) {
      tracing::info!("logind isn't reached yet, so the brightness is set once it is");
    }
  }

  /// Calls logind for `name`, one call at a time: while one is
  /// unanswered, the latest value waits and goes when it is.
  fn send(self: &Rc<Self>, name: &str, value: u32) {
    if !self.in_flight.borrow_mut().insert(name.to_owned()) {
      self.pending.borrow_mut().insert(name.to_owned(), value);
      return;
    }
    let (service, owned) = (Rc::downgrade(self), name.to_owned());
    self.logind.set_brightness(name, value, move || {
      let Some(service) = Weak::upgrade(&service) else {
        return;
      };
      service.in_flight.borrow_mut().remove(&owned);
      let next = service.pending.borrow_mut().remove(&owned);
      if let Some(next) = next {
        service.send(&owned, next);
      }
    });
  }

  fn start(self: &Rc<Self>) -> ReadSignal<Vec<Backlight>> {
    if let Some(state) = &*self.state.borrow() {
      return state.devices.read_only();
    }
    // For `set`, so logind is reached before a config asks.
    self.logind.start();
    if let Some(connected) = self.logind.connected() {
      let service = Rc::downgrade(self);
      self.shared.root.effect(move || {
        if connected.get()
          && let Some(service) = Weak::upgrade(&service)
        {
          for (name, value) in service.pending.take() {
            service.send(&name, value);
          }
        }
      });
    }
    let root = &self.shared.config.backlight;
    let names = names(root);
    let watches = names
      .iter()
      .filter_map(|name| {
        // The kernel says a brightness changed here, whether a program
        // wrote `brightness` or the firmware moved it on a key.
        let path = root.join(name).join("actual_brightness");
        let service = Rc::downgrade(self);
        let on_change = move |_: &watch::Change| {
          if let Some(service) = Weak::upgrade(&service) {
            service.read();
          }
        };
        watch::watch(&self.shared, &path, WatchMask::MODIFY, on_change)
          .inspect_err(|error| {
            tracing::warn!(%error, path = %path.display(), "can't follow this backlight");
          })
          .ok()
      })
      .collect();
    let devices = self.shared.root.signal(Vec::new());
    *self.state.borrow_mut() = Some(State {
      devices,
      names,
      logged: HashSet::new(),
      _watches: watches,
    });
    self.read();
    devices.read_only()
  }

  /// Reads every backlight again and shows what changed.
  fn read(&self) {
    let root = &self.shared.config.backlight;
    let read = {
      let mut state = self.state.borrow_mut();
      let Some(state) = state.as_mut() else {
        return;
      };
      let mut devices = Vec::new();
      for name in &state.names {
        let dir = root.join(name);
        let read = read_value(&dir.join("brightness"))
          .and_then(|brightness| Ok((brightness, read_value(&dir.join("max_brightness"))?)));
        match read {
          Ok((brightness, max_brightness)) => devices.push(Backlight {
            name: name.clone(),
            brightness: self.stand_in(name, brightness.min(max_brightness)),
            max_brightness,
          }),
          Err(error) => {
            if state.logged.insert(name.clone()) {
              tracing::warn!(name, %error, "can't read this backlight, so it isn't listed");
            }
          }
        }
      }
      (state.devices, devices)
    };
    set_changed(read.0, read.1);
  }
}

impl Service {
  /// What shows for `name` when the kernel says `read`: the value last
  /// set while it stands in, else `read`. A read that echoes it, or comes
  /// once [`SETTLE`] has passed, ends the stand-in.
  fn stand_in(&self, name: &str, read: u32) -> u32 {
    let mut asked = self.asked.borrow_mut();
    match asked.get(name) {
      Some(&(value, at)) if value != read && at.elapsed() < settle() => value,
      Some(_) => {
        asked.remove(name);
        read
      }
      None => read,
    }
  }
}

/// The backlights' names under `root`, sorted, at most [`MAX_DEVICES`].
fn names(root: &Path) -> Vec<String> {
  let entries = match std::fs::read_dir(root) {
    Ok(entries) => entries,
    Err(error) => {
      tracing::info!(%error, root = %root.display(), "no backlights");
      return Vec::new();
    }
  };
  let mut names: Vec<String> = entries
    .filter_map(|entry| entry.ok()?.file_name().into_string().ok())
    .collect();
  names.sort();
  if names.len() > MAX_DEVICES {
    tracing::warn!(
      count = names.len(),
      "more backlights than {MAX_DEVICES}; the rest aren't listed"
    );
    names.truncate(MAX_DEVICES);
  }
  names
}

/// The number in the sysfs file at `path`.
fn read_value(path: &Path) -> std::io::Result<u32> {
  let mut text = String::new();
  std::fs::File::open(path)?
    .take(MAX_READ + 1)
    .read_to_string(&mut text)?;
  if text.len() as u64 > MAX_READ {
    return Err(std::io::Error::other(format!(
      "{} is over {MAX_READ} bytes",
      path.display()
    )));
  }
  text
    .trim()
    .parse()
    .map_err(|error| std::io::Error::other(format!("{} holds {text:?}: {error}", path.display())))
}
