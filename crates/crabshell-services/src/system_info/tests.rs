use std::path::Path;
use std::time::{Duration, Instant};

use crabshell_reactive::Runtime;

use super::{SystemInfo, desktop, face, os_release, packages, read};
use crate::testing::{Harness, TempDir, capture_logs, offline};
use crate::{Config, ServicesExt};

fn write(root: &Path, path: &str, text: &str) {
  let path = root.join(path);
  std::fs::create_dir_all(path.parent().unwrap()).unwrap();
  std::fs::write(path, text).unwrap();
}

fn mkdir(root: &Path, path: &str) {
  std::fs::create_dir_all(root.join(path)).unwrap();
}

#[test]
fn os_release_values_are_unquoted_and_unescaped() {
  let text = "# a comment\nNAME=Gentoo\nPRETTY_NAME=\"Debian \\\"13\\\" \\$x\"\nID='a\\b'\nbad line\nVERSION_ID = 13 \n";
  let fields = os_release(text);
  let get = |key: &str| {
    fields
      .iter()
      .find(|(k, _)| k == key)
      .map(|(_, v)| v.as_str())
  };
  assert_eq!(get("NAME"), Some("Gentoo"));
  assert_eq!(get("PRETTY_NAME"), Some("Debian \"13\" $x"));
  assert_eq!(get("ID"), Some("a\\b"));
  assert_eq!(get("VERSION_ID"), Some("13"));
  assert_eq!(fields.len(), 4);
}

#[test]
fn everything_is_read_from_its_file() {
  let dir = TempDir::new();
  let root = dir.path();
  write(
    root,
    "etc/os-release",
    "NAME=\"Arch Linux\"\nPRETTY_NAME=\"Arch Linux\"\nID=arch\n",
  );
  write(
    root,
    "proc/cpuinfo",
    "processor\t: 0\nmodel name\t: AMD Ryzen 7 7840U\nprocessor\t: 1\nmodel name\t: other\n",
  );
  write(
    root,
    "proc/meminfo",
    "MemTotal:       16318060 kB\nMemFree: 1 kB\n",
  );
  write(root, "proc/stat", "cpu 1 2 3\nintr 1 2\nbtime 1764800000\n");
  let info = read(root, &root.join("proc"));
  assert_eq!(info.os_name, "Arch Linux");
  assert_eq!(info.os_id, "arch");
  assert_eq!(info.os_version_id, None);
  assert_eq!(info.cpu.as_deref(), Some("AMD Ryzen 7 7840U"));
  assert_eq!(info.memory_total, 16318060 * 1024);
  assert_eq!(info.boot_time.map(|t| t.as_second()), Some(1764800000));
  assert!(!info.kernel.is_empty());
  assert!(!info.hostname.is_empty());
  assert_eq!(info.packages, None);
}

#[test]
fn the_face_is_the_homes_then_accountsservices() {
  let dir = TempDir::new();
  let (root, home) = (dir.path(), dir.path().join("home/me"));
  mkdir(root, "home/me");
  assert_eq!(face(root, Some(&home), Some("me")), None, "none yet");
  write(root, "var/lib/AccountsService/icons/me", "png");
  let accounts = root.join("var/lib/AccountsService/icons/me");
  assert_eq!(face(root, Some(&home), Some("me")), Some(accounts.clone()));
  assert_eq!(
    face(root, Some(&home), Some("../icons/me")),
    None,
    "no path in a name"
  );
  assert_eq!(face(root, Some(&home), None), None);
  write(root, "home/me/.face.icon", "png");
  assert_eq!(
    face(root, Some(&home), Some("me")),
    Some(home.join(".face.icon"))
  );
  mkdir(root, "home/me/.face");
  assert_eq!(
    face(root, Some(&home), Some("me")),
    Some(home.join(".face.icon")),
    "a directory isn't a face"
  );
  std::fs::remove_dir(home.join(".face")).unwrap();
  write(root, "home/me/.face", "png");
  assert_eq!(
    face(root, Some(&home), Some("me")),
    Some(home.join(".face"))
  );
  assert_eq!(face(root, None, Some("me")), Some(accounts), "without HOME");
}

#[test]
fn the_desktop_is_the_current_one_else_the_sessions() {
  assert_eq!(
    desktop(Some("Hyprland".into()), Some("hyprland".into())).as_deref(),
    Some("Hyprland")
  );
  assert_eq!(
    desktop(Some("ubuntu:GNOME".into()), None).as_deref(),
    Some("ubuntu:GNOME")
  );
  assert_eq!(
    desktop(Some("".into()), Some("sway".into())).as_deref(),
    Some("sway")
  );
  assert_eq!(desktop(None, None), None);
  assert_eq!(
    desktop(Some("x".repeat(500)), None).map(|d| d.len()),
    Some(256),
    "capped"
  );
}

#[test]
fn a_missing_os_release_falls_back_then_defaults() {
  let dir = TempDir::new();
  let root = dir.path();
  let proc = root.join("proc");
  let info = read(root, &proc);
  assert_eq!(
    (
      info.os_name.as_str(),
      info.os_pretty_name.as_str(),
      info.os_id.as_str()
    ),
    ("Linux", "Linux", "linux")
  );
  assert_eq!(
    (info.cpu, info.memory_total, info.boot_time),
    (None, 0, None)
  );
  write(root, "usr/lib/os-release", "ID=fedora\nVERSION_ID=43\n");
  let info = read(root, &proc);
  assert_eq!(info.os_id, "fedora");
  assert_eq!(info.os_version_id.as_deref(), Some("43"));
}

#[test]
fn reads_are_capped() {
  let dir = TempDir::new();
  let root = dir.path();
  // A value past 64 KiB is never read, and a long one is cut to 256 bytes.
  let long = "é".repeat(200);
  let text = format!("NAME={long}\n{}\nID=late\n", "#".repeat(64 * 1024));
  write(root, "etc/os-release", &text);
  let info = read(root, &root.join("proc"));
  assert_eq!(info.os_name.len(), 256);
  assert_eq!(info.os_id, "linux");
}

#[test]
fn each_package_manager_is_counted() {
  let dir = TempDir::new();
  let root = dir.path();
  assert_eq!(packages(root), None);

  write(
    root,
    "var/db/xbps/pkgdb-0.38.plist",
    "<dict>\n\t<string>installed</string>\n\t<string>installed</string>\n\t<string>half-unpacked</string>\n",
  );
  assert_eq!(packages(root), Some(2));

  write(
    root,
    "lib/apk/db/installed",
    "C:Q1x\nP:musl\nV:1\n\nC:Q1y\nP:busybox\n",
  );
  assert_eq!(packages(root), Some(2));

  mkdir(root, "var/db/pkg/sys-apps/portage-3.0");
  mkdir(root, "var/db/pkg/sys-apps/-MERGING-sed-4.9");
  mkdir(root, "var/db/pkg/dev-lang/rust-1.91");
  mkdir(root, "var/db/pkg/dev-lang/python-3.13");
  assert_eq!(packages(root), Some(3));

  write(
    root,
    "var/lib/dpkg/status",
    "Package: a\nStatus: install ok installed\n\nPackage: b\nStatus: deinstall ok config-files\n\nPackage: c\nStatus: install ok installed",
  );
  assert_eq!(packages(root), Some(2));

  mkdir(root, "var/lib/pacman/local/linux-6.18-1");
  mkdir(root, "var/lib/pacman/local/glibc-2.43-1");
  write(root, "var/lib/pacman/local/ALPM_DB_VERSION", "9\n");
  assert_eq!(packages(root), Some(2));
}

#[test]
fn the_info_is_read_once_on_a_thread_and_shared() {
  let dir = TempDir::new();
  write(dir.path(), "etc/os-release", "ID=void\n");
  mkdir(dir.path(), "var/lib/pacman/local/a-1");
  let config = Config {
    root: dir.path().to_owned(),
    ..offline()
  };
  let mut shell = Harness::new(config);
  let info = shell.cx.system_info();
  assert_eq!(info.get_untracked(), SystemInfo::default());
  shell.retry_until(
    "system info",
    || info.get_untracked().os_id == "void",
    |_| {},
  );
  assert_eq!(info.get_untracked().packages, Some(1));

  // Shared, and the root's, so a context asking adds and keeps nothing.
  let nodes = Runtime::current().node_count();
  let child = shell.cx.child();
  assert_eq!(child.system_info(), info);
  child.owner().dispose();
  Runtime::current().flush();
  assert_eq!(Runtime::current().node_count(), nodes);
  assert_eq!(info.get_untracked().os_id, "void");
  // Nothing reads it again: the loop only wakes for its deadline.
  let deadline = Instant::now() + Duration::from_millis(300);
  assert_eq!(shell.run_until(deadline), 1);
}

#[test]
fn outside_a_shell_it_stays_empty() {
  let cx = crabshell_ui::Cx::new(Runtime::current().new_owner());
  let logs = capture_logs(|| assert_eq!(cx.system_info().get_untracked(), SystemInfo::default()));
  assert!(logs.contains("outside a shell"), "{logs}");
}
