//! `crabshell preview`: builds a config and runs it in a private headless
//! Sway with a private session bus, and saves grim's screenshots of it:
//! one once the shell is ready, and one after each `--ipc` call. What it
//! starts never sees the desktop's compositor, buses or audio, and it
//! stops all of it when it ends, fails or gets SIGINT or SIGTERM.

use std::io::{ErrorKind, Read};
use std::os::unix::fs::DirBuilderExt;
use std::os::unix::net::{UnixListener, UnixStream};
use std::path::{Path, PathBuf};
use std::process::{Child, Command, ExitCode, Stdio};
use std::time::{Duration, Instant};

use calloop::signals::{Signal, Signals};
use calloop::{Dispatcher, EventLoop};

use crate::{build, ipc, supervise};

/// What `crabshell preview` is asked for.
#[derive(Debug, PartialEq)]
pub(crate) struct Ask {
  /// The config to preview; the user's own without one.
  pub(crate) dir: Option<PathBuf>,
  pub(crate) output: PathBuf,
  /// The output's size in pixels.
  pub(crate) size: (u32, u32),
  pub(crate) scale: f64,
  /// Each `--ipc TARGET FUNCTION [ARGS...]`, called in order.
  pub(crate) calls: Vec<(String, String, Vec<String>)>,
}

/// The signals that stop a preview early.
const STOP_SIGNALS: [Signal; 2] = [Signal::SIGINT, Signal::SIGTERM];

/// How long the shell gets to say `ready`, and Sway to start.
const START_LIMIT: Duration = Duration::from_secs(30);

/// How long after `ready` or an IPC call the screenshot waits, for the
/// compositor to show the frame and short animations to end.
const SETTLE: Duration = Duration::from_millis(500);

/// Sway's config: no wallpaper or nag programs, no Xwayland, no borders,
/// and one output of the asked size.
fn sway_config(ask: &Ask) -> String {
  format!(
    "swaybg_command -\nswaynag_command -\nxwayland disable\ndefault_border none\n\
     output HEADLESS-1 mode {}x{} scale {}\n",
    ask.size.0, ask.size.1, ask.scale
  )
}

/// A session bus that starts no services.
fn bus_config(dir: &Path) -> String {
  format!(
    "<busconfig><type>session</type><listen>unix:path={}</listen>\
     <policy context=\"default\"><allow send_destination=\"*\" eavesdrop=\"true\"/>\
     <allow eavesdrop=\"true\"/><allow own=\"*\"/></policy></busconfig>",
    dir.join("bus").display()
  )
}

pub(crate) fn run(
  ask: &Ask,
  config: &Path,
  target: &Path,
  preview_target: &Path,
) -> Result<ExitCode, String> {
  let dir = ask.dir.as_deref().unwrap_or(config);
  if !dir.join("Cargo.toml").is_file() {
    return Err(format!("there is no config in {}", dir.display()));
  }
  let sway = find("sway").ok_or(
    "preview runs the config in a private headless Sway, and sway isn't installed. \
     Hyprland can't run headless, so it can't preview",
  )?;
  find("grim").ok_or("preview takes its screenshots with grim, which isn't installed")?;
  find("dbus-daemon").ok_or("preview needs dbus-daemon for a private session bus")?;
  // Another config builds apart, so its program never replaces the one
  // `crabshell run` runs, which may have the same name.
  let same = dir.canonicalize().ok() == config.canonicalize().ok();
  let built = build::build(dir, if same { target } else { preview_target })
    .map_err(|problem| format!("the config didn't build: {problem}"))?;
  let mut session = Session::start(&sway, ask)?;
  session.start_shell(&built.program)?;
  session.capture(&ask.output)?;
  for (count, (target, function, args)) in ask.calls.iter().enumerate() {
    let socket = ipc::socket_path(
      Some(session.dir.as_os_str()),
      Some(session.display.as_ref()),
    )
    .expect("the session's directory is absolute");
    let call = ipc::Ask::Call {
      target: target.clone(),
      function: function.clone(),
      args: args.clone(),
    };
    let words = [target, function].into_iter().chain(args);
    let asked = words.map(String::as_str).collect::<Vec<_>>().join(" ");
    let reply = ipc::ask(&socket, ipc::request(&call), ipc::TIMEOUT)
      .map_err(|problem| format!("`{asked}` failed: {problem}"))?;
    println!("{asked}: {}", reply.trim_end());
    session.capture(&numbered(&ask.output, count + 1))?;
  }
  Ok(ExitCode::SUCCESS)
}

/// `name` on `PATH`.
fn find(name: &str) -> Option<PathBuf> {
  std::env::split_paths(&std::env::var_os("PATH")?)
    .map(|dir| dir.join(name))
    .find(|path| path.is_file())
}

/// `shot.png` as `shot-<count>.png`.
pub(crate) fn numbered(output: &Path, count: usize) -> PathBuf {
  let stem = output.file_stem().unwrap_or_default().to_string_lossy();
  let name = match output.extension() {
    Some(extension) => format!("{stem}-{count}.{}", extension.to_string_lossy()),
    None => format!("{stem}-{count}"),
  };
  output.with_file_name(name)
}

/// The private Sway, bus and shell, and their directory, all removed on
/// drop.
struct Session {
  dir: PathBuf,
  display: String,
  /// The bus, Sway, then the shell; stopped in reverse.
  children: Vec<Child>,
  event_loop: EventLoop<'static, bool>,
  signals: Dispatcher<'static, Signals, bool>,
  stopped: bool,
  /// The shell's control connection, kept open so it doesn't run alone.
  _control: Option<UnixStream>,
}

impl Session {
  fn start(sway: &Path, ask: &Ask) -> Result<Session, String> {
    let event_loop: EventLoop<'static, bool> =
      EventLoop::try_new().map_err(|error| format!("can't make the event loop: {error}"))?;
    let signals =
      Signals::new(&STOP_SIGNALS).map_err(|error| format!("can't watch for signals: {error}"))?;
    let signals = Dispatcher::new(signals, |_, _, stopped: &mut bool| *stopped = true);
    event_loop
      .handle()
      .register_dispatcher(signals.clone())
      .map_err(|error| format!("can't watch for signals: {error}"))?;
    // Short and under /tmp: a socket's path holds at most 108 bytes.
    let dir = PathBuf::from(format!("/tmp/crabshell-preview-{}", std::process::id()));
    std::fs::DirBuilder::new()
      .mode(0o700)
      .create(&dir)
      .map_err(|error| format!("can't create {}: {error}", dir.display()))?;
    let mut session = Session {
      dir,
      display: String::new(),
      children: Vec::new(),
      event_loop,
      signals,
      stopped: false,
      _control: None,
    };
    session.start_bus()?;
    session.start_sway(sway, ask)?;
    Ok(session)
  }

  /// Starts `command` with the stop signals unblocked, as a child would
  /// otherwise inherit them blocked and ignore Ctrl-C.
  fn spawn(&mut self, command: &mut Command) -> std::io::Result<Child> {
    let _ = self.signals.as_source_mut().remove_signals(&STOP_SIGNALS);
    let child = command.spawn();
    let _ = self.signals.as_source_mut().add_signals(&STOP_SIGNALS);
    child
  }

  /// Waits for `time`, or fails if a stop signal came.
  fn pause(&mut self, time: Duration) -> Result<(), String> {
    let until = Instant::now() + time;
    loop {
      let left = until.saturating_duration_since(Instant::now());
      let _ = self.event_loop.dispatch(Some(left), &mut self.stopped);
      if self.stopped {
        return Err(String::from("stopped by a signal"));
      }
      if left.is_zero() {
        return Ok(());
      }
    }
  }

  fn start_bus(&mut self) -> Result<(), String> {
    let config = self.dir.join("bus.conf");
    std::fs::write(&config, bus_config(&self.dir))
      .map_err(|error| format!("can't write {}: {error}", config.display()))?;
    let mut child = self
      .spawn(
        Command::new("dbus-daemon")
          .arg(format!("--config-file={}", config.display()))
          .args(["--nofork", "--print-address"])
          .env_clear()
          .stdin(Stdio::null())
          .stdout(Stdio::piped()),
      )
      .map_err(|error| format!("can't start dbus-daemon: {error}"))?;
    let stdout = child.stdout.take();
    self.children.push(child);
    // It prints its address once it listens.
    let mut line = String::new();
    std::io::BufRead::read_line(
      &mut std::io::BufReader::new(stdout.expect("piped")),
      &mut line,
    )
    .map_err(|error| format!("can't read dbus-daemon's address: {error}"))?;
    if line.trim().is_empty() {
      return Err(String::from("dbus-daemon didn't start"));
    }
    Ok(())
  }

  /// Starts a copy of `sway`, which has no file capabilities: SwayFX's
  /// `cap_sys_nice` would make it realtime, which some sessions forbid.
  fn start_sway(&mut self, sway: &Path, ask: &Ask) -> Result<(), String> {
    let copy = self.dir.join("sway");
    std::fs::copy(sway, &copy)
      .map_err(|error| format!("can't copy {}: {error}", sway.display()))?;
    std::fs::write(self.dir.join("config"), sway_config(ask))
      .map_err(|error| format!("can't write Sway's config: {error}"))?;
    let log = std::fs::File::create(self.dir.join("sway.log"))
      .map_err(|error| format!("can't create Sway's log: {error}"))?;
    let log_copy = log
      .try_clone()
      .map_err(|error| format!("can't share Sway's log: {error}"))?;
    let dir = self.dir.clone();
    let child = self
      .spawn(
        Command::new(&copy)
          .arg("-c")
          .arg(dir.join("config"))
          .env_clear()
          .env("PATH", std::env::var_os("PATH").unwrap_or_default())
          .env("HOME", &dir)
          .env("XDG_RUNTIME_DIR", &dir)
          .env("WLR_BACKENDS", "headless")
          .env("WLR_LIBINPUT_NO_DEVICES", "1")
          .env("WLR_RENDERER", "pixman")
          .env("SWAYSOCK", dir.join("sway.sock"))
          .stdin(Stdio::null())
          .stdout(log_copy)
          .stderr(log),
      )
      .map_err(|error| format!("can't start sway: {error}"))?;
    self.children.push(child);
    let deadline = Instant::now() + START_LIMIT;
    loop {
      if let Some(display) = wayland_socket(&self.dir)
        && UnixStream::connect(self.dir.join("sway.sock")).is_ok()
      {
        self.display = display;
        return Ok(());
      }
      let exited = self
        .children
        .last_mut()
        .and_then(|sway| sway.try_wait().ok().flatten());
      if exited.is_some() || Instant::now() > deadline {
        let log = std::fs::read_to_string(dir.join("sway.log")).unwrap_or_default();
        return Err(format!("the private Sway didn't start:\n{log}"));
      }
      self.pause(Duration::from_millis(20))?;
    }
  }

  /// Starts the shell on the private Sway and waits for its `ready`.
  fn start_shell(&mut self, program: &Path) -> Result<(), String> {
    let control = self.dir.join("control.sock");
    let listener = UnixListener::bind(&control)
      .and_then(|listener| listener.set_nonblocking(true).map(|()| listener))
      .map_err(|error| format!("can't listen on {}: {error}", control.display()))?;
    let mut command = Command::new(program);
    command.env_clear();
    // What it needs of the user's: programs, files, fonts, icons, locale.
    for name in [
      "PATH",
      "HOME",
      "LANG",
      "LC_ALL",
      "LC_CTYPE",
      "LC_MESSAGES",
      "LC_TIME",
      "XDG_CONFIG_HOME",
      "XDG_DATA_HOME",
      "XDG_DATA_DIRS",
      "XDG_CACHE_HOME",
      "CRABSHELL_LOG",
      "CRABSHELL_RENDERER",
      "RUST_BACKTRACE",
    ] {
      if let Some(value) = std::env::var_os(name) {
        command.env(name, value);
      }
    }
    let dir = &self.dir;
    command
      .env("XDG_RUNTIME_DIR", dir)
      .env("WAYLAND_DISPLAY", &self.display)
      .env("SWAYSOCK", dir.join("sway.sock"))
      .env(
        "DBUS_SESSION_BUS_ADDRESS",
        format!("unix:path={}", dir.join("bus").display()),
      )
      // Nowhere, so neither logind nor the desktop's audio hears from it.
      .env(
        "DBUS_SYSTEM_BUS_ADDRESS",
        format!("unix:path={}", dir.join("no-system-bus").display()),
      )
      .env(
        "PULSE_SERVER",
        format!("unix:{}", dir.join("no-pulse-server").display()),
      )
      .env("CRABSHELL_CONTROL", &control)
      .env("GLIBC_TUNABLES", supervise::tunables(None))
      .stdin(Stdio::null());
    let child = self
      .spawn(&mut command)
      .map_err(|error| format!("can't start {}: {error}", program.display()))?;
    self.children.push(child);
    let deadline = Instant::now() + START_LIMIT;
    let mut said = Vec::new();
    loop {
      self.shell_runs()?;
      match &mut self._control {
        None => match listener.accept() {
          Ok((stream, _)) => {
            stream
              .set_nonblocking(true)
              .map_err(|error| format!("can't read from the shell: {error}"))?;
            self._control = Some(stream);
          }
          Err(error) if error.kind() == ErrorKind::WouldBlock => {}
          Err(error) => return Err(format!("can't hear from the shell: {error}")),
        },
        Some(stream) => {
          let mut chunk = [0_u8; 256];
          match stream.read(&mut chunk) {
            Ok(read) => said.extend_from_slice(&chunk[..read]),
            Err(error) if error.kind() == ErrorKind::WouldBlock => {}
            Err(error) => return Err(format!("can't read from the shell: {error}")),
          }
          if said
            .split(|&byte| byte == b'\n')
            .any(|line| line == b"ready")
          {
            return Ok(());
          }
        }
      }
      if Instant::now() > deadline {
        return Err(format!(
          "the shell didn't say it was ready within {} s",
          START_LIMIT.as_secs()
        ));
      }
      self.pause(Duration::from_millis(20))?;
    }
  }

  /// Fails if the shell has exited.
  fn shell_runs(&mut self) -> Result<(), String> {
    let shell = self.children.last_mut().expect("the shell started");
    match shell.try_wait() {
      Ok(None) => Ok(()),
      Ok(Some(status)) => Err(format!("the shell exited ({status})")),
      Err(error) => Err(format!("can't wait for the shell: {error}")),
    }
  }

  /// Saves a screenshot of the output at `path`, in pixels.
  fn capture(&mut self, path: &Path) -> Result<(), String> {
    self.pause(SETTLE)?;
    self.shell_runs()?;
    let dir = self.dir.clone();
    let display = self.display.clone();
    let grim = self
      .spawn(
        Command::new("grim")
          .args(["-o", "HEADLESS-1"])
          .arg(path)
          .env_clear()
          .env("PATH", std::env::var_os("PATH").unwrap_or_default())
          .env("XDG_RUNTIME_DIR", &dir)
          .env("WAYLAND_DISPLAY", &display)
          .stdin(Stdio::null())
          .stdout(Stdio::null())
          .stderr(Stdio::piped()),
      )
      .and_then(Child::wait_with_output)
      .map_err(|error| format!("can't run grim: {error}"))?;
    if !grim.status.success() {
      return Err(format!(
        "grim failed: {}",
        String::from_utf8_lossy(&grim.stderr).trim()
      ));
    }
    println!("saved {}", path.display());
    Ok(())
  }
}

impl Drop for Session {
  fn drop(&mut self) {
    // The shell first, with SIGTERM so it stops the programs it started.
    for mut child in self.children.drain(..).rev() {
      let pid = rustix::process::Pid::from_child(&child);
      let _ = rustix::process::kill_process(pid, rustix::process::Signal::TERM);
      let deadline = Instant::now() + Duration::from_secs(3);
      while matches!(child.try_wait(), Ok(None)) && Instant::now() < deadline {
        std::thread::sleep(Duration::from_millis(20));
      }
      let _ = child.kill();
      let _ = child.wait();
    }
    let _ = std::fs::remove_dir_all(&self.dir);
  }
}

/// The `wayland-N` socket Sway made in `dir`.
fn wayland_socket(dir: &Path) -> Option<String> {
  std::fs::read_dir(dir)
    .ok()?
    .flatten()
    .map(|entry| entry.file_name().to_string_lossy().into_owned())
    .find(|name| name.starts_with("wayland-") && !name.ends_with(".lock"))
}
