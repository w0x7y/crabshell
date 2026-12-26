//! `crabshell install`: catalog listing, sparse git download, version,
//! compositor and PAM checks, confirmation prompt and `--to DIR`.

use std::io::Write;
use std::path::{Path, PathBuf};
use std::process::{Command, Output, Stdio};

use super::*;

/// Creates a bare local git repository with `uploadpack.allowFilter=true`,
/// containing `desktops/presets.json` and two small presets (`sway-ok` and
/// `hypr-only`, plus `future-cli` requiring CLI 99.0).
fn make_preset_repo(root: &Path) -> String {
  let work = root.join("repo-work");
  let bare = root.join("repo.git");
  std::fs::create_dir_all(&work).expect("repo work dir");
  let run_git = |dir: &Path, args: &[&str]| {
    let status = Command::new("git")
      .current_dir(dir)
      .args(args)
      .env("GIT_AUTHOR_NAME", "test")
      .env("GIT_AUTHOR_EMAIL", "test@example.com")
      .env("GIT_COMMITTER_NAME", "test")
      .env("GIT_COMMITTER_EMAIL", "test@example.com")
      .stdout(Stdio::null())
      .stderr(Stdio::piped())
      .output()
      .expect("git runs");
    assert!(
      status.status.success(),
      "git {args:?} failed: {}",
      text(&status.stderr)
    );
  };

  run_git(&work, &["init", "-b", "main"]);
  fake_source(
    &work.join("desktops/sway-ok"),
    "fn main() { /* sway-ok */ }",
  );
  fake_source(
    &work.join("desktops/hypr-only"),
    "fn main() { /* hypr-only */ }",
  );
  fake_source(
    &work.join("desktops/future-cli"),
    "fn main() { /* future */ }",
  );
  // Remove build junk from the fake sources before committing.
  for name in ["sway-ok", "hypr-only", "future-cli"] {
    let _ = std::fs::remove_dir_all(work.join("desktops").join(name).join("target"));
  }

  let catalog = serde_json::json!({
    "measured": {
      "crabshell": "1.4.0",
      "date": "2026-12-26",
      "on": "headless Sway test"
    },
    "presets": [
      {
        "name": "sway-ok",
        "min_cli": "1.4",
        "summary": "Runs on Hyprland and Sway",
        "compositors": ["hyprland", "sway"],
        "renderer": "CPU",
        "needs": "Test Nerd Font",
        "rss_mib": 28.5
      },
      {
        "name": "hypr-only",
        "min_cli": "1.4",
        "summary": "Targets Hyprland only",
        "compositors": ["hyprland"],
        "renderer": "CPU",
        "needs": "Fonts bundled",
        "rss_mib": null
      },
      {
        "name": "future-cli",
        "min_cli": "99.0",
        "summary": "Needs a future CLI",
        "compositors": ["hyprland", "sway"],
        "renderer": "CPU",
        "needs": ""
      }
    ]
  });
  std::fs::write(
    work.join("desktops/presets.json"),
    serde_json::to_string_pretty(&catalog).expect("json"),
  )
  .expect("write catalog");

  run_git(&work, &["add", "."]);
  run_git(&work, &["commit", "-m", "Add test presets"]);

  std::fs::create_dir_all(&bare).expect("bare repo");
  run_git(&bare, &["init", "--bare", "-b", "main"]);
  run_git(&bare, &["config", "uploadpack.allowFilter", "true"]);
  run_git(&work, &["push", bare.to_str().expect("UTF-8"), "main"]);
  format!("file://{}", bare.display())
}

/// Fake root with PAM files (`crabshell`, `login` or neither).
fn make_pam_root(home: &Home, files: &[&str]) -> PathBuf {
  let root = home.0.join("pam-root");
  let pam_dir = root.join("etc/pam.d");
  std::fs::create_dir_all(&pam_dir).expect("pam dir");
  for file in files {
    std::fs::write(pam_dir.join(file), "auth include login\n").expect("pam file");
  }
  root
}

fn run_install(
  home: &Home,
  args: &[&str],
  repo: &str,
  pam_root: &Path,
  compositor: Option<(&str, &str)>,
  stdin_data: Option<&str>,
) -> Output {
  let config_home = home.0.join("config");
  let mut cmd = home.command(args, config_home.to_str().expect("UTF-8"));
  cmd
    .env("CRABSHELL_INSTALL_REPO", repo)
    .env("CRABSHELL_INSTALL_ROOT", pam_root)
    .env_remove("HYPRLAND_INSTANCE_SIGNATURE")
    .env_remove("NIRI_SOCKET")
    .env_remove("SWAYSOCK")
    .stdout(Stdio::piped())
    .stderr(Stdio::piped());
  if let Some((key, val)) = compositor {
    cmd.env(key, val);
  }
  if stdin_data.is_some() {
    cmd.stdin(Stdio::piped());
  } else {
    cmd.stdin(Stdio::null());
  }
  let mut child = cmd.spawn().expect("crabshell install starts");
  if let Some(input) = stdin_data {
    child
      .stdin
      .take()
      .expect("stdin pipe")
      .write_all(input.as_bytes())
      .expect("write stdin");
  }
  child.wait_with_output().expect("wait")
}

#[test]
fn install_lists_presets_from_catalog() {
  let home = Home::new("install-list");
  let repo = make_preset_repo(&home.0);
  let pam = make_pam_root(&home, &["crabshell"]);
  let done = run_install(&home, &["install"], &repo, &pam, None, None);
  assert!(done.status.success(), "{}", text(&done.stderr));
  let out = text(&done.stdout);
  assert!(out.contains("sway-ok"), "{out}");
  assert!(out.contains("28.5 MiB"), "{out}");
  assert!(out.contains("hypr-only"), "{out}");
  assert!(out.contains("crabshell install NAME"), "{out}");
}

#[test]
fn install_refuses_unknown_preset_without_touching_config() {
  let home = Home::new("install-unknown");
  let repo = make_preset_repo(&home.0);
  let pam = make_pam_root(&home, &["crabshell"]);
  fake_source(&home.config(), "fn main() { /* mine */ }");

  let done = run_install(
    &home,
    &["install", "does-not-exist"],
    &repo,
    &pam,
    None,
    Some("y\n"),
  );
  assert_eq!(done.status.code(), Some(1));
  let err = text(&done.stderr);
  assert!(err.contains("unknown preset `does-not-exist`"), "{err}");
  assert!(err.contains("sway-ok"), "{err}");
  assert_eq!(
    read(home.config().join("src/main.rs")),
    "fn main() { /* mine */ }"
  );
  assert!(home.backups().is_empty());
}

#[test]
fn install_refuses_preset_requiring_newer_cli() {
  let home = Home::new("install-min-cli");
  let repo = make_preset_repo(&home.0);
  let pam = make_pam_root(&home, &["crabshell"]);
  fake_source(&home.config(), "fn main() { /* mine */ }");

  let done = run_install(
    &home,
    &["install", "future-cli"],
    &repo,
    &pam,
    None,
    Some("y\n"),
  );
  assert_eq!(done.status.code(), Some(1));
  let err = text(&done.stderr);
  assert!(err.contains("requires crabshell 99.0 or newer"), "{err}");
  assert_eq!(
    read(home.config().join("src/main.rs")),
    "fn main() { /* mine */ }"
  );
}

#[test]
fn install_refuses_incompatible_compositor_and_suggests_to_flag() {
  let home = Home::new("install-wrong-comp");
  let repo = make_preset_repo(&home.0);
  let pam = make_pam_root(&home, &["crabshell"]);
  fake_source(&home.config(), "fn main() { /* mine */ }");

  let done = run_install(
    &home,
    &["install", "hypr-only"],
    &repo,
    &pam,
    Some(("SWAYSOCK", "/tmp/fake-sway.sock")),
    Some("y\n"),
  );
  assert_eq!(done.status.code(), Some(1));
  let err = text(&done.stderr);
  assert!(err.contains("not sway"), "{err}");
  assert!(
    err.contains("crabshell install hypr-only --to DIR"),
    "{err}"
  );
  assert_eq!(
    read(home.config().join("src/main.rs")),
    "fn main() { /* mine */ }"
  );
  assert!(home.backups().is_empty());
}

#[test]
fn install_refuses_when_pam_files_are_missing() {
  let home = Home::new("install-no-pam");
  let repo = make_preset_repo(&home.0);
  let pam = make_pam_root(&home, &[]);
  fake_source(&home.config(), "fn main() { /* mine */ }");

  let done = run_install(
    &home,
    &["install", "sway-ok"],
    &repo,
    &pam,
    Some(("SWAYSOCK", "/tmp/fake-sway.sock")),
    Some("y\n"),
  );
  assert_eq!(done.status.code(), Some(1));
  let err = text(&done.stderr);
  assert!(
    err.contains("neither /etc/pam.d/crabshell nor /etc/pam.d/login"),
    "{err}"
  );
  assert_eq!(
    read(home.config().join("src/main.rs")),
    "fn main() { /* mine */ }"
  );
  assert!(home.backups().is_empty());
}

#[test]
fn install_cancels_unless_confirmed_with_y_or_yes() {
  let home = Home::new("install-cancel");
  let repo = make_preset_repo(&home.0);
  let pam = make_pam_root(&home, &["crabshell"]);
  fake_source(&home.config(), "fn main() { /* original */ }");

  for answer in [None, Some(""), Some("\n"), Some("n\n"), Some("nope\n")] {
    let done = run_install(
      &home,
      &["install", "sway-ok"],
      &repo,
      &pam,
      Some(("SWAYSOCK", "/tmp/fake-sway.sock")),
      answer,
    );
    assert_eq!(done.status.code(), Some(1), "answer={answer:?}");
    let out = text(&done.stdout);
    let err = text(&done.stderr);
    assert!(out.contains("Switch "), "prompt missing: {out}");
    assert!(out.contains("[y/N]"), "prompt missing: {out}");
    assert!(err.contains("canceled; nothing was switched"), "{err}");
    assert_eq!(
      read(home.config().join("src/main.rs")),
      "fn main() { /* original */ }",
      "config changed on {answer:?}"
    );
    assert!(home.backups().is_empty(), "backup created on {answer:?}");
  }
}

#[test]
fn install_confirms_backs_up_and_switches_active_config() {
  let home = Home::new("install-confirm");
  let repo = make_preset_repo(&home.0);
  // Only `login` exists: should proceed and print a `setup lock` reminder.
  let pam = make_pam_root(&home, &["login"]);
  fake_source(&home.config(), "fn main() { /* original */ }");

  let done = run_install(
    &home,
    &["install", "sway-ok"],
    &repo,
    &pam,
    Some(("SWAYSOCK", "/tmp/fake-sway.sock")),
    Some("y\n"),
  );
  assert!(done.status.success(), "{}", text(&done.stderr));
  let out = text(&done.stdout);
  assert!(out.contains("sudo crabshell setup lock"), "{out}");
  assert!(out.contains("installed sway-ok"), "{out}");
  assert!(out.contains("Test Nerd Font"), "{out}");
  assert!(out.contains("crabshell use --restore"), "{out}");
  assert_eq!(
    read(home.config().join("src/main.rs")),
    "fn main() { /* sway-ok */ }"
  );
  assert_eq!(home.backups().len(), 1);
  assert_eq!(
    read(home.backups()[0].join("src/main.rs")),
    "fn main() { /* original */ }"
  );
  // Staging folder must be cleaned up.
  let cache = home.0.join("cache/crabshell");
  let leftover: Vec<_> = std::fs::read_dir(&cache)
    .into_iter()
    .flatten()
    .flatten()
    .filter(|e| e.file_name().to_string_lossy().starts_with("install-"))
    .collect();
  assert!(leftover.is_empty(), "leftover staging: {leftover:?}");
}

#[test]
fn install_to_downloads_without_confirm_and_refuses_existing_dir() {
  let home = Home::new("install-to");
  let repo = make_preset_repo(&home.0);
  // Neither compositor nor PAM matches, yet `--to` must succeed without prompting.
  let pam = make_pam_root(&home, &[]);
  let dest = home.0.join("downloaded/hypr-only");

  let done = run_install(
    &home,
    &[
      "install",
      "hypr-only",
      "--to",
      dest.to_str().expect("UTF-8"),
    ],
    &repo,
    &pam,
    Some(("SWAYSOCK", "/tmp/fake-sway.sock")),
    None,
  );
  assert!(done.status.success(), "{}", text(&done.stderr));
  let out = text(&done.stdout);
  assert!(out.contains("downloaded hypr-only"), "{out}");
  assert!(out.contains("crabshell preview"), "{out}");
  assert_eq!(
    read(dest.join("src/main.rs")),
    "fn main() { /* hypr-only */ }"
  );
  assert!(!home.config().exists(), "active config stayed untouched");

  // Running again into the existing directory refuses before touching it.
  std::fs::write(dest.join("src/main.rs"), "// edited").expect("edited");
  let again = run_install(
    &home,
    &[
      "install",
      "hypr-only",
      "--to",
      dest.to_str().expect("UTF-8"),
    ],
    &repo,
    &pam,
    None,
    None,
  );
  assert_eq!(again.status.code(), Some(1));
  assert!(text(&again.stderr).contains("already exists"));
  assert_eq!(read(dest.join("src/main.rs")), "// edited");
}

#[test]
fn install_handles_failed_clone_without_touching_config() {
  let home = Home::new("install-bad-repo");
  let pam = make_pam_root(&home, &["crabshell"]);
  fake_source(&home.config(), "fn main() { /* keep */ }");

  let done = run_install(
    &home,
    &["install", "sway-ok"],
    "file:///nonexistent/crabshell-repo.git",
    &pam,
    None,
    Some("y\n"),
  );
  assert_eq!(done.status.code(), Some(1));
  assert!(text(&done.stderr).contains("git failed"));
  assert_eq!(
    read(home.config().join("src/main.rs")),
    "fn main() { /* keep */ }"
  );
}

/// Runs `git` inside `dir` with deterministic author info and returns stdout.
fn git_ok(dir: &Path, args: &[&str]) -> String {
  let output = Command::new("git")
    .current_dir(dir)
    .args(args)
    .env("GIT_AUTHOR_NAME", "test")
    .env("GIT_AUTHOR_EMAIL", "test@example.com")
    .env("GIT_COMMITTER_NAME", "test")
    .env("GIT_COMMITTER_EMAIL", "test@example.com")
    .stdout(Stdio::piped())
    .stderr(Stdio::piped())
    .output()
    .expect("git runs");
  assert!(
    output.status.success(),
    "git {args:?} failed: {}",
    text(&output.stderr)
  );
  text(&output.stdout).trim().to_owned()
}

/// Creates a bare external community repo with two commits (returning `(url, first_commit_sha)`),
/// so tests prove `install` checks out the pinned older commit rather than `HEAD`.
fn make_community_repo(root: &Path, name: &str, subdir: Option<&str>) -> (String, String) {
  let work = root.join(format!("{name}-work"));
  let bare = root.join(format!("{name}.git"));
  std::fs::create_dir_all(&work).expect("community work dir");
  git_ok(&work, &["init", "-b", "main"]);

  let pkg_dir = match subdir {
    Some(sub) => work.join(sub),
    None => work.clone(),
  };
  fake_source(&pkg_dir, "fn main() { /* pinned-v1 */ }");
  let _ = std::fs::remove_dir_all(pkg_dir.join("target"));
  std::fs::write(work.join("UNRELATED.txt"), "not part of subdir\n").expect("unrelated");
  git_ok(&work, &["add", "."]);
  git_ok(&work, &["commit", "-m", "v1"]);
  let pinned = git_ok(&work, &["rev-parse", "HEAD"]);

  // Push a second commit on main that must NOT be installed when `pinned` is specified.
  std::fs::write(
    pkg_dir.join("src/main.rs"),
    "fn main() { /* unreviewed-v2 */ }",
  )
  .expect("v2");
  git_ok(&work, &["add", "."]);
  git_ok(&work, &["commit", "-m", "v2"]);

  std::fs::create_dir_all(&bare).expect("community bare dir");
  git_ok(&bare, &["init", "--bare", "-b", "main"]);
  git_ok(&bare, &["config", "uploadpack.allowFilter", "true"]);
  git_ok(&bare, &["config", "uploadpack.allowAnySHA1InWant", "true"]);
  git_ok(&work, &["push", bare.to_str().expect("UTF-8"), "main"]);
  (format!("file://{}", bare.display()), pinned)
}

/// Creates a catalog bare repo whose `desktops/presets.json` holds `presets`.
fn make_catalog_repo(root: &Path, presets: serde_json::Value) -> String {
  let work = root.join("catalog-work");
  let bare = root.join("catalog.git");
  std::fs::create_dir_all(work.join("desktops")).expect("desktops dir");
  git_ok(&work, &["init", "-b", "main"]);
  let catalog = serde_json::json!({
    "measured": {
      "crabshell": "1.4.0",
      "date": "2026-12-26",
      "on": "headless Sway test"
    },
    "presets": presets
  });
  std::fs::write(
    work.join("desktops/presets.json"),
    serde_json::to_string_pretty(&catalog).expect("json"),
  )
  .expect("write catalog");
  git_ok(&work, &["add", "."]);
  git_ok(&work, &["commit", "-m", "Add catalog"]);
  std::fs::create_dir_all(&bare).expect("bare dir");
  git_ok(&bare, &["init", "--bare", "-b", "main"]);
  git_ok(&bare, &["config", "uploadpack.allowFilter", "true"]);
  git_ok(&work, &["push", bare.to_str().expect("UTF-8"), "main"]);
  format!("file://{}", bare.display())
}

#[test]
fn install_community_preset_shows_repo_and_checks_out_pinned_commit() {
  let home = Home::new("install-community");
  let (ext_repo, pinned) = make_community_repo(&home.0, "nord", None);
  let catalog = make_catalog_repo(
    &home.0,
    serde_json::json!([{
      "name": "nord-bar",
      "min_cli": "1.4",
      "summary": "Nord community bar",
      "author": "alice",
      "repo": ext_repo,
      "commit": pinned,
      "compositors": ["hyprland", "sway"],
      "renderer": "CPU",
      "needs": "JetBrainsMono Nerd Font",
      "rss_mib": null
    }]),
  );
  let pam = make_pam_root(&home, &["crabshell"]);
  fake_source(&home.config(), "fn main() { /* original */ }");

  // Listing shows the community author.
  let list = run_install(&home, &["install"], &catalog, &pam, None, None);
  assert!(list.status.success(), "{}", text(&list.stderr));
  let list_out = text(&list.stdout);
  assert!(list_out.contains("nord-bar"), "{list_out}");
  assert!(list_out.contains("(by alice)"), "{list_out}");

  // Installing shows author, repo URL, commit and third-party warning before switching,
  // and installs the pinned commit (v1) instead of HEAD (v2).
  let done = run_install(
    &home,
    &["install", "nord-bar"],
    &catalog,
    &pam,
    Some(("SWAYSOCK", "/tmp/fake-sway.sock")),
    Some("y\n"),
  );
  assert!(done.status.success(), "{}", text(&done.stderr));
  let out = text(&done.stdout);
  assert!(out.contains("author: alice"), "{out}");
  assert!(out.contains(&format!("repo: {ext_repo}")), "{out}");
  assert!(out.contains(&format!("commit: {pinned}")), "{out}");
  assert!(out.contains("third-party repository"), "{out}");
  assert_eq!(
    read(home.config().join("src/main.rs")),
    "fn main() { /* pinned-v1 */ }"
  );
  assert_eq!(home.backups().len(), 1);
  assert_eq!(
    read(home.backups()[0].join("src/main.rs")),
    "fn main() { /* original */ }"
  );
}

#[test]
fn install_community_preset_subdir_downloads_only_subdir_at_pinned_commit() {
  let home = Home::new("install-community-sub");
  let (ext_repo, pinned) = make_community_repo(&home.0, "mono", Some("themes/ocean"));
  let catalog = make_catalog_repo(
    &home.0,
    serde_json::json!([{
      "name": "ocean-bar",
      "min_cli": "1.4",
      "summary": "Ocean bar inside a monorepo",
      "author": "bob",
      "repo": ext_repo,
      "commit": pinned,
      "subdir": "themes/ocean",
      "compositors": ["hyprland"],
      "renderer": "CPU",
      "needs": "None",
      "rss_mib": null
    }]),
  );
  let pam = make_pam_root(&home, &[]);
  let dest = home.0.join("out/ocean");

  let done = run_install(
    &home,
    &[
      "install",
      "ocean-bar",
      "--to",
      dest.to_str().expect("UTF-8"),
    ],
    &catalog,
    &pam,
    None,
    None,
  );
  assert!(done.status.success(), "{}", text(&done.stderr));
  let out = text(&done.stdout);
  assert!(out.contains("downloaded ocean-bar"), "{out}");
  assert!(out.contains(&format!("source: {ext_repo}")), "{out}");
  assert_eq!(
    read(dest.join("src/main.rs")),
    "fn main() { /* pinned-v1 */ }"
  );
  assert!(!dest.join("UNRELATED.txt").exists());
}

#[test]
fn install_refuses_community_subdir_that_escapes_checkout_via_symlink() {
  let home = Home::new("install-community-escape");
  let outside = home.0.join("secret-outside");
  fake_source(&outside, "fn main() { /* outside */ }");
  let _ = std::fs::remove_dir_all(outside.join("target"));

  let work = home.0.join("evil-work");
  let bare = home.0.join("evil.git");
  std::fs::create_dir_all(&work).expect("evil work");
  git_ok(&work, &["init", "-b", "main"]);
  std::os::unix::fs::symlink(&outside, work.join("escape")).expect("symlink");
  git_ok(&work, &["add", "."]);
  git_ok(&work, &["commit", "-m", "symlink subdir"]);
  let pinned = git_ok(&work, &["rev-parse", "HEAD"]);
  std::fs::create_dir_all(&bare).expect("evil bare");
  git_ok(&bare, &["init", "--bare", "-b", "main"]);
  git_ok(&bare, &["config", "uploadpack.allowFilter", "true"]);
  git_ok(&bare, &["config", "uploadpack.allowAnySHA1InWant", "true"]);
  git_ok(&work, &["push", bare.to_str().expect("UTF-8"), "main"]);
  let ext_repo = format!("file://{}", bare.display());

  let catalog = make_catalog_repo(
    &home.0,
    serde_json::json!([{
      "name": "evil-link",
      "min_cli": "1.4",
      "summary": "Symlink escape attempt",
      "author": "mallory",
      "repo": ext_repo,
      "commit": pinned,
      "subdir": "escape",
      "compositors": ["hyprland"],
      "renderer": "CPU",
      "needs": "None",
      "rss_mib": null
    }]),
  );
  let pam = make_pam_root(&home, &["crabshell"]);
  let dest = home.0.join("out/evil");

  let done = run_install(
    &home,
    &[
      "install",
      "evil-link",
      "--to",
      dest.to_str().expect("UTF-8"),
    ],
    &catalog,
    &pam,
    None,
    None,
  );
  assert_eq!(done.status.code(), Some(1));
  assert!(
    text(&done.stderr).contains("escapes the repository checkout"),
    "{}",
    text(&done.stderr)
  );
  assert!(!dest.exists());
}
