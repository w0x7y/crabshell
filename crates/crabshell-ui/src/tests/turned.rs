//! Quarter turns the layout sees, through `Style::rotate_layout`: the
//! widget takes its turned size in its parent, and its own box is turned
//! into that slot.

use super::{Harness, capture_logs, node_at, rect_at};
use crate::view::Content;
use crate::{Align, Color, Icon, Point, Quarter, Rect, Row, Style, Text, Window};

fn close(a: Rect, b: Rect) -> bool {
  [
    (a.x, b.x),
    (a.y, b.y),
    (a.width, b.width),
    (a.height, b.height),
  ]
  .iter()
  .all(|(a, b)| (a - b).abs() < 0.01)
}

/// Where the widget at `path` lands in its parent: its own box through
/// its transform.
fn slot(window: &Window, path: &[usize]) -> Rect {
  let view = window.view();
  let node = node_at(view.root(), path);
  node
    .transform()
    .map_or(node.rect(), |turn| turn.map_rect(node.rect()))
}

#[test]
fn a_quarter_turned_widget_takes_its_height_across_and_its_width_down() {
  for turn in [Quarter::Clockwise, Quarter::Counterclockwise] {
    let mut h = Harness::new();
    let own = Style::new().width(90.0).height(20.0).rotate_layout(turn);
    let geometry = h.cx.signal(Rect::default());
    let mapped = h.cx.signal(Rect::default());
    let row = Row::new()
      .align(Align::Start)
      .child(
        Icon::new("x")
          .size(10)
          .style(own)
          .geometry(geometry)
          .mapped_geometry(mapped),
      )
      .child(Icon::new("x").size(10));
    let window = h.window(h.panel().child(row), 200.0, 100.0);
    assert_eq!(
      geometry.get(),
      Rect::new(-35.0, 35.0, 90.0, 20.0),
      "its own box"
    );
    assert!(
      close(mapped.get(), Rect::new(0.0, 0.0, 20.0, 90.0)),
      "its place"
    );
    // Its own 90 by 20 box, turned about its middle into a 20 by 90 slot.
    assert_eq!(
      rect_at(&window, &[0, 0]),
      Rect::new(-35.0, 35.0, 90.0, 20.0)
    );
    let at = slot(&window, &[0, 0]);
    assert!(
      close(at, Rect::new(0.0, 0.0, 20.0, 90.0)),
      "{turn:?}: {at:?}"
    );
    assert_eq!(rect_at(&window, &[0, 1]).x, 20.0, "the next one follows");
  }
  assert!(
    !Style::new().same_layout(&Style::new().rotate_layout(Quarter::Half)),
    "a turn lays out"
  );
}

#[test]
fn turned_text_is_measured_along_its_own_lines() {
  let mut h = Harness::new();
  let row = Row::new()
    .align(Align::Start)
    .child(Text::new("Turned label"))
    .child(Text::new("Turned label").style(Style::new().rotate_layout(Quarter::Counterclockwise)));
  let window = h.window(h.panel().child(row), 200.0, 200.0);
  let plain = rect_at(&window, &[0, 0]);
  let turned = rect_at(&window, &[0, 1]);
  assert_eq!((turned.width, turned.height), (plain.width, plain.height));
  let at = slot(&window, &[0, 1]);
  let expected = Rect::new(plain.right(), 0.0, plain.height, plain.width);
  assert!(close(at, expected), "{at:?}");
}

#[test]
fn padding_turns_with_the_widget_and_a_half_turn_keeps_its_size() {
  let mut h = Harness::new();
  let padded = |turn| {
    Icon::new("x").size(10).style(
      Style::new()
        .padding_top(1)
        .padding_right(2)
        .padding_bottom(3)
        .padding_left(4)
        .rotate_layout(turn),
    )
  };
  let row = Row::new()
    .align(Align::Start)
    .child(padded(Quarter::Clockwise))
    .child(padded(Quarter::Half));
  let window = h.window(h.panel().child(row), 100.0, 100.0);
  // 16 by 14 of its own, padding included, so 14 across and 16 down.
  let turned = rect_at(&window, &[0, 0]);
  assert_eq!((turned.width, turned.height), (16.0, 14.0));
  assert!(close(
    slot(&window, &[0, 0]),
    Rect::new(0.0, 0.0, 14.0, 16.0)
  ));
  // Upside down it keeps its place and size.
  assert_eq!(rect_at(&window, &[0, 1]), Rect::new(14.0, 0.0, 16.0, 14.0));
  assert!(close(
    slot(&window, &[0, 1]),
    Rect::new(14.0, 0.0, 16.0, 14.0)
  ));
  let view = window.view();
  let node = node_at(view.root(), &[0, 1]);
  let corner = node
    .transform()
    .map(|t| t.map(crate::Point::new(14.0, 0.0)));
  assert_eq!(corner, Some(crate::Point::new(30.0, 14.0)), "turned over");
}

#[test]
fn a_container_lays_out_unturned_and_says_so_once() {
  let mut h = Harness::new();
  let wide = h.cx.signal(40.0);
  let logs = capture_logs(|| {
    let boxed = Row::new().style(move || {
      Style::new()
        .width(wide.get())
        .height(10.0)
        .rotate_layout(Quarter::Clockwise)
    });
    let row = Row::new().align(Align::Start).child(boxed);
    let window = h.window(h.panel().child(row), 100.0, 100.0);
    assert_eq!(rect_at(&window, &[0, 0]), Rect::new(0.0, 0.0, 40.0, 10.0));
    assert_eq!(node_at(window.view().root(), &[0, 0]).transform(), None);
    wide.set(50.0);
    h.frame(&window);
    assert_eq!(rect_at(&window, &[0, 0]).width, 50.0);
  });
  assert_eq!(logs.matches("rotate_layout").count(), 1, "{logs}");
  assert!(logs.contains("PanelWindow[DP-1]/Row/Row"), "{logs}");
  assert!(
    logs.contains("stack them in a Column"),
    "says what to do: {logs}"
  );
}

#[test]
fn turning_lays_out_again_and_repaints_only_the_old_and_new_places() {
  let mut h = Harness::new();
  let turned = h.cx.signal(false);
  let style = move || {
    let own = Style::new()
      .width(40.0)
      .height(10.0)
      .background(Color::rgb(1, 2, 3));
    if turned.get() {
      own.rotate_layout(Quarter::Clockwise)
    } else {
      own
    }
  };
  let row = Row::new()
    .align(Align::Start)
    .child(Icon::new("x").size(10).style(style));
  let window = h.window(h.panel().child(row), 100.0, 100.0);
  window.take_damage();
  turned.set(true);
  h.frame(&window);
  let damage = window.take_damage();
  let covers = |r: Rect| {
    damage
      .iter()
      .any(|d| d.x <= r.x && d.y <= r.y && d.right() >= r.right() && d.bottom() >= r.bottom())
  };
  assert!(
    covers(Rect::new(0.0, 0.0, 40.0, 10.0)),
    "where it was: {damage:?}"
  );
  assert!(
    covers(Rect::new(0.0, 0.0, 10.0, 40.0)),
    "where it is: {damage:?}"
  );
  let near = Rect::new(-2.0, -2.0, 44.0, 44.0);
  assert!(
    damage.iter().all(|d| near.intersect(*d) == *d),
    "nothing else: {damage:?}"
  );
}

#[test]
fn turned_text_sits_inside_its_own_padding_and_a_translate_moves_its_place() {
  let mut h = Harness::new();
  let own = Style::new()
    .padding_top(3)
    .padding_left(7)
    .rotate_layout(Quarter::Clockwise);
  let row = Row::new()
    .align(Align::Start)
    .child(Text::new("Down").style(own))
    .child(
      Icon::new("x").size(10).style(
        Style::new()
          .width(30.0)
          .height(10.0)
          .rotate_layout(Quarter::Clockwise)
          .translate(5.0, 0.0),
      ),
    );
  let window = h.window(h.panel().child(row), 200.0, 200.0);
  let view = window.view();
  let text = node_at(view.root(), &[0, 0]);
  let Content::Text(lines) = text.content() else {
    panic!("a text node");
  };
  let rect = text.rect();
  assert_eq!(lines.origin(), Point::new(rect.x + 7.0, rect.y + 3.0));
  // Turned into its 10 by 30 place first, then moved right by 5.
  let before = rect_at(&window, &[0, 0]).height;
  let at = slot(&window, &[0, 1]);
  assert!(
    close(at, Rect::new(before + 5.0, 0.0, 10.0, 30.0)),
    "{at:?}"
  );
}

#[test]
fn a_turned_label_measures_on_its_side() {
  let mut h = Harness::new();
  let plain = h.cx.signal(crate::Size::default());
  let turned = h.cx.signal(crate::Size::default());
  let row = Row::new()
    .align(Align::Start)
    .child(Text::new("Measured").measured(plain))
    .child(
      Text::new("Measured")
        .style(
          Style::new()
            .padding_left(3)
            .rotate_layout(Quarter::Clockwise),
        )
        .measured(turned),
    );
  h.window(h.panel().child(row), 200.0, 200.0);
  let (plain, turned) = (plain.get_untracked(), turned.get_untracked());
  assert!(plain.width > plain.height, "{plain:?}");
  assert_eq!(turned, crate::Size::new(plain.height, plain.width + 3.0));
}
