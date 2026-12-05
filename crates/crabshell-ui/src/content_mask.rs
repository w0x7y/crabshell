//! [`PanelWindow::mask_content`]: a panel that takes the pointer only
//! where its content is, following it as it grows, shrinks and moves.

use crate::geometry::Rect;
use crate::prop::IntoProp;
use crate::region::Region;
use crate::tree::{NodeId, NodeKind, Tree};
use crate::window::PanelWindow;

impl PanelWindow {
  /// While `true`, a [`mask`](Self::mask) of `None`, the default, takes
  /// the pointer only where the window's content is, and lets every
  /// other click through: the union of the boxes of its shown widgets
  /// that draw something themselves, such as a background, a gradient, a
  /// border, text, an icon or an image, where they are drawn through
  /// their transforms, cut to the scroll views and clipping widgets
  /// around them, with their style's rounded corners. A widget at
  /// opacity 0 and everything in it counts as gone. The mask follows
  /// every frame, so content that grows, shrinks or slides inside a panel
  /// of a fixed size, as a morphing notch does, takes clicks where it is
  /// drawn. A `mask` that gives a region wins. `false` by default.
  pub fn mask_content(mut self, on: impl IntoProp<bool>) -> PanelWindow {
    self.mask_content = Some(on.into_prop());
    self
  }
}

impl Tree {
  /// The part of the window its content draws, as
  /// [`PanelWindow::mask_content`] says.
  pub(crate) fn content_mask(&self) -> Region {
    let mut region = Region::empty();
    self.add_content(self.root, None, &mut region);
    region
  }

  fn add_content(&self, id: NodeId, clip: Option<Rect>, region: &mut Region) {
    let Some(node) = self.node(id) else {
      return;
    };
    // A hidden widget and everything in it lose their rectangles.
    if node.rect.is_none() {
      return;
    }
    let style = node.effective_style();
    if style.opacity.is_some_and(|opacity| opacity <= 0.0) {
      return;
    }
    let paints = matches!(
      node.kind,
      NodeKind::Text(_)
        | NodeKind::Icon(_)
        | NodeKind::Image(_)
        | NodeKind::Capture(_)
        | NodeKind::Canvas(_)
        | NodeKind::Shader(_)
        | NodeKind::Input(_)
    ) || style.background.is_some()
      || style.gradient.is_some()
      || style.border.is_some();
    let drawn = match clip {
      Some(clip) => node.window_painted.intersect(clip),
      None => node.window_painted,
    };
    if paints && !drawn.is_empty() {
      let (x, y) = (drawn.x.floor(), drawn.y.floor());
      let (width, height) = (drawn.right().ceil() - x, drawn.bottom().ceil() - y);
      let mut part = Region::rect(x as i32, y as i32, width as u32, height as u32);
      if let Some(radii) = style.radius {
        part = part.radii(
          radii.top_left,
          radii.top_right,
          radii.bottom_right,
          radii.bottom_left,
        );
      }
      *region = std::mem::replace(region, Region::empty()).union(part);
    }
    let clip = match node.clips() {
      true => Some(clip.map_or(node.window_painted, |clip| {
        clip.intersect(node.window_painted)
      })),
      false => clip,
    };
    for &child in node.groups.iter().flatten() {
      self.add_content(child, clip, region);
    }
  }
}
