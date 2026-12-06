//! The wallpapers, read from `src/assets/`, which `crabshell use` carries.

use std::path::PathBuf;

/// Pixel-art scenes at 1920 x 1080, so a 1080p output shows them pixel for pixel. The
/// first is the default. The choice is saved as the file name.
pub const WALLS: [&str; 6] = [
  "castle-path-wallhaven-96dxw8.png",
  "temple-wallhaven-w537mr.png",
  "winter-wallhaven-vp265l.png",
  "night-lake-wallhaven-jeeq3q.png",
  "cliff-town-wallhaven-9o2w9k.png",
  "coast-tower-wallhaven-k81gld.png",
];

/// The wallpaper a saved file name picks. A name that is no longer there
/// picks the first.
pub fn find(name: &str) -> usize {
  WALLS.iter().position(|file| *file == name).unwrap_or(0)
}

pub fn path(at: usize) -> PathBuf {
  [env!("CARGO_MANIFEST_DIR"), "src/assets", WALLS[at]]
    .iter()
    .collect()
}

#[cfg(test)]
mod tests {
  use super::*;

  #[test]
  fn a_saved_name_picks_its_wallpaper_and_unknown_names_the_first() {
    assert_eq!(find("winter-wallhaven-vp265l.png"), 2);
    assert_eq!(find(WALLS[0]), 0);
    assert_eq!(find("gone.png"), 0);
    assert_eq!(find(""), 0);
  }

  #[test]
  fn every_wallpaper_is_there() {
    for at in 0..WALLS.len() {
      assert!(path(at).is_file(), "{}", path(at).display());
    }
  }
}
