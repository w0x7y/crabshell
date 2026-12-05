//! `Text::trim`: a text's box cut to what its glyphs draw, or from the
//! capital height to the baseline, as CSS's `text-box-trim`.

use taffy::{AvailableSpace, Size};

use super::{Harness, capture_logs};
use crate::text::{Fonts, TextNode};
use crate::{Align, Font, Rect, Row, Style, Text, Trim};

const DEJAVU: Font = Font::new("DejaVu Sans", 40.0);

/// `content` shaped in DejaVu Sans at 40 with `trim`, laid out at its own
/// size in a box at 10, 20.
fn trimmed(content: &str, trim: Trim, text: &mut Fonts) -> (TextNode, Size<f32>) {
  let mut node = TextNode::new();
  node.set_content(content.to_owned());
  node.set_trim(trim);
  node.prepare(DEJAVU, text);
  let unknown = Size {
    width: None,
    height: None,
  };
  let max = Size {
    width: AvailableSpace::MaxContent,
    height: AvailableSpace::MaxContent,
  };
  let size = node.measure(text.font_system(), unknown, max);
  node.finish(
    Rect::new(10.0, 20.0, size.width, size.height),
    text.font_system(),
  );
  (node, size)
}

#[test]
fn an_ink_trimmed_text_is_as_large_as_its_ink_and_draws_it_at_its_corner() {
  let mut text = Fonts::new();
  let ink = text.measure("x", DEJAVU).ink;
  let (node, size) = trimmed("x", Trim::Ink, &mut text);
  assert_eq!(size.width, ink.right().ceil() - ink.x.floor());
  assert_eq!(size.height, ink.bottom().ceil() - ink.y.floor());
  assert!(size.height < 30.0, "a line of 48 is cut to {}", size.height);
  // The ink's whole-pixel corner sits on the box's.
  assert_eq!(node.origin.x + ink.x.floor(), 10.0);
  assert_eq!(node.origin.y + ink.y.floor(), 20.0);
}

#[test]
fn a_cap_trimmed_text_runs_from_the_capital_height_to_the_baseline() {
  let mut text = Fonts::new();
  let h = text.measure("H", DEJAVU).ink;
  let (node, size) = trimmed("Hg", Trim::Cap, &mut text);
  // An H stands on the baseline and reaches the capital height; the g's
  // descender hangs below the box.
  assert!((size.height - h.height).abs() <= 1.0, "{size:?} for {h:?}");
  let untrimmed = text.measure("Hg", DEJAVU);
  assert_eq!(size.width, untrimmed.width.ceil());
  let baseline = node.origin.y + node.runs().next().expect("a line").line_y;
  // The baseline sits within the box's last pixel row.
  let bottom = 20.0 + size.height;
  assert!(
    baseline <= bottom && baseline > bottom - 1.0,
    "{baseline} in {bottom}"
  );
}

#[test]
fn untrimmed_text_keeps_its_line_box() {
  let mut text = Fonts::new();
  let (_, size) = trimmed("x", Trim::None, &mut text);
  assert_eq!(size.height, 48.0);
}

#[test]
fn a_trim_set_by_a_binding_changes_the_laid_out_box() {
  let mut h = Harness::new();
  let trim = h.cx.signal(Trim::None);
  let geometry = h.cx.signal(Rect::default());
  let text = Text::new("x")
    .trim(move || trim.get())
    .style(Style::new().font(DEJAVU))
    .geometry(geometry);
  let row = Row::new().align(Align::Start).child(text);
  let window = h.window(h.panel().child(row), 200.0, 100.0);
  assert_eq!(geometry.get_untracked().height, 48.0);
  trim.set(Trim::Ink);
  h.frame(&window);
  assert!(geometry.get_untracked().height < 30.0);
}

#[test]
fn a_panicking_trim_is_logged_with_its_path_and_the_rest_keeps_running() {
  let mut h = Harness::new();
  let boom = h.cx.signal(false);
  let geometry = h.cx.signal(Rect::default());
  let text = Text::new("x")
    .trim(move || {
      if boom.get() {
        panic!("no trim")
      } else {
        Trim::Ink
      }
    })
    .style(Style::new().font(DEJAVU));
  let other = Text::new("y")
    .style(Style::new().font(DEJAVU))
    .geometry(geometry);
  let row = Row::new().align(Align::Start).child(text).child(other);
  let window = h.window(h.panel().child(row), 200.0, 100.0);
  let before = geometry.get_untracked();
  let logs = capture_logs(|| {
    boom.set(true);
    h.frame(&window);
  });
  assert!(
    logs.contains("PanelWindow[DP-1]/Row/Text[0].trim"),
    "{logs}"
  );
  assert_eq!(geometry.get_untracked(), before, "the ink box stays");
}
