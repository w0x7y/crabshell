//! [`Font`], variable axes, OpenType features, hinting, subpixel order, and
//! runtime font family interning.

use std::collections::HashSet;
use std::sync::{LazyLock, Mutex};

/// The most distinct runtime font family names [`Font::named`] interns
/// before falling back to `"sans-serif"`.
const MAX_INTERNED_FAMILIES: usize = 128;

/// The longest runtime font family name [`Font::named`] accepts, in bytes.
const MAX_FAMILY_BYTES: usize = 256;

/// Interns runtime font family names up to a fixed cap so hot-reloading a
/// theme file never grows leaked memory while keeping [`Font`] `Copy`.
pub(crate) struct FontInterner {
  entries: HashSet<&'static str>,
  cap: usize,
  warned_cap: bool,
}

impl FontInterner {
  pub(crate) fn new(cap: usize) -> FontInterner {
    FontInterner {
      entries: HashSet::new(),
      cap,
      warned_cap: false,
    }
  }

  pub(crate) fn intern(&mut self, family: &str) -> &'static str {
    let trimmed = family.trim();
    if trimmed.is_empty()
      || trimmed.len() > MAX_FAMILY_BYTES
      || trimmed.bytes().any(|b| b < 0x20 || b == 0x7f)
    {
      return Font::DEFAULT.family;
    }
    if let Some(&existing) = self.entries.get(trimmed) {
      return existing;
    }
    if self.entries.len() >= self.cap {
      if !self.warned_cap {
        self.warned_cap = true;
        tracing::warn!(
          cap = self.cap,
          "Font::named reached its family cap; falling back to sans-serif"
        );
      }
      return Font::DEFAULT.family;
    }
    // Bounded by `cap * MAX_FAMILY_BYTES` across the whole process.
    let leaked: &'static str = Box::leak(trimmed.to_owned().into_boxed_str());
    self.entries.insert(leaked);
    leaked
  }
}

static FONT_FAMILIES: LazyLock<Mutex<FontInterner>> =
  LazyLock::new(|| Mutex::new(FontInterner::new(MAX_INTERNED_FAMILIES)));

/// How glyph positions and stems snap to the pixel grid.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
#[non_exhaustive]
pub enum TextHinting {
  /// Unhinted glyph layout (default). Smooth across fractional scales and
  /// animations.
  #[default]
  None,
  /// Snaps horizontal glyph positions and advances to whole pixels (and
  /// enables stem hinting on the GPU backend) for sharper text on 1x
  /// screens.
  Normal,
}

/// Subpixel antialiasing layout for text rendered on the CPU at 1x scale on
/// opaque backgrounds.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
#[non_exhaustive]
pub enum SubpixelOrder {
  /// Grayscale coverage masks (default). Works on any background and scale.
  #[default]
  None,
  /// Follows each output's `wl_output` subpixel geometry and rotation.
  Auto,
  /// Horizontal red-green-blue LCD subpixels.
  Rgb,
  /// Horizontal blue-green-red LCD subpixels.
  Bgr,
}

/// A font: family, size, weight, slant, letter spacing and OpenType
/// features.
///
/// The family is resolved through fontconfig, so generic names such as
/// `"sans-serif"` and `"monospace"` work too.
///
/// ```
/// use crabshell_ui::{Font, FontFeature};
///
/// const CLOCK: Font = Font::new("sans-serif", 13.0).features(&[FontFeature::TABULAR_NUMBERS]);
/// const NOTE: Font = Font::new("sans-serif", 11.0).italic().letter_spacing(0.5);
/// ```
#[derive(Clone, Copy, Debug, PartialEq)]
#[non_exhaustive]
pub struct Font {
  /// The family name, such as `"Inter"` or `"sans-serif"`.
  pub family: &'static str,
  /// The size in logical pixels.
  pub size: f32,
  /// The weight, from 100 (thin) through 400 (regular) and 700 (bold) to
  /// 900 (black).
  pub weight: u16,
  /// Whether the italic face is asked for.
  pub italic: bool,
  /// Extra logical pixels after each glyph, at least minus half the
  /// size; a number that isn't finite counts as 0.
  pub letter_spacing: f32,
  /// OpenType features turned on or off, in order.
  pub features: &'static [FontFeature],
  /// Variable OpenType axis settings, using the face's defaults when empty.
  pub axes: &'static [FontAxis],
  /// Optional per-font hinting override; `None` inherits the shell's
  /// default from `TextSystem`.
  pub hinting: Option<TextHinting>,
}

impl Font {
  /// The font text uses when no ancestor sets one.
  pub const DEFAULT: Font = Font::new("sans-serif", 13.0);

  /// A regular-weight font of `family` at `size` logical pixels.
  pub const fn new(family: &'static str, size: f32) -> Font {
    Font {
      family,
      size,
      weight: 400,
      italic: false,
      letter_spacing: 0.0,
      features: &[],
      axes: &[],
      hinting: None,
    }
  }

  /// A regular-weight font whose family name comes from runtime data, such
  /// as a JSON theme file watched with `cx.json_file`. Repeated names reuse
  /// one interned slice; empty, control-character, oversized, or over-cap
  /// names fall back to `"sans-serif"`.
  pub fn named(family: &str, size: f32) -> Font {
    let interned = FONT_FAMILIES
      .lock()
      .map(|mut table| table.intern(family))
      .unwrap_or(Font::DEFAULT.family);
    Font::new(interned, size)
  }

  /// The same font with another weight, such as 700 for bold.
  pub const fn weight(self, weight: u16) -> Font {
    Font { weight, ..self }
  }

  /// The same font in italic. A family without an italic face gets the
  /// face fontconfig picks, slanted by the renderer if it is upright.
  pub const fn italic(self) -> Font {
    Font {
      italic: true,
      ..self
    }
  }

  /// The same font with `px` extra logical pixels after each glyph, or
  /// less with a negative number, down to minus half the font size.
  pub const fn letter_spacing(self, px: f32) -> Font {
    Font {
      letter_spacing: px,
      ..self
    }
  }

  /// The same font with these OpenType features, such as
  /// [`FontFeature::TABULAR_NUMBERS`] for digits of one width.
  pub const fn features(self, features: &'static [FontFeature]) -> Font {
    Font { features, ..self }
  }

  /// Sets variable font axes, such as `FontAxis::new(*b"opsz", 24.0)`.
  /// Each face applies the axes it has and clamps them to its own ranges.
  /// The first 32 entries are considered, with the last finite value for
  /// each tag winning. [`Font::weight`] sets `wght`. After 128 distinct
  /// variants in this text system, new variants use default axes.
  pub const fn axes(self, axes: &'static [FontAxis]) -> Font {
    Font { axes, ..self }
  }

  /// The same font with an explicit hinting mode, overriding the shell
  /// default.
  pub const fn hinting(self, hinting: TextHinting) -> Font {
    Font {
      hinting: Some(hinting),
      ..self
    }
  }
}

/// A variable font axis's four-byte OpenType tag and design-space value.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct FontAxis {
  /// The four bytes of the axis tag, such as `*b"opsz"` for optical size.
  pub tag: [u8; 4],
  /// The value in the font axis's own units.
  pub value: f32,
}

impl FontAxis {
  /// An axis at `value`, in the font axis's own units.
  pub const fn new(tag: [u8; 4], value: f32) -> FontAxis {
    FontAxis { tag, value }
  }
}

/// An OpenType feature: a four-letter tag and its value, 0 for off and
/// 1 for on, or which alternate for features that have several.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct FontFeature {
  /// The tag, such as `*b"tnum"`.
  pub tag: [u8; 4],
  /// The value.
  pub value: u32,
}

impl FontFeature {
  /// Digits of one width, so a clock's width holds still (`tnum`).
  pub const TABULAR_NUMBERS: FontFeature = FontFeature::new(*b"tnum", 1);
  /// No standard ligatures such as "fi" (`liga` off).
  pub const NO_LIGATURES: FontFeature = FontFeature::new(*b"liga", 0);
  /// Lowercase letters as small capitals (`smcp`).
  pub const SMALL_CAPS: FontFeature = FontFeature::new(*b"smcp", 1);
  /// A zero with a slash or dot (`zero`).
  pub const SLASHED_ZERO: FontFeature = FontFeature::new(*b"zero", 1);

  /// The feature `tag` set to `value`.
  pub const fn new(tag: [u8; 4], value: u32) -> FontFeature {
    FontFeature { tag, value }
  }
}

/// Where each line of text sits in the text's content box. Text one line
/// long and sized to itself looks the same whichever is set.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum TextAlign {
  /// At the start: the left for left-to-right text. The default.
  #[default]
  Start,
  /// In the middle.
  Center,
  /// At the end: the right for left-to-right text.
  End,
  /// Stretched to both edges by widening the spaces, except a
  /// paragraph's last line, which sits at the start.
  Justify,
}
