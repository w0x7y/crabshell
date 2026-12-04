//! [`ScreenCorners`]: rounds the four corners of an output by covering
//! what lies outside a quarter circle in each.

use crate::canvas::{Canvas, Path};
use crate::cx::Cx;
use crate::geometry::Point;
use crate::prop::{IntoProp, Prop};
use crate::region::Region;
use crate::style::Color;
use crate::window::{Anchors, Edge, Layer, Output, PanelWindow};

/// Rounded screen corners: four small windows in the overlay layer, one
/// in each corner of an output, each painting the area outside a quarter
/// circle of `radius` logical pixels, black by default, so the screen
/// looks rounded whatever the compositor draws below.
///
/// They reserve no space, take no keys, and let every click through to
/// what is under them. Each draws once, and again only when the radius,
/// the color or the scale changes. [`windows`](Self::windows) gives the
/// four `PanelWindow`s, so return them from `per_output`:
///
/// ```
/// use crabshell_ui::{Color, Cx, Output, PanelWindow, ScreenCorners};
///
/// fn corners(cx: &Cx, output: &Output) -> Vec<PanelWindow> {
///     let rounded = cx.signal(true);
///     ScreenCorners::new(move || if rounded.get() { 12 } else { 0 })
///         .color(Color::hex("#11111b"))
///         .windows(cx, output)
/// }
/// ```
pub struct ScreenCorners {
  radius: Prop<u32>,
  color: Prop<Color>,
}

impl ScreenCorners {
  /// The color the corners are painted in unless
  /// [`color`](Self::color) sets another.
  pub const COLOR: Color = Color::rgb(0, 0, 0);

  /// Corners rounded to `radius` logical pixels, a value or a closure. 0
  /// turns them off, leaving four clear one-pixel windows.
  pub fn new(radius: impl IntoProp<u32>) -> ScreenCorners {
    ScreenCorners {
      radius: radius.into_prop(),
      color: ScreenCorners::COLOR.into_prop(),
    }
  }

  /// The color of the area outside the curve, [`ScreenCorners::COLOR`]
  /// by default; a value or a closure, as a theme's background.
  pub fn color(mut self, color: impl IntoProp<Color>) -> ScreenCorners {
    self.color = color.into_prop();
    self
  }

  /// The four corner windows of `output`, top left first and clockwise,
  /// each `radius` logical pixels square, anchored to its corner, in the
  /// overlay layer, with an exclusive zone of -1 and an empty input
  /// region, named `crabshell-corners`.
  pub fn windows(self, cx: &Cx, output: &Output) -> Vec<PanelWindow> {
    let path = format!("PanelWindow[{}]", output.name());
    // The user's closures run only in these memos: a panic is logged with
    // the output's path, and the corners draw nothing.
    let radius = self.radius.shared();
    let radius = cx.memo(move || radius()).named(format!("{path}.radius"));
    let color = self.color.shared();
    let color = cx.memo(move || color()).named(format!("{path}.color"));
    let radius = move || radius.try_get().unwrap_or(0);
    // Each corner with where its quarter circle starts, in degrees
    // clockwise from 3 o'clock, sweeping 90 to the other edge.
    [
      (Edge::Top | Edge::Left, 180.0),
      (Edge::Top | Edge::Right, 270.0),
      (Edge::Bottom | Edge::Right, 0.0),
      (Edge::Bottom | Edge::Left, 90.0),
    ]
    .into_iter()
    .map(|(anchors, start)| {
      let canvas = Canvas::new(move |pen| {
        let side = radius();
        if let Some(color) = color.try_get()
          && side > 0
        {
          pen.fill(&corner(anchors, side as f32, start), color);
        }
      });
      // Layer-shell refuses a side of 0 here, so off is one clear pixel.
      PanelWindow::new(output)
        .anchors(anchors)
        .width(move || radius().max(1))
        .height(move || radius().max(1))
        .layer(Layer::Overlay)
        .exclusive_zone(-1)
        .mask(Region::empty())
        .namespace(String::from("crabshell-corners"))
        .child(canvas)
    })
    .collect()
  }
}

/// The area of a `side` square anchored to `anchors` between the screen's
/// corner and the quarter circle around the square's opposite corner.
fn corner(anchors: Anchors, side: f32, start: f32) -> Path {
  let x = if anchors.contains(Edge::Right) {
    side
  } else {
    0.0
  };
  let y = if anchors.contains(Edge::Bottom) {
    side
  } else {
    0.0
  };
  Path::new()
    .move_to(Point::new(x, y))
    .arc(Point::new(side - x, side - y), side, start, 90.0)
    .close()
}
