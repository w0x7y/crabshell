//! Dragging a panel that has a [`position`](crate::PanelWindow::position):
//! `cx.start_move()` from a handle's `on_press`, then the pointer's
//! relative motion, which the platform hands over, until the left button
//! comes up.

use crate::geometry::{Point, Size};
use crate::tree::{Tree, borrow};
use crate::window::Window;

impl Window {
  /// Tells a panel its output's size in logical pixels, which a panel
  /// with a position is kept inside.
  pub fn set_output_size(&self, size: Size) {
    let mut tree = borrow(&self.tree);
    if tree.surface.bounds != Some(size) {
      tree.surface.bounds = Some(size);
      tree.surface.changed |= tree.surface.position.is_some();
    }
  }

  /// Whether the panel is being dragged: from `cx.start_move()` until the
  /// left button comes up or the pointer leaves. Meanwhile the platform
  /// hands the pointer's relative motion to [`move_by`](Self::move_by).
  pub fn moving(&self) -> bool {
    self.tree.borrow().surface.moving.is_some()
  }

  /// Moves a panel being dragged by `delta`, the pointer's motion in
  /// logical pixels, kept inside its output, and writes its position.
  /// Relative motion, unlike the pointer's place on the panel, doesn't
  /// change when the panel itself moves under the pointer.
  pub fn move_by(&self, delta: Point) {
    let write = {
      let mut tree = borrow(&self.tree);
      let Some(from) = tree.surface.moving else {
        return;
      };
      let to = tree.keep_inside(Point::new(from.x + delta.x, from.y + delta.y));
      tree.surface.moving = Some(to);
      tree
        .surface
        .position_signal
        .filter(|_| to != from)
        .map(|signal| (signal, to))
    };
    // Written with the tree released: an effect may read the panel.
    if let Some((signal, to)) = write {
      signal.try_set(to);
    }
  }
}

impl Tree {
  /// `at` moved the least that keeps a panel of its requested size inside
  /// its output, once the platform said how big that is.
  pub(crate) fn keep_inside(&self, at: Point) -> Point {
    let (width, height) = self.requested_size();
    let bounds = self.surface.bounds;
    let side = |at: f32, length: u32, bound: Option<f32>| {
      let far = bound.map_or(f32::MAX, |bound| (bound - length as f32).max(0.0));
      if at.is_finite() {
        at.clamp(0.0, far)
      } else {
        0.0
      }
    };
    Point::new(
      side(at.x, width, bounds.map(|size| size.width)),
      side(at.y, height, bounds.map(|size| size.height)),
    )
  }

  /// Where a panel with a position shows, in whole logical pixels.
  pub(crate) fn placed(&self) -> Option<Point> {
    let at = self.keep_inside(self.surface.position?);
    Some(Point::new(at.x.round(), at.y.round()))
  }

  /// Starts dragging a panel with a position from where it shows. The
  /// press that asked lets go, so its button neither clicks nor drags.
  pub(crate) fn start_panel_move(&mut self) {
    self.surface.moving = self.surface.position.map(|at| self.keep_inside(at));
    self.cancel_press();
  }
}
