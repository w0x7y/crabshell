//! The shell: the platform's event loop, the root context and its
//! services, and what `cx` can ask of the shell.

use std::cell::{Cell, OnceCell, RefCell};
use std::os::unix::net::UnixStream;
use std::panic::{self, AssertUnwindSafe, Location};
use std::path::PathBuf;
use std::rc::Rc;
use std::time::{Duration, Instant};

use calloop::generic::Generic;
use calloop::{Interest, Mode};
use crabshell_reactive::{Memo, Owner, ReadSignal, Runtime, Signal, untrack};
use crabshell_render::IconLookup;
use crabshell_services::{DesktopEntry, Notification, ServicesExt, Sway};
use crabshell_ui::{
  Color, Cx, FloatingWindow, IconSource, IntoProp, Lock, Output, Reveal, SessionLock, Window,
};
use crabshell_wayland::{
  Event, EventLoop, LoopSignal, OutputInfo, Platform, RenderBackend, Toplevel, WindowId, Windowset,
  WindowsetProjection,
};
use serde::Serialize;
use serde::de::DeserializeOwned;
use tracing::level_filters::LevelFilter;

use crate::apps;
use crate::clipboard::{Clipboard, History};
use crate::colors::{self, Handle};
use crate::control;
use crate::icon_theme;
use crate::ipc::Ipc;
use crate::lazy::IntoWindows;
use crate::per_output::{self, Host, IntoPanels, PerOutput};
use crate::persist::{self, Persisted, Stored};
use crate::placement::Placement;
use crate::popover::Popover;
use crate::switch_log::SwitchLog;
use crate::switcher::{self, WindowSwitcher};

/// The exit status when the config is broken: the root closure panicked,
/// or every `per_output` closure panicked at startup and no other window
/// was made, so nothing shows.
pub const EXIT_ROOT_PANICKED: i32 = 1;

/// The exit status when the compositor can't be reached, or the connection
/// to it is lost, as at logout.
pub const EXIT_NO_COMPOSITOR: i32 = 2;

/// The variable the supervisor sets to `1` on a shell it starts beside the
/// old shell of a reload: it waits for `alone` before it takes what only
/// one process can hold.
const BESIDE: &str = "CRABSHELL_BESIDE";

/// Starts the shell: connects to the compositor, calls `root` with the
/// root context, usually to call [`ShellExt::per_output`], and runs the
/// event loop. It never returns. The process exits with:
///
/// - [`EXIT_ROOT_PANICKED`] (1) if `root` panics, or if every
///   [`per_output`](ShellExt::per_output) closure panics for the outputs
///   there at startup and no other window was made;
/// - [`EXIT_NO_COMPOSITOR`] (2) if there is no compositor, it lacks a
///   protocol the shell needs, or the connection is lost later.
///
/// Started without the supervisor on glibc, `run` first starts the program
/// again with `GLIBC_TUNABLES` set, so code in `main` before `run` runs
/// twice. Keep `main` to the `run` call.
///
/// Logs go to stderr at the level `CRABSHELL_LOG` names (`info` if unset).
/// Under the supervisor, `CRABSHELL_CONTROL` names its control socket, used
/// for `ready`, for saving [`session_state`](ShellExt::session_state) values on
/// a reload, which runs the new shell beside this one until it has drawn,
/// and for [`reload`](ShellExt::reload). [`ipc`](ShellExt::ipc) handlers are served at
/// `$XDG_RUNTIME_DIR/crabshell/ipc-<display>.sock`. The design doc's
/// [Writing a config](https://github.com/w0x7y/crabshell/blob/main/docs/design.md#writing-a-config)
/// section has the details.
pub fn run(root: impl FnOnce(&Cx)) -> ! {
  let started = Instant::now();
  #[cfg(target_env = "gnu")]
  let restart_failed = crate::tuned::start_again_tuned(started);
  init_logging();
  #[cfg(target_env = "gnu")]
  if let Some(problem) = restart_failed {
    tracing::warn!("{problem}");
  }
  #[cfg(target_env = "gnu")]
  let started = crate::tuned::first_start().unwrap_or(started);
  let mut event_loop = match EventLoop::connect() {
    Ok(event_loop) => event_loop,
    Err(error) => {
      tracing::error!(%error, "the shell couldn't start");
      exit_process(EXIT_NO_COMPOSITOR);
    }
  };
  // Before root, whose own `set_icon_theme` lands later and wins.
  let config = icon_theme::xdg_home(
    std::env::var_os("XDG_CONFIG_HOME"),
    std::env::var_os("HOME"),
    ".config",
  );
  let cache = icon_theme::xdg_home(
    std::env::var_os("XDG_CACHE_HOME"),
    std::env::var_os("HOME"),
    ".cache",
  );
  event_loop.platform().set_cache_home(cache);
  if let Some(theme) = config.as_deref().and_then(icon_theme::gtk_icon_theme) {
    event_loop.platform().set_icon_theme(theme);
  }
  let file = persist::state_file();
  let saved = file.as_deref().map(persist::load).unwrap_or_default();
  let stored = persist::stored_file(
    std::env::var_os("XDG_STATE_HOME"),
    std::env::var_os("HOME"),
    std::env::args_os().next(),
  );
  let ipc = crate::ipc::socket_path(
    std::env::var_os("XDG_RUNTIME_DIR").as_deref(),
    std::env::var_os("WAYLAND_DISPLAY").as_deref(),
  );
  // The supervisor started this one beside the old shell of a reload.
  let beside = std::env::var_os(BESIDE).is_some_and(|value| value == "1");
  let (renderer_override, renderer_problem) =
    renderer_backend(std::env::var("CRABSHELL_RENDERER").ok().as_deref());
  if let Some(problem) = renderer_problem {
    tracing::warn!("{problem}");
  }
  let built = Shell::build(
    event_loop,
    saved,
    stored,
    ipc,
    beside,
    renderer_override,
    root,
  );
  let mut shell = match built {
    Ok(shell) => shell,
    Err(error) => {
      tracing::error!(%error, "the shell couldn't start");
      exit_process(EXIT_ROOT_PANICKED);
    }
  };
  shell.started = started;
  if let Some(stream) = control::connect() {
    shell.follow_supervisor(stream, file);
  }
  shell.follow_signals();
  shell.accessibility = true;
  shell.run()
}

/// Logs to stderr at the level `CRABSHELL_LOG` names. Does nothing if the
/// program set up `tracing` itself. A stderr that fails, such as a closed
/// pipe, drops log lines instead of panicking.
fn init_logging() {
  let (level, problem) = log_level(std::env::var("CRABSHELL_LOG").ok().as_deref());
  let _ = tracing_subscriber::fmt()
    .with_writer(std::io::stderr)
    .with_max_level(level)
    .log_internal_errors(false)
    .try_init();
  if let Some(problem) = problem {
    tracing::warn!("{problem}");
  }
}

/// The level `CRABSHELL_LOG` names, and what is wrong with it, if anything.
/// Unset or empty is `info`.
pub(crate) fn log_level(value: Option<&str>) -> (LevelFilter, Option<String>) {
  match value.map(str::trim).filter(|value| !value.is_empty()) {
    None => (LevelFilter::INFO, None),
    Some(value) => match value.parse::<LevelFilter>() {
      Ok(level) => (level, None),
      Err(_) => (
        LevelFilter::INFO,
        Some(format!(
          "CRABSHELL_LOG={value:?} isn't a level (error, warn, info, debug, trace or off); logging at info"
        )),
      ),
    },
  }
}

/// The renderer `CRABSHELL_RENDERER` names (`cpu` or `gpu`), and what is
/// wrong with it, if anything. Unset or empty leaves the default.
pub(crate) fn renderer_backend(value: Option<&str>) -> (Option<RenderBackend>, Option<String>) {
  match value.map(str::trim).filter(|value| !value.is_empty()) {
    None => (None, None),
    Some(value) if value.eq_ignore_ascii_case("cpu") => (Some(RenderBackend::Cpu), None),
    Some(value) if value.eq_ignore_ascii_case("gpu") => (Some(RenderBackend::Gpu), None),
    Some(value) => (
      None,
      Some(format!(
        "CRABSHELL_RENDERER={value:?} isn't a renderer (cpu or gpu); keeping the default"
      )),
    ),
  }
}

/// Why the shell couldn't start.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Error {
  /// The root closure panicked; nothing would be shown.
  RootPanicked(String),
}

impl std::fmt::Display for Error {
  fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
    match self {
      Error::RootPanicked(message) => write!(f, "the root closure panicked: {message}"),
    }
  }
}

impl std::error::Error for Error {}

/// A shell on an event loop of its own, which the caller drives. [`run`]
/// is the usual way to start one; this is for tests and for programs that
/// run the loop themselves. Dropping it frees everything it made: every
/// reactive node under the root context, its windows and its connection.
pub struct Shell {
  event_loop: EventLoop,
  pub(crate) started: Instant,
  first_frame: bool,
  switches: SwitchLog,
  /// The shell has told the supervisor it is ready.
  said_ready: bool,
  /// What the shell last told the supervisor about its session lock.
  session_locked: bool,
  /// Whether the config showed anything at startup.
  pub(crate) startup: Startup,
  /// Follow the accessibility status once the first frame is shown, so
  /// the session bus never delays it.
  accessibility: bool,
  cx: Cx,
}

/// The startup judgment: whether every `per_output` closure panicked for
/// the outputs there at startup, and nothing else was made to show.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Startup {
  /// No output yet.
  Waiting,
  /// An output came, and the compositor is asked to answer after the
  /// rest it announced with it: then every builder has run for them.
  Syncing(u64),
  /// Something was shown, or nothing failed.
  Passed,
  /// Every `per_output` closure panicked, and there is no other window.
  NothingToShow,
}

impl Shell {
  /// Sets up the shell on `event_loop` and calls `root` with the root
  /// context, which hands out the services through
  /// [`ServicesExt`](crabshell_services::ServicesExt). Nothing is shown
  /// before the first [`dispatch`](Self::dispatch).
  ///
  /// # Errors
  ///
  /// If `root` panics. The panic is logged too.
  pub fn new(event_loop: EventLoop, root: impl FnOnce(&Cx)) -> Result<Shell, Error> {
    Shell::build(
      event_loop,
      serde_json::Map::new(),
      None,
      None,
      false,
      None,
      root,
    )
  }

  /// [`new`](Self::new), with `cx.session_state` values starting from
  /// `saved`, `cx.saved_state` values kept in `stored`, `cx.ipc` handlers
  /// served at `ipc`, `beside` the old shell of a reload until the
  /// supervisor says `alone`, and an optional environment
  /// `renderer_override` from `CRABSHELL_RENDERER`.
  pub(crate) fn build(
    mut event_loop: EventLoop,
    mut saved: serde_json::Map<String, serde_json::Value>,
    stored: Option<std::path::PathBuf>,
    ipc: Option<std::path::PathBuf>,
    beside: bool,
    renderer_override: Option<RenderBackend>,
    root: impl FnOnce(&Cx),
  ) -> Result<Shell, Error> {
    event_loop.platform().force_renderer(renderer_override);
    crate::clipboard::sweep_orphans();
    let runtime = Runtime::current();
    let cx = Cx::new(runtime.new_owner().named("root"));
    // Nothing starts here: each service connects when root first asks.
    crabshell_services::provide(&cx, &event_loop.handle());
    if let Some(state) = saved.remove(persist::SERVICES_KEY) {
      crabshell_services::restore_state(&cx, state);
    }
    if event_loop.platform().offers_activation() {
      let (idle, signal) = (idle_inserter(&event_loop), event_loop.signal());
      crabshell_services::provide_activation_tokens(&cx, move |app_id, done| {
        let app_id = app_id.map(str::to_owned);
        schedule(
          &idle,
          &signal,
          "an activation token's request",
          move |platform| {
            platform.request_activation_token(app_id.as_deref(), done);
          },
        );
      });
    }
    // `cx.measure_text` and `cx.add_font` use the fonts windows lay out with.
    cx.provide(event_loop.platform().text_system().clone());
    // `cx.icon_path` finds icons as windows draw them.
    cx.provide(event_loop.platform().icon_lookup());
    // Every window registers its tree, for a screen reader to read.
    cx.provide(crabshell_ui::Accessibility::default());
    let state = Rc::new(RefCell::new(PerOutput::new()));
    let outputs = cx.signal(event_loop.platform().outputs().cloned().collect::<Vec<_>>());
    let service = cx.provide(Service {
      outputs: outputs.read_only(),
      persisted: Rc::new(Persisted::new(cx.owner(), saved)),
      stored: {
        let (idle, signal) = (idle_inserter(&event_loop), event_loop.signal());
        Stored::new(cx.owner(), stored, move |write| {
          schedule(&idle, &signal, "cx.saved_state's write", move |_| write());
        })
      },
      per_output: Rc::clone(&state),
      scopes: Rc::default(),
      idle: idle_inserter(&event_loop),
      handle: {
        let weak = event_loop.handle().downgrade();
        Rc::new(move || weak.upgrade())
      },
      signal: event_loop.signal(),
      ipc: Ipc::new(&event_loop.handle(), ipc),
      root: cx.owner(),
      toplevels: Cell::new(None),
      window_manager: Cell::new(None),
      window_switcher: Cell::new(None),
      clipboard: Cell::new(None),
      control: OnceCell::new(),
      locked: Cell::new(false),
      screen_locked: cx.signal(false),
      alone: Cell::new(!beside),
      until_alone: RefCell::default(),
    });
    // Weak, so the services don't keep the shell's own service alive.
    let kept = Rc::downgrade(&service);
    crabshell_services::provide_launch_counts(&cx, move || {
      let counts = kept
        .upgrade()?
        .stored
        .signal(persist::LAUNCHES_KEY, Default::default());
      counts.ok()
    });
    if beside {
      event_loop.platform().set_alone(false);
      crabshell_services::set_alone(&cx, false);
      if let Some(service) = cx.service::<Service>() {
        service.ipc.set_alone(false);
      }
    }
    event_loop.platform().on_event(move |platform, event| {
      // First, so a per_output closure finds its output listed.
      set_if_changed(outputs, &platform.outputs().cloned().collect::<Vec<_>>());
      match event {
        Event::OutputAdded(output) => {
          per_output::added(&state, &mut Shown(platform), &output.name);
        }
        Event::OutputRemoved(output) => {
          // Another output of the same name may be announced
          // already, before this one's removal arrived.
          let announced: Vec<String> = platform
            .outputs()
            .map(|output| output.name.clone())
            .collect();
          per_output::removed(&state, &mut Shown(platform), &output.name, &announced);
        }
        Event::OutputChanged(_) => {}
        Event::WindowClosed(window) => {
          per_output::closed(&state, &mut Shown(platform), *window);
        }
      }
    });
    let mut shell = Shell {
      event_loop,
      started: Instant::now(),
      first_frame: false,
      switches: SwitchLog::default(),
      said_ready: false,
      session_locked: false,
      startup: Startup::Waiting,
      accessibility: false,
      cx,
    };
    if let Err(payload) = panic::catch_unwind(AssertUnwindSafe(|| root(&shell.cx))) {
      let message = panic_message(payload.as_ref());
      tracing::error!("the root closure panicked: {message}");
      // Dropping the shell frees whatever root made before it panicked.
      drop(shell);
      return Err(Error::RootPanicked(message));
    }
    shell.started = Instant::now();
    Ok(shell)
  }

  /// Runs one iteration of the event loop, waiting up to `timeout`
  /// (forever if `None`) for something to happen.
  ///
  /// # Errors
  ///
  /// If the connection to the compositor failed.
  pub fn dispatch(&mut self, timeout: Option<Duration>) -> Result<(), crabshell_wayland::Error> {
    let commits = self.event_loop.platform().stats().commits;
    self.event_loop.dispatch(timeout)?;
    if !self.first_frame && self.event_loop.platform().stats().commits > 0 {
      self.first_frame = true;
      let elapsed = self.started.elapsed();
      tracing::info!(
        ms = elapsed.as_secs_f64() * 1000.0,
        "first frame committed {:.1} ms after the shell started",
        elapsed.as_secs_f64() * 1000.0
      );
      if self.accessibility {
        crabshell_services::follow_accessibility(&self.cx);
      }
    }
    self.judge_startup();
    self.log_switch(commits);
    self.tell_ready();
    self.tell_locked();
    Ok(())
  }

  /// Moves the startup judgment on: when the first output is listed, asks
  /// for a sync, and when it is answered, judges. Popups don't count as
  /// something to show; they open from a window.
  fn judge_startup(&mut self) {
    let platform = self.event_loop.platform();
    self.startup = match self.startup {
      Startup::Waiting if platform.outputs().next().is_some() => Startup::Syncing(platform.sync()),
      Startup::Syncing(ticket) if platform.synced(ticket) => {
        let windows = platform.windows().any(|(_, window)| !window.is_popup());
        let only_panicked = self
          .cx
          .service::<Service>()
          .is_some_and(|service| service.per_output.borrow().only_panicked());
        if only_panicked && !windows {
          Startup::NothingToShow
        } else {
          Startup::Passed
        }
      }
      startup => startup,
    };
  }

  /// Follows the supervisor on `stream`: tells it when the shell is
  /// ready, and on `handoff` writes the `cx.session_state` values to
  /// `file` and runs on until told `exit`, when it exits with 0.
  pub(crate) fn follow_supervisor(&mut self, stream: UnixStream, file: Option<std::path::PathBuf>) {
    let Some(service) = self.cx.service::<Service>() else {
      return;
    };
    match stream.try_clone() {
      Ok(writer) => {
        control::send(&writer, "can-hand-off");
        let _ = service.control.set(writer);
      }
      Err(error) => tracing::warn!(%error, "can't answer the supervisor"),
    }
    let cx = self.cx.clone();
    let save = move |cx: &Cx| {
      // The new shell reads the state file as it starts.
      service.stored.finish();
      let mut values = service.persisted.save();
      if let Some(state) = crabshell_services::save_state(cx) {
        values.insert(persist::SERVICES_KEY.to_owned(), state);
      }
      if let Some(file) = &file
        && let Err(error) = persist::write(file, &values)
      {
        tracing::error!(path = %file.display(), %error, "can't save the cx.session_state values");
      }
    };
    control::listen(&self.event_loop.handle(), stream, move |command| {
      match command {
        control::Command::Handoff => {
          if cx
            .service::<Service>()
            .is_some_and(|service| service.locked.get())
          {
            if let Some(service) = cx.service::<Service>()
              && let Some(writer) = service.control.get()
            {
              control::send(writer, "locked");
            }
            tracing::info!("the session is locked; deferring the reload until it unlocks");
            return;
          }
          save(&cx);
          if let Some(service) = cx.service::<Service>()
            && let Some(writer) = service.control.get()
          {
            control::send(writer, "saved");
          }
          tracing::info!("saved for a reload; running on until the new shell is ready");
          return;
        }
        control::Command::Alone => {
          if let Some(service) = cx.service::<Service>() {
            service.go_alone(&cx);
          }
          return;
        }
        control::Command::Exit => {
          if cx
            .service::<Service>()
            .is_some_and(|service| service.locked.get())
          {
            if let Some(service) = cx.service::<Service>()
              && let Some(writer) = service.control.get()
            {
              control::send(writer, "locked");
            }
            tracing::info!("the session is locked; deferring exit until it unlocks");
            return;
          }
          stop_services(&cx);
          tracing::info!("the new shell is ready; exiting");
        }
      }
      exit_process(0);
    });
  }

  /// On SIGTERM or SIGINT, stops the programs the config started and
  /// removes the IPC socket, as an exit for a reload does, then ends by
  /// that signal, as the shell did before. The handler only writes to a
  /// pipe the loop reads; no signal is blocked, since the programs the
  /// shell starts would inherit that.
  fn follow_signals(&mut self) {
    use signal_hook::consts::{SIGINT, SIGTERM};
    for signal in [SIGTERM, SIGINT] {
      let pipe = std::os::unix::net::UnixStream::pair().and_then(|(read, write)| {
        read.set_nonblocking(true)?;
        signal_hook::low_level::pipe::register(signal, write)?;
        Ok(read)
      });
      let read = match pipe {
        Ok(read) => read,
        Err(error) => {
          tracing::warn!(%error, signal, "can't follow a signal, so it ends the shell at once");
          continue;
        }
      };
      let cx = self.cx.clone();
      let source = Generic::new(read, Interest::READ, Mode::Level);
      let added = self
        .event_loop
        .handle()
        .insert_source(source, move |_, _, _| {
          tracing::info!(
            signal,
            "told to end by a signal; stopping the config's programs"
          );
          if let Some(service) = cx.service::<Service>() {
            service.ipc.remove_socket();
          }
          crabshell_services::stop_programs(&cx);
          remove_clipboard_files(&cx);
          if let Err(error) = signal_hook::low_level::emulate_default_handler(signal) {
            tracing::error!(%error, "couldn't end by the signal");
          }
          exit_process(128 + signal);
        });
      if let Err(error) = added {
        tracing::warn!(%error, signal, "can't follow a signal, so it ends the shell at once");
      }
    }
  }

  /// Says `ready` to the supervisor once every panel shown has drawn a
  /// frame, or, with none shown, once the startup judgment passed.
  fn tell_ready(&mut self) {
    if self.said_ready {
      return;
    }
    let Some(service) = self.cx.service::<Service>() else {
      return;
    };
    let Some(writer) = service.control.get() else {
      return;
    };
    let platform = self.event_loop.platform();
    let panels = platform
      .windows()
      .filter(|(_, window)| !window.is_popup())
      .filter_map(|(id, _)| platform.window_info(id))
      .map(|info| (info.shown, info.commits));
    let taking_over = crabshell_services::taking_over(&self.cx);
    if control::ready(panels, self.startup == Startup::Passed, taking_over) {
      control::send(writer, "ready");
      self.said_ready = true;
    }
  }

  /// Tells the supervisor when a session lock begins or finishes
  /// unlocking, so a reload waits rather than exiting while locked.
  fn tell_locked(&mut self) {
    let locked = self.event_loop.platform().session_locked();
    if locked == self.session_locked {
      return;
    }
    self.session_locked = locked;
    let Some(service) = self.cx.service::<Service>() else {
      return;
    };
    service.locked.set(locked);
    // Set after this dispatch's flush, so a wakeup runs its effects.
    service.screen_locked.set(locked);
    service.signal.wakeup();
    if let Some(writer) = service.control.get() {
      control::send(writer, if locked { "locked" } else { "unlocked" });
    }
  }

  /// Logs how long a workspace switch took to reach the screen, once a
  /// dispatch made the commit that shows it. `commits` is the count from
  /// before this dispatch. A config that never asked for `cx.sway()` has
  /// no switches, and this doesn't connect to Sway to look.
  fn log_switch(&mut self, commits: u64) {
    let changed_at = Sway::started(&self.cx).and_then(|sway| sway.changed_at());
    let platform = self.event_loop.platform();
    let after = platform.stats().commits;
    let drawing = || {
      platform.windows().any(|(id, window)| {
        window.has_damage() && platform.window_info(id).is_some_and(|info| info.configured)
      })
    };
    if let Some(event) = self
      .switches
      .after_dispatch(changed_at, commits, after, drawing)
    {
      let ms = event.elapsed().as_secs_f64() * 1000.0;
      tracing::info!(ms, "workspace switch on screen in {ms:.1} ms");
    }
  }

  /// Runs the event loop until the connection is lost, then logs it and
  /// exits with [`EXIT_NO_COMPOSITOR`].
  ///
  /// When the first output is listed, the shell asks the compositor for a
  /// sync, which it answers after describing every output it announced
  /// with that one. If by then every `per_output` closure panicked and no
  /// other window was made, it logs that the shell has nothing to show
  /// and exits with [`EXIT_ROOT_PANICKED`], so a supervisor can fall back
  /// to a config that works. A closure that panics for an output
  /// announced later is only logged.
  pub fn run(mut self) -> ! {
    loop {
      if let Err(error) = self.dispatch(None) {
        stop_services(&self.cx);
        tracing::error!(%error, "the shell stops");
        exit_process(EXIT_NO_COMPOSITOR);
      }
      if self.startup == Startup::NothingToShow {
        stop_services(&self.cx);
        tracing::error!(
          "every per_output closure panicked at startup, so the shell has nothing to show; exiting"
        );
        exit_process(EXIT_ROOT_PANICKED);
      }
    }
  }

  /// The platform: its outputs, windows and counters. Its
  /// [`on_event`](Platform::on_event) listener is `per_output`'s: setting
  /// another replaces it, and `per_output` stops hearing of outputs.
  pub fn platform(&mut self) -> &mut Platform {
    self.event_loop.platform()
  }

  /// The root context, the one `root` was given.
  pub fn cx(&self) -> &Cx {
    &self.cx
  }
}

impl Drop for Shell {
  fn drop(&mut self) {
    // The services map holds per_output's state, whose builders hold
    // contexts, which hold the services map: clearing the builders
    // breaks that loop. Then everything under the root context goes.
    if let Some(service) = self.cx.service::<Service>() {
      let cleared = std::mem::replace(&mut *service.per_output.borrow_mut(), PerOutput::new());
      drop(cleared);
    }
    self.cx.owner().dispose();
  }
}

/// A request that waits to run on the platform.
type PlatformCall = Box<dyn FnOnce(&mut Platform)>;

/// What the shell keeps in the root context's services, so `cx` can reach
/// the platform from anywhere.
pub(crate) struct Service {
  /// What `cx.outputs` hands out, kept as the platform's list.
  outputs: ReadSignal<Vec<OutputInfo>>,
  /// What `cx.session_state` hands out, and saves on reload.
  persisted: Rc<Persisted>,
  /// What `cx.saved_state` hands out, and keeps in the config's state file.
  stored: Rc<Stored>,
  per_output: Rc<RefCell<PerOutput<WindowId>>>,
  /// Active `cx.popover` and `cx.lazy_window` scopes, for `cx.after_hidden`.
  pub(crate) scopes: Rc<RefCell<crate::hidden::Scopes>>,
  /// Puts a request in an idle callback, which gets the platform, while
  /// the loop is there. It holds the loop weakly, so a context kept
  /// somewhere doesn't keep the loop and its connection.
  pub(crate) idle: Idle,
  /// Wakes the loop so an idle callback runs soon, even if the request
  /// came from an effect, after this iteration's sources.
  pub(crate) signal: LoopSignal,
  /// The loop's handle, for sources added from a context, held weakly as
  /// `idle` holds it.
  handle: Handle<Platform>,
  /// What `cx.ipc` registers, and the socket it is called through.
  ipc: Rc<Ipc<Platform>>,
  /// The root context's owner, which outlasts every other.
  root: Owner,
  /// `cx.toplevels()`, once a config asked.
  toplevels: Cell<Option<Toplevels>>,
  /// `cx.window_manager()`, once a config asked.
  window_manager: Cell<Option<WindowManager>>,
  /// `cx.window_switcher()`, once a config asked.
  window_switcher: Cell<Option<WindowSwitcher>>,
  /// `cx.clipboard()`, once a config asked.
  clipboard: Cell<Option<Clipboard>>,
  /// The supervisor's socket, to write to, under `crabshell run`.
  control: OnceCell<UnixStream>,
  /// Whether any session lock holds the compositor, asked to, or waits
  /// for an unlock to finish.
  locked: Cell<bool>,
  /// `locked` as a signal, for `cx.desktop_visible`.
  screen_locked: Signal<bool>,
  /// False while the shell runs beside the one a reload replaces, until
  /// the supervisor says `alone`.
  alone: Cell<bool>,
  /// What only one process can hold, waiting for that: Hyprland's global
  /// shortcuts.
  until_alone: RefCell<Vec<(&'static str, PlatformCall)>>,
}

impl Service {
  /// Runs `f` with the platform, after the loop's current sources. A
  /// panic in it is logged; it doesn't end the shell.
  fn with_platform(&self, what: &'static str, f: impl FnOnce(&mut Platform) + 'static) {
    schedule(&self.idle, &self.signal, what, f);
  }

  /// [`with_platform`](Self::with_platform), once the shell runs alone.
  fn when_alone(&self, what: &'static str, f: impl FnOnce(&mut Platform) + 'static) {
    if self.alone.get() {
      self.with_platform(what, f);
    } else {
      self.until_alone.borrow_mut().push((what, Box::new(f)));
    }
  }

  /// The supervisor says the old shell is gone: what waited starts.
  fn go_alone(&self, cx: &Cx) {
    if self.alone.replace(true) {
      return;
    }
    tracing::info!("the old shell is gone; running alone");
    self.with_platform("going alone", |platform| platform.set_alone(true));
    crabshell_services::set_alone(cx, true);
    self.ipc.set_alone(true);
    let waiting = self.until_alone.take();
    for (what, f) in waiting {
      self.with_platform(what, f);
    }
  }

  /// How a handle shared by every caller reaches the loop: under the root
  /// owner, so it goes with the shell.
  fn requests(&self) -> ReadSignal<Requests> {
    let requests = self.root.signal(Requests {
      idle: Rc::clone(&self.idle),
      signal: self.signal.clone(),
    });
    requests.read_only()
  }
}

/// Every program's windows, from [`cx.toplevels()`](ShellExt::toplevels),
/// the shell's own floating windows included. It is `Copy`, so closures
/// capture it as they do a signal.
#[derive(Clone, Copy)]
pub struct Toplevels {
  list: ReadSignal<Vec<Toplevel>>,
  recent: ReadSignal<Vec<u64>>,
  /// `None` on a context the shell didn't set up.
  requests: Option<ReadSignal<Requests>>,
}

impl Toplevels {
  /// Every window, in the order the compositor announced them. Empty
  /// until the compositor answers, and without the protocol. On Hyprland
  /// and Sway each one's `workspace` and `rect` come from the compositor's
  /// IPC, which the first `cx.toplevels()` connects to, and on niri its
  /// `workspace`, niri's id for it.
  pub fn list(&self) -> ReadSignal<Vec<Toplevel>> {
    self.list
  }

  /// The id of every window in [`list`](Self::list), the most recently
  /// focused first, as a window switcher orders them. The shell keeps it
  /// from the compositor's `activated` changes, so it works the same on
  /// every compositor; a window closed leaves it. Windows not focused
  /// since the shell started follow, by Hyprland's own focus history
  /// there, and in list order elsewhere, after the focused one.
  pub fn recent(&self) -> ReadSignal<Vec<u64>> {
    self.recent
  }

  /// Asks the compositor to focus window `id`, switching to its
  /// workspace: the way a window switcher focuses its pick on Sway,
  /// Hyprland (whatever `misc:focus_on_activate` says) and niri. It goes
  /// at the end of the turn, once none of the shell's windows holds the
  /// keyboard exclusively, since Hyprland refuses the focus while one
  /// does; so a switcher calls it and closes itself in the same handler.
  /// Here and below, an id that isn't listed is ignored.
  pub fn activate(&self, id: u64) {
    self.send("toplevels.activate", move |platform| {
      platform.activate_toplevel(id);
    });
  }

  /// A list with no shell behind it, whose requests go nowhere.
  #[cfg(test)]
  pub(crate) fn detached(
    list: ReadSignal<Vec<Toplevel>>,
    recent: ReadSignal<Vec<u64>>,
  ) -> Toplevels {
    Toplevels {
      list,
      recent,
      requests: None,
    }
  }

  /// Asks window `id` to close. Its program may ask the user first.
  pub fn close(&self, id: u64) {
    self.send("toplevels.close", move |platform| {
      platform.close_toplevel(id)
    });
  }

  /// Asks the compositor to maximize window `id`, or to stop. Sway
  /// ignores it.
  pub fn set_maximized(&self, id: u64, maximized: bool) {
    self.send("toplevels.set_maximized", move |platform| {
      platform.set_toplevel_maximized(id, maximized);
    });
  }

  /// Asks the compositor to minimize window `id`, or to stop. Sway
  /// ignores it, and Hyprland, which has no minimized state, only reports
  /// it as its `minimized` IPC event.
  pub fn set_minimized(&self, id: u64, minimized: bool) {
    self.send("toplevels.set_minimized", move |platform| {
      platform.set_toplevel_minimized(id, minimized);
    });
  }

  /// Asks the compositor to make window `id` fullscreen, on an output of
  /// its choosing, or to stop.
  pub fn set_fullscreen(&self, id: u64, fullscreen: bool) {
    self.send("toplevels.set_fullscreen", move |platform| {
      platform.set_toplevel_fullscreen(id, fullscreen);
    });
  }

  fn send(&self, what: &'static str, f: impl FnOnce(&mut Platform) + 'static) {
    request(self.requests, what, f);
  }
}

/// The compositor's workspaces, from
/// [`cx.window_manager()`](ShellExt::window_manager), as Quickshell's
/// `WindowManager` has them: windowsets, each in a projection shown on
/// some outputs. It is `Copy`, so closures capture it as they do a
/// signal.
#[derive(Clone, Copy)]
pub struct WindowManager {
  windowsets: ReadSignal<Vec<Windowset>>,
  projections: ReadSignal<Vec<WindowsetProjection>>,
  /// `None` on a context the shell didn't set up.
  requests: Option<ReadSignal<Requests>>,
}

impl WindowManager {
  /// Every windowset, in the order the compositor announced them. Empty
  /// until the compositor answers, and without the protocol.
  pub fn windowsets(&self) -> ReadSignal<Vec<Windowset>> {
    self.windowsets
  }

  /// Every projection, in the order the compositor announced them.
  pub fn projections(&self) -> ReadSignal<Vec<WindowsetProjection>> {
    self.projections
  }

  /// The windowsets in the projections shown on `output`, such as
  /// `"DP-1"`, as Quickshell's `ScreenProjection` gives them: what a bar
  /// on that output lists, without the hidden ones the protocol says not
  /// to show. Read in a binding, it reruns when they change. Empty once
  /// the shell is gone.
  pub fn windowsets_on(&self, output: &str) -> Vec<Windowset> {
    let shown: Vec<u64> = self
      .projections
      .try_with(|all| {
        let on = all
          .iter()
          .filter(|projection| projection.outputs.iter().any(|o| o == output));
        on.map(|projection| projection.id).collect()
      })
      .unwrap_or_default();
    self
      .windowsets
      .try_with(|all| {
        let on = all
          .iter()
          .filter(|set| !set.hidden && set.projection.is_some_and(|id| shown.contains(&id)));
        on.cloned().collect()
      })
      .unwrap_or_default()
  }

  /// Asks the compositor to show windowset `id`. Here and below, an id
  /// that isn't listed is ignored, the compositor ignores what the
  /// windowset's `can_` fields leave out, and the requests made in one
  /// turn of the loop reach the compositor together.
  pub fn activate(&self, id: u64) {
    request(self.requests, "window_manager.activate", move |platform| {
      platform.activate_windowset(id);
    });
  }

  /// Asks the compositor to stop showing windowset `id`.
  pub fn deactivate(&self, id: u64) {
    request(
      self.requests,
      "window_manager.deactivate",
      move |platform| {
        platform.deactivate_windowset(id);
      },
    );
  }

  /// Asks the compositor to remove windowset `id`.
  pub fn remove(&self, id: u64) {
    request(self.requests, "window_manager.remove", move |platform| {
      platform.remove_windowset(id);
    });
  }

  /// Asks the compositor to move windowset `id` to projection
  /// `projection`, as Quickshell's `setProjection`.
  pub fn assign(&self, id: u64, projection: u64) {
    request(self.requests, "window_manager.assign", move |platform| {
      platform.assign_windowset(id, projection);
    });
  }

  /// Asks the compositor for a new windowset in projection `projection`,
  /// named `name` if it agrees. A name past 4000 bytes or with a NUL byte
  /// is refused and logged.
  pub fn create_windowset(&self, projection: u64, name: impl Into<String>) {
    let name = name.into();
    request(
      self.requests,
      "window_manager.create_windowset",
      move |platform| {
        platform.create_windowset(projection, name);
      },
    );
  }
}

/// Runs `f` with the platform soon, unless the handle's shell went.
pub(crate) fn request(
  requests: Option<ReadSignal<Requests>>,
  what: &'static str,
  f: impl FnOnce(&mut Platform) + 'static,
) {
  if let Some(requests) = requests {
    requests.try_with(|requests| schedule(&requests.idle, &requests.signal, what, f));
  }
}

/// Removes the IPC socket and stops the programs the config started,
/// before the shell exits.
fn stop_services(cx: &Cx) {
  if let Some(service) = cx.service::<Service>() {
    service.ipc.remove_socket();
    service.stored.finish();
  }
  remove_clipboard_files(cx);
  crabshell_services::stop_programs(cx);
}

/// Removes the clipboard history's image files, as the shell exits.
fn remove_clipboard_files(cx: &Cx) {
  if let Some(clipboard) = cx
    .service::<Service>()
    .and_then(|service| service.clipboard.get())
  {
    clipboard.remove_files();
  }
}

/// Sets `list` to `now` only if it differs, so nothing that reads it
/// reruns for the same list.
fn set_if_changed<T: Clone + PartialEq + 'static>(list: Signal<Vec<T>>, now: &[T]) {
  if list.try_with(|old| old.as_slice() != now) == Some(true) {
    list.try_set(now.to_vec());
  }
}

/// How a [`Toplevels`], [`WindowManager`] or [`Clipboard`] reaches the
/// platform: the shell's loop.
pub(crate) struct Requests {
  idle: Idle,
  signal: LoopSignal,
}

/// Inserts an idle callback into the loop, if it is still there.
type Idle = Rc<dyn Fn(Box<dyn FnOnce(&mut Platform)>)>;

/// An [`Idle`] for `event_loop`'s loop, holding it weakly. (calloop
/// doesn't let the weak handle's type be named, so a closure keeps it.)
fn idle_inserter(event_loop: &EventLoop) -> Idle {
  let weak = event_loop.handle().downgrade();
  Rc::new(move |f: Box<dyn FnOnce(&mut Platform)>| {
    if let Some(handle) = weak.upgrade() {
      handle.insert_idle(f);
    }
  })
}

/// Runs `f` with the platform in an idle callback, if the loop is still
/// there, catching a panic in it.
pub(crate) fn schedule(
  idle: &Idle,
  signal: &LoopSignal,
  what: &'static str,
  f: impl FnOnce(&mut Platform) + 'static,
) {
  idle(Box::new(move |platform: &mut Platform| {
    if let Err(payload) = panic::catch_unwind(AssertUnwindSafe(|| f(platform))) {
      tracing::error!("{what} panicked: {}", panic_message(payload.as_ref()));
    }
  }));
  signal.wakeup();
}

/// The platform as `per_output` uses it.
struct Shown<'a>(&'a mut Platform);

impl Host for Shown<'_> {
  type Id = WindowId;

  fn add_window(&mut self, window: Window) -> WindowId {
    self.0.add_window(window)
  }

  fn remove_window(&mut self, id: WindowId) {
    self.0.remove_window(id);
  }
}

/// What a context can ask of the shell. In the prelude, so `cx.per_output`
/// works with no other import.
pub trait ShellExt {
  /// Calls `f` for every output there is now and every one that appears
  /// later, and shows the windows it returns on it.
  ///
  /// Each output's call runs under a child owner of this context: when
  /// the output goes, that owner is disposed, so its windows and
  /// everything `f` created are dropped. If the compositor closes one of
  /// them, the rest go too, and nothing is built for that output until it
  /// is announced again. When this context's own owner is disposed, the
  /// call ends and every window it built goes. A panic in `f` is logged
  /// with its path, such as `per_output[DP-1] (called at src/main.rs:4)`,
  /// and the other outputs carry on. If every closure panics for the
  /// outputs there at startup and no other window was made, [`run`] exits
  /// with [`EXIT_ROOT_PANICKED`].
  ///
  /// Call it from the root closure, or from inside another `per_output`'s
  /// `f`. Called from an effect, it would start another set of windows
  /// each time the effect runs.
  #[track_caller]
  fn per_output<W: IntoPanels>(&self, f: impl Fn(&Cx, &Output) -> W + 'static);

  /// Every output the compositor announced, in the order they came, as
  /// Quickshell's `Quickshell.screens`: each one's name, description,
  /// make and model, place and size in logical pixels, scale, physical
  /// size and transform. It changes as an output comes, goes or tells
  /// something new, such as a scale the user set, so a binding that reads
  /// it follows. An output is listed before `per_output` builds for it.
  /// Every caller shares one list, which lives as long as the shell.
  ///
  /// ```no_run
  /// use crabshell::prelude::*;
  ///
  /// fn bar(cx: &Cx, output: &Output) -> PanelWindow {
  ///     let outputs = cx.outputs();
  ///     let name = output.name();
  ///     PanelWindow::new(output).child(Text::new(move || {
  ///         outputs.with(|all| match all.iter().find(|info| info.name == name) {
  ///             Some(info) => format!("{} at {}", info.model, info.fractional_scale),
  ///             None => String::new(),
  ///         })
  ///     }))
  /// }
  /// ```
  fn outputs(&self) -> ReadSignal<Vec<OutputInfo>>;

  /// One output of [`outputs`](Self::outputs) by name, a value or a
  /// closure: its size, place and scale in logical pixels, or `None`
  /// while there is no such output. The memo goes with this context.
  ///
  /// ```no_run
  /// use crabshell::prelude::*;
  ///
  /// fn bar(cx: &Cx, output: &Output) -> PanelWindow {
  ///     let info = cx.output_info(output.name());
  ///     let width = move || info.with(|info| info.as_ref().map_or(1920, |info| info.width));
  ///     PanelWindow::new(output).child(Text::new(move || format!("{} px wide", width())))
  /// }
  /// ```
  #[track_caller]
  fn output_info(&self, name: impl IntoProp<String>) -> Memo<Option<OutputInfo>>;

  /// The logical size of an output's work area, named by a value or a
  /// closure: what other layers' exclusive zones, such as a bar's, leave
  /// of it. `None` until the compositor says and while there is no such
  /// output. No protocol gives its position, but a window anchored to all
  /// four edges is placed in it, so size content with this and let the
  /// anchors place it. While any of these lives, each output holds an
  /// unmapped layer surface the compositor configures only when the work
  /// area may change, so it wakes nothing at rest; the last one going
  /// destroys them. The memo goes with this context.
  ///
  /// ```no_run
  /// use crabshell::prelude::*;
  ///
  /// fn overlay(cx: &Cx, output: &Output) -> PanelWindow {
  ///     let area = cx.work_area(output.name());
  ///     let side = move || area.get().map_or(400.0, |(w, h)| w.min(h) as f32 / 2.0);
  ///     PanelWindow::new(output)
  ///         .anchors(Edge::Top | Edge::Bottom | Edge::Left | Edge::Right)
  ///         .child(Column::new().style(move || Style::new().width(side()).height(side())))
  /// }
  /// ```
  #[track_caller]
  fn work_area(&self, output: impl IntoProp<String>) -> Memo<Option<(u32, u32)>>;

  /// The name of the output that has the keyboard focus, where a dialog
  /// or an OSD shows: the focused monitor on Hyprland, the focused
  /// workspace's output on niri and Sway, read from the compositor's IPC,
  /// and elsewhere the first output of the window
  /// `wlr-foreign-toplevel-management` says is focused. `None` until the
  /// compositor says, and while no window has the focus elsewhere.
  ///
  /// ```no_run
  /// use crabshell::prelude::*;
  ///
  /// crabshell::run(|cx| {
  ///     let focused = cx.focused_output();
  ///     cx.per_output(move |_cx, output| {
  ///         let name = output.name();
  ///         let here = move || focused.get().as_deref() == Some(name.as_str());
  ///         PanelWindow::new(output).child(Text::new("focused").visible(here))
  ///     });
  /// });
  /// ```
  fn focused_output(&self) -> Memo<Option<String>>;

  /// Shows `window`, a floating window, for as long as this context
  /// lives: when its owner is disposed, the window goes. Its `visible`
  /// shows and hides it meanwhile.
  fn floating(&self, window: FloatingWindow);

  /// Shows the panels `build` gives for each output while `open` is true,
  /// as [popovers](crabshell_ui::PanelWindow::popover) that move in and
  /// out as `reveal` says, and frees them, with everything `build` made,
  /// once they have moved out after `open` turns false: after the exit
  /// transition's [`duration`](crabshell_ui::Transition::duration) and
  /// delay, or at once for `Transition::new(0)`.
  /// Nothing of them exists while closed, so a closed popover costs
  /// nothing. Escape closes it, and so does a click elsewhere where the
  /// compositor has `hyprland-focus-grab-v1`, through the popover's own
  /// grab; closing, it lets go of the keyboard, the grab and every click
  /// by itself. A button on a bar toggles it without a grab on the bar; on
  /// Hyprland 0.57 a bar given `.focus_grab(open)` closed the popover as it
  /// opened. A panic in `build` is logged as
  /// [`per_output`](Self::per_output)'s are.
  ///
  /// The [`Popover`] it gives says whether the panels are there, for
  /// content that must stay until they have moved out, and takes an
  /// `on_close` that runs once they are freed.
  ///
  /// ```no_run
  /// use crabshell::prelude::*;
  ///
  /// crabshell::run(|cx| {
  ///     let open = cx.signal(false);
  ///     let query = cx.signal(String::new());
  ///     cx.ipc_toggle("dashboard", open);
  ///     let reveal = Reveal::slide(Edge::Top).exit(Transition::new(0));
  ///     cx.popover(open, reveal, |_cx, output| {
  ///         PanelWindow::new(output)
  ///             .anchors(Edge::Top)
  ///             .width(400)
  ///             .height(300)
  ///             .child(Text::new("dashboard"))
  ///     })
  ///     .on_close(move |_| query.set(String::new()));
  ///     cx.per_output(move |_cx, output| {
  ///         let toggle = move |_: &Cx| open.update(|open| *open = !*open);
  ///         PanelWindow::new(output)
  ///             .anchors(Edge::Top | Edge::Left | Edge::Right)
  ///             .height(30)
  ///             .child(Button::new(Text::new("dashboard")).on_click(toggle))
  ///     });
  /// });
  /// ```
  #[track_caller]
  fn popover<W: IntoPanels>(
    &self,
    open: Signal<bool>,
    reveal: impl IntoProp<Reveal>,
    build: impl Fn(&Cx, &Output) -> W + 'static,
  ) -> Popover;

  /// Builds the windows `build` gives only while `active`, a value or a
  /// closure, is true, as Quickshell's `LazyLoader`: each time it turns
  /// true, `build` runs under a child owner of this context, and when it
  /// turns false that owner is disposed, so the windows and everything
  /// `build` made go, timers and services included. `build` returns a
  /// [`PanelWindow`](crabshell_ui::PanelWindow), several, a
  /// [`FloatingWindow`], a [`SessionLock`], or `()` after calling
  /// [`per_output`](Self::per_output), [`popover`](Self::popover) or
  /// [`floating`](Self::floating) itself. Called inside a `per_output`
  /// builder, a panel on that output goes with it and comes back with it.
  /// A panic in `build` is logged as
  /// `cx.lazy_window at <file:line> panicked`, and nothing shows until
  /// `active` turns true again; one in `active` is logged by its memo and
  /// counts as false.
  ///
  /// ```no_run
  /// use crabshell::prelude::*;
  ///
  /// crabshell::run(|cx| {
  ///     let osd = cx.signal(false);
  ///     cx.ipc_toggle("osd", osd);
  ///     cx.per_output(move |cx, output| {
  ///         let here = output.clone();
  ///         cx.lazy_window(move || osd.get(), move |_cx| {
  ///             PanelWindow::new(&here).anchors(Edge::Bottom).height(60).child(Text::new("volume"))
  ///         });
  ///         PanelWindow::new(output).anchors(Edge::Top | Edge::Left | Edge::Right).height(30)
  ///     });
  /// });
  /// ```
  #[track_caller]
  fn lazy_window<W: IntoWindows>(
    &self,
    active: impl IntoProp<bool>,
    build: impl Fn(&Cx) -> W + 'static,
  );

  /// One `open` signal per name, for popovers of which at most one is
  /// open: setting one `true` sets the others `false`, so each closes as
  /// it would on Escape. Each is registered as
  /// [`ipc_toggle`](Self::ipc_toggle) does under its name, so
  /// `crabshell ipc launcher open` closes the dashboard. Each member is a
  /// popover of its own, with its own windows, so the part of the screen
  /// that takes clicks is the open member's panels and nothing else.
  ///
  /// ```no_run
  /// use crabshell::prelude::*;
  ///
  /// crabshell::run(|cx| {
  ///     let [dashboard, launcher] = cx.popover_group(["dashboard", "launcher"]);
  ///     cx.popover(dashboard, Reveal::slide(Edge::Top), |_cx, output| {
  ///         PanelWindow::new(output).anchors(Edge::Top).width(400).height(300)
  ///     });
  ///     cx.popover(launcher, Reveal::pop(), |_cx, output| {
  ///         PanelWindow::new(output).width(600).height(400)
  ///     });
  /// });
  /// ```
  #[track_caller]
  fn popover_group<const N: usize>(&self, names: [&str; N]) -> [Signal<bool>; N];

  /// Runs `f` once after `shown` turns false and the compositor has since
  /// presented a frame without the hidden panel, so a screen capture such
  /// as `grim` started from a button inside the panel doesn't catch it.
  ///
  /// `shown` is `true` while the panel is still showing and `false` once
  /// it is gone: a `Signal<bool>`, `ReadSignal<bool>`, `Memo<bool>`,
  /// [`Popover`], `bool`, or closure returning `bool`. Passing the
  /// `Signal<bool>` that drives a [`popover`](Self::popover) waits out
  /// that popover's exit transition too, not just for the signal to turn
  /// `false`. Called from inside a `popover` or `lazy_window` (such as a
  /// button's `on_click`), the wait attaches to its enclosing parent
  /// context so it survives the panel closing and passes that live context
  /// to `f`.
  ///
  /// Once `shown` is false and every destroy and pending draw in that turn
  /// has committed, the shell requests `wl_surface.frame` on one staying
  /// mapped surface per output (highest layer first) and runs `f` when all
  /// answer; if no staying mapped surface exists, it falls back to
  /// `wl_display.sync` after the destroying commit, which proves the
  /// compositor processed the unmap or destroy but can't prove a later
  /// scanout. If `shown` turns true again before that frame arrives, the
  /// wait cancels and arms again on the next hide. If the shell exits or
  /// the attaching context's owner is disposed first, `f` never runs and
  /// leaks nothing. A panic in `shown` or `f` is logged with the call site
  /// and widget path and the shell keeps running.
  ///
  /// ```no_run
  /// use crabshell::prelude::*;
  ///
  /// fn screenshot_button(open: Signal<bool>) -> Button {
  ///     Button::new(Text::new("Screenshot")).on_click(move |cx| {
  ///         open.set(false);
  ///         cx.after_hidden(open, |cx| {
  ///             cx.exec_detached(["grim", "/tmp/shot.png"]);
  ///         });
  ///     })
  /// }
  /// ```
  #[track_caller]
  fn after_hidden(&self, shown: impl crate::IntoHidden, f: impl FnOnce(&Cx) + 'static);

  /// Lets `crabshell ipc <target> toggle`, `open` and `close` set `open`,
  /// as a popover's. Each sets it only when that changes it.
  #[track_caller]
  fn ipc_toggle(&self, target: &str, open: Signal<bool>);

  /// Whether the user has been idle for `timeout`: `true` once no key,
  /// pointer or touch input came for that long, and `false` again as soon
  /// as one does. The compositor says when, so nothing wakes the shell
  /// meanwhile, and windows that inhibit idle, such as a playing video or
  /// a bar's `inhibit_idle`, hold it off. The watch ends when this
  /// context's owner goes. Without `ext-idle-notify-v1` it stays `false`,
  /// and that is logged.
  fn idle_monitor(&self, timeout: Duration) -> ReadSignal<bool>;

  /// Tints every output toward `kelvin`, a value or a closure, while it
  /// gives `Some`: 6500 shows colors as they are and lower is warmer, from
  /// 1000, as `wlsunset -t 4500` gives a constant 4500 K. `None`, or this
  /// context going, gives the outputs back their own colors. It changes
  /// the gamma only when the value does, so it wakes nothing at rest. The
  /// compositor lets one program hold an output's gamma: one it refuses,
  /// as while wlsunset runs, is logged and skipped, and a shell a reload
  /// starts waits until the old one is gone. One night light at a time;
  /// the last value set wins. Without `wlr-gamma-control-unstable-v1`
  /// nothing changes, and that is logged once.
  ///
  /// ```no_run
  /// use crabshell::prelude::*;
  ///
  /// crabshell::run(|cx| {
  ///     let night = cx.saved_state("night", false);
  ///     cx.night_light(move || night.get().then_some(4500));
  ///     cx.ipc("night", "toggle", move |_| {
  ///         night.update(|on| *on = !*on);
  ///         Ok(String::new())
  ///     });
  /// });
  /// ```
  fn night_light(&self, kelvin: impl IntoProp<Option<u32>>);

  /// Whether the user holds the compositor's binding for `app_id`'s
  /// global shortcut `name`: `true` from press to release, and a press
  /// shows for at least one flush. On Hyprland,
  /// `bind = SUPER, D, global, crabshell:launcher` binds it. Calls with the
  /// same app id and name share one registration, with the first one's
  /// description. If another program registers the same pair, Hyprland ends
  /// the connection of whichever comes second, so pick an app id of the
  /// config's own. The watch ends with this context's owner. Without
  /// `hyprland-global-shortcuts-v1`, or with a NUL byte or more than 4000
  /// bytes in the strings, it stays `false` and that is logged.
  ///
  /// ```no_run
  /// use crabshell::prelude::*;
  ///
  /// crabshell::run(|cx| {
  ///     let held = cx.global_shortcut("crabshell", "launcher", "Show the launcher");
  ///     let open = cx.signal(false);
  ///     cx.effect(move || {
  ///         if held.get() {
  ///             open.update(|open| *open = !*open);
  ///         }
  ///     });
  ///     cx.floating(
  ///         FloatingWindow::new()
  ///             .visible(move || open.get())
  ///             .child(Text::new("launcher")),
  ///     );
  /// });
  /// ```
  fn global_shortcut(&self, app_id: &str, name: &str, description: &str) -> ReadSignal<bool>;

  /// Locks the session while `lock`'s `locked` is true, and gives `true`
  /// while the compositor says it is locked. Every output gets a surface
  /// built by `lock`'s `surface`. A refusal, as when another program holds
  /// the lock, is logged, written to `lock`'s
  /// [`refused`](SessionLock::refused) signal, and retried the next time
  /// `locked` turns true. Without `ext-session-lock-v1` it never locks,
  /// and that is logged once.
  ///
  /// If this context goes, or the shell exits or crashes, while locked, the
  /// session stays locked, as the protocol wants. So keep `locked` in a file
  /// under `$XDG_RUNTIME_DIR` with
  /// [`json_file`](crabshell_services::ServicesExt::json_file), and the next
  /// shell locks again. [`session_state`](Self::session_state) covers a reload only.
  ///
  /// ```no_run
  /// use crabshell::prelude::*;
  ///
  /// crabshell::run(|cx| {
  ///     let dir = std::env::var_os("XDG_RUNTIME_DIR").unwrap_or_default();
  ///     let locked = cx.json_file(std::path::Path::new(&dir).join("lock.json"), false);
  ///     // `crabshell ipc lock on`, as from an idle daemon.
  ///     cx.ipc("lock", "on", move |_| {
  ///         locked.set(true);
  ///         Ok(String::new())
  ///     });
  ///     cx.session_lock(
  ///         SessionLock::new()
  ///             .locked(move || locked.get())
  ///             .surface(move |_, output| {
  ///                 Button::new(Text::new(format!("unlock {}", output.name())))
  ///                     .on_click(move |_| locked.set(false))
  ///             }),
  ///     );
  /// });
  /// ```
  fn session_lock(&self, lock: SessionLock) -> ReadSignal<bool>;

  /// The main colors of the image file at `path`, most common first, as
  /// for a theme taken from a wallpaper: up to 2^`depth` of them, with
  /// `depth` clamped to 0..=8. The file is read as [`Image`] reads it,
  /// halved until its longer side is at most 128 pixels, and cut by
  /// median cut; see [`crabshell_render::quantize_colors`].
  ///
  /// It starts empty and fills once the colors are found, on a thread of
  /// its own, so a large image doesn't hold up the shell. A closure path
  /// is followed: when it changes, the colors are found again and
  /// replace the old ones, and an older path's never land after a newer
  /// one's. A file that can't be read is logged with its path and gives
  /// an empty list. Nothing is set once this context's owner goes.
  ///
  /// [`Image`]: crabshell_ui::Image
  #[track_caller]
  fn quantize_colors(&self, path: impl IntoProp<PathBuf>, depth: u8) -> ReadSignal<Vec<Color>>;

  /// Shares the wallpaper at `path`, a value or a closure, with the
  /// greeter: copies it into `/var/cache/crabshell-greeter`, the folder
  /// `sudo crabshell setup greeter` makes, where the greeter reads it with
  /// [`shared_wallpaper`](Self::shared_wallpaper). It copies when the path
  /// changes, and at the start only when the folder doesn't hold that
  /// picture yet, on a thread of its own; nothing runs in between. The
  /// copy is readable by the folder's group. A PNG, JPEG, WebP, GIF or SVG
  /// file by its extension, up to 32 MiB, is copied; anything else, an
  /// empty path, and a missing folder are logged and skipped. A panic in
  /// the closure is logged as `cx.share_wallpaper (called at <file:line>)`
  /// and stops the sharing.
  ///
  /// ```no_run
  /// use std::path::PathBuf;
  ///
  /// use crabshell::prelude::*;
  ///
  /// fn wallpaper(cx: &Cx) {
  ///     let wall = cx.saved_state("wallpaper", PathBuf::from("/usr/share/backgrounds/default.png"));
  ///     cx.share_wallpaper(move || wall.get());
  /// }
  /// ```
  #[track_caller]
  fn share_wallpaper(&self, path: impl IntoProp<PathBuf>);

  /// Shares the wallpaper in `source` with the greeter, as
  /// [`share_wallpaper`](Self::share_wallpaper) does for a path, so a
  /// wallpaper compiled in with `include_bytes!` and shown with
  /// [`Wallpaper::from_source`](crate::Wallpaper::from_source) needs no
  /// temporary file. Takes an [`IconSource`], an `Option` of one, or a
  /// closure returning `Option<IconSource>`, matching
  /// `Wallpaper::from_source`.
  ///
  /// `IconSource::File` follows the same rules as `share_wallpaper`.
  /// `IconSource::Bytes` checks the format by its first bytes (PNG, JPEG,
  /// WebP, GIF or SVG) and the 32 MiB cap, and writes it as
  /// `wallpaper.<hash>.<extension>` (the 16-digit FNV-1a hash of the
  /// bytes), mode 640, through a partial file renamed into place, then
  /// points `wallpaper` at it and removes older pictures. At the next
  /// start, a matching link and file size skip the write without
  /// rereading the folder. `None` and an empty file path do nothing;
  /// `IconSource::Name`, `IconSource::Pixels`, unrecognized bytes, files
  /// past 32 MiB and a missing folder are logged and skipped. A panic in
  /// the closure is logged as
  /// `cx.share_wallpaper_source (called at <file:line>)` and stops the
  /// sharing.
  ///
  /// ```no_run
  /// use crabshell::prelude::*;
  ///
  /// const WALL: &[u8] = b"\x89PNG\r\n\x1a\n";
  ///
  /// fn wallpaper(cx: &Cx) {
  ///     cx.share_wallpaper_source(IconSource::Bytes(WALL));
  /// }
  /// ```
  #[track_caller]
  fn share_wallpaper_source(&self, source: impl IntoProp<Option<IconSource>>);

  /// The wallpaper a user's shell shared with
  /// [`share_wallpaper`](Self::share_wallpaper), for a greeter to show, or
  /// `None` when there is none: the folder is missing, which is logged
  /// with the setup command, nothing was shared yet, or the shared file
  /// isn't a picture of up to 32 MiB inside the folder, which is logged.
  fn shared_wallpaper(&self) -> Option<PathBuf>;
  /// Every program's windows, with their titles, app ids, outputs and
  /// states, and requests to focus, close, maximize, minimize and
  /// fullscreen them. Every caller shares one list, started on the first
  /// call, which lives as long as the shell and wakes it only when the
  /// compositor says a window changed. Without
  /// `wlr-foreign-toplevel-management` it stays empty, and that is logged.
  fn toplevels(&self) -> Toplevels;

  /// The window in [`toplevels`](Self::toplevels) that `notification`
  /// most likely came from, for a click that brings its app forward with
  /// [`Toplevels::activate`], or `None`. The first rule that matches any
  /// window decides, and among the windows it matches the focused one
  /// wins, else the first listed:
  ///
  /// 1. The window's app id and the notification's `desktop_entry` or
  ///    `app_name` lead to the same desktop entry, as
  ///    [`DesktopEntries::lookup`] finds one, or as an entry's name equals
  ///    the app name ignoring ASCII case. Visual Studio Code's "Visual
  ///    Studio Code" finds its `code` window this way.
  /// 2. The app id equals the desktop entry hint, with or without
  ///    `.desktop`, or the app name, counting only letters and digits and
  ///    ignoring case, so `Telegram Desktop` matches `TelegramDesktop` and
  ///    `Google Chrome` matches `google-chrome`. A reverse-DNS app id's
  ///    last part counts too, so `Firefox` matches `org.mozilla.firefox`,
  ///    and the hint's last part counts against a whole app id, but two
  ///    last parts never match each other, since the `desktop` in
  ///    `org.telegram.desktop` says nothing.
  /// 3. The window's title holds the app name, at least three characters,
  ///    as a whole word ignoring case: an Electron app whose app id says
  ///    nothing, or a terminal program such as `aerc` in a terminal titled
  ///    after it.
  ///
  /// A notification with neither field matches nothing, as does
  /// `notify-send` from a shell, which has no window. It reads the
  /// windows and the desktop entries as a binding does, and starts
  /// [`cx.desktop_entries()`](crabshell_services::ServicesExt::desktop_entries)
  /// on the first call.
  ///
  /// [`DesktopEntries::lookup`]: crabshell_services::DesktopEntries::lookup
  ///
  /// ```no_run
  /// use crabshell::prelude::*;
  ///
  /// fn open_app(cx: &Cx, notification: &Notification) {
  ///   if let Some(id) = cx.notification_toplevel(notification) {
  ///     cx.toplevels().activate(id);
  ///   }
  /// }
  /// ```
  fn notification_toplevel(&self, notification: &Notification) -> Option<u64>;

  /// The Alt+Tab window switcher's state, shared by every caller: whether
  /// it is open, the windows it offers in focus order and the one picked,
  /// so a config only draws the tiles. The first call registers
  /// `crabshell ipc switcher next`, `prev`, `toggle`, `accept` and
  /// `close`, which a compositor's Alt+Tab and Alt+Shift+Tab binds call,
  /// and accepts when Alt is let go in any of the shell's windows, so show
  /// the switcher in one that takes the keyboard, as `cx.popover` does.
  /// It lives as long as the shell.
  ///
  /// ```no_run
  /// use crabshell::prelude::*;
  ///
  /// const TILE: Style = Style::new().padding(8, 12).radius(6.0);
  /// const PICKED: Style = TILE.background(Color::rgb(0x45, 0x47, 0x5a));
  ///
  /// crabshell::run(|cx| {
  ///     let switcher = cx.window_switcher();
  ///     cx.popover(switcher.open(), Reveal::pop(), move |_cx, output| {
  ///         PanelWindow::new(output)
  ///             .fit_content(true)
  ///             .on_key(move |_cx, key| switcher.key(key))
  ///             .child(Row::new().children_keyed(
  ///                 move || switcher.windows().get(),
  ///                 |window| window.id,
  ///                 move |_cx, window| {
  ///                     let id = window.get_untracked().id;
  ///                     let picked = move || switcher.picked().get() == Some(id);
  ///                     Button::new(Text::new(move || window.get().title))
  ///                         .style(move || if picked() { PICKED } else { TILE })
  ///                         .on_click(move |_| {
  ///                             switcher.picked().set(Some(id));
  ///                             switcher.accept();
  ///                         })
  ///                 },
  ///             ))
  ///     });
  /// });
  /// ```
  #[track_caller]
  fn window_switcher(&self) -> WindowSwitcher;

  /// The compositor's workspaces through `ext-workspace-v1`, as
  /// Quickshell's `WindowManager`: windowsets, the projections they are
  /// shown in, and requests to activate, deactivate, remove, move and
  /// create them. Every caller shares one list, started on the first
  /// call, which lives as long as the shell and wakes it only when the
  /// compositor says a workspace changed. Without `ext-workspace-v1` it
  /// stays empty, and that is logged.
  ///
  /// ```no_run
  /// use crabshell::prelude::*;
  ///
  /// fn workspaces(cx: &Cx, output: &Output) -> Row {
  ///     let manager = cx.window_manager();
  ///     let name = output.name();
  ///     Row::new().children_keyed(
  ///         move || manager.windowsets_on(&name),
  ///         |set| set.id,
  ///         move |_, set| {
  ///             Button::new(Text::new(move || set.get().name))
  ///                 .on_click(move |_| manager.activate(set.get().id))
  ///         },
  ///     )
  /// }
  /// ```
  fn window_manager(&self) -> WindowManager;

  /// The clipboard: its text, a history of what was copied, and setting
  /// it. Through `ext-data-control-v1` it follows every copy, from any
  /// program, whether or not a shell window has the keyboard; without it,
  /// only while one has, and that is logged. The first call starts
  /// following it, so a config that never asks binds nothing.
  ///
  /// ```no_run
  /// use crabshell::prelude::*;
  ///
  /// fn last_copied(cx: &Cx) -> Text {
  ///     let text = cx.clipboard().text();
  ///     Text::new(move || text.get().unwrap_or_default())
  /// }
  /// ```
  fn clipboard(&self) -> Clipboard;

  /// Ends the shell with exit status `code`, as Quickshell's `Qt.quit()`:
  /// the programs the config started are stopped and the IPC socket
  /// removed first, then the shell exits. Under `crabshell run`, 0 ends
  /// the supervisor too, and any status but 0 and 2 starts the shell
  /// again. A greeter calls it once its session starts.
  fn exit(&self, code: i32) -> !;

  /// Asks `crabshell run` for a reload, as Quickshell's
  /// `Quickshell.reload`: it rebuilds the config if its sources changed,
  /// and starts the shell again either way, with this one running until
  /// the new one has drawn. Without the supervisor it is logged and
  /// nothing happens.
  fn reload(&self);

  /// Looks icon names up in `theme`, such as `"Adwaita"`. Without it, a
  /// shell from [`run`] uses GTK's `gtk-icon-theme-name` from
  /// `$XDG_CONFIG_HOME/gtk-3.0/settings.ini`, else `gtk-4.0`'s, else
  /// `hicolor`. Every window is repainted.
  fn set_icon_theme(&self, theme: impl Into<String>);

  /// Sets what windows draw with unless they ask for their own with
  /// `renderer`, as [`PanelWindow::renderer`](crabshell_ui::PanelWindow::renderer)
  /// does. [`RenderBackend::Cpu`] is the default; [`RenderBackend::Gpu`]
  /// draws through `vello` on `wgpu` when `crabshell` is built with the
  /// `gpu` feature and a compatible GPU adapter is present, falling back to
  /// CPU with a warning otherwise. `CRABSHELL_RENDERER=cpu|gpu` in the
  /// environment beats this call and every window's own. Each window it
  /// moves is repainted whole.
  ///
  /// The GPU device opens on a helper thread when the first window drawn on
  /// the GPU is drawn, which draws on the CPU until it is ready, and closes
  /// once no shown window is, so a GPU picker costs its memory while open.
  /// With NVIDIA's driver an open device held 350–490 MiB and woke the
  /// shell about 4 times a second. Keep the default and give the GPU only
  /// to a window whose frames are too slow on the CPU, such as a
  /// full-screen `WallPicker`.
  fn set_renderer(&self, backend: RenderBackend);

  /// Sets the default text hinting mode for fonts that don't specify one.
  /// [`TextHinting::Normal`](crabshell_ui::TextHinting::Normal) snaps glyph
  /// positions to whole pixels for sharper 1x text.
  fn set_text_hinting(&self, hinting: crabshell_ui::TextHinting);

  /// Sets the subpixel antialiasing layout for 1x CPU text on opaque
  /// backgrounds. [`SubpixelOrder::Auto`](crabshell_ui::SubpixelOrder::Auto)
  /// follows each output's `wl_output` subpixel geometry.
  fn set_subpixel_order(&self, order: crabshell_ui::SubpixelOrder);

  /// The file the icon theme resolves `name` to at `size` logical pixels,
  /// through the themes it inherits and `hicolor`, as an [`Icon`](crabshell_ui::Icon) finds
  /// it; `.is_some()` says the theme has the icon. An absolute path or a
  /// local `file://` URI gives that file if it is one. A file `Icon` would
  /// refuse, such as an SVG with a filter, gives `None` either way. It sees a
  /// [`set_icon_theme`](ShellExt::set_icon_theme) at once, but isn't
  /// reactive itself: keep the theme's name in a signal, call
  /// `set_icon_theme` before setting it, and read it in the binding that
  /// calls this. `None` without the shell [`run`] starts.
  fn icon_path(&self, name: &str, size: u32) -> Option<PathBuf>;

  /// The icon to draw for an app at `size` logical pixels: a window's
  /// app id or X11 class, a desktop entry's ID, a notification's
  /// `app_icon` or `desktop_entry`, or any icon name, path or `file://`
  /// URI. The first of these that is there wins:
  ///
  /// 1. A path or a local `file://` URI, `%xx` escapes undone, gives that
  ///    file if it is one, else `None`.
  /// 2. The desktop entry [`DesktopEntries::lookup`] finds: its icon file,
  ///    or its icon name in the theme.
  /// 3. `name` itself, then lowercased, as an X11 class such as `Spotify`
  ///    names its icon `spotify`, in the theme.
  /// 4. Each of those names with `-symbolic`, in the theme.
  ///
  /// `None` otherwise, so a config picks its own fallback:
  /// `.unwrap_or(IconSource::Name("application-x-executable".into()))`.
  /// Every file is checked as [`icon_path`](Self::icon_path) checks it,
  /// so a file an `Icon` would refuse counts as missing, a path or an
  /// entry's file as much as a theme's. A call in a binding runs again when the
  /// desktop entries change, so an icon found from the app id alone
  /// before the entries finish loading, a moment after the first frame,
  /// turns into the entry's once they do. The theme isn't followed:
  /// after [`set_icon_theme`](Self::set_icon_theme), read the theme's
  /// name in the binding as for `icon_path`. A name, as opposed to a path,
  /// starts [`cx.desktop_entries()`](crabshell_services::ServicesExt::desktop_entries)
  /// on the first call.
  ///
  /// [`DesktopEntries::lookup`]: crabshell_services::DesktopEntries::lookup
  ///
  /// ```no_run
  /// use crabshell::prelude::*;
  ///
  /// fn window_icon(cx: &Cx, window: Memo<Toplevel>) -> Icon {
  ///   let cx = cx.clone();
  ///   Icon::new(move || {
  ///     let found = cx.app_icon(&window.get().app_id, 24);
  ///     found.unwrap_or(IconSource::Name("application-x-executable".into()))
  ///   })
  ///   .size(24)
  /// }
  /// ```
  fn app_icon(&self, name: &str, size: u32) -> Option<IconSource>;

  /// A signal whose value survives a reload, but not a restart, logout or
  /// crash; [`saved_state`](Self::saved_state) keeps a setting on disk for
  /// those. `key` names it: asking again with the same key gives the same
  /// signal, which lives as long as the shell, not this context, so it
  /// outlasts an output unplugged and plugged back in. On a reload the
  /// shell saves it, and the next shell starts from the saved value. If
  /// that no longer fits `T`, as after an edit changed the type, `default`
  /// is used and that is logged once.
  ///
  /// ```no_run
  /// use crabshell::prelude::*;
  ///
  /// fn counter(cx: &Cx) -> Button {
  ///     let clicks = cx.session_state("clicks", 0_u32);
  ///     Button::new(Text::new(move || clicks.get().to_string()))
  ///         .on_click(move |_| clicks.update(|clicks| *clicks += 1))
  /// }
  /// ```
  fn session_state<T>(&self, key: &str, default: T) -> Signal<T>
  where
    T: Serialize + DeserializeOwned + 'static;

  /// A signal whose value survives restarts as well as reloads, kept in
  /// `$XDG_STATE_HOME/<name>/state.json` (`~/.local/state` without it),
  /// where `<name>` is the shell program's file name, the config crate's
  /// name. It starts from the saved value, or `default` when there is none
  /// or it no longer fits `T`. After a flush that changed any of these
  /// values, they are all written on a thread of their own, through a new
  /// file that replaces the old one. A file that doesn't parse or is over
  /// 1 MiB is logged once, moved to `state.json.bad`, and the defaults are
  /// used. The same key gives the same signal, which lives as long as the
  /// shell; the same key with another type is logged and gets a signal of
  /// this context that isn't kept. Its keys are apart from
  /// [`session_state`](Self::session_state)'s.
  ///
  /// ```no_run
  /// use crabshell::prelude::*;
  ///
  /// fn dark_toggle(cx: &Cx) -> Button {
  ///     let dark = cx.saved_state("dark", true);
  ///     Button::new(Text::new(move || if dark.get() { "dark" } else { "light" }.to_string()))
  ///         .on_click(move |_| dark.update(|dark| *dark = !*dark))
  /// }
  /// ```
  fn saved_state<T>(&self, key: &str, default: T) -> Signal<T>
  where
    T: Serialize + DeserializeOwned + 'static;

  /// Whether the desktop on `output`, such as `DP-1`, shows: `true` while
  /// its shown workspace holds no window, the user has given input in the
  /// last 5 minutes, as [`idle_monitor`](Self::idle_monitor) tells, and no
  /// session lock of this shell holds the screen. A desktop widget pauses
  /// its meters and animations while it is `false`.
  ///
  /// Windows come from Hyprland's, niri's or Sway's IPC when the shell runs
  /// under one, told by `HYPRLAND_INSTANCE_SIGNATURE`, `NIRI_SOCKET` or
  /// `SWAYSOCK`, and elsewhere from wlr-foreign-toplevel-management: any
  /// window on the output that isn't minimized covers it, so a compositor
  /// that keeps a hidden workspace's windows on its output counts them.
  /// Everything it follows is told by the compositor, so nothing wakes the
  /// shell while nothing changes. It lasts as long as this context. A lock
  /// another program holds isn't seen.
  ///
  /// ```no_run
  /// use crabshell::prelude::*;
  ///
  /// fn clock(cx: &Cx, output: &Output) -> Text {
  ///     let shown = cx.desktop_visible(&output.name());
  ///     let frames = cx.frames(move || shown.get());
  ///     Text::new(move || format!("{:.0}", frames.get().as_secs_f32()))
  /// }
  /// ```
  fn desktop_visible(&self, output: &str) -> ReadSignal<bool>;

  /// Lets the command line call `handler` as `crabshell ipc <target>
  /// <function> [args...]`, for as long as this context lives. It gets the
  /// arguments, and its `Ok` text is printed or its `Err` text reported
  /// as an error. `crabshell ipc` alone lists every target and function.
  ///
  /// Names are 1 to 64 ASCII letters, digits, `_`, `-` and `.`; others are
  /// refused and logged. Registering the same pair again replaces the
  /// older handler. It runs on the loop's thread, so the signals it sets
  /// show at once, and a slow one holds the whole shell up. A panic in it
  /// is logged, such as `ipc launcher.toggle (registered at
  /// src/main.rs:12:8) panicked`, and disables it. The socket is opened when
  /// the first handler registers.
  #[track_caller]
  fn ipc(
    &self,
    target: &str,
    function: &str,
    handler: impl Fn(&[String]) -> Result<String, String> + 'static,
  );
}

/// [`ShellExt::per_output`], with `at` for the call site its log lines
/// name.
pub(crate) fn per_output_at<W: IntoPanels>(
  cx: &Cx,
  f: impl Fn(&Cx, &Output) -> W + 'static,
  at: &'static Location<'static>,
) {
  let Some(service) = cx.service::<Service>() else {
    tracing::error!(
      "cx.per_output at {at} needs the shell crabshell::run starts; nothing is built"
    );
    return;
  };
  // When this context's owner goes, the builder's windows are removed
  // soon after, without waiting for an output to come or go.
  let on_dead = {
    let state = Rc::clone(&service.per_output);
    let (idle, signal) = (Rc::clone(&service.idle), service.signal.clone());
    Box::new(move || {
      schedule(&idle, &signal, "per_output's cleanup", move |platform| {
        per_output::sweep(&state, &mut Shown(platform));
      });
    })
  };
  let builder = service.per_output.borrow_mut().register(
    cx.clone(),
    Rc::new(move |cx: &Cx, output: &Output| f(cx, output).into_panels()),
    at,
    on_dead,
  );
  // The outputs there already are built for once the loop runs; the
  // ones announced later, when they are.
  let state = Rc::clone(&service.per_output);
  service.with_platform("per_output", move |platform| {
    let outputs: Vec<String> = platform
      .outputs()
      .map(|output| output.name.clone())
      .collect();
    per_output::existing(&state, &mut Shown(platform), builder, &outputs);
  });
}

/// [`ShellExt::ipc`], with `at` for the call site its log lines name.
pub(crate) fn ipc_at(
  cx: &Cx,
  target: &str,
  function: &str,
  handler: impl Fn(&[String]) -> Result<String, String> + 'static,
  at: &'static Location<'static>,
) {
  let Some(service) = cx.service::<Service>() else {
    return tracing::error!(
      "cx.ipc at {at} needs the shell crabshell::run starts; nothing is registered"
    );
  };
  service
    .ipc
    .register(cx, target, function, Box::new(handler), at);
}

impl ShellExt for Cx {
  #[track_caller]
  fn per_output<W: IntoPanels>(&self, f: impl Fn(&Cx, &Output) -> W + 'static) {
    per_output_at(self, f, Location::caller());
  }

  #[track_caller]
  fn popover<W: IntoPanels>(
    &self,
    open: Signal<bool>,
    reveal: impl IntoProp<Reveal>,
    build: impl Fn(&Cx, &Output) -> W + 'static,
  ) -> Popover {
    crate::popover::show(self, open, reveal.into_prop(), build, Location::caller())
  }

  #[track_caller]
  fn lazy_window<W: IntoWindows>(
    &self,
    active: impl IntoProp<bool>,
    build: impl Fn(&Cx) -> W + 'static,
  ) {
    crate::lazy::lazy_window(self, active.into_prop(), build, Location::caller());
  }

  #[track_caller]
  fn popover_group<const N: usize>(&self, names: [&str; N]) -> [Signal<bool>; N] {
    crate::popover::group(self, names, Location::caller())
  }

  #[track_caller]
  fn after_hidden(&self, shown: impl crate::IntoHidden, f: impl FnOnce(&Cx) + 'static) {
    crate::hidden::after_hidden(self, shown.into_hidden(), f, Location::caller());
  }

  #[track_caller]
  fn ipc_toggle(&self, target: &str, open: Signal<bool>) {
    crate::popover::ipc_toggle(self, target, open, Location::caller());
  }

  fn outputs(&self) -> ReadSignal<Vec<OutputInfo>> {
    match self.service::<Service>() {
      Some(service) => service.outputs,
      None => {
        tracing::error!("cx.outputs needs the shell crabshell::run starts; the list stays empty");
        self.signal(Vec::new()).read_only()
      }
    }
  }

  #[track_caller]
  fn output_info(&self, name: impl IntoProp<String>) -> Memo<Option<OutputInfo>> {
    let at = Location::caller();
    let (outputs, name) = (self.outputs(), name.into_prop().shared());
    let info = self.memo(move || {
      let name = name();
      outputs.with(|all| all.iter().find(|info| info.name == name).cloned())
    });
    info.named(format!("cx.output_info (called at {at})"))
  }

  #[track_caller]
  fn work_area(&self, output: impl IntoProp<String>) -> Memo<Option<(u32, u32)>> {
    let at = Location::caller();
    if self.service::<Service>().is_some() {
      // The flag goes unread: it ends the watch with this context.
      watch_flag(
        self,
        false,
        ["cx.work_area", "cx.work_area's cleanup"],
        |platform, _| Some(platform.watch_work_areas()),
        Platform::unwatch_work_areas,
      );
    }
    let (outputs, name) = (self.outputs(), output.into_prop().shared());
    let area = self.memo(move || {
      let name = name();
      outputs.with(|all| {
        let output = all.iter().find(|info| info.name == name);
        output.and_then(|info| info.work_area)
      })
    });
    area.named(format!("cx.work_area (called at {at})"))
  }

  fn focused_output(&self) -> Memo<Option<String>> {
    crate::desktop::focused_output(self, crate::desktop::Ipc::from_env())
  }

  fn floating(&self, window: FloatingWindow) {
    let names = ["cx.floating", "cx.floating's cleanup"];
    show_window(self, names, || Window::floating(self, window));
  }

  fn idle_monitor(&self, timeout: Duration) -> ReadSignal<bool> {
    watch_flag(
      self,
      false,
      ["cx.idle_monitor", "cx.idle_monitor's cleanup"],
      move |platform, idle| {
        platform.watch_idle(timeout, move |now| {
          idle.try_set(now);
        })
      },
      Platform::unwatch_idle,
    )
  }

  fn night_light(&self, kelvin: impl IntoProp<Option<u32>>) {
    let Some(service) = self.service::<Service>() else {
      tracing::error!("cx.night_light needs the shell crabshell::run starts; it does nothing");
      return;
    };
    let (idle, signal) = (Rc::clone(&service.idle), service.signal.clone());
    let gone = OnDispose(Some(Box::new(move || {
      schedule(&idle, &signal, "cx.night_light's cleanup", |platform| {
        platform.set_night_light(None);
      });
    })));
    self.owner().signal(gone);
    let (idle, signal) = (Rc::clone(&service.idle), service.signal.clone());
    let kelvin = kelvin.into_prop().shared();
    let effect = self.effect(move || {
      let kelvin = kelvin();
      schedule(&idle, &signal, "cx.night_light", move |platform| {
        platform.set_night_light(kelvin);
      });
    });
    effect.named("cx.night_light");
  }

  fn global_shortcut(&self, app_id: &str, name: &str, description: &str) -> ReadSignal<bool> {
    let [app_id, name, description] = [app_id, name, description].map(str::to_owned);
    // Hyprland ends the connection of a second program registering one.
    watch_flag(
      self,
      true,
      ["cx.global_shortcut", "cx.global_shortcut's cleanup"],
      move |platform, held| {
        platform.watch_shortcut(&app_id, &name, &description, move |now| {
          held.try_set(now);
        })
      },
      Platform::unwatch_shortcut,
    )
  }

  fn session_lock(&self, lock: SessionLock) -> ReadSignal<bool> {
    let Some(service) = self.service::<Service>() else {
      tracing::error!("cx.session_lock needs the shell crabshell::run starts; it never locks");
      return self.signal(false).read_only();
    };
    let lock = Lock::new(self, lock);
    let locked = lock.locked();
    let id = Rc::new(Cell::new(None));
    // Removed soon after this context's owner goes, which also frees it.
    let (idle, signal, held) = (
      Rc::clone(&service.idle),
      service.signal.clone(),
      Rc::clone(&id),
    );
    let gone = OnDispose(Some(Box::new(move || {
      schedule(
        &idle,
        &signal,
        "cx.session_lock's cleanup",
        move |platform| {
          if let Some(id) = held.take() {
            platform.remove_session_lock(id);
          }
        },
      );
    })));
    // The lock above was made, so the owner is there.
    self.owner().signal(gone);
    service.with_platform("cx.session_lock", move |platform| {
      id.set(Some(platform.add_session_lock(lock)));
    });
    locked
  }

  #[track_caller]
  fn quantize_colors(&self, path: impl IntoProp<PathBuf>, depth: u8) -> ReadSignal<Vec<Color>> {
    let Some(service) = self.service::<Service>() else {
      tracing::error!("cx.quantize_colors needs the shell crabshell::run starts; it stays empty");
      return self.signal(Vec::new()).read_only();
    };
    colors::follow(
      self,
      Rc::clone(&service.handle),
      path.into_prop(),
      colors::quantizer(depth),
    )
  }

  #[track_caller]
  fn share_wallpaper(&self, path: impl IntoProp<PathBuf>) {
    let at = Location::caller();
    crate::greeter::share(self, crate::greeter::folder(), path.into_prop(), at);
  }

  #[track_caller]
  fn share_wallpaper_source(&self, source: impl IntoProp<Option<IconSource>>) {
    let at = Location::caller();
    crate::greeter::share_source(self, crate::greeter::folder(), source.into_prop(), at);
  }

  fn shared_wallpaper(&self) -> Option<PathBuf> {
    crate::greeter::shared(&crate::greeter::folder())
  }

  fn notification_toplevel(&self, notification: &Notification) -> Option<u64> {
    let entries = self.desktop_entries();
    let applications = entries.applications();
    let named = |name: &str| {
      let named = |apps: &Vec<DesktopEntry>| {
        let found = apps.iter().find(|app| app.name.eq_ignore_ascii_case(name));
        found.map(|app| app.id.clone())
      };
      applications.try_with(named).flatten()
    };
    let entry_of = |key: &str| {
      entries
        .lookup(key)
        .map(|entry| entry.id)
        .or_else(|| named(key))
    };
    let list = self.toplevels().list().get();
    let Notification {
      desktop_entry,
      app_name,
      ..
    } = notification;
    apps::notification_toplevel(&list, desktop_entry, app_name, entry_of)
  }

  fn toplevels(&self) -> Toplevels {
    let Some(service) = self.service::<Service>() else {
      tracing::error!("cx.toplevels needs the shell crabshell::run starts; the list stays empty");
      return Toplevels {
        list: self.signal(Vec::new()).read_only(),
        recent: self.signal(Vec::new()).read_only(),
        requests: None,
      };
    };
    if let Some(toplevels) = service.toplevels.get() {
      return toplevels;
    }
    // Under the root owner, so every caller can share them.
    let root = &service.root;
    let heard = root.signal((Vec::new(), Vec::new()));
    let (list, recent) = (root.signal(Vec::new()), root.signal(Vec::new()));
    let toplevels = Toplevels {
      list: list.read_only(),
      recent: recent.read_only(),
      requests: Some(service.requests()),
    };
    service.toplevels.set(Some(toplevels));
    let placement = Placement::new(self);
    root.effect(move || {
      let previous = list.get_untracked();
      let (now, order) = heard.with(|(now, focused)| placement.apply(now, focused, &previous));
      untrack(|| {
        set_if_changed(list, &now);
        set_if_changed(recent, &order);
      });
    });
    service.with_platform("cx.toplevels", move |platform| {
      platform.watch_toplevels(move |now, focused| {
        heard.try_set((now.to_vec(), focused.to_vec()));
      });
    });
    toplevels
  }

  #[track_caller]
  fn window_switcher(&self) -> WindowSwitcher {
    let toplevels = self.toplevels();
    let Some(service) = self.service::<Service>() else {
      // `toplevels` logged why there is no shell.
      return WindowSwitcher::new(self, toplevels);
    };
    if let Some(switcher) = service.window_switcher.get() {
      return switcher;
    }
    // Under the root owner, so every caller can share it.
    let root = Cx::new(service.root);
    let switcher = WindowSwitcher::new(&root, toplevels);
    service.window_switcher.set(Some(switcher));
    let at = Location::caller();
    for function in switcher::COMMANDS {
      let handler = Box::new(move |_: &[String]| switcher.command(function));
      service
        .ipc
        .register(&root, "switcher", function, handler, at);
    }
    service.with_platform("cx.window_switcher", move |platform| {
      platform.watch_key_releases(move |event| switcher.key_released(event));
    });
    switcher
  }

  fn window_manager(&self) -> WindowManager {
    let Some(service) = self.service::<Service>() else {
      tracing::error!(
        "cx.window_manager needs the shell crabshell::run starts; the lists stay empty"
      );
      return WindowManager {
        windowsets: self.signal(Vec::new()).read_only(),
        projections: self.signal(Vec::new()).read_only(),
        requests: None,
      };
    };
    if let Some(manager) = service.window_manager.get() {
      return manager;
    }
    // Under the root owner, so every caller can share them.
    let windowsets = service.root.signal(Vec::new());
    let projections = service.root.signal(Vec::new());
    let manager = WindowManager {
      windowsets: windowsets.read_only(),
      projections: projections.read_only(),
      requests: Some(service.requests()),
    };
    service.window_manager.set(Some(manager));
    service.with_platform("cx.window_manager", move |platform| {
      platform.watch_windowsets(move |sets, now| {
        set_if_changed(windowsets, sets);
        set_if_changed(projections, now);
      });
    });
    manager
  }

  fn clipboard(&self) -> Clipboard {
    let Some(service) = self.service::<Service>() else {
      tracing::error!("cx.clipboard needs the shell crabshell::run starts; it stays empty");
      return Clipboard {
        text: self.signal(None),
        history: self.signal(Vec::new()),
        store: self.signal(History::new(None)),
        requests: None,
      };
    };
    if let Some(clipboard) = service.clipboard.get() {
      return clipboard;
    }
    // Under the root owner, so every caller can share them.
    let clipboard = Clipboard {
      text: service.root.signal(None),
      history: service.root.signal(Vec::new()),
      store: service.root.signal(History::new(History::default_dir())),
      requests: Some(service.requests()),
    };
    service.clipboard.set(Some(clipboard));
    service.with_platform("cx.clipboard", move |platform| {
      platform.watch_clipboard(move |selection| clipboard.heard(selection));
    });
    clipboard
  }

  fn session_state<T>(&self, key: &str, default: T) -> Signal<T>
  where
    T: Serialize + DeserializeOwned + 'static,
  {
    let Some(service) = self.service::<Service>() else {
      tracing::error!(
        key,
        "cx.session_state needs the shell crabshell::run starts; the value isn't kept"
      );
      return self.signal(default);
    };
    // One that isn't kept is under this context, so it goes with it.
    service
      .persisted
      .signal(key, default)
      .unwrap_or_else(|default| self.signal(default))
  }

  fn saved_state<T>(&self, key: &str, default: T) -> Signal<T>
  where
    T: Serialize + DeserializeOwned + 'static,
  {
    let Some(service) = self.service::<Service>() else {
      tracing::error!(
        key,
        "cx.saved_state needs the shell crabshell::run starts; the value isn't kept"
      );
      return self.signal(default);
    };
    service
      .stored
      .signal(key, default)
      .unwrap_or_else(|default| self.signal(default))
  }

  fn desktop_visible(&self, output: &str) -> ReadSignal<bool> {
    let Some(service) = self.service::<Service>() else {
      tracing::error!("cx.desktop_visible needs the shell crabshell::run starts; it stays false");
      return self.signal(false).read_only();
    };
    let covered = crate::desktop::covered(self, output);
    let idle = self.idle_monitor(crate::desktop::IDLE);
    crate::desktop::visible(self, covered, idle, service.screen_locked.read_only())
  }

  #[track_caller]
  fn ipc(
    &self,
    target: &str,
    function: &str,
    handler: impl Fn(&[String]) -> Result<String, String> + 'static,
  ) {
    ipc_at(self, target, function, handler, Location::caller());
  }

  fn exit(&self, code: i32) -> ! {
    tracing::info!(code, "the config ends the shell");
    if let Some(service) = self.service::<Service>() {
      service.ipc.remove_socket();
      service.stored.finish();
    }
    crabshell_services::stop_programs(self);
    remove_clipboard_files(self);
    exit_process(code)
  }

  fn reload(&self) {
    let service = self.service::<Service>();
    match service.as_ref().and_then(|service| service.control.get()) {
      Some(writer) => {
        tracing::info!("the config asks for a reload");
        control::send(writer, "reload");
      }
      None => tracing::warn!("cx.reload needs crabshell run to reload; nothing happens"),
    }
  }

  fn icon_path(&self, name: &str, size: u32) -> Option<PathBuf> {
    self.service::<IconLookup>()?.find(name, size)
  }

  fn app_icon(&self, name: &str, size: u32) -> Option<IconSource> {
    let entry_icon = |name: &str| self.desktop_entries().lookup(name).map(|entry| entry.icon);
    let lookup = self.service::<IconLookup>();
    apps::app_icon(
      name,
      entry_icon,
      |name| self.icon_path(name, size).is_some(),
      |path| {
        lookup
          .as_ref()
          .is_some_and(|lookup| lookup.file(path).is_some())
      },
    )
  }

  fn set_icon_theme(&self, theme: impl Into<String>) {
    let theme = theme.into();
    let Some(service) = self.service::<Service>() else {
      tracing::error!(
        theme,
        "cx.set_icon_theme needs the shell crabshell::run starts"
      );
      return;
    };
    // At once, so `cx.icon_path` right after finds icons in it; the
    // platform's call then repaints.
    if let Some(lookup) = self.service::<IconLookup>() {
      lookup.set_theme(theme.clone());
    }
    service.with_platform("set_icon_theme", move |platform| {
      platform.set_icon_theme(theme);
    });
  }

  fn set_renderer(&self, backend: RenderBackend) {
    let Some(service) = self.service::<Service>() else {
      tracing::error!(
        ?backend,
        "cx.set_renderer needs the shell crabshell::run starts"
      );
      return;
    };
    service.with_platform("set_renderer", move |platform| {
      platform.set_renderer(backend);
    });
  }

  fn set_text_hinting(&self, hinting: crabshell_ui::TextHinting) {
    if let Some(text) = self.service::<crabshell_ui::TextSystem>() {
      text.set_hinting(hinting);
    }
    let Some(service) = self.service::<Service>() else {
      tracing::error!(
        ?hinting,
        "cx.set_text_hinting needs the shell crabshell::run starts"
      );
      return;
    };
    service.with_platform("set_text_hinting", move |platform| {
      platform.set_text_hinting(hinting);
    });
  }

  fn set_subpixel_order(&self, order: crabshell_ui::SubpixelOrder) {
    let Some(service) = self.service::<Service>() else {
      tracing::error!(
        ?order,
        "cx.set_subpixel_order needs the shell crabshell::run starts"
      );
      return;
    };
    service.with_platform("set_subpixel_order", move |platform| {
      platform.set_subpixel_order(order);
    });
  }
}

/// A signal under `cx`, `false` until the watch `start` makes on the
/// platform writes it, and the watch, ended with `stop` soon after `cx`'s
/// owner goes. `what` names the start and the end in logs.
fn watch_flag<W: 'static>(
  cx: &Cx,
  alone: bool,
  [what, cleanup]: [&'static str; 2],
  start: impl FnOnce(&mut Platform, Signal<bool>) -> Option<W> + 'static,
  stop: fn(&mut Platform, W),
) -> ReadSignal<bool> {
  let flag = cx.signal(false);
  let Some(service) = cx.service::<Service>() else {
    tracing::error!("{what} needs the shell crabshell::run starts; it stays false");
    return flag.read_only();
  };
  let watch = Rc::new(Cell::new(None));
  // Ended soon after this context's owner goes, which also frees it.
  let (queue, signal, held) = (
    Rc::clone(&service.idle),
    service.signal.clone(),
    Rc::clone(&watch),
  );
  let gone = OnDispose(Some(Box::new(move || {
    schedule(&queue, &signal, cleanup, move |platform| {
      if let Some(watch) = held.take() {
        stop(platform, watch);
      }
    });
  })));
  // The signal above was made, so the owner is there.
  cx.owner().signal(gone);
  let begin = move |platform: &mut Platform| {
    // Its context may have gone while it waited to run alone.
    if flag.try_with(|_| ()).is_some() {
      watch.set(start(platform, flag));
    }
  };
  if alone {
    service.when_alone(what, begin);
  } else {
    service.with_platform(what, begin);
  }
  flag.read_only()
}

/// Runs its closure when dropped, as when the owner keeping it is
/// disposed.
/// Shows the window `make` builds under `cx` for as long as `cx`'s owner
/// lives, removing it soon after the owner goes. `names` name the call and
/// its cleanup in log lines.
pub(crate) fn show_window(
  cx: &Cx,
  [what, cleanup]: [&'static str; 2],
  make: impl FnOnce() -> Window,
) {
  let Some(service) = cx.service::<Service>() else {
    return tracing::error!("{what} needs the shell crabshell::run starts; nothing is shown");
  };
  // Building under a context that is gone panics; that is logged here.
  let Ok(window) = panic::catch_unwind(AssertUnwindSafe(make)) else {
    return tracing::warn!("{what} was called with a context that is gone; nothing is shown");
  };
  let id = Rc::new(Cell::new(None));
  // Removed soon after this context's owner goes, which also frees it.
  let (idle, signal, held) = (
    Rc::clone(&service.idle),
    service.signal.clone(),
    Rc::clone(&id),
  );
  let gone = OnDispose(Some(Box::new(move || {
    schedule(&idle, &signal, cleanup, move |platform| {
      if let Some(id) = held.take() {
        platform.remove_window(id);
      }
    });
  })));
  if panic::catch_unwind(AssertUnwindSafe(|| cx.owner().signal(gone))).is_err() {
    return tracing::warn!("{what} was called with a context that is gone; nothing is shown");
  }
  service.with_platform(what, move |platform| {
    id.set(Some(platform.add_window(window)));
  });
}

pub(crate) struct OnDispose(pub(crate) Option<Box<dyn FnOnce()>>);

impl Drop for OnDispose {
  fn drop(&mut self) {
    if let Some(f) = self.0.take() {
      f();
    }
  }
}

pub(crate) fn panic_message(payload: &(dyn std::any::Any + Send)) -> String {
  if let Some(message) = payload.downcast_ref::<&str>() {
    (*message).to_owned()
  } else if let Some(message) = payload.downcast_ref::<String>() {
    message.clone()
  } else {
    String::from("(panic payload is not a string)")
  }
}

/// Exits with `code` once no thread is left opening or closing a GPU
/// device: `std::process::exit` skips drops, and a thread still in the
/// driver while the process exits crashes or hangs the exit.
fn exit_process(code: i32) -> ! {
  crabshell_render::join_gpu_threads();
  std::process::exit(code)
}
