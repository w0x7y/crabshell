//! The wallpapers the island can switch between.

pub struct Wallpaper {
  pub id: &'static str,
  pub title: &'static str,
  pub artist: &'static str,
  /// The file under `assets/wallpaper/`; the saved choice names it.
  pub file: &'static str,
  pub jpeg: &'static [u8],
}

macro_rules! wallpaper {
  ($id:literal, $title:literal, $artist:literal, $file:literal) => {
    Wallpaper {
      id: $id,
      title: $title,
      artist: $artist,
      file: $file,
      jpeg: include_bytes!(concat!("../../assets/wallpaper/", $file)),
    }
  };
}

pub const ALL: [Wallpaper; 5] = [
  wallpaper!(
    "field",
    "Cloud Atlas",
    "arata_scape",
    "cloud-atlas-wallhaven-gp7mq3.jpg"
  ),
  wallpaper!(
    "wind-hill",
    "Wind Hill",
    "DanGo",
    "wind-hill-wallhaven-pomr6m.jpg"
  ),
  wallpaper!(
    "sky-pavilion",
    "Sky Pavilion",
    "Asteroid",
    "sky-pavilion-wallhaven-jx2w75.jpg"
  ),
  wallpaper!(
    "reaching-light",
    "Reaching Light",
    "an unlisted artist",
    "reaching-light-wallhaven-oxkdd9.jpg"
  ),
  wallpaper!(
    "lake-house",
    "Lake House",
    "Studio Ghibli",
    "lake-house-wallhaven-x621xo.jpg"
  ),
];

/// The wallpaper saved as `file`, or the first for a name not in the list.
pub fn by_file(file: &str) -> usize {
  ALL.iter().position(|w| w.file == file).unwrap_or(0)
}

pub fn find(name: &str) -> Option<usize> {
  name
    .parse::<usize>()
    .ok()
    .filter(|i| *i < ALL.len())
    .or_else(|| ALL.iter().position(|w| w.id.eq_ignore_ascii_case(name)))
}

#[cfg(test)]
mod tests {
  use super::*;

  #[test]
  fn the_saved_file_name_picks_the_wallpaper() {
    assert_eq!(by_file("lake-house-wallhaven-x621xo.jpg"), 4);
    assert_eq!(by_file(ALL[1].file), 1);
    assert_eq!(
      by_file("gone-wallhaven-000000.jpg"),
      0,
      "unknown falls back"
    );
    assert_eq!(by_file(""), 0, "missing falls back");
  }

  #[test]
  fn finds_by_id_or_index() {
    assert_eq!(find("field"), Some(0));
    assert_eq!(find("Lake-House"), Some(4));
    assert_eq!(find("reaching-light"), Some(3));
    assert_eq!(find("2"), Some(2));
    assert_eq!(find("5"), None);
    assert_eq!(find("beach"), None);
  }
}
