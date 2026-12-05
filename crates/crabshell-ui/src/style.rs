//! Colors, fonts and [`Style`]. Everything here is `Copy` and built with
//! `const fn`s, so a theme is a set of constants.

use std::collections::HashSet;
use std::fmt;
use std::str::FromStr;
use std::sync::{LazyLock, Mutex};

use serde::de::{self, MapAccess, Visitor};
use serde::{Deserialize, Deserializer, Serialize, Serializer};

use crate::animation::{Animate, Transition};
use crate::geometry::{Affine, Matrix4, Point, Projective, Rect};
use crate::widgets::Align;

/// The most distinct runtime font family names [`Font::named`] interns
/// before falling back to `"sans-serif"`.
const MAX_INTERNED_FAMILIES: usize = 128;

/// The longest runtime font family name [`Font::named`] accepts, in bytes.
const MAX_FAMILY_BYTES: usize = 256;

/// An sRGB color with straight (not premultiplied) alpha.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct Color {
  /// Red, 0 to 255.
  pub r: u8,
  /// Green, 0 to 255.
  pub g: u8,
  /// Blue, 0 to 255.
  pub b: u8,
  /// Alpha: 0 is transparent, 255 is opaque.
  pub a: u8,
}

impl Color {
  /// An opaque color.
  pub const fn rgb(r: u8, g: u8, b: u8) -> Color {
    Color { r, g, b, a: 255 }
  }

  /// A color with alpha: 0 is transparent, 255 is opaque.
  pub const fn rgba(r: u8, g: u8, b: u8, a: u8) -> Color {
    Color { r, g, b, a }
  }

  /// Parses `"#rrggbb"` or `"#rrggbbaa"`, in upper or lower case,
  /// returning `None` for any other string instead of panicking.
  pub const fn parse(hex: &str) -> Option<Color> {
    let bytes = hex.as_bytes();
    if bytes.is_empty() || bytes[0] != b'#' || (bytes.len() != 7 && bytes.len() != 9) {
      return None;
    }
    let Some(r) = parse_hex_byte(bytes[1], bytes[2]) else {
      return None;
    };
    let Some(g) = parse_hex_byte(bytes[3], bytes[4]) else {
      return None;
    };
    let Some(b) = parse_hex_byte(bytes[5], bytes[6]) else {
      return None;
    };
    let a = if bytes.len() == 9 {
      let Some(a) = parse_hex_byte(bytes[7], bytes[8]) else {
        return None;
      };
      a
    } else {
      255
    };
    Some(Color { r, g, b, a })
  }

  /// Parses `"#rrggbb"` or `"#rrggbbaa"`, in upper or lower case.
  ///
  /// # Panics
  ///
  /// If `hex` has any other form. In a `const`, that is a compile error:
  ///
  /// ```compile_fail
  /// const BAD: crabshell_ui::Color = crabshell_ui::Color::hex("#12345");
  /// ```
  pub const fn hex(hex: &str) -> Color {
    let bytes = hex.as_bytes();
    if bytes.is_empty() || bytes[0] != b'#' || (bytes.len() != 7 && bytes.len() != 9) {
      panic!("Color::hex takes \"#rrggbb\" or \"#rrggbbaa\"");
    }
    match Color::parse(hex) {
      Some(color) => color,
      None => panic!("Color::hex found a character that isn't a hex digit"),
    }
  }

  /// An opaque color from a hue in degrees, a saturation and a lightness
  /// from 0 to 1, as CSS's `hsl()`: `Color::hsl(210.0, 0.5, 0.4)` is
  /// `hsl(210 50% 40%)`. The hue wraps around, the others clamp, and a
  /// number that isn't finite gives opaque black.
  pub const fn hsl(hue: f32, saturation: f32, lightness: f32) -> Color {
    Color::hsla(hue, saturation, lightness, 1.0)
  }

  /// [`hsl`](Self::hsl) with an alpha from 0 (transparent) to 1 (opaque).
  pub const fn hsla(hue: f32, saturation: f32, lightness: f32, alpha: f32) -> Color {
    if !(hue.is_finite() && saturation.is_finite() && lightness.is_finite() && alpha.is_finite()) {
      return Color::rgb(0, 0, 0);
    }
    let hue = hue - (hue / 360.0).floor() * 360.0;
    let saturation = saturation.clamp(0.0, 1.0);
    let lightness = lightness.clamp(0.0, 1.0);
    // CSS Color 4's conversion: the chroma, then where the hue puts it.
    let chroma = (1.0 - (2.0 * lightness - 1.0).abs()) * saturation;
    let sector = hue / 60.0;
    let second = chroma * (1.0 - (sector - (sector / 2.0).floor() * 2.0 - 1.0).abs());
    let (r, g, b) = match sector as u8 {
      0 => (chroma, second, 0.0),
      1 => (second, chroma, 0.0),
      2 => (0.0, chroma, second),
      3 => (0.0, second, chroma),
      4 => (second, 0.0, chroma),
      _ => (chroma, 0.0, second),
    };
    let lowest = lightness - chroma / 2.0;
    Color {
      r: unit_byte(r + lowest),
      g: unit_byte(g + lowest),
      b: unit_byte(b + lowest),
      a: unit_byte(alpha),
    }
  }

  /// The same color with an alpha from 0 (transparent) to 1 (opaque),
  /// clamped. NaN leaves it as it is.
  pub const fn with_alpha(self, alpha: f32) -> Color {
    if alpha.is_nan() {
      return self;
    }
    Color {
      a: unit_byte(alpha),
      ..self
    }
  }

  /// `t` of the way from this color to `other`, from 0 to 1, clamped,
  /// each sRGB channel and the alpha on their own, as a style fade
  /// blends. NaN leaves this color as it is.
  pub const fn mix(self, other: Color, t: f32) -> Color {
    if t.is_nan() {
      return self;
    }
    let t = t.clamp(0.0, 1.0);
    Color {
      r: mix_channel(self.r, other.r, t),
      g: mix_channel(self.g, other.g, t),
      b: mix_channel(self.b, other.b, t),
      a: mix_channel(self.a, other.a, t),
    }
  }

  /// The same color with its HSL lightness raised by `amount`, from 0 to
  /// 1, as Sass's `lighten`: `lighter(0.1)` takes `hsl(210 50% 40%)` to
  /// `hsl(210 50% 50%)`. The amount and the lightness clamp, and NaN
  /// leaves the color as it is.
  pub const fn lighter(self, amount: f32) -> Color {
    self.lightness_by(amount.clamp(0.0, 1.0))
  }

  /// The same color with its HSL lightness lowered by `amount`, as
  /// [`lighter`](Self::lighter) raises it.
  pub const fn darker(self, amount: f32) -> Color {
    self.lightness_by(-amount.clamp(0.0, 1.0))
  }

  /// This color with `change` added to its HSL lightness.
  const fn lightness_by(self, change: f32) -> Color {
    if change.is_nan() {
      return self;
    }
    let (r, g, b) = (
      self.r as f32 / 255.0,
      self.g as f32 / 255.0,
      self.b as f32 / 255.0,
    );
    let (high, low) = (r.max(g).max(b), r.min(g).min(b));
    let lightness = (high + low) / 2.0;
    let chroma = high - low;
    let (hue, saturation) = if chroma == 0.0 {
      (0.0, 0.0)
    } else {
      let hue = if high == r {
        (g - b) / chroma
      } else if high == g {
        (b - r) / chroma + 2.0
      } else {
        (r - g) / chroma + 4.0
      };
      (hue * 60.0, chroma / (1.0 - (2.0 * lightness - 1.0).abs()))
    };
    let lightness = lightness + change;
    Color::hsla(hue, saturation, lightness, self.a as f32 / 255.0)
  }
}

/// `t` of the way from one channel to another, rounded. Closures can't
/// be called in a `const fn`.
const fn mix_channel(from: u8, to: u8, t: f32) -> u8 {
  (from as f32 + (to as f32 - from as f32) * t).round() as u8
}

/// A fraction from 0 to 1, clamped, as a channel from 0 to 255.
const fn unit_byte(value: f32) -> u8 {
  (value.clamp(0.0, 1.0) * 255.0).round() as u8
}

const fn parse_hex_byte(high: u8, low: u8) -> Option<u8> {
  let Some(high) = parse_hex_digit(high) else {
    return None;
  };
  let Some(low) = parse_hex_digit(low) else {
    return None;
  };
  Some(high * 16 + low)
}

const fn parse_hex_digit(digit: u8) -> Option<u8> {
  match digit {
    b'0'..=b'9' => Some(digit - b'0'),
    b'a'..=b'f' => Some(digit - b'a' + 10),
    b'A'..=b'F' => Some(digit - b'A' + 10),
    _ => None,
  }
}

/// Returned by [`Color::from_str`](std::str::FromStr::from_str) when a
/// string isn't `"#rrggbb"` or `"#rrggbbaa"`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct ColorParseError;

impl fmt::Display for ColorParseError {
  fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
    f.write_str("expected a hex color like \"#rrggbb\" or \"#rrggbbaa\"")
  }
}

impl std::error::Error for ColorParseError {}

impl fmt::Display for Color {
  fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
    if self.a == 255 {
      write!(f, "#{:02x}{:02x}{:02x}", self.r, self.g, self.b)
    } else {
      write!(
        f,
        "#{:02x}{:02x}{:02x}{:02x}",
        self.r, self.g, self.b, self.a
      )
    }
  }
}

impl FromStr for Color {
  type Err = ColorParseError;

  fn from_str(s: &str) -> Result<Color, ColorParseError> {
    Color::parse(s).ok_or(ColorParseError)
  }
}

impl Serialize for Color {
  fn serialize<S: Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
    serializer.collect_str(self)
  }
}

impl<'de> Deserialize<'de> for Color {
  fn deserialize<D: Deserializer<'de>>(deserializer: D) -> Result<Color, D::Error> {
    struct ColorVisitor;

    impl<'de> Visitor<'de> for ColorVisitor {
      type Value = Color;

      fn expecting(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("a hex color string (\"#rrggbb\" or \"#rrggbbaa\") or {r, g, b, a?} object")
      }

      fn visit_str<E: de::Error>(self, value: &str) -> Result<Color, E> {
        Color::parse(value).ok_or_else(|| de::Error::custom(ColorParseError))
      }

      fn visit_map<A: MapAccess<'de>>(self, mut map: A) -> Result<Color, A::Error> {
        let (mut r, mut g, mut b, mut a) = (None, None, None, None);
        while let Some(key) = map.next_key::<String>()? {
          match key.as_str() {
            "r" => r = Some(map.next_value()?),
            "g" => g = Some(map.next_value()?),
            "b" => b = Some(map.next_value()?),
            "a" => a = Some(map.next_value()?),
            other => {
              return Err(de::Error::unknown_field(other, &["r", "g", "b", "a"]));
            }
          }
        }
        Ok(Color {
          r: r.ok_or_else(|| de::Error::missing_field("r"))?,
          g: g.ok_or_else(|| de::Error::missing_field("g"))?,
          b: b.ok_or_else(|| de::Error::missing_field("b"))?,
          a: a.unwrap_or(255),
        })
      }
    }

    deserializer.deserialize_any(ColorVisitor)
  }
}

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

/// A turn the layout sees, for [`Style::rotate_layout`].
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Quarter {
  /// A quarter turn clockwise: text reads down.
  Clockwise,
  /// A half turn: upside down, the same size.
  Half,
  /// A quarter turn counterclockwise: text reads up.
  Counterclockwise,
}

impl Quarter {
  /// Whether the turn swaps the widget's width and height.
  pub(crate) const fn swaps(self) -> bool {
    !matches!(self, Quarter::Half)
  }

  /// The turn's sine and cosine, clockwise on screen.
  pub(crate) const fn sin_cos(self) -> (f32, f32) {
    match self {
      Quarter::Clockwise => (1.0, 0.0),
      Quarter::Half => (0.0, -1.0),
      Quarter::Counterclockwise => (-1.0, 0.0),
    }
  }
}

/// One side of a [`Border`]: its width and color, and optionally a second
/// color for its inner half, as a bevel's two rings or an etched line.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct BorderSide {
  /// The width in logical pixels.
  pub width: f32,
  /// The color, of the whole side or of its outer half.
  pub color: Color,
  /// The color of the inner half, or `None` for one color.
  pub inner: Option<Color>,
  /// The side's own dash, `on` and `off` in logical pixels, which wins
  /// over the style's [`border_dash`](Style::border_dash).
  pub dash: Option<(f32, f32)>,
}

impl BorderSide {
  /// A side `width` logical pixels wide in `color`.
  pub const fn new(width: f32, color: Color) -> BorderSide {
    BorderSide {
      width,
      color,
      inner: None,
      dash: None,
    }
  }

  /// Paints the inner half of the side in `color`, rounded down to whole
  /// pixels, so a side 2 wide is a line of each.
  pub const fn inner(self, color: Color) -> BorderSide {
    BorderSide {
      inner: Some(color),
      ..self
    }
  }

  /// Dashes this side alone along its middle line, `on` and `off` logical
  /// pixels, as Qt's `border-top-style: dashed` and its kin; an `on` of 0
  /// draws round dots `off` apart. It works as
  /// [`Style::border_dash`] does on each side.
  pub const fn dash(self, on: f32, off: f32) -> BorderSide {
    BorderSide {
      dash: Some((on, off)),
      ..self
    }
  }

  /// The width, 0 when it isn't a finite positive number.
  fn drawn_width(&self) -> f32 {
    if self.width.is_finite() {
      self.width.max(0.0)
    } else {
      0.0
    }
  }

  /// The side 0 wide in its colors made transparent, to fade from or to.
  fn clear(&self) -> BorderSide {
    let clear = |c: Color| Color::rgba(c.r, c.g, c.b, 0);
    BorderSide {
      width: 0.0,
      color: clear(self.color),
      inner: self.inner.map(clear),
      dash: self.dash,
    }
  }
}

/// A side's width and colors move, an inner color only one side sets from
/// or to the side's own; its dashes are the target's.
impl Animate for BorderSide {
  fn lerp(&self, to: &BorderSide, t: f32) -> BorderSide {
    let inner = match (self.inner, to.inner) {
      (None, None) => None,
      (from, end) => Some(from.unwrap_or(self.color).lerp(&end.unwrap_or(to.color), t)),
    };
    BorderSide {
      width: self.width.lerp(&to.width, t),
      color: self.color.lerp(&to.color, t),
      inner,
      dash: to.dash,
    }
  }

  fn numbers(&self, out: &mut Vec<f32>) {
    out.push(self.width);
    self.color.numbers(out);
    if let Some(inner) = self.inner {
      inner.numbers(out);
    }
  }

  fn with_numbers(&self, numbers: &mut std::slice::Iter<'_, f32>) -> BorderSide {
    BorderSide {
      width: self.width.with_numbers(numbers),
      color: self.color.with_numbers(numbers),
      inner: self.inner.map(|inner| inner.with_numbers(numbers)),
      dash: self.dash,
    }
  }
}

/// A border drawn inside a widget's edge, a [`BorderSide`] each side. It
/// takes no layout space.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Border {
  /// The top side.
  pub top: BorderSide,
  /// The right side.
  pub right: BorderSide,
  /// The bottom side.
  pub bottom: BorderSide,
  /// The left side.
  pub left: BorderSide,
}

impl Border {
  /// The same `side` all round.
  pub const fn all(side: BorderSide) -> Border {
    Border {
      top: side,
      right: side,
      bottom: side,
      left: side,
    }
  }

  /// The four sides, clockwise from the top.
  pub const fn sides(&self) -> [BorderSide; 4] {
    [self.top, self.right, self.bottom, self.left]
  }

  /// Each side's width in logical pixels, clockwise from the top, 0 for
  /// one that isn't a finite positive number.
  pub fn widths(&self) -> [f32; 4] {
    self.sides().map(|side| side.drawn_width())
  }

  fn clear(&self) -> Border {
    Border {
      top: self.top.clear(),
      right: self.right.clear(),
      bottom: self.bottom.clear(),
      left: self.left.clear(),
    }
  }
}

/// Each side moves on its own.
impl Animate for Border {
  fn lerp(&self, to: &Border, t: f32) -> Border {
    Border {
      top: self.top.lerp(&to.top, t),
      right: self.right.lerp(&to.right, t),
      bottom: self.bottom.lerp(&to.bottom, t),
      left: self.left.lerp(&to.left, t),
    }
  }

  fn numbers(&self, out: &mut Vec<f32>) {
    for side in self.sides() {
      side.numbers(out);
    }
  }

  fn with_numbers(&self, numbers: &mut std::slice::Iter<'_, f32>) -> Border {
    Border {
      top: self.top.with_numbers(numbers),
      right: self.right.with_numbers(numbers),
      bottom: self.bottom.with_numbers(numbers),
      left: self.left.with_numbers(numbers),
    }
  }
}

/// How round each corner of a widget's box is: the radius in logical
/// pixels, 0 for a square corner. When two corners on a side need more
/// than its length, all four shrink by the same factor until they fit,
/// as in CSS, so two on one side never overlap.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Radii {
  /// The top-left corner.
  pub top_left: f32,
  /// The top-right corner.
  pub top_right: f32,
  /// The bottom-right corner.
  pub bottom_right: f32,
  /// The bottom-left corner.
  pub bottom_left: f32,
}

impl Radii {
  /// Every corner `radius` round.
  pub const fn all(radius: f32) -> Radii {
    Radii {
      top_left: radius,
      top_right: radius,
      bottom_right: radius,
      bottom_left: radius,
    }
  }

  /// The four, from the top left clockwise.
  pub const fn corners(&self) -> [f32; 4] {
    [
      self.top_left,
      self.top_right,
      self.bottom_right,
      self.bottom_left,
    ]
  }

  /// These corners on a `width` by `height` box, as CSS fits them: a
  /// number that isn't one, or a negative one, is 0, and when two corners
  /// on a side add up to more than its length, all four are multiplied
  /// by the one factor that makes the tightest side fit. Drawing and
  /// pointer input both use it, so they agree.
  pub fn fit(&self, width: f32, height: f32) -> Radii {
    let [top_left, top_right, bottom_right, bottom_left] =
      fit_corners(self.corners(), width, height);
    Radii {
      top_left,
      top_right,
      bottom_right,
      bottom_left,
    }
  }

  /// Whether `point` is inside `rect` with these corners, [fitted](Self::fit)
  /// to it, after `insets` are taken off each side, clockwise from the
  /// top, and each corner loses the larger of its two sides'.
  pub(crate) fn contains(&self, rect: Rect, insets: [f32; 4], point: Point) -> bool {
    let [top, right, bottom, left] = insets;
    let inner = Rect::new(
      rect.x + left,
      rect.y + top,
      rect.width - left - right,
      rect.height - top - bottom,
    );
    if !inner.contains(point) {
      return false;
    }
    let [top_left, top_right, bottom_right, bottom_left] =
      self.fit(rect.width, rect.height).corners();
    let [top_left, top_right, bottom_right, bottom_left] = [
      top_left - top.max(left),
      top_right - top.max(right),
      bottom_right - bottom.max(right),
      bottom_left - bottom.max(left),
    ]
    .map(|r| r.max(0.0));
    let (left, top, right, bottom) = (inner.x, inner.y, inner.right(), inner.bottom());
    // Each corner's circle, and the side of its middle the corner is on.
    [
      (top_left, left + top_left, top + top_left, -1.0, -1.0),
      (top_right, right - top_right, top + top_right, 1.0, -1.0),
      (
        bottom_right,
        right - bottom_right,
        bottom - bottom_right,
        1.0,
        1.0,
      ),
      (
        bottom_left,
        left + bottom_left,
        bottom - bottom_left,
        -1.0,
        1.0,
      ),
    ]
    .into_iter()
    .all(|(r, cx, cy, sx, sy)| {
      let (dx, dy) = (point.x - cx, point.y - cy);
      r <= 0.0 || dx * sx <= 0.0 || dy * sy <= 0.0 || dx.hypot(dy) <= r
    })
  }
}

/// `corners`, from the top left clockwise, fitted to a `width` by
/// `height` box as [`Radii::fit`] says.
pub(crate) fn fit_corners(corners: [f32; 4], width: f32, height: f32) -> [f32; 4] {
  // A radius past this is a pill's either way, and two of them still add
  // up to a finite number.
  const MOST: f32 = 1e6;
  let corners = corners.map(|r| if r.is_nan() { 0.0 } else { r.clamp(0.0, MOST) });
  let [top_left, top_right, bottom_right, bottom_left] = corners;
  let sides = [
    (width, top_left + top_right),
    (height, top_right + bottom_right),
    (width, bottom_right + bottom_left),
    (height, bottom_left + top_left),
  ];
  let factor = sides
    .into_iter()
    .filter(|&(_, radii)| radii > 0.0)
    // `max` makes a side that isn't a number 0, leaving no corners.
    .fold(1.0_f32, |factor, (side, radii)| {
      factor.min(side.max(0.0) / radii)
    });
  corners.map(|r| r * factor)
}

/// Each corner moves on its own.
impl Animate for Radii {
  fn lerp(&self, to: &Radii, t: f32) -> Radii {
    Radii {
      top_left: self.top_left.lerp(&to.top_left, t),
      top_right: self.top_right.lerp(&to.top_right, t),
      bottom_right: self.bottom_right.lerp(&to.bottom_right, t),
      bottom_left: self.bottom_left.lerp(&to.bottom_left, t),
    }
  }

  fn numbers(&self, out: &mut Vec<f32>) {
    out.extend(self.corners());
  }

  fn with_numbers(&self, numbers: &mut std::slice::Iter<'_, f32>) -> Radii {
    let [top_left, top_right, bottom_right, bottom_left] =
      self.corners().map(|corner| corner.with_numbers(numbers));
    Radii {
      top_left,
      top_right,
      bottom_right,
      bottom_left,
    }
  }
}

/// Colors that blend into each other across a widget's box, drawn over
/// its background with the same corners.
///
/// ```
/// use crabshell_ui::{Color, Gradient, Style};
///
/// const DUSK: Style = Style::new().gradient(
///     Gradient::linear(90.0, Color::hex("#1e1e2e"), Color::hex("#45475a"))
///         .stop(0.5, Color::hex("#313244")),
/// );
/// ```
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Gradient {
  /// Which way the colors run.
  pub shape: GradientShape,
  /// Where a radial or sweep gradient is centered, as fractions of the
  /// box: 0, 0 is its top-left corner and 1, 1 its bottom-right. 0.5, 0.5
  /// by default. A linear gradient ignores it.
  pub center: Point,
  /// A radial gradient's radius in logical pixels, or `None`, the
  /// default, to reach the farthest corner from its center. Other shapes
  /// ignore it.
  pub radius: Option<f32>,
  /// The first `count` hold each color and where it sits, from 0 at the
  /// start to 1 at the end.
  stops: [(f32, Color); 8],
  count: u8,
}

/// Which way a [`Gradient`]'s colors run.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum GradientShape {
  /// Along a line through the middle at this many degrees, as in CSS: 0
  /// runs from the bottom up, 90 from left to right, 180 from the top
  /// down. Its ends meet the corners.
  Linear(f32),
  /// In circles out from the gradient's [`center`](Gradient::center) to
  /// its [`radius`](Gradient::radius).
  Radial,
  /// Around the gradient's [`center`](Gradient::center), clockwise from
  /// this many degrees, as CSS's `conic-gradient(from …)`: 0 starts at 12
  /// o'clock, 90 at 3.
  Sweep(f32),
}

impl Gradient {
  /// A gradient from `from` to `to` along a line at `angle` degrees: 0
  /// runs from the bottom up, 90 from left to right.
  pub const fn linear(angle: f32, from: Color, to: Color) -> Gradient {
    Gradient::new(GradientShape::Linear(angle), from, to)
  }

  /// A gradient from `from` in the middle to `to` at the farthest corner.
  /// [`center`](Gradient::center) moves the middle and
  /// [`radius`](Gradient::radius) sets how far it reaches.
  ///
  /// ```
  /// use crabshell_ui::{Color, Gradient, Style};
  ///
  /// // A glow up and to the right, 42 pixels across.
  /// const GLOW: Style = Style::new().gradient(
  ///     Gradient::radial(Color::rgba(255, 255, 255, 89), Color::rgba(255, 255, 255, 0))
  ///         .center(0.7, 0.3)
  ///         .radius(42.0),
  /// );
  /// ```
  pub const fn radial(from: Color, to: Color) -> Gradient {
    Gradient::new(GradientShape::Radial, from, to)
  }

  /// A gradient from `from` to `to` once around the middle, clockwise
  /// from `angle` degrees: 0 starts at 12 o'clock, 90 at 3, as CSS's
  /// `conic-gradient(from 90deg, …)`. The end meets the start there.
  /// [`center`](Gradient::center) moves the middle.
  ///
  /// ```
  /// use crabshell_ui::{Color, Gradient, Style};
  ///
  /// const RING: Style = Style::new().radius(20.0).gradient(
  ///     Gradient::sweep(0.0, Color::hex("#89b4fa"), Color::hex("#89b4fa"))
  ///         .stop(0.5, Color::hex("#f5c2e7")),
  /// );
  /// ```
  pub const fn sweep(angle: f32, from: Color, to: Color) -> Gradient {
    Gradient::new(GradientShape::Sweep(angle), from, to)
  }

  const fn new(shape: GradientShape, from: Color, to: Color) -> Gradient {
    Gradient {
      shape,
      center: Point::new(0.5, 0.5),
      radius: None,
      stops: [
        (0.0, from),
        (1.0, to),
        (1.0, to),
        (1.0, to),
        (1.0, to),
        (1.0, to),
        (1.0, to),
        (1.0, to),
      ],
      count: 2,
    }
  }

  /// Adds `color` at `at`, from 0 to 1, before the end color. Add them
  /// in order. A gradient has at most eight colors, so a seventh stop
  /// panics, which is a compile error in a `const`.
  pub const fn stop(self, at: f32, color: Color) -> Gradient {
    assert!(self.count < 8, "a gradient has at most eight colors");
    let mut stops = self.stops;
    let last = self.count as usize - 1;
    stops[last + 1] = stops[last];
    stops[last] = (at, color);
    Gradient {
      stops,
      count: self.count + 1,
      ..self
    }
  }

  /// Centers a radial or sweep gradient at `x`, `y`, fractions of the
  /// box: 0, 0 is its top-left corner and 1, 1 its bottom-right. The
  /// default is 0.5, 0.5. A center outside the box works, as CSS's
  /// `at 120% 50%`. A linear gradient ignores it.
  pub const fn center(self, x: f32, y: f32) -> Gradient {
    Gradient {
      center: Point::new(x, y),
      ..self
    }
  }

  /// Sets a radial gradient's radius to `radius` logical pixels, instead
  /// of reaching the farthest corner from its center. Past the radius
  /// the end color holds, as in CSS, and a radius of 0 or less leaves only
  /// the end color. Other shapes ignore it.
  pub const fn radius(self, radius: f32) -> Gradient {
    Gradient {
      radius: Some(radius),
      ..self
    }
  }

  /// Each color and where it sits, from the start to the end.
  pub fn stops(&self) -> &[(f32, Color)] {
    &self.stops[..usize::from(self.count)]
  }

  /// `t` of the way from this gradient to `to`, or `None` when their
  /// shapes or numbers of colors differ.
  fn blend(&self, to: &Gradient, t: f32) -> Option<Gradient> {
    let shape = match (self.shape, to.shape) {
      (GradientShape::Linear(from), GradientShape::Linear(to)) => {
        GradientShape::Linear(from.lerp(&to, t))
      }
      (GradientShape::Radial, GradientShape::Radial) => GradientShape::Radial,
      (GradientShape::Sweep(from), GradientShape::Sweep(to)) => {
        GradientShape::Sweep(from.lerp(&to, t))
      }

      _ => return None,
    };
    // A radius only one side sets has no length to blend from.
    let radius = match (self.radius, to.radius) {
      (Some(from), Some(to)) => Some(from.lerp(&to, t)),
      (None, None) => None,
      _ => return None,
    };
    if self.count != to.count {
      return None;
    }
    let mut stops = to.stops;
    for (stop, (from, to)) in stops.iter_mut().zip(self.stops.iter().zip(to.stops)) {
      *stop = (from.0.lerp(&to.0, t), from.1.lerp(&to.1, t));
    }
    Some(Gradient {
      shape,
      center: self.center.lerp(&to.center, t),
      radius,
      stops,
      count: to.count,
    })
  }

  /// This gradient with every color transparent.
  fn clear(mut self) -> Gradient {
    for (_, color) in &mut self.stops {
      color.a = 0;
    }
    self
  }
}

/// Its angle, center, radius and stops move. One of another shape, number
/// of colors, or with a radius only one sets is the target at once.
impl Animate for Gradient {
  fn lerp(&self, to: &Gradient, t: f32) -> Gradient {
    self.blend(to, t).unwrap_or(*to)
  }

  fn numbers(&self, out: &mut Vec<f32>) {
    if let GradientShape::Linear(angle) | GradientShape::Sweep(angle) = self.shape {
      out.push(angle);
    }
    self.center.numbers(out);
    out.extend(self.radius);
    for (at, color) in self.stops() {
      out.push(*at);
      color.numbers(out);
    }
  }

  fn with_numbers(&self, numbers: &mut std::slice::Iter<'_, f32>) -> Gradient {
    let mut gradient = *self;
    if let GradientShape::Linear(angle) | GradientShape::Sweep(angle) = &mut gradient.shape {
      *angle = angle.with_numbers(numbers);
    }
    gradient.center = self.center.with_numbers(numbers);
    gradient.radius = self.radius.map(|radius| radius.with_numbers(numbers));
    for (at, color) in &mut gradient.stops[..usize::from(self.count)] {
      *at = at.with_numbers(numbers);
      *color = color.with_numbers(numbers);
    }
    gradient
  }
}

/// A shadow cast by a widget's box, as CSS's `box-shadow`: the box's
/// shape moved by `x` and `y`, grown by `spread` and blurred over `blur`
/// logical pixels. Unlike CSS's, it is drawn under the box too, so a
/// translucent background shows it through, unless it is
/// [`cut_out`](Shadow::cut_out). An [`inset`](Shadow::inset) one is drawn
/// inside the box instead. A style has one shadow; a second comes from a
/// box wrapped around the widget.
///
/// ```
/// use crabshell_ui::{Color, Shadow, Style};
///
/// const CARD: Style = Style::new()
///     .background(Color::hex("#1e1e2e"))
///     .radius(8.0)
///     .shadow(Shadow::new(0.0, 4.0, 12.0, Color::rgba(0, 0, 0, 96)));
/// ```
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Shadow {
  /// How far right it is moved.
  pub x: f32,
  /// How far down it is moved.
  pub y: f32,
  /// How far its edge is blurred. 0 is a sharp edge.
  pub blur: f32,
  /// How much larger than the box it is on each side, or smaller when
  /// negative.
  pub spread: f32,
  /// Its color.
  pub color: Color,
  /// Whether it is left out under the box, as under translucent glass.
  pub cut_out: bool,
  /// Whether it is cast by what the widget and its children draw,
  /// through their alpha, instead of by its box.
  pub follow_content: bool,
  /// Whether it is drawn inside the box, around a hole of the box's
  /// shape, instead of outside it.
  pub inset: bool,
}

impl Shadow {
  /// A shadow moved by `x` and `y` and blurred over `blur`, the box's
  /// size.
  pub const fn new(x: f32, y: f32, blur: f32, color: Color) -> Shadow {
    Shadow {
      x,
      y,
      blur,
      spread: 0.0,
      color,
      cut_out: false,
      follow_content: false,
      inset: false,
    }
  }

  /// The same shadow `spread` larger on each side.
  pub const fn spread(self, spread: f32) -> Shadow {
    Shadow { spread, ..self }
  }

  /// The same shadow left out under the box's own shape, so a translucent
  /// background, such as glass the compositor blurs, shows what is
  /// behind it instead of the shadow. CSS's `box-shadow` is always drawn
  /// this way.
  pub const fn cut_out(self) -> Shadow {
    Shadow {
      cut_out: true,
      ..self
    }
  }

  /// The same shadow cast by what the widget and everything inside it
  /// draw, through their alpha, instead of by its box, so text and icons
  /// get a drop shadow, as Qt's `MultiEffect` shadow gives. It is drawn
  /// under them, offset, spread and blurred as a box shadow is, and
  /// after a [`mask`](Style::mask), so it follows the masked shape. Cut
  /// out, it is left out under the content's own alpha.
  ///
  /// It costs a blur each time the content repaints, so give a plain box
  /// a box shadow instead. One reaching more than 64 logical pixels past
  /// the content, its spread plus one and a half blurs, isn't drawn and
  /// is logged once.
  ///
  /// ```
  /// use crabshell_ui::{Color, Shadow, Style};
  ///
  /// const LABEL: Style = Style::new()
  ///     .color(Color::hex("#cdd6f4"))
  ///     .shadow(Shadow::new(0.0, 1.0, 3.0, Color::rgba(0, 0, 0, 160)).follow_content());
  /// ```
  pub const fn follow_content(self) -> Shadow {
    Shadow {
      follow_content: true,
      ..self
    }
  }

  /// The same shadow drawn inside the box, as CSS's `box-shadow: inset`:
  /// over the background and under the border and content, everywhere
  /// inside the border but a hole of the box's shape, moved by `x` and
  /// `y`, shrunk by `spread` and blurred, so a pressed button or a well
  /// looks sunk in. It never reaches past the box, and it is always cast
  /// by the box, so [`follow_content`](Shadow::follow_content) and
  /// [`cut_out`](Shadow::cut_out) do nothing to it.
  ///
  /// ```
  /// use crabshell_ui::{Color, Shadow, Style};
  ///
  /// const PRESSED: Style = Style::new()
  ///     .background(Color::hex("#313244"))
  ///     .radius(6.0)
  ///     .shadow(Shadow::new(0.0, 2.0, 6.0, Color::rgba(0, 0, 0, 128)).inset());
  /// ```
  pub const fn inset(self) -> Shadow {
    Shadow {
      inset: true,
      ..self
    }
  }

  /// Whether this shadow is cast by the content and can be: its numbers
  /// are finite and it reaches at most 64 logical pixels past what casts
  /// it, the size of its spread plus one and a half blurs. One reaching
  /// farther is left out whole and the content drawn without it, so the
  /// work of casting it stays bounded.
  pub fn casts_from_content(&self) -> bool {
    let reach = self.spread.abs() + 1.5 * self.blur.max(0.0);
    self.follow_content
      && !self.inset
      && [self.x, self.y, reach].iter().all(|n| n.is_finite())
      && reach <= 64.0
  }

  /// The area this shadow of `rect` covers: its shape, grown by one and a
  /// half blurs, past which the blur fades below a 255th. A spread that
  /// swallows the box still reaches between the edges it would have, so
  /// a fade from it stays within its start and end. A shadow with a
  /// number that isn't finite is never drawn, and an inset one stays
  /// inside, so each reaches only `rect`.
  pub(crate) fn reach(&self, rect: Rect) -> Rect {
    let grow = self.spread + 1.5 * self.blur.max(0.0);
    if self.inset || ![self.x, self.y, grow].iter().all(|n| n.is_finite()) {
      return rect;
    }
    let (left, right) = (rect.x + self.x - grow, rect.right() + self.x + grow);
    let (top, bottom) = (rect.y + self.y - grow, rect.bottom() + self.y + grow);
    Rect::new(
      left.min(right),
      top.min(bottom),
      (right - left).abs(),
      (bottom - top).abs(),
    )
  }

  /// This shadow, transparent.
  fn clear(self) -> Shadow {
    Shadow {
      color: Color::rgba(self.color.r, self.color.g, self.color.b, 0),
      ..self
    }
  }
}

/// Its place, blur, spread and color move; whether it is inset, cut out or
/// cast by the content is the target's at once.
impl Animate for Shadow {
  fn lerp(&self, to: &Shadow, t: f32) -> Shadow {
    Shadow {
      x: self.x.lerp(&to.x, t),
      y: self.y.lerp(&to.y, t),
      blur: self.blur.lerp(&to.blur, t),
      spread: self.spread.lerp(&to.spread, t),
      color: self.color.lerp(&to.color, t),
      cut_out: to.cut_out,
      follow_content: to.follow_content,
      inset: to.inset,
    }
  }

  fn numbers(&self, out: &mut Vec<f32>) {
    out.extend([self.x, self.y, self.blur, self.spread]);
    self.color.numbers(out);
  }

  fn with_numbers(&self, numbers: &mut std::slice::Iter<'_, f32>) -> Shadow {
    Shadow {
      x: self.x.with_numbers(numbers),
      y: self.y.with_numbers(numbers),
      blur: self.blur.with_numbers(numbers),
      spread: self.spread.with_numbers(numbers),
      color: self.color.with_numbers(numbers),
      ..*self
    }
  }
}

/// Where a widget and everything inside it show, as Qt's `OpacityMask`:
/// what they draw is kept only where the mask is opaque, its alpha
/// multiplying theirs, and nothing shows outside the widget's box. Set it
/// with [`Style::mask`].
///
/// ```
/// use crabshell_ui::{Color, Gradient, Mask, Style};
///
/// const AVATAR: Style = Style::new().mask(Mask::ellipse());
/// // A list that fades out over its last fifth.
/// const FADING: Style = Style::new().mask(Mask::gradient(
///     Gradient::linear(180.0, Color::rgb(0, 0, 0), Color::rgba(0, 0, 0, 0))
///         .stop(0.8, Color::rgb(0, 0, 0)),
/// ));
/// const STAR: Style = Style::new().mask(Mask::image("/usr/share/my-shell/star.png"));
/// ```
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Mask {
  /// An ellipse filling the box.
  Ellipse,
  /// A gradient's alpha, laid over the box as a background's is.
  Gradient(Gradient),
  /// A file's alpha, stretched over the box. It is read through the
  /// [`Image`](crate::Image) loaders and their caps; one that is missing
  /// or refused is logged once and the widget is drawn unmasked.
  Image(&'static str),
}

impl Mask {
  /// An ellipse filling the box, for round avatars and album art.
  pub const fn ellipse() -> Mask {
    Mask::Ellipse
  }

  /// `gradient`'s alpha laid over the box, for lists and strips that fade
  /// out at an edge. Only the colors' alpha counts.
  pub const fn gradient(gradient: Gradient) -> Mask {
    Mask::Gradient(gradient)
  }

  /// The alpha of the image file at `path`, stretched over the box.
  ///
  /// The path is `&'static str`, so a style holding it can be a `const`.
  /// For a path made at run time, leak it once, outside any closure: a
  /// `String::leak` inside a `move || Style` binding leaks again each
  /// time the binding runs.
  ///
  /// ```
  /// use crabshell_ui::{Mask, Stack, Style};
  ///
  /// let home = std::env::var("HOME").unwrap_or_default();
  /// // Once, here, not in the closure below.
  /// let face: &'static str = format!("{home}/.face").leak();
  /// let avatar = Stack::new().style(move || Style::new().mask(Mask::image(face)));
  /// ```
  pub const fn image(path: &'static str) -> Mask {
    Mask::Image(path)
  }
}

/// Space between a widget's edge and its content, in logical pixels, on
/// each side.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Padding {
  /// Above the content.
  pub top: u32,
  /// Right of the content.
  pub right: u32,
  /// Below the content.
  pub bottom: u32,
  /// Left of the content.
  pub left: u32,
}

/// A group of style fields a fade moves together, which
/// [`Style::transition_for`] gives its own transition.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Property {
  /// `background`.
  Background,
  /// `gradient`.
  Gradient,
  /// `shadow`.
  Shadow,
  /// `color`, the text color.
  Color,
  /// `border`, its width and color.
  Border,
  /// `radius`.
  Radius,
  /// `opacity`.
  Opacity,
  /// Where the widget is drawn: `translate`, `scale`, `rotate`, `origin`,
  /// `perspective`, `rotate_x`, `rotate_y`, `translate_z` and
  /// `transform_3d`.
  Transform,
}

impl Property {
  /// How many there are.
  pub(crate) const COUNT: usize = 8;
  /// Every one, in order.
  pub(crate) const ALL: [Property; Property::COUNT] = [
    Property::Background,
    Property::Gradient,
    Property::Shadow,
    Property::Color,
    Property::Border,
    Property::Radius,
    Property::Opacity,
    Property::Transform,
  ];

  /// Whether `a` and `b` set this group alike.
  pub(crate) fn same(self, a: &Style, b: &Style) -> bool {
    match self {
      Property::Background => a.background == b.background,
      Property::Gradient => a.gradient == b.gradient,
      Property::Shadow => a.shadow == b.shadow,
      Property::Color => a.color == b.color,
      Property::Border => a.border == b.border,
      Property::Radius => a.radius == b.radius,
      Property::Opacity => a.opacity == b.opacity,
      Property::Transform => a.same_transform(b),
    }
  }

  /// Sets this group of `into` to `from`'s.
  pub(crate) fn copy(self, into: &mut Style, from: &Style) {
    match self {
      Property::Background => into.background = from.background,
      Property::Gradient => into.gradient = from.gradient,
      Property::Shadow => into.shadow = from.shadow,
      Property::Color => into.color = from.color,
      Property::Border => into.border = from.border,
      Property::Radius => into.radius = from.radius,
      Property::Opacity => into.opacity = from.opacity,
      Property::Transform => {
        into.translate = from.translate;
        into.scale = from.scale;
        into.rotate = from.rotate;
        into.origin = from.origin;
        into.perspective = from.perspective;
        into.rotate_x = from.rotate_x;
        into.rotate_y = from.rotate_y;
        into.translate_z = from.translate_z;
        into.transform_3d = from.transform_3d;
      }
    }
  }

  /// Writes the numbers of this group of `style` to `out`, those a spring
  /// moves, as [`Animate::numbers`] does; an unset field has none.
  pub(crate) fn numbers(self, style: &Style, out: &mut Vec<f32>) {
    fn put<T: Animate>(field: Option<T>, out: &mut Vec<f32>) {
      if let Some(value) = field {
        value.numbers(out);
      }
    }
    match self {
      Property::Background => put(style.background, out),
      Property::Gradient => put(style.gradient, out),
      Property::Shadow => put(style.shadow, out),
      Property::Color => put(style.color, out),
      Property::Border => put(style.border, out),
      Property::Radius => put(style.radius, out),
      Property::Opacity => put(style.opacity, out),
      Property::Transform => {
        put(style.translate, out);
        put(style.scale, out);
        put(style.rotate, out);
        put(style.origin, out);
        put(style.perspective, out);
        put(style.rotate_x, out);
        put(style.rotate_y, out);
        put(style.translate_z, out);
        put(style.transform_3d, out);
      }
    }
  }

  /// `style` with this group's set fields taken from `numbers`, in the
  /// order [`numbers`](Self::numbers) writes them.
  pub(crate) fn with_numbers(self, style: &Style, numbers: &[f32]) -> Style {
    fn take<T: Animate>(field: &mut Option<T>, numbers: &mut std::slice::Iter<'_, f32>) {
      if let Some(value) = field {
        *value = value.with_numbers(numbers);
      }
    }
    let (mut style, numbers) = (*style, &mut numbers.iter());
    match self {
      Property::Background => take(&mut style.background, numbers),
      Property::Gradient => take(&mut style.gradient, numbers),
      Property::Shadow => take(&mut style.shadow, numbers),
      Property::Color => take(&mut style.color, numbers),
      Property::Border => take(&mut style.border, numbers),
      Property::Radius => take(&mut style.radius, numbers),
      Property::Opacity => take(&mut style.opacity, numbers),
      Property::Transform => {
        take(&mut style.translate, numbers);
        take(&mut style.scale, numbers);
        take(&mut style.rotate, numbers);
        take(&mut style.origin, numbers);
        take(&mut style.perspective, numbers);
        take(&mut style.rotate_x, numbers);
        take(&mut style.rotate_y, numbers);
        take(&mut style.translate_z, numbers);
        take(&mut style.transform_3d, numbers);
      }
    }
    style
  }
}

/// How a widget looks. Every field is optional, and an unset field falls back
/// to the widget's default: no background, black text in
/// [`Font::DEFAULT`], no padding, square corners, no border, fully opaque.
///
/// [`Text`](crate::Text), [`TextInput`](crate::TextInput) and
/// [`TextArea`](crate::TextArea) take `color`, `font`, `text_align`,
/// `line_height`, `underline` and `strikethrough` from the nearest widget
/// that sets each, starting with itself and going up. Nothing else
/// inherits.
///
/// `font`, `text_align`, `line_height`, `padding`, `clip`, the sizes, the
/// flex fields, the alignment, the absolute position and `span` change the
/// layout, at once; the other fields only change how the widget is
/// painted. A number that isn't finite counts as unset.
///
/// `translate`, `scale`, `rotate` and `origin` move the widget and
/// everything inside it where it is drawn and where the pointer finds it,
/// without moving anything else: the layout, and popups anchored to the
/// widget, keep its box where it was laid out.
///
/// ```
/// use crabshell_ui::{Color, Font, Style};
///
/// const BAR: Style = Style::new()
///     .background(Color::rgb(0x1e, 0x1e, 0x2e))
///     .color(Color::hex("#cdd6f4"))
///     .font(Font::new("Inter", 13.0));
/// const WS: Style = Style::new().padding(2, 8).radius(4.0);
/// const WS_FOCUSED: Style = WS.background(Color::rgb(0x45, 0x47, 0x5a));
/// ```
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Style {
  /// Fills the widget's rectangle.
  pub background: Option<Color>,
  /// Colors blending across the widget's rectangle, over the background.
  pub gradient: Option<Gradient>,
  /// A shadow under the widget's box.
  pub shadow: Option<Shadow>,
  /// The text color, inherited by text and text fields.
  pub color: Option<Color>,
  /// The text font, inherited by text and text fields.
  pub font: Option<Font>,
  /// Where text lines sit in their box, inherited by text and text
  /// fields.
  pub text_align: Option<TextAlign>,
  /// The height of a line of text, as a multiple of the font size,
  /// inherited by text and text fields. 1.2 by default.
  pub line_height: Option<f32>,
  /// Whether text is underlined, inherited by text and text fields.
  pub underline: Option<bool>,
  /// Whether text is struck through, inherited by text and text fields.
  pub strikethrough: Option<bool>,
  /// Space between the edge and the content.
  pub padding: Option<Padding>,
  /// How round each corner is, in logical pixels.
  pub radius: Option<Radii>,
  /// A border inside the edge.
  pub border: Option<Border>,
  /// Dashes for the border, `on` and `off` logical pixels along its
  /// middle line, or a solid border when unset. See
  /// [`border_dash`](Self::border_dash).
  pub border_dash: Option<(f32, f32)>,
  /// From 0.0 (invisible) to 1.0 (opaque), applied to the widget and
  /// everything inside it.
  pub opacity: Option<f32>,
  /// Where the widget and everything inside it show.
  pub mask: Option<Mask>,
  /// Whether the children are cut to the inside of the border, following
  /// the rounded corners, like CSS's `overflow: hidden`.
  pub clip: Option<bool>,
  /// The width in logical pixels, instead of what the content needs.
  pub width: Option<f32>,
  /// The height in logical pixels, instead of what the content needs.
  pub height: Option<f32>,
  /// The least width in logical pixels.
  pub min_width: Option<f32>,
  /// The least height in logical pixels.
  pub min_height: Option<f32>,
  /// The most width in logical pixels.
  pub max_width: Option<f32>,
  /// The most height in logical pixels.
  pub max_height: Option<f32>,
  /// How much of a row's or column's free space it takes, against its
  /// siblings', as CSS's `flex-grow`. 0 by default.
  pub grow: Option<f32>,
  /// How much it gives up when a row or column is too small, against its
  /// siblings', as CSS's `flex-shrink`. 1 by default.
  pub shrink: Option<f32>,
  /// Its size along a row or column before growing or shrinking, in
  /// logical pixels, as CSS's `flex-basis`.
  pub basis: Option<f32>,
  /// How it is placed across its row's or column's direction, or
  /// vertically in a stack's or grid's cell, instead of the parent's
  /// `align`.
  pub align_self: Option<Align>,
  /// How it is placed horizontally in a stack's or grid's cell. Rows and
  /// columns ignore it, as CSS's flexbox does.
  pub justify_self: Option<Align>,
  /// Logical pixels from its parent's left edge, inside the border.
  /// Any of `left`, `top`, `right` and `bottom` takes the widget out of
  /// its parent's flow, as CSS's `position: absolute`: it is placed from
  /// those edges and no longer sizes its parent.
  pub left: Option<f32>,
  /// Logical pixels from its parent's top edge, as `left`.
  pub top: Option<f32>,
  /// Logical pixels from its parent's right edge, as `left`.
  pub right: Option<f32>,
  /// Logical pixels from its parent's bottom edge, as `left`.
  pub bottom: Option<f32>,
  /// The order it is drawn and found by the pointer among its siblings,
  /// lowest first; siblings of equal `z` keep their order, later on top.
  /// 0 by default. It changes no layout.
  pub z: Option<i32>,
  /// Whether to order this widget's children of equal `z` by their
  /// transformed center depth, from farthest to nearest.
  pub depth_sort: Option<bool>,
  /// The columns and rows of a [`Grid`](crate::Grid) it takes, each at
  /// least 1.
  pub span: Option<(u32, u32)>,
  /// How far the widget is moved, right and down, in logical pixels,
  /// after it is scaled and turned.
  pub translate: Option<Point>,
  /// How many times its size it is drawn, around `origin`. 0 draws
  /// nothing, and a negative scale also turns it upside down.
  pub scale: Option<f32>,
  /// How many degrees it is turned clockwise, around `origin`.
  pub rotate: Option<f32>,
  /// A quarter turn the layout sees: turned a quarter, the widget takes
  /// its height across and its width down. Only text, icons, images,
  /// canvases and screen captures turn.
  pub rotate_layout: Option<Quarter>,
  /// The point it is scaled and turned around, as fractions of its box:
  /// `(0, 0)` is the top-left corner, and the default `(0.5, 0.5)` the
  /// middle.
  pub origin: Option<Point>,
  /// Perspective distance in logical pixels for 3D rotations and
  /// `translate_z` (camera at `z = +perspective`). Unset or `<= 0` projects
  /// orthographically.
  pub perspective: Option<f32>,
  /// Degrees rotated around the X axis (tilting top/bottom in depth), around
  /// `origin`.
  pub rotate_x: Option<f32>,
  /// Degrees rotated around the Y axis (tilting left/right in depth), around
  /// `origin`.
  pub rotate_y: Option<f32>,
  /// Logical pixels moved along the Z axis toward the viewer (`+z` grows
  /// under `perspective`).
  pub translate_z: Option<f32>,
  /// An explicit 4x4 3D transform applied around `origin` after the
  /// convenience fields.
  pub transform_3d: Option<Matrix4>,
  /// How a change to the paint fields fades in: background, gradient,
  /// shadow, color, border, radius, opacity and the transform. Other
  /// fields change at once.
  pub transition: Option<Transition>,
  /// How a button's style fades back to its own once no hover, pressed
  /// or focus style is laid over it; `transition` when unset. Read from
  /// the button's own style only, so [`merge`](Self::merge) keeps this
  /// style's.
  pub transition_out: Option<Transition>,
  /// The transitions set for one [`Property`] each, by its position in
  /// [`Property`]'s list, which win over `transition` and
  /// `transition_out` for that group. See
  /// [`transition_for`](Self::transition_for).
  pub transitions: [Option<Transition>; Property::COUNT],
}

impl Style {
  /// A style that sets nothing.
  pub const fn new() -> Style {
    Style {
      background: None,
      gradient: None,
      shadow: None,
      color: None,
      font: None,
      text_align: None,
      line_height: None,
      underline: None,
      strikethrough: None,
      padding: None,
      radius: None,
      border: None,
      border_dash: None,
      opacity: None,
      mask: None,
      clip: None,
      width: None,
      height: None,
      min_width: None,
      min_height: None,
      max_width: None,
      max_height: None,
      grow: None,
      shrink: None,
      basis: None,
      align_self: None,
      justify_self: None,
      left: None,
      top: None,
      right: None,
      bottom: None,
      z: None,
      depth_sort: None,
      span: None,
      translate: None,
      scale: None,
      rotate: None,
      rotate_layout: None,
      origin: None,
      perspective: None,
      rotate_x: None,
      rotate_y: None,
      translate_z: None,
      transform_3d: None,
      transition: None,
      transition_out: None,
      transitions: [None; Property::COUNT],
    }
  }

  /// Sets the background color.
  pub const fn background(self, color: Color) -> Style {
    Style {
      background: Some(color),
      ..self
    }
  }

  /// Sets a gradient, drawn over the background.
  pub const fn gradient(self, gradient: Gradient) -> Style {
    Style {
      gradient: Some(gradient),
      ..self
    }
  }

  /// Sets a shadow under the box.
  pub const fn shadow(self, shadow: Shadow) -> Style {
    Style {
      shadow: Some(shadow),
      ..self
    }
  }

  /// Sets the text color.
  pub const fn color(self, color: Color) -> Style {
    Style {
      color: Some(color),
      ..self
    }
  }

  /// Sets the text font.
  pub const fn font(self, font: Font) -> Style {
    Style {
      font: Some(font),
      ..self
    }
  }

  /// Sets where text lines sit in their box. It shows on text given a
  /// width, a `grow` or more than one line.
  pub const fn text_align(self, align: TextAlign) -> Style {
    Style {
      text_align: Some(align),
      ..self
    }
  }

  /// Sets the height of a line of text as a multiple of the font size,
  /// rounded to whole logical pixels. A number that isn't finite or
  /// isn't above 0 counts as unset.
  pub const fn line_height(self, multiple: f32) -> Style {
    Style {
      line_height: Some(multiple),
      ..self
    }
  }

  /// Sets whether text is underlined, in its color.
  pub const fn underline(self, on: bool) -> Style {
    Style {
      underline: Some(on),
      ..self
    }
  }

  /// Sets whether text is struck through, in its color.
  pub const fn strikethrough(self, on: bool) -> Style {
    Style {
      strikethrough: Some(on),
      ..self
    }
  }

  /// Sets the padding: `vertical` above and below, `horizontal` left and
  /// right, in logical pixels.
  pub const fn padding(self, vertical: u32, horizontal: u32) -> Style {
    Style {
      padding: Some(Padding {
        top: vertical,
        right: horizontal,
        bottom: vertical,
        left: horizontal,
      }),
      ..self
    }
  }

  /// Sets the padding above the content, in logical pixels, keeping the
  /// other sides this style sets, or 0 where it sets none. As with every
  /// field, [`merge`](Self::merge) takes the whole padding of the style on
  /// top, so a hover style built from `Style::new()` sets the rest to 0.
  ///
  /// ```
  /// use crabshell_ui::Style;
  ///
  /// const PILL: Style = Style::new().padding(2, 8).padding_left(12);
  /// ```
  pub const fn padding_top(self, top: u32) -> Style {
    let mut padding = self.sides();
    padding.top = top;
    Style {
      padding: Some(padding),
      ..self
    }
  }

  /// Sets the padding right of the content, keeping the other sides, as
  /// [`padding_top`](Self::padding_top) does.
  pub const fn padding_right(self, right: u32) -> Style {
    let mut padding = self.sides();
    padding.right = right;
    Style {
      padding: Some(padding),
      ..self
    }
  }

  /// Sets the padding below the content, keeping the other sides, as
  /// [`padding_top`](Self::padding_top) does.
  pub const fn padding_bottom(self, bottom: u32) -> Style {
    let mut padding = self.sides();
    padding.bottom = bottom;
    Style {
      padding: Some(padding),
      ..self
    }
  }

  /// Sets the padding left of the content, keeping the other sides, as
  /// [`padding_top`](Self::padding_top) does.
  pub const fn padding_left(self, left: u32) -> Style {
    let mut padding = self.sides();
    padding.left = left;
    Style {
      padding: Some(padding),
      ..self
    }
  }

  /// The padding this style sets, or 0 on every side.
  const fn sides(self) -> Padding {
    match self.padding {
      Some(padding) => padding,
      None => Padding {
        top: 0,
        right: 0,
        bottom: 0,
        left: 0,
      },
    }
  }

  /// Rounds every corner by `radius` logical pixels.
  pub const fn radius(self, radius: f32) -> Style {
    Style {
      radius: Some(Radii::all(radius)),
      ..self
    }
  }

  /// Rounds each corner on its own, in logical pixels, as CSS's
  /// `border-radius` with four values. When two on a side need more than
  /// its length, all four shrink by one factor, as in CSS
  /// ([`Radii::fit`]). Everything that follows the corners follows each one:
  /// the background, gradient, border, shadow, a clip and the scroll
  /// bar's cut.
  ///
  /// ```
  /// use crabshell_ui::Style;
  ///
  /// // A tab, round on top only.
  /// const TAB: Style = Style::new().radii(8.0, 8.0, 0.0, 0.0);
  /// ```
  pub const fn radii(
    self,
    top_left: f32,
    top_right: f32,
    bottom_right: f32,
    bottom_left: f32,
  ) -> Style {
    Style {
      radius: Some(Radii {
        top_left,
        top_right,
        bottom_right,
        bottom_left,
      }),
      ..self
    }
  }

  /// Sets a border of `width` logical pixels all round.
  pub const fn border(self, width: f32, color: Color) -> Style {
    Style {
      border: Some(Border::all(BorderSide::new(width, color))),
      ..self
    }
  }

  /// Sets a border with its own width and color each side, clockwise
  /// from the top, as CSS's `border-top`, `border-right`, `border-bottom`
  /// and `border-left`. A side 0 wide draws nothing and gives its corners
  /// to the side it meets. Two sides meet on the line from the outer
  /// corner to the inner one, as in CSS and Qt's style sheets. A square
  /// corner is cut along whole pixels, each to the side whose edge its
  /// center is nearer, and one centered on the line to the top at the top
  /// left and to the right or the bottom elsewhere, as Windows draws a
  /// bevel's dark edges last, so a bevel stays crisp; a rounded corner
  /// blends along the line. A side's [`inner`](BorderSide::inner) color
  /// paints its inner half, which makes the two rings of a bevel one
  /// border.
  ///
  /// ```
  /// use crabshell_ui::{BorderSide, Color, Style};
  ///
  /// const LIGHT: Color = Color::hex("#ffffff");
  /// const FACE: Color = Color::hex("#dfdfdf");
  /// const SHADE: Color = Color::hex("#808080");
  /// const DARK: Color = Color::hex("#000000");
  /// const LIT: BorderSide = BorderSide::new(2.0, LIGHT).inner(FACE);
  /// const SHADED: BorderSide = BorderSide::new(2.0, DARK).inner(SHADE);
  /// // A raised Windows 95 button, and the same pressed.
  /// const RAISED: Style = Style::new().border_sides([LIT, SHADED, SHADED, LIT]);
  /// const PRESSED: Style = Style::new().border_sides([SHADED, LIT, LIT, SHADED]);
  /// ```
  pub const fn border_sides(self, [top, right, bottom, left]: [BorderSide; 4]) -> Style {
    Style {
      border: Some(Border {
        top,
        right,
        bottom,
        left,
      }),
      ..self
    }
  }

  /// Dashes the border: `on` logical pixels drawn, `off` left out, along
  /// the middle of the border, so the dashes follow its corners. An `on`
  /// of 0 draws round dots the border's width across, `off` apart from
  /// middle to middle. The dashes are stretched or squeezed a little so a
  /// whole number of them goes around. A number that isn't finite, a
  /// negative one, an `off` of 0 or a pattern shorter than a pixel draws
  /// the border solid. A border whose sides differ is dashed a side at a
  /// time, each along its own middle line at its own width, from where it
  /// meets one neighbor's middle line to the other, and a side's own
  /// [`dash`](BorderSide::dash) wins over this one. It is a field of its
  /// own, so a hover style can dash a border the style under it sets, and
  /// with no border it draws nothing. A fade takes the end style's dash at
  /// once.
  ///
  /// ```
  /// use crabshell_ui::{Color, Style};
  ///
  /// const DROP_ZONE: Style = Style::new()
  ///     .border(2.0, Color::hex("#89b4fa"))
  ///     .border_dash(6.0, 4.0)
  ///     .radius(8.0);
  /// const DOTTED: Style = DROP_ZONE.border_dash(0.0, 5.0);
  /// ```
  pub const fn border_dash(self, on: f32, off: f32) -> Style {
    Style {
      border_dash: Some((on, off)),
      ..self
    }
  }

  /// Sets the opacity, from 0.0 to 1.0.
  pub const fn opacity(self, opacity: f32) -> Style {
    Style {
      opacity: Some(opacity),
      ..self
    }
  }

  /// Keeps the widget and everything inside it only where `mask` is
  /// opaque, as Qt's `OpacityMask`. They are drawn into one layer, the
  /// one opacity and a transform use, so stacking them costs no extra
  /// layer, and a clip still cuts inside it. A fade takes the end
  /// style's mask at once.
  pub const fn mask(self, mask: Mask) -> Style {
    Style {
      mask: Some(mask),
      ..self
    }
  }

  /// Sets whether the children are cut to the inside of the border,
  /// following the rounded corners. Nothing is cut by default.
  pub const fn clip(self, clip: bool) -> Style {
    Style {
      clip: Some(clip),
      ..self
    }
  }

  /// Sets the width in logical pixels, instead of what the content needs.
  pub const fn width(self, width: f32) -> Style {
    Style {
      width: Some(width),
      ..self
    }
  }

  /// Sets the height in logical pixels, instead of what the content
  /// needs.
  pub const fn height(self, height: f32) -> Style {
    Style {
      height: Some(height),
      ..self
    }
  }

  /// Sets the least width in logical pixels.
  pub const fn min_width(self, width: f32) -> Style {
    Style {
      min_width: Some(width),
      ..self
    }
  }

  /// Sets the least height in logical pixels.
  pub const fn min_height(self, height: f32) -> Style {
    Style {
      min_height: Some(height),
      ..self
    }
  }

  /// Sets the most width in logical pixels.
  pub const fn max_width(self, width: f32) -> Style {
    Style {
      max_width: Some(width),
      ..self
    }
  }

  /// Sets the most height in logical pixels.
  pub const fn max_height(self, height: f32) -> Style {
    Style {
      max_height: Some(height),
      ..self
    }
  }

  /// Sets how much of a row's or column's free space the widget takes,
  /// against its siblings': two children with a grow of 1 and 3 take a
  /// quarter and three quarters. A [`Spacer`](crate::Spacer) grows by 1.
  ///
  /// ```
  /// use crabshell_ui::Style;
  ///
  /// const FILL: Style = Style::new().grow(1.0).basis(0.0);
  /// ```
  pub const fn grow(self, grow: f32) -> Style {
    Style {
      grow: Some(grow),
      ..self
    }
  }

  /// Sets how much the widget gives up, against its siblings', when its
  /// row or column is too small for them all. 0 keeps its size.
  pub const fn shrink(self, shrink: f32) -> Style {
    Style {
      shrink: Some(shrink),
      ..self
    }
  }

  /// Sets the widget's size along its row or column, in logical pixels,
  /// before it grows or shrinks.
  pub const fn basis(self, basis: f32) -> Style {
    Style {
      basis: Some(basis),
      ..self
    }
  }

  /// Sets how the widget is placed across its row's or column's
  /// direction, or vertically in a stack's or grid's cell, instead of
  /// the parent's `align`.
  pub const fn align_self(self, align: Align) -> Style {
    Style {
      align_self: Some(align),
      ..self
    }
  }

  /// Sets how the widget is placed horizontally in a stack's or grid's
  /// cell. Rows and columns ignore it.
  pub const fn justify_self(self, justify: Align) -> Style {
    Style {
      justify_self: Some(justify),
      ..self
    }
  }

  /// Places the widget `left` logical pixels from its parent's left edge,
  /// inside the border, out of the parent's flow.
  ///
  /// ```
  /// use crabshell_ui::Style;
  ///
  /// // A badge in a stack's top-right corner.
  /// const BADGE: Style = Style::new().top(2.0).right(2.0);
  /// ```
  pub const fn left(self, left: f32) -> Style {
    Style {
      left: Some(left),
      ..self
    }
  }

  /// Places the widget `top` logical pixels from its parent's top edge,
  /// as [`left`](Self::left) does.
  pub const fn top(self, top: f32) -> Style {
    Style {
      top: Some(top),
      ..self
    }
  }

  /// Places the widget `right` logical pixels from its parent's right
  /// edge, as [`left`](Self::left) does.
  pub const fn right(self, right: f32) -> Style {
    Style {
      right: Some(right),
      ..self
    }
  }

  /// Places the widget `bottom` logical pixels from its parent's bottom
  /// edge, as [`left`](Self::left) does.
  pub const fn bottom(self, bottom: f32) -> Style {
    Style {
      bottom: Some(bottom),
      ..self
    }
  }

  /// Sets the order the widget is drawn and hit in among its siblings,
  /// lowest first. Equal ones keep their order.
  pub const fn z(self, z: i32) -> Style {
    Style { z: Some(z), ..self }
  }

  /// Sorts overlapping child planes by depth within each `z` layer.
  /// Nearer centers draw and hit on top. Each child remains one plane,
  /// so this is for cards that stack without intersecting.
  pub const fn depth_sort(self, sort: bool) -> Style {
    Style {
      depth_sort: Some(sort),
      ..self
    }
  }

  /// Makes the widget take `columns` columns and `rows` rows of its
  /// [`Grid`](crate::Grid). 0 counts as 1.
  pub const fn span(self, columns: u32, rows: u32) -> Style {
    Style {
      span: Some((columns, rows)),
      ..self
    }
  }

  /// Moves the widget and everything inside it `x` logical pixels right
  /// and `y` down where it is drawn, after it is scaled and turned. The
  /// layout doesn't move.
  ///
  /// ```
  /// use crabshell_ui::Style;
  ///
  /// const HIDDEN: Style = Style::new().translate(0.0, -40.0);
  /// ```
  pub const fn translate(self, x: f32, y: f32) -> Style {
    Style {
      translate: Some(Point::new(x, y)),
      ..self
    }
  }

  /// Draws the widget and everything inside it `scale` times its size,
  /// around its [`origin`](Self::origin), without changing the layout.
  /// 0 draws nothing and is never under the pointer; a negative scale
  /// also turns it upside down. A number that isn't finite is ignored.
  pub const fn scale(self, scale: f32) -> Style {
    Style {
      scale: Some(scale),
      ..self
    }
  }

  /// Turns the widget and everything inside it `degrees` clockwise,
  /// around its [`origin`](Self::origin), without changing the layout. A
  /// number that isn't finite is ignored.
  pub const fn rotate(self, degrees: f32) -> Style {
    Style {
      rotate: Some(degrees),
      ..self
    }
  }

  /// Turns the widget by `turn` in the layout too, as a sideways label in
  /// a vertical bar wants: turned a quarter, it takes its height across
  /// and its width down in its parent, and its own box, sizes and padding
  /// are turned about its middle into that place. A `rotate`, `scale` or
  /// `translate` then works on the turned place. Only text, icons, images,
  /// canvases and screen captures turn; a container lays out unturned and
  /// says so once in the log. To turn a group, turn each of its leaves and
  /// stack them in a [`Column`](crate::Column), as Qt's layouts, which
  /// never see an item's rotation, would have it.
  ///
  /// ```
  /// use crabshell_ui::{Quarter, Style};
  ///
  /// // A clock written down a 30-pixel bar: 90 long and 20 tall of its
  /// // own, so 20 across and 90 down.
  /// const DOWN: Style = Style::new()
  ///   .width(90.0)
  ///   .height(20.0)
  ///   .rotate_layout(Quarter::Clockwise);
  /// ```
  pub const fn rotate_layout(self, turn: Quarter) -> Style {
    Style {
      rotate_layout: Some(turn),
      ..self
    }
  }

  /// Sets the point the widget is scaled and turned around, as fractions
  /// of its box: `(0.0, 0.0)` is the top-left corner, `(1.0, 1.0)` the
  /// bottom-right. The default is the middle, `(0.5, 0.5)`.
  pub const fn origin(self, x: f32, y: f32) -> Style {
    Style {
      origin: Some(Point::new(x, y)),
      ..self
    }
  }

  /// Sets the perspective distance in logical pixels for 3D transforms
  /// (`rotate_x`, `rotate_y`, `translate_z`, `transform_3d`). Smaller values
  /// give stronger foreshortening; 600 to 1000 is typical for tilted cards.
  pub const fn perspective(self, distance: f32) -> Style {
    Style {
      perspective: Some(distance),
      ..self
    }
  }

  /// Tilts the widget `degrees` around the X axis around [`origin`](Self::origin),
  /// without changing layout.
  pub const fn rotate_x(self, degrees: f32) -> Style {
    Style {
      rotate_x: Some(degrees),
      ..self
    }
  }

  /// Tilts the widget `degrees` around the Y axis around [`origin`](Self::origin),
  /// without changing layout.
  pub const fn rotate_y(self, degrees: f32) -> Style {
    Style {
      rotate_y: Some(degrees),
      ..self
    }
  }

  /// Moves the widget `z` logical pixels along the Z axis toward the viewer
  /// (with [`perspective`](Self::perspective), positive values scale it up).
  pub const fn translate_z(self, z: f32) -> Style {
    Style {
      translate_z: Some(z),
      ..self
    }
  }

  /// Sets an arbitrary 4x4 3D transform matrix applied around
  /// [`origin`](Self::origin), without changing layout.
  pub const fn transform_3d(self, matrix: Matrix4) -> Style {
    Style {
      transform_3d: Some(matrix),
      ..self
    }
  }

  /// Sets how a change to the paint fields fades in, as when a hover
  /// style takes over: background, gradient, shadow, color, border,
  /// radius, opacity, translate, scale, rotate and origin move over
  /// `transition`. The style being changed to says how.
  pub const fn transition(self, transition: Transition) -> Style {
    Style {
      transition: Some(transition),
      ..self
    }
  }

  /// Sets how a button's style fades back to its own, once no hover,
  /// pressed or focus style is laid over it, so the way out can take a
  /// different curve from the way in. Without it the way back takes
  /// `transition` too. Only the button's own style's is read: one in a
  /// hover, pressed or focus style does nothing.
  pub const fn transition_out(self, transition: Transition) -> Style {
    Style {
      transition_out: Some(transition),
      ..self
    }
  }

  /// Sets how `property` fades, in place of `transition` and
  /// `transition_out`, so each part of a style can move at its own pace:
  /// a hover's background can fade over 150 ms while a pressed scale a
  /// spring drives changes at once, with `Transition::new(0)`. Each
  /// group fades on its own clock, so a change to one leaves another's
  /// fade under way. The style being changed to says how, as for
  /// `transition`.
  ///
  /// ```
  /// use crabshell_ui::{Color, Property, Style, Transition};
  ///
  /// const CARD: Style = Style::new()
  ///     .background(Color::rgb(0x31, 0x32, 0x44))
  ///     .transition(Transition::new(150))
  ///     .transition_for(Property::Transform, Transition::new(0));
  /// ```
  pub const fn transition_for(self, property: Property, transition: Transition) -> Style {
    let mut transitions = self.transitions;
    transitions[property as usize] = Some(transition);
    Style {
      transitions,
      ..self
    }
  }

  /// The transition a change to `property` fades over, toward this style,
  /// or back to it from a state style when `back`.
  pub(crate) fn transition_of(&self, property: Property, back: bool) -> Option<Transition> {
    let base = if back {
      self.transition_out.or(self.transition)
    } else {
      self.transition
    };
    self.transitions[property as usize].or(base)
  }

  /// This style with every field that `over` sets replaced by its value,
  /// except `transition_out`, which stays this style's.
  /// Buttons use it to lay their hover and pressed styles over the normal
  /// one.
  pub const fn merge(self, over: Style) -> Style {
    Style {
      background: or(over.background, self.background),
      gradient: or(over.gradient, self.gradient),
      shadow: or(over.shadow, self.shadow),
      color: or(over.color, self.color),
      font: or(over.font, self.font),
      text_align: or(over.text_align, self.text_align),
      line_height: or(over.line_height, self.line_height),
      underline: or(over.underline, self.underline),
      strikethrough: or(over.strikethrough, self.strikethrough),
      padding: or(over.padding, self.padding),
      radius: or(over.radius, self.radius),
      border: or(over.border, self.border),
      border_dash: or(over.border_dash, self.border_dash),
      opacity: or(over.opacity, self.opacity),
      mask: or(over.mask, self.mask),
      clip: or(over.clip, self.clip),
      width: or(over.width, self.width),
      height: or(over.height, self.height),
      min_width: or(over.min_width, self.min_width),
      min_height: or(over.min_height, self.min_height),
      max_width: or(over.max_width, self.max_width),
      max_height: or(over.max_height, self.max_height),
      grow: or(over.grow, self.grow),
      shrink: or(over.shrink, self.shrink),
      basis: or(over.basis, self.basis),
      align_self: or(over.align_self, self.align_self),
      justify_self: or(over.justify_self, self.justify_self),
      left: or(over.left, self.left),
      top: or(over.top, self.top),
      right: or(over.right, self.right),
      bottom: or(over.bottom, self.bottom),
      z: or(over.z, self.z),
      depth_sort: or(over.depth_sort, self.depth_sort),
      span: or(over.span, self.span),
      translate: or(over.translate, self.translate),
      scale: or(over.scale, self.scale),
      rotate: or(over.rotate, self.rotate),
      rotate_layout: or(over.rotate_layout, self.rotate_layout),
      origin: or(over.origin, self.origin),
      perspective: or(over.perspective, self.perspective),
      rotate_x: or(over.rotate_x, self.rotate_x),
      rotate_y: or(over.rotate_y, self.rotate_y),
      translate_z: or(over.translate_z, self.translate_z),
      transform_3d: or(over.transform_3d, self.transform_3d),
      transition: or(over.transition, self.transition),
      // Read only from a button's own style, so a state style's is dropped.
      transition_out: self.transition_out,
      transitions: {
        let mut transitions = self.transitions;
        let mut i = 0;
        while i < Property::COUNT {
          transitions[i] = or(over.transitions[i], transitions[i]);
          i += 1;
        }
        transitions
      },
    }
  }

  /// Whether the children are cut to the widget's box.
  pub fn clips(&self) -> bool {
    self.clip == Some(true)
  }

  /// Whether the two styles lay out the same: same font, text alignment
  /// and line height, padding, sizes, flex fields, alignment, position
  /// and span, and clipping, which changes how far the children's
  /// painting reaches.
  pub(crate) fn same_layout(&self, other: &Style) -> bool {
    self.font == other.font
      && self.text_align == other.text_align
      && self.line_height == other.line_height
      && self.padding == other.padding
      && self.width == other.width
      && self.height == other.height
      && self.min_width == other.min_width
      && self.min_height == other.min_height
      && self.max_width == other.max_width
      && self.max_height == other.max_height
      && self.grow == other.grow
      && self.shrink == other.shrink
      && self.basis == other.basis
      && self.align_self == other.align_self
      && self.justify_self == other.justify_self
      && self.left == other.left
      && self.top == other.top
      && self.right == other.right
      && self.bottom == other.bottom
      && self.span == other.span
      && self.rotate_layout == other.rotate_layout
      && self.clips() == other.clips()
  }

  /// Whether any of `left`, `top`, `right` and `bottom` is set to a
  /// finite number, which takes the widget out of its parent's flow.
  pub(crate) fn absolute(&self) -> bool {
    [self.left, self.top, self.right, self.bottom]
      .into_iter()
      .flatten()
      .any(f32::is_finite)
  }

  /// Whether the two styles differ at most in opacity and transform, which
  /// the renderer blends a widget's layer through.
  pub(crate) fn same_but_layering(&self, other: &Style) -> bool {
    let layered = Style {
      opacity: other.opacity,
      translate: other.translate,
      scale: other.scale,
      rotate: other.rotate,
      origin: other.origin,
      perspective: other.perspective,
      rotate_x: other.rotate_x,
      rotate_y: other.rotate_y,
      translate_z: other.translate_z,
      transform_3d: other.transform_3d,
      ..*self
    };
    layered == *other
  }

  /// Whether the two styles hand text inside the same color and lines.
  pub(crate) fn inherits_like(&self, other: &Style) -> bool {
    self.color == other.color
      && self.underline == other.underline
      && self.strikethrough == other.strikethrough
  }

  /// Whether the two styles move the widget the same way where it is
  /// drawn.
  pub(crate) fn same_transform(&self, other: &Style) -> bool {
    self.translate == other.translate
      && self.scale == other.scale
      && self.rotate == other.rotate
      && self.origin == other.origin
      && self.perspective == other.perspective
      && self.rotate_x == other.rotate_x
      && self.rotate_y == other.rotate_y
      && self.translate_z == other.translate_z
      && self.transform_3d == other.transform_3d
  }

  /// Whether this style uses 3D perspective fields that need a planar
  /// [`Projective`] transform rather than a 2D [`Affine`].
  pub(crate) fn has_3d(&self) -> bool {
    let nonzero_deg =
      |v: Option<f32>| v.is_some_and(|d| d.is_finite() && d.rem_euclid(360.0) != 0.0);
    let nonzero = |v: Option<f32>| v.is_some_and(|n| n.is_finite() && n != 0.0);
    nonzero_deg(self.rotate_x)
      || nonzero_deg(self.rotate_y)
      || nonzero(self.translate_z)
      || self
        .transform_3d
        .is_some_and(|m| m != Matrix4::IDENTITY && m.cols.iter().flatten().all(|n| n.is_finite()))
  }

  /// The planar projective transform for a widget with 3D transform fields,
  /// including a slide's `displace`, or `None` when the widget is purely 2D.
  pub(crate) fn projective(&self, rect: Rect, displace: Point) -> Option<Projective> {
    let matrix = self.matrix_3d(rect, displace)?;
    Some(Projective::from_matrix4(&matrix))
  }

  pub(crate) fn center_depth(&self, rect: Rect) -> f32 {
    let Some(matrix) = self.matrix_3d(rect, Point::default()) else {
      return 0.0;
    };
    let (x, y) = (rect.x + rect.width / 2.0, rect.y + rect.height / 2.0);
    let [first, second, _, last] = matrix.cols;
    let w = first[3] * x + second[3] * y + last[3];
    let depth = (first[2] * x + second[2] * y + last[2]) / w;
    if w > 0.0 && depth.is_finite() {
      depth + 0.0
    } else {
      0.0
    }
  }

  fn matrix_3d(&self, rect: Rect, displace: Point) -> Option<Matrix4> {
    if !self.has_3d() {
      return None;
    }
    let finite = |value: f32, default: f32| if value.is_finite() { value } else { default };
    let origin = self.origin.unwrap_or(Point::new(0.5, 0.5));
    let ox = rect.x + finite(origin.x, 0.5) * rect.width;
    let oy = rect.y + finite(origin.y, 0.5) * rect.height;
    let translate = self.translate.unwrap_or_default();
    let (tx, ty) = (
      finite(translate.x, 0.0) + displace.x,
      finite(translate.y, 0.0) + displace.y,
    );
    let scale = finite(self.scale.unwrap_or(1.0), 1.0);
    let rz = finite(self.rotate.unwrap_or(0.0), 0.0);
    let rx = finite(self.rotate_x.unwrap_or(0.0), 0.0);
    let ry = finite(self.rotate_y.unwrap_or(0.0), 0.0);
    let tz = finite(self.translate_z.unwrap_or(0.0), 0.0);
    let persp = finite(self.perspective.unwrap_or(0.0), 0.0);

    let mut mat = Matrix4::translate(-ox, -oy, 0.0);
    if scale != 1.0 {
      mat = mat.then(Matrix4::scale(scale, scale, 1.0));
    }
    if rz.rem_euclid(360.0) != 0.0 {
      mat = mat.then(Matrix4::rotate_z(rz));
    }
    if rx.rem_euclid(360.0) != 0.0 {
      mat = mat.then(Matrix4::rotate_x(rx));
    }
    if ry.rem_euclid(360.0) != 0.0 {
      mat = mat.then(Matrix4::rotate_y(ry));
    }
    if tz != 0.0 {
      mat = mat.then(Matrix4::translate(0.0, 0.0, tz));
    }
    if let Some(extra) = self.transform_3d
      && extra.cols.iter().flatten().all(|n| n.is_finite())
    {
      mat = mat.then(extra);
    }
    if persp > 0.0 {
      mat = mat.then(Matrix4::perspective(persp));
    }
    Some(mat.then(Matrix4::translate(ox + tx, oy + ty, 0.0)))
  }

  /// Where this style moves a widget laid out at `rect`, from its own
  /// coordinates into its parent's, or `None` when it doesn't. It is
  /// scaled and turned around its origin, then translated. A number that
  /// isn't finite counts as unset.
  pub(crate) fn transform(&self, rect: Rect) -> Option<Affine> {
    let finite = |value: f32, default: f32| if value.is_finite() { value } else { default };
    let translate = self.translate.unwrap_or_default();
    let (x, y) = (finite(translate.x, 0.0), finite(translate.y, 0.0));
    let scale = finite(self.scale.unwrap_or(1.0), 1.0);
    let degrees = finite(self.rotate.unwrap_or(0.0), 0.0).rem_euclid(360.0);
    if x == 0.0 && y == 0.0 && scale == 1.0 && degrees == 0.0 {
      return None;
    }
    // Quarter turns are exact, so a chevron turned over stays crisp.
    let (sin, cos) = match degrees {
      90.0 => (1.0, 0.0),
      180.0 => (0.0, -1.0),
      270.0 => (-1.0, 0.0),
      _ => degrees.to_radians().sin_cos(),
    };
    let origin = self.origin.unwrap_or(Point::new(0.5, 0.5));
    let ox = rect.x + finite(origin.x, 0.5) * rect.width;
    let oy = rect.y + finite(origin.y, 0.5) * rect.height;
    // A point p goes to origin + turn(scale(p - origin)) + translate.
    let (sx, ky, kx, sy) = (cos * scale, sin * scale, -sin * scale, cos * scale);
    // One too large for f32 maps every area to an empty one, so it is
    // drawn nowhere and never hit.
    Some(Affine {
      sx,
      ky,
      kx,
      sy,
      tx: ox + x - (sx * ox + kx * oy),
      ty: oy + y - (ky * ox + sy * oy),
    })
  }
}

/// `Option::or`, which isn't a `const fn` on stable Rust.
const fn or<T: Copy>(first: Option<T>, second: Option<T>) -> Option<T> {
  match first {
    Some(value) => Some(value),
    None => second,
  }
}

impl Style {
  /// The paint fields partway from `self` to `to`, each group as far as
  /// its own entry in `ts` says, by its position in [`Property`]'s list;
  /// every other field is `to`'s. A
  /// field only one side sets fades from or to nothing: a color from or to
  /// its transparent self, a border from or to 0 wide. A text color only
  /// one sets changes at once, as the other comes from an ancestor.
  /// Gradients of different shapes or numbers of colors, or where only one
  /// sets a radius, change at once. An unset translate is 0, scale 1,
  /// rotate 0 and origin the middle.
  pub(crate) fn lerp(&self, to: &Style, ts: [f32; Property::COUNT]) -> Style {
    let at = |property: Property| ts[property as usize];
    let color = |from: Option<Color>, to: Option<Color>, t: f32| match (from, to) {
      (Some(from), Some(to)) => Some(from.lerp(&to, t)),
      (None, Some(to)) => Some(Color::rgba(to.r, to.g, to.b, 0).lerp(&to, t)),
      (Some(from), None) => Some(from.lerp(&Color::rgba(from.r, from.g, from.b, 0), t)),
      (None, None) => None,
    };
    let edge = at(Property::Border);
    let border = match (self.border, to.border) {
      (Some(from), Some(end)) => Some(from.lerp(&end, edge)),
      (None, Some(end)) => Some(end.clear().lerp(&end, edge)),
      (Some(from), None) => Some(from.lerp(&from.clear(), edge)),
      (None, None) => None,
    };
    let moved = at(Property::Transform);
    let number = |from: Option<f32>, to: Option<f32>, none: f32, t: f32| match (from, to) {
      (None, None) => None,
      (from, to) => Some(from.unwrap_or(none).lerp(&to.unwrap_or(none), t)),
    };
    let point = |from: Option<Point>, to: Option<Point>, none: Point| match (from, to) {
      (None, None) => None,
      (from, to) => Some(from.unwrap_or(none).lerp(&to.unwrap_or(none), moved)),
    };
    let blend = at(Property::Gradient);
    let gradient = match (self.gradient, to.gradient) {
      (Some(from), Some(end)) => from.blend(&end, blend).or(to.gradient),
      (None, Some(end)) => end.clear().blend(&end, blend),
      (Some(from), None) => from.blend(&from.clear(), blend),
      (None, None) => None,
    };
    let cast = at(Property::Shadow);
    let shadow = match (self.shadow, to.shadow) {
      (Some(from), Some(end)) => Some(from.lerp(&end, cast)),
      (None, Some(end)) => Some(end.clear().lerp(&end, cast)),
      (Some(from), None) => Some(from.lerp(&from.clear(), cast)),
      (None, None) => None,
    };
    Style {
      background: color(self.background, to.background, at(Property::Background)),
      gradient,
      shadow,
      color: match (self.color, to.color) {
        (Some(from), Some(to)) => Some(from.lerp(&to, at(Property::Color))),
        _ => to.color,
      },
      border,
      radius: match (self.radius, to.radius) {
        (None, None) => None,
        (from, to) => Some(
          from
            .unwrap_or_default()
            .lerp(&to.unwrap_or_default(), at(Property::Radius)),
        ),
      },
      opacity: number(self.opacity, to.opacity, 1.0, at(Property::Opacity)),
      translate: point(self.translate, to.translate, Point::default()),
      scale: number(self.scale, to.scale, 1.0, moved),
      rotate: number(self.rotate, to.rotate, 0.0, moved),
      origin: point(self.origin, to.origin, Point::new(0.5, 0.5)),
      perspective: match (self.perspective, to.perspective) {
        (Some(from), Some(to)) => Some(from.lerp(&to, moved)),
        _ => to.perspective,
      },
      rotate_x: number(self.rotate_x, to.rotate_x, 0.0, moved),
      rotate_y: number(self.rotate_y, to.rotate_y, 0.0, moved),
      translate_z: number(self.translate_z, to.translate_z, 0.0, moved),
      transform_3d: match (self.transform_3d, to.transform_3d) {
        (None, None) => None,
        (from, to) => Some(
          from
            .unwrap_or(Matrix4::IDENTITY)
            .lerp(&to.unwrap_or(Matrix4::IDENTITY), moved),
        ),
      },
      ..*to
    }
  }
}
