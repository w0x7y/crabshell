//! sRGB [`Color`] with const constructors, hex/HSL helpers, and serde support.

use std::fmt;
use std::str::FromStr;

use serde::de::{self, MapAccess, Visitor};
use serde::{Deserialize, Deserializer, Serialize, Serializer};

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
