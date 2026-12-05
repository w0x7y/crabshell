//! `Text::glyph`: a character looked up by its glyph's name in the
//! text's font, so a config names an icon font's icons instead of typing
//! code points.

use super::{Harness, capture_logs, node_at};
use crate::text::{Fonts, TextNode};
use crate::{Content, Font, Style, Text};

/// Release DejaVu names its glyphs in its `post` table.
const DEJAVU: Font = Font::new("DejaVu Sans", 20.0);

/// What a glyph text named `name` shows in `font`.
fn shown(name: &str, font: Font, text: &mut Fonts) -> String {
  let mut node = TextNode::new();
  node.set_glyph(Some(name.to_owned()));
  node.prepare(font, text);
  node.content
}

#[test]
fn a_glyph_name_shows_the_character_its_glyph_maps_to() {
  let mut text = Fonts::new();
  assert_eq!(shown("heart", DEJAVU, &mut text), "\u{2665}");
  assert_eq!(shown("summation", DEJAVU, &mut text), "\u{2211}");
}

#[test]
fn a_name_the_font_lacks_is_shaped_as_text_for_its_ligatures_and_logged() {
  let mut text = Fonts::new();
  let mut content = String::new();
  let logs = capture_logs(|| content = shown("no-such-icon", DEJAVU, &mut text));
  // An icon font whose ligatures spell its icons draws one glyph for it.
  assert_eq!(content, "no-such-icon");
  assert!(logs.contains("no-such-icon"), "{logs}");
}

#[test]
fn a_name_past_the_cap_is_not_looked_up() {
  let mut text = Fonts::new();
  let long = "h".repeat(300);
  assert_eq!(shown(&long, DEJAVU, &mut text), long);
  assert!(
    text.glyph_names.is_empty(),
    "a long name is never looked up"
  );
}

#[test]
fn a_glyph_text_follows_its_name() {
  let mut h = Harness::new();
  let name = h.cx.signal(String::from("heart"));
  let text = Text::glyph(move || name.get()).style(Style::new().font(DEJAVU));
  let window = h.window(h.panel().child(text), 100.0, 30.0);
  let content = |window: &crate::Window| {
    let view = window.view();
    match node_at(view.root(), &[0]).content() {
      Content::Text(text) => text.content().to_owned(),
      _ => panic!("no text"),
    }
  };
  assert_eq!(content(&window), "\u{2665}");
  name.set(String::from("spade"));
  h.frame(&window);
  assert_eq!(content(&window), "\u{2660}");
}

#[test]
fn a_panicking_glyph_name_is_logged_with_its_path_and_the_rest_keeps_running() {
  let mut h = Harness::new();
  let boom = h.cx.signal(false);
  let count = h.cx.signal(1);
  let name = Text::glyph(move || match boom.get() {
    true => panic!("no name"),
    false => String::from("heart"),
  })
  .style(Style::new().font(DEJAVU));
  let other = Text::new(move || format!("n is {}", count.get()));
  let row = crate::Row::new().child(name).child(other);
  let window = h.window(h.panel().child(row), 200.0, 30.0);
  let logs = capture_logs(|| {
    boom.set(true);
    h.frame(&window);
  });
  assert!(
    logs.contains("PanelWindow[DP-1]/Row/Text[0].glyph"),
    "{logs}"
  );
  count.set(2);
  h.frame(&window);
  let view = window.view();
  let Content::Text(text) = node_at(view.root(), &[0, 1]).content() else {
    panic!("no text");
  };
  assert_eq!(text.content(), "n is 2", "the rest keeps running");
}
