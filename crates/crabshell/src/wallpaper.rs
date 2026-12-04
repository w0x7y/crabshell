//! `Wallpaper`: a picture that covers an output, in a background window.

use std::path::PathBuf;

use crabshell_ui::{
  Cx, Edge, Fit, IconSource, Image, ImageTransition, IntoProp, Layer, Output, PanelWindow,
  Transition,
};

use crate::ShellExt;

/// A wallpaper: a picture that covers its output at the output's size and
/// scale, cropped to fill it ([`Fit::Cover`]), crossfading when its source
/// changes. [`window`](Wallpaper::window) makes the background-layer window
/// for one output, so it goes in `cx.per_output`:
///
/// ```no_run
/// use std::path::PathBuf;
///
/// use crabshell::prelude::*;
///
/// fn main() {
///     crabshell::run(|cx| {
///         // The wallpaper picked last, kept across restarts.
///         let wall = cx.saved_state("wallpaper", PathBuf::from("/usr/share/backgrounds/default.png"));
///         cx.per_output(move |cx, output| Wallpaper::new(move || wall.get()).window(cx, output));
///     });
/// }
/// ```
///
/// Setting `wall` from anywhere, such as a [`WallPicker`](crabshell_ui::WallPicker)'s
/// `on_apply`, crossfades every output to the new picture.
///
/// A picture over 24 million pixels or 8192 pixels a side, such as an 8K
/// (7680×4320) file, is refused like any [`Image`]'s, and the output
/// keeps the picture it had. Scale such a file down to 4K first.
pub struct Wallpaper(Image);

impl Wallpaper {
  /// The transition a new source comes in with unless
  /// [`transition`](Wallpaper::transition) sets another: a 600 ms
  /// crossfade.
  pub const TRANSITION: ImageTransition = ImageTransition::crossfade(Transition::new(600));

  /// A wallpaper of the file at `path`, or a closure that returns one, read
  /// as [`Image::new`] reads it.
  pub fn new(path: impl IntoProp<PathBuf>) -> Wallpaper {
    Wallpaper::of(Image::new(path))
  }

  /// A wallpaper of an [`IconSource`], or a closure that returns an
  /// `Option` of one, as [`Image::from_source`] shows it, such as
  /// `IconSource::Bytes(include_bytes!("../wall.png"))`. `None` shows
  /// nothing, and the transition fades the old picture out.
  pub fn from_source(source: impl IntoProp<Option<IconSource>>) -> Wallpaper {
    Wallpaper::of(Image::from_source(source))
  }

  fn of(image: Image) -> Wallpaper {
    Wallpaper(image.fit(Fit::Cover).transition(Wallpaper::TRANSITION))
  }

  /// How the picture fills the output when their shapes differ,
  /// [`Fit::Cover`] by default.
  pub fn fit(self, fit: impl IntoProp<Fit>) -> Wallpaper {
    Wallpaper(self.0.fit(fit))
  }

  /// How a new source comes in, [`Wallpaper::TRANSITION`] by default.
  pub fn transition(self, transition: impl IntoProp<ImageTransition>) -> Wallpaper {
    Wallpaper(self.0.transition(transition))
  }

  /// A window in the background layer of `output`, anchored to every
  /// edge, taking no space from other windows and no keyboard, named
  /// `wallpaper`, with the picture at the output's logical size from
  /// [`cx.outputs()`](ShellExt::outputs), so it follows a new mode or
  /// scale.
  pub fn window(self, cx: &Cx, output: &Output) -> PanelWindow {
    let outputs = cx.outputs();
    let name = output.name();
    let size = cx.memo(move || {
      outputs.with(|outputs| {
        let info = outputs.iter().find(|info| info.name == name);
        info.map_or((0, 0), |info| (info.width, info.height))
      })
    });
    PanelWindow::new(output)
      .layer(Layer::Background)
      .anchors(Edge::Top | Edge::Bottom | Edge::Left | Edge::Right)
      .exclusive_zone(-1)
      .namespace("wallpaper")
      .child(
        self
          .0
          .width(move || size.get().0)
          .height(move || size.get().1),
      )
  }
}
