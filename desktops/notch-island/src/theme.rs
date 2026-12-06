//! One black island on a bright sky. Apple's dark-mode system colors, Inter
//! for text and Phosphor's filled symbols for glyphs.

use crabshell::prelude::*;

pub const BLACK: Color = Color::hex("#000000");
pub const TEXT: Color = Color::hex("#f5f5f7");
pub const TEXT2: Color = Color::rgba(235, 235, 245, 153);
pub const TEXT3: Color = Color::rgba(235, 235, 245, 82);
pub const FILL: Color = Color::rgba(255, 255, 255, 20);
pub const FILL2: Color = Color::rgba(255, 255, 255, 36);
pub const FILL3: Color = Color::rgba(255, 255, 255, 56);
pub const BLUE: Color = Color::hex("#0a84ff");
pub const ORANGE: Color = Color::hex("#ff9f0a");
pub const RED: Color = Color::hex("#ff453a");
pub const INDIGO: Color = Color::hex("#5e5ce6");

pub const SANS: &str = "Inter";
pub const SYMBOLS: &str = "Phosphor-Fill";
pub const SYMBOLS_LINE: &str = "Phosphor-Bold";

const TNUM: &[FontFeature] = &[FontFeature::TABULAR_NUMBERS];

pub const fn text(size: f32, weight: u16) -> Font {
  Font::new(SANS, size).weight(weight)
}
/// Digits that keep their width, for clocks, times and percentages.
pub const fn digits(size: f32, weight: u16) -> Font {
  Font::new(SANS, size).weight(weight).features(TNUM)
}
/// Inter's display cut with tighter tracking, for large numbers.
pub const fn display(size: f32, weight: u16) -> Font {
  Font::new(SANS, size)
    .weight(weight)
    .features(TNUM)
    .letter_spacing(-0.03 * size)
}

pub const ROOT: Style = Style::new().color(TEXT).font(text(13.0, 400));
pub const TITLE: Style = Style::new().color(TEXT).font(text(15.0, 600));
pub const BODY: Style = Style::new().color(TEXT).font(text(13.0, 500));
pub const SECONDARY: Style = Style::new().color(TEXT2).font(text(12.0, 500));
pub const CAPTION: Style = Style::new().color(TEXT2).font(text(11.0, 500));

/// A tile in the island: a lighter black with continuous corners.
pub const TILE: Style = Style::new()
  .background(FILL)
  .radius(13.0)
  .transition(Transition::new(120))
  .transition_out(Transition::new(260));
pub const TILE_HOVER: Style = Style::new().background(FILL2);
pub const TILE_PRESSED: Style = Style::new().background(FILL3);

/// Reads `NOTCH_ISLAND_SLOWMO=20` to play the island's motion 20 times
/// slower, for frame-by-frame checks.
pub fn slowmo(cx: &Cx) {
  if let Some(f) = std::env::var("NOTCH_ISLAND_SLOWMO")
    .ok()
    .and_then(|v| v.parse::<f32>().ok())
  {
    cx.set_animation_speed(1.0 / f.clamp(1.0, 100.0));
  }
}

/// The island's spring: quick, with a small bounce at the end.
pub fn spring() -> Spring {
  Spring::new(420.0, 0.78)
}
pub fn fade_in() -> Transition {
  Transition::new(220).delay(70).easing(Easing::OutCubic)
}
pub fn fade_out() -> Transition {
  Transition::new(90).easing(Easing::OutQuad)
}
pub fn slide() -> Transition {
  Transition::new(320).easing(Easing::Bezier(0.2, 0.0, 0.0, 1.0))
}

/// A filled Phosphor symbol, by its name such as `bell-fill`, at `size` pixels.
pub fn symbol(name: &'static str, size: f32) -> Text {
  Text::glyph(name).style(Style::new().font(Font::new(SYMBOLS, size)))
}

/// A bold Phosphor symbol, by its name such as `check-bold`, at `size` pixels,
/// for lighter marks such as the search glass.
pub fn line_symbol(name: &'static str, size: f32) -> Text {
  Text::glyph(name).style(Style::new().font(Font::new(SYMBOLS_LINE, size)))
}
