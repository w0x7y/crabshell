//! Black, white dots, one red.

use crabshell::prelude::*;

pub const BLACK: Color = Color::hex("#000000");
pub const CARD: Color = Color::hex("#0e0e0e");
pub const RAISED: Color = Color::hex("#1a1a1a");
pub const LINE: Color = Color::hex("#2a2a2a");
pub const FAINT: Color = Color::hex("#4a4a4a");
pub const MUTED: Color = Color::hex("#8c8c8c");
pub const INK: Color = Color::hex("#f2f2f2");
pub const RED: Color = Color::hex("#d71921");

pub const DOTO: &str = "Doto";
pub const SANS: &str = "Space Grotesk";
pub const MONO: &str = "Space Mono";

/// Doto with fully round dots, as Nothing draws its numerals.
const ROUND: &[FontAxis] = &[FontAxis::new(*b"ROND", 100.0)];

pub const fn doto(size: f32) -> Font {
  Font::new(DOTO, size).weight(900).axes(ROUND)
}
pub const fn sans(size: f32) -> Font {
  Font::new(SANS, size)
}
pub const fn light(size: f32) -> Font {
  Font::new(SANS, size).weight(300)
}
pub const fn medium(size: f32) -> Font {
  Font::new(SANS, size).weight(500)
}
/// Small spaced capitals, the label voice of every card.
pub const fn caps(size: f32, spacing: f32) -> Font {
  Font::new(MONO, size).letter_spacing(spacing)
}

pub const ROOT: Style = Style::new().color(INK).font(sans(15.0));
pub const LABEL: Style = Style::new().font(caps(12.0, 2.4)).color(MUTED);

/// Panels land softly and leave quickly.
pub const OPEN: Transition = Transition::new(460).easing(Easing::Bezier(0.16, 1.0, 0.3, 1.0));
pub const CLOSE: Transition = Transition::new(220).easing(Easing::Bezier(0.4, 0.0, 1.0, 1.0));
pub const SWEEP: Transition = Transition::new(1100).easing(Easing::OutCubic);
pub const FADE: Transition = Transition::new(160);

pub fn icon(name: &'static str, size: u32, tint: Color) -> Icon {
  Icon::new(name).size(size).tint(tint)
}

pub fn named(name: &str) -> IconSource {
  IconSource::Name(name.into())
}
