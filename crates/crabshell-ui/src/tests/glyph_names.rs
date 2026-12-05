//! `Text::glyph`: a character looked up by its glyph's name in the
//! text's font, so a config names an icon font's icons instead of typing
//! code points.

use super::{Harness, capture_logs, node_at};
use crate::text::{Fonts, TextNode, ligature_char};
use crate::{Content, Font, Style, Text};

/// Release DejaVu names its glyphs in its `post` table.
const DEJAVU: Font = Font::new("DejaVu Sans", 20.0);

/// A 1 KB icon font made with fontTools for these tests, as Phosphor's
/// fonts are made: blank letters, no glyph names, and three icons on
/// U+E000 to U+E002 that `liga` spells `speaker-high`, `bell-fill` (in an
/// extension lookup) and `house`.
const LIGATURES: &[u8] = include_bytes!("ligatures.ttf");
const ICONS: Font = Font::new("Ligature Test", 20.0);

/// Fonts holding `bytes`, bundled as `cx.add_font` bundles them.
fn bundled(bytes: &'static [u8]) -> Fonts {
  let mut text = Fonts::new();
  text.add(bytes);
  text
}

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
fn a_name_an_icon_font_spells_with_hyphens_shows_its_icon() {
  let mut text = bundled(LIGATURES);
  let logs = capture_logs(|| {
    assert_eq!(shown("speaker-high", ICONS, &mut text), "\u{e000}");
    assert_eq!(shown("bell-fill", ICONS, &mut text), "\u{e001}");
    assert_eq!(shown("house", ICONS, &mut text), "\u{e002}");
  });
  assert!(!logs.contains("no glyph has this name"), "{logs}");
}

#[test]
fn only_a_whole_ligature_names_an_icon() {
  let mut text = bundled(LIGATURES);
  for name in ["speaker", "speaker-highs", "bell-", "fill"] {
    assert_eq!(shown(name, ICONS, &mut text), name);
  }
}

#[test]
fn a_broken_ligature_table_is_skipped() {
  // The GSUB table past its version, every byte 0xFF: every offset in it
  // points past the end.
  let mut bytes = LIGATURES.to_vec();
  let tables = usize::from(u16::from_be_bytes([bytes[4], bytes[5]]));
  let record = (0..tables)
    .map(|i| 12 + 16 * i)
    .find(|at| &bytes[*at..*at + 4] == b"GSUB")
    .expect("the test font has a GSUB table");
  let word = |at: usize| u32::from_be_bytes(bytes[at..at + 4].try_into().unwrap()) as usize;
  let (start, len) = (word(record + 8), word(record + 12));
  bytes[start + 4..start + len].fill(0xFF);
  let mut text = bundled(Box::leak(bytes.into_boxed_slice()));
  assert_eq!(shown("speaker-high", ICONS, &mut text), "speaker-high");
}

#[test]
fn a_ligature_search_past_its_budget_gives_up() {
  // `speaker-high` is the first ligature of the first subtable: two reads.
  assert_eq!(
    ligature_char(LIGATURES, 0, "speaker-high", 2),
    Some('\u{e000}')
  );
  assert_eq!(ligature_char(LIGATURES, 0, "speaker-high", 1), None);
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
