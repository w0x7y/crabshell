//! `crabshell preview` and `crabshell measure`, which run a config in a
//! private headless compositor.
//! The ignored tests build the toolkit into `target/tmp/exit-check`, which
//! the exit check shares and later runs reuse. Run them as
//!
//! ```sh
//! env -u SWAYSOCK cargo test -p crabshell-cli --test preview -- --ignored
//! ```

#[allow(dead_code, reason = "preview uses part of the helpers")]
mod common;

#[allow(
  dead_code,
  reason = "preview uses part of the helper crabshell-wayland's tests share"
)]
#[path = "../../crabshell-wayland/tests/sway/mod.rs"]
mod sway;

use std::path::{Path, PathBuf};
use std::process::Command;
use std::time::{Duration, Instant};

use common::{Home, checkout, text, write_program};

/// A bar that turns from blue to red when `crabshell ipc bar redden` asks,
/// and says the arguments it got.
const BAR: &str = r#"use crabshell::prelude::*;

const BLUE: Style = Style::new().background(Color::rgb(0x20, 0x40, 0xa0));
const RED: Style = Style::new().background(Color::rgb(0xc0, 0x20, 0x20));

fn main() {
  crabshell::run(|cx| {
    let red = cx.signal(false);
    cx.ipc("bar", "redden", move |args| {
      red.set(true);
      Ok(format!("reddened {}", args.join(",")))
    });
    cx.per_output(move |_, output| {
      PanelWindow::new(output)
        .anchors(Edge::Top | Edge::Left | Edge::Right)
        .height(40)
        .style(move || if red.get() { RED } else { BLUE })
    });
  });
}
"#;

#[test]
fn preview_without_a_headless_compositor_says_what_to_install() {
  let home = Home::new("preview-no-sway");
  let bin = home.0.join("bin");
  std::fs::create_dir_all(&bin).expect("an empty PATH");
  std::fs::create_dir_all(home.config()).expect("a config");
  std::fs::write(home.config().join("Cargo.toml"), "[package]\n").expect("written");
  // labwc alone isn't enough: its output's size needs wlr-randr.
  write_program(&bin.join("labwc"), "#!/bin/sh\n");
  let config = home.0.join("config");
  let done = home
    .command(&["preview"], config.to_str().expect("UTF-8"))
    .env("PATH", &bin)
    .output()
    .expect("runs");
  assert_eq!(done.status.code(), Some(1));
  let said = text(&done.stderr);
  assert!(
    said.contains("install sway, or labwc and wlr-randr"),
    "{said}"
  );
  assert!(said.contains("Hyprland can't run headless"), "{said}");

  // A directory that isn't a config is named first.
  let missing = home.0.join("missing");
  let done = home
    .command(
      &["preview", missing.to_str().expect("UTF-8")],
      config.to_str().expect("UTF-8"),
    )
    .env("PATH", &bin)
    .output()
    .expect("runs");
  assert_eq!(done.status.code(), Some(1));
  let said = text(&done.stderr);
  assert!(said.contains("there is no config in"), "{said}");
  assert!(!said.contains("installed"), "{said}");
}

/// A config of the bar above, built against this checkout.
fn bar_config(home: &Home) {
  let checkout = checkout().canonicalize().expect("the checkout");
  let made = home.run(&["init", "--path", checkout.to_str().expect("UTF-8")]);
  assert!(made.status.success(), "{}", text(&made.stderr));
  std::fs::write(home.config().join("src/main.rs"), BAR).expect("the bar");
}

/// `crabshell preview` with `args` in `home`, its build cached with the
/// exit check's.
fn preview(home: &Home, args: &[&str]) -> Command {
  let config_home = home.0.join("config");
  let mut command = home.command(args, config_home.to_str().expect("UTF-8"));
  command.env("XDG_CACHE_HOME", checkout().join("target/tmp/exit-check"));
  command
}

/// Every process whose command line or environment names `dir`.
fn processes_naming(dir: &Path) -> Vec<String> {
  let needle = dir.to_string_lossy().into_owned().into_bytes();
  let mut found = Vec::new();
  for entry in std::fs::read_dir("/proc").expect("/proc").flatten() {
    let proc_dir = entry.path();
    for file in ["cmdline", "environ"] {
      let bytes = std::fs::read(proc_dir.join(file)).unwrap_or_default();
      if bytes.windows(needle.len()).any(|window| window == needle) {
        found.push(proc_dir.display().to_string());
      }
    }
  }
  found
}

fn session_dir(pid: u32) -> PathBuf {
  PathBuf::from(format!("/tmp/crabshell-preview-{pid}"))
}

fn assert_cleaned(pid: u32) {
  assert_gone(&session_dir(pid));
}

fn assert_gone(dir: &Path) {
  assert!(!dir.exists(), "{dir:?} is left");
  let left = processes_naming(dir);
  assert!(left.is_empty(), "still running: {left:?}");
}

/// The pixel at `x`, `y` of the PNG at `path`, and the PNG's size.
fn pixel(path: &Path, x: u32, y: u32) -> ([u8; 3], (u32, u32)) {
  let image = sway::Image::decode(&std::fs::read(path).expect("the screenshot"));
  let at = ((y * image.width + x) * 4) as usize;
  let rgb = [image.rgba[at], image.rgba[at + 1], image.rgba[at + 2]];
  (rgb, (image.width, image.height))
}

/// Starts `command` with its output in files in `home`, which a process
/// it left behind can't hold open as it would a pipe.
fn start(home: &Home, mut command: Command) -> std::process::Child {
  let file = |name: &str| std::fs::File::create(home.0.join(name)).expect("an output file");
  command
    .stdout(file("stdout"))
    .stderr(file("stderr"))
    .spawn()
    .expect("crabshell preview starts")
}

/// Waits up to `limit` for `child`, and returns its status and output.
fn wait(
  home: &Home,
  mut child: std::process::Child,
  limit: Duration,
) -> (Option<i32>, String, String) {
  let deadline = Instant::now() + limit;
  while child.try_wait().expect("waits").is_none() {
    if Instant::now() > deadline {
      let _ = child.kill();
      panic!("crabshell preview didn't end within {limit:?}");
    }
    std::thread::sleep(Duration::from_millis(50));
  }
  let code = child.wait().expect("its status").code();
  let read = |name: &str| std::fs::read_to_string(home.0.join(name)).unwrap_or_default();
  (code, read("stdout"), read("stderr"))
}

#[test]
#[ignore = "builds the toolkit and starts a headless Sway or labwc"]
fn preview_shoots_the_config_before_and_after_each_ipc_call() {
  let home = Home::new("preview");
  bar_config(&home);
  let shot = home.0.join("shot.png");
  let child = start(
    &home,
    preview(
      &home,
      &[
        "preview",
        "--output",
        shot.to_str().expect("UTF-8"),
        "--scale",
        "2",
        "--ipc",
        "bar",
        "redden",
        "now",
        "-5",
        "--size",
        "800x600",
      ],
    ),
  );
  let pid = child.id();
  let (code, stdout, stderr) = wait(&home, child, Duration::from_secs(1200));
  assert_eq!(code, Some(0), "{stderr}");
  assert!(
    stdout.contains("bar redden now -5: reddened now,-5"),
    "{stdout}"
  );
  // 40 logical pixels high at scale 2: the bar covers row 70, not row 90.
  let (top, size) = pixel(&shot, 400, 70);
  assert_eq!(size, (800, 600), "the asked size, in pixels");
  assert_eq!(top, [0x20, 0x40, 0xa0], "blue before the call");
  assert_ne!(pixel(&shot, 400, 90).0, top, "below the bar");
  let after = home.0.join("shot-1.png");
  assert_eq!(pixel(&after, 400, 70).0, [0xc0, 0x20, 0x20], "red after it");
  assert_cleaned(pid);
}

#[test]
#[ignore = "builds the toolkit and starts a headless Sway or labwc"]
fn preview_stops_everything_on_sigterm() {
  let home = Home::new("preview-stop");
  bar_config(&home);
  let shot = home.0.join("shot.png");
  let child = start(
    &home,
    preview(
      &home,
      &["preview", "--output", shot.to_str().expect("UTF-8")],
    ),
  );
  let pid = child.id();
  // Once the shell runs, its control socket is there.
  let deadline = Instant::now() + Duration::from_secs(1200);
  while !session_dir(pid).join("control.sock").exists() {
    assert!(Instant::now() < deadline, "the shell never started");
    std::thread::sleep(Duration::from_millis(10));
  }
  let sent = Command::new("kill")
    .args(["-TERM", &pid.to_string()])
    .status()
    .expect("kill runs");
  assert!(sent.success());
  let (code, _, stderr) = wait(&home, child, Duration::from_secs(15));
  assert_eq!(code, Some(1), "{stderr}");
  assert!(stderr.contains("stopped by a signal"), "{stderr}");
  assert!(!shot.exists(), "stopped before the screenshot");
  assert_cleaned(pid);
}

/// A config with no dependencies that writes its environment to `env`
/// beside the config and exits 3.
const ENV_SHELL: &str = r#"
fn main() {
  let dir = std::path::Path::new(env!("CARGO_MANIFEST_DIR"));
  let env: String = std::env::vars().map(|(name, value)| format!("{name}={value}\n")).collect();
  std::fs::write(dir.join("env"), env).expect("written");
  std::process::exit(3);
}
"#;

/// The program `name` on the test's own `PATH`.
fn real(name: &str) -> PathBuf {
  use std::os::unix::fs::PermissionsExt;
  std::env::split_paths(&std::env::var_os("PATH").expect("PATH"))
    .map(|dir| dir.join(name))
    .find(|path| {
      std::fs::metadata(path)
        .is_ok_and(|data| data.is_file() && data.permissions().mode() & 0o111 != 0)
    })
    .unwrap_or_else(|| panic!("{name} is installed"))
}

/// The lines of the file at `path`.
fn lines(path: &Path) -> Vec<String> {
  let read = std::fs::read_to_string(path).unwrap_or_else(|_| panic!("{path:?} written"));
  read.lines().map(String::from).collect()
}

/// A `PATH` of fakes in `home`'s `bin`, without sway: a labwc that writes
/// its arguments, environment and process id to `labwc.args`, `.env` and
/// `.pid` in `home` and makes a Wayland socket that is a plain file, a
/// wlr-randr that writes the same to `randr.*`, a grim that fails, the
/// real dbus-daemon, and a cargo that builds with the test's own `PATH`.
fn fake_labwc(home: &Home) -> PathBuf {
  let bin = home.0.join("bin");
  std::fs::create_dir_all(&bin).expect("a PATH");
  for name in ["dbus-daemon", "env", "sleep"] {
    std::os::unix::fs::symlink(real(name), bin.join(name)).expect("linked");
  }
  let record = |name: &str| {
    let out = home.0.join(name);
    format!(
      "printf '%s\\n' \"$@\" > '{0}.args'\nenv > '{0}.env'\necho $$ > '{0}.pid'\n",
      out.display()
    )
  };
  write_program(
    &bin.join("labwc"),
    &format!(
      "#!/bin/sh\n{}: > \"$XDG_RUNTIME_DIR/wayland-0\"\nexec sleep 60\n",
      record("labwc")
    ),
  );
  write_program(
    &bin.join("wlr-randr"),
    &format!("#!/bin/sh\n{}", record("randr")),
  );
  write_program(&bin.join("grim"), "#!/bin/sh\nexit 1\n");
  let cargo = std::env::var_os("CARGO").map_or_else(|| real("cargo"), PathBuf::from);
  write_program(
    &bin.join("cargo"),
    &format!(
      "#!/bin/sh\nPATH='{}' exec '{}' \"$@\"\n",
      std::env::var("PATH").expect("PATH"),
      cargo.display()
    ),
  );
  bin
}

/// Writes `main` as the config's program, a crate with no dependencies.
fn small_config(home: &Home, main: &str) {
  let config = home.config();
  std::fs::create_dir_all(config.join("src")).expect("a config");
  std::fs::write(
    config.join("Cargo.toml"),
    "[package]\nname = \"small-shell\"\nversion = \"0.1.0\"\nedition = \"2024\"\n\n[workspace]\n",
  )
  .expect("written");
  std::fs::write(config.join("src/main.rs"), main).expect("written");
}

/// `crabshell` with `args` in `home`, with only the fakes on `PATH` and
/// the desktop's compositor in the environment it must not pass on.
fn on_fakes(home: &Home, bin: &Path, args: &[&str]) -> Command {
  let config_home = home.0.join("config");
  let mut command = home.command(args, config_home.to_str().expect("UTF-8"));
  command
    .env("PATH", bin)
    .env("CARGO", bin.join("cargo"))
    .env("WAYLAND_DISPLAY", "wayland-desktop")
    .env("HYPRLAND_INSTANCE_SIGNATURE", "desktop");
  command
}

#[test]
fn without_sway_preview_runs_labwc_and_wlr_randr_apart_from_the_desktop() {
  let home = Home::new("preview-labwc");
  small_config(&home, ENV_SHELL);
  let config = home.config();
  let bin = fake_labwc(&home);
  let child = start(
    &home,
    on_fakes(
      &home,
      &bin,
      &["preview", "--size", "800x600", "--scale", "1.5"],
    ),
  );
  let pid = child.id();
  let (code, _, stderr) = wait(&home, child, Duration::from_secs(300));
  assert_eq!(code, Some(1), "{stderr}");
  assert!(stderr.contains("the shell exited"), "{stderr}");
  let dir = session_dir(pid).display().to_string();

  assert_eq!(
    lines(&home.0.join("labwc.args")),
    ["--config-dir", &format!("{dir}/labwc")]
  );
  let labwc = lines(&home.0.join("labwc.env"));
  for set in [
    format!("HOME={dir}"),
    format!("XDG_RUNTIME_DIR={dir}"),
    format!("XDG_CONFIG_HOME={dir}"),
    format!("DBUS_SESSION_BUS_ADDRESS=unix:path={dir}/bus"),
    String::from("WLR_BACKENDS=headless"),
  ] {
    assert!(labwc.contains(&set), "{set} in {labwc:?}");
  }
  assert_eq!(
    lines(&home.0.join("randr.args")),
    [
      "--output",
      "HEADLESS-1",
      "--custom-mode",
      "800x600",
      "--scale",
      "1.5"
    ]
  );
  let randr = lines(&home.0.join("randr.env"));
  let shell = lines(&config.join("env"));
  assert!(
    shell.contains(&format!("CRABSHELL_GREETER_FOLDER={dir}/greeter")),
    "{shell:?}"
  );
  for env in [&randr, &shell] {
    assert!(env.contains(&format!("XDG_RUNTIME_DIR={dir}")), "{env:?}");
    assert!(
      env.contains(&String::from("WAYLAND_DISPLAY=wayland-0")),
      "{env:?}"
    );
  }
  for env in [&labwc, &randr, &shell] {
    let leaked = env
      .iter()
      .find(|line| line.contains("desktop") || line.starts_with("SWAYSOCK="));
    assert!(leaked.is_none(), "{leaked:?} leaked into {env:?}");
  }
  let labwc_pid = std::fs::read_to_string(home.0.join("labwc.pid")).expect("its pid");
  assert!(
    !Path::new(&format!("/proc/{}", labwc_pid.trim())).exists(),
    "labwc still runs"
  );
  assert_cleaned(pid);
}

/// A shell that says it drew its first frame in 12.5 ms and is ready,
/// wakes every 100 ms for 4.5 s, past the [`STARTUP`] seconds `measure`
/// lets it settle, then sleeps; with a file `tick` beside the config, it
/// sleeps through those instead and wakes every 200 ms from 8 s on. It
/// notes its cache and that cache's mode in `cache` beside the config.
const QUIET_SHELL: &str = r#"
use std::io::Write;
use std::os::unix::fs::PermissionsExt;
use std::time::{Duration, Instant};

fn main() {
  let dir = std::path::Path::new(env!("CARGO_MANIFEST_DIR"));
  let cache = std::env::var("XDG_CACHE_HOME").unwrap_or_default();
  let mode = std::fs::metadata(&cache).map_or(0, |cache| cache.permissions().mode() & 0o777);
  std::fs::write(dir.join("cache"), format!("{cache} {mode:o}")).expect("noted");
  let _ = std::fs::write(std::path::Path::new(&cache).join("weather.json"), "{}");
  let path = std::env::var("CRABSHELL_CONTROL").expect("a control socket");
  let mut control = std::os::unix::net::UnixStream::connect(path).expect("connected");
  eprintln!("INFO crabshell::shell: first frame committed 12.5 ms after the shell started");
  control.write_all(b"ready\n").expect("said");
  if dir.join("tick").exists() {
    std::thread::sleep(Duration::from_secs(8));
    loop {
      std::thread::sleep(Duration::from_millis(200));
    }
  }
  let busy = Instant::now();
  while busy.elapsed() < Duration::from_millis(4_500) {
    std::thread::sleep(Duration::from_millis(100));
  }
  std::thread::sleep(Duration::from_secs(3600));
}
"#;

/// The seconds `measure` lets the shell settle here, for a minute.
const STARTUP: &str = "3";

/// Runs `crabshell measure --seconds <seconds>` on the quiet shell, and
/// returns its stdout once it has cleaned up.
fn measure(home: &Home, seconds: &str) -> String {
  let bin = fake_labwc(home);
  let mut command = on_fakes(home, &bin, &["measure", "--seconds", seconds]);
  command.env("CRABSHELL_TEST_STARTUP_SECS", STARTUP);
  let child = start(home, command);
  let pid = child.id();
  let (code, stdout, stderr) = wait(home, child, Duration::from_secs(300));
  assert_eq!(code, Some(0), "{stderr}");
  assert_eq!(
    lines(&home.0.join("randr.args"))[3],
    "1920x1080",
    "the targets' output"
  );
  let dir = format!("/tmp/crabshell-measure-{pid}");
  let labwc = lines(&home.0.join("labwc.env"));
  assert!(
    labwc.contains(&format!("XDG_RUNTIME_DIR={dir}")),
    "{labwc:?}"
  );
  // A cold cache of its own, so no refresh the user's cache has due wakes
  // it while it is counted; it goes with the session.
  let cache = std::fs::read_to_string(home.config().join("cache")).expect("the shell's cache");
  assert!(cache.starts_with(&format!("{dir}/")), "{cache}");
  assert!(cache.ends_with(" 700"), "{cache}");
  assert_gone(Path::new(&dir));
  stdout
}

#[test]
fn measure_reports_the_first_frame_wakeups_and_memory_of_a_quiet_shell() {
  let home = Home::new("measure-quiet");
  small_config(&home, QUIET_SHELL);
  let said = measure(&home, "2");
  assert!(
    said.contains("first frame: 12.5 ms after the shell started"),
    "{said}"
  );
  assert!(
    said.contains("idle: 0 wakeups (0 context switches) in 2 s; counted from"),
    "{said}"
  );
  // Busy for its first 4.5 s, so quiet only a second after.
  let counted: f64 = said
    .split("counted from ")
    .nth(1)
    .and_then(|rest| rest.split(' ').next()?.parse().ok())
    .unwrap_or_else(|| panic!("no start of the count in {said}"));
  assert!(counted >= 5.4, "{said}");
  let rss: u64 = said
    .split("memory: ")
    .nth(1)
    .and_then(|rest| rest.split(" KiB").next()?.parse().ok())
    .unwrap_or_else(|| panic!("no memory in {said}"));
  assert!((100..100_000).contains(&rss), "{rss} KiB");
}

#[test]
fn an_interrupted_measure_takes_its_cache_with_it() {
  let home = Home::new("measure-interrupted");
  small_config(&home, QUIET_SHELL);
  let bin = fake_labwc(&home);
  let mut command = on_fakes(&home, &bin, &["measure"]);
  command.env("CRABSHELL_TEST_STARTUP_SECS", STARTUP);
  let child = start(&home, command);
  let pid = child.id();
  let noted = home.config().join("cache");
  let deadline = Instant::now() + Duration::from_secs(120);
  while !noted.exists() {
    assert!(Instant::now() < deadline, "the shell never started");
    std::thread::sleep(Duration::from_millis(50));
  }
  let cache = std::fs::read_to_string(&noted).expect("the shell's cache");
  let cache = Path::new(cache.split(' ').next().expect("a path"));
  assert!(cache.join("weather.json").exists(), "{cache:?}");
  let interrupt = Command::new("kill")
    .args(["-INT", &pid.to_string()])
    .status()
    .expect("kill runs");
  assert!(interrupt.success());
  let (code, _, stderr) = wait(&home, child, Duration::from_secs(30));
  assert_ne!(code, Some(0), "{stderr}");
  assert!(!cache.exists(), "{cache:?} is left");
  assert_gone(Path::new(&format!("/tmp/crabshell-measure-{pid}")));
}

#[test]
fn measure_counts_a_shell_that_keeps_waking() {
  let home = Home::new("measure-tick");
  small_config(&home, QUIET_SHELL);
  std::fs::write(home.config().join("tick"), "").expect("written");
  let said = measure(&home, "6");
  let wakeups: usize = said
    .split("idle: ")
    .nth(1)
    .and_then(|rest| rest.split(' ').next()?.parse().ok())
    .unwrap_or_else(|| panic!("no wakeups in {said}"));
  assert!(wakeups >= 5, "{said}");
}
