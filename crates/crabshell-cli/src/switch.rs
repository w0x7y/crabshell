//! `crabshell use`: switches the config `crabshell run` supervises to
//! another config crate. The supervisor watches one directory and can't be
//! told to watch another, so the new config's files are moved into it,
//! after a verified backup, and the supervisor's own rebuild and reload
//! pick them up. Its children in `/proc` say how that went.

use std::ffi::{OsStr, OsString};
use std::os::unix::fs::DirBuilderExt;
use std::path::{Path, PathBuf};
use std::process::ExitCode;
use std::time::{Duration, Instant, SystemTime};

/// What `crabshell use` is asked to do.
#[derive(Debug, PartialEq)]
pub(crate) enum Use {
  Dir(PathBuf),
  Restore,
  List,
}

/// Entries at the top of a config that are never copied, backed up or
/// replaced: build output, and the user's own repository.
const KEPT: [&str; 2] = ["target", ".git"];

/// Entries at the top of a config crate that `use` always copies: what
/// cargo builds from, and the usual place for pictures and fonts a config
/// builds in or reads beside itself.
const BUILT: [&str; 5] = ["Cargo.toml", "Cargo.lock", "build.rs", "src", "assets"];

/// Where a switch stages the new config and parks the old one, inside the
/// config directory so the renames stay on one filesystem. Hidden, so the
/// supervisor's watcher ignores them.
const STAGED: &str = ".crabshell-use-new";
const PARKED: &str = ".crabshell-use-old";

/// How long after the supervisor's last sign of work `use` gives up: more
/// than the 5 s an old shell gets to save before the new one starts.
const SETTLE: Duration = Duration::from_secs(7);

/// The longest a rebuild and reload may take.
const LIMIT: Duration = Duration::from_secs(20 * 60);

pub(crate) fn run(what: &Use, config: &Path, backups: &Path) -> Result<ExitCode, String> {
  let source = match what {
    Use::List => {
      let all = list(backups);
      if all.is_empty() {
        crate::log(&format!("there are no backups in {}", backups.display()));
      }
      for backup in all {
        println!("{}", backup.display());
      }
      return Ok(ExitCode::SUCCESS);
    }
    // Taken before the backup below, which would be the newest.
    Use::Restore => list(backups)
      .pop()
      .ok_or_else(|| format!("there are no backups in {}", backups.display()))?,
    Use::Dir(dir) => dir.clone(),
  };
  // A backup, by --restore or by its path, is put back as it was, config
  // crate or not; a config crate brings only what it builds from.
  let whole = matches!(what, Use::Restore) || is_backup(&source, backups);
  let source = check_source(&source, config, !whole)?;
  let supervisor = supervisor();
  let before = match supervisor {
    Some(pid) => {
      let (shells, building) = children(pid)?;
      if building {
        return Err(String::from(
          "`crabshell run` is building the config; try again once it has finished",
        ));
      }
      shells
    }
    None => Vec::new(),
  };
  let only = match whole {
    false => {
      let only = built_from(&source);
      let left: Vec<String> = top_names(&source)
        .into_iter()
        .filter(|name| !skipped(name) && !only.contains(name))
        .map(|name| name.to_string_lossy().into_owned())
        .collect();
      if !left.is_empty() {
        crate::log(&format!(
          "left out {}; `crabshell use` copies only what the config builds from",
          left.join(", ")
        ));
      }
      Some(only)
    }
    true => None,
  };
  let backup = back_up(config, backups)?;
  let saved = match &backup {
    Some(backup) => format!("; the config you had is in {}", backup.display()),
    None => String::new(),
  };
  put_in_place(&source, config, only.as_deref()).map_err(|error| {
    let back = match &backup {
      Some(backup) => format!(
        "; `crabshell use {}` puts your config back",
        backup.display()
      ),
      None => String::new(),
    };
    format!("can't put {} in place: {error}{back}", source.display())
  })?;
  let Some(pid) = supervisor else {
    crate::log(&format!("switched to {}{saved}", source.display()));
    crate::log("no `crabshell run` is running, so the next one builds it");
    return Ok(ExitCode::SUCCESS);
  };
  crate::log(&format!(
    "switched to {}{saved}; waiting for `crabshell run` (process {pid}) to build it and reload",
    source.display()
  ));
  follow(pid, &before).map_err(|problem| {
    format!(
      "{problem}\n`crabshell check` shows any errors, and `crabshell use --restore` goes back"
    )
  })?;
  crate::log(&format!(
    "switched to {}; the shell runs it now",
    source.display()
  ));
  Ok(ExitCode::SUCCESS)
}

/// Whether `dir` is one of the backups in `backups`.
fn is_backup(dir: &Path, backups: &Path) -> bool {
  let (Ok(dir), Ok(backups)) = (dir.canonicalize(), backups.canonicalize()) else {
    return false;
  };
  dir.parent() == Some(backups.as_path())
}

/// The backups, oldest first. A name is the UTC time it was made, so
/// sorting by name sorts by age; an unfinished one ends in `.partial`.
fn list(backups: &Path) -> Vec<PathBuf> {
  let mut found: Vec<PathBuf> = std::fs::read_dir(backups)
    .map(|entries| {
      entries
        .flatten()
        .filter(|entry| !entry.file_name().to_string_lossy().ends_with(".partial"))
        .filter(|entry| entry.file_type().is_ok_and(|kind| kind.is_dir()))
        .map(|entry| entry.path())
        .collect()
    })
    .unwrap_or_default();
  found.sort();
  found
}

/// `dir`, made absolute, if it isn't `config`, inside it or around it, and
/// with `crate_only`, if it is a config crate.
fn check_source(dir: &Path, config: &Path, crate_only: bool) -> Result<PathBuf, String> {
  let dir = dir
    .canonicalize()
    .map_err(|error| format!("can't read {}: {error}", dir.display()))?;
  if let Ok(config) = config.canonicalize()
    && (dir.starts_with(&config) || config.starts_with(&dir))
  {
    return Err(format!(
      "{} is the config directory, or inside it or around it",
      dir.display()
    ));
  }
  let manifest = std::fs::read_to_string(dir.join("Cargo.toml")).unwrap_or_default();
  if crate_only && (!depends_on_crabshell(&manifest) || !dir.join("src/main.rs").is_file()) {
    return Err(format!(
      "{} isn't a Crabshell config: it needs a Cargo.toml that depends on crabshell, and a \
       src/main.rs",
      dir.display()
    ));
  }
  Ok(dir)
}

/// Whether a `Cargo.toml` names `crabshell` as a dependency. A line scan,
/// not a TOML parser: a key `crabshell` or a `[dependencies.crabshell]`
/// table.
pub(crate) fn depends_on_crabshell(manifest: &str) -> bool {
  manifest.lines().map(str::trim).any(|line| {
    line == "[dependencies.crabshell]"
      || line
        .strip_prefix("crabshell")
        .is_some_and(|rest| rest.trim_start().starts_with(['=', '.']))
  })
}

/// The running `crabshell run` of this session, from its control socket's
/// name, `control-<pid>.sock`. A socket left by one that died, its
/// process id since reused, is skipped.
fn supervisor() -> Option<u32> {
  let runtime = PathBuf::from(std::env::var_os("XDG_RUNTIME_DIR")?);
  // shortcut: the first one found if several run; one per session is the norm.
  std::fs::read_dir(runtime.join("crabshell"))
    .ok()?
    .flatten()
    .filter_map(|entry| {
      let name = entry.file_name();
      let pid = name
        .to_str()?
        .strip_prefix("control-")?
        .strip_suffix(".sock")?;
      pid.parse::<u32>().ok()
    })
    .find(|pid| {
      std::fs::read_to_string(format!("/proc/{pid}/comm"))
        .is_ok_and(|comm| comm.trim() == "crabshell")
    })
}

/// The supervisor's children: the shells, and whether cargo is among them,
/// building.
fn children(pid: u32) -> Result<(Vec<u32>, bool), String> {
  let path = format!("/proc/{pid}/task/{pid}/children");
  let listed = std::fs::read_to_string(&path).map_err(|error| {
    if Path::new(&format!("/proc/{pid}")).exists() {
      format!("can't follow `crabshell run`: {path}: {error}")
    } else {
      String::from("`crabshell run` ended")
    }
  })?;
  let mut shells = Vec::new();
  let mut building = false;
  for child in listed
    .split_whitespace()
    .filter_map(|child| child.parse::<u32>().ok())
  {
    let comm = std::fs::read_to_string(format!("/proc/{child}/comm")).unwrap_or_default();
    match self::child(&comm) {
      Child::Cargo => building = true,
      Child::Shell => shells.push(child),
      Child::Unknown => {}
    }
  }
  Ok((shells, building))
}

/// What a child of the supervisor is, from its `/proc/<pid>/comm`.
#[derive(Debug, PartialEq, Eq)]
pub(crate) enum Child {
  Cargo,
  Shell,
  /// Forked but not yet started, still named `crabshell`, or already gone:
  /// counting it as a new shell made a failed build read as a shell that
  /// didn't start.
  Unknown,
}

pub(crate) fn child(comm: &str) -> Child {
  match comm.trim() {
    "cargo" => Child::Cargo,
    "" | "crabshell" => Child::Unknown,
    _ => Child::Shell,
  }
}

/// Waits until the supervisor `pid` has built the new config and its new
/// shell has replaced every one in `before`, or until it has gone quiet
/// without doing so.
fn follow(pid: u32, before: &[u32]) -> Result<(), String> {
  let started = Instant::now();
  let mut busy = Instant::now();
  let (mut built, mut tried) = (false, false);
  loop {
    std::thread::sleep(Duration::from_millis(50));
    let (shells, building) = children(pid)?;
    let new = shells.iter().any(|shell| !before.contains(shell));
    if new && !before.iter().any(|shell| shells.contains(shell)) {
      return Ok(());
    }
    if building || new {
      // Building, or the new shell runs beside the old one until ready.
      busy = Instant::now();
      built |= building;
      tried |= new;
    } else if busy.elapsed() > SETTLE {
      return Err(String::from(if tried {
        "the new config built, but its shell didn't start; the shell you had runs on"
      } else if built {
        "the new config didn't build, or built the same program; the shell you had runs on"
      } else {
        "`crabshell run` didn't rebuild"
      }));
    }
    if started.elapsed() > LIMIT {
      return Err(String::from(
        "`crabshell run` didn't finish within 20 minutes",
      ));
    }
  }
}

/// Copies `config` to a new directory under `backups`, named for the time,
/// and checks the copy. `None` when there is no config to back up.
fn back_up(config: &Path, backups: &Path) -> Result<Option<PathBuf>, String> {
  if !config.is_dir() {
    return Ok(None);
  }
  std::fs::DirBuilder::new()
    .recursive(true)
    .mode(0o700)
    .create(backups)
    .map_err(|error| format!("can't create {}: {error}", backups.display()))?;
  let seconds = SystemTime::now()
    .duration_since(SystemTime::UNIX_EPOCH)
    .map_or(0, |since| since.as_secs());
  let name = stamp(seconds);
  let mut done = backups.join(&name);
  for count in 2.. {
    if done.symlink_metadata().is_err() {
      break;
    }
    done = backups.join(format!("{name}-{count}"));
  }
  // Renamed once checked, so a half-made backup is never the newest.
  let partial = backups.join(format!("{name}.partial"));
  let _ = std::fs::remove_dir_all(&partial);
  let checked = copy_tree(config, &partial, true, None)
    .and_then(|()| Ok(listing(config, true)? == listing(&partial, false)?));
  match checked {
    Ok(true) => {}
    Ok(false) => {
      let _ = std::fs::remove_dir_all(&partial);
      return Err(format!(
        "the backup of {} didn't match it; it changed while copied, so nothing was switched",
        config.display()
      ));
    }
    Err(error) => {
      let _ = std::fs::remove_dir_all(&partial);
      return Err(format!(
        "can't back up {} to {}: {error}",
        config.display(),
        partial.display()
      ));
    }
  }
  std::fs::rename(&partial, &done)
    .map_err(|error| format!("can't name the backup {}: {error}", done.display()))?;
  Ok(Some(done))
}

/// `YYYYMMDD-HHMMSS` in UTC for `seconds` since 1970, from Howard
/// Hinnant's `civil_from_days`.
pub(crate) fn stamp(seconds: u64) -> String {
  let days = i64::try_from(seconds / 86_400).unwrap_or(0) + 719_468;
  let (era, day_of_era) = (days.div_euclid(146_097), days.rem_euclid(146_097));
  let year_of_era =
    (day_of_era - day_of_era / 1460 + day_of_era / 36_524 - day_of_era / 146_096) / 365;
  let day_of_year = day_of_era - (365 * year_of_era + year_of_era / 4 - year_of_era / 100);
  let shifted_month = (5 * day_of_year + 2) / 153;
  let day = day_of_year - (153 * shifted_month + 2) / 5 + 1;
  let month = if shifted_month < 10 {
    shifted_month + 3
  } else {
    shifted_month - 9
  };
  let year = year_of_era + era * 400 + i64::from(month <= 2);
  let time = seconds % 86_400;
  format!(
    "{year:04}{month:02}{day:02}-{:02}{:02}{:02}",
    time / 3600,
    time % 3600 / 60,
    time % 60
  )
}

/// Whether a top-level entry stays out of copies: `KEPT`, and a switch's
/// own staging.
fn skipped(name: &OsStr) -> bool {
  KEPT
    .iter()
    .chain(&[STAGED, PARKED])
    .any(|kept| name == *kept)
}

/// Copies the tree at `from` to a new directory `to`, symlinks as
/// symlinks, leaving out [`skipped`] entries at the top, and with `only`,
/// any top entry it doesn't name.
fn copy_tree(from: &Path, to: &Path, top: bool, only: Option<&[OsString]>) -> std::io::Result<()> {
  std::fs::create_dir(to)?;
  for entry in std::fs::read_dir(from)? {
    let entry = entry?;
    let name = entry.file_name();
    if top && (skipped(&name) || only.is_some_and(|only| !only.contains(&name))) {
      continue;
    }
    let (path, copy) = (entry.path(), to.join(&name));
    let kind = entry.file_type()?;
    if kind.is_dir() {
      copy_tree(&path, &copy, false, None)?;
    } else if kind.is_symlink() {
      std::os::unix::fs::symlink(std::fs::read_link(&path)?, &copy)?;
    } else if kind.is_file() {
      std::fs::copy(&path, &copy)?;
    } else {
      return Err(std::io::Error::other(format!(
        "{} isn't a file, directory or symlink",
        path.display()
      )));
    }
  }
  Ok(())
}

/// One entry of a tree, for comparing a backup with its original.
#[derive(PartialEq)]
enum Entry {
  Dir,
  File(Vec<u8>),
  Link(PathBuf),
}

/// Every entry under `dir` with its contents, by path, sorted.
fn listing(dir: &Path, top: bool) -> std::io::Result<Vec<(PathBuf, Entry)>> {
  let mut found = Vec::new();
  walk(dir, Path::new(""), top, &mut found)?;
  found.sort_by(|a, b| a.0.cmp(&b.0));
  Ok(found)
}

fn walk(
  dir: &Path,
  under: &Path,
  top: bool,
  found: &mut Vec<(PathBuf, Entry)>,
) -> std::io::Result<()> {
  for entry in std::fs::read_dir(dir)? {
    let entry = entry?;
    if top && skipped(&entry.file_name()) {
      continue;
    }
    let (path, at) = (entry.path(), under.join(entry.file_name()));
    let kind = entry.file_type()?;
    let item = if kind.is_dir() {
      walk(&path, &at, false, found)?;
      Entry::Dir
    } else if kind.is_symlink() {
      Entry::Link(std::fs::read_link(&path)?)
    } else {
      Entry::File(std::fs::read(&path)?)
    };
    found.push((at, item));
  }
  Ok(())
}

/// Makes `config` hold what `source` holds, but for [`KEPT`] entries and,
/// with `only`, top entries it doesn't name. The
/// new config is copied in beside the old first, then each entry is
/// renamed into place, `src` and `Cargo.toml` last: the supervisor builds
/// 300 ms after its last change to them, by when the rest has arrived.
fn put_in_place(source: &Path, config: &Path, only: Option<&[OsString]>) -> std::io::Result<()> {
  std::fs::create_dir_all(config)?;
  let (staged, parked) = (config.join(STAGED), config.join(PARKED));
  // Left by a switch that was stopped halfway.
  for dir in [&staged, &parked] {
    if dir.symlink_metadata().is_ok() {
      std::fs::remove_dir_all(dir)?;
    }
  }
  copy_tree(source, &staged, true, only)?;
  std::fs::create_dir(&parked)?;
  for entry in std::fs::read_dir(config)? {
    let name = entry?.file_name();
    if !skipped(&name) && staged.join(&name).symlink_metadata().is_err() {
      std::fs::rename(config.join(&name), parked.join(&name))?;
    }
  }
  let mut names: Vec<_> = std::fs::read_dir(&staged)?
    .map(|entry| entry.map(|entry| entry.file_name()))
    .collect::<Result<_, _>>()?;
  names.sort_by_key(|name| (name == "src", name == "Cargo.toml"));
  for name in names {
    if config.join(&name).symlink_metadata().is_ok() {
      std::fs::rename(config.join(&name), parked.join(&name))?;
    }
    std::fs::rename(staged.join(&name), config.join(&name))?;
  }
  std::fs::remove_dir(&staged)?;
  std::fs::remove_dir_all(&parked)
}

/// The names at the top of `dir`, sorted.
fn top_names(dir: &Path) -> Vec<OsString> {
  let mut names: Vec<OsString> = std::fs::read_dir(dir)
    .map(|entries| entries.flatten().map(|entry| entry.file_name()).collect())
    .unwrap_or_default();
  names.sort();
  names
}

/// The top entries of the config crate at `dir`, a canonical path, that
/// its build reads: [`BUILT`], and those a `path = "..."` or `build = "..."`
/// in its `Cargo.toml` or a plain string in an `include_bytes!` or
/// `include_str!` under `src` names.
fn built_from(dir: &Path) -> Vec<OsString> {
  let mut named: Vec<PathBuf> = Vec::new();
  let manifest = std::fs::read_to_string(dir.join("Cargo.toml")).unwrap_or_default();
  for key in ["path", "build"] {
    named.extend(strings_after(&manifest, key, '=').map(|path| dir.join(path)));
  }
  // Symlinks aren't followed, so a loop can't keep the walk going.
  let mut dirs = vec![dir.join("src")];
  while let Some(at) = dirs.pop() {
    for entry in std::fs::read_dir(&at).into_iter().flatten().flatten() {
      let (path, kind) = (entry.path(), entry.file_type());
      if kind.as_ref().is_ok_and(std::fs::FileType::is_dir) {
        dirs.push(path);
      } else if path.extension() == Some(OsStr::new("rs"))
        && let Ok(text) = std::fs::read_to_string(&path)
      {
        for include in ["include_bytes!", "include_str!"] {
          named.extend(strings_after(&text, include, '(').map(|file| at.join(file)));
        }
      }
    }
  }
  let mut names: Vec<OsString> = BUILT.iter().map(OsString::from).collect();
  for path in named {
    // Canonical, so `..` is resolved; one outside `dir` isn't copied.
    let top = path.canonicalize().ok().and_then(|path| {
      let inside = path.strip_prefix(dir).ok()?;
      inside
        .components()
        .next()
        .map(|top| top.as_os_str().to_owned())
    });
    if let Some(top) = top.filter(|top| !names.contains(top)) {
      names.push(top);
    }
  }
  names
}

/// Each string literal in `text` that follows `word`, spaces and `then`,
/// as in `path = "x"` or `include_bytes!("x")`. A line scan, not a parser.
fn strings_after<'a>(text: &'a str, word: &'a str, then: char) -> impl Iterator<Item = &'a str> {
  text.match_indices(word).filter_map(move |(at, _)| {
    let rest = text[at + word.len()..].trim_start();
    let rest = rest.strip_prefix(then)?.trim_start().strip_prefix('"')?;
    rest.split_once('"').map(|(found, _)| found)
  })
}
