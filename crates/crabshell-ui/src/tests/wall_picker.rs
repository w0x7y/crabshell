//! A `WallPicker`: where its cards sit, the keys, the wheel and clicks
//! on its slanted edges, and panicking handlers.

use std::cell::RefCell;
use std::path::PathBuf;
use std::rc::Rc;
use std::time::{Duration, Instant};

use super::{Harness, capture_logs, node_at, wheel};
use crate::{
  Content, Key, KeyEvent, Modifiers, Output, Point, PointerButton, Rect, RegionShape, Transition,
  WallPicker, WallPickerKeys, WallPickerStyle, Window, advance_animations,
};

/// Cards 100 wide opening to 300 by 200, slanted 40, edge to edge, that
/// move, open and close at once.
const SMALL: WallPickerStyle = WallPickerStyle {
  card_width: 100.0,
  focused_width: 300.0,
  card_height: 200.0,
  slant: 40.0,
  gap: 0.0,
  scroll: Transition::new(0),
  open: Transition::new(0),
  close: Transition::new(0),
  ..WallPickerStyle::DEFAULT
};

fn press(key: Key) -> KeyEvent {
  KeyEvent {
    key,
    text: None,
    modifiers: Modifiers::default(),
    repeat: false,
  }
}

fn walls(count: usize) -> Vec<PathBuf> {
  (0..count)
    .map(|index| PathBuf::from(format!("/walls/{index}.png")))
    .collect()
}

/// What the picker reported, in order.
type Log = Rc<RefCell<Vec<String>>>;

/// A 1000 by 600 picker over four pictures with `style`, logging its
/// choices and closes.
fn picker(
  h: &mut Harness,
  style: WallPickerStyle,
) -> (Window, crabshell_reactive::Signal<usize>, Log) {
  let log = Log::default();
  let selected = h.cx.signal(0);
  let (applied, closed) = (log.clone(), log.clone());
  let panel = WallPicker::new(&Output::new("DP-1"), walls(4))
    .style(style)
    .selected(selected)
    .on_apply(move |_, index| applied.borrow_mut().push(format!("apply {index}")))
    .on_close(move |_| closed.borrow_mut().push("close".into()))
    .window(&h.cx);
  let window = h.window(panel, 1000.0, 600.0);
  window.keyboard_enter();
  (window, selected, log)
}

/// Card `index`'s laid-out rectangle. Cards are drawn farthest first, so
/// they are found by where they sit, left to right.
fn card(window: &Window, index: usize) -> Rect {
  let mut rects: Vec<Rect> = node_at(window.view().root(), &[0, 0])
    .children()
    .map(|card| card.rect())
    .collect();
  rects.sort_by(|a, b| a.x.total_cmp(&b.x));
  rects[index]
}

fn click(window: &Window, at: Point) {
  window.pointer_motion(at);
  window.pointer_button_at(PointerButton::Left, true, 1000);
  window.pointer_button_at(PointerButton::Left, false, 1050);
}

#[test]
fn cards_widen_by_how_near_the_focus_they_are_and_meet_edge_to_edge() {
  // Card 0 focused: 300 wide and centered; the rest 100 wide, each
  // starting where the one before ends less the slant.
  assert_eq!(SMALL.place(0, 0.0), (-150.0, 300.0, 1.0));
  assert_eq!(SMALL.place(1, 0.0), (110.0, 100.0, 0.0));
  assert_eq!(SMALL.place(2, 0.0), (170.0, 100.0, 0.0));
  // Halfway to card 1, both are 200 wide and their shared edge sits in
  // the middle of the row.
  let (left0, width0, near0) = SMALL.place(0, 0.5);
  let (left1, width1, near1) = SMALL.place(1, 0.5);
  assert_eq!((width0, width1, near0, near1), (200.0, 200.0, 0.5, 0.5));
  assert_eq!(left1, left0 + width0 - SMALL.slant);
  assert_eq!((left0 + left1 + width1) / 2.0, 0.0, "the pair is centered");
}

#[test]
fn the_cards_are_laid_out_around_the_middle_and_cut_slanted() {
  let mut h = Harness::new();
  let (window, _, _) = picker(&mut h, SMALL);
  assert_eq!(card(&window, 0), Rect::new(350.0, 200.0, 300.0, 200.0));
  assert_eq!(card(&window, 1), Rect::new(610.0, 200.0, 100.0, 200.0));
  let cut = node_at(window.view().root(), &[0, 0])
    .children()
    .find(|card| card.rect() == Rect::new(610.0, 200.0, 100.0, 200.0))
    .and_then(|card| card.mask_region().map(crate::Region::shape));
  assert_eq!(
    cut,
    Some(RegionShape::Quad([
      [40.0, 0.0],
      [100.0, 0.0],
      [60.0, 200.0],
      [0.0, 200.0]
    ]))
  );
}

#[test]
fn the_arrows_move_the_focus_and_stop_at_the_ends() {
  let mut h = Harness::new();
  let (window, selected, log) = picker(&mut h, SMALL);
  window.key(&press(Key::Right));
  assert_eq!(selected.get_untracked(), 1);
  h.frame(&window);
  assert_eq!(card(&window, 1).width, 300.0, "card 1 opened");
  assert_eq!(card(&window, 1).x, 350.0, "and slid to the middle");
  for _ in 0..5 {
    window.key(&press(Key::Right));
  }
  assert_eq!(selected.get_untracked(), 3, "stopped at the last");
  window.key(&press(Key::Left));
  assert_eq!(selected.get_untracked(), 2);
  // h and l aren't bound by default.
  window.key(&press(Key::Character('l')));
  assert_eq!(selected.get_untracked(), 2);
  window.key(&press(Key::Enter));
  window.key(&press(Key::Escape));
  assert_eq!(*log.borrow(), ["apply 2", "close"]);
}

#[test]
fn bound_keys_replace_the_arrows_and_wrapping_goes_round() {
  let mut h = Harness::new();
  let style = WallPickerStyle {
    wrap: true,
    keys: WallPickerKeys {
      previous: &[Key::Character('h')],
      next: &[Key::Character('l')],
      ..WallPickerKeys::DEFAULT
    },
    ..SMALL
  };
  let (window, selected, _) = picker(&mut h, style);
  window.key(&press(Key::Right));
  assert_eq!(selected.get_untracked(), 0, "the arrows are unbound");
  window.key(&press(Key::Character('h')));
  assert_eq!(selected.get_untracked(), 3, "went round to the last");
  window.key(&press(Key::Character('l')));
  assert_eq!(selected.get_untracked(), 0);
}

#[test]
fn the_wheel_moves_only_when_turned_on() {
  let mut h = Harness::new();
  let (window, selected, _) = picker(&mut h, SMALL);
  window.pointer_motion(Point::new(500.0, 300.0));
  window.pointer_scroll_at(wheel(120), 100);
  assert_eq!(selected.get_untracked(), 0, "off by default");

  let mut h = Harness::new();
  let (window, selected, _) = picker(
    &mut h,
    WallPickerStyle {
      wheel: true,
      ..SMALL
    },
  );
  window.pointer_motion(Point::new(500.0, 300.0));
  window.pointer_scroll_at(wheel(120), 100);
  assert_eq!(selected.get_untracked(), 1, "down moves right");
  window.pointer_scroll_at(wheel(-120), 200);
  assert_eq!(selected.get_untracked(), 0);
}

#[test]
fn a_click_chooses_the_card_drawn_under_it_even_in_a_neighbors_box() {
  let mut h = Harness::new();
  let (window, selected, log) = picker(&mut h, SMALL);
  // 645, 395 is inside card 0's box, which is on top, but past its
  // slanted right edge, where card 1 is drawn.
  click(&window, Point::new(645.0, 395.0));
  assert_eq!(*log.borrow(), ["apply 1"]);
  assert_eq!(selected.get_untracked(), 1);
  // Over the backdrop, a click does nothing.
  click(&window, Point::new(500.0, 50.0));
  assert_eq!(log.borrow().len(), 1);

  let mut h = Harness::new();
  let (window, _, log) = picker(
    &mut h,
    WallPickerStyle {
      click: false,
      ..SMALL
    },
  );
  click(&window, Point::new(500.0, 300.0));
  assert!(log.borrow().is_empty(), "clicks turned off");
}

#[test]
fn the_focus_slides_with_the_scroll_transition() {
  let mut h = Harness::new();
  let style = WallPickerStyle {
    scroll: Transition::new(100),
    ..SMALL
  };
  let (window, _, _) = picker(&mut h, style);
  assert_eq!(
    card(&window, 0).width,
    300.0,
    "opens on the focus without sliding"
  );
  window.key(&press(Key::Right));
  h.frame(&window);
  let start = Instant::now();
  advance_animations(start);
  advance_animations(start + Duration::from_millis(50));
  h.frame(&window);
  let width = card(&window, 1).width;
  assert!(100.0 < width && width < 300.0, "halfway open: {width}");
  advance_animations(start + Duration::from_millis(200));
  h.frame(&window);
  assert_eq!(card(&window, 1).width, 300.0);
}

#[test]
fn a_panicking_apply_is_logged_and_disabled_and_the_keys_still_move() {
  let mut h = Harness::new();
  let selected = h.cx.signal(0);
  let panel = WallPicker::new(&Output::new("DP-1"), walls(3))
    .style(SMALL)
    .selected(selected)
    .on_apply(|_, _| panic!("apply failure"))
    .window(&h.cx);
  let window = h.window(panel, 1000.0, 600.0);
  window.keyboard_enter();
  let logs = capture_logs(|| {
    window.key(&press(Key::Enter));
  });
  assert!(
    logs.contains("handler PanelWindow[DP-1].on_apply panicked and is disabled"),
    "{logs}"
  );
  window.key(&press(Key::Right));
  assert_eq!(selected.get_untracked(), 1, "the picker still moves");
}

/// A picker whose style and images come from bindings that panic while
/// `failing` is set, with a close counter.
fn failing_picker(
  h: &mut Harness,
) -> (
  Window,
  crabshell_reactive::Signal<usize>,
  crabshell_reactive::Signal<bool>,
  Log,
) {
  let failing = h.cx.signal(false);
  let selected = h.cx.signal(0);
  let log = Log::default();
  let closed = log.clone();
  let panel = WallPicker::new(&Output::new("DP-1"), move || {
    assert!(!failing.get(), "images failure");
    walls(3)
  })
  .style(move || {
    assert!(!failing.get(), "style failure");
    SMALL
  })
  .selected(selected)
  .on_close(move |_| closed.borrow_mut().push("close".into()))
  .window(&h.cx);
  let window = h.window(panel, 1000.0, 600.0);
  window.keyboard_enter();
  (window, selected, failing, log)
}

#[test]
fn a_panicking_style_or_images_is_logged_and_the_picker_keeps_working() {
  let mut h = Harness::new();
  let (window, selected, failing, log) = failing_picker(&mut h);
  let logs = capture_logs(|| {
    failing.set(true);
    h.frame(&window);
    failing.set(false);
    h.frame(&window);
  });
  for name in ["style", "images"] {
    assert!(
      logs.contains(&format!(
        "memo PanelWindow[DP-1].{name} panicked and is disabled"
      )),
      "{logs}"
    );
  }
  // The last style and pictures stay: the keys move, slide and close.
  window.key(&press(Key::Right));
  assert_eq!(selected.get_untracked(), 1);
  h.frame(&window);
  assert_eq!(card(&window, 1), Rect::new(350.0, 200.0, 300.0, 200.0));
  window.key(&press(Key::Escape));
  assert_eq!(*log.borrow(), ["close"]);
}

#[test]
fn a_click_where_cards_overlap_chooses_the_one_drawn_on_top() {
  let mut h = Harness::new();
  // 40 pixels of overlap: card 1 reaches over card 0's right side, and
  // card 2, focused, over card 1's.
  let (window, selected, log) = picker(
    &mut h,
    WallPickerStyle {
      gap: -40.0,
      ..SMALL
    },
  );
  selected.set(2);
  h.frame(&window);
  let (one, two) = (card(&window, 1), card(&window, 2));
  assert!(two.x < one.right(), "they overlap: {one:?} {two:?}");
  // Near card 2's left edge at the top, inside card 1's shape too.
  click(&window, Point::new(two.x + 45.0, one.y + 2.0));
  assert_eq!(*log.borrow(), ["apply 2"]);
}

#[test]
fn holding_enter_or_escape_acts_once() {
  let mut h = Harness::new();
  let (window, _, log) = picker(&mut h, SMALL);
  let held = |key| KeyEvent {
    repeat: true,
    ..press(key)
  };
  window.key(&press(Key::Enter));
  window.key(&held(Key::Enter));
  window.key(&press(Key::Escape));
  window.key(&held(Key::Escape));
  assert_eq!(*log.borrow(), ["apply 0", "close"]);
}

/// A picker with `SMALL`'s cards that opens and closes over 100 ms with
/// a full bloom, open while `open` is set.
fn blooming(
  h: &mut Harness,
  open: crabshell_reactive::Signal<bool>,
  shown: crabshell_reactive::Signal<bool>,
) -> Window {
  let style = WallPickerStyle {
    open: Transition::new(100),
    close: Transition::new(100),
    bloom: 1.0,
    ..SMALL
  };
  let panel = WallPicker::new(&Output::new("DP-1"), walls(3))
    .style(style)
    .open(move || open.get())
    .shown(shown)
    .window(&h.cx);
  let window = h.window(panel, 1000.0, 600.0);
  window.keyboard_enter();
  window
}

fn opacity(window: &Window, index: usize) -> Option<f32> {
  let rect = card(window, index);
  node_at(window.view().root(), &[0, 0])
    .children()
    .find(|card| card.rect() == rect)
    .and_then(|card| card.style().opacity)
}

#[test]
fn it_blooms_in_from_the_middle_and_fades_its_backdrop() {
  let mut h = Harness::new();
  let (open, shown) = (h.cx.signal(true), h.cx.signal(false));
  let window = blooming(&mut h, open, shown);
  assert!(shown.get_untracked(), "shown once made");
  // Before the clock moves, every card sits at the middle, clear.
  assert_eq!(
    {
      let r = card(&window, 1);
      r.x + r.width / 2.0
    },
    500.0
  );
  assert_eq!(opacity(&window, 1), Some(0.0));
  let start = Instant::now();
  advance_animations(start);
  advance_animations(start + Duration::from_millis(50));
  h.frame(&window);
  let middle = {
    let r = card(&window, 1);
    r.x + r.width / 2.0
  };
  assert!(500.0 < middle && middle < 660.0, "on its way out: {middle}");
  let backdrop = node_at(window.view().root(), &[]).style().background;
  let alpha = backdrop.map_or(0, |color| color.a);
  assert!(0 < alpha && alpha < SMALL.backdrop.a, "fading in: {alpha}");
  advance_animations(start + Duration::from_millis(200));
  h.frame(&window);
  assert_eq!(card(&window, 1), Rect::new(610.0, 200.0, 100.0, 200.0));
  assert_eq!(opacity(&window, 1), None, "no opacity once open");
}

#[test]
fn closing_it_animates_out_then_writes_shown_false() {
  let mut h = Harness::new();
  let (open, shown) = (h.cx.signal(true), h.cx.signal(false));
  let window = blooming(&mut h, open, shown);
  let start = Instant::now();
  advance_animations(start);
  advance_animations(start + Duration::from_millis(200));
  h.frame(&window);

  open.set(false);
  h.frame(&window);
  let surface = window.surface();
  assert_eq!(
    surface.mask,
    Some(crate::Region::empty()),
    "clicks go through"
  );
  assert_eq!(surface.keyboard_focus, crate::KeyboardFocus::None);
  let later = start + Duration::from_millis(300);
  advance_animations(later);
  advance_animations(later + Duration::from_millis(50));
  h.frame(&window);
  assert!(shown.get_untracked(), "still animating out");
  advance_animations(later + Duration::from_millis(200));
  h.frame(&window);
  assert!(!shown.get_untracked(), "gone once it has animated out");
}

#[test]
fn closing_it_takes_no_keys() {
  let mut h = Harness::new();
  let open = h.cx.signal(true);
  let selected = h.cx.signal(0);
  let panel = WallPicker::new(&Output::new("DP-1"), walls(3))
    .style(SMALL)
    .open(move || open.get())
    .selected(selected)
    .window(&h.cx);
  let window = h.window(panel, 1000.0, 600.0);
  window.keyboard_enter();
  open.set(false);
  h.frame(&window);
  window.key(&press(Key::Right));
  assert_eq!(selected.get_untracked(), 0);
}

#[test]
fn reopening_while_it_closes_brings_it_back_without_dropping_it() {
  let mut h = Harness::new();
  let (open, shown) = (h.cx.signal(true), h.cx.signal(false));
  let window = blooming(&mut h, open, shown);
  let start = Instant::now();
  advance_animations(start);
  advance_animations(start + Duration::from_millis(200));
  h.frame(&window);
  open.set(false);
  h.frame(&window);
  let later = start + Duration::from_millis(300);
  advance_animations(later);
  advance_animations(later + Duration::from_millis(50));
  h.frame(&window);
  open.set(true);
  h.frame(&window);
  advance_animations(later + Duration::from_millis(300));
  h.frame(&window);
  assert!(shown.get_untracked(), "never written false");
  assert_eq!(card(&window, 1), Rect::new(610.0, 200.0, 100.0, 200.0));
  assert_eq!(
    window.surface().keyboard_focus,
    crate::KeyboardFocus::Exclusive
  );
}

#[test]
fn made_closed_it_shows_nothing_and_writes_shown_false() {
  let mut h = Harness::new();
  let (open, shown) = (h.cx.signal(false), h.cx.signal(false));
  let window = blooming(&mut h, open, shown);
  assert!(!shown.get_untracked());
  assert_eq!(window.surface().keyboard_focus, crate::KeyboardFocus::None);
}

#[test]
fn a_panicking_open_binding_is_logged_and_counts_as_closed() {
  let mut h = Harness::new();
  let shown = h.cx.signal(false);
  let logs = capture_logs(|| {
    let panel = WallPicker::new(&Output::new("DP-1"), walls(2))
      .style(SMALL)
      .open(|| -> bool { panic!("open failure") })
      .shown(shown)
      .window(&h.cx);
    let window = h.window(panel, 1000.0, 600.0);
    h.frame(&window);
    assert_eq!(window.surface().keyboard_focus, crate::KeyboardFocus::None);
  });
  assert!(
    logs.contains("memo PanelWindow[DP-1].open panicked and is disabled"),
    "{logs}"
  );
  assert!(!shown.get_untracked(), "so its window can go");
}

#[test]
fn off_screen_cards_are_not_mounted_and_unfocused_cards_hold_narrow_pictures() {
  let mut h = Harness::new();
  let selected = h.cx.signal(0);
  let panel = WallPicker::new(&Output::new("DP-1"), walls(60))
    .style(SMALL)
    .selected(selected)
    .window(&h.cx);
  let window = h.window(panel, 1000.0, 600.0);
  let widths: Vec<(f32, f32)> = {
    let view = window.view();
    node_at(view.root(), &[0, 0])
      .children()
      .map(|card| {
        let picture = card.children().next().expect("picture");
        (card.rect().width, picture.rect().width)
      })
      .collect()
  };
  assert!(
    widths.len() < 20,
    "only cards near the 1000 px window are mounted, got {}",
    widths.len()
  );
  // Focused card 0 (300 px wide) holds a 300 px picture; unfocused cards
  // (100 px wide) hold 100 px pictures instead of 300 px.
  assert!(
    widths
      .iter()
      .any(|&(card_w, pic_w)| card_w == 300.0 && pic_w == 300.0),
    "focused card has focused picture: {widths:?}"
  );
  assert!(
    widths
      .iter()
      .filter(|&&(card_w, _)| card_w == 100.0)
      .all(|&(_, pic_w)| pic_w == 100.0),
    "unfocused cards hold card_width pictures: {widths:?}"
  );

  // Moving to card 30 mounts the cards around 30 and drops the distant ones.
  selected.set(30);
  h.frame(&window);
  let (around_30, centered) = {
    let view = window.view();
    let stage = node_at(view.root(), &[0, 0]);
    let count = stage.children().count();
    let centered = stage
      .children()
      .find(|card| card.rect().width == 300.0)
      .expect("card 30 focused")
      .rect();
    (count, centered)
  };
  assert!(
    around_30 < 25,
    "still only the visible window is mounted: {around_30}"
  );
  assert_eq!(centered, Rect::new(350.0, 200.0, 300.0, 200.0));
}

#[test]
fn each_card_reads_its_picture_from_a_thumbnail_of_its_own_box() {
  let mut h = Harness::new();
  let panel = WallPicker::new(&Output::new("DP-1"), walls(5))
    .style(SMALL)
    .window(&h.cx);
  let window = h.window(panel, 1000.0, 600.0);
  let thumbnails: Vec<(f32, Option<(u32, u32)>)> = {
    let view = window.view();
    node_at(view.root(), &[0, 0])
      .children()
      .map(|card| {
        let picture = card.children().next().expect("picture");
        match picture.content() {
          Content::Image(image) => (picture.rect().width, image.filters.thumbnail),
          _ => panic!("a card's first child is its picture"),
        }
      })
      .collect()
  };
  assert_eq!(thumbnails.len(), 5);
  for (width, thumbnail) in thumbnails {
    assert_eq!(thumbnail, Some((width as u32, 200)), "{width}");
  }
}
