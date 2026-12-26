//! `crabshell install`: lists desktop presets from `desktops/presets.json`
//! on `main`, downloads a single built-in preset or a commit-pinned
//! community repository via sparse `git`, checks CLI version, compositor
//! and PAM compatibility, asks for confirmation, and switches via
//! [`switch::run`] (or saves to `--to DIR`).

use std::io::{BufRead, ErrorKind, Write};
use std::os::unix::fs::DirBuilderExt;
use std::path::{Path, PathBuf};
use std::process::{Command, ExitCode, Stdio};

use crate::setup::{self, PamStatus};
use crate::switch;

/// Upstream repository holding `desktops/presets.json` and `desktops/<name>/`.
const REPO_URL: &str = "https://github.com/w0x7y/crabshell";

/// Path of the preset catalog inside the repository.
const CATALOG_PATH: &str = "desktops/presets.json";

/// Shared desktop keybinds documentation.
const KEYBINDS_URL: &str = "https://w0x7y.dev/crabshell/desktops.html#keybinds";

/// What `crabshell install` is asked to do.
#[derive(Debug, PartialEq, Eq)]
pub(crate) enum Ask {
  /// List every preset in the catalog.
  List,
  /// Download `name`, and either save it into `to` or confirm and switch.
  Preset { name: String, to: Option<PathBuf> },
}

/// Where a preset's source files live.
#[derive(Debug, PartialEq, Eq)]
pub(crate) enum Source {
  /// Built-in preset at `desktops/<name>/` in the main Crabshell repo.
  InRepo,
  /// Community preset in an external Git repository pinned to a commit SHA.
  External {
    repo: String,
    commit: String,
    subdir: Option<String>,
  },
}

/// One preset entry read from `desktops/presets.json`.
#[derive(Debug, PartialEq)]
pub(crate) struct Preset {
  pub(crate) name: String,
  pub(crate) min_cli: String,
  pub(crate) summary: String,
  pub(crate) compositors: Vec<String>,
  pub(crate) renderer: String,
  pub(crate) needs: String,
  pub(crate) rss_mib: Option<f64>,
  pub(crate) author: Option<String>,
  pub(crate) source: Source,
}

/// Temporary sparse-clone workspace under `$XDG_CACHE_HOME/crabshell`,
/// removed when dropped.
struct Staging {
  path: PathBuf,
}

impl Staging {
  fn create(cache_root: &Path) -> Result<Self, String> {
    std::fs::DirBuilder::new()
      .recursive(true)
      .mode(0o700)
      .create(cache_root)
      .map_err(|error| format!("can't create {}: {error}", cache_root.display()))?;
    prune_stale(cache_root);
    let path = cache_root.join(format!("install-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&path);
    std::fs::DirBuilder::new()
      .mode(0o700)
      .create(&path)
      .map_err(|error| format!("can't create {}: {error}", path.display()))?;
    Ok(Self { path })
  }
}

impl Drop for Staging {
  fn drop(&mut self) {
    let _ = std::fs::remove_dir_all(&self.path);
  }
}

/// Removes leftover `install-<pid>` folders left by dead processes.
fn prune_stale(cache_root: &Path) {
  let Ok(entries) = std::fs::read_dir(cache_root) else {
    return;
  };
  let me = std::process::id();
  for entry in entries.flatten() {
    let name = entry.file_name();
    let Some(pid) = name
      .to_str()
      .and_then(|s| s.strip_prefix("install-"))
      .and_then(|s| s.parse::<u32>().ok())
    else {
      continue;
    };
    if pid != me && !Path::new(&format!("/proc/{pid}")).exists() {
      let _ = std::fs::remove_dir_all(entry.path());
    }
  }
}

/// Repository URL to clone from. Debug builds allow `CRABSHELL_INSTALL_REPO`
/// so integration tests can point at a local bare `file://` repository.
fn repo_url() -> String {
  #[cfg(debug_assertions)]
  if let Ok(url) = std::env::var("CRABSHELL_INSTALL_REPO")
    && !url.is_empty()
  {
    return url;
  }
  String::from(REPO_URL)
}

/// Root path checked for PAM service files. Debug builds allow
/// `CRABSHELL_INSTALL_ROOT` so tests can simulate PAM configurations.
fn pam_root() -> PathBuf {
  #[cfg(debug_assertions)]
  if let Some(root) = std::env::var_os("CRABSHELL_INSTALL_ROOT")
    && !root.is_empty()
  {
    return PathBuf::from(root);
  }
  PathBuf::from("/")
}

/// Current compositor from environment variables, in the same order as
/// `crates/crabshell/src/desktop.rs`.
pub(crate) fn detect_compositor() -> Option<&'static str> {
  let set = |name: &str| std::env::var_os(name).is_some_and(|value| !value.is_empty());
  if set("HYPRLAND_INSTANCE_SIGNATURE") {
    Some("hyprland")
  } else if set("NIRI_SOCKET") {
    Some("niri")
  } else if set("SWAYSOCK") {
    Some("sway")
  } else {
    None
  }
}

/// Parses `major.minor` or `major.minor.patch`, stripping any prerelease or
/// build suffix.
pub(crate) fn parse_version(text: &str) -> Result<(u64, u64, u64), String> {
  let core = text.split(['-', '+']).next().unwrap_or(text);
  let mut parts = core.split('.');
  let parse = |part: Option<&str>| -> Result<u64, String> {
    part
      .ok_or_else(|| format!("invalid version `{text}`"))?
      .parse::<u64>()
      .map_err(|_| format!("invalid version `{text}`"))
  };
  let major = parse(parts.next())?;
  let minor = parse(parts.next())?;
  let patch = match parts.next() {
    Some(part) => parse(Some(part))?,
    None => 0,
  };
  if parts.next().is_some() {
    return Err(format!("invalid version `{text}`"));
  }
  Ok((major, minor, patch))
}

/// Whether `current` satisfies `required` (`current >= required`).
pub(crate) fn version_meets(current: &str, required: &str) -> Result<bool, String> {
  Ok(parse_version(current)? >= parse_version(required)?)
}

/// Whether `name` is a safe preset folder name (`[a-z0-9-]`, starting with
/// an ASCII letter or digit).
pub(crate) fn valid_preset_name(name: &str) -> bool {
  let bytes = name.as_bytes();
  !bytes.is_empty()
    && bytes[0].is_ascii_alphanumeric()
    && bytes
      .iter()
      .all(|&b| b.is_ascii_lowercase() || b.is_ascii_digit() || b == b'-')
}

/// Whether `file:///` external preset repos are allowed. Restricted to debug
/// builds when `CRABSHELL_INSTALL_REPO` is set so integration tests can clone
/// local bare repos while release builds only allow `https://`.
fn allow_file_repos() -> bool {
  #[cfg(debug_assertions)]
  {
    std::env::var_os("CRABSHELL_INSTALL_REPO").is_some_and(|value| !value.is_empty())
  }
  #[cfg(not(debug_assertions))]
  {
    false
  }
}

/// Whether `text` is free of ASCII control characters (prevents terminal
/// escape spoofing in prompts and git arguments).
fn no_control_chars(text: &str) -> bool {
  text.bytes().all(|b| b >= 0x20 && b != 0x7f)
}

/// Whether `url` is a safe external repository URL. Production builds only
/// allow `https://` URLs with a dotted host, no embedded credentials and no
/// trailing slash.
pub(crate) fn valid_repo_url(url: &str, allow_file: bool) -> bool {
  if url.is_empty()
    || url.len() > 512
    || !no_control_chars(url)
    || url
      .bytes()
      .any(|b| b.is_ascii_whitespace() || matches!(b, b'?' | b'#' | b'\\'))
    || url.ends_with('/')
  {
    return false;
  }
  if let Some(rest) = url.strip_prefix("https://") {
    let Some((host, path)) = rest.split_once('/') else {
      return false;
    };
    return !host.is_empty()
      && !host.contains('@')
      && !host.starts_with(['-', '.'])
      && host.contains('.')
      && path.split('/').any(|seg| !seg.is_empty());
  }
  allow_file && url.starts_with("file:///") && url.len() > "file:///".len()
}

/// Whether `sha` is a full lowercase 40-char SHA-1 or 64-char SHA-256 hex OID.
pub(crate) fn valid_commit_sha(sha: &str) -> bool {
  matches!(sha.len(), 40 | 64)
    && sha
      .bytes()
      .all(|b| b.is_ascii_digit() || (b'a'..=b'f').contains(&b))
}

/// Whether `subdir` is a safe relative directory path inside a repository.
pub(crate) fn valid_subdir(subdir: &str) -> bool {
  !subdir.is_empty()
    && subdir.len() <= 256
    && no_control_chars(subdir)
    && !subdir.starts_with(['-', '/'])
    && !subdir.ends_with('/')
    && !subdir.contains('\\')
    && subdir
      .split('/')
      .all(|seg| !seg.is_empty() && seg != "." && seg != ".." && seg != ".git")
}

/// Parses `desktops/presets.json`, ignoring unknown fields so older 1.x CLIs
/// keep reading newer catalogs.
pub(crate) fn parse_catalog(text: &str) -> Result<Vec<Preset>, String> {
  let value: serde_json::Value =
    serde_json::from_str(text).map_err(|error| format!("catalog doesn't parse: {error}"))?;
  let items = value
    .get("presets")
    .and_then(serde_json::Value::as_array)
    .ok_or("catalog is missing a `presets` list")?;
  let allow_file = allow_file_repos();
  let mut presets = Vec::with_capacity(items.len());
  for item in items {
    let string = |key: &str| -> Result<String, String> {
      item
        .get(key)
        .and_then(serde_json::Value::as_str)
        .map(str::to_owned)
        .ok_or_else(|| format!("catalog entry is missing `{key}`"))
    };
    let name = string("name")?;
    if !valid_preset_name(&name) {
      return Err(format!("catalog has invalid preset name `{name}`"));
    }
    let optional_string = |key: &str| -> Result<Option<String>, String> {
      match item.get(key) {
        None | Some(serde_json::Value::Null) => Ok(None),
        Some(serde_json::Value::String(s)) => Ok(Some(s.clone())),
        Some(_) => Err(format!("catalog entry `{name}` has a non-string `{key}`")),
      }
    };
    let min_cli = string("min_cli")?;
    parse_version(&min_cli)?;
    let summary = string("summary")?;
    let renderer = string("renderer")?;
    let needs = item
      .get("needs")
      .and_then(serde_json::Value::as_str)
      .unwrap_or("")
      .to_owned();
    let compositors = item
      .get("compositors")
      .and_then(serde_json::Value::as_array)
      .ok_or_else(|| format!("catalog entry `{name}` is missing `compositors`"))?
      .iter()
      .map(|entry| {
        entry
          .as_str()
          .map(str::to_owned)
          .ok_or_else(|| format!("catalog entry `{name}` has a non-string compositor"))
      })
      .collect::<Result<Vec<_>, _>>()?;
    let rss_mib = match item.get("rss_mib") {
      None | Some(serde_json::Value::Null) => None,
      Some(number) => Some(
        number
          .as_f64()
          .ok_or_else(|| format!("catalog entry `{name}` has a non-numeric `rss_mib`"))?,
      ),
    };
    let author = optional_string("author")?;
    if let Some(ref who) = author
      && (who.trim().is_empty() || who.len() > 100 || !no_control_chars(who))
    {
      return Err(format!("catalog entry `{name}` has an invalid `author`"));
    }
    let repo = optional_string("repo")?;
    let commit = optional_string("commit")?;
    let subdir = optional_string("subdir")?;
    let source = match (repo, commit, subdir) {
      (None, None, None) => Source::InRepo,
      (None, _, _) => {
        return Err(format!(
          "catalog entry `{name}` sets `commit` or `subdir` without `repo`"
        ));
      }
      (Some(_), None, _) => {
        return Err(format!(
          "catalog entry `{name}` sets `repo` without a pinned `commit`"
        ));
      }
      (Some(repo), Some(commit), subdir) => {
        if !valid_repo_url(&repo, allow_file) {
          return Err(format!("catalog entry `{name}` has an invalid `repo` URL"));
        }
        if !valid_commit_sha(&commit) {
          return Err(format!(
            "catalog entry `{name}` has an invalid `commit` SHA"
          ));
        }
        if let Some(ref sub) = subdir
          && !valid_subdir(sub)
        {
          return Err(format!("catalog entry `{name}` has an invalid `subdir`"));
        }
        Source::External {
          repo,
          commit,
          subdir,
        }
      }
    };
    presets.push(Preset {
      name,
      min_cli,
      summary,
      compositors,
      renderer,
      needs,
      rss_mib,
      author,
      source,
    });
  }
  Ok(presets)
}

/// Whether the user confirmed at a `[y/N]` prompt.
pub(crate) fn is_confirmed(answer: &str) -> bool {
  matches!(answer.trim().to_ascii_lowercase().as_str(), "y" | "yes")
}

/// Builds a `git` command that ignores user hooks, submodules, `ext::`,
/// fsmonitor and inherited repo vars.
fn git(cwd: Option<&Path>) -> Command {
  let mut cmd = Command::new("git");
  cmd
    .args([
      "-c",
      "core.hooksPath=/dev/null",
      "-c",
      "core.fsmonitor=false",
      "-c",
      "submodule.recurse=false",
      "-c",
      "protocol.ext.allow=never",
    ])
    .env("GIT_TERMINAL_PROMPT", "0")
    .env_remove("GIT_DIR")
    .env_remove("GIT_WORK_TREE")
    .env_remove("GIT_INDEX_FILE");
  if let Some(dir) = cwd {
    cmd.current_dir(dir);
  }
  cmd
}

/// Runs `cmd`, capturing stdout and stderr, and returns stdout on success.
fn git_output(mut cmd: Command, action: &str) -> Result<String, String> {
  let output = cmd.output().map_err(|error| match error.kind() {
    ErrorKind::NotFound => String::from("install needs git on PATH"),
    _ => format!("can't run git to {action}: {error}"),
  })?;
  if !output.status.success() {
    let stderr = String::from_utf8_lossy(&output.stderr);
    let detail = stderr.trim();
    if detail.is_empty() {
      return Err(format!("git failed to {action}"));
    }
    return Err(format!("git failed to {action}: {detail}"));
  }
  String::from_utf8(output.stdout).map_err(|_| format!("git output to {action} isn't UTF-8"))
}

/// Runs `cmd` with stderr inherited so large sparse checkouts show progress.
fn git_progress(mut cmd: Command, action: &str) -> Result<(), String> {
  let status = cmd
    .stdout(Stdio::null())
    .stderr(Stdio::inherit())
    .status()
    .map_err(|error| match error.kind() {
      ErrorKind::NotFound => String::from("install needs git on PATH"),
      _ => format!("can't run git to {action}: {error}"),
    })?;
  if !status.success() {
    return Err(format!("git failed to {action}"));
  }
  Ok(())
}

/// Clones `repo` with `--no-checkout --depth 1 --filter=blob:none` into
/// `staging` and returns the parsed catalog from `HEAD:desktops/presets.json`.
fn fetch_catalog(staging: &Path, repo: &str) -> Result<Vec<Preset>, String> {
  let mut clone = git(None);
  clone
    .args([
      "clone",
      "--quiet",
      "--no-checkout",
      "--depth",
      "1",
      "--filter=blob:none",
      "--",
      repo,
    ])
    .arg(staging);
  git_output(clone, "fetch the preset catalog")?;

  let mut show = git(Some(staging));
  show.args(["show", &format!("HEAD:{CATALOG_PATH}")]);
  let text = git_output(show, "read desktops/presets.json")?;
  parse_catalog(&text)
}

/// Checks out only `desktops/<name>` inside `catalog_dir` and returns the
/// preset directory and short commit SHA.
fn checkout_in_repo(catalog_dir: &Path, name: &str) -> Result<(PathBuf, String), String> {
  let mut init = git(Some(catalog_dir));
  init.args(["sparse-checkout", "init", "--cone"]);
  git_output(init, "configure sparse checkout")?;

  let mut set = git(Some(catalog_dir));
  set.args(["sparse-checkout", "set", "--", &format!("desktops/{name}")]);
  git_output(set, &format!("select preset `{name}`"))?;

  let mut checkout = git(Some(catalog_dir));
  checkout.args(["checkout", "HEAD"]);
  git_progress(checkout, &format!("download preset `{name}`"))?;

  let mut rev = git(Some(catalog_dir));
  rev.args(["rev-parse", "--short", "HEAD"]);
  let short = git_output(rev, "read commit SHA")?.trim().to_owned();
  Ok((catalog_dir.join("desktops").join(name), short))
}

/// Fetches a single pinned commit from an external community repository into
/// `preset_dir`, verifies `HEAD == commit`, ensures `subdir` stays inside the
/// checkout, and returns the config directory and short commit SHA.
fn checkout_external(
  preset_dir: &Path,
  name: &str,
  repo: &str,
  commit: &str,
  subdir: Option<&str>,
) -> Result<(PathBuf, String), String> {
  std::fs::DirBuilder::new()
    .mode(0o700)
    .create(preset_dir)
    .map_err(|error| format!("can't create {}: {error}", preset_dir.display()))?;

  let mut init = git(Some(preset_dir));
  init.args(["init", "--quiet"]);
  git_output(init, "initialize external checkout")?;

  let mut remote = git(Some(preset_dir));
  remote.args(["remote", "add", "origin", "--", repo]);
  git_output(remote, "configure external remote")?;

  if let Some(sub) = subdir {
    let mut sparse_init = git(Some(preset_dir));
    sparse_init.args(["sparse-checkout", "init", "--cone"]);
    git_output(sparse_init, "configure sparse checkout")?;

    let mut sparse_set = git(Some(preset_dir));
    sparse_set.args(["sparse-checkout", "set", "--", sub]);
    git_output(sparse_set, &format!("select subdir `{sub}`"))?;

    let mut fetch = git(Some(preset_dir));
    fetch.args([
      "fetch",
      "--quiet",
      "--depth",
      "1",
      "--filter=blob:none",
      "origin",
      commit,
    ]);
    git_output(fetch, &format!("fetch preset `{name}`"))?;

    let mut checkout = git(Some(preset_dir));
    checkout.args(["checkout", "FETCH_HEAD"]);
    git_progress(checkout, &format!("download preset `{name}`"))?;
  } else {
    let mut fetch = git(Some(preset_dir));
    fetch.args(["fetch", "--depth", "1", "origin", commit]);
    git_progress(fetch, &format!("fetch preset `{name}`"))?;

    let mut checkout = git(Some(preset_dir));
    checkout.args(["checkout", "--quiet", "FETCH_HEAD"]);
    git_output(checkout, &format!("check out preset `{name}`"))?;
  }

  let mut full = git(Some(preset_dir));
  full.args(["rev-parse", "HEAD"]);
  let actual = git_output(full, "verify commit SHA")?.trim().to_owned();
  if actual != commit {
    return Err(format!(
      "preset `{name}` checked out commit {actual}, expected pinned commit {commit}"
    ));
  }

  let mut rev = git(Some(preset_dir));
  rev.args(["rev-parse", "--short", "HEAD"]);
  let short = git_output(rev, "read commit SHA")?.trim().to_owned();

  let root_canon = preset_dir
    .canonicalize()
    .map_err(|error| format!("can't resolve checkout directory: {error}"))?;
  let raw_source = match subdir {
    Some(sub) => preset_dir.join(sub),
    None => preset_dir.to_path_buf(),
  };
  let source = raw_source.canonicalize().map_err(|error| {
    format!("preset `{name}` directory isn't present in commit {short}: {error}")
  })?;
  if !source.starts_with(&root_canon) {
    return Err(format!(
      "preset `{name}` subdir escapes the repository checkout"
    ));
  }
  if !source.is_dir() {
    return Err(format!(
      "preset `{name}` subdir in commit {short} isn't a directory"
    ));
  }
  Ok((source, short))
}

/// Downloads `preset` from either the main Crabshell repo or its pinned
/// external repository.
fn checkout_preset_source(
  staging_root: &Path,
  catalog_dir: &Path,
  preset: &Preset,
) -> Result<(PathBuf, String), String> {
  match &preset.source {
    Source::InRepo => checkout_in_repo(catalog_dir, &preset.name),
    Source::External {
      repo,
      commit,
      subdir,
    } => checkout_external(
      &staging_root.join("preset"),
      &preset.name,
      repo,
      commit,
      subdir.as_deref(),
    ),
  }
}

/// Prints the preset catalog as an aligned plain-text list.
fn print_list(presets: &[Preset]) {
  let name_width = presets
    .iter()
    .map(|p| p.name.len())
    .max()
    .unwrap_or(0)
    .max(6);
  let comp_width = presets
    .iter()
    .map(|p| p.compositors.join(",").len())
    .max()
    .unwrap_or(0)
    .max(11);
  let has_rss = presets.iter().any(|p| p.rss_mib.is_some());
  for preset in presets {
    let comps = preset.compositors.join(",");
    let desc = match &preset.author {
      Some(author) => format!("{} (by {author})", preset.summary),
      None => preset.summary.clone(),
    };
    if has_rss {
      let rss = match preset.rss_mib {
        Some(mib) => format!("{mib:>5.1} MiB"),
        None => String::from("    -    "),
      };
      println!(
        "{:<name_width$}  {:<comp_width$}  {rss}  {desc}",
        preset.name, comps
      );
    } else {
      println!(
        "{:<name_width$}  {:<comp_width$}  {desc}",
        preset.name, comps
      );
    }
  }
  println!(
    "\nrun `crabshell install NAME` to install a preset, or `crabshell install NAME --to DIR` to download it without switching"
  );
}

/// Shows what switching will do and asks for explicit `y`/`yes` confirmation.
fn confirm_switch(preset: &Preset, config: &Path, pam: PamStatus) -> Result<bool, String> {
  println!("preset: {}", preset.name);
  if let Some(author) = &preset.author {
    println!("author: {author}");
  }
  println!("summary: {}", preset.summary);
  println!("renderer: {}", preset.renderer);
  println!("compositors: {}", preset.compositors.join(", "));
  if !preset.needs.is_empty() {
    println!("needs: {}", preset.needs);
  }
  match &preset.source {
    Source::InRepo => {
      println!(
        "note: this preset locks the screen on suspend; verify you can unlock or recover on another virtual terminal"
      );
    }
    Source::External {
      repo,
      commit,
      subdir,
    } => {
      println!("repo: {repo}");
      println!("commit: {commit}");
      if let Some(sub) = subdir {
        println!("subdir: {sub}");
      }
      println!(
        "note: community preset from a third-party repository; installing compiles and runs its Rust code (inspect first with `crabshell install {} --to DIR`)",
        preset.name
      );
      println!(
        "note: if this preset locks the screen on suspend, verify you can unlock or recover on another virtual terminal"
      );
    }
  }
  if pam == PamStatus::FallbackLogin {
    println!(
      "note: /etc/pam.d/crabshell isn't installed; the lock screen falls back to `login` until you run `sudo crabshell setup lock`"
    );
  }
  if config.is_dir() {
    println!(
      "existing config in {} will be backed up (restore anytime with `crabshell use --restore`)",
      config.display()
    );
  } else {
    println!("this will create a new config in {}", config.display());
  }
  print!("Switch {} to {}? [y/N] ", config.display(), preset.name);
  std::io::stdout()
    .flush()
    .map_err(|error| format!("can't flush prompt: {error}"))?;
  let mut line = String::new();
  let read = std::io::stdin()
    .lock()
    .read_line(&mut line)
    .map_err(|error| format!("can't read confirmation: {error}"))?;
  if read == 0 {
    println!();
    return Ok(false);
  }
  Ok(is_confirmed(&line))
}

pub(crate) fn run(
  ask: &Ask,
  config: &Path,
  target: &Path,
  backups: &Path,
) -> Result<ExitCode, String> {
  if let Ask::Preset { to: Some(dest), .. } = ask
    && dest.symlink_metadata().is_ok()
  {
    return Err(format!(
      "{} already exists; `--to` only writes to a new directory",
      dest.display()
    ));
  }

  let cache_root = target.parent().unwrap_or(target);
  let staging = Staging::create(cache_root)?;
  let catalog_dir = staging.path.join("catalog");
  let repo = repo_url();
  let presets = fetch_catalog(&catalog_dir, &repo)?;

  let Ask::Preset { name, to } = ask else {
    print_list(&presets);
    return Ok(ExitCode::SUCCESS);
  };

  let Some(preset) = presets.iter().find(|p| p.name == *name) else {
    let names: Vec<&str> = presets.iter().map(|p| p.name.as_str()).collect();
    return Err(format!(
      "unknown preset `{name}`; choose one of: {}",
      names.join(", ")
    ));
  };

  let current = env!("CARGO_PKG_VERSION");
  if !version_meets(current, &preset.min_cli)? {
    return Err(format!(
      "preset `{}` requires crabshell {} or newer (this is {current})",
      preset.name, preset.min_cli
    ));
  }

  if let Some(dest) = to {
    let (source, commit) = checkout_preset_source(&staging.path, &catalog_dir, preset)?;
    if !source.join("Cargo.toml").is_file() || !source.join("src/main.rs").is_file() {
      return Err(format!(
        "preset `{}` in commit {commit} isn't a valid Crabshell config",
        preset.name
      ));
    }
    if let Some(parent) = dest.parent()
      && !parent.as_os_str().is_empty()
    {
      std::fs::create_dir_all(parent)
        .map_err(|error| format!("can't create {}: {error}", parent.display()))?;
    }
    if let Err(error) = switch::copy_tree(&source, dest, true, None) {
      let _ = std::fs::remove_dir_all(dest);
      return Err(format!("can't write {}: {error}", dest.display()));
    }
    println!(
      "downloaded {} ({commit}) into {}",
      preset.name,
      dest.display()
    );
    if let Source::External { repo, .. } = &preset.source {
      println!("source: {repo}");
    }
    if !preset.needs.is_empty() {
      println!("needs: {}", preset.needs);
    }
    println!(
      "preview it with `crabshell preview {}`, or switch to it with `crabshell use {}`",
      dest.display(),
      dest.display()
    );
    return Ok(ExitCode::SUCCESS);
  }

  if let Some(compositor) = detect_compositor() {
    if !preset.compositors.iter().any(|c| c == compositor) {
      return Err(format!(
        "preset `{}` targets {}, not {compositor}; nothing was switched. Download it without switching via `crabshell install {} --to DIR`",
        preset.name,
        preset.compositors.join(", "),
        preset.name
      ));
    }
  } else {
    crate::log("no compositor detected in environment; continuing");
  }

  let pam = setup::pam_status(&pam_root());
  if pam == PamStatus::Missing {
    return Err(format!(
      "neither /etc/pam.d/crabshell nor /etc/pam.d/login exists; `{}` locks the screen on suspend and would reject every password; nothing was switched. Download it without switching via `crabshell install {} --to DIR`",
      preset.name, preset.name
    ));
  }

  let had_config = config.is_dir();
  if !confirm_switch(preset, config, pam)? {
    return Err(String::from("canceled; nothing was switched"));
  }

  let (source, commit) = checkout_preset_source(&staging.path, &catalog_dir, preset)?;
  let code = switch::run(&switch::Use::Dir(source), config, backups)?;
  if code == ExitCode::SUCCESS {
    println!("installed {} ({commit})", preset.name);
    if !preset.needs.is_empty() {
      println!("needs: {}", preset.needs);
    }
    match &preset.source {
      Source::InRepo => {
        println!("keybinds: {KEYBINDS_URL}");
        if had_config {
          println!(
            "this preset locks the screen on suspend; run `crabshell use --restore` to go back"
          );
        } else {
          println!(
            "this preset locks the screen on suspend; test unlocking on another virtual terminal"
          );
        }
      }
      Source::External { repo, .. } => {
        println!("source: {repo}");
        if had_config {
          println!("run `crabshell use --restore` to go back");
        }
      }
    }
  }
  Ok(code)
}
