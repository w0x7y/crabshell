//! The widgets, and the [`Widget`] trait they share.
//!
//! A widget value is only a description. Nothing happens until its window is
//! created: then each description becomes a node in the window's tree, and
//! each closure property becomes an effect that updates that node.

use std::hash::Hash;
use std::path::PathBuf;
use std::rc::Rc;
use std::time::Duration;

use crabshell_reactive::{Memo, Signal};

use crate::cx::Cx;
use crate::dnd::DragContent;
use crate::geometry::{Point, Rect, Size};
use crate::image::ImageTransition;
use crate::input::{
  CursorShape, Drag, DragValue, DropTarget, Handler, Handlers, LinkHandler, Pinch, PointerButton,
  Wheel,
};
use crate::keyboard::KeyEvent;
use crate::keyed::{self, KeyedList, KeyedMount};
use crate::prop::{IntoProp, Prop};
use crate::rich::Span;
use crate::screencopy::ScreencopyProps;
use crate::scroll::ScrollProps;
use crate::style::{Color, Style};
use crate::text_input::InputProps;

/// Something that can be placed in a window: one of this crate's widgets, or
/// a type of your own that is made of them.
///
/// To make your own, return another widget's element. Calling
/// `into_element` on a container describes everything inside it too, so the
/// result is plain data:
///
/// ```
/// use crabshell_ui::{Element, Row, Text, Widget};
///
/// struct Greeting;
///
/// impl Widget for Greeting {
///     fn into_element(self: Box<Self>) -> Element {
///         Box::new(Row::new().gap(4).child(Text::new("hello")).child(Text::new("world")))
///             .into_element()
///     }
/// }
/// ```
pub trait Widget: 'static {
  /// Turns the description, and everything inside it, into the element
  /// the window builds nodes from. It runs when the window is created or a
  /// list item first appears, before the window's tree is touched and
  /// without recording what it reads, so it only describes.
  fn into_element(self: Box<Self>) -> Element;
}

/// So a child kept boxed can be handed on as one.
impl Widget for Box<dyn Widget> {
  fn into_element(self: Box<Self>) -> Element {
    (*self).into_element()
  }
}

/// What a [`Widget`] turns into: plain data, with every child already turned
/// into its element. Only this crate's widgets create one.
pub struct Element {
  pub(crate) name: &'static str,
  pub(crate) common: Common,
  pub(crate) kind: ElementKind,
  pub(crate) children: Vec<ElementChild>,
}

pub(crate) enum ElementKind {
  Flex(FlexProps),
  Grid(GridProps),
  Stack,
  Spacer,
  Text(TextProps),
  Icon(IconProps),
  // Boxed: a prop for each filter makes it large.
  Image(Box<ImageProps>),
  Capture(ScreencopyProps),
  Canvas(Box<dyn FnMut(&mut crate::canvas::Pen)>),
  Shader(Box<crate::shader::ShaderProps>),
  // Boxed: a button's handlers make it the largest by far.
  Button(Box<ButtonProps>),
  // Boxed: its scroll bar's style makes it large.
  Scroll(Box<ScrollProps>),
  Input(Box<InputProps>),
}

/// What every widget takes besides its own properties.
#[derive(Default)]
pub(crate) struct Common {
  pub(crate) style: Option<Prop<Style>>,
  pub(crate) visible: Option<Prop<bool>>,
  pub(crate) geometry: Option<Signal<Rect>>,
  pub(crate) mapped_geometry: Option<Signal<Rect>>,
  pub(crate) measured: Option<Signal<Size>>,
  pub(crate) accessible_name: Option<Prop<String>>,
  pub(crate) mask_region: Option<Prop<Option<crate::Region>>>,
  /// Told the widget's size after each layout that changes it, with the
  /// tree released. Lists measure their rows with it; configs have
  /// `geometry`.
  pub(crate) measure: Option<Measure>,
}

/// What a list runs with a row's size after a layout changes it.
pub(crate) type Measure = Rc<dyn Fn(Size)>;

/// One entry of a container's child list: a single widget, or a keyed list
/// that grows and shrinks.
pub(crate) enum Child {
  One(Box<dyn Widget>),
  Keyed(KeyedList),
}

/// A [`Child`] with its widget turned into an element.
pub(crate) enum ElementChild {
  One(Box<Element>),
  Keyed(KeyedMount),
}

/// Turns every child widget into its element, which does the same for its
/// own children.
pub(crate) fn describe(children: Vec<Child>) -> Vec<ElementChild> {
  children
    .into_iter()
    .map(|child| match child {
      Child::One(widget) => ElementChild::One(Box::new(widget.into_element())),
      Child::Keyed(list) => ElementChild::Keyed(list.into_mount()),
    })
    .collect()
}

pub(crate) struct FlexProps {
  pub(crate) column: bool,
  /// Takes the room left in its parent, like a spacer. Only `Menu` sets
  /// it, so an entry's row fills its button.
  pub(crate) grow: bool,
  pub(crate) gap: Option<Prop<u32>>,
  pub(crate) padding_vertical: Option<Prop<u32>>,
  pub(crate) padding_horizontal: Option<Prop<u32>>,
  pub(crate) align: Option<Prop<Align>>,
  pub(crate) justify: Option<Prop<Justify>>,
  pub(crate) wrap: Option<Prop<bool>>,
  pub(crate) reverse: Option<Prop<bool>>,
  /// Overrides `column` with a binding, for a list that turns.
  pub(crate) column_binding: Option<Prop<bool>>,
}

pub(crate) struct GridProps {
  pub(crate) columns: Option<Prop<u32>>,
  pub(crate) gap: Option<Prop<u32>>,
  pub(crate) row_gap: Option<Prop<u32>>,
  pub(crate) column_gap: Option<Prop<u32>>,
  pub(crate) padding_vertical: Option<Prop<u32>>,
  pub(crate) padding_horizontal: Option<Prop<u32>>,
}

pub(crate) struct TextProps {
  /// The plain text, or for a rich text `None` and its spans.
  pub(crate) text: Option<Prop<String>>,
  pub(crate) spans: Option<Prop<Vec<Span>>>,
  /// A glyph text's glyph name.
  pub(crate) glyph: Option<Prop<String>>,
  pub(crate) elide: Option<Prop<Elide>>,
  pub(crate) trim: Option<Prop<Trim>>,
  pub(crate) overflows: Option<Signal<bool>>,
  pub(crate) max_lines: Option<Prop<u32>>,
  pub(crate) selectable: Option<Prop<bool>>,
  pub(crate) on_link: Option<LinkHandler>,
  pub(crate) link_hover_color: Option<Prop<Option<Color>>>,
}

pub(crate) struct IconProps {
  pub(crate) source: Prop<IconSource>,
  pub(crate) fallback: Option<Prop<IconSource>>,
  pub(crate) size: Option<Prop<u32>>,
  pub(crate) tint: Option<Prop<Option<Color>>>,
}

pub(crate) struct ImageProps {
  pub(crate) source: Prop<IconSource>,
  pub(crate) width: Option<Prop<u32>>,
  pub(crate) height: Option<Prop<u32>>,
  pub(crate) fit: Option<Prop<Fit>>,
  pub(crate) filters: Option<Prop<ImageFilters>>,
  pub(crate) tint: Option<Prop<Option<Color>>>,
  pub(crate) brightness: Option<Prop<f32>>,
  pub(crate) contrast: Option<Prop<f32>>,
  pub(crate) saturation: Option<Prop<f32>>,
  pub(crate) blur: Option<Prop<f32>>,
  pub(crate) pixelate: Option<Prop<f32>>,
  pub(crate) halftone: Option<Prop<f32>>,
  pub(crate) min_dot: Option<Prop<f32>>,
  pub(crate) dither: Option<Prop<u32>>,
  pub(crate) dither_mode: Option<Prop<Dither>>,
  pub(crate) decode_size: Option<Prop<Option<(u32, u32)>>>,
  pub(crate) wash: Option<Prop<Option<Color>>>,
  pub(crate) thumbnail: Option<Prop<Option<(u32, u32)>>>,
  pub(crate) preload: Option<Prop<bool>>,
  pub(crate) playing: Option<Prop<bool>>,
  pub(crate) transition: Option<Prop<ImageTransition>>,
  pub(crate) status: Option<Signal<crate::ImageStatus>>,
}

/// The filters an [`Image`] is drawn through, for the renderer. Each
/// number is finite and at least 0, and the default changes nothing.
#[derive(Clone, Copy, Debug, PartialEq)]
#[non_exhaustive]
pub struct ImageFilters {
  /// The color every pixel is painted in, keeping its alpha.
  pub tint: Option<Color>,
  /// Scales each color channel, as CSS's `brightness()`.
  pub brightness: f32,
  /// Moves each channel from or toward the middle gray, as CSS's
  /// `contrast()`.
  pub contrast: f32,
  /// Moves each color from or toward its gray, as CSS's `saturate()`.
  pub saturation: f32,
  /// A Gaussian blur's standard deviation in logical pixels, as CSS's
  /// `blur()`.
  pub blur: f32,
  /// The side of the blocks [`Image::pixelate`] fills with each block's
  /// middle pixel, in logical pixels; 0 is off.
  pub pixelate: f32,
  /// How far apart [`Image::halftone`]'s dots are, in logical pixels; 0
  /// is off.
  pub halftone: f32,
  /// The least diameter of a halftone dot whose cell the picture shows
  /// in, from [`Image::min_dot`], in logical pixels; 0 is none.
  pub min_dot: f32,
  /// The levels per channel [`Image::dither`] leaves, 2 to 255; 0 is
  /// off.
  pub dither: u32,
  /// How [`Image::dither`] spreads the rounding, from
  /// [`Image::dither_mode`].
  pub dither_mode: Dither,
  /// The most logical pixels across and down the picture is made at
  /// before the other filters run, from [`Image::decode_size`]; a side of
  /// 0 doesn't limit that side.
  pub decode_size: Option<(u32, u32)>,
  /// The color [`Image::wash`] lays over the picture at its alpha.
  pub wash: Option<Color>,
  /// The box, in logical pixels, whose freedesktop thumbnail
  /// [`Image::thumbnail`] reads the picture from.
  pub thumbnail: Option<(u32, u32)>,
}

/// `value` if it is finite and above 0, 0 if it is finite and not, and
/// `unset` otherwise. Never -0, so equal filters hash alike.
pub(crate) const fn filter_value(value: f32, unset: f32) -> f32 {
  if !value.is_finite() {
    unset
  } else if value > 0.0 {
    value
  } else {
    0.0
  }
}

/// One level, or 256 and up, leaves nothing to dither.
pub(crate) const fn dither_levels(value: u32) -> u32 {
  if value >= 2 && value <= 255 { value } else { 0 }
}

impl ImageFilters {
  /// No filters: draws the picture as it is.
  pub const fn new() -> ImageFilters {
    ImageFilters {
      tint: None,
      brightness: 1.0,
      contrast: 1.0,
      saturation: 1.0,
      blur: 0.0,
      pixelate: 0.0,
      halftone: 0.0,
      min_dot: 0.0,
      dither: 0,
      dither_mode: Dither::Ordered,
      decode_size: None,
      wash: None,
      thumbnail: None,
    }
  }

  /// Paints every pixel in `tint`, keeping its alpha, as [`Image::tint`] does.
  pub const fn tint(self, tint: Color) -> ImageFilters {
    ImageFilters {
      tint: Some(tint),
      ..self
    }
  }

  /// Scales the colors, as [`Image::brightness`] does: 1 leaves them, 0 is
  /// black and 2 twice as bright.
  pub const fn brightness(self, brightness: f32) -> ImageFilters {
    ImageFilters {
      brightness: filter_value(brightness, 1.0),
      ..self
    }
  }

  /// Sets the contrast, as [`Image::contrast`] does: 1 leaves the colors, 0
  /// is middle gray and more than 1 is stronger.
  pub const fn contrast(self, contrast: f32) -> ImageFilters {
    ImageFilters {
      contrast: filter_value(contrast, 1.0),
      ..self
    }
  }

  /// Sets the saturation, as [`Image::saturation`] does: 1 leaves the
  /// colors, 0 is gray and more than 1 is more vivid.
  pub const fn saturation(self, saturation: f32) -> ImageFilters {
    ImageFilters {
      saturation: filter_value(saturation, 1.0),
      ..self
    }
  }

  /// Lays `color` over the picture at its alpha, as [`Image::wash`] does.
  pub const fn wash(self, color: Color) -> ImageFilters {
    ImageFilters {
      wash: Some(color),
      ..self
    }
  }

  /// Blurs the picture by a Gaussian of standard deviation `blur` logical
  /// pixels, as [`Image::blur`] does.
  pub const fn blur(self, blur: f32) -> ImageFilters {
    ImageFilters {
      blur: filter_value(blur, 0.0),
      ..self
    }
  }

  /// Fills square blocks `size` logical pixels a side with each block's
  /// middle pixel, as [`Image::pixelate`] does.
  pub const fn pixelate(self, size: f32) -> ImageFilters {
    ImageFilters {
      pixelate: filter_value(size, 0.0),
      ..self
    }
  }

  /// Redraws the picture as round dots `cell` logical pixels apart, as
  /// [`Image::halftone`] does.
  pub const fn halftone(self, cell: f32) -> ImageFilters {
    ImageFilters {
      halftone: filter_value(cell, 0.0),
      ..self
    }
  }

  /// Gives every halftone dot where the picture shows at least `diameter`
  /// logical pixels across, as [`Image::min_dot`] does.
  pub const fn min_dot(self, diameter: f32) -> ImageFilters {
    ImageFilters {
      min_dot: filter_value(diameter, 0.0),
      ..self
    }
  }

  /// Reduces each channel to `levels` evenly spaced values with dithering,
  /// 2 to 255, as [`Image::dither`] does.
  pub const fn dither(self, levels: u32) -> ImageFilters {
    ImageFilters {
      dither: dither_levels(levels),
      ..self
    }
  }

  /// Picks how [`dither`](ImageFilters::dither) spreads rounding, as
  /// [`Image::dither_mode`] does.
  pub const fn dither_mode(self, mode: Dither) -> ImageFilters {
    ImageFilters {
      dither_mode: mode,
      ..self
    }
  }

  /// Makes the picture at most `size` logical pixels before filters run, as
  /// [`Image::decode_size`] does.
  pub const fn decode_size(self, size: (u32, u32)) -> ImageFilters {
    ImageFilters {
      decode_size: Some(size),
      ..self
    }
  }

  /// Reads the picture from its freedesktop thumbnail for a box of `size`
  /// logical pixels, as [`Image::thumbnail`] does.
  pub const fn thumbnail(self, size: (u32, u32)) -> ImageFilters {
    ImageFilters {
      thumbnail: Some(size),
      ..self
    }
  }

  /// Keeps every number finite and at least 0 (never -0) and `dither` in
  /// 2..=255 or 0, so a struct literal obeys the same bounds as the builders.
  pub(crate) const fn sanitized(self) -> ImageFilters {
    ImageFilters {
      brightness: filter_value(self.brightness, 1.0),
      contrast: filter_value(self.contrast, 1.0),
      saturation: filter_value(self.saturation, 1.0),
      blur: filter_value(self.blur, 0.0),
      pixelate: filter_value(self.pixelate, 0.0),
      halftone: filter_value(self.halftone, 0.0),
      min_dot: filter_value(self.min_dot, 0.0),
      dither: dither_levels(self.dither),
      ..self
    }
  }

  /// This value with every field named in `mask` kept from `current`.
  pub(crate) const fn keeping(self, current: ImageFilters, mask: u16) -> ImageFilters {
    if mask == 0 {
      return self;
    }
    ImageFilters {
      tint: if mask & (1 << 0) != 0 {
        current.tint
      } else {
        self.tint
      },
      brightness: if mask & (1 << 1) != 0 {
        current.brightness
      } else {
        self.brightness
      },
      contrast: if mask & (1 << 2) != 0 {
        current.contrast
      } else {
        self.contrast
      },
      saturation: if mask & (1 << 3) != 0 {
        current.saturation
      } else {
        self.saturation
      },
      blur: if mask & (1 << 4) != 0 {
        current.blur
      } else {
        self.blur
      },
      pixelate: if mask & (1 << 5) != 0 {
        current.pixelate
      } else {
        self.pixelate
      },
      halftone: if mask & (1 << 6) != 0 {
        current.halftone
      } else {
        self.halftone
      },
      min_dot: if mask & (1 << 7) != 0 {
        current.min_dot
      } else {
        self.min_dot
      },
      dither: if mask & (1 << 8) != 0 {
        current.dither
      } else {
        self.dither
      },
      dither_mode: if mask & (1 << 9) != 0 {
        current.dither_mode
      } else {
        self.dither_mode
      },
      decode_size: if mask & (1 << 10) != 0 {
        current.decode_size
      } else {
        self.decode_size
      },
      wash: if mask & (1 << 11) != 0 {
        current.wash
      } else {
        self.wash
      },
      thumbnail: if mask & (1 << 12) != 0 {
        current.thumbnail
      } else {
        self.thumbnail
      },
    }
  }
}

impl Default for ImageFilters {
  fn default() -> ImageFilters {
    ImageFilters::new()
  }
}

/// How [`Image::dither`] spreads each pixel's rounding to its levels.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
#[non_exhaustive]
pub enum Dither {
  /// An 8x8 Bayer pattern tied to each pixel's place, so it stays put
  /// while the picture changes, as an animation or a binding's wash.
  #[default]
  Ordered,
  /// Floyd–Steinberg error diffusion, Qt's default: each rounding is
  /// carried to the next pixels, so no pattern repeats, but any change
  /// moves the whole grain after it.
  Diffuse,
}

/// How an [`Image`] fills its box when their shapes differ, as CSS's
/// `object-fit`.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
#[non_exhaustive]
pub enum Fit {
  /// Stretched to the box. The default.
  #[default]
  Fill,
  /// As large as fits whole, centered, keeping its shape.
  Contain,
  /// Covering the whole box, centered, keeping its shape; what sticks out
  /// is cut off.
  Cover,
}

pub(crate) struct ButtonProps {
  pub(crate) hover_style: Option<Prop<Style>>,
  pub(crate) pressed_style: Option<Prop<Style>>,
  pub(crate) focus_style: Option<Prop<Style>>,
  pub(crate) hovered: Option<Signal<bool>>,
  pub(crate) pressed: Option<Signal<bool>>,
  pub(crate) position: Option<Signal<Option<Point>>>,
  pub(crate) enabled: Option<Prop<bool>>,
  pub(crate) focus: Option<Prop<bool>>,
  pub(crate) cursor: Option<Prop<CursorShape>>,
  pub(crate) drag_data: Option<Prop<Option<DragValue>>>,
  pub(crate) drop_hovered: Option<Signal<bool>>,
  pub(crate) handlers: Handlers,
  /// Set by a slider on its body, for a screen reader.
  pub(crate) value: Option<crate::slider::Range>,
}

/// How a [`Row`] or [`Column`] places children across its direction: up and
/// down in a row, left and right in a column. As a child's own
/// [`Style::align_self`] and [`Style::justify_self`], it also places the
/// child in a [`Stack`]'s or grid's cell: start is the top or the left.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Align {
  /// At the start: the top of a row, the left of a column.
  Start,
  /// In the middle.
  Center,
  /// At the end: the bottom of a row, the right of a column.
  End,
  /// Stretched to fill. The default, as in CSS.
  #[default]
  Stretch,
}

/// How a [`Row`] or [`Column`] places children along its direction when
/// they don't fill it.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Justify {
  /// Packed at the start. The default.
  #[default]
  Start,
  /// Packed in the middle.
  Center,
  /// Packed at the end.
  End,
  /// The first child at the start, the last at the end, equal space between.
  SpaceBetween,
  /// Equal space around each child.
  SpaceAround,
  /// Equal space between children and at both ends.
  SpaceEvenly,
}

/// What an [`Icon`] or an [`Image::from_source`] shows.
#[derive(Clone)]
#[non_exhaustive]
pub enum IconSource {
  /// A freedesktop icon name such as `"audio-volume-high"`, looked up in
  /// the icon theme.
  Name(String),
  /// An SVG or PNG file; for an [`Image`], any file [`Image::new`]
  /// reads.
  File(PathBuf),
  /// Raw pixels, as a tray item or a notification sends them.
  Pixels(IconPixels),
  /// An encoded file's bytes compiled into the config, such as
  /// `include_bytes!("../assets/wall.png")`, read as that file would be,
  /// its format told by its first bytes. Two are equal when they are the
  /// same bytes in memory, so comparing never reads them.
  Bytes(&'static [u8]),
}

impl IconSource {
  /// What an icon string from another program names, as a desktop entry's
  /// `Icon` key or a notification's icon writes it: a file for an
  /// absolute path or a local `file://` URI, its `%xx` escapes undone, a
  /// theme icon for a plain name, and `None` for an empty string, a
  /// relative path, another URI or a malformed escape.
  pub fn parse(text: &str) -> Option<IconSource> {
    if text.starts_with('/') {
      return Some(IconSource::File(text.into()));
    }
    if text.starts_with("file://") {
      return file_path(text).map(IconSource::File);
    }
    let named = !text.is_empty() && !text.contains('/');
    named.then(|| IconSource::Name(text.to_owned()))
  }

  /// Pixel art drawn from `rows`, one character per pixel, each the
  /// color `palette` gives it; `.`, a space and a character the palette
  /// lacks are clear, and a short row is padded clear. It is drawn with
  /// hard edges, an [`Icon`] in whole pixels per cell. Both are usually
  /// `const` items: the pixels are made once per pair and shared after.
  /// Art over 256 pixels a side is refused, logged, and draws nothing.
  ///
  /// ```
  /// use crabshell_ui::{Color, Icon, IconSource};
  ///
  /// const HEART: &[&str] = &[".#.#.", "#####", ".###.", "..#.."];
  /// const RED: &[(char, Color)] = &[('#', Color::rgb(0xf3, 0x8b, 0xa8))];
  ///
  /// let heart = Icon::new(IconSource::pixels(HEART, RED)).size(10);
  /// ```
  pub fn pixels(rows: &'static [&'static str], palette: &'static [(char, Color)]) -> IconSource {
    thread_local! {
      static PARSED: std::cell::RefCell<std::collections::HashMap<[usize; 4], IconPixels>> =
        Default::default();
    }
    // Static data lives forever, so its address names it.
    let key = [
      rows.as_ptr() as usize,
      rows.len(),
      palette.as_ptr() as usize,
      palette.len(),
    ];
    let parsed = PARSED.with_borrow_mut(|parsed| {
      parsed
        .entry(key)
        .or_insert_with(|| pixel_art(rows, palette))
        .clone()
    });
    IconSource::Pixels(parsed)
  }
}

/// The most pixels a side [`IconSource::pixels`] takes.
const MAX_ART_SIDE: usize = 256;

/// `rows` in `palette`'s colors as ARGB pixels.
fn pixel_art(rows: &[&str], palette: &[(char, Color)]) -> IconPixels {
  let width = rows
    .iter()
    .map(|row| row.chars().count())
    .max()
    .unwrap_or(0);
  if width > MAX_ART_SIDE || rows.len() > MAX_ART_SIDE {
    tracing::error!(
      width,
      height = rows.len(),
      "pixel art over {MAX_ART_SIDE} pixels a side is refused, so it draws nothing"
    );
    return IconPixels {
      width: 0,
      height: 0,
      data: Rc::from([]),
      pixel_art: true,
    };
  }
  let mut data = Vec::with_capacity(width * rows.len() * 4);
  for row in rows {
    let mut cells = row.chars();
    for _ in 0..width {
      let cell = cells.next().unwrap_or('.');
      let color = palette
        .iter()
        .find(|(key, _)| *key == cell)
        .map(|(_, c)| *c);
      if color.is_none() && cell != '.' && cell != ' ' {
        tracing::warn!("pixel art uses {cell:?}, which its palette lacks, so it is clear");
      }
      let Color { r, g, b, a } = color.unwrap_or(Color::rgba(0, 0, 0, 0));
      data.extend([a, r, g, b]);
    }
  }
  // Both sides are at most 256, so they fit.
  IconPixels {
    width: width as u32,
    height: rows.len() as u32,
    data: data.into(),
    pixel_art: true,
  }
}

/// The path a local `file://` URI names, with its `%xx` escapes undone.
fn file_path(uri: &str) -> Option<PathBuf> {
  use std::os::unix::ffi::OsStringExt;
  let path = uri.strip_prefix("file://")?;
  if !path.starts_with('/') {
    return None;
  }
  let mut bytes = Vec::with_capacity(path.len());
  let mut rest = path.bytes();
  while let Some(byte) = rest.next() {
    if byte != b'%' {
      bytes.push(byte);
      continue;
    }
    let mut digit = || char::from(rest.next()?).to_digit(16);
    let (high, low) = (digit()?, digit()?);
    // Two hex digits, so at most 255.
    bytes.push((high * 16 + low) as u8);
  }
  Some(PathBuf::from(std::ffi::OsString::from_vec(bytes)))
}

impl PartialEq for IconSource {
  fn eq(&self, other: &IconSource) -> bool {
    match (self, other) {
      (IconSource::Name(a), IconSource::Name(b)) => a == b,
      (IconSource::File(a), IconSource::File(b)) => a == b,
      (IconSource::Pixels(a), IconSource::Pixels(b)) => a == b,
      (IconSource::Bytes(a), IconSource::Bytes(b)) => std::ptr::eq(*a, *b),
      _ => false,
    }
  }
}

impl std::fmt::Debug for IconSource {
  fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
    match self {
      IconSource::Name(name) => f.debug_tuple("Name").field(name).finish(),
      IconSource::File(path) => f.debug_tuple("File").field(path).finish(),
      IconSource::Pixels(pixels) => f.debug_tuple("Pixels").field(pixels).finish(),
      IconSource::Bytes(data) => write!(f, "Bytes({} bytes)", data.len()),
    }
  }
}

/// Raw icon pixels: ARGB32 in network byte order (A, R, G, B bytes), row
/// by row, as the StatusNotifierItem spec sends them.
#[derive(Clone, Debug, PartialEq)]
#[non_exhaustive]
pub struct IconPixels {
  /// Width in pixels.
  pub width: u32,
  /// Height in pixels.
  pub height: u32,
  /// `width * height * 4` bytes. Shared, so the same icon isn't copied.
  pub data: Rc<[u8]>,
  /// Drawn as pixel art, with hard edges, instead of smoothly scaled:
  /// what [`IconSource::pixels`] makes.
  pub pixel_art: bool,
}

impl IconPixels {
  /// Raw ARGB32 icon pixels in network byte order, smoothly scaled by default.
  pub fn new(width: u32, height: u32, data: Rc<[u8]>) -> IconPixels {
    IconPixels {
      width,
      height,
      data,
      pixel_art: false,
    }
  }

  /// Marks the pixels as pixel art (nearest-neighbor scaling) or smooth.
  pub fn pixel_art(mut self, pixel_art: bool) -> IconPixels {
    self.pixel_art = pixel_art;
    self
  }
}

/// The methods every container has: `child`, `children_keyed`,
/// `child_when`, `exit` and `displaced`.
macro_rules! container_methods {
  () => {
    /// Adds `child` after the children added so far.
    pub fn child(mut self, child: impl Widget) -> Self {
      self.children.push(Child::One(Box::new(child)));
      self
    }

    /// Adds one child per item, after the children added so far.
    ///
    /// `items` runs in an effect, so the list updates when a signal it
    /// read changes. `key` names each item. `view` builds the child for
    /// a key the first time it appears, and that child is kept while
    /// its key stays in the list, even if it moves. `view` receives the
    /// item's [`Cx`] and a [`Memo`] that updates when that item's value
    /// changes. When a key leaves the list, its child and everything
    /// created in `view` are freed, at once or after an
    /// [`exit`](Self::exit). If two items share a key, only the first is
    /// shown and the duplicate is logged.
    pub fn children_keyed<T, K, W>(
      mut self,
      items: impl FnMut() -> Vec<T> + 'static,
      key: impl FnMut(&T) -> K + 'static,
      view: impl FnMut(&Cx, Memo<T>) -> W + 'static,
    ) -> Self
    where
      T: Clone + PartialEq + 'static,
      K: Eq + Hash + 'static,
      W: Widget,
    {
      self
        .children
        .push(Child::Keyed(keyed::mount(items, key, view)));
      self
    }

    /// Adds the child `view` builds while `active` is true, after the
    /// children added so far, as Qt's `Loader { active }` and
    /// Quickshell's `LazyLoader` do. It is built in a context of its own
    /// each time `active` turns true, and when it turns false the child
    /// and everything `view` made, its signals, effects, timers and
    /// services, are freed, at once or after an [`exit`](Self::exit).
    /// So a panel's content built this way stops its polling and drops
    /// what it held while the panel is closed. It is a
    /// [`children_keyed`](Self::children_keyed) list of one, so `exit`
    /// and [`displaced`](Self::displaced) after it apply to it, and a
    /// panic in `view` is logged with the container's path and shows
    /// nothing.
    pub fn child_when<W: Widget>(
      self,
      active: impl IntoProp<bool>,
      mut view: impl FnMut(&Cx) -> W + 'static,
    ) -> Self {
      let active = active.into_prop().shared();
      self.children_keyed(
        move || if active() { vec![()] } else { Vec::new() },
        |_| (),
        move |cx, _| view(cx),
      )
    }

    /// Lets the children of the last [`children_keyed`](Self::children_keyed)
    /// list added leave over `exit` instead of at once. A child whose key
    /// leaves stays mounted and painted right after the child that was
    /// before it, and its context's [`leaving`](Cx::leaving) turns `true`,
    /// so its own `cx.animate` can fade or shrink it out. It is freed at
    /// the first tick of the animation clock that finds nothing moving in
    /// it, or after `exit` at the latest; motion the clock doesn't run in
    /// the item, such as one stepped by `cx.interval`, doesn't hold it.
    /// If its key comes back first, the same child, with its
    /// state, takes the key's new place. A closure is read as each key
    /// leaves, and an exit of 0 removes at once. Leaving children still
    /// take pointer and keyboard input; a handler can check
    /// [`cx.leaving()`](Cx::leaving) to ignore clicks during the exit.
    pub fn exit(mut self, exit: impl IntoProp<Duration>) -> Self {
      let last = self
        .children
        .iter_mut()
        .rev()
        .find_map(|child| match child {
          Child::Keyed(list) => Some(list),
          Child::One(_) => None,
        });
      match last {
        Some(list) => list.exit = Some(exit.into_prop()),
        None => tracing::warn!("`exit` was called before any `children_keyed`; it does nothing"),
      }
      self
    }

    /// Slides the children that a change of the last
    /// [`children_keyed`](Self::children_keyed) list moves, instead of
    /// jumping: when its keys are added, leave (once their
    /// [`exit`](Self::exit) ends) or move, each child of this container
    /// whose place changes goes from where it was drawn to its new place
    /// over `transition`. It moves where it is drawn and hit, as
    /// [`Style::translate`](crate::Style::translate) does, so a slide never
    /// lays the window out again. A child moved again mid-slide starts from
    /// where it is drawn. Other layout changes, such as a resize or text
    /// growing, still move children at once, and a new child shows in its
    /// place. A closure is read at each change of the list, and a
    /// transition of 0 jumps.
    pub fn displaced(mut self, transition: impl IntoProp<crate::Transition>) -> Self {
      let last = self
        .children
        .iter_mut()
        .rev()
        .find_map(|child| match child {
          Child::Keyed(list) => Some(list),
          Child::One(_) => None,
        });
      match last {
        Some(list) => list.displaced = Some(transition.into_prop()),
        None => {
          tracing::warn!("`displaced` was called before any `children_keyed`; it does nothing")
        }
      }
      self
    }
  };
}

/// The `visible`, `geometry`, `measured`, `mapped_geometry`, `accessible_name` and
/// `mask_region` methods every widget has.
macro_rules! visibility_methods {
  () => {
    /// Shows or hides the widget. Hidden, it is taken out of the layout,
    /// so its space goes to the others, and it isn't drawn, hit or
    /// reached by Tab; it drops the keyboard focus and the pointer. Its
    /// bindings and state stay, so it shows again as it was; a
    /// container's `child_when` frees them instead. Shown by default.
    pub fn visible(mut self, visible: impl $crate::IntoProp<bool>) -> Self {
      self.common.visible = Some(visible.into_prop());
      self
    }

    /// Shares where the widget is: after each layout that moves or
    /// resizes it, its laid-out rectangle in the window's logical
    /// pixels, scrolled with any scroll view around it but not moved by
    /// a style's translate, scale or rotate, is written to `geometry`. A
    /// hidden widget writes nothing. An effect that reads it may change
    /// the layout: the window is laid out again at once, until nothing
    /// moves.
    pub fn geometry(mut self, geometry: ::crabshell_reactive::Signal<$crate::Rect>) -> Self {
      self.common.geometry = Some(geometry);
      self
    }

    /// Shares the widget's natural size: what it would take with nothing
    /// limiting it, as a row with room to spare lays it out, written
    /// after each layout that changes it. It is written while the widget
    /// is hidden too, sized as if shown, and while its parent squeezes
    /// or stretches it, so a panel can size itself from content it
    /// hasn't shown yet. Its own style's sizes still count. Hidden
    /// widgets inside it take no room, as on screen.
    pub fn measured(mut self, measured: ::crabshell_reactive::Signal<$crate::Size>) -> Self {
      self.common.measured = Some(measured);
      self
    }

    /// Shares where the widget is drawn: the box around it once its own
    /// and its ancestors' translate, scale and rotate have moved it, in
    /// the window's logical pixels, scrolled with any scroll view around
    /// it. It is written after each layout that moves it and after each
    /// change of a transform or an offset that does, every frame of an
    /// animated one. A hidden widget writes nothing. Where the window
    /// itself is on its output is unknown: Wayland doesn't tell a client.
    pub fn mapped_geometry(mut self, geometry: ::crabshell_reactive::Signal<$crate::Rect>) -> Self {
      self.common.mapped_geometry = Some(geometry);
      self
    }

    /// What a screen reader calls the widget, instead of what it shows:
    /// a button's text, a text's own, or a field's placeholder. An icon
    /// button needs one to be read at all.
    pub fn accessible_name(mut self, name: impl $crate::IntoProp<String>) -> Self {
      self.common.accessible_name = Some(name.into_prop());
      self
    }

    /// Keeps the widget and everything inside it only within `region`,
    /// given in the widget's own logical pixels from its top-left
    /// corner, with antialiased edges and rounded corners. Nothing shows
    /// outside the widget's box, as with a style's
    /// [`mask`](crate::Style::mask), and both apply when both are set.
    /// `None`, the default, keeps it all.
    ///
    /// It changes only what is drawn: the pointer still hits the whole
    /// widget, so a click in a hole reaches it. A window's own
    /// [`mask`](crate::PanelWindow::mask) is what lets clicks through.
    ///
    /// A new region repaints the widget's painted area, its box unless
    /// its children overflow it, and never lays the window out, so a
    /// region that changes every frame of an animation costs a repaint
    /// of that area each frame. A full-screen 1080p picture with a few
    /// rounded holes took about 6 to 8 ms a frame at scale 1 and 22 to
    /// 25 ms at scale 2 on a 12-core laptop, most of it in the tiles a
    /// hole's edge crosses.
    pub fn mask_region(mut self, region: impl $crate::IntoProp<Option<$crate::Region>>) -> Self {
      self.common.mask_region = Some(region.into_prop());
      self
    }
  };
}

/// The `style` method every widget has, with `visible` and `geometry`.
macro_rules! style_method {
  () => {
    /// Sets the widget's [`Style`](crate::Style).
    pub fn style(mut self, style: impl $crate::IntoProp<$crate::Style>) -> Self {
      $crate::prop::add_style(&mut self.common.style, style.into_prop());
      self
    }

    $crate::widgets::visibility_methods!();
  };
}

pub(crate) use {container_methods, style_method, visibility_methods};

/// Defines `Row` and `Column`, which differ only in direction.
macro_rules! flex_widget {
  ($name:ident, $column:literal, $doc:literal) => {
    #[doc = $doc]
    ///
    /// `gap`, `padding`, `align`, `justify`, `wrap` and `reverse` change
    /// the layout. Each takes a value or a closure.
    pub struct $name {
      flex: FlexProps,
      common: Common,
      children: Vec<Child>,
    }

    impl $name {
      /// An empty container.
      pub fn new() -> Self {
        $name {
          flex: FlexProps {
            column: $column,
            grow: false,
            gap: None,
            padding_vertical: None,
            padding_horizontal: None,
            align: None,
            justify: None,
            wrap: None,
            reverse: None,
            column_binding: None,
          },
          common: Common::default(),
          children: Vec::new(),
        }
      }

      /// Sets the space between children in logical pixels.
      pub fn gap(mut self, gap: impl IntoProp<u32>) -> Self {
        self.flex.gap = Some(gap.into_prop());
        self
      }

      /// Sets the padding: `vertical` above and below, `horizontal`
      /// left and right, in logical pixels. It wins over the padding
      /// of the container's [`Style`].
      pub fn padding(
        mut self,
        vertical: impl IntoProp<u32>,
        horizontal: impl IntoProp<u32>,
      ) -> Self {
        self.flex.padding_vertical = Some(vertical.into_prop());
        self.flex.padding_horizontal = Some(horizontal.into_prop());
        self
      }

      /// Sets how children are placed across the direction.
      pub fn align(mut self, align: impl IntoProp<Align>) -> Self {
        self.flex.align = Some(align.into_prop());
        self
      }

      /// Sets how children are placed along the direction.
      pub fn justify(mut self, justify: impl IntoProp<Justify>) -> Self {
        self.flex.justify = Some(justify.into_prop());
        self
      }

      /// When on, children that don't fit start a new line, `gap` apart
      /// like the children, and the lines pack at the start. Off by
      /// default.
      pub fn wrap(mut self, wrap: impl IntoProp<bool>) -> Self {
        self.flex.wrap = Some(wrap.into_prop());
        self
      }

      /// When on, a row runs right to left and a column bottom to top, so
      /// [`Justify::Start`] packs children at the right or the bottom.
      /// Tab still moves through them in child order. Off by default.
      pub fn reverse(mut self, reverse: impl IntoProp<bool>) -> Self {
        self.flex.reverse = Some(reverse.into_prop());
        self
      }

      container_methods!();
      style_method!();
    }

    impl Default for $name {
      fn default() -> Self {
        Self::new()
      }
    }

    impl Widget for $name {
      fn into_element(self: Box<Self>) -> Element {
        Element {
          name: stringify!($name),
          common: self.common,
          kind: ElementKind::Flex(self.flex),
          children: describe(self.children),
        }
      }
    }
  };
}

flex_widget!(
  Row,
  false,
  "Lays its children out left to right, like a CSS flexbox row."
);
flex_widget!(
  Column,
  true,
  "Lays its children out top to bottom, like a CSS flexbox column."
);

/// Places its children row by row into equal-width columns, each row as
/// tall as its tallest child. A child takes several cells with
/// [`Style::span`], and places itself in its cell with
/// [`Style::align_self`] and [`Style::justify_self`]; it fills the cell by
/// default.
///
/// `columns`, `gap`, `row_gap`, `column_gap` and `padding` change the
/// layout. Each takes a value or a closure.
///
/// ```
/// use crabshell_ui::{Grid, Style, Text};
///
/// let days = (1..=31).fold(Grid::new().columns(7).gap(4), |grid, day| {
///     grid.child(Text::new(day.to_string()))
/// });
/// let wide = Grid::new()
///     .columns(2)
///     .child(Text::new("title").style(Style::new().span(2, 1)));
/// ```
pub struct Grid {
  grid: GridProps,
  common: Common,
  children: Vec<Child>,
}

impl Grid {
  /// An empty grid of one column.
  pub fn new() -> Grid {
    Grid {
      grid: GridProps {
        columns: None,
        gap: None,
        row_gap: None,
        column_gap: None,
        padding_vertical: None,
        padding_horizontal: None,
      },
      common: Common::default(),
      children: Vec::new(),
    }
  }

  /// Sets the number of columns, all as wide. 1 by default, and 0
  /// counts as 1.
  pub fn columns(mut self, columns: impl IntoProp<u32>) -> Grid {
    self.grid.columns = Some(columns.into_prop());
    self
  }

  /// Sets the space between rows and between columns in logical pixels.
  /// `row_gap` and `column_gap` win over it.
  pub fn gap(mut self, gap: impl IntoProp<u32>) -> Grid {
    self.grid.gap = Some(gap.into_prop());
    self
  }

  /// Sets the space between rows in logical pixels.
  pub fn row_gap(mut self, gap: impl IntoProp<u32>) -> Grid {
    self.grid.row_gap = Some(gap.into_prop());
    self
  }

  /// Sets the space between columns in logical pixels.
  pub fn column_gap(mut self, gap: impl IntoProp<u32>) -> Grid {
    self.grid.column_gap = Some(gap.into_prop());
    self
  }

  /// Sets the padding: `vertical` above and below, `horizontal` left and
  /// right, in logical pixels. It wins over the padding of the grid's
  /// [`Style`], as a [`Row`]'s does.
  pub fn padding(mut self, vertical: impl IntoProp<u32>, horizontal: impl IntoProp<u32>) -> Grid {
    self.grid.padding_vertical = Some(vertical.into_prop());
    self.grid.padding_horizontal = Some(horizontal.into_prop());
    self
  }

  container_methods!();
  style_method!();
}

impl Default for Grid {
  fn default() -> Self {
    Self::new()
  }
}

impl Widget for Grid {
  fn into_element(self: Box<Self>) -> Element {
    Element {
      name: "Grid",
      common: self.common,
      kind: ElementKind::Grid(self.grid),
      children: describe(self.children),
    }
  }
}

/// Draws its children on top of each other in one cell, each stretched to
/// the size of the largest. Later children are on top.
pub struct Stack {
  common: Common,
  children: Vec<Child>,
}

impl Stack {
  /// An empty stack.
  pub fn new() -> Stack {
    Stack {
      common: Common::default(),
      children: Vec::new(),
    }
  }

  container_methods!();
  style_method!();
}

impl Default for Stack {
  fn default() -> Self {
    Self::new()
  }
}

impl Widget for Stack {
  fn into_element(self: Box<Self>) -> Element {
    Element {
      name: "Stack",
      common: self.common,
      kind: ElementKind::Stack,
      children: describe(self.children),
    }
  }
}

/// Takes the space left over in a [`Row`] or [`Column`]. Several spacers
/// share it equally, or by their styles' [`grow`](Style::grow).
pub struct Spacer {
  common: Common,
}

impl Spacer {
  /// A spacer.
  pub fn new() -> Spacer {
    Spacer {
      common: Common::default(),
    }
  }

  style_method!();
}

impl Default for Spacer {
  fn default() -> Self {
    Self::new()
  }
}

impl Widget for Spacer {
  fn into_element(self: Box<Self>) -> Element {
    Element {
      name: "Spacer",
      common: self.common,
      kind: ElementKind::Spacer,
      children: Vec::new(),
    }
  }
}

/// Where text that doesn't fit is cut, with "…" in its place.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
#[non_exhaustive]
pub enum Elide {
  /// Not cut: the text keeps its width and overflows. The default.
  #[default]
  None,
  /// The start of the last line shown.
  Start,
  /// The middle of the last line shown.
  Middle,
  /// The end of the last line shown.
  End,
}

/// How much of its lines a text's box holds, as CSS's `text-box-trim`.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
#[non_exhaustive]
pub enum Trim {
  /// Each line's whole height, with the room above and below its glyphs.
  /// The default.
  #[default]
  None,
  /// Only what the glyphs draw, rounded out to whole pixels, so an icon
  /// glyph sits in a box its own size.
  Ink,
  /// From the capital height of the first line to the baseline of the
  /// last, as wide as the text, so its capitals line up with the box.
  Cap,
}

/// A line of text.
///
/// The text, `elide`, `max_lines` and `trim` change the layout. Color, font,
/// alignment, line height and decorations come from the nearest widget
/// whose [`Style`] sets each, starting with the text's own.
pub struct Text {
  text: TextProps,
  common: Common,
}

impl Text {
  /// Text showing `text`: a string, or a closure that returns a `String`.
  pub fn new(text: impl IntoProp<String>) -> Text {
    Text::shows(Some(text.into_prop()), None, None)
  }

  /// Text made of styled spans: a `Vec<Span>`, or a closure that returns
  /// one. Each span takes what it doesn't set from the text, and
  /// everything else a `Text` takes works the same.
  pub fn rich(spans: impl IntoProp<Vec<Span>>) -> Text {
    Text::shows(None, Some(spans.into_prop()), None)
  }

  /// The glyph named `name` in the text's font, such as `"house"` in an
  /// icon font: a string, or a closure that returns a `String`. The name
  /// is looked up in the font's `post` or CFF glyph names, then among
  /// its ligatures, as Phosphor, Lucide and Material Symbols spell their
  /// icons (`bell-fill`), the first time each is shaped. A name neither
  /// finds shows as text and is logged.
  pub fn glyph(name: impl IntoProp<String>) -> Text {
    Text::shows(None, None, Some(name.into_prop()))
  }

  fn shows(
    text: Option<Prop<String>>,
    spans: Option<Prop<Vec<Span>>>,
    glyph: Option<Prop<String>>,
  ) -> Text {
    Text {
      text: TextProps {
        text,
        spans,
        glyph,
        elide: None,
        trim: None,
        overflows: None,
        max_lines: None,
        selectable: None,
        on_link: None,
        link_hover_color: None,
      },
      common: Common::default(),
    }
  }

  /// Runs `handler` with a link span's URL when a left click lands on
  /// the span's glyphs. Over a link the cursor is the pointing hand and
  /// the click goes to nothing else, not even a button around the text;
  /// elsewhere the text lets the pointer through as before. In a
  /// [`selectable`](Self::selectable) text, a press and release on one
  /// link that selected nothing opens it, and a drag selects. Tab stops
  /// on each link shown, in text order, and Enter or Space opens the one
  /// focused. A link under the pointer or the focus draws underlined, in
  /// [`link_hover_color`](Self::link_hover_color) if set. A handler that
  /// panics is logged and disabled, and its links are plain text.
  pub fn on_link(mut self, handler: impl Fn(&Cx, &str) + 'static) -> Text {
    self.text.on_link = Some(Rc::new(Handler::new(handler)));
    self
  }

  /// The color a link is drawn in while the pointer is over it or the
  /// keyboard focus is on it: a color, `None`, or a closure returning
  /// either. Either way the link is underlined; with `None`, the default,
  /// it keeps its own color.
  pub fn link_hover_color(mut self, color: impl IntoProp<Option<Color>>) -> Text {
    self.text.link_hover_color = Some(color.into_prop());
    self
  }

  /// When on, the text takes the pointer with an I-beam: a press, a drag,
  /// a double click on a word, a triple click on a line and Shift+click
  /// select it, as in a text field, and a
  /// press takes the keyboard focus, so Ctrl+C copies the selection.
  /// Inside a [`Button`], it takes the press, so the button doesn't
  /// click. Tab doesn't stop on it. Off by default.
  pub fn selectable(mut self, selectable: impl IntoProp<bool>) -> Text {
    self.text.selectable = Some(selectable.into_prop());
    self
  }

  /// When on, text that doesn't fit ends in "…" instead of being cut off.
  /// Off by default. The same as [`elide`](Self::elide) with
  /// [`Elide::End`] or [`Elide::None`]; whichever is called last wins.
  pub fn ellipsis(mut self, ellipsis: impl IntoProp<bool>) -> Text {
    let elide = ellipsis
      .into_prop()
      .map(|on| if on { Elide::End } else { Elide::None });
    self.text.elide = Some(elide);
    self
  }

  /// Where text that doesn't fit is cut, with "…" in its place:
  /// [`Elide::None`] by default. With `max_lines` above 1, the last line
  /// shown is cut.
  pub fn elide(mut self, elide: impl IntoProp<Elide>) -> Text {
    self.text.elide = Some(elide.into_prop());
    self
  }

  /// Lets the text wrap onto at most this many lines, at word boundaries,
  /// or inside a word too long for a line. The default is 1, which never
  /// wraps. 0 counts as 1.
  pub fn max_lines(mut self, max_lines: impl IntoProp<u32>) -> Text {
    self.text.max_lines = Some(max_lines.into_prop());
    self
  }

  /// Cuts the text's box to its ink or to its capitals: [`Trim::None`]
  /// by default. A trimmed text is as wide as it is, so it neither wraps
  /// nor elides, and an alignment doesn't move it in its box.
  pub fn trim(mut self, trim: impl IntoProp<Trim>) -> Text {
    self.text.trim = Some(trim.into_prop());
    self
  }

  /// Layout writes to `overflows` whether the text doesn't fit: it is
  /// wider than its box, an ellipsis cut it, or it has more lines than
  /// [`max_lines`](Self::max_lines) shows. It is written after each
  /// layout that changes it, as [`geometry`](Self::geometry) is, so a
  /// binding can show a tooltip or scroll the text.
  pub fn overflows(mut self, overflows: Signal<bool>) -> Text {
    self.text.overflows = Some(overflows);
    self
  }

  style_method!();
}

impl Widget for Text {
  fn into_element(self: Box<Self>) -> Element {
    Element {
      name: "Text",
      common: self.common,
      kind: ElementKind::Text(self.text),
      children: Vec::new(),
    }
  }
}

/// An icon, drawn as a square.
///
/// A file is refused, logged once and drawn as nothing, or as the
/// [`fallback`](Icon::fallback), when it is an SVG over 1 MiB, one that
/// uses a filter, a PNG over 4 MiB or 1024 pixels
/// a side, or anything else that doesn't decode. Some apps' theme icons
/// use filters, such as Btrfs Assistant's.
pub struct Icon {
  icon: IconProps,
  common: Common,
}

impl Icon {
  /// The default size in logical pixels.
  pub const DEFAULT_SIZE: u32 = 16;

  /// An icon showing `source`: an icon name (`&str`), a file (`&Path` or
  /// `PathBuf`), an [`IconSource`], or a closure that returns one.
  pub fn new(source: impl IntoProp<IconSource>) -> Icon {
    Icon {
      icon: IconProps {
        source: source.into_prop(),
        fallback: None,
        size: None,
        tint: None,
      },
      common: Common::default(),
    }
  }

  /// Sets the width and height in logical pixels.
  pub fn size(mut self, size: impl IntoProp<u32>) -> Icon {
    self.icon.size = Some(size.into_prop());
    self
  }

  /// Paints the icon's pixels in `tint`, keeping their alpha, as a
  /// symbolic icon's color follows the theme. `None`, the default, draws
  /// it as it is.
  pub fn tint(mut self, tint: impl IntoProp<Option<Color>>) -> Icon {
    self.icon.tint = Some(tint.into_prop());
    self
  }

  /// What to draw when the icon's own source isn't in the theme or its
  /// file can't be loaded or is refused, as [`Icon`] lists, taking what
  /// [`Icon::new`] takes. A chain of fallbacks picks one with
  /// `cx.icon_path`, which skips refused files too.
  pub fn fallback(mut self, fallback: impl IntoProp<IconSource>) -> Icon {
    self.icon.fallback = Some(fallback.into_prop());
    self
  }

  style_method!();
}

/// A picture from a PNG, JPEG, GIF, WebP or SVG file, drawn at a fixed
/// size.
///
/// [`width`](Image::width) and [`height`](Image::height) set the
/// picture's size, [`DEFAULT_SIZE`](Image::DEFAULT_SIZE) by default; style
/// sizing doesn't. A style that stretches or sizes the image grows only its
/// layout box, and the picture stays `width` by `height`, centered in it.
/// So a full-screen wallpaper takes its output's size from `OutputInfo`,
/// as in `.width(move || size.get().0).height(move || size.get().1)`.
///
/// A PNG, JPEG or WebP larger than its box is halved as it decodes, down
/// to about the size drawn, so an 8K wallpaper (7680×4320) shows. A file
/// over 32 MiB or 16384 pixels a side is refused and logged once, and the
/// image keeps what it had. A JPEG or WebP is decoded whole before it is
/// halved, so one taking over 96 MiB decoded, at 3 bytes a pixel (4 for a
/// WebP with alpha), is refused too, as is a GIF over 8192 pixels a side
/// or 24 million pixels, and a picture that would still be past those
/// after halving, such as a very wide one squashed by [`Fit::Fill`].
///
/// A GIF of more than one frame plays while it is drawn, at its own
/// delays, looping as the file says, and repaints its box on each frame.
/// Its frames are kept at the size drawn, in buffer pixels, at most 8 Mi
/// pixels together, so a full-screen GIF on a 1080p output of more than
/// four frames shows its first frame only, and at scale 2 every one does.
/// The filters run once on the picture
/// at the size drawn, and the result is cached, so a filtered image costs
/// what a plain one does to draw.
///
/// An image the renderer skips, at opacity 0, under an ancestor at
/// opacity 0, or cut out by its mask region, still loads its picture at
/// the size it would be drawn at whenever its area is repainted, with or
/// without a [`status`](Image::status), and the cache keeps it as it
/// keeps a drawn one, so revealing or moving it draws it on its first
/// frame. That is the way to keep pictures warm. A GIF doesn't play
/// there. A hidden image, with `visible` false, loads nothing unless it
/// has a status.
pub struct Image {
  image: ImageProps,
  common: Common,
}

impl Image {
  /// The default width and height in logical pixels.
  pub const DEFAULT_SIZE: u32 = 64;

  /// An image of the file at `source`: a path (`&str`, `String`, `&Path`
  /// or `PathBuf`) or a closure that returns one.
  pub fn new(source: impl IntoProp<PathBuf>) -> Image {
    Image {
      image: ImageProps {
        source: source.into_prop().map(IconSource::File),
        width: None,
        height: None,
        fit: None,
        filters: None,
        tint: None,
        brightness: None,
        contrast: None,
        saturation: None,
        blur: None,
        pixelate: None,
        halftone: None,
        min_dot: None,
        dither: None,
        dither_mode: None,
        decode_size: None,
        wash: None,
        thumbnail: None,
        preload: None,
        playing: None,
        transition: None,
        status: None,
      },
      common: Common::default(),
    }
  }

  /// An image of an [`IconSource`], or a closure that returns an
  /// `Option` of one, such as crabshell-services' `Notification::image`:
  /// raw pixels, a file as [`new`](Image::new) reads it, or an icon name
  /// looked up in the icon theme at the box's larger side and the
  /// window's scale rounded up, then read as that file. `None` shows
  /// nothing and is [`ImageStatus::Empty`], as an empty path is. `fit`,
  /// the filters, `transition` and `status` work as for a file.
  ///
  /// Pixels keep an [`Icon`]'s limits: at most 512 a side and exactly
  /// `width * height * 4` bytes, or the image is [`ImageStatus::Failed`]
  /// and the bad buffer is logged once. They are scaled on the loop's
  /// thread, once for each size, fit and filters, and cached by their
  /// shared allocation, so images showing the same [`IconPixels`] share
  /// one picture. A new source with the same bytes keeps the one shown. A
  /// name that no theme has, or whose file is refused, fails as a missing
  /// file does; read [`status`](Image::status) to show something else.
  ///
  /// [`ImageStatus::Empty`]: crate::ImageStatus::Empty
  /// [`ImageStatus::Failed`]: crate::ImageStatus::Failed
  pub fn from_source(source: impl IntoProp<Option<IconSource>>) -> Image {
    let mut image = Image::new(PathBuf::new());
    image.image.source = source
      .into_prop()
      .map(|source| source.unwrap_or_else(crate::image::empty_source));
    image
  }

  /// Sets the width in logical pixels.
  pub fn width(mut self, width: impl IntoProp<u32>) -> Image {
    self.image.width = Some(width.into_prop());
    self
  }

  /// Sets the height in logical pixels.
  pub fn height(mut self, height: impl IntoProp<u32>) -> Image {
    self.image.height = Some(height.into_prop());
    self
  }

  /// Sets how the picture fills the image's box when their shapes differ.
  pub fn fit(mut self, fit: impl IntoProp<Fit>) -> Image {
    self.image.fit = Some(fit.into_prop());
    self
  }

  /// Sets every filter at once from an [`ImageFilters`] value or closure.
  /// Replaces any individual filter calls made before it; calls made after
  /// it override their own field.
  pub fn filters(mut self, filters: impl IntoProp<ImageFilters>) -> Image {
    self.image.filters = Some(filters.into_prop());
    self.image.tint = None;
    self.image.brightness = None;
    self.image.contrast = None;
    self.image.saturation = None;
    self.image.blur = None;
    self.image.pixelate = None;
    self.image.halftone = None;
    self.image.min_dot = None;
    self.image.dither = None;
    self.image.dither_mode = None;
    self.image.decode_size = None;
    self.image.wash = None;
    self.image.thumbnail = None;
    self
  }

  /// Paints the picture's pixels in `tint`, keeping their alpha, as
  /// [`Icon::tint`] does. `None`, the default, draws it as it is.
  pub fn tint(mut self, tint: impl IntoProp<Option<Color>>) -> Image {
    self.image.tint = Some(tint.into_prop());
    self
  }

  /// Scales the colors, as CSS's `brightness()`: 1, the default, leaves
  /// them, 0 is black and 2 twice as bright. A number that isn't finite
  /// counts as 1, and one below 0 as 0.
  pub fn brightness(mut self, brightness: impl IntoProp<f32>) -> Image {
    self.image.brightness = Some(brightness.into_prop());
    self
  }

  /// Sets the contrast, as CSS's `contrast()`: 1, the default, leaves the
  /// colors, 0 is middle gray and more than 1 is stronger. A number that
  /// isn't finite counts as 1, and one below 0 as 0.
  pub fn contrast(mut self, contrast: impl IntoProp<f32>) -> Image {
    self.image.contrast = Some(contrast.into_prop());
    self
  }

  /// Sets the saturation, as CSS's `saturate()`: 1, the default, leaves
  /// the colors, 0 is gray and more than 1 is more vivid. A number that
  /// isn't finite counts as 1, and one below 0 as 0.
  pub fn saturation(mut self, saturation: impl IntoProp<f32>) -> Image {
    self.image.saturation = Some(saturation.into_prop());
    self
  }

  /// Blurs the picture, as CSS's `blur()`: the Gaussian's standard
  /// deviation in logical pixels, 0 by default. Pixels past the picture's
  /// edge count as its edge pixels, so a blurred picture keeps its edges
  /// opaque. A number that isn't finite or is below 0 counts as 0. The
  /// blur is for still pictures, such as album art and wallpapers: a
  /// blurred GIF shows its first frame, still.
  pub fn blur(mut self, blur: impl IntoProp<f32>) -> Image {
    self.image.blur = Some(blur.into_prop());
    self
  }

  /// Fills square blocks `size` logical pixels a side with each block's
  /// middle pixel, nearest-neighbor rather than an average, for a
  /// pixel-art look; 0, the default, is off. The
  /// blocks are whole buffer pixels, the size times the scale rounded half
  /// away from zero, laid from the picture's corner. A number that isn't
  /// finite or is at most 0 counts as off.
  pub fn pixelate(mut self, size: impl IntoProp<f32>) -> Image {
    self.image.pixelate = Some(size.into_prop());
    self
  }

  /// Redraws the picture as a grid of round dots `cell` logical pixels
  /// apart, as print or the Nothing look does; 0, the default, is off.
  /// Each dot has its cell's average color, and its area follows the
  /// cell's luminance, so white fills the cell and black leaves it
  /// clear. Between the dots the picture is clear, so what is behind the
  /// image shows; a [`tint`](Image::tint) or `saturation(0.0)` gives
  /// dots of one color. The cell is whole buffer pixels, as
  /// [`pixelate`](Image::pixelate)'s blocks are. A number that isn't
  /// finite or is at most 0 counts as off.
  pub fn halftone(mut self, cell: impl IntoProp<f32>) -> Image {
    self.image.halftone = Some(cell.into_prop());
    self
  }

  /// Gives every [`halftone`](Image::halftone) dot whose cell the
  /// picture shows in at least `diameter` logical pixels, so dark parts
  /// and thin strokes keep a dot instead of dropping out; 0, the default,
  /// is none. A dot is still cut to its cell. A number that isn't finite
  /// or is at most 0 counts as none.
  pub fn min_dot(mut self, diameter: impl IntoProp<f32>) -> Image {
    self.image.min_dot = Some(diameter.into_prop());
    self
  }

  /// Reduces each color channel to `levels` evenly spaced values with
  /// dithering, for a retro look; 0, the default, is off, and so are 1
  /// and anything past 255. It works in logical pixels, or in blocks
  /// under [`pixelate`](Image::pixelate), so it keeps its look at any
  /// scale. [`dither_mode`](Image::dither_mode) picks how.
  pub fn dither(mut self, levels: impl IntoProp<u32>) -> Image {
    self.image.dither = Some(levels.into_prop());
    self
  }

  /// How [`dither`](Image::dither) spreads the rounding:
  /// [`Dither::Ordered`], the default, lays an 8x8 pattern that holds
  /// still while the picture changes; [`Dither::Diffuse`] carries each
  /// rounding to the next pixels, which keeps dark art from turning into
  /// a regular grid at few levels.
  pub fn dither_mode(mut self, mode: impl IntoProp<Dither>) -> Image {
    self.image.dither_mode = Some(mode.into_prop());
    self
  }

  /// Makes the picture at most `width` by `height` pixels, then runs the
  /// filters and scales the result up to the box, as Qt's `sourceSize`.
  /// A wallpaper blurred behind a lock screen can be made at half the
  /// screen's size, which blurs four times faster and looks the same.
  /// The size is in logical pixels, as the box's, so at scale 2
  /// `decode_size((960, 540))` makes a 1920x1080 picture. The picture
  /// keeps the box's shape and `fit`, worked out at the small size, so a
  /// [`Fit::Contain`] picture's edges land on the small picture's pixels.
  /// A side of 0 doesn't limit that side, and a size at least the box's
  /// changes nothing. `None`, the default, makes the picture at the box's
  /// size.
  ///
  /// The file is still read whole; what shrinks is the scaling and the
  /// filters after it. The cache keeps the picture at the box's size,
  /// so it saves time, not memory. A new size makes the picture again,
  /// as a new box size does: a [`status`](Image::status) stays Ready,
  /// and the box shows the old picture until the new one comes in.
  pub fn decode_size(mut self, size: impl IntoProp<Option<(u32, u32)>>) -> Image {
    self.image.decode_size = Some(size.into_prop());
    self
  }

  /// Lays `color` over the picture at the color's alpha, only where the
  /// picture is, as a translucent sheet of it would cover an opaque
  /// picture: `Color::hex("#1e1e2e").with_alpha(0.4)` washes a wallpaper
  /// toward a theme's base. It runs after the tint and the color filters
  /// and before the blur and the stylizing ones, so a dithered picture
  /// is dithered in the washed colors. `None`, the default, is off.
  pub fn wash(mut self, color: impl IntoProp<Option<Color>>) -> Image {
    self.image.wash = Some(color.into_prop());
    self
  }

  /// Reads the picture from the file's freedesktop thumbnail, the one
  /// file managers share in `~/.cache/thumbnails`, made for a box of
  /// `size` logical pixels: a picker of wallpaper thumbnails reads a few
  /// kilobytes each instead of every full-size file. The thumbnail is the
  /// smallest of the standard's 128, 256, 512 and 1024 pixels that holds
  /// the longer side at the window's scale, then fits the box as the file
  /// would, through the filters. One missing, or older than the file, is
  /// made from the file and kept there. A size whose side passes 1024
  /// pixels, a GIF, an SVG, bytes and pixels read the file as they are,
  /// and so does every image in a shell not started by `crabshell::run`.
  /// `None`, the default, reads the file.
  pub fn thumbnail(mut self, size: impl IntoProp<Option<(u32, u32)>>) -> Image {
    self.image.thumbnail = Some(size.into_prop());
    self
  }

  /// Makes the image only load its picture: it takes no room, draws
  /// nothing, and loads the picture at its [`width`](Image::width) and
  /// [`height`](Image::height) at the window's scale as soon as its
  /// source is set, with the filters it has, keeping it cached while it
  /// stays. Another image showing the same source at that size and with
  /// those filters then draws it at once, as a wallpaper picker's next
  /// card does. Its [`status`](Image::status) says when the picture is
  /// in. False, the default, draws the image.
  pub fn preload(mut self, preload: impl IntoProp<bool>) -> Image {
    self.image.preload = Some(preload.into_prop());
    self
  }

  /// Whether an animated GIF plays, true by default. False pauses it on
  /// the frame it shows.
  pub fn playing(mut self, playing: impl IntoProp<bool>) -> Image {
    self.image.playing = Some(playing.into_prop());
    self
  }

  /// How a new source comes in: [`ImageTransition::None`], the default,
  /// shows it at once; the others bring it in over the old picture on the
  /// animation clock, repainting only the image's box. A new source
  /// mid-transition starts again from the picture most of the box shows:
  /// the one leaving before halfway, the one coming in from halfway on.
  /// An empty source, such as [`from_source`](Image::from_source)'s
  /// `None`, plays the transition backward on the old picture, so a
  /// crossfade fades it out. A new source that can't be loaded keeps the
  /// old picture; the clock still runs and repaints the box for the transition's length, since
  /// only the renderer learns the file is bad.
  pub fn transition(mut self, transition: impl IntoProp<ImageTransition>) -> Image {
    self.image.transition = Some(transition.into_prop());
    self
  }

  /// Shares where the picture is, as Qt's `Image.status`, so a config can
  /// fade album art in once it has loaded or show a glyph when a picture
  /// can't be read: [`ImageStatus::Empty`] for an empty path,
  /// [`ImageStatus::Loading`] from each new source until its picture is
  /// loaded, [`ImageStatus::Ready`] once it is, and
  /// [`ImageStatus::Failed`] when the file can't be read or decoded, the
  /// pixels or name of [`from_source`](Image::from_source) are bad or
  /// missing, or it is past the size limits. Each new source is loaded in
  /// the loop turn that set it, whether the image is drawn or not, so its
  /// own status can show it: one at opacity 0 or cut out by its mask
  /// region loads at its size, as it does without a status, and one
  /// hidden or of no size at the box it was last laid out in, or one
  /// pixel if it has none. A hidden image is decoded again at its size
  /// once shown, so binding its opacity to Ready is the cheap
  /// way to fade it in. A picture decoded again at another size stays
  /// Ready. Written only on a change; the signal belongs to the config,
  /// and the image repaints nothing for it.
  ///
  /// [`ImageStatus::Empty`]: crate::ImageStatus::Empty
  /// [`ImageStatus::Loading`]: crate::ImageStatus::Loading
  /// [`ImageStatus::Ready`]: crate::ImageStatus::Ready
  /// [`ImageStatus::Failed`]: crate::ImageStatus::Failed
  pub fn status(mut self, status: Signal<crate::ImageStatus>) -> Image {
    self.image.status = Some(status);
    self
  }

  style_method!();
}

impl Widget for Image {
  fn into_element(self: Box<Self>) -> Element {
    Element {
      name: "Image",
      common: self.common,
      kind: ElementKind::Image(Box::new(self.image)),
      children: Vec::new(),
    }
  }
}

impl Widget for Icon {
  fn into_element(self: Box<Self>) -> Element {
    Element {
      name: "Icon",
      common: self.common,
      kind: ElementKind::Icon(self.icon),
      children: Vec::new(),
    }
  }
}

/// A clickable box around one child, which it centers.
///
/// While the pointer is over it, `hover_style` is laid over its style, and
/// while it is also held down, `pressed_style` on top of that. Handlers run
/// on the main thread and receive the button's [`Cx`]. A handler that panics
/// is logged and never called again.
pub struct Button {
  pub(crate) button: ButtonProps,
  common: Common,
  child: Box<dyn Widget>,
}

impl Button {
  /// A button around `child`.
  pub fn new(child: impl Widget) -> Button {
    Button {
      child: Box::new(child),
      button: ButtonProps {
        hover_style: None,
        pressed_style: None,
        focus_style: None,
        hovered: None,
        pressed: None,
        position: None,
        enabled: None,
        focus: None,
        cursor: None,
        drag_data: None,
        drop_hovered: None,
        handlers: Handlers::default(),
        value: None,
      },
      common: Common::default(),
    }
  }

  /// Sets the style laid over the normal one while the pointer is over the
  /// button.
  pub fn hover_style(mut self, style: impl IntoProp<Style>) -> Button {
    self.button.hover_style = Some(style.into_prop());
    self
  }

  /// Shares whether the pointer is over the button: the button sets
  /// `hovered` to `true` while the pointer is over it or anything inside
  /// it, buttons too, and back to `false` when it leaves, the window loses
  /// it, or the button goes. Unlike `hover_style`, which only the deepest
  /// button under the pointer shows, an outer button stays hovered while
  /// the pointer is over one inside it, so it can show controls on hover.
  /// A drag of this button or one inside it keeps it hovered until the
  /// release.
  pub fn hovered(mut self, hovered: Signal<bool>) -> Button {
    self.button.hovered = Some(hovered);
    self
  }

  /// Shares whether the button is held: the button sets `pressed` to
  /// `true` at a left press or touch on it and back to `false` at the
  /// release, wherever the pointer is then, as Qt's `MouseArea.pressed`,
  /// so a config can scale what is inside it while it is held. A press
  /// that is cancelled lets go too: the pointer leaves the window, a
  /// scroll view takes the drag, or the button is turned off, hidden or
  /// removed. The button's own drag keeps it held. A press on a button
  /// inside it holds that one instead. Written only on a change; the
  /// signal belongs to the config, and the button repaints nothing for
  /// it.
  pub fn pressed(mut self, pressed: Signal<bool>) -> Button {
    self.button.pressed = Some(pressed);
    self
  }

  /// Sets the style laid over the hover style while the button is held
  /// down.
  pub fn pressed_style(mut self, style: impl IntoProp<Style>) -> Button {
    self.button.pressed_style = Some(style.into_prop());
    self
  }

  /// Sets the style laid over the normal one while the button has the
  /// keyboard focus, which Tab moves between buttons.
  pub fn focus_style(mut self, style: impl IntoProp<Style>) -> Button {
    self.button.focus_style = Some(style.into_prop());
    self
  }

  /// Runs `handler` for each key pressed while the button has the
  /// keyboard focus. It returns `true` when it used the key; otherwise the
  /// window's `on_key` gets it, and then Tab, Enter and Space do what
  /// they do by default.
  pub fn on_key(mut self, handler: impl Fn(&Cx, &KeyEvent) -> bool + 'static) -> Button {
    self.button.handlers.key = Some(Rc::new(Handler::new(handler)));
    self
  }

  /// Runs `handler` as soon as the left button goes down over this
  /// button, while it is held: the time to call
  /// [`Cx::start_move`](crate::Cx::start_move), as a title bar does.
  pub fn on_press(mut self, handler: impl Fn(&Cx) + 'static) -> Button {
    self.button.handlers.press = Some(Rc::new(Handler::new(handler)));
    self
  }

  /// Runs `handler` with the button as soon as any pointer button goes
  /// down over this button, as a `MouseArea` taking every button: a click
  /// catcher that closes a panel at the first press. A left press or a
  /// touch runs it after `on_press`. It runs only for the press that
  /// starts a hold, not for a second button pressed while one is held, and
  /// not for a left press or a touch on a scroll bar, which the bar takes;
  /// the other buttons reach the button under it. Only the innermost
  /// enabled button under the pointer gets it, and a disabled one lets it
  /// through to the button around it.
  pub fn on_any_press(mut self, handler: impl Fn(&Cx, PointerButton) + 'static) -> Button {
    self.button.handlers.any_press = Some(Rc::new(Handler::new(handler)));
    self
  }

  /// Runs `handler` when the left button comes up after going down on
  /// this button, wherever the pointer is by then, before `on_click`.
  pub fn on_release(mut self, handler: impl Fn(&Cx) + 'static) -> Button {
    self.button.handlers.release = Some(Rc::new(Handler::new(handler)));
    self
  }

  /// Runs `handler` when the left button is pressed and released over this
  /// button, unless that ended a drag or a long press, or made a double
  /// click.
  pub fn on_click(mut self, handler: impl Fn(&Cx) + 'static) -> Button {
    self.button.handlers.click = Some(Rc::new(Handler::new(handler)));
    self
  }

  /// Runs `handler` instead of a second `on_click` when a click comes
  /// within 400 ms and 5 logical pixels of the one before, as Qt's
  /// defaults say. A third click starts over. Without it, every click
  /// runs `on_click`.
  pub fn on_double_click(mut self, handler: impl Fn(&Cx) + 'static) -> Button {
    self.button.handlers.double_click = Some(Rc::new(Handler::new(handler)));
    self
  }

  /// Runs `handler` once the left button has been held on this button for
  /// 800 ms without moving 10 logical pixels, as Qt's press and hold. The
  /// release after it doesn't click, though moving on can still drag.
  pub fn on_long_press(mut self, handler: impl Fn(&Cx) + 'static) -> Button {
    self.button.handlers.long_press = Some(Rc::new(Handler::new(handler)));
    self
  }

  /// Runs `handler` when the pointer moves onto this button or anything
  /// inside it by itself, once until it leaves. A button that a layout,
  /// a scroll or a window opening brings under a still pointer gets it at
  /// the pointer's next move, so a list's pick can follow the pointer
  /// without jumping to whatever row slides under it as the list changes.
  /// [`hovered`](Self::hovered) still follows every change.
  pub fn on_hover(mut self, handler: impl Fn(&Cx) + 'static) -> Button {
    self.button.handlers.hover = Some(Rc::new(Handler::new(handler)));
    self
  }

  /// Runs `handler` as the left button drags this button: a
  /// [`DragPhase::Start`](crate::DragPhase::Start) once it moves 10
  /// logical pixels from where it went down, a `Move` for each motion
  /// after, and an `End` when it comes up, the pointer leaves the window,
  /// or the button is disabled. A button with no `on_click`,
  /// `on_double_click` or `on_long_press` starts at the press instead, so
  /// a slider moves from the first touch.
  ///
  /// While it drags, the button gets every motion, even outside itself or
  /// the window, stays hovered, and doesn't click.
  pub fn on_drag(mut self, handler: impl Fn(&Cx, Drag) + 'static) -> Button {
    self.button.handlers.drag = Some(Rc::new(Handler::new(handler)));
    self
  }

  /// Runs `handler` when the right button is pressed and released over this
  /// button.
  pub fn on_right_click(mut self, handler: impl Fn(&Cx) + 'static) -> Button {
    self.button.handlers.right_click = Some(Rc::new(Handler::new(handler)));
    self
  }

  /// Runs `handler` when the middle button is pressed and released over
  /// this button.
  pub fn on_middle_click(mut self, handler: impl Fn(&Cx) + 'static) -> Button {
    self.button.handlers.middle_click = Some(Rc::new(Handler::new(handler)));
    self
  }

  /// Runs `handler` when the mouse's back side button is pressed and
  /// released over this button.
  pub fn on_back(mut self, handler: impl Fn(&Cx) + 'static) -> Button {
    self.button.handlers.back = Some(Rc::new(Handler::new(handler)));
    self
  }

  /// Runs `handler` when the mouse's forward side button is pressed and
  /// released over this button.
  pub fn on_forward(mut self, handler: impl Fn(&Cx) + 'static) -> Button {
    self.button.handlers.forward = Some(Rc::new(Handler::new(handler)));
    self
  }

  /// Runs `handler` with whole scroll steps while the pointer is over this
  /// button: positive for up, negative for down. A mouse wheel gives one
  /// step per notch; touchpad scrolling gives one step per 15 logical
  /// pixels. Sideways scrolling gives none.
  pub fn on_scroll(mut self, handler: impl Fn(&Cx, i32) + 'static) -> Button {
    self.button.handlers.scroll = Some(Rc::new(Handler::new(handler)));
    self
  }

  /// Runs `handler` with every scroll event while the pointer is over
  /// this button, on both axes: a wheel's notches, a touchpad's pixels,
  /// where it came from, and the `stop` when the fingers lift. Positive
  /// is down and right. With `on_scroll` too, both run.
  pub fn on_wheel(mut self, handler: impl Fn(&Cx, Wheel) + 'static) -> Button {
    self.button.handlers.wheel = Some(Rc::new(Handler::new(handler)));
    self
  }

  /// Runs `handler` for touchpad pinch gestures (`zwp_pointer_gestures_v1`)
  /// started while the pointer is over this button or anything inside it.
  /// Reports `Begin`, `Update` (with scale, cumulative clockwise rotation in
  /// degrees, and center delta), and `End` or `Cancel`.
  pub fn on_pinch(mut self, handler: impl Fn(&Cx, Pinch) + 'static) -> Button {
    self.button.handlers.pinch = Some(Rc::new(Handler::new(handler)));
    self
  }

  /// Shares where the pointer is: the button writes `position`, in its
  /// own coordinates with (0, 0) at its top-left, while the pointer is
  /// over it or anything inside it, and `None` when it leaves. While a
  /// button inside it, or this one, is dragged, it follows the pointer
  /// wherever it goes, even outside the button. It is written only on a
  /// change.
  pub fn pointer_position(mut self, position: Signal<Option<Point>>) -> Button {
    self.button.position = Some(position);
    self
  }

  /// Turns the button on or off; it is on by default. Off, none of its
  /// handlers run, it shows no hover, pressed or focus style and the
  /// default cursor, and Tab skips it. The pointer passes through it to
  /// the button around it, as through a disabled Qt `MouseArea`. Turning
  /// it off while it is held lets go, ending a drag with its `End`, and
  /// drops its focus.
  pub fn enabled(mut self, enabled: impl IntoProp<bool>) -> Button {
    self.button.enabled = Some(enabled.into_prop());
    self
  }

  /// Takes the keyboard focus whenever this turns true, as
  /// [`TextInput::focus`](crate::TextInput::focus) does. Tab and a field
  /// may take it away again.
  pub fn focus(mut self, focus: impl IntoProp<bool>) -> Button {
    self.button.focus = Some(focus.into_prop());
    self
  }

  /// Makes a drag of this button carry `data`, which a button whose
  /// [`on_drop`](Self::on_drop) takes a `T` is given when the drag is
  /// released over it. A closure is read as it changes, and a drop gets
  /// the value it holds at the release. While it holds a value, the button
  /// drags as one with [`on_drag`](Self::on_drag) does, and its `on_drag`
  /// still runs, so it can follow the pointer with a translate; its `End`
  /// says whether it was dropped. While it holds `None`, the button acts as
  /// if it had no data: it clicks, and drags only with its own `on_drag`,
  /// so `editing.get().then_some(id)` drags only in an edit mode. Once
  /// the pointer leaves the window, the drag reaches buttons in the
  /// shell's other windows too, and other programs see one they can't
  /// take.
  pub fn drag_data<T: Clone + 'static>(mut self, data: impl IntoProp<Option<T>>) -> Button {
    let data = data
      .into_prop()
      .map(|data| data.map(|value| Rc::new(value) as DragValue));
    self.button.drag_data = Some(data);
    self
  }

  /// Runs `handler` with a copy of the [`drag_data`](Self::drag_data) of a
  /// drag released over this button, or over anything inside it, when
  /// that data is a `T`. Data of any other type passes over it, as if it
  /// weren't there. The deepest button under the pointer that takes it is
  /// the one dropped on, and the dragged button never takes its own.
  pub fn on_drop<T: Clone + 'static>(mut self, handler: impl Fn(&Cx, T) + 'static) -> Button {
    let take = move |cx: &Cx, value: &dyn std::any::Any| {
      if let Some(value) = value.downcast_ref::<T>() {
        handler(cx, value.clone());
      }
    };
    self.button.handlers.drop = Some(DropTarget {
      accepts: std::any::TypeId::of::<T>(),
      handler: Rc::new(Handler::new(take)),
      name: "on_drop",
    });
    self
  }

  /// Makes a drag of this button carry `content`, as
  /// [`drag_data`](Self::drag_data) does, to buttons in any of the
  /// shell's windows and, once the pointer leaves the window, to other
  /// programs, as text or a URI list. It replaces any `drag_data`.
  pub fn drag_content(self, content: impl IntoProp<Option<DragContent>>) -> Button {
    self.drag_data(content)
  }

  /// Runs `handler` with what a drag from another program, or a
  /// [`drag_content`](Self::drag_content) of the shell's, carries when it
  /// is released over this button: URIs when the program offers them,
  /// else text. It replaces any [`on_drop`](Self::on_drop).
  pub fn on_drop_content(mut self, handler: impl Fn(&Cx, DragContent) + 'static) -> Button {
    self = self.on_drop(handler);
    if let Some(target) = &mut self.button.handlers.drop {
      target.name = "on_drop_content";
    }
    self
  }

  /// Shares whether a drop is waiting: the button writes `hovered` true
  /// while a drag whose data its [`on_drop`](Self::on_drop) would take is
  /// over it, as Qt's `DropArea.containsDrag`, and false when the drag
  /// leaves, ends, or either button goes, is hidden or is turned off.
  pub fn drop_hovered(mut self, hovered: Signal<bool>) -> Button {
    self.button.drop_hovered = Some(hovered);
    self
  }

  /// Sets the cursor shown over the button, instead of the pointing hand.
  /// While the button drags, the pointing hand and the open hand show as
  /// the grabbing hand until the release; any other shape stays.
  pub fn cursor(mut self, cursor: impl IntoProp<CursorShape>) -> Button {
    self.button.cursor = Some(cursor.into_prop());
    self
  }

  style_method!();
}

impl Widget for Button {
  fn into_element(self: Box<Self>) -> Element {
    Element {
      name: "Button",
      common: self.common,
      kind: ElementKind::Button(Box::new(self.button)),
      children: vec![ElementChild::One(Box::new(self.child.into_element()))],
    }
  }
}
