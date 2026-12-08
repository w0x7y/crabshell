//! Colors, fonts and [`Style`]. Everything here is `Copy` and built with
//! `const fn`s, so a theme is a set of constants.

mod color;
mod font;
mod paint;

pub use color::{Color, ColorParseError};
#[cfg(test)]
pub(crate) use font::FontInterner;
pub use font::{Font, FontAxis, FontFeature, SubpixelOrder, TextAlign, TextHinting};
pub(crate) use paint::fit_corners;
pub use paint::{
  Border, BorderSide, Gradient, GradientShape, Mask, Padding, Quarter, Radii, Shadow,
};

use crate::animation::{Animate, Transition};
use crate::geometry::{Affine, Matrix4, Point, Projective, Rect};
use crate::widgets::Align;

/// A group of style fields a fade moves together, which
/// [`Style::transition_for`] gives its own transition.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
#[non_exhaustive]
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
#[non_exhaustive]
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
