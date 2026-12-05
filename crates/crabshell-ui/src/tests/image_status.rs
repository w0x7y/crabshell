//! `Image::status`: Empty and Loading from the source, Ready and Failed
//! from the renderer's reports, written only on a change and repainting
//! nothing.

use std::path::{Path, PathBuf};

use super::{Counter, Harness};
use crate::image::watched_images;
use crate::{
  Content, IconSource, Image, ImageStatus, Row, Window, image_preloads, image_sources_changed,
  image_status, image_status_changed,
};

fn file(name: &str) -> IconSource {
  IconSource::File(Path::new(name).to_owned())
}

fn id(window: &Window, index: usize) -> u64 {
  match super::node_at(window.view().root(), &[0, index]).content() {
    Content::Image(image) => image.id,
    _ => panic!("no image at {index}"),
  }
}

#[test]
fn the_source_says_empty_or_loading_and_the_renderer_ready_or_failed() {
  let mut h = Harness::new();
  let source = h.cx.signal("a.png");
  let (status, empty) = (
    h.cx.signal(ImageStatus::Ready),
    h.cx.signal(ImageStatus::Ready),
  );
  let writes = Counter::default();
  let w = writes.clone();
  h.cx.effect(move || {
    status.get();
    w.hit();
  });
  let row = Row::new()
    .child(Image::new(move || PathBuf::from(source.get())).status(status))
    .child(Image::new("").status(empty));
  let window = h.window(h.panel().child(row), 200.0, 64.0);
  assert_eq!(status.get(), ImageStatus::Loading);
  assert_eq!(empty.get(), ImageStatus::Empty);
  let image = id(&window, 0);

  image_status(image, &file("a.png"), ImageStatus::Ready);
  assert!(image_status_changed());
  assert!(!image_status_changed(), "taken");
  h.frame(&window);
  assert_eq!(status.get(), ImageStatus::Ready);
  assert_eq!(writes.get(), 3, "the first run, Loading and Ready");
  // The same report again, every draw, writes nothing.
  image_status(image, &file("a.png"), ImageStatus::Ready);
  assert!(!image_status_changed());
  // An empty source keeps Empty whatever is drawn.
  image_status(id(&window, 1), &file(""), ImageStatus::Failed);
  assert_eq!(empty.get(), ImageStatus::Empty);

  // A new source goes back to Loading, and a late report about the old
  // one is dropped.
  source.set("b.png");
  h.frame(&window);
  assert_eq!(status.get(), ImageStatus::Loading);
  image_status(image, &file("a.png"), ImageStatus::Ready);
  assert_eq!(status.get(), ImageStatus::Loading);
  image_status(image, &file("b.png"), ImageStatus::Failed);
  h.frame(&window);
  assert_eq!(status.get(), ImageStatus::Failed);
  source.set("");
  h.frame(&window);
  assert_eq!(status.get(), ImageStatus::Empty);
  let _ = image_status_changed();
}

#[test]
fn a_status_change_repaints_nothing_by_itself() {
  let mut h = Harness::new();
  let status = h.cx.signal(ImageStatus::Empty);
  let window = h.window(
    h.panel()
      .child(Row::new().child(Image::new("a.png").status(status))),
    100.0,
    64.0,
  );
  window.take_damage();
  image_status(id(&window, 0), &file("a.png"), ImageStatus::Ready);
  h.frame(&window);
  assert_eq!(status.get(), ImageStatus::Ready);
  assert!(!window.has_damage());
  assert!(!window.needs_layout());
  let _ = image_status_changed();
}

#[test]
fn an_image_that_goes_is_no_longer_watched() {
  let mut h = Harness::new();
  let before = watched_images();
  let status = h.cx.signal(ImageStatus::Empty);
  let shown = h.cx.signal(true);
  let row = Row::new().children_keyed(
    move || if shown.get() { vec![()] } else { Vec::new() },
    |_| (),
    move |_, _| Image::new("a.png").status(status),
  );
  let window = h.window(h.panel().child(row), 100.0, 64.0);
  let image = id(&window, 0);
  assert_eq!(watched_images(), before + 1);
  shown.set(false);
  h.frame(&window);
  assert_eq!(watched_images(), before);
  image_status(image, &file("a.png"), ImageStatus::Ready);
  assert_eq!(status.get(), ImageStatus::Loading, "the last it was told");
  assert!(!image_status_changed());
}

#[test]
fn a_new_source_asks_the_platform_to_load_it() {
  let mut h = Harness::new();
  let source = h.cx.signal("a.png");
  let status = h.cx.signal(ImageStatus::Empty);
  let plain = h.cx.signal("c.png");
  let row = Row::new()
    .child(Image::new(move || PathBuf::from(source.get())).status(status))
    .child(Image::new(move || PathBuf::from(plain.get())));
  let window = h.window(h.panel().child(row), 200.0, 64.0);
  assert!(image_sources_changed());
  assert!(!image_sources_changed(), "taken");
  plain.set("d.png");
  h.frame(&window);
  assert!(!image_sources_changed(), "no status waits on it");
  source.set("");
  h.frame(&window);
  assert!(!image_sources_changed(), "an empty source loads nothing");
  source.set("b.png");
  h.frame(&window);
  assert!(image_sources_changed());
}

#[test]
fn a_preload_image_takes_no_room_draws_nothing_and_asks_to_be_loaded() {
  let mut h = Harness::new();
  let source = h.cx.signal("a.png");
  let preload = h.cx.signal(true);
  let (width, height) = (h.cx.signal(40), h.cx.signal(20));
  let fail = h.cx.signal(false);
  let row = Row::new()
    .child(
      Image::new(move || PathBuf::from(source.get()))
        .width(move || width.get())
        .height(move || height.get())
        .preload(move || preload.get()),
    )
    .child(Image::new("b.png").width(10).height(10))
    .child(Image::new("c.png").preload(move || {
      assert!(!fail.get(), "preload failure");
      false
    }));
  let window = h.window(h.panel().child(row), 200.0, 64.0);
  let first = super::rect_at(&window, &[0, 0]);
  assert_eq!(first.width, 0.0, "no room");
  assert_eq!(super::rect_at(&window, &[0, 1]).x, first.x);
  let view = window.view();
  assert!(matches!(
    super::node_at(view.root(), &[0, 0]).content(),
    Content::None
  ));
  // It loads at its own size, as no status waits on the others.
  let loading = view.loading_images();
  let [image] = &loading[..] else {
    panic!("one image waits to load");
  };
  assert!(image.preload);
  assert_eq!((image.rect.width, image.rect.height), (40.0, 20.0));
  let id = image.id;
  drop(loading);
  drop(view);
  assert!(image_preloads(id));
  assert!(image_sources_changed());

  // A new source is loaded with no repaint.
  window.take_damage();
  source.set("b.png");
  h.runtime.flush();
  assert!(image_sources_changed());
  assert!(!window.has_damage());
  // A new size is a new picture to load.
  width.set(41);
  h.frame(&window);
  assert!(image_sources_changed());
  height.set(21);
  h.frame(&window);
  assert!(image_sources_changed());
  width.set(40);
  height.set(20);
  h.frame(&window);
  assert!(image_sources_changed());

  // Turned off, it is an image again, drawn at its size.
  preload.set(false);
  h.frame(&window);
  assert!(!image_preloads(id));
  assert_eq!(super::rect_at(&window, &[0, 0]).width, 40.0);
  assert!(window.view().loading_images().is_empty());
  preload.set(true);
  h.frame(&window);
  assert!(image_preloads(id));
  assert!(image_sources_changed(), "turned on, it asks again");

  let logs = super::capture_logs(|| {
    fail.set(true);
    h.frame(&window);
  });
  assert!(
    logs.contains("effect PanelWindow[DP-1]/Row/Image[2].preload panicked and is disabled"),
    "{logs}"
  );
  drop(window);
  assert!(!image_preloads(id), "gone with its window");
}
