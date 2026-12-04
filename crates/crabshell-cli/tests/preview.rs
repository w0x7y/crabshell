//! `crabshell preview`, which runs a config in a private headless Sway.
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

use common::{Home, checkout, text};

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
fn preview_without_sway_says_so_and_why_hyprland_cant() {
  let home = Home::new("preview-no-sway");
  let bin = home.0.join("bin");
  std::fs::create_dir_all(&bin).expect("an empty PATH");
  std::fs::create_dir_all(home.config()).expect("a config");
  std::fs::write(home.config().join("Cargo.toml"), "[package]\n").expect("written");
  let config = home.0.join("config");
  let done = home
    .command(&["preview"], config.to_str().expect("UTF-8"))
    .env("PATH", &bin)
    .output()
    .expect("runs");
  assert_eq!(done.status.code(), Some(1));
  let said = text(&done.stderr);
  assert!(said.contains("sway isn't installed"), "{said}");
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
  let dir = session_dir(pid);
  assert!(!dir.exists(), "{dir:?} is left");
  let left = processes_naming(&dir);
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
#[ignore = "builds the toolkit and starts a headless Sway"]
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
#[ignore = "builds the toolkit and starts a headless Sway"]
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
