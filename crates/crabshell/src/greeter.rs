//! The wallpaper a greeter shows: the user's shell copies it into the
//! folder `sudo crabshell setup greeter` made, which the greeter's group
//! can read, and the greeter reads it from there.

use std::cell::Cell;
use std::fs::{self, File, Permissions};
use std::io;
use std::os::unix::fs::{PermissionsExt, symlink};
use std::panic::Location;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Mutex};
use std::time::SystemTime;

use crabshell_ui::{Cx, Prop};

/// The folder `sudo crabshell setup greeter` makes.
pub(crate) const FOLDER: &str = "/var/cache/crabshell-greeter";
/// The folder shared through: [`FOLDER`], or `CRABSHELL_GREETER_FOLDER`,
/// which `crabshell preview` and `measure` point at a folder never made.
pub(crate) fn folder() -> PathBuf {
  std::env::var_os("CRABSHELL_GREETER_FOLDER").map_or_else(|| PathBuf::from(FOLDER), PathBuf::from)
}

/// The link in it naming the picture, `wallpaper.<extension>`.
const LINK: &str = "wallpaper";
/// The largest picture copied, the decoders' own cap.
const MAX_BYTES: u64 = 32 << 20;

/// `cx.share_wallpaper`, copying into `folder`.
pub(crate) fn share(cx: &Cx, folder: PathBuf, path: Prop<PathBuf>, at: &'static Location) {
  let path = path.shared();
  let missing_logged = Cell::new(false);
  let newest = Arc::new(AtomicU64::new(0));
  cx.effect(move || {
    // The config's closure, if the path is one.
    let path = path();
    if path.as_os_str().is_empty() {
      return;
    }
    if !folder.is_dir() {
      if !missing_logged.replace(true) {
        tracing::warn!(
          folder = %folder.display(),
          "the greeter's wallpaper folder is missing, so the wallpaper isn't shared; make it \
           with `sudo crabshell setup greeter`"
        );
      }
      return;
    }
    let copy = match plan(&folder, &path) {
      Ok(Some(copy)) => copy,
      // Already there, as at each start.
      Ok(None) => return,
      Err(why) => {
        return tracing::warn!(path = %path.display(), why, "the wallpaper isn't shared with the greeter");
      }
    };
    let this = newest.fetch_add(1, Ordering::Relaxed) + 1;
    let (folder, newest) = (folder.clone(), Arc::clone(&newest));
    let spawned = std::thread::Builder::new()
      .name(String::from("greeter-wallpaper"))
      .spawn(move || {
        // One copy at a time, and only the newest wallpaper's.
        static ONE: Mutex<()> = Mutex::new(());
        let _one = ONE.lock().unwrap_or_else(std::sync::PoisonError::into_inner);
        if newest.load(Ordering::Relaxed) != this {
          return;
        }
        if let Err(error) = write(&folder, &copy) {
          tracing::warn!(path = %copy.from.display(), %error, "couldn't share the wallpaper with the greeter");
        }
      });
    if let Err(error) = spawned {
      tracing::warn!(%error, "couldn't start sharing the wallpaper with the greeter");
    }
  })
  .named(format!("cx.share_wallpaper (called at {at})"));
}

/// A copy to make: the picture, its name in the folder and what it was.
struct Planned {
  from: PathBuf,
  name: String,
  len: u64,
  modified: SystemTime,
}

/// The copy `path` needs, `None` when the folder holds it already, or why
/// it can't be shared.
fn plan(folder: &Path, path: &Path) -> Result<Option<Planned>, String> {
  // A link without an extension, such as `~/.config/hypr/wallpaper`,
  // names its picture's.
  let from = fs::canonicalize(path).map_err(|error| error.to_string())?;
  let meta = fs::metadata(&from).map_err(|error| error.to_string())?;
  // Opening a FIFO would wait for a writer.
  if !meta.is_file() {
    return Err(String::from("not a regular file"));
  }
  if meta.len() > MAX_BYTES {
    return Err(String::from("over 32 MiB"));
  }
  // Its first bytes, else its extension, as an `Image` tells them.
  let extension = crabshell_render::image_extension(&from)
    .ok_or("not a PNG, JPEG, WebP, GIF or SVG file by its first bytes or extension")?;
  let modified = meta.modified().map_err(|error| error.to_string())?;
  let name = format!("wallpaper.{extension}");
  let linked = fs::read_link(folder.join(LINK)).is_ok_and(|to| to == Path::new(&name));
  let held = fs::metadata(folder.join(&name))
    .is_ok_and(|held| held.len() == meta.len() && held.modified().ok() == Some(modified));
  let copy = Planned {
    from,
    name,
    len: meta.len(),
    modified,
  };
  Ok((!(linked && held)).then_some(copy))
}

/// Copies the picture into `folder`, readable by its group, through a
/// partial file renamed into place, then points the link at it and
/// removes older pictures.
fn write(folder: &Path, copy: &Planned) -> io::Result<()> {
  let pid = std::process::id();
  let partial = folder.join(format!(".{}.{pid}", copy.name));
  let written = (|| {
    let from = File::open(&copy.from)?;
    let mut to = File::create(&partial)?;
    let copied = io::copy(&mut io::Read::take(from, MAX_BYTES + 1), &mut to)?;
    if copied != copy.len {
      return Err(io::Error::other("the picture changed while it was copied"));
    }
    // The folder is set-group-ID, so the file is the greeter group's.
    to.set_permissions(Permissions::from_mode(0o640))?;
    // So the next start sees it is there already.
    to.set_modified(copy.modified)?;
    to.sync_all()?;
    fs::rename(&partial, folder.join(&copy.name))
  })();
  if written.is_err() {
    let _ = fs::remove_file(&partial);
    return written;
  }
  let link = folder.join(format!(".{LINK}.{pid}"));
  let _ = fs::remove_file(&link);
  symlink(&copy.name, &link)?;
  fs::rename(&link, folder.join(LINK))?;
  for entry in fs::read_dir(folder)?.flatten() {
    let name = entry.file_name();
    let old = name
      .to_str()
      .is_some_and(|name| name.starts_with("wallpaper.") && name != copy.name);
    if old {
      let _ = fs::remove_file(entry.path());
    }
  }
  Ok(())
}

/// `cx.shared_wallpaper`, from `folder`.
pub(crate) fn shared(folder: &Path) -> Option<PathBuf> {
  if !folder.is_dir() {
    tracing::warn!(
      folder = %folder.display(),
      "no shared wallpaper: the folder is missing; make it with `sudo crabshell setup greeter`"
    );
    return None;
  }
  let link = folder.join(LINK);
  let path = match fs::canonicalize(&link) {
    Ok(path) => path,
    Err(error) if error.kind() == io::ErrorKind::NotFound => {
      tracing::info!(folder = %folder.display(), "no wallpaper shared yet");
      return None;
    }
    Err(error) => {
      tracing::warn!(path = %link.display(), %error, "can't read the shared wallpaper");
      return None;
    }
  };
  // Only a picture in the folder, within the decoders' cap.
  let inside = fs::canonicalize(folder).is_ok_and(|folder| path.parent() == Some(&*folder));
  let fits = fs::metadata(&path).is_ok_and(|meta| meta.is_file() && meta.len() <= MAX_BYTES);
  if !(inside && fits) {
    tracing::warn!(path = %path.display(), "the shared wallpaper isn't a picture of up to 32 MiB in its folder; it is skipped");
    return None;
  }
  Some(path)
}
