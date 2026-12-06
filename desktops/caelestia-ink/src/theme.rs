//! Ink on paper: cream surfaces, near-black ink, a muted cinnabar accent.

use crabshell::prelude::*;

pub const SURFACE: Color = Color::hex("#fcf5f3");
pub const CARD: Color = Color::hex("#f8e7e4");
pub const PILL: Color = Color::hex("#f6e1dc");
pub const HOVER: Color = Color::hex("#f1dcd8");
pub const SELECTED: Color = Color::hex("#ece2df");
pub const DIVIDER: Color = Color::hex("#eadcd8");
pub const INK: Color = Color::hex("#251b1a");
pub const MUTED: Color = Color::hex("#76625f");
pub const FAINT: Color = Color::hex("#b4a4a0");
pub const ACCENT: Color = Color::hex("#8a4136");
pub const ACCENT_DEEP: Color = Color::hex("#5c3431");
pub const BLUSH: Color = Color::hex("#f6cfc8");
pub const TRACK: Color = Color::hex("#f7d9d3");
pub const UMBER: Color = Color::hex("#6e5153");
pub const OLIVE: Color = Color::hex("#7d7341");
pub const ON_ACCENT: Color = Color::hex("#fff8f6");

pub const SANS: &str = "Rubik";
pub const MONO: &str = "Cascadia Code";

pub const fn sans(size: f32) -> Font {
  Font::new(SANS, size)
}
pub const fn medium(size: f32) -> Font {
  Font::new(SANS, size).weight(500)
}
pub const fn mono(size: f32) -> Font {
  Font::new(MONO, size)
}

pub const ROOT: Style = Style::new().color(INK).font(sans(15.0));
pub const CARD_STYLE: Style = Style::new().background(CARD).radius(18.0);
pub const LABEL: Style = Style::new().font(sans(16.0)).color(INK);
pub const CAPTION: Style = Style::new().font(sans(14.0)).color(MUTED);

/// Material's emphasized curves: a long, soft landing in and a quick exit.
pub const OPEN: Transition = Transition::new(420).easing(Easing::Bezier(0.05, 0.7, 0.1, 1.0));
pub const CLOSE: Transition = Transition::new(240).easing(Easing::Bezier(0.3, 0.0, 0.8, 0.15));
pub const MORPH: Transition = Transition::new(360).easing(Easing::Bezier(0.2, 0.0, 0.0, 1.0));
pub const FADE: Transition = Transition::new(140);
/// The workspace indicator's crossfade between workspaces.
pub const SWITCH: Transition = Transition::new(240).easing(Easing::InOutCubic);

/// A peeked menu closes this long after the pointer leaves its drawer and edge:
/// enough to cross a gap between two of its buttons, short enough to feel
/// immediate.
pub const LEAVE: std::time::Duration = std::time::Duration::from_millis(220);

/// A theme icon tinted with ink, at `size` pixels.
pub fn icon(name: &'static str, size: u32, tint: Color) -> Icon {
  Icon::new(name).size(size).tint(tint)
}

/// A theme icon name as a source, for icons that change.
pub fn named(name: &str) -> IconSource {
  IconSource::Name(name.into())
}
