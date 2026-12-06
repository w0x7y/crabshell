//! A screen-sized canvas against the grid of small canvases configs used
//! to split it into: the Caelestia showcase's frame, paper over the
//! screen with a hole for the wallpaper and a drawer growing out of its
//! top edge, under a soft shadow.

use crabshell_reactive::{Memo, Signal};
use crabshell_ui::{Canvas, Color, Join, Path, Pen, Point, Rect, Stack, Stroke, Style};

use super::{Buffer, Scene, cpu_time};
use crate::DamageHistory;

const PAPER: Color = Color::hex("#f3e9dc");
const SHADOW: Color = Color::rgba(0x2b, 0x1a, 0x16, 14);
const EDGE: Color = Color::hex("#5c4033");
const WIDTH: f32 = 1920.0;
const HEIGHT: f32 = 1080.0;
/// The grid's cells, as the showcase cut them.
const CELL: f32 = 256.0;
/// How far past its box a cell's outline reaches, so its cuts stay out of
/// sight under the shadow.
const MARGIN: f32 = 100.0;

/// The wallpaper's outline, clockwise: the screen inside a 60-pixel bar on
/// the left and a 6-pixel border elsewhere, with the drawer `open` of its
/// 420 pixels out of the top edge.
fn hole(open: f32) -> Vec<Point> {
  let (left, top, right, bottom) = (60.0, 6.0, WIDTH - 6.0, HEIGHT - 6.0);
  let depth = top + 420.0 * open;
  let mut points = vec![(left, top)];
  if open > 0.0 {
    points.extend([(560.0, top), (560.0, depth), (1360.0, depth), (1360.0, top)]);
  }
  points.extend([(right, top), (right, bottom), (left, bottom)]);
  points.into_iter().map(|(x, y)| Point::new(x, y)).collect()
}

/// `points`, a closed polygon, cut to `rect` (Sutherland-Hodgman), as the
/// showcase cut its outline for each cell.
fn clip(points: &[Point], rect: Rect) -> Vec<Point> {
  let mut out = points.to_vec();
  let edges: [(bool, f32, f32); 4] = [
    (false, 1.0, rect.x),
    (false, -1.0, rect.right()),
    (true, 1.0, rect.y),
    (true, -1.0, rect.bottom()),
  ];
  for (vertical, sign, at) in edges {
    let along = |p: Point| if vertical { p.y } else { p.x };
    let inside = |p: Point| sign * (along(p) - at) >= 0.0;
    let cross = |a: Point, b: Point| {
      let t = (at - along(a)) / (along(b) - along(a));
      Point::new(a.x + (b.x - a.x) * t, a.y + (b.y - a.y) * t)
    };
    let input = std::mem::take(&mut out);
    for (i, &current) in input.iter().enumerate() {
      let previous = input[(i + input.len() - 1) % input.len()];
      match (inside(previous), inside(current)) {
        (true, true) => out.push(current),
        (true, false) => out.push(cross(previous, current)),
        (false, true) => out.extend([cross(previous, current), current]),
        (false, false) => {}
      }
    }
  }
  out
}

/// Paints the paper around `hole` on a canvas whose box is `view`: the
/// shadow's strokes along the outline, then the paper over their outer
/// halves, then a thin edge.
fn paint(pen: &mut Pen, hole: &[Point], view: Rect) {
  let (w, h) = (view.width + MARGIN, view.height + MARGIN);
  if hole.len() < 3 {
    // A cell wholly under the paper.
    pen.fill(
      &Path::rect(Rect::new(-MARGIN, -MARGIN, w + MARGIN, h + MARGIN)),
      PAPER,
    );
    return;
  }
  let local = |p: &Point| Point::new(p.x - view.x, p.y - view.y);
  let outline = hole[1..]
    .iter()
    .fold(Path::new().move_to(local(&hole[0])), |path, p| {
      path.line_to(local(p))
    })
    .close();
  for width in [36.0, 22.0, 12.0, 5.0] {
    pen.stroke(&outline, &Stroke::new(width, SHADOW).join(Join::Round));
  }
  // Counterclockwise around the clockwise hole, so the hole stays open.
  let paper = hole[1..]
    .iter()
    .fold(Path::new().move_to(local(&hole[0])), |path, p| {
      path.line_to(local(p))
    })
    .close()
    .move_to(Point::new(-MARGIN, -MARGIN))
    .line_to(Point::new(-MARGIN, h))
    .line_to(Point::new(w, h))
    .line_to(Point::new(w, -MARGIN))
    .close();
  pen.fill(&paper, PAPER);
  pen.stroke(&outline, &Stroke::new(1.5, EDGE).join(Join::Round));
}

/// The frame with a blurred shadow, `Pen::shadow`, in place of the
/// strokes: the paper's shape blurred, then the paper over it, so the
/// shadow shows only in the hole.
fn shadowed(open: Signal<f32>) -> Stack {
  Stack::new().child(
    Canvas::new(move |pen| {
      let hole = hole(open.get());
      let paper = hole[1..]
        .iter()
        .fold(Path::new().move_to(hole[0]), |path, p| path.line_to(*p))
        .close()
        .move_to(Point::new(-MARGIN, -MARGIN))
        .line_to(Point::new(-MARGIN, HEIGHT + MARGIN))
        .line_to(Point::new(WIDTH + MARGIN, HEIGHT + MARGIN))
        .line_to(Point::new(WIDTH + MARGIN, -MARGIN))
        .close();
      pen.shadow(&paper, 12.0, Color::rgba(0x2b, 0x1a, 0x16, 90));
      pen.fill(&paper, PAPER);
    })
    .style(Style::new().width(WIDTH).height(HEIGHT)),
  )
}

/// The frame as one canvas over the whole screen.
fn one_canvas(open: Signal<f32>) -> Stack {
  let view = Rect::new(0.0, 0.0, WIDTH, HEIGHT);
  Stack::new().child(
    Canvas::new(move |pen| paint(pen, &hole(open.get()), view))
      .style(Style::new().width(WIDTH).height(HEIGHT)),
  )
}

/// The frame as the showcase drew it: a grid of 256-pixel canvases, each
/// drawing the outline within 100 pixels of it, and only when that part
/// moves.
fn grid(scene: &Scene, open: Signal<f32>) -> Stack {
  let mut stack = Stack::new().style(Style::new().width(WIDTH).height(HEIGHT));
  let mut y = 0.0;
  while y < HEIGHT {
    let mut x = 0.0;
    while x < WIDTH {
      let view = Rect::new(x, y, CELL.min(WIDTH - x), CELL.min(HEIGHT - y));
      let reach = Rect::new(
        x - MARGIN,
        y - MARGIN,
        view.width + 2.0 * MARGIN,
        view.height + 2.0 * MARGIN,
      );
      let near: Memo<Vec<Point>> = scene.cx.memo(move || clip(&hole(open.get()), reach));
      stack = stack.child(
        Canvas::new(move |pen| near.with(|near| paint(pen, near, view))).style(
          Style::new()
            .left(view.x)
            .top(view.y)
            .width(view.width)
            .height(view.height),
        ),
      );
      x += CELL;
    }
    y += CELL;
  }
  stack
}

/// The milliseconds of CPU time a frame of the drawer opening takes,
/// flush, layout and draw, at `scale`: the mean over 30 frames, at best
/// of three openings. The kernel counts a thread's time in whole ticks,
/// so one frame alone can't be timed.
fn time_opening(scene: &mut Scene, open: Signal<f32>, frame: Stack, scale: f32) -> f64 {
  let panel = scene.panel().child(frame);
  let window = scene.window(panel, WIDTH, HEIGHT);
  let mut history = DamageHistory::new();
  let mut buffer = Buffer::new(&window, scale);
  let mut best = f64::INFINITY;
  for _ in 0..3 {
    open.set(0.0);
    scene.frame(&window);
    scene.draw(&window, &mut history, &mut buffer);
    let start = cpu_time();
    for step in 1..=30 {
      open.set(step as f32 / 30.0);
      scene.frame(&window);
      scene.draw(&window, &mut history, &mut buffer);
    }
    best = best.min((cpu_time() - start).as_secs_f64() * 1000.0 / 30.0);
  }
  best
}

/// How long a frame of the drawer opening takes with one screen-sized
/// canvas and with the showcase's grid, at scales 1 and 2. Run it in a
/// release build:
/// `cargo test --release -p crabshell-render --lib time_one_canvas_against_a_grid -- --ignored --nocapture`.
#[test]
#[ignore = "a measurement, not a check"]
fn time_one_canvas_against_a_grid() {
  for scale in [1.0, 2.0] {
    let mut scene = Scene::new();
    let open = scene.cx.signal(0.0_f32);
    let one = time_opening(&mut scene, open, one_canvas(open), scale);
    let mut scene = Scene::new();
    let open = scene.cx.signal(0.0_f32);
    let cells = grid(&scene, open);
    let cells = time_opening(&mut scene, open, cells, scale);
    let mut scene = Scene::new();
    let open = scene.cx.signal(0.0_f32);
    let blurred = time_opening(&mut scene, open, shadowed(open), scale);
    println!(
      "scale {scale}: one canvas {one:.1} ms a frame, grid {cells:.1} ms, blurred shadow {blurred:.1} ms"
    );
  }
}

/// The one canvas and the grid draw the same frame, so the timing compares
/// like with like.
#[test]
fn one_canvas_draws_what_the_grid_draws() {
  let mut one = Scene::new();
  let open = one.cx.signal(0.6_f32);
  let panel = one.panel().child(one_canvas(open));
  let one_window = one.window(panel, WIDTH, HEIGHT);
  let mut cells = Scene::new();
  let open = cells.cx.signal(0.6_f32);
  let frame = grid(&cells, open);
  let panel = cells.panel().child(frame);
  let cells_window = cells.window(panel, WIDTH, HEIGHT);
  let (a, b) = (one.full(&one_window, 1.0), cells.full(&cells_window, 1.0));
  let differing = a
    .pixels
    .as_chunks::<4>()
    .0
    .iter()
    .zip(b.pixels.as_chunks::<4>().0)
    .filter(|(a, b)| a.iter().zip(*b).any(|(a, b)| a.abs_diff(*b) > 2))
    .count();
  // The grid's cuts, 100 pixels out, land only under the paper.
  assert!(differing < 100, "{differing} pixels differ");
}

/// A canvas repaints only around what its drawing changed, and that
/// repaint matches a fresh draw: the ink frame's fills and strokes, and
/// the stroked frame's arcs and curves, and the frame with a blurred
/// shadow, as their drawers open, at every scale. One test a scale, so
/// they run in parallel.
fn repaints_of_a_moving_drawer_match_fresh_draws(scale: f32) {
  for frame in 0..3 {
    let mut scene = Scene::new();
    let open = scene.cx.signal(0.1_f32);
    let panel = scene.panel().child(match frame {
      0 => one_canvas(open),
      1 => Stack::new().child(super::canvas::frame(open)),
      _ => shadowed(open),
    });
    let window = scene.window(panel, WIDTH, HEIGHT);
    let mut history = DamageHistory::new();
    let mut buffer = Buffer::new(&window, scale);
    scene.draw(&window, &mut history, &mut buffer);
    for step in [0.35, 0.8, 0.5] {
      open.set(step);
      scene.frame(&window);
      let damage = window.take_damage();
      let area: f32 = damage.iter().map(|rect| rect.width * rect.height).sum();
      assert!(
        area < WIDTH * HEIGHT / 4.0,
        "{area} pixels repainted at {step}"
      );
      super::repaint::repaint(&mut scene, &window, &damage, &mut history, &mut buffer);
      let full = scene.full(&window, scale);
      assert!(
        buffer.pixels == full.pixels,
        "frame {frame} at {step}, scale {scale}"
      );
    }
  }
}

#[test]
fn repaints_of_a_moving_drawer_match_fresh_draws_at_1() {
  repaints_of_a_moving_drawer_match_fresh_draws(1.0);
}

#[test]
fn repaints_of_a_moving_drawer_match_fresh_draws_at_1_25() {
  repaints_of_a_moving_drawer_match_fresh_draws(1.25);
}

#[test]
fn repaints_of_a_moving_drawer_match_fresh_draws_at_1_5() {
  repaints_of_a_moving_drawer_match_fresh_draws(1.5);
}

#[test]
fn repaints_of_a_moving_drawer_match_fresh_draws_at_1_75() {
  repaints_of_a_moving_drawer_match_fresh_draws(1.75);
}

#[test]
fn repaints_of_a_moving_drawer_match_fresh_draws_at_2() {
  repaints_of_a_moving_drawer_match_fresh_draws(2.0);
}
