//! Images and icons of bytes compiled into the config: drawn as their file
//! is, decoded on the worker, keyed by address, and refused as a file is.

use crabshell_ui::{
  Align, Content, Fit, Icon, IconSource, Image, ImageFilters, ImageStatus, ImageTransition,
  ImageView, Row, Window,
};

use super::{Scene, capture_logs, fixture};

const STRIPES_PNG: &[u8] = include_bytes!("../../tests/fixtures/stripes.png");
const STRIPES_JPG: &[u8] = include_bytes!("../../tests/fixtures/stripes.jpg");
const STRIPES_GIF: &[u8] = include_bytes!("../../tests/fixtures/stripes.gif");
const STRIPES_WEBP: &[u8] = include_bytes!("../../tests/fixtures/stripes.webp");
const SHAPES_SVG: &[u8] = include_bytes!("../../tests/fixtures/shapes.svg");
const TOO_WIDE_GIF: &[u8] = include_bytes!("../../tests/fixtures/too-wide.gif");

/// A window of one `width` by `height` image built by `image`.
fn window(scene: &mut Scene, image: Image, (width, height): (u32, u32)) -> Window {
  let image = image.width(width).height(height).fit(Fit::Fill);
  let row = Row::new().align(Align::Start).child(image);
  scene.window(scene.panel().child(row), width as f32, height as f32)
}

/// A window of one 16 pixel icon of `source`.
fn icon(scene: &mut Scene, source: IconSource) -> Window {
  let row = Row::new()
    .align(Align::Start)
    .child(Icon::new(source).size(16));
  scene.window(scene.panel().child(row), 16.0, 16.0)
}

#[test]
fn bytes_of_every_format_draw_as_their_file_does() {
  for (bytes, name) in [
    (STRIPES_PNG, "stripes.png"),
    (STRIPES_JPG, "stripes.jpg"),
    (STRIPES_GIF, "stripes.gif"),
    (STRIPES_WEBP, "stripes.webp"),
    (SHAPES_SVG, "shapes.svg"),
  ] {
    let mut scene = Scene::new();
    let status = scene.cx.signal(ImageStatus::Empty);
    let from_bytes = Image::from_source(IconSource::Bytes(bytes)).status(status);
    let from_bytes = window(&mut scene, from_bytes, (40, 20));
    let from_file = window(&mut scene, Image::new(fixture(name)), (40, 20));
    for scale in [1.0, 1.5] {
      let drawn = scene.full(&from_bytes, scale);
      assert!(drawn.pixels.iter().any(|&byte| byte != 0), "{name} draws");
      assert!(
        drawn.pixels == scene.full(&from_file, scale).pixels,
        "{name} at {scale} draws as its file"
      );
    }
    assert_eq!(status.get(), ImageStatus::Ready, "{name}");
  }
}

#[test]
fn an_icon_of_bytes_draws_as_its_file_does() {
  for (bytes, name) in [(SHAPES_SVG, "shapes.svg"), (STRIPES_PNG, "stripes.png")] {
    let mut scene = Scene::new();
    let from_bytes = icon(&mut scene, IconSource::Bytes(bytes));
    let from_file = icon(&mut scene, IconSource::File(fixture(name)));
    let drawn = scene.full(&from_bytes, 2.0);
    assert!(drawn.pixels.iter().any(|&byte| byte != 0), "{name} draws");
    assert!(drawn.pixels == scene.full(&from_file, 2.0).pixels, "{name}");
  }
}

#[test]
fn bad_or_oversized_bytes_show_nothing_and_are_logged_once() {
  // A PNG's signature, then more than an image's 32 MiB.
  let mut oversized = b"\x89PNG\r\n\x1a\n".to_vec();
  oversized.resize(32 * 1024 * 1024 + 1, 0);
  let oversized: &'static [u8] = oversized.leak();
  let cases: [(&'static [u8], &str); 4] = [
    (b"not an image", "PNG, JPEG, GIF, WebP or SVG"),
    (&STRIPES_PNG[..40], "40 bytes"),
    (TOO_WIDE_GIF, "9000"),
    (oversized, "more than 33554432"),
  ];
  for (bytes, expected) in cases {
    let mut scene = Scene::new();
    let status = scene.cx.signal(ImageStatus::Empty);
    let image = Image::from_source(IconSource::Bytes(bytes)).status(status);
    let window = window(&mut scene, image, (40, 20));
    let logs = capture_logs(|| {
      for _ in 0..3 {
        let drawn = scene.full(&window, 1.0);
        assert!(drawn.pixels.iter().all(|&byte| byte == 0), "{expected}");
      }
    });
    assert_eq!(status.get(), ImageStatus::Failed, "{expected}");
    assert_eq!(
      logs.matches("couldn't draw").count(),
      1,
      "{expected}: {logs}"
    );
    assert!(logs.contains(expected), "{expected}: {logs}");
    assert!(logs.contains(&format!("{} bytes", bytes.len())), "{logs}");
  }
  // An icon keeps an icon's formats.
  let mut scene = Scene::new();
  let window = icon(&mut scene, IconSource::Bytes(STRIPES_JPG));
  let logs = capture_logs(|| {
    scene.full(&window, 1.0);
    scene.full(&window, 1.0);
  });
  assert_eq!(logs.matches("couldn't draw").count(), 1, "{logs}");
  assert!(logs.contains("only .svg and .png"), "{logs}");
}

#[test]
fn a_large_picture_of_bytes_comes_in_from_the_worker() {
  let mut scene = Scene::new();
  scene.renderer.decode_off_thread();
  // 300 by 300 is past what is decoded at once.
  let image = Image::from_source(IconSource::Bytes(STRIPES_PNG));
  let window = window(&mut scene, image, (300, 300));
  let mut history = crate::DamageHistory::new();
  let mut buffer = super::Buffer::new(&window, 1.0);
  scene.draw(&window, &mut history, &mut buffer);
  assert!(scene.renderer.decoding(), "sent to the worker");
  let (sender, woken) = std::sync::mpsc::channel();
  scene.renderer.wake_when_decoded(move || {
    let _ = sender.send(());
  });
  woken
    .recv_timeout(std::time::Duration::from_secs(20))
    .expect("the worker wakes the loop");
  let id = match super::node_at(window.view().root(), &[0, 0]).content() {
    Content::Image(image) => image.id,
    _ => panic!("no image"),
  };
  assert_eq!(scene.renderer.take_decoded(), [id]);
  assert!(window.repaint_image(id));
  scene.draw(&window, &mut history, &mut buffer);
  assert!(buffer.pixels == Scene::new().full(&window, 1.0).pixels);
}

#[test]
fn bytes_are_cached_by_their_address() {
  let mut icons = crate::icons::Icons::with_themes(crate::theme::Themes::new(Vec::new()));
  let copy: &'static [u8] = STRIPES_PNG.to_vec().leak();
  for (n, bytes) in [STRIPES_PNG, STRIPES_PNG, copy].into_iter().enumerate() {
    let source = IconSource::Bytes(bytes);
    let view = ImageView {
      id: n as u64,
      source: &source,
      rect: crabshell_ui::Rect::new(0.0, 0.0, 1.0, 1.0),
      fit: Fit::Fill,
      filters: ImageFilters::default(),
      playing: true,
      transition: ImageTransition::None,
      leaving: None,
      preload: false,
    };
    assert!(icons.picture(&view, (40, 20), 1.0).is_some());
  }
  // The same bytes share a picture; a copy elsewhere is another source.
  assert_eq!(icons.cached(), 2);
}

#[test]
fn bytes_extension_sniffs_every_format_and_refuses_others() {
  assert_eq!(crate::image_bytes_extension(STRIPES_PNG), Some("png"));
  assert_eq!(crate::image_bytes_extension(STRIPES_JPG), Some("jpg"));
  assert_eq!(crate::image_bytes_extension(STRIPES_GIF), Some("gif"));
  assert_eq!(crate::image_bytes_extension(STRIPES_WEBP), Some("webp"));
  assert_eq!(crate::image_bytes_extension(SHAPES_SVG), Some("svg"));
  assert_eq!(
    crate::image_bytes_extension(b"\xEF\xBB\xBF  <svg/>"),
    Some("svg")
  );
  assert_eq!(crate::image_bytes_extension(b"not a picture"), None);
  assert_eq!(crate::image_bytes_extension(b""), None);
}
