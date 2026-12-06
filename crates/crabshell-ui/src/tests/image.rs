//! An image's filters and playback, and an icon's tint and fallback: what the view
//! hands the renderer, what a change repaints, and the platform's repaint
//! of a GIF's next frame.

use super::{Harness, capture_logs, node_at};
use crate::{
  Color, Content, Dither, Icon, IconSource, Image, ImageFilters, Row, Stack, Style, Window,
};

/// The filters, id and playing flag of the image at `path`.
fn image_at(window: &Window, path: &[usize]) -> (ImageFilters, u64, bool) {
  let view = window.view();
  match node_at(view.root(), path).content() {
    Content::Image(image) => (image.filters, image.id, image.playing),
    _ => panic!("no image at {path:?}"),
  }
}

fn tint_at(window: &Window, path: &[usize]) -> Option<Color> {
  let view = window.view();
  match node_at(view.root(), path).content() {
    Content::Icon(icon) => icon.tint,
    _ => panic!("no icon at {path:?}"),
  }
}

#[test]
fn an_image_draws_unfiltered_and_playing_by_default() {
  let mut h = Harness::new();
  let window = h.window(h.panel().child(Image::new("a.png")), 100.0, 64.0);
  let (filters, _, playing) = image_at(&window, &[0]);
  assert_eq!(filters, ImageFilters::default());
  assert_eq!(
    (
      filters.tint,
      filters.brightness,
      filters.contrast,
      filters.saturation,
      filters.blur
    ),
    (None, 1.0, 1.0, 1.0, 0.0)
  );
  assert!(playing);
}

#[test]
fn filter_values_reach_the_view_and_ones_that_arent_numbers_count_as_unchanged() {
  let mut h = Harness::new();
  let red = Color::rgb(255, 0, 0);
  let blur = h.cx.signal(3.0_f32);
  let image = |brightness, contrast, saturation, blur| {
    Image::new("a.png")
      .tint(red)
      .brightness(brightness)
      .contrast(contrast)
      .saturation(saturation)
      .blur(blur)
      .playing(false)
  };
  let row = Row::new()
    .child(image(0.5, 2.0, 0.0, 4.0))
    .child(image(f32::NAN, f32::INFINITY, f32::NEG_INFINITY, f32::NAN))
    .child(image(-1.0, -2.0, -3.0, -4.0))
    .child(Image::new("a.png").blur(move || blur.get()));
  let window = h.window(h.panel().child(row), 400.0, 64.0);
  let (filters, _, playing) = image_at(&window, &[0, 0]);
  assert_eq!(
    filters,
    ImageFilters {
      tint: Some(red),
      brightness: 0.5,
      contrast: 2.0,
      saturation: 0.0,
      blur: 4.0,
      ..ImageFilters::default()
    }
  );
  assert!(!playing);
  let (filters, _, _) = image_at(&window, &[0, 1]);
  assert_eq!(
    filters,
    ImageFilters {
      tint: Some(red),
      ..ImageFilters::default()
    },
    "not finite counts as unchanged"
  );
  let (filters, _, _) = image_at(&window, &[0, 2]);
  assert_eq!(
    (
      filters.brightness,
      filters.contrast,
      filters.saturation,
      filters.blur
    ),
    (0.0, 0.0, 0.0, 0.0),
    "below 0 counts as 0"
  );
  // -0 equals 0, so it is only stored over another value.
  blur.set(-0.0);
  h.frame(&window);
  let (filters, _, _) = image_at(&window, &[0, 3]);
  assert!(
    filters.blur.is_sign_positive(),
    "never -0, for the cache key"
  );
}

#[test]
fn stylizing_filters_reach_the_view_and_silly_values_count_as_off() {
  let mut h = Harness::new();
  let cell = h.cx.signal(4.0_f32);
  let image = |pixelate, halftone, dither| {
    Image::new("a.png")
      .pixelate(pixelate)
      .halftone(halftone)
      .dither(dither)
  };
  let row = Row::new()
    .child(image(3.0, 2.5, 4))
    .child(image(f32::NAN, f32::INFINITY, 1))
    .child(image(-1.0, 0.0, 256))
    .child(image(f32::NEG_INFINITY, -0.0, 255))
    .child(Image::new("a.png").halftone(move || cell.get()));
  let window = h.window(h.panel().child(row), 400.0, 64.0);
  let stylized = |index| {
    let (filters, _, _) = image_at(&window, &[0, index]);
    (filters.pixelate, filters.halftone, filters.dither)
  };
  assert_eq!(stylized(0), (3.0, 2.5, 4));
  assert_eq!(stylized(1), (0.0, 0.0, 0), "not finite or one level is off");
  assert_eq!(stylized(2), (0.0, 0.0, 0), "at most 0 or 256 levels is off");
  assert_eq!(stylized(3), (0.0, 0.0, 255));
  assert!(
    stylized(3).1.is_sign_positive(),
    "never -0, for the cache key"
  );
  // A change repaints the image without a layout.
  let rect = super::rect_at(&window, &[0, 4]);
  window.take_damage();
  cell.set(6.0);
  h.runtime.flush();
  assert!(!window.needs_layout());
  assert_eq!(window.take_damage(), vec![rect]);
  assert_eq!(stylized(4).1, 6.0);
}

#[test]
fn the_dither_mode_reaches_the_view_ordered_by_default() {
  let mut h = Harness::new();
  let mode = h.cx.signal(Dither::Diffuse);
  let row = Row::new().child(Image::new("a.png").dither(2)).child(
    Image::new("a.png")
      .dither(2)
      .dither_mode(move || mode.get()),
  );
  let window = h.window(h.panel().child(row), 200.0, 64.0);
  let mode_at = |index| image_at(&window, &[0, index]).0.dither_mode;
  assert_eq!(mode_at(0), Dither::Ordered);
  assert_eq!(mode_at(1), Dither::Diffuse);
  // A change repaints the image without a layout.
  let rect = super::rect_at(&window, &[0, 1]);
  window.take_damage();
  mode.set(Dither::Ordered);
  h.runtime.flush();
  assert!(!window.needs_layout());
  assert_eq!(window.take_damage(), vec![rect]);
  assert_eq!(mode_at(1), Dither::Ordered);
}

#[test]
fn a_panicking_stylizing_filter_is_logged_with_its_path() {
  let mut h = Harness::new();
  let fail = h.cx.signal(false);
  let blocks = h.cx.signal(2.0_f32);
  let row = Row::new()
    .child(
      Image::new("a.png")
        .pixelate(move || blocks.get())
        .halftone(move || {
          assert!(!fail.get(), "halftone failure");
          3.0
        })
        .dither(move || {
          assert!(!fail.get(), "dither failure");
          2
        })
        .dither_mode(move || {
          assert!(!fail.get(), "dither_mode failure");
          Dither::Diffuse
        }),
    )
    .child(Image::new("b.png"));
  let window = h.window(h.panel().child(row), 200.0, 64.0);
  let logs = capture_logs(|| {
    fail.set(true);
    h.frame(&window);
  });
  for name in ["halftone", "dither", "dither_mode"] {
    assert!(
      logs.contains(&format!(
        "effect PanelWindow[DP-1]/Row/Image[0].{name} panicked and is disabled"
      )),
      "{logs}"
    );
  }
  // The other bindings keep working.
  blocks.set(5.0);
  h.frame(&window);
  let (filters, _, _) = image_at(&window, &[0, 0]);
  assert_eq!(
    (filters.pixelate, filters.halftone, filters.dither),
    (5.0, 3.0, 2)
  );
}

#[test]
fn each_image_has_an_id_of_its_own() {
  let mut h = Harness::new();
  let row = Row::new()
    .child(Image::new("a.png"))
    .child(Image::new("a.png"));
  let window = h.window(h.panel().child(row), 200.0, 64.0);
  assert_ne!(image_at(&window, &[0, 0]).1, image_at(&window, &[0, 1]).1);
}

#[test]
fn an_icon_takes_a_tint_and_none_by_default() {
  let mut h = Harness::new();
  let blue = Color::rgb(0, 0, 255);
  let row = Row::new()
    .child(Icon::new("a"))
    .child(Icon::new("b").tint(blue))
    .child(Icon::new("c").tint(None));
  let window = h.window(h.panel().child(row), 200.0, 30.0);
  assert_eq!(tint_at(&window, &[0, 0]), None);
  assert_eq!(tint_at(&window, &[0, 1]), Some(blue));
  assert_eq!(tint_at(&window, &[0, 2]), None);
}

#[test]
fn a_filter_or_tint_change_repaints_only_that_widget() {
  let mut h = Harness::new();
  let blur = h.cx.signal(0.0_f32);
  let tint = h.cx.signal(None::<Color>);
  let playing = h.cx.signal(true);
  let row = Row::new()
    .child(
      Image::new("a.png")
        .width(20)
        .height(20)
        .blur(move || blur.get()),
    )
    .child(
      Image::new("a.png")
        .width(20)
        .height(20)
        .playing(move || playing.get()),
    )
    .child(Icon::new("a").size(10).tint(move || tint.get()));
  let window = h.window(h.panel().child(row), 200.0, 30.0);
  let image = super::rect_at(&window, &[0, 0]);
  let paused = super::rect_at(&window, &[0, 1]);
  let icon = super::rect_at(&window, &[0, 2]);
  window.take_damage();

  blur.set(3.0);
  h.runtime.flush();
  assert!(!window.needs_layout());
  assert_eq!(window.take_damage(), vec![image]);

  playing.set(false);
  h.runtime.flush();
  assert!(!window.needs_layout());
  assert_eq!(window.take_damage(), vec![paused]);

  tint.set(Some(Color::rgb(1, 2, 3)));
  h.runtime.flush();
  assert!(!window.needs_layout());
  assert_eq!(window.take_damage(), vec![icon]);

  // The same value again changes nothing.
  blur.set(3.0);
  tint.set(Some(Color::rgb(1, 2, 3)));
  h.frame(&window);
  assert!(!window.has_damage());
}

#[test]
fn a_panicking_filter_is_logged_with_its_path_and_the_rest_keeps_working() {
  let mut h = Harness::new();
  let fail = h.cx.signal(false);
  let tint = h.cx.signal(None::<Color>);
  let row = Row::new()
    .child(Image::new("a.png").blur(move || {
      assert!(!fail.get(), "blur failure");
      1.0
    }))
    .child(Icon::new("a").tint(move || tint.get()));
  let window = h.window(h.panel().child(row), 200.0, 64.0);
  let logs = capture_logs(|| {
    fail.set(true);
    h.frame(&window);
  });
  assert!(
    logs.contains("effect PanelWindow[DP-1]/Row/Image[0].blur panicked and is disabled"),
    "{logs}"
  );
  assert_eq!(
    image_at(&window, &[0, 0]).0.blur,
    1.0,
    "keeps its last value"
  );
  tint.set(Some(Color::rgb(9, 9, 9)));
  h.frame(&window);
  assert_eq!(tint_at(&window, &[0, 1]), Some(Color::rgb(9, 9, 9)));
}

#[test]
fn a_panicking_tint_is_logged_with_its_path() {
  let mut h = Harness::new();
  let fail = h.cx.signal(false);
  let icon = Icon::new("a").tint(move || {
    assert!(!fail.get(), "tint failure");
    None
  });
  let window = h.window(h.panel().child(Row::new().child(icon)), 200.0, 30.0);
  let logs = capture_logs(|| {
    fail.set(true);
    h.frame(&window);
  });
  assert!(
    logs.contains("effect PanelWindow[DP-1]/Row/Icon[0].tint panicked and is disabled"),
    "{logs}"
  );
}

#[test]
fn the_platform_repaints_one_image_by_its_id() {
  let mut h = Harness::new();
  let shown = h.cx.signal(true);
  let row = Row::new()
    .child(Image::new("a.png").width(20).height(20))
    .child(
      Image::new("b.png")
        .width(20)
        .height(20)
        .visible(move || shown.get()),
    )
    .child(Stack::new().style(Style::new().background(Color::rgb(1, 1, 1))));
  let window = h.window(h.panel().child(row), 200.0, 30.0);
  let (_, first, _) = image_at(&window, &[0, 0]);
  let (_, second, _) = image_at(&window, &[0, 1]);
  let rect = super::rect_at(&window, &[0, 0]);
  window.take_damage();

  assert!(window.repaint_image(first));
  assert_eq!(window.take_damage(), vec![rect]);
  assert!(!window.needs_layout());

  // Another window's image, a hidden one or one removed repaints nothing.
  assert!(!window.repaint_image(u64::MAX));
  shown.set(false);
  h.frame(&window);
  window.take_damage();
  assert!(!window.repaint_image(second));
  assert!(!window.has_damage());
}

fn fallback_at(window: &Window, path: &[usize]) -> Option<IconSource> {
  let view = window.view();
  match node_at(view.root(), path).content() {
    Content::Icon(icon) => icon.fallback.cloned(),
    _ => panic!("no icon at {path:?}"),
  }
}

#[test]
fn an_icons_fallback_reaches_the_view_and_a_change_repaints_only_it() {
  let mut h = Harness::new();
  let fallback = h.cx.signal(String::from("b"));
  let row = Row::new().child(Icon::new("a")).child(
    Icon::new("a")
      .size(10)
      .fallback(move || IconSource::Name(fallback.get())),
  );
  let window = h.window(h.panel().child(row), 200.0, 30.0);
  assert_eq!(fallback_at(&window, &[0, 0]), None);
  assert_eq!(
    fallback_at(&window, &[0, 1]),
    Some(IconSource::Name("b".into()))
  );
  let icon = super::rect_at(&window, &[0, 1]);
  window.take_damage();
  fallback.set("c".into());
  h.runtime.flush();
  assert!(!window.needs_layout());
  assert_eq!(window.take_damage(), vec![icon]);
  assert_eq!(
    fallback_at(&window, &[0, 1]),
    Some(IconSource::Name("c".into()))
  );
}

#[test]
fn a_panicking_fallback_is_logged_with_its_path() {
  let mut h = Harness::new();
  let fail = h.cx.signal(false);
  let icon = Icon::new("a").fallback(move || {
    assert!(!fail.get(), "fallback failure");
    IconSource::Name("b".into())
  });
  let window = h.window(h.panel().child(Row::new().child(icon)), 200.0, 30.0);
  let logs = capture_logs(|| {
    fail.set(true);
    h.frame(&window);
  });
  assert!(
    logs.contains("effect PanelWindow[DP-1]/Row/Icon[0].fallback panicked and is disabled"),
    "{logs}"
  );
  assert_eq!(
    fallback_at(&window, &[0, 0]),
    Some(IconSource::Name("b".into()))
  );
}

#[test]
fn an_image_of_a_source_shows_it_and_a_panicking_one_is_logged_with_its_path() {
  let mut h = Harness::new();
  let fail = h.cx.signal(false);
  let pixels = IconSource::Pixels(crate::IconPixels {
    width: 1,
    height: 1,
    data: std::rc::Rc::from(&[255, 0, 0, 0][..]),
    pixel_art: false,
  });
  let shown = pixels.clone();
  let row = Row::new()
    .child(Image::from_source(move || {
      assert!(!fail.get(), "source failure");
      Some(shown.clone())
    }))
    .child(Image::from_source(None));
  let window = h.window(h.panel().child(row), 200.0, 64.0);
  let source_at = |index: usize| match node_at(window.view().root(), &[0, index]).content() {
    Content::Image(image) => image.source.clone(),
    _ => panic!("no image at {index}"),
  };
  assert_eq!(source_at(0), pixels);
  assert_eq!(source_at(1), IconSource::File("".into()), "none is empty");
  let logs = capture_logs(|| {
    fail.set(true);
    h.frame(&window);
  });
  assert!(
    logs.contains("effect PanelWindow[DP-1]/Row/Image[0].image panicked and is disabled"),
    "{logs}"
  );
  assert_eq!(source_at(0), pixels, "keeps its last source");
}

#[test]
fn a_decode_size_reaches_the_view_and_a_change_repaints_only_the_image() {
  let mut h = Harness::new();
  let size = h.cx.signal(None::<(u32, u32)>);
  let row = Row::new()
    .child(
      Image::new("a.png")
        .width(20)
        .height(20)
        .decode_size((960, 0)),
    )
    .child(
      Image::new("a.png")
        .width(20)
        .height(20)
        .decode_size(move || size.get()),
    );
  let window = h.window(h.panel().child(row), 200.0, 30.0);
  assert_eq!(image_at(&window, &[0, 0]).0.decode_size, Some((960, 0)));
  assert_eq!(image_at(&window, &[0, 1]).0.decode_size, None);
  let image = super::rect_at(&window, &[0, 1]);
  window.take_damage();

  size.set(Some((10, 10)));
  h.runtime.flush();
  assert!(!window.needs_layout());
  assert_eq!(window.take_damage(), vec![image]);
  assert_eq!(image_at(&window, &[0, 1]).0.decode_size, Some((10, 10)));

  size.set(Some((10, 10)));
  h.frame(&window);
  assert!(!window.has_damage(), "the same size again changes nothing");
}

#[test]
fn a_thumbnail_size_reaches_the_view_and_a_change_repaints_only_the_image() {
  let mut h = Harness::new();
  let size = h.cx.signal(None::<(u32, u32)>);
  let fail = h.cx.signal(false);
  let row = Row::new()
    .child(
      Image::new("a.png")
        .width(20)
        .height(20)
        .thumbnail((128, 72)),
    )
    .child(
      Image::new("a.png")
        .width(20)
        .height(20)
        .thumbnail(move || size.get()),
    )
    .child(Image::new("a.png").thumbnail(move || {
      assert!(!fail.get(), "thumbnail failure");
      None
    }));
  let window = h.window(h.panel().child(row), 200.0, 30.0);
  assert_eq!(image_at(&window, &[0, 0]).0.thumbnail, Some((128, 72)));
  assert_eq!(image_at(&window, &[0, 1]).0.thumbnail, None);
  let image = super::rect_at(&window, &[0, 1]);
  window.take_damage();

  size.set(Some((256, 256)));
  h.runtime.flush();
  assert!(!window.needs_layout());
  assert_eq!(window.take_damage(), vec![image]);
  assert_eq!(image_at(&window, &[0, 1]).0.thumbnail, Some((256, 256)));
  size.set(Some((256, 256)));
  h.frame(&window);
  assert!(!window.has_damage(), "the same size again changes nothing");

  let logs = capture_logs(|| {
    fail.set(true);
    h.frame(&window);
  });
  assert!(
    logs.contains("effect PanelWindow[DP-1]/Row/Image[2].thumbnail panicked and is disabled"),
    "{logs}"
  );
}

#[test]
fn a_wash_reaches_the_view_and_a_change_repaints_only_the_image() {
  let mut h = Harness::new();
  let wash = h.cx.signal(None::<Color>);
  let fail = h.cx.signal(false);
  let row = Row::new()
    .child(Image::new("a.png").wash(Color::rgba(255, 0, 0, 64)))
    .child(Image::new("a.png").wash(move || wash.get()))
    .child(Image::new("a.png").wash(move || {
      assert!(!fail.get(), "wash failure");
      None
    }));
  let window = h.window(h.panel().child(row), 300.0, 64.0);
  assert_eq!(
    image_at(&window, &[0, 0]).0.wash,
    Some(Color::rgba(255, 0, 0, 64))
  );
  assert_eq!(image_at(&window, &[0, 1]).0.wash, None);
  let image = super::rect_at(&window, &[0, 1]);
  window.take_damage();
  wash.set(Some(Color::rgb(0, 0, 255)));
  h.runtime.flush();
  assert!(!window.needs_layout());
  assert_eq!(window.take_damage(), vec![image]);
  assert_eq!(
    image_at(&window, &[0, 1]).0.wash,
    Some(Color::rgb(0, 0, 255))
  );
  let logs = capture_logs(|| {
    fail.set(true);
    h.frame(&window);
  });
  assert!(
    logs.contains("effect PanelWindow[DP-1]/Row/Image[2].wash panicked and is disabled"),
    "{logs}"
  );
}

#[test]
fn bytes_compare_by_address_and_print_their_length() {
  static BYTES: [u8; 3] = [1, 2, 3];
  let copy: &'static [u8] = Box::leak(Box::new([1, 2, 3]));
  assert_eq!(IconSource::Bytes(&BYTES), IconSource::Bytes(&BYTES));
  assert_ne!(IconSource::Bytes(&BYTES), IconSource::Bytes(copy));
  assert_eq!(format!("{:?}", IconSource::Bytes(&BYTES)), "Bytes(3 bytes)");
}

#[test]
fn an_icon_string_names_a_file_or_a_theme_icon() {
  assert_eq!(
    IconSource::parse("mail-unread"),
    Some(IconSource::Name("mail-unread".into()))
  );
  assert_eq!(
    IconSource::parse("/a/b.png"),
    Some(IconSource::File("/a/b.png".into()))
  );
  assert_eq!(
    IconSource::parse("file:///tmp/a%20b%C3%A9.png"),
    Some(IconSource::File(std::path::PathBuf::from("/tmp/a bé.png")))
  );
  for nothing in [
    "",
    "icons/x.png",
    "http://example.com/x.png",
    "file://host/x",
    "file:///a%2",
  ] {
    assert_eq!(IconSource::parse(nothing), None, "{nothing}");
  }
}

#[test]
fn a_least_halftone_dot_reaches_the_view_and_silly_values_count_as_none() {
  let mut h = Harness::new();
  let least = h.cx.signal(2.0_f32);
  let fail = h.cx.signal(false);
  let row = Row::new()
    .child(Image::new("a.png").halftone(3.0).min_dot(1.5))
    .child(Image::new("a.png").halftone(3.0).min_dot(f32::NAN))
    .child(Image::new("a.png").halftone(3.0).min_dot(-1.0))
    .child(Image::new("a.png").halftone(3.0).min_dot(move || {
      assert!(!fail.get(), "min_dot failure");
      least.get()
    }));
  let window = h.window(h.panel().child(row), 400.0, 64.0);
  let least_at = |index| image_at(&window, &[0, index]).0.min_dot;
  assert_eq!(least_at(0), 1.5);
  assert_eq!(least_at(1), 0.0, "not finite is none");
  assert_eq!(least_at(2), 0.0, "below 0 is none");
  // A change repaints the image without a layout.
  let rect = super::rect_at(&window, &[0, 3]);
  window.take_damage();
  least.set(3.0);
  h.runtime.flush();
  assert!(!window.needs_layout());
  assert_eq!(window.take_damage(), vec![rect]);
  assert_eq!(least_at(3), 3.0);
  let logs = capture_logs(|| {
    fail.set(true);
    h.frame(&window);
  });
  assert!(
    logs.contains("effect PanelWindow[DP-1]/Row/Image[3].min_dot panicked and is disabled"),
    "{logs}"
  );
  assert_eq!(least_at(3), 3.0, "the last value stays");
}

#[test]
fn image_filters_builds_in_const_and_sanitizes_values() {
  const BUILT: ImageFilters = ImageFilters::new()
    .tint(Color::rgb(255, 0, 0))
    .brightness(1.2)
    .contrast(1.5)
    .saturation(0.0)
    .wash(Color::rgba(0, 0, 255, 64))
    .blur(2.0)
    .pixelate(3.0)
    .halftone(2.0)
    .min_dot(0.8)
    .dither(4)
    .dither_mode(Dither::Diffuse)
    .decode_size((64, 64))
    .thumbnail((128, 128));
  assert_eq!(ImageFilters::new(), ImageFilters::default());
  assert_eq!(
    BUILT,
    ImageFilters {
      tint: Some(Color::rgb(255, 0, 0)),
      brightness: 1.2,
      contrast: 1.5,
      saturation: 0.0,
      wash: Some(Color::rgba(0, 0, 255, 64)),
      blur: 2.0,
      pixelate: 3.0,
      halftone: 2.0,
      min_dot: 0.8,
      dither: 4,
      dither_mode: Dither::Diffuse,
      decode_size: Some((64, 64)),
      thumbnail: Some((128, 128)),
    }
  );
  const SILLY: ImageFilters = ImageFilters::new()
    .brightness(f32::NAN)
    .contrast(f32::INFINITY)
    .saturation(-1.0)
    .blur(f32::NEG_INFINITY)
    .pixelate(-0.0)
    .halftone(-2.0)
    .min_dot(f32::NAN)
    .dither(1);
  assert_eq!(
    SILLY,
    ImageFilters {
      saturation: 0.0,
      ..ImageFilters::new()
    }
  );
  assert!(SILLY.pixelate.is_sign_positive());
  assert_eq!(ImageFilters::new().dither(256).dither, 0);
  assert_eq!(ImageFilters::new().dither(255).dither, 255);
}

#[test]
fn image_filters_prop_reaches_view_sanitizes_literals_and_composes_with_overrides() {
  let mut h = Harness::new();
  let preset = h.cx.signal(ImageFilters::new().pixelate(2.0));
  let accent = h.cx.signal(Some(Color::rgb(10, 20, 30)));
  let raw_literal = ImageFilters {
    brightness: f32::NAN,
    contrast: -2.0,
    pixelate: -0.0,
    dither: 300,
    halftone: 2.0,
    ..ImageFilters::default()
  };
  let row = Row::new()
    .child(
      Image::new("a.png")
        .width(20)
        .height(20)
        .filters(raw_literal),
    )
    .child(
      Image::new("a.png")
        .width(20)
        .height(20)
        .filters(move || preset.get())
        .tint(move || accent.get()),
    )
    .child(
      Image::new("a.png")
        .width(20)
        .height(20)
        .tint(Color::rgb(255, 0, 0))
        .filters(ImageFilters::new().saturation(0.0)),
    );
  let window = h.window(h.panel().child(row), 300.0, 40.0);

  let sanitized = image_at(&window, &[0, 0]).0;
  assert_eq!(
    sanitized,
    ImageFilters {
      contrast: 0.0,
      halftone: 2.0,
      ..ImageFilters::default()
    }
  );
  assert!(sanitized.pixelate.is_sign_positive());

  // `.filters(...)` followed by `.tint(...)` keeps the tint override across reactive updates.
  assert_eq!(
    image_at(&window, &[0, 1]).0,
    ImageFilters::new()
      .pixelate(2.0)
      .tint(Color::rgb(10, 20, 30))
  );
  // `.tint(...)` followed by `.filters(...)` lets the later `.filters(...)` replace it.
  assert_eq!(
    image_at(&window, &[0, 2]).0,
    ImageFilters::new().saturation(0.0)
  );

  // Updating `preset` repaints only that image without layout and preserves `.tint(...)`.
  let rect = super::rect_at(&window, &[0, 1]);
  window.take_damage();
  preset.set(ImageFilters::new().saturation(0.0).halftone(3.0));
  h.runtime.flush();
  assert!(!window.needs_layout());
  assert_eq!(window.take_damage(), vec![rect]);
  assert_eq!(
    image_at(&window, &[0, 1]).0,
    ImageFilters::new()
      .saturation(0.0)
      .halftone(3.0)
      .tint(Color::rgb(10, 20, 30))
  );

  // Updating the override repaints only that image and keeps the rest of `preset`.
  accent.set(None);
  h.runtime.flush();
  assert!(!window.needs_layout());
  assert_eq!(window.take_damage(), vec![rect]);
  assert_eq!(
    image_at(&window, &[0, 1]).0,
    ImageFilters::new().saturation(0.0).halftone(3.0)
  );

  // Returning the same filters records no damage.
  preset.set(ImageFilters::new().saturation(0.0).halftone(3.0));
  h.frame(&window);
  assert!(!window.has_damage());
}

#[test]
fn a_panicking_image_filters_closure_is_logged_with_its_path_and_keeps_running() {
  let mut h = Harness::new();
  let fail = h.cx.signal(false);
  let other = h.cx.signal(ImageFilters::new().pixelate(2.0));
  let row = Row::new()
    .child(Image::new("a.png").filters(move || {
      assert!(!fail.get(), "filters failure");
      ImageFilters::new().halftone(2.0)
    }))
    .child(Image::new("b.png").filters(move || other.get()));
  let window = h.window(h.panel().child(row), 200.0, 64.0);
  let logs = capture_logs(|| {
    fail.set(true);
    h.frame(&window);
  });
  assert!(
    logs.contains("effect PanelWindow[DP-1]/Row/Image[0].filters panicked and is disabled"),
    "{logs}"
  );
  assert_eq!(image_at(&window, &[0, 0]).0.halftone, 2.0);
  other.set(ImageFilters::new().dither(4));
  h.frame(&window);
  assert_eq!(image_at(&window, &[0, 1]).0.dither, 4);
}
