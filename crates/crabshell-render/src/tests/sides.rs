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
  assert_eq!(scene.renderer.set_backend_now(backend), backend);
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
fn each_side_paints_its_color_and_corners_split_on_the_diagonal() {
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
          // Each corner goes to the side whose edge a pixel is nearer, on
          // the line from the outer corner to the inner one.
          ((1, 0), RED),
          ((4, 1), RED),
          ((0, 1), WHITE),
          ((27, 0), RED),
          ((29, 1), GREEN),
          ((29, 16), GREEN),
          ((27, 19), BLUE),
          ((4, 19), BLUE),
          ((0, 19), WHITE),
          ((0, 16), WHITE),
        ],
        &what,
      );
    }
  }
}

#[test]
fn a_pixel_on_a_square_join_goes_whole_to_the_bottom_or_right_side() {
  let style = Style::new().border_sides([
    BorderSide::new(3.0, RED),
    BorderSide::new(3.0, GREEN),
    BorderSide::new(3.0, BLUE),
    BorderSide::new(3.0, WHITE),
  ]);
  for backend in backends() {
    // Scaled, the mirrored pixels leave the diagonal, so at 1 only.
    let buffer = boxed(backend, style, None, 1.0);
    let mut expected = vec![
      ((1, 0), RED),
      ((0, 1), WHITE),
      ((28, 0), RED),
      ((29, 1), GREEN),
      ((29, 18), GREEN),
      ((28, 19), BLUE),
      ((0, 18), WHITE),
      ((1, 19), BLUE),
    ];
    // On the diagonal: the top at the top left, as the side drawn last
    // there, and the right or the bottom at the other three, as Windows
    // draws a bevel's dark edges last.
    for k in 0..3 {
      expected.extend([
        ((k, k), RED),
        ((29 - k, k), GREEN),
        ((29 - k, 19 - k), BLUE),
        ((k, 19 - k), BLUE),
      ]);
    }
    check(&buffer, 1.0, &expected, &format!("{backend:?}"));
  }
}

#[test]
fn a_raised_bevel_is_crisp_at_every_scale() {
  const LIGHT: Color = Color::rgb(223, 223, 223);
  const DARK: Color = Color::rgb(0, 0, 0);
  let lit = BorderSide::new(2.0, WHITE).inner(LIGHT);
  let shaded = BorderSide::new(2.0, DARK).inner(GRAY);
  let raised = Style::new().border_sides([lit, shaded, shaded, lit]);
  for backend in backends() {
    for scale in [1.0, 1.25, 1.5, 1.75, 2.0] {
      let buffer = boxed(backend, raised, None, scale);
      let (width, height) = ((30.0 * scale) as u32, (20.0 * scale) as u32);
      for y in 0..height {
        for x in 0..width {
          assert!(
            [WHITE, LIGHT, GRAY, DARK, FILL]
              .iter()
              .any(|&color| is(&buffer, (x, y), color)),
            "{backend:?} at {scale}: ({x}, {y}) is {:?}",
            buffer.pixel(x, y)
          );
        }
      }
    }
    // A real Windows 95 button's top-right and bottom-left pixels are dark.
    let buffer = boxed(backend, raised, None, 1.0);
    let corners = [
      ((0, 0), WHITE),
      ((29, 0), DARK),
      ((0, 19), DARK),
      ((29, 19), DARK),
      ((28, 1), GRAY),
      ((1, 18), GRAY),
      ((1, 1), LIGHT),
    ];
    check(&buffer, 1.0, &corners, &format!("{backend:?}"));
  }
}

#[test]
fn a_rounded_join_blends_along_the_diagonal() {
  let style = Style::new()
    .border_sides([
      BorderSide::new(4.0, RED),
      BorderSide::new(4.0, BLUE),
      BorderSide::new(4.0, BLUE),
      BorderSide::new(4.0, GREEN),
    ])
    .radius(10.0);
  for backend in backends() {
    let buffer = boxed(backend, style, None, 1.0);
    let what = format!("{backend:?}");
    check(&buffer, 1.0, &[((6, 3), RED), ((3, 6), GREEN)], &what);
    // A translucent side shows nothing of the other under it.
    let mut glass = style;
    if let Some(border) = glass.border.as_mut() {
      border.left.color = Color::rgba(0, 255, 0, 128);
    }
    let buffer = boxed(backend, glass, None, 1.0);
    check(&buffer, 1.0, &[((3, 6), Color::rgb(20, 148, 20))], &what);
    let [r, g, ..] = buffer.pixel(4, 4);
    assert!(
      (30..225).contains(&r) && (30..225).contains(&g),
      "{what}: the join blends, {r} red and {g} green"
    );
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
fn a_dash_dashes_each_uneven_side_along_its_own_length() {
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
    // The top's middle line runs 28 from the left's to the right's: seven
    // dashes of 2 and gaps of 2, centered on both ends.
    check(
      &buffer,
      1.0,
      &[
        ((0, 0), RED),
        ((4, 0), RED),
        ((12, 1), RED),
        ((14, 0), FILL),
        ((15, 1), FILL),
        // The left's runs 18, so its dashes stretch to 1.8 apart.
        ((0, 8), GREEN),
        ((1, 8), GREEN),
        ((0, 6), FILL),
      ],
      &format!("{backend:?}"),
    );
  }
}

#[test]
fn a_side_dashes_alone_at_its_own_width_and_dots_round() {
  let sides = [
    BorderSide::new(2.0, RED).dash(4.0, 4.0),
    BorderSide::new(4.0, GREEN),
    BorderSide::new(2.0, RED),
    BorderSide::new(2.0, GREEN),
  ];
  let dotted = [
    BorderSide::new(4.0, WHITE).dash(0.0, 8.0),
    BorderSide::new(4.0, WHITE),
    BorderSide::new(4.0, WHITE),
    BorderSide::new(4.0, WHITE),
  ];
  for backend in backends() {
    let what = format!("{backend:?}");
    let buffer = boxed(backend, Style::new().border_sides(sides), None, 1.0);
    // From the left's middle to the wide right's, 27: three gaps of 4.5.
    let mut expected = vec![
      ((10, 0), RED),
      ((10, 1), RED),
      ((19, 0), RED),
      ((5, 0), FILL),
      ((14, 1), FILL),
    ];
    // The others stay solid, the right 4 wide.
    for y in 4..16 {
      expected.extend([((26, y), GREEN), ((29, y), GREEN), ((0, y), GREEN)]);
    }
    check(&buffer, 1.0, &expected, &what);
    let buffer = boxed(backend, Style::new().border_sides(dotted), None, 1.0);
    let dots = [
      ((10, 1), WHITE),
      ((19, 2), WHITE),
      ((14, 1), FILL),
      ((15, 2), FILL),
      ((0, 10), WHITE),
    ];
    check(&buffer, 1.0, &dots, &what);
    // Four sides with the same dash of their own dash too.
    let side = BorderSide::new(2.0, RED).dash(4.0, 4.0);
    let all = Style::new().border_sides([side; 4]);
    let buffer = boxed(backend, all, None, 1.0);
    check(&buffer, 1.0, &[((5, 0), FILL), ((8, 0), RED)], &what);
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
