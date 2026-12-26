//! `sudo crabshell setup lock` and `sudo crabshell setup greeter`: the two
//! files a shell needs root to make once. Each prints what it does before
//! it does anything, and refuses without root.

use std::fs::{self, OpenOptions, Permissions};
use std::io::Write;
use std::os::unix::fs::{OpenOptionsExt, PermissionsExt};
use std::path::{Path, PathBuf};

/// What `setup` makes.
#[derive(Debug, PartialEq)]
pub(crate) enum Setup {
  /// `/etc/pam.d/crabshell`, the lock screen's PAM service.
  Lock,
  /// `/var/cache/crabshell-greeter`, where the shell leaves its wallpaper
  /// for the greeter, readable by `group`.
  Greeter { group: String },
}

/// The greeter's group unless `--group` names another: greetd's.
pub(crate) const GREETER_GROUP: &str = "greeter";

/// The lock screen's rules. `login` is in every distribution's `pam.d`, so
/// one file works everywhere, and `include` takes only its lines of the
/// same type: the distribution's auth and account stack, faillock included.
pub(crate) const PAM_SERVICE: &str = "\
# Crabshell's lock screen, written by `sudo crabshell setup lock`.
# It checks a password as a console login does.
auth      include   login
account   include   login
";

/// Where the system is: `/`, and a directory of their own in tests.
pub(crate) struct Host<'a> {
  pub(crate) root: &'a Path,
  /// Whether this runs as root.
  pub(crate) is_root: bool,
  /// Who ran `sudo`, from `SUDO_USER`.
  pub(crate) sudo_user: Option<&'a str>,
}

pub(crate) fn run(setup: &Setup, host: &Host) -> Result<(), String> {
  match setup {
    Setup::Lock => lock(host),
    Setup::Greeter { group } => greeter(host, group),
  }
}

/// `path` under the host's root, and as it is named on the real system.
fn place(host: &Host, path: &str) -> (PathBuf, String) {
  (host.root.join(path), format!("/{path}"))
}

/// Whether `/etc/pam.d` or `/usr/lib/pam.d` under `root` holds `crabshell`
/// or `login`, matching `crabshell-services`'s PAM lookup.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum PamStatus {
  /// `crabshell` is installed.
  Ready,
  /// Only `login` is installed; `cx.pam("crabshell")` falls back to it.
  FallbackLogin,
  /// Neither is installed; a lock screen would refuse every password.
  Missing,
}

/// Whether `service` exists under `/etc/pam.d` or `/usr/lib/pam.d` in `root`.
fn has_pam_service(root: &Path, service: &str) -> bool {
  ["etc/pam.d", "usr/lib/pam.d"]
    .iter()
    .any(|dir| root.join(dir).join(service).is_file())
}

pub(crate) fn pam_status(root: &Path) -> PamStatus {
  if has_pam_service(root, "crabshell") {
    PamStatus::Ready
  } else if has_pam_service(root, "login") {
    PamStatus::FallbackLogin
  } else {
    PamStatus::Missing
  }
}

fn lock(host: &Host) -> Result<(), String> {
  let (target, shown) = place(host, "etc/pam.d/crabshell");
  println!("writing {shown}, owned by root and readable by everyone (mode 644):\n\n{PAM_SERVICE}");
  if !host.is_root {
    return Err(format!(
      "only root can write {shown}; run `sudo crabshell setup lock`"
    ));
  }
  if !has_pam_service(host.root, "login") {
    return Err(String::from(
      "there is no /etc/pam.d/login to include, so these rules would refuse every password; \
       nothing was written",
    ));
  }
  match fs::read(&target) {
    Ok(held) if held == PAM_SERVICE.as_bytes() => {
      println!("{shown} is already in place");
      return Ok(());
    }
    Ok(_) => {
      return Err(format!(
        "{shown} exists with other rules, which are kept; remove it to write these"
      ));
    }
    Err(error) if error.kind() == std::io::ErrorKind::NotFound => {}
    Err(error) => return Err(format!("can't read {shown}: {error}")),
  }
  let partial = target.with_file_name(format!(".crabshell.{}", std::process::id()));
  let written = (|| {
    let mut file = OpenOptions::new()
      .write(true)
      .create_new(true)
      .mode(0o644)
      .open(&partial)?;
    file.write_all(PAM_SERVICE.as_bytes())?;
    // The umask may have taken some of the mode away.
    file.set_permissions(Permissions::from_mode(0o644))?;
    file.sync_all()?;
    fs::rename(&partial, &target)
  })();
  if let Err(error) = written {
    let _ = fs::remove_file(&partial);
    return Err(format!("can't write {shown}: {error}"));
  }
  println!("wrote {shown}; the lock screen's cx.pam(\"crabshell\") uses it");
  Ok(())
}

fn greeter(host: &Host, group: &str) -> Result<(), String> {
  let (folder, shown) = place(host, "var/cache/crabshell-greeter");
  let Some(user) = host
    .sudo_user
    .filter(|user| !user.is_empty() && *user != "root")
  else {
    return Err(String::from(
      "the folder belongs to the user whose shell shares its wallpaper; run \
       `sudo crabshell setup greeter` from that user's account",
    ));
  };
  println!(
    "making {shown}, owned by {user} and the group {group}, which may read it (mode 2750, so the \
     files the shell copies there take the group); cx.share_wallpaper copies the wallpaper there \
     and the greeter reads it with cx.shared_wallpaper"
  );
  if !host.is_root {
    return Err(format!(
      "only root can make {shown}; run `sudo crabshell setup greeter`"
    ));
  }
  let owner = nix::unistd::User::from_name(user)
    .map_err(|error| format!("can't look up the user {user}: {error}"))?
    .ok_or_else(|| format!("there is no user {user}"))?;
  let gid = nix::unistd::Group::from_name(group)
    .map_err(|error| format!("can't look up the group {group}: {error}"))?
    .ok_or_else(|| format!("there is no group {group}; name the greeter's with --group NAME"))?
    .gid;
  match fs::symlink_metadata(&folder) {
    Ok(meta) if meta.is_dir() => println!("{shown} is there already; setting its owner and mode"),
    Ok(_) => {
      return Err(format!(
        "{shown} is there and isn't a folder; nothing was changed"
      ));
    }
    Err(error) if error.kind() == std::io::ErrorKind::NotFound => {
      fs::create_dir(&folder).map_err(|error| format!("can't make {shown}: {error}"))?;
    }
    Err(error) => return Err(format!("can't look at {shown}: {error}")),
  }
  std::os::unix::fs::lchown(&folder, Some(owner.uid.as_raw()), Some(gid.as_raw()))
    .and_then(|()| fs::set_permissions(&folder, Permissions::from_mode(0o2750)))
    .map_err(|error| format!("can't set {shown}'s owner and mode: {error}"))?;
  println!("made {shown}");
  Ok(())
}
