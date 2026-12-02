//! Color glyphs: vector (COLR) glyphs arrive premultiplied, bitmap emoji
//! don't. Both are checked against the glyph data, drawn over nothing.
//! They use this machine's Noto Znamenny Musical Notation, which has COLR
//! glyphs, and Noto Color Emoji, which has bitmaps.

use cosmic_text::{SwashCache, SwashContent};
use crabshell_ui::{Content, Font, Row, Style, Text};

use super::{Buffer, Scene};

/// `channel * alpha / 255`, rounded.
fn mul(channel: u8, alpha: u8) -> u8 {
  ((u16::from(channel) * u16::from(alpha) + 127) / 255) as u8
}

/// Draws `text` in `family` at 48 pixels over a transparent window, and
/// returns the buffer with the first color glyph's image and where it was
/// placed.
fn draw_color_glyph(family: &'static str, text: &str) -> (Buffer, Vec<u8>, i32, i32, u32, u32) {
  let mut scene = Scene::new();
  // Padding keeps a combining mark, which hangs left of its origin, in
  // the window.
  let panel = scene.panel().child(
    Row::new()
      .padding(20, 40)
      .child(Text::new(text).style(Style::new().font(Font::new(family, 48.0)))),
  );
  let window = scene.window(panel, 160.0, 100.0);
  let buffer = scene.full(&window, 1.0);
  let view = window.view();
  let Content::Text(text) = super::node_at(view.root(), &[0, 0]).content() else {
    panic!("a text node has text content");
  };
  let origin = text.origin();
  let mut cache = SwashCache::new();
  for run in text.runs() {
    let baseline = (origin.y + run.line_y).round();
    for glyph in run.glyphs.iter() {
      let physical = glyph.physical((origin.x, baseline), 1.0);
      let Some(image) = cache.get_image_uncached(&mut scene.text.font_system(), physical.cache_key)
      else {
        continue;
      };
      if image.content == SwashContent::Color {
        let left = physical.x + image.placement.left;
        let top = physical.y - image.placement.top;
        return (
          buffer,
          image.data,
          left,
          top,
          image.placement.width,
          image.placement.height,
        );
      }
    }
  }
  panic!("no color glyph in {family}; is the font installed?");
}

/// Checks every partly transparent pixel of a color glyph against what
/// `expected` makes of the glyph's own pixel.
fn check(family: &'static str, text: &str, expected: impl Fn([u8; 4]) -> [u8; 4]) {
  let (buffer, data, left, top, width, height) = draw_color_glyph(family, text);
  let mut checked = 0;
  for y in 0..height {
    for x in 0..width {
      let index = (y * width + x) as usize * 4;
      let mut pixel = [0; 4];
      pixel.copy_from_slice(&data[index..index + 4]);
      if pixel[3] == 0 || pixel[3] == 255 {
        continue;
      }
      let (bx, by) = (left + x as i32, top + y as i32);
      if bx < 0 || by < 0 || bx as u32 >= buffer.width || by as u32 >= buffer.height {
        continue;
      }
      let drawn = buffer.pixel(bx as u32, by as u32);
      let want = expected(pixel);
      assert!(
        drawn.iter().zip(want).all(|(a, b)| a.abs_diff(b) <= 1),
        "{family}: glyph pixel {pixel:?} drawn as {drawn:?}, expected {want:?}"
      );
      checked += 1;
    }
  }
  assert!(checked > 10, "{family}: only {checked} edge pixels checked");
}

#[test]
fn colr_glyphs_are_already_premultiplied() {
  // A Znamenny combining mark, drawn as a COLR glyph.
  check("Noto Znamenny Musical Notation", "\u{1CF01}", |pixel| pixel);
}

#[test]
fn bitmap_emoji_are_premultiplied_once() {
  check("Noto Color Emoji", "\u{1F600}", |[r, g, b, a]| {
    [mul(r, a), mul(g, a), mul(b, a), a]
  });
}

#[test]
fn the_glyph_cache_is_cleared_once_it_grows_large() {
  use crabshell_ui::Column;

  let mut scene = Scene::new();
  // About 155 characters at 13 sizes: some 2,500 glyph images, past the
  // limit of 2,048.
  let text: String = (0x21_u32..=0x7E)
    .chain(0xC0..=0x11F)
    .filter_map(char::from_u32)
    .collect();
  let column = (8..21).fold(Column::new(), |column, size| {
    column
      .child(Text::new(text.clone()).style(Style::new().font(Font::new("sans-serif", size as f32))))
  });
  let window = scene.window(scene.panel().child(column), 4000.0, 400.0);
  scene.full(&window, 1.0);
  assert!(
    scene.renderer.cached_glyphs() <= 1024,
    "{}",
    scene.renderer.cached_glyphs()
  );
  // A small window afterward fills it again only as far as it needs.
  let small = scene.window(scene.panel().child(Text::new("abc")), 60.0, 20.0);
  scene.full(&small, 1.0);
  assert!((1..=2048).contains(&scene.renderer.cached_glyphs()));
}

#[test]
fn an_ellipsis_takes_the_texts_color_not_the_first_spans() {
  use crabshell_ui::{Color, Elide, Span};
  let mut scene = Scene::new();
  // cosmic-text shapes the "…" with the first span's attributes.
  let spans = vec![
    Span::new("red")
      .color(Color::rgb(255, 0, 0))
      .underline()
      .link("https://e.org"),
    Span::new(" and a great deal more text than fits"),
  ];
  let panel = scene.panel().child(
    Row::new().padding(4, 4).child(
      Text::rich(spans)
        .elide(Elide::End)
        .style(Style::new().width(90.0).color(Color::rgb(0, 0, 255))),
    ),
  );
  let window = scene.window(panel, 120.0, 30.0);
  let buffer = scene.full(&window, 1.0);
  let view = window.view();
  let text = view
    .root()
    .children()
    .next()
    .and_then(|row| row.children().next());
  let Some(Content::Text(text)) = text.map(|node| node.content()) else {
    panic!("a text");
  };
  let run = text.runs().next().expect("one line");
  let ellipsis = run.glyphs.last().expect("the ellipsis ends the line");
  let origin = text.origin();
  let (x0, x1) = (origin.x + ellipsis.x, origin.x + ellipsis.x + ellipsis.w);
  let mut inked = 0;
  for x in x0.floor() as u32..x1.ceil() as u32 {
    for y in 0..30 {
      let [r, _, b, a] = buffer.pixel(x, y);
      assert!(r == 0, "red at {x},{y} under the ellipsis");
      inked += u32::from(a > 0 && b > 0);
    }
  }
  assert!(inked > 0, "the ellipsis was drawn");
}

/// The rows, from the baseline down, that are inked all the way across
/// each glyph of `content` underlined in `font` at 48 pixels, a pixel in
/// from each side of its advance: the underline beneath it, since no
/// glyph's own ink fills its advance.
fn underline_rows(content: &str, font: Font) -> Vec<Vec<i32>> {
  let mut scene = Scene::new();
  let style = Style::new().font(font).underline(true);
  let panel = scene.panel().child(
    Row::new()
      .padding(20, 20)
      .child(Text::new(content).style(style)),
  );
  let window = scene.window(panel, 200.0, 120.0);
  let buffer = scene.full(&window, 1.0);
  let view = window.view();
  let Content::Text(text) = super::node_at(view.root(), &[0, 0]).content() else {
    panic!("a text node has text content");
  };
  let origin = text.origin();
  let run = text.runs().next().expect("one line");
  let baseline = (origin.y + run.line_y).round() as i32;
  run
    .glyphs
    .iter()
    .map(|glyph| {
      let x0 = (origin.x + glyph.x).ceil() as u32 + 1;
      let x1 = (origin.x + glyph.x + glyph.w).floor() as u32 - 1;
      (0..120)
        .filter(|&y| (x0..x1).all(|x| buffer.pixel(x, y)[3] > 128))
        .map(|y| y as i32 - baseline)
        .collect()
    })
    .collect()
}

#[test]
fn an_underline_takes_its_place_from_each_glyphs_own_font() {
  // Noto Sans, the goldens' sans-serif, has no snowman; DejaVu Sans
  // draws it, with its own underline position and thickness.
  let sans = Font::new("sans-serif", 48.0);
  let mixed = underline_rows("a\u{2603}", sans);
  let latin = underline_rows("a", sans);
  let snowman = underline_rows("\u{2603}", Font::new("DejaVu Sans", 48.0));
  assert!(!latin[0].is_empty() && !snowman[0].is_empty());
  assert_ne!(latin[0], snowman[0], "the two fonts place it alike");
  assert_eq!(mixed, [latin[0].clone(), snowman[0].clone()]);
}

#[test]
fn normal_hinting_snaps_glyph_positions_to_whole_pixels() {
  use crabshell_ui::TextHinting;

  let mut scene = Scene::new();
  let hinted_font = Font::new("sans-serif", 13.0).hinting(TextHinting::Normal);
  let unhinted = scene.window(
    scene.panel().child(Text::new("Minimum timing 12:34")),
    200.0,
    30.0,
  );
  let hinted = scene.window(
    scene
      .panel()
      .child(Text::new("Minimum timing 12:34").style(Style::new().font(hinted_font))),
    200.0,
    30.0,
  );

  let positions = |window: &crabshell_ui::Window| -> Vec<f32> {
    let view = window.view();
    let Content::Text(text) = super::node_at(view.root(), &[0]).content() else {
      panic!("a text node");
    };
    text
      .runs()
      .flat_map(|run| run.glyphs.iter().map(|g| g.x).collect::<Vec<_>>())
      .collect()
  };

  let unhinted_xs = positions(&unhinted);
  let hinted_xs = positions(&hinted);
  assert!(
    unhinted_xs.iter().any(|x| x.fract() != 0.0),
    "default unhinted layout keeps fractional positions"
  );
  assert!(
    hinted_xs.iter().all(|x| x.fract() == 0.0),
    "normal hinting snaps every glyph x to a whole pixel: {hinted_xs:?}"
  );

  // Shell-wide TextSystem::set_hinting updates texts without a per-font override.
  scene.text.set_hinting(TextHinting::Normal);
  assert!(unhinted.needs_layout());
  unhinted.layout(&mut scene.text);
  let global_xs = positions(&unhinted);
  assert!(
    global_xs.iter().all(|x| x.fract() == 0.0),
    "TextSystem::set_hinting snapped existing text: {global_xs:?}"
  );
}

#[test]
fn subpixel_aa_uses_rgb_on_opaque_1x_and_grayscale_on_transparent_or_2x() {
  use crabshell_ui::{Color, SubpixelOrder};

  let mut scene = Scene::new();
  let white = Color::rgb(255, 255, 255);
  let opaque_panel = scene
    .panel()
    .style(Style::new().background(Color::rgb(0x1e, 0x1e, 0x2e)))
    .child(
      Row::new()
        .padding(4, 4)
        .child(Text::new("Hello World").style(Style::new().color(white))),
    );
  let opaque = scene.window(opaque_panel, 140.0, 30.0);

  let clear_panel = scene.panel().child(
    Row::new()
      .padding(4, 4)
      .child(Text::new("Hello World").style(Style::new().color(white))),
  );
  let clear = scene.window(clear_panel, 140.0, 30.0);

  // Default grayscale: white text on gray-neutral background stays neutral or matches.
  scene.renderer.set_subpixel_order(SubpixelOrder::None);
  let gray_1x = scene.full(&opaque, 1.0);
  let gray_2x = scene.full(&opaque, 2.0);

  // RGB subpixel on opaque 1x differs from grayscale and from BGR.
  scene.renderer.set_subpixel_order(SubpixelOrder::Rgb);
  let rgb_1x = scene.full(&opaque, 1.0);
  let rgb_2x = scene.full(&opaque, 2.0);
  let rgb_clear = scene.full(&clear, 1.0);

  scene.renderer.set_subpixel_order(SubpixelOrder::Bgr);
  let bgr_1x = scene.full(&opaque, 1.0);

  assert_ne!(
    rgb_1x.pixels, gray_1x.pixels,
    "RGB subpixel changes 1x opaque pixels"
  );
  assert_ne!(rgb_1x.pixels, bgr_1x.pixels, "RGB and BGR subpixel differ");
  assert_eq!(rgb_2x.pixels, gray_2x.pixels, "2x skips subpixel AA");

  // White text on transparent background never produces colored subpixel fringes.
  for chunk in rgb_clear.pixels.as_chunks::<4>().0 {
    assert!(
      chunk[0] == chunk[1] && chunk[1] == chunk[2],
      "color fringe on transparent pixel: {chunk:?}"
    );
  }
}
