//! `crabshell measure`: builds a config, runs it in a private headless
//! compositor as `preview` does, and reports what Crabshell's own checks
//! measure: the time to the first frame, the wakeups while idle, and the
//! memory in use.

use std::collections::HashMap;
use std::os::unix::fs::DirBuilderExt;
use std::path::{Path, PathBuf};
use std::process::{ExitCode, Stdio};
use std::time::{Duration, Instant, SystemTime};

use crate::build;
use crate::session::{Compositor, INSTALL, Session, find};

/// What `crabshell measure` is asked for.
#[derive(Debug, PartialEq)]
pub(crate) struct Ask {
  /// The config to measure; the user's own without one.
  pub(crate) dir: Option<PathBuf>,
  /// How long to count wakeups once the shell is quiet.
  pub(crate) seconds: u64,
}

/// The output, as Crabshell's own targets are measured on.
const SIZE: (u32, u32) = (1920, 1080);

/// How often the shell's threads are read.
const SAMPLE: Duration = Duration::from_millis(100);

/// How long after its start wakeups aren't counted. Here the shell has no
/// audio server, system bus or compositor IPC, and a service that finds
/// no server retries for at most its first minute.
const STARTUP: Duration = Duration::from_secs(60);

/// [`STARTUP`], or in a debug build the seconds the tests set in
/// `CRABSHELL_TEST_STARTUP_SECS`, so they needn't wait out a minute.
fn startup() -> Duration {
  #[cfg(debug_assertions)]
  if let Some(seconds) = std::env::var("CRABSHELL_TEST_STARTUP_SECS")
    .ok()
    .and_then(|seconds| seconds.parse().ok())
  {
    return Duration::from_secs(seconds);
  }
  STARTUP
}

/// How long the shell must stay asleep to count as quiet, and how long
/// it gets to get there after [`STARTUP`].
const QUIET: Duration = Duration::from_secs(1);
const QUIET_LIMIT: Duration = Duration::from_secs(60);

/// What the shell logs once its first frame is committed, before its time.
const FIRST_FRAME: &str = "first frame committed ";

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
  let path = std::env::var_os("PATH").unwrap_or_default();
  let compositor = Compositor::find(&path).ok_or_else(|| {
    format!(
      "measure runs the config in a private headless compositor, and none is installed: {INSTALL}"
    )
  })?;
  find("dbus-daemon").ok_or("measure needs dbus-daemon for a private session bus")?;
  let built = build::build_apart(dir, config, target, preview_target)?;
  let mut session = Session::start(&compositor, SIZE, 1.0, "measure")?;
  let log = session.dir.join("shell.log");
  let stderr = std::fs::File::create(&log)
    .map_err(|error| format!("can't create the shell's log: {error}"))?;
  // Cold, so no refresh a cache has due lands in the count; it goes with
  // the session's directory.
  let cache = session.dir.join("cache");
  std::fs::DirBuilder::new()
    .mode(0o700)
    .create(&cache)
    .map_err(|error| format!("can't create {}: {error}", cache.display()))?;
  let started = Instant::now();
  let failed = |problem: String| {
    let said = std::fs::read_to_string(&log).unwrap_or_default();
    format!("{problem}; the shell's log:\n{}", tail(&said, 20))
  };
  let pid = session
    .start_shell(
      &built.program,
      Stdio::from(stderr),
      Some("info"),
      Some(&cache),
    )
    .map_err(failed)?;
  println!(
    "the shell is ready; counting its wakeups from a minute after its start, once it is quiet"
  );
  session
    .pause(startup().saturating_sub(started.elapsed()))
    .and_then(|()| session.shell_runs())
    .map_err(failed)?;
  let quiet = wait_until_quiet(&mut session, pid)
    .map_err(failed)?
    .map(|()| started.elapsed());
  println!("counting its wakeups for {} s", ask.seconds);
  let wakeups =
    count_wakeups(&mut session, pid, Duration::from_secs(ask.seconds)).map_err(failed)?;
  let rss = rss_kib(pid).ok_or_else(|| failed(String::from("the shell is gone")))?;
  let first_frame = first_frame_ms(&std::fs::read_to_string(&log).unwrap_or_default());
  print!(
    "{}",
    report(
      first_frame,
      quiet,
      &wakeups,
      ask.seconds,
      rss,
      started.elapsed()
    )
  );
  Ok(ExitCode::SUCCESS)
}

/// One wakeup: when, in seconds past the wall clock's minute, and how
/// many context switches it took.
pub(crate) type Wakeup = (f64, u64);

/// Waits until the shell's threads haven't run for [`QUIET`], or gives
/// `None` if they never stopped for that long within [`QUIET_LIMIT`].
fn wait_until_quiet(session: &mut Session, pid: u32) -> Result<Option<()>, String> {
  let started = Instant::now();
  let mut last = switches_by_thread(pid);
  let mut quiet_since = Instant::now();
  while quiet_since.elapsed() < QUIET {
    if started.elapsed() > QUIET_LIMIT {
      return Ok(None);
    }
    session.pause(SAMPLE)?;
    session.shell_runs()?;
    let now = switches_by_thread(pid);
    if new_switches(&last, &now) > 0 {
      quiet_since = Instant::now();
    }
    last = now;
  }
  Ok(Some(()))
}

/// Reads the shell's threads every [`SAMPLE`] for `time`, and returns
/// each wakeup seen.
fn count_wakeups(session: &mut Session, pid: u32, time: Duration) -> Result<Vec<Wakeup>, String> {
  let end = Instant::now() + time;
  let mut last = switches_by_thread(pid);
  let mut seen = Vec::new();
  while Instant::now() < end {
    session.pause(SAMPLE.min(end.saturating_duration_since(Instant::now())))?;
    session.shell_runs()?;
    let now = switches_by_thread(pid);
    let new = new_switches(&last, &now);
    if new > 0 {
      let wall = SystemTime::now()
        .duration_since(SystemTime::UNIX_EPOCH)
        .unwrap_or_default();
      seen.push((wall.as_secs_f64() % 60.0, new));
    }
    last = now;
  }
  Ok(seen)
}

/// Each live thread's context switches so far, by thread id: each is a
/// wakeup. A thread that exits takes its count with it, so they are
/// counted per thread.
fn switches_by_thread(pid: u32) -> HashMap<String, u64> {
  let Ok(tasks) = std::fs::read_dir(format!("/proc/{pid}/task")) else {
    return HashMap::new();
  };
  tasks
    .flatten()
    .filter_map(|task| {
      let status = std::fs::read_to_string(task.path().join("status")).ok()?;
      Some((
        task.file_name().to_string_lossy().into_owned(),
        switches(&status),
      ))
    })
    .collect()
}

/// The context switches a `/proc/<pid>/status` file counts.
pub(crate) fn switches(status: &str) -> u64 {
  status
    .lines()
    .filter(|line| line.contains("ctxt_switches"))
    .filter_map(|line| line.split_whitespace().last()?.parse::<u64>().ok())
    .sum()
}

/// The switches in `now` since `last`: a new thread's all count.
pub(crate) fn new_switches(last: &HashMap<String, u64>, now: &HashMap<String, u64>) -> u64 {
  now
    .iter()
    .map(|(thread, switches)| switches.saturating_sub(last.get(thread).copied().unwrap_or(0)))
    .sum()
}

/// The shell's resident memory in KiB.
fn rss_kib(pid: u32) -> Option<u64> {
  let status = std::fs::read_to_string(format!("/proc/{pid}/status")).ok()?;
  status
    .lines()
    .find_map(|line| line.strip_prefix("VmRSS:"))?
    .split_whitespace()
    .next()?
    .parse()
    .ok()
}

/// The milliseconds the shell logged its first frame at.
pub(crate) fn first_frame_ms(log: &str) -> Option<f64> {
  log
    .lines()
    .find_map(|line| line.split_once(FIRST_FRAME))
    .and_then(|(_, rest)| rest.split(" ms").next()?.parse().ok())
}

/// The last `count` lines of `text`.
fn tail(text: &str, count: usize) -> String {
  let lines: Vec<&str> = text.lines().collect();
  lines[lines.len().saturating_sub(count)..].join("\n")
}

/// What `measure` prints.
pub(crate) fn report(
  first_frame: Option<f64>,
  quiet: Option<Duration>,
  wakeups: &[Wakeup],
  seconds: u64,
  rss_kib: u64,
  elapsed: Duration,
) -> String {
  let first_frame = match first_frame {
    Some(ms) => format!("{ms:.1} ms after the shell started"),
    None => String::from("none logged; it showed no window at start"),
  };
  let quiet = match quiet {
    Some(time) => format!(
      "counted from {:.1} s after the start, once it was quiet",
      time.as_secs_f64()
    ),
    None => format!(
      "never quiet for {} s within {} s after its first minute, so these are busy wakeups",
      QUIET.as_secs(),
      QUIET_LIMIT.as_secs()
    ),
  };
  let switches: u64 = wakeups.iter().map(|(_, switches)| switches).sum();
  let plural = if wakeups.len() == 1 { "" } else { "s" };
  let mut idle = format!(
    "{} wakeup{plural} ({switches} context switches) in {seconds} s; {quiet}",
    wakeups.len()
  );
  if !wakeups.is_empty() && wakeups.len() <= 10 {
    let when: Vec<String> = wakeups.iter().map(|(at, _)| format!("{at:.1}")).collect();
    idle += &format!("\n  at {} s past the minute", when.join(", "));
  }
  format!(
    "one {}x{} headless output at scale 1:\n\
     first frame: {first_frame}\n\
     idle: {idle}\n\
     memory: {rss_kib} KiB ({:.1} MiB) resident {:.0} s after the start\n\
     Crabshell's own bar draws its first frame within 100 ms, stays under 30 MiB \
     and wakes only for a clock's once-a-minute tick.\n",
    SIZE.0,
    SIZE.1,
    rss_kib as f64 / 1024.0,
    elapsed.as_secs_f64()
  )
}
