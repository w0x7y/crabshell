//! Borders with a width and color a side, checked pixel by pixel on each
//! backend.

use crabshell_ui::{Align, BorderSide, Color, Row, Shadow, Style};

use super::{Buffer, Scene};
use crate::RenderBackend;

const FILL: Color = Color::rgb(40, 40, 40);
const RED: Color = Color::rgb(255, 0, 0);
const GREEN: Color = Color::rgb(0, 255, 0);
const BLUE: Color = Color::rgb(0, 0, 255);
const WHITE: Color = Color::rgb(255, 255, 255);
const GRAY: Color = Color::rgb(128, 128, 128);
const YELLOW: Color = Color::rgb(255, 255, 0);

fn backends() -> Vec<RenderBackend> {
  let mut all = vec![RenderBackend::Cpu];
  if cfg!(feature = "gpu") {
    all.push(RenderBackend::Gpu);
  }
  all
}

/// A 30 by 20 box styled `style`, with `child` inside, at `scale`.
fn boxed(backend: RenderBackend, style: Style, child: Option<Row>, scale: f32) -> Buffer {
  let mut scene = Scene::new();
  assert_eq!(scene.renderer.set_backend(backend), backend);
  let mut inner = Row::new().align(Align::Start).style(
    Style::new()
      .width(30.0)
      .height(20.0)
      .background(FILL)
      .merge(style),
  );
  if let Some(child) = child {
    inner = inner.child(child);
  }
  let panel = scene
    .panel()
    .child(Row::new().align(Align::Start).child(inner));
  let window = scene.window(panel, 40.0, 30.0);
  scene.full(&window, scale)
}

/// Whether the pixel at `x`, `y` is `color`, give or take 2 a channel.
fn is(buffer: &Buffer, (x, y): (u32, u32), color: Color) -> bool {
  let pixel = buffer.pixel(x, y);
  pixel[..3]
    .iter()
    .zip([color.r, color.g, color.b])
    .all(|(a, b)| a.abs_diff(b) <= 2)
}

fn check(buffer: &Buffer, scale: f32, expected: &[((u32, u32), Color)], what: &str) {
  let at = |v: u32| (v as f32 * scale) as u32;
  for &((x, y), color) in expected {
    let pixel = (at(x), at(y));
    assert!(
      is(buffer, pixel, color),
      "{what} at {pixel:?}, scale {scale}: {:?} isn't {color:?}",
      buffer.pixel(pixel.0, pixel.1)
    );
  }
}

#[test]
fn each_side_paints_its_color_and_each_corner_goes_whole_to_one_side() {
  let style = Style::new().border_sides([
    BorderSide::new(2.0, RED),
    BorderSide::new(3.0, GREEN),
    BorderSide::new(4.0, BLUE),
    BorderSide::new(5.0, WHITE),
  ]);
  for backend in backends() {
    for scale in [1.0, 2.0] {
      let buffer = boxed(backend, style, None, scale);
      let what = format!("{backend:?}");
      check(
        &buffer,
        scale,
        &[
          // Each side's middle, its inner pixel, then the fill.
          ((15, 0), RED),
          ((15, 1), RED),
          ((15, 2), FILL),
          ((29, 10), GREEN),
          ((27, 10), GREEN),
          ((26, 10), FILL),
          ((15, 19), BLUE),
          ((15, 16), BLUE),
          ((15, 15), FILL),
          ((0, 10), WHITE),
          ((4, 10), WHITE),
          ((5, 10), FILL),
          // The top-left corner to the top, the top-right and
          // bottom-right ones to the right, the bottom-left one to the
          // bottom.
          ((0, 0), RED),
          ((4, 1), RED),
          ((29, 0), GREEN),
          ((27, 1), GREEN),
          ((29, 19), GREEN),
          ((27, 16), GREEN),
          ((0, 19), BLUE),
          ((4, 16), BLUE),
        ],
        &what,
      );
    }
  }
}

#[test]
fn an_inner_color_paints_the_inner_half_rounded_down_and_a_bare_side_gives_up_its_corners() {
  let bevel = Style::new().border_sides([
    BorderSide::new(2.0, WHITE).inner(GRAY),
    BorderSide::new(0.0, RED),
    BorderSide::new(3.0, BLUE).inner(GRAY),
    BorderSide::new(0.0, RED),
  ]);
  for backend in backends() {
    let buffer = boxed(backend, bevel, None, 1.0);
    let what = format!("{backend:?}");
    check(
      &buffer,
      1.0,
      &[
        ((15, 0), WHITE),
        ((15, 1), GRAY),
        ((15, 2), FILL),
        // 3 wide: 2 outer, 1 inner.
        ((15, 19), BLUE),
        ((15, 18), BLUE),
        ((15, 17), GRAY),
        ((15, 16), FILL),
        // The sides 0 wide draw nothing and leave their corners to the
        // top and bottom.
        ((0, 10), FILL),
        ((29, 10), FILL),
        ((0, 0), WHITE),
        ((29, 0), WHITE),
        ((0, 19), BLUE),
        ((29, 19), BLUE),
      ],
      &what,
    );
    // Round, the bare right side's corners go to the top and the bottom.
    let round = Style::new()
      .border_sides([
        BorderSide::new(4.0, WHITE),
        BorderSide::new(0.0, RED),
        BorderSide::new(4.0, BLUE),
        BorderSide::new(0.0, RED),
      ])
      .radius(6.0);
    let buffer = boxed(backend, round, None, 1.0);
    check(&buffer, 1.0, &[((26, 1), WHITE), ((26, 18), BLUE)], &what);
  }
}

#[test]
fn a_dash_on_uneven_sides_draws_them_solid() {
  let style = Style::new()
    .border_sides([
      BorderSide::new(2.0, RED),
      BorderSide::new(2.0, GREEN),
      BorderSide::new(2.0, RED),
      BorderSide::new(2.0, GREEN),
    ])
    .border_dash(2.0, 2.0);
  for backend in backends() {
    let buffer = boxed(backend, style, None, 1.0);
    let top: Vec<((u32, u32), Color)> = (2..28).map(|x| ((x, 0), RED)).collect();
    check(&buffer, 1.0, &top, &format!("{backend:?}"));
  }
}

#[test]
fn children_and_an_inset_shadow_keep_inside_each_side() {
  let sides = [1.0, 2.0, 3.0, 5.0].map(|width| BorderSide::new(width, WHITE));
  // A hard shadow spread 2 in from the inside of each side.
  let shaded = Style::new()
    .border_sides(sides)
    .shadow(Shadow::new(0.0, 0.0, 0.0, GRAY).spread(2.0).inset());
  let clipped = Style::new().border_sides(sides).clip(true);
  let child = || Row::new().style(Style::new().width(40.0).height(30.0).background(YELLOW));
  for backend in backends() {
    for scale in [1.0, 2.0] {
      let what = format!("{backend:?}");
      let buffer = boxed(backend, shaded, None, scale);
      let edges = [(15, 0), (29, 10), (15, 17), (4, 10)].map(|at| (at, WHITE));
      let inside = [(15, 1), (27, 10), (15, 16), (5, 10)].map(|at| (at, GRAY));
      let beyond = [(15, 3), (25, 10), (15, 14), (7, 10)].map(|at| (at, FILL));
      check(&buffer, scale, &[edges, inside, beyond].concat(), &what);
      let buffer = boxed(backend, clipped, Some(child()), scale);
      let inside = inside.map(|(at, _)| (at, YELLOW));
      check(&buffer, scale, &[edges, inside].concat(), &what);
    }
  }
}
