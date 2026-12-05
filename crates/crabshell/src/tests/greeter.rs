//! `cx.share_wallpaper` and `cx.shared_wallpaper`, on a folder of the
//! tests' own in place of `/var/cache/crabshell-greeter`.

use std::os::unix::fs::{MetadataExt, PermissionsExt};
use std::panic::Location;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicUsize, Ordering};
use std::time::{Duration, Instant};

use crabshell_reactive::Runtime;
use crabshell_ui::{Cx, IntoProp};

use super::capture_logs;
use crate::greeter::{share, shared};

/// A directory of the test's own, removed when dropped, with a `home`
/// for pictures and a `cache` for the greeter's folder.
struct Dirs(PathBuf);

impl Dirs {
  fn new() -> Dirs {
    static NEXT: AtomicUsize = AtomicUsize::new(0);
    let n = NEXT.fetch_add(1, Ordering::Relaxed);
    let dir = std::env::temp_dir().join(format!("crabshell-greeter-{}-{n}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    for sub in ["home", "cache"] {
      std::fs::create_dir_all(dir.join(sub)).expect("a directory");
    }
    Dirs(dir)
  }

  fn picture(&self, name: &str, bytes: &[u8]) -> PathBuf {
    let path = self.0.join("home").join(name);
    std::fs::write(&path, bytes).expect("a picture");
    path
  }

  fn cache(&self) -> PathBuf {
    self.0.join("cache")
  }
}

impl Drop for Dirs {
  fn drop(&mut self) {
    let _ = std::fs::remove_dir_all(&self.0);
  }
}

/// Shares `path` into `folder` from a fresh context and flushes.
fn sharing(runtime: &Runtime, folder: PathBuf, path: impl IntoProp<PathBuf>) -> Cx {
  let cx = Cx::new(runtime.new_owner());
  share(&cx, folder, path.into_prop(), Location::caller());
  runtime.flush();
  cx
}

fn until(what: &str, done: impl Fn() -> bool) {
  let deadline = Instant::now() + Duration::from_secs(10);
  while !done() {
    assert!(Instant::now() < deadline, "timed out waiting for {what}");
    std::thread::sleep(Duration::from_millis(5));
  }
}

/// The files in `folder`, sorted, without the partial ones.
fn names(folder: &Path) -> Vec<String> {
  let mut names: Vec<String> = std::fs::read_dir(folder)
    .expect("the folder")
    .flatten()
    .map(|entry| entry.file_name().into_string().expect("UTF-8"))
    .collect();
  names.sort();
  names
}

#[test]
fn a_wallpaper_is_copied_once_readable_by_the_group_and_replaced_on_change() {
  let dirs = Dirs::new();
  let runtime = Runtime::current();
  let first = dirs.picture("first.PNG", b"first picture");
  // A link without an extension, as `~/.config/hypr/wallpaper` is.
  let link = dirs.0.join("home").join("current");
  std::os::unix::fs::symlink(&first, &link).expect("a link");
  let wall = runtime.new_owner().signal(link.clone());
  let _cx = sharing(&runtime, dirs.cache(), move || wall.get());
  let copied = dirs.cache().join("wallpaper.png");
  until("the copy", || dirs.cache().join("wallpaper").exists());
  assert_eq!(std::fs::read(&copied).expect("copied"), b"first picture");
  let meta = std::fs::metadata(&copied).expect("copied");
  assert_eq!(meta.permissions().mode() & 0o777, 0o640);
  let from = std::fs::metadata(&first).expect("the picture");
  assert_eq!(meta.modified().ok(), from.modified().ok());
  assert_eq!(names(&dirs.cache()), ["wallpaper", "wallpaper.png"]);
  assert_eq!(shared(&dirs.cache()), std::fs::canonicalize(&copied).ok());

  // The same picture again, as at the next start, copies nothing.
  let inode = meta.ino();
  let _again = sharing(&runtime, dirs.cache(), link.clone());
  std::thread::sleep(Duration::from_millis(50));
  assert_eq!(std::fs::metadata(&copied).expect("kept").ino(), inode);

  let second = dirs.picture("second.jpg", b"second picture");
  wall.set(second);
  runtime.flush();
  until("the new copy", || {
    names(&dirs.cache()) == ["wallpaper", "wallpaper.jpg"]
  });
  let now = shared(&dirs.cache()).expect("shared");
  assert_eq!(std::fs::read(now).expect("copied"), b"second picture");
}

#[test]
fn a_wallpaper_is_named_by_its_first_bytes_before_its_extension() {
  let dirs = Dirs::new();
  let runtime = Runtime::current();
  let png = b"\x89PNG\r\n\x1a\n a picture";
  // No extension, as a file another program writes may have none.
  let bare = dirs.picture("wallpaper-of-the-day", png);
  let _bare = sharing(&runtime, dirs.cache(), bare);
  until("the copy", || {
    names(&dirs.cache()) == ["wallpaper", "wallpaper.png"]
  });
  // Named `.jpg` but a PNG.
  let misnamed = dirs.picture("photo.jpg", b"\x89PNG\r\n\x1a\n another");
  let _misnamed = sharing(&runtime, dirs.cache(), misnamed);
  until("the new copy", || {
    std::fs::read(dirs.cache().join("wallpaper.png")).is_ok_and(|bytes| bytes.ends_with(b"another"))
  });
  assert_eq!(names(&dirs.cache()), ["wallpaper", "wallpaper.png"]);
}

#[test]
fn a_missing_folder_is_logged_once_naming_the_setup_command() {
  let dirs = Dirs::new();
  let runtime = Runtime::current();
  let picture = dirs.picture("a.png", b"a");
  let gone = dirs.0.join("missing");
  let wall = runtime.new_owner().signal(picture.clone());
  let logs = capture_logs(|| {
    let _cx = sharing(&runtime, gone.clone(), move || wall.get());
    wall.set(dirs.picture("b.png", b"b"));
    runtime.flush();
  });
  assert_eq!(
    logs.matches("sudo crabshell setup greeter").count(),
    1,
    "{logs}"
  );
  assert!(!gone.exists());
  let logs = capture_logs(|| assert_eq!(shared(&gone), None));
  assert!(logs.contains("sudo crabshell setup greeter"), "{logs}");
}

#[test]
fn what_isnt_a_picture_within_the_cap_is_logged_and_skipped() {
  let dirs = Dirs::new();
  let runtime = Runtime::current();
  let text = dirs.picture("notes.txt", b"not a picture");
  let big = dirs.picture("big.png", b"");
  std::fs::File::options()
    .write(true)
    .open(&big)
    .and_then(|file| file.set_len((32 << 20) + 1))
    .expect("a big file");
  let logs = capture_logs(|| {
    let _text = sharing(&runtime, dirs.cache(), text.clone());
    let _big = sharing(&runtime, dirs.cache(), big.clone());
    let _folder = sharing(&runtime, dirs.cache(), dirs.0.join("home"));
    let _empty = sharing(&runtime, dirs.cache(), PathBuf::new());
  });
  assert!(logs.contains("not a PNG, JPEG"), "{logs}");
  assert!(logs.contains("over 32 MiB"), "{logs}");
  assert!(logs.contains("not a regular file"), "{logs}");
  std::thread::sleep(Duration::from_millis(50));
  assert_eq!(names(&dirs.cache()), Vec::<String>::new());
}

#[test]
fn a_shared_link_leading_out_of_the_folder_is_skipped() {
  let dirs = Dirs::new();
  let outside = dirs.picture("outside.png", b"outside");
  std::os::unix::fs::symlink(&outside, dirs.cache().join("wallpaper")).expect("a link");
  let logs = capture_logs(|| assert_eq!(shared(&dirs.cache()), None));
  assert!(logs.contains("in its folder"), "{logs}");
  std::fs::remove_file(dirs.cache().join("wallpaper")).expect("removed");
  let logs = capture_logs(|| assert_eq!(shared(&dirs.cache()), None));
  assert!(logs.contains("no wallpaper shared yet"), "{logs}");
}

#[test]
fn a_panicking_path_is_logged_with_its_call_site_and_the_shell_runs_on() {
  let dirs = Dirs::new();
  let runtime = Runtime::current();
  let logs = capture_logs(|| {
    let _cx = sharing(&runtime, dirs.cache(), || -> PathBuf {
      panic!("no wallpaper")
    });
  });
  assert!(
    logs.contains("cx.share_wallpaper (called at") && logs.contains("no wallpaper"),
    "{logs}"
  );
  // The runtime still runs other effects.
  let other = runtime.new_owner().signal(1);
  other.set(2);
  runtime.flush();
  assert_eq!(other.get_untracked(), 2);
}
