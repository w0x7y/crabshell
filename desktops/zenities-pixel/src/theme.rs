//! Palette and shared styles. Colors are picked from the wallpaper the way the
//! reference's pywal theme picks them: near-black cards, warm tiles, slate teal
//! accents and a castle-plaster peach for text.

use crabshell::prelude::*;

pub const CARD_BG: Color = Color::hex("#0a0b0b");
pub const TILE: Color = Color::hex("#181514");
pub const TILE_HOVER: Color = Color::hex("#24201e");
pub const TRACK_DARK: Color = Color::hex("#383230");

pub const TEXT: Color = Color::hex("#e9ddd0");
pub const TEXT_SOFT: Color = Color::hex("#c9c1b7");
pub const MUTED: Color = Color::hex("#7d756e");
pub const OFF: Color = Color::hex("#57504b");
pub const PEACH: Color = Color::hex("#efd8c6");
pub const TAN: Color = Color::hex("#b0917a");
pub const TEAL: Color = Color::hex("#6a989e");
pub const TEAL_DEEP: Color = Color::hex("#3f7a83");
pub const SAGE: Color = Color::hex("#86a9a6");
pub const MIST: Color = Color::hex("#a7b2ae");
pub const INK: Color = Color::hex("#0c1011");

/// Departure Mono draws one font pixel per 50 units of a 550-unit em, so at
/// 11 px and its multiples every glyph pixel covers whole screen pixels. It
/// is monospaced, so digits already line up.
pub const FAMILY: &str = "Departure Mono";

/// Panels are drawn at 1.6x (0.8x of the original 2x design). Every panel size
/// goes through `px` or `pxf`.
pub const SCALE: f32 = 1.6;

pub const fn px(v: u32) -> u32 {
  (v * 8 + 2) / 5
}

pub const fn pxf(v: f32) -> f32 {
  v * SCALE
}

/// The panels' font.
pub const BODY: Font = Font::new(FAMILY, pxf(11.0));

/// One corner radius for every panel, nearly square as pixel-art windows
/// are; tiles inside take a pixel less.
pub const RADIUS: f32 = pxf(4.0);
pub const TILE_RADIUS: f32 = pxf(3.0);

pub const CARD: Style = Style::new()
  .background(CARD_BG)
  .radius(RADIUS)
  .color(TEXT)
  .font(BODY);
pub const TILE_BOX: Style = Style::new().background(TILE).radius(TILE_RADIUS);
pub const TILE_HOVER_STYLE: Style = Style::new().background(TILE_HOVER);
pub const PLAIN_HOVER: Style = Style::new().background(Color::rgba(0xff, 0xf0, 0xe0, 0x10));

pub const fn ink(color: Color) -> Style {
  Style::new().color(color).font(BODY)
}
