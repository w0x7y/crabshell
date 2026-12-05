//! `IconSource::pixels`: pixel art from rows of characters, parsed once.

use std::rc::Rc;

use super::capture_logs;
use crate::{Color, IconSource};

const RED: Color = Color::rgb(255, 0, 0);
const HALF: Color = Color::rgba(0, 0, 255, 128);
const PALETTE: &[(char, Color)] = &[('r', RED), ('b', HALF)];
const ART: &[&str] = &["r.b", "br"];

fn pixels(source: &IconSource) -> &crate::IconPixels {
  match source {
    IconSource::Pixels(pixels) => pixels,
    other => panic!("not pixels: {other:?}"),
  }
}

#[test]
fn rows_become_argb_pixels_with_clear_gaps() {
  let source = IconSource::pixels(ART, PALETTE);
  let art = pixels(&source);
  assert_eq!((art.width, art.height), (3, 2));
  assert!(art.pixel_art);
  #[rustfmt::skip]
  let expected: [u8; 24] = [
    255, 255, 0, 0,   0, 0, 0, 0,   128, 0, 0, 255,
    128, 0, 0, 255,   255, 255, 0, 0,   0, 0, 0, 0,
  ];
  assert_eq!(&*art.data, &expected[..], "a short row is padded clear");
}

#[test]
fn the_same_rows_and_palette_parse_once() {
  let first = IconSource::pixels(ART, PALETTE);
  let again = IconSource::pixels(ART, PALETTE);
  assert!(Rc::ptr_eq(&pixels(&first).data, &pixels(&again).data));
  let other: &[(char, Color)] = &[('r', HALF)];
  let recolored = IconSource::pixels(ART, other);
  assert!(!Rc::ptr_eq(&pixels(&first).data, &pixels(&recolored).data));
}

#[test]
fn an_unknown_character_is_clear_and_logged() {
  const ODD: &[&str] = &["rx"];
  let mut source = None;
  let logs = capture_logs(|| source = Some(IconSource::pixels(ODD, PALETTE)));
  assert!(logs.contains("'x'"), "{logs}");
  assert_eq!(&pixels(&source.unwrap()).data[4..], &[0, 0, 0, 0]);
}

#[test]
fn art_past_the_cap_is_refused_and_draws_nothing() {
  let wide: &'static str = Box::leak("r".repeat(300).into_boxed_str());
  let rows: &'static [&'static str] = Box::leak(vec![wide].into_boxed_slice());
  let mut source = None;
  let logs = capture_logs(|| source = Some(IconSource::pixels(rows, PALETTE)));
  assert!(logs.contains("256"), "{logs}");
  let art = pixels(source.as_ref().unwrap());
  assert_eq!((art.width, art.height, art.data.len()), (0, 0, 0));
}
