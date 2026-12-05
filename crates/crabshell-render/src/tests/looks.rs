//! Goldens for the 0.16 looks: hard text shadows, a halftone's least dot,
//! regions that show partly, borders with a color a side, quarter turns
//! and rounded polygons. With `--features gpu` each also checks that the
//! GPU draws what the CPU's golden shows.

use std::rc::Rc;

use crabshell_ui::{
  Align, Color, IconPixels, IconSource, Image, PanelWindow, Row, Shadow, Style, Text,
};

use super::{Scene, assert_golden};

const SCALES: [(f32, &str); 3] = [(1.0, "1x"), (1.5, "1.5x"), (2.0, "2x")];

/// Windows 95's face, highlight, shadow and darkest gray.
const FACE: Color = Color::hex("#c0c0c0");
const HILITE: Color = Color::hex("#ffffff");
const SHADOW: Color = Color::hex("#808080");
const DARK: Color = Color::hex("#000000");

/// Draws the window `build` makes at each scale and checks it against
/// `<name>@<scale>.png`, then, with the GPU, that it draws the same.
fn check(name: &str, (width, height): (f32, f32), build: impl Fn(&Scene) -> PanelWindow) {
  super::golden::check_fonts();
  for (scale, suffix) in SCALES {
    let mut scene = Scene::new();
    let window = scene.window(build(&scene), width, height);
    assert_golden(&format!("{name}@{suffix}"), &scene.full(&window, scale));
  }
  #[cfg(feature = "gpu")]
  gpu_matches(name, (width, height), &build);
}

/// The GPU's drawing of each scale against the CPU's golden: at most 1% of
/// pixels more than 48 apart in a channel, as for content shadows.
#[cfg(feature = "gpu")]
fn gpu_matches(name: &str, (width, height): (f32, f32), build: &impl Fn(&Scene) -> PanelWindow) {
  for (scale, suffix) in SCALES {
    let mut scene = Scene::new();
    assert_eq!(
      scene.renderer.set_backend(crate::RenderBackend::Gpu),
      crate::RenderBackend::Gpu
    );
    let window = scene.window(build(&scene), width, height);
    let drawn = scene.full(&window, scale);
    let path = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
      .join(format!("tests/golden/{name}@{suffix}.png"));
    let (golden, w, h) = super::read_png(&path).expect("the CPU's golden");
    assert_eq!((w, h), (drawn.width, drawn.height));
    let golden = super::premultiplied(&golden);
    let far = drawn
      .pixels
      .as_chunks::<4>()
      .0
      .iter()
      .zip(golden.as_chunks::<4>().0)
      .filter(|(a, b)| a.iter().zip(b.iter()).any(|(x, y)| x.abs_diff(*y) > 48))
      .count();
    let share = far as f64 / f64::from(w * h);
    assert!(
      share < 0.01,
      "{:.1}% of {name}@{suffix}'s pixels are far from the CPU's",
      share * 100.0
    );
  }
}

/// Embossed text as Windows 95 grays out a label, a white copy a pixel
/// down and right, and a hard black drop shadow two pixels out: both a
/// content shadow with no blur.
#[test]
fn text_shadows() {
  check("text_shadows", (200.0, 30.0), |scene| {
    scene.panel().style(Style::new().background(FACE)).child(
      Row::new()
        .padding(6, 8)
        .gap(14)
        .align(Align::Center)
        .child(
          Text::new("Shut Down").style(
            Style::new()
              .color(SHADOW)
              .shadow(Shadow::new(1.0, 1.0, 0.0, HILITE).follow_content()),
          ),
        )
        .child(
          Text::new("Retro").style(
            Style::new()
              .color(Color::hex("#ffff00"))
              .shadow(Shadow::new(2.0, 2.0, 0.0, DARK).follow_content()),
          ),
        ),
    )
  });
}

/// A dark ramp halftoned on paper: without a least dot its black end
/// drops out, with one 2 across every cell keeps a dot.
#[test]
fn halftone_least_dots() {
  let (width, height) = (60_u32, 20_u32);
  let data: Vec<u8> = (0..width * height)
    .flat_map(|index| {
      // ARGB: from black to a mid gray across.
      let gray = (index % width * 128 / width) as u8;
      [255, gray, gray, gray]
    })
    .collect();
  let ramp = IconSource::Pixels(IconPixels {
    width,
    height,
    data: Rc::from(data),
  });
  check("halftone_least_dots", (140.0, 30.0), |scene| {
    let image = || {
      Image::from_source(Some(ramp.clone()))
        .width(60)
        .height(20)
        .halftone(4.0)
    };
    scene
      .panel()
      .style(Style::new().background(Color::hex("#f0e6d2")))
      .child(
        Row::new()
          .padding(5, 5)
          .gap(10)
          .align(Align::Start)
          .child(image())
          .child(image().min_dot(2.0)),
      )
  });
}
