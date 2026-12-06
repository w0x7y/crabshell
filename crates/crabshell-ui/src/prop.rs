//! Widget properties that take either a plain value or a closure.

use std::cell::RefCell;
use std::path::{Path, PathBuf};
use std::rc::Rc;
use std::time::Duration;

use crate::animation::Transition;
use crate::image::ImageTransition;
use crate::input::CursorShape;
use crate::menu::MenuEntry;
use crate::popup::Adjust;
use crate::region::Region;
use crate::rich::Span;
use crate::screencopy::CaptureSource;
use crate::style::{Color, Style};
use crate::widgets::{Align, Dither, Elide, Fit, IconSource, ImageFilters, Justify, Trim};
use crate::window::{Anchors, Edge, KeyboardFocus, Layer, Margins};

/// A widget property: either a value set once, or a binding that reruns
/// whenever a signal it read changes.
///
/// You never build one yourself. Widget methods take `impl IntoProp<T>`, so
/// `.height(30)` sets a value and `.height(move || ...)` makes a binding.
pub struct Prop<T>(pub(crate) PropKind<T>);

impl<T: Clone + 'static> Prop<T> {
  /// The property as a closure that can be called again and shared, as a
  /// widget built from other widgets hands one property to many of them.
  /// A binding stays one: whatever calls it subscribes to the signals it
  /// reads.
  pub fn shared(self) -> Rc<dyn Fn() -> T> {
    match self.0 {
      PropKind::Value(value) => Rc::new(move || value.clone()),
      PropKind::Binding(compute) => {
        let compute = RefCell::new(compute);
        Rc::new(move || (compute.borrow_mut())())
      }
    }
  }
}

impl<T: 'static> Prop<T> {
  /// The property with `f` applied to each value it takes.
  pub(crate) fn map<U>(self, f: impl Fn(T) -> U + 'static) -> Prop<U> {
    Prop(match self.0 {
      PropKind::Value(value) => PropKind::Value(f(value)),
      PropKind::Binding(mut compute) => PropKind::Binding(Box::new(move || f(compute()))),
    })
  }
}

impl Prop<Style> {
  /// This style with `over` laid on it, as a second `.style()` call does:
  /// each field `over` sets wins, `transition_out` too, and the rest stay.
  pub(crate) fn overlay(self, over: Prop<Style>) -> Prop<Style> {
    let lay = |under: Style, over: Style| Style {
      transition_out: over.transition_out.or(under.transition_out),
      ..under.merge(over)
    };
    let (mut under, mut over) = match (self.0, over.0) {
      (PropKind::Value(under), PropKind::Value(over)) => {
        return Prop(PropKind::Value(lay(under, over)));
      }
      (under, over) => (Prop(under).into_fn(), Prop(over).into_fn()),
    };
    Prop(PropKind::Binding(Box::new(move || lay(under(), over()))))
  }

  /// The property as one closure, which a value's simply returns.
  fn into_fn(self) -> Box<dyn FnMut() -> Style> {
    match self.0 {
      PropKind::Value(value) => Box::new(move || value),
      PropKind::Binding(compute) => compute,
    }
  }
}

/// Sets a widget's style `slot` to `style`, laid over any style an earlier
/// `.style()` call set.
pub(crate) fn add_style(slot: &mut Option<Prop<Style>>, style: Prop<Style>) {
  *slot = Some(match slot.take() {
    Some(under) => under.overlay(style),
    None => style,
  });
}

pub(crate) enum PropKind<T> {
  Value(T),
  Binding(Box<dyn FnMut() -> T>),
}

/// Anything a widget property accepts: a value of type `T`, or a closure
/// that returns one.
///
/// Plain values work for the property types this crate uses, and a string
/// slice works where a `String` is expected. Any `FnMut() -> T` closure
/// works too: it runs in an effect, so it reruns when a signal it read
/// changes.
pub trait IntoProp<T> {
  /// Wraps the value or closure.
  fn into_prop(self) -> Prop<T>;
}

// A closure is a binding. This impl can sit next to the value impls below
// because Rust knows that no plain type like `u32` implements `FnMut`.
impl<T, F> IntoProp<T> for F
where
  F: FnMut() -> T + 'static,
{
  fn into_prop(self) -> Prop<T> {
    Prop(PropKind::Binding(Box::new(self)))
  }
}

/// A property taken from one widget can be handed to another, as a widget
/// built from others passes its own on.
impl<T> IntoProp<T> for Prop<T> {
  fn into_prop(self) -> Prop<T> {
    self
  }
}

/// Any `Option` passes as a plain value, as `None` or `Some(value)`. It
/// can sit beside the closure impl for the same reason the ones below do.
impl<T> IntoProp<Option<T>> for Option<T> {
  fn into_prop(self) -> Prop<Option<T>> {
    Prop(PropKind::Value(self))
  }
}

/// Lets each listed type be passed as a plain value.
macro_rules! value_props {
    ($($ty:ty),* $(,)?) => {
        $(
            impl IntoProp<$ty> for $ty {
                fn into_prop(self) -> Prop<$ty> {
                    Prop(PropKind::Value(self))
                }
            }
        )*
    };
}

value_props!(
  bool,
  u32,
  usize,
  i32,
  f32,
  String,
  Style,
  Align,
  Elide,
  Trim,
  Dither,
  Justify,
  Anchors,
  Layer,
  Margins,
  KeyboardFocus,
  crate::RenderBackend,
  PathBuf,
  crate::canvas::Path,
  Fit,
  (u32, u32),
  Adjust,
  crate::Rect,
  IconSource,
  CaptureSource,
  Vec<MenuEntry>,
  Vec<Span>,
  Duration,
  CursorShape,
  Transition,
  ImageTransition,
  ImageFilters,
  Vec<PathBuf>,
  crate::WallPickerStyle,
  crate::Reveal,
  Color,
  [f32; 4],
);

impl IntoProp<String> for &str {
  fn into_prop(self) -> Prop<String> {
    Prop(PropKind::Value(self.to_owned()))
  }
}

impl IntoProp<Option<Region>> for Region {
  fn into_prop(self) -> Prop<Option<Region>> {
    Prop(PropKind::Value(Some(self)))
  }
}

impl IntoProp<Option<usize>> for usize {
  fn into_prop(self) -> Prop<Option<usize>> {
    Prop(PropKind::Value(Some(self)))
  }
}

impl IntoProp<Option<Color>> for Color {
  fn into_prop(self) -> Prop<Option<Color>> {
    Prop(PropKind::Value(Some(self)))
  }
}

impl IntoProp<Option<IconSource>> for IconSource {
  fn into_prop(self) -> Prop<Option<IconSource>> {
    Prop(PropKind::Value(Some(self)))
  }
}

impl IntoProp<Option<Style>> for Style {
  fn into_prop(self) -> Prop<Option<Style>> {
    Prop(PropKind::Value(Some(self)))
  }
}

/// A size where one is optional, such as an image's `decode_size((960, 540))`.
impl IntoProp<Option<(u32, u32)>> for (u32, u32) {
  fn into_prop(self) -> Prop<Option<(u32, u32)>> {
    Prop(PropKind::Value(Some(self)))
  }
}

/// A number where one is optional, such as a slider's `limit(50.0)`.
impl IntoProp<Option<f32>> for f32 {
  fn into_prop(self) -> Prop<Option<f32>> {
    Prop(PropKind::Value(Some(self)))
  }
}

impl IntoProp<Anchors> for Edge {
  fn into_prop(self) -> Prop<Anchors> {
    Prop(PropKind::Value(Anchors::from(self)))
  }
}

/// An icon name, such as `"audio-volume-high"`.
impl IntoProp<IconSource> for &str {
  fn into_prop(self) -> Prop<IconSource> {
    Prop(PropKind::Value(IconSource::Name(self.to_owned())))
  }
}

/// An icon name, as tray items send them.
impl IntoProp<IconSource> for String {
  fn into_prop(self) -> Prop<IconSource> {
    Prop(PropKind::Value(IconSource::Name(self)))
  }
}

impl IntoProp<PathBuf> for &Path {
  fn into_prop(self) -> Prop<PathBuf> {
    Prop(PropKind::Value(self.to_owned()))
  }
}

impl IntoProp<PathBuf> for &PathBuf {
  fn into_prop(self) -> Prop<PathBuf> {
    Prop(PropKind::Value(self.clone()))
  }
}

impl IntoProp<PathBuf> for &str {
  fn into_prop(self) -> Prop<PathBuf> {
    Prop(PropKind::Value(PathBuf::from(self)))
  }
}

impl IntoProp<PathBuf> for String {
  fn into_prop(self) -> Prop<PathBuf> {
    Prop(PropKind::Value(PathBuf::from(self)))
  }
}

/// An SVG or PNG file.
impl IntoProp<IconSource> for &Path {
  fn into_prop(self) -> Prop<IconSource> {
    Prop(PropKind::Value(IconSource::File(self.to_owned())))
  }
}

/// An SVG or PNG file.
impl IntoProp<IconSource> for PathBuf {
  fn into_prop(self) -> Prop<IconSource> {
    Prop(PropKind::Value(IconSource::File(self)))
  }
}

#[cfg(test)]
mod tests {
  use std::path::PathBuf;

  use super::{IntoProp, PropKind};

  fn value(prop: impl IntoProp<PathBuf>) -> Option<PathBuf> {
    match prop.into_prop().0 {
      PropKind::Value(value) => Some(value),
      PropKind::Binding(_) => None,
    }
  }

  #[test]
  fn a_path_buf_by_reference_is_a_plain_value() {
    let path = PathBuf::from("/walls");
    assert_eq!(value(&path), Some(path.clone()));
    assert_eq!(value(path.as_path()), Some(path.clone()));
    assert_eq!(value("/walls"), Some(path));
  }
}
