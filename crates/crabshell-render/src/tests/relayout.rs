//! A drawer opening by resizing its box against one sliding a box of a
//! fixed size, in a full-screen window with a bar, as a shell draws them.

use crabshell_reactive::Signal;
use crabshell_ui::{Button, Color, Column, Row, Stack, Style, Text};

use super::{Buffer, Scene, cpu_time};
use crate::DamageHistory;

const WIDTH: f32 = 1920.0;
const HEIGHT: f32 = 1080.0;
const DRAWER: (f32, f32) = (320.0, 600.0);
const FRAMES: u32 = 300;

/// A bar down the left with 24 buttons, a dashboard of 8 rows of 6 cards
/// that stays still, a hidden launcher listing 300 apps, and a drawer at the right edge `open` of the way
/// out: grown to that width when `resize`, else at its full width slid
/// in from the edge.
fn shell(open: Signal<f32>, resize: bool) -> Stack {
  let bar = (0..24).fold(
    Column::new().style(Style::new().width(60.0).height(HEIGHT).padding(8, 8)),
    |bar, i| {
      bar.child(
        Button::new(Text::new(format!("{i}"))).style(
          Style::new()
            .height(36.0)
            .radius(8.0)
            .background(Color::hex("#30302e")),
        ),
      )
    },
  );
  let dashboard = (0..8).fold(
    Column::new().style(Style::new().left(200.0).top(100.0).width(1200.0)),
    |column, row| {
      column.child((0..6).fold(Row::new(), |cards, card| {
        cards.child(
          Column::new()
            .style(
              Style::new()
                .width(180.0)
                .padding(8, 8)
                .background(Color::hex("#ece4d8")),
            )
            .child(Text::new(format!("Card {row}.{card}")))
            .child(Text::new("Something to read")),
        )
      }))
    },
  );
  let launcher = (0..300).fold(
    Column::new()
      .style(Style::new().left(600.0).top(200.0).width(600.0))
      .visible(false),
    |list, i| {
      list.child(
        Button::new(
          Row::new()
            .child(Text::new(format!("App {i}")))
            .child(Text::new("Does something useful")),
        )
        .style(Style::new().height(48.0)),
      )
    },
  );
  let drawer = (0..12).fold(
    Column::new().style(move || {
      let style = Style::new()
        .top(240.0)
        .right(0.0)
        .height(DRAWER.1)
        .clip(true)
        .padding(12, 12)
        .background(Color::hex("#f3e9dc"));
      if resize {
        style.width(DRAWER.0 * open.get())
      } else {
        style
          .width(DRAWER.0)
          .translate(DRAWER.0 * (1.0 - open.get()), 0.0)
      }
    }),
    |drawer, i| {
      drawer.child(
        Button::new(Text::new(format!("Session action {i}")))
          .style(Style::new().width(DRAWER.0 - 24.0).height(40.0)),
      )
    },
  );
  Stack::new()
    .style(Style::new().width(WIDTH).height(HEIGHT))
    .child(bar)
    .child(dashboard)
    .child(launcher)
    .child(drawer)
}

/// The milliseconds of CPU time a frame of the drawer opening takes at
/// `scale`, as flush and layout and as the draw: means over `FRAMES`
/// frames, at best of three openings. The kernel counts a thread's time
/// in whole ticks, so one frame alone can't be timed.
fn time_opening(resize: bool, scale: f32) -> (f64, f64) {
  let mut scene = Scene::new();
  let open = scene.cx.signal(0.0_f32);
  let panel = scene.panel().child(shell(open, resize));
  let window = scene.window(panel, WIDTH, HEIGHT);
  let mut history = DamageHistory::new();
  let mut buffer = Buffer::new(&window, scale);
  let (mut layout, mut draw) = (f64::INFINITY, f64::INFINITY);
  for _ in 0..3 {
    open.set(0.0);
    scene.frame(&window);
    scene.draw(&window, &mut history, &mut buffer);
    let (mut laid, mut drawn) = (0.0, 0.0);
    for step in 1..=FRAMES {
      open.set(step as f32 / FRAMES as f32);
      let start = cpu_time();
      scene.frame(&window);
      let between = cpu_time();
      scene.draw(&window, &mut history, &mut buffer);
      laid += (between - start).as_secs_f64();
      drawn += (cpu_time() - between).as_secs_f64();
    }
    layout = layout.min(laid * 1000.0 / f64::from(FRAMES));
    draw = draw.min(drawn * 1000.0 / f64::from(FRAMES));
  }
  (layout, draw)
}

/// How long a frame of a drawer opening takes when it resizes and when it
/// slides. Run it in a release build:
/// `cargo test --release -p crabshell-render --lib time_a_resizing_drawer -- --ignored --nocapture`.
#[test]
#[ignore = "a measurement, not a check"]
fn time_a_resizing_drawer_against_a_sliding_one() {
  for scale in [1.0, 2.0] {
    let (layout, draw) = time_opening(true, scale);
    println!("scale {scale}: resizing: layout {layout:.3} ms, draw {draw:.3} ms");
    let (layout, draw) = time_opening(false, scale);
    println!("scale {scale}: sliding: layout {layout:.3} ms, draw {draw:.3} ms");
  }
}
