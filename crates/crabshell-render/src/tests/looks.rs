//! Goldens for the 0.16 looks: hard text shadows, a halftone's least dot,
//! ordered and diffused dithering of dark art, regions that show partly, borders with a color a side, quarter turns
//! and rounded polygons. With `--features gpu` each also checks that the
//! GPU draws what the CPU's golden shows.

use std::rc::Rc;

use crabshell_ui::{
  Align, BorderSide, Canvas, Color, Column, Dither, FillRule, IconPixels, IconSource, Image,
  PanelWindow, Path, Point, Quarter, Region, Row, Shadow, Stroke, Style, Text,
};

use super::{Scene, assert_golden};

const SCALES: [(f32, &str); 3] = [(1.0, "1x"), (1.5, "1.5x"), (2.0, "2x")];

/// Windows 95's face, highlight, shadow and darkest gray.
const FACE: Color = Color::hex("#c0c0c0");
const HILITE: Color = Color::hex("#ffffff");
const SHADOW: Color = Color::hex("#808080");
const DARK: Color = Color::hex("#000000");
const LIGHT: Color = Color::hex("#dfdfdf");

/// Draws the window `build` makes at each scale and checks it against
/// `<name>@<scale>.png`, then, with the GPU, that it draws the same.
fn check(name: &str, size: (f32, f32), build: impl Fn(&Scene) -> PanelWindow) {
  check_within(name, size, 0.01, build);
}

/// [`check`], with the GPU allowed `share` of its pixels far from the
/// CPU's.
fn check_within(
  name: &str,
  (width, height): (f32, f32),
  share: f64,
  build: impl Fn(&Scene) -> PanelWindow,
) {
  #[cfg(not(feature = "gpu"))]
  let _ = share;
  super::golden::check_fonts();
  for (scale, suffix) in SCALES {
    let mut scene = Scene::new();
    let window = scene.window(build(&scene), width, height);
    assert_golden(&format!("{name}@{suffix}"), &scene.full(&window, scale));
  }
  #[cfg(feature = "gpu")]
  gpu_matches(name, (width, height), share, &build);
}

/// The GPU's drawing of each scale against the CPU's golden: at most
/// `limit` of its pixels more than 48 apart in a channel, 1% as for
/// content shadows.
#[cfg(feature = "gpu")]
fn gpu_matches(
  name: &str,
  (width, height): (f32, f32),
  limit: f64,
  build: &impl Fn(&Scene) -> PanelWindow,
) {
  for (scale, suffix) in SCALES {
    let mut scene = Scene::new();
    assert_eq!(
      scene.renderer.set_backend_now(crate::RenderBackend::Gpu),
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
      share < limit,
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
    pixel_art: false,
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

/// Dark album art, as a media card shows it, dithered to 2 levels, then
/// pixelated by 4 and dithered to 3: ordered first, then diffused. The
/// ordered pattern turns the dark parts into a regular grid; diffusion
/// scatters them.
#[test]
fn dither_dark_art() {
  let side = 40_u32;
  let data: Vec<u8> = (0..side * side)
    .flat_map(|index| {
      let (x, y) = (index % side, index / side);
      // ARGB: a dark red to teal wash, darkest in the top left corner.
      [
        255,
        (x * 90 / side) as u8,
        (y * 50 / side) as u8,
        ((x + y) * 70 / side / 2) as u8,
      ]
    })
    .collect();
  let art = IconSource::Pixels(IconPixels {
    width: side,
    height: side,
    data: Rc::from(data),
    pixel_art: false,
  });
  check("dither_dark_art", (190.0, 50.0), |scene| {
    let image = |mode| {
      Image::from_source(Some(art.clone()))
        .width(40)
        .height(40)
        .dither_mode(mode)
    };
    let row = [Dither::Ordered, Dither::Diffuse].into_iter().fold(
      Row::new().padding(5, 5).gap(6),
      |row, mode| {
        row
          .child(image(mode).dither(2))
          .child(image(mode).pixelate(4.0).dither(3))
      },
    );
    scene
      .panel()
      .style(Style::new().background(Color::hex("#101014")))
      .child(row)
  });
}

/// A striped picture through a region with three window holes, faded to
/// 0, 0.4 and 1 as rime's workspace overview fades them, and a rounded
/// one shown at 0.6.
#[test]
fn region_opacity() {
  check("region_opacity", (160.0, 50.0), |scene| {
    let hole = |x: i32, shown: f32| Region::rect(x, 8, 26, 24).radius(5.0).opacity(shown);
    let region = Region::rect(0, 0, 110, 40)
      .subtract(hole(6, 0.0))
      .subtract(hole(42, 0.4))
      .subtract(hole(78, 1.0))
      .union(Region::ellipse(114, 6, 30, 28).opacity(0.6));
    scene
      .panel()
      .style(Style::new().background(Color::hex("#1e1e2e")))
      .child(
        Row::new().padding(5, 5).align(Align::Start).child(
          Image::new(super::fixture("stripes.png"))
            .width(150)
            .height(40)
            .fit(crabshell_ui::Fit::Fill)
            .mask_region(Some(region.clone())),
        ),
      )
  });
}

/// Rounded polygons on a canvas: a notched panel filled, a triangle with
/// a sharp tip stroked, and a star with each corner its own radius.
#[test]
fn rounded_polygons() {
  check("rounded_polygons", (180.0, 70.0), |scene| {
    let p = Point::new;
    let canvas = Canvas::new(move |pen| {
      let notch = [
        p(4.0, 4.0),
        p(70.0, 4.0),
        p(70.0, 44.0),
        p(50.0, 44.0),
        p(44.0, 60.0),
        p(4.0, 60.0),
      ];
      pen.fill(&Path::rounded_polygon(&notch, 8.0), Color::hex("#89b4fa"));
      let triangle = [p(84.0, 60.0), p(104.0, 6.0), p(124.0, 60.0)];
      pen.stroke(
        &Path::rounded_polygon(&triangle, 6.0),
        &Stroke::new(3.0, Color::hex("#f9e2af")),
      );
      let star: Vec<(Point, f32)> = (0..10)
        .map(|index| {
          let angle = (index as f32 * 36.0 - 90.0).to_radians();
          let (reach, radius) = if index % 2 == 0 {
            (26.0, 3.0)
          } else {
            (11.0, 1.0)
          };
          (
            p(150.0 + reach * angle.cos(), 34.0 + reach * angle.sin()),
            radius,
          )
        })
        .collect();
      pen.fill(&Path::rounded_polygon_corners(&star), Color::hex("#f38ba8"));
    })
    .style(Style::new().width(176.0).height(66.0));
    scene
      .panel()
      .style(Style::new().background(Color::hex("#1e1e2e")))
      .child(Row::new().padding(2, 2).align(Align::Start).child(canvas))
  });
}

/// A ring filled from one path: a rounded notched outline with an inset
/// copy appended, its corners reversed so the nonzero fill leaves the
/// middle open.
#[test]
fn appended_ring() {
  check("appended_ring", (90.0, 70.0), |scene| {
    let p = Point::new;
    let canvas = Canvas::new(move |pen| {
      let outline = [
        (p(4.0, 4.0), 12.0),
        (p(82.0, 4.0), 12.0),
        (p(82.0, 62.0), 12.0),
        (p(44.0, 62.0), 6.0),
        (p(36.0, 46.0), 6.0),
        (p(4.0, 46.0), 12.0),
      ];
      let inset = [
        (p(12.0, 12.0), 4.0),
        (p(74.0, 12.0), 4.0),
        (p(74.0, 54.0), 4.0),
        (p(49.0, 54.0), 14.0),
        (p(41.0, 38.0), 14.0),
        (p(12.0, 38.0), 4.0),
      ];
      let inner: Vec<(Point, f32)> = inset.iter().rev().copied().collect();
      let ring =
        Path::rounded_polygon_corners(&outline).append(&Path::rounded_polygon_corners(&inner));
      pen.fill(&ring, Color::hex("#a6e3a1"));
    })
    .style(Style::new().width(86.0).height(66.0));
    scene
      .panel()
      .style(Style::new().background(Color::hex("#1e1e2e")))
      .child(Row::new().padding(2, 2).align(Align::Start).child(canvas))
  });
}

/// The fill rules: a pentagram filled by the nonzero rule and by the
/// even-odd one, whose middle stays open, and a ring of two pieces wound
/// the same way, even-odd, over a shadow that follows the same rule.
#[test]
fn even_odd_fills() {
  check_within("even_odd_fills", (190.0, 64.0), 0.02, |scene| {
    let p = Point::new;
    let canvas = Canvas::new(move |pen| {
      let star = |x: f32| {
        let point = |index: usize| {
          let angle = (index as f32 * 144.0 - 90.0).to_radians();
          p(x + 28.0 * angle.cos(), 32.0 + 28.0 * angle.sin())
        };
        (1..5)
          .fold(Path::new().move_to(point(0)), |path, index| {
            path.line_to(point(index))
          })
          .close()
      };
      pen.fill(&star(32.0), Color::hex("#89b4fa"));
      pen.fill(
        &star(94.0).fill_rule(FillRule::EvenOdd),
        Color::hex("#89b4fa"),
      );
      let square = |side: f32| {
        let corner = |x: f32, y: f32| (p(156.0 + x * side, 30.0 + y * side), 4.0);
        Path::rounded_polygon_corners(&[
          corner(-1.0, -1.0),
          corner(1.0, -1.0),
          corner(1.0, 1.0),
          corner(-1.0, 1.0),
        ])
      };
      let ring = square(24.0)
        .append(&square(14.0))
        .fill_rule(FillRule::EvenOdd);
      pen.shadow(&ring, 4.0, Color::rgba(0, 0, 0, 200));
      pen.fill(&ring, Color::hex("#a6e3a1"));
    })
    .style(Style::new().width(186.0).height(60.0));
    scene
      .panel()
      .style(Style::new().background(Color::hex("#585b70")))
      .child(Row::new().padding(2, 2).align(Align::Start).child(canvas))
  });
}

/// Windows 95's raised button and sunken field, each one border of two
/// rings; an etched group box whose title sits on its top line; and a
/// rounded card with a wider accent side.
#[test]
fn border_sides() {
  const RAISED: Style = Style::new().border_sides([
    BorderSide::new(2.0, HILITE).inner(LIGHT),
    BorderSide::new(2.0, DARK).inner(SHADOW),
    BorderSide::new(2.0, DARK).inner(SHADOW),
    BorderSide::new(2.0, HILITE).inner(LIGHT),
  ]);
  const SUNKEN: Style = Style::new().border_sides([
    BorderSide::new(2.0, SHADOW).inner(DARK),
    BorderSide::new(2.0, HILITE).inner(LIGHT),
    BorderSide::new(2.0, HILITE).inner(LIGHT),
    BorderSide::new(2.0, SHADOW).inner(DARK),
  ]);
  const ETCHED: Style = Style::new().border_sides([
    BorderSide::new(2.0, SHADOW).inner(HILITE),
    BorderSide::new(2.0, HILITE).inner(SHADOW),
    BorderSide::new(2.0, HILITE).inner(SHADOW),
    BorderSide::new(2.0, SHADOW).inner(HILITE),
  ]);
  let edge = BorderSide::new(1.0, Color::hex("#585b70"));
  let accent = Style::new()
    .background(Color::hex("#313244"))
    .radius(6.0)
    .border_sides([
      edge,
      edge,
      edge,
      BorderSide::new(4.0, Color::hex("#89b4fa")),
    ]);
  let label = |text: &str| Text::new(text).style(Style::new().color(DARK));
  check("border_sides", (250.0, 70.0), |scene| {
    let group = Column::new()
      .style(ETCHED.width(70.0).height(40.0).padding(14, 8))
      .child(
        Text::new("Options").style(
          Style::new()
            .top(-8.0)
            .left(6.0)
            .padding(0, 2)
            .background(FACE)
            .color(DARK),
        ),
      )
      .child(label("Fast"));
    scene.panel().style(Style::new().background(FACE)).child(
      Row::new()
        .padding(14, 8)
        .gap(10)
        .align(Align::Start)
        .child(
          Row::new()
            .style(RAISED.background(FACE).padding(4, 10))
            .child(label("OK")),
        )
        .child(
          Row::new()
            .style(
              SUNKEN
                .background(HILITE)
                .width(50.0)
                .height(22.0)
                .padding(3, 4),
            )
            .child(label("42")),
        )
        .child(group)
        .child(Row::new().style(accent.width(50.0).height(40.0))),
    )
  });
}

/// Labels turned a quarter each way and upside down, and a striped
/// picture turned a quarter, each taking its turned size in the row.
#[test]
fn turned_labels() {
  // A turned box is drawn through its transform, where nothing snaps, so
  // at 1.5 its edges and glyphs fall between pixels and the two renderers
  // smooth them apart a little more.
  check_within("turned_labels", (150.0, 80.0), 0.02, |scene| {
    let label = |text: &str, turn: Quarter, color: &str| {
      Text::new(text).style(
        Style::new()
          .padding(1, 4)
          .background(Color::hex(color))
          .color(Color::hex("#1e1e2e"))
          .rotate_layout(turn),
      )
    };
    scene
      .panel()
      .style(Style::new().background(Color::hex("#1e1e2e")))
      .child(
        Row::new()
          .padding(4, 4)
          .gap(6)
          .align(Align::Start)
          .child(label("12:45", Quarter::Clockwise, "#89b4fa"))
          .child(label("Volume", Quarter::Counterclockwise, "#a6e3a1"))
          .child(label("Upside", Quarter::Half, "#f9e2af"))
          .child(
            Image::new(super::fixture("stripes.png"))
              .width(50)
              .height(16)
              .fit(crabshell_ui::Fit::Fill)
              .style(Style::new().rotate_layout(Quarter::Clockwise)),
          ),
      )
  });
}

/// A card with a side each dashed, dotted, solid and dashed wider, and a
/// rounded one whose uneven sides the style dashes, each along its own
/// length.
#[test]
fn dashed_sides() {
  let sides = [
    BorderSide::new(2.0, Color::hex("#89b4fa")).dash(6.0, 4.0),
    BorderSide::new(3.0, Color::hex("#f9e2af")).dash(0.0, 6.0),
    BorderSide::new(2.0, Color::hex("#a6e3a1")),
    BorderSide::new(4.0, Color::hex("#f38ba8")).dash(4.0, 3.0),
  ];
  let uneven = [1.0, 3.0, 2.0, 4.0].map(|width| BorderSide::new(width, Color::hex("#cba6f7")));
  check("dashed_sides", (180.0, 60.0), |scene| {
    let card = |style: Style| {
      Row::new().style(
        style
          .background(Color::hex("#313244"))
          .width(70.0)
          .height(44.0),
      )
    };
    scene
      .panel()
      .style(Style::new().background(Color::hex("#1e1e2e")))
      .child(
        Row::new()
          .padding(8, 8)
          .gap(16)
          .align(Align::Start)
          .child(card(Style::new().border_sides(sides)))
          .child(card(
            Style::new()
              .border_sides(uneven)
              .border_dash(5.0, 3.0)
              .radius(10.0),
          )),
      )
  });
}
