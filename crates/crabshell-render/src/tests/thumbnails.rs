//! Pictures read through the freedesktop thumbnail cache: named as file
//! managers name them, made once at the standard's sizes, read back
//! while they are as new as their file, and refused when they aren't.

use std::fs::File;
use std::io::BufWriter;
use std::os::unix::fs::PermissionsExt;
use std::path::{Path, PathBuf};
use std::time::{Duration, SystemTime};

use crabshell_ui::{Align, Dither, Fit, Image, ImageFilters, Row};
use tiny_skia::Pixmap;

use super::{Scene, fixture};
use crate::disk::kept_or_filtered;
use crate::images::Encoded;
use crate::thumbnails::{md5, path, uri};

/// An empty directory of its own for `name`.
fn scratch(name: &str) -> PathBuf {
  let dir = std::env::temp_dir().join(format!("crabshell-thumbs-{}-{name}", std::process::id()));
  let _ = std::fs::remove_dir_all(&dir);
  std::fs::create_dir_all(&dir).expect("a scratch directory");
  dir
}

/// Writes a `width` by `height` RGBA PNG of `rgba` pixels at `path`, with
/// `text` chunks.
fn png(path: &Path, (width, height): (u32, u32), rgba: [u8; 4], text: &[(&str, String)]) {
  let file = BufWriter::new(File::create(path).expect("created"));
  let mut encoder = png::Encoder::new(file, width, height);
  encoder.set_color(png::ColorType::Rgba);
  for (key, value) in text {
    encoder
      .add_text_chunk((*key).to_owned(), value.clone())
      .expect("text");
  }
  let pixels = rgba.repeat((width * height) as usize);
  let mut writer = encoder.write_header().expect("header");
  writer.write_image_data(&pixels).expect("pixels");
}

/// A 600 by 300 gray picture at `path`, past every thumbnail but the
/// largest.
fn picture(path: &Path) {
  png(path, (600, 300), [128, 128, 128, 255], &[]);
}

/// What the standard stamps a thumbnail of `file` with.
fn stamp(file: &Path) -> Vec<(&'static str, String)> {
  let metadata = std::fs::metadata(file).expect("the file");
  let modified = metadata.modified().expect("a time");
  let seconds = modified
    .duration_since(SystemTime::UNIX_EPOCH)
    .expect("after the epoch")
    .as_secs();
  vec![
    ("Thumb::URI", uri(file)),
    ("Thumb::MTime", seconds.to_string()),
  ]
}

const THUMBNAIL: ImageFilters = ImageFilters {
  tint: None,
  brightness: 1.0,
  contrast: 1.0,
  saturation: 1.0,
  blur: 0.0,
  pixelate: 0.0,
  halftone: 0.0,
  min_dot: 0.0,
  dither: 0,
  dither_mode: Dither::Ordered,
  decode_size: None,
  wash: None,
  thumbnail: Some((200, 100)),
};

/// The picture of `file` at 200 by 100 through `filters` at `scale`.
fn made(home: Option<&Path>, file: &Path, filters: &ImageFilters, scale: f32) -> Pixmap {
  let source = Encoded::File(file.to_owned());
  kept_or_filtered(home, &source, (200, 100), Fit::Cover, filters, scale).expect("made")
}

/// The thumbnail's size and its text chunks.
fn read(path: &Path) -> ((u32, u32), Vec<(String, String)>) {
  let decoder = png::Decoder::new(std::io::BufReader::new(File::open(path).expect("kept")));
  let reader = decoder.read_info().expect("a PNG");
  let info = reader.info();
  let text = info
    .uncompressed_latin1_text
    .iter()
    .map(|chunk| (chunk.keyword.clone(), chunk.text.clone()))
    .collect();
  ((info.width, info.height), text)
}

#[test]
fn md5_follows_rfc_1321_and_names_a_thumbnail_as_the_standard_does() {
  let hex =
    |data: &[u8]| -> String { md5(data).iter().map(|byte| format!("{byte:02x}")).collect() };
  assert_eq!(hex(b""), "d41d8cd98f00b204e9800998ecf8427e");
  assert_eq!(hex(b"abc"), "900150983cd24fb0d6963f7d28e17f72");
  // Past one 64-byte block.
  assert_eq!(hex(&[b'a'; 100]), "36a92cc94a9e0fa21f625f8bfb007adf");
  // The standard's own example.
  assert_eq!(
    hex(b"file:///home/jens/photos/me.png"),
    "c6ee772d9e49320e97ec29a7eb5b1697"
  );
}

#[test]
fn a_uri_is_escaped_as_glib_escapes_it() {
  // What GLib's `g_filename_to_uri` gives for the same path.
  let path = Path::new("/home/me/My Pictures/ü#1 [a]{b};?%`^|\\\"<>!$&'()*+,-.:=@_~.png");
  assert_eq!(
    uri(path),
    "file:///home/me/My%20Pictures/%C3%BC%231%20%5Ba%5D%7Bb%7D%3B%3F%25%60%5E%7C%5C%22%3C%3E!$&'()*+,-.:=@_~.png"
  );
}

#[test]
fn a_thumbnail_is_made_at_the_smallest_size_that_holds_the_box_and_kept() {
  let home = scratch("made");
  let file = home.join("wall.png");
  picture(&file);
  let shown = made(Some(&home), &file, &THUMBNAIL, 1.0);
  assert_eq!(shown.pixels()[0].red(), 128, "the picture shows");
  let large = path(&home, "large", &file);
  let (size, text) = read(&large);
  assert_eq!(size, (256, 128), "the longer side 256, the shape kept");
  let length = std::fs::metadata(&file).expect("the file").len();
  for (key, value) in stamp(&file)
    .into_iter()
    .chain([("Thumb::Size", length.to_string())])
  {
    assert!(
      text.contains(&(key.to_owned(), value.clone())),
      "{key} {value} in {text:?}"
    );
  }
  let mode = |path: &Path| std::fs::metadata(path).expect("there").permissions().mode() & 0o777;
  assert_eq!(mode(&large), 0o600);
  assert_eq!(mode(large.parent().expect("a directory")), 0o700);
  // A thumbnail alone isn't a filter the disk cache keeps a picture for.
  let source = Encoded::File(file.clone());
  kept_or_filtered(
    Some(&home),
    &source,
    (300, 300),
    Fit::Cover,
    &THUMBNAIL,
    1.0,
  )
  .expect("made");
  assert!(!home.join("crabshell").exists());

  // At scale 2 the box's 400 pixels need the 512 one.
  made(Some(&home), &file, &THUMBNAIL, 2.0);
  assert_eq!(read(&path(&home, "x-large", &file)).0, (512, 256));
  let _ = std::fs::remove_dir_all(&home);
}

#[test]
fn a_fresh_thumbnail_is_read_instead_of_the_file_and_a_stale_one_made_again() {
  let home = scratch("fresh");
  let file = home.join("wall.png");
  picture(&file);
  let large = path(&home, "large", &file);
  std::fs::create_dir_all(large.parent().expect("a directory")).expect("made");
  // Another program's thumbnail, red where the file is gray.
  png(&large, (256, 128), [255, 0, 0, 255], &stamp(&file));
  assert_eq!(
    made(Some(&home), &file, &THUMBNAIL, 1.0).pixels()[0].red(),
    255
  );

  // A wrong length, URI or time, a broken file or one too large for its
  // size is made again from the file.
  let mut other_uri = stamp(&file);
  other_uri[0].1.push('x');
  let mut other_length = stamp(&file);
  other_length.push(("Thumb::Size", String::from("1")));
  for (size, text) in [
    ((256, 128), other_uri),
    ((256, 128), other_length),
    ((512, 256), stamp(&file)),
    ((256, 128), Vec::new()),
  ] {
    png(&large, size, [255, 0, 0, 255], &text);
    assert_eq!(
      made(Some(&home), &file, &THUMBNAIL, 1.0).pixels()[0].red(),
      128
    );
    assert_eq!(read(&large).0, (256, 128), "made again");
  }
  std::fs::write(&large, b"not a png").expect("spoiled");
  assert_eq!(
    made(Some(&home), &file, &THUMBNAIL, 1.0).pixels()[0].red(),
    128
  );

  // A file changed since is newer than its thumbnail.
  png(&large, (256, 128), [255, 0, 0, 255], &stamp(&file));
  let later = SystemTime::now() + Duration::from_secs(10);
  File::options()
    .write(true)
    .open(&file)
    .and_then(|file| file.set_modified(later))
    .expect("touched");
  assert_eq!(
    made(Some(&home), &file, &THUMBNAIL, 1.0).pixels()[0].red(),
    128
  );
  let _ = std::fs::remove_dir_all(&home);
}

#[test]
fn past_the_largest_size_without_a_home_or_for_a_gif_the_file_is_read() {
  let home = scratch("none");
  let file = home.join("wall.png");
  picture(&file);
  let plain = made(None, &file, &ImageFilters::default(), 1.0);
  // 1200 pixels at scale 2 is past the 1024 ones.
  let wide = ImageFilters {
    thumbnail: Some((600, 300)),
    ..THUMBNAIL
  };
  let at_two = Encoded::File(file.clone());
  kept_or_filtered(Some(&home), &at_two, (200, 100), Fit::Cover, &wide, 2.0).expect("made");
  assert!(made(None, &file, &THUMBNAIL, 1.0).data() == plain.data());
  let gif = Encoded::File(fixture("stripes.gif"));
  kept_or_filtered(Some(&home), &gif, (200, 100), Fit::Cover, &THUMBNAIL, 1.0).expect("made");
  assert!(!home.join("thumbnails").exists());
  let _ = std::fs::remove_dir_all(&home);
}

#[test]
fn a_renderer_given_a_cache_home_draws_an_image_from_its_thumbnail() {
  let home = scratch("renderer");
  let file = home.join("wall.png");
  picture(&file);
  let large = path(&home, "large", &file);
  std::fs::create_dir_all(large.parent().expect("a directory")).expect("made");
  png(&large, (256, 128), [255, 0, 0, 255], &stamp(&file));
  let mut scene = Scene::new();
  scene.renderer.set_cache_home(Some(home.clone()));
  let size = scene.cx.signal(Some((200, 100)));
  let image = Image::new(file.clone())
    .width(200)
    .height(100)
    .thumbnail(move || size.get());
  let row = Row::new().align(Align::Start).child(image);
  let window = scene.window(scene.panel().child(row), 200.0, 100.0);
  assert_eq!(scene.full(&window, 1.0).pixel(100, 50), [255, 0, 0, 255]);
  // Without it, the same box shows the file.
  size.set(None);
  scene.runtime.flush();
  assert_eq!(
    scene.full(&window, 1.0).pixel(100, 50),
    [128, 128, 128, 255]
  );
  let _ = std::fs::remove_dir_all(&home);
}
