//! Dragging a panel: while one is being moved, the pointer's relative
//! motion, through `zwp_relative_pointer_v1`, goes to it. A position on
//! the panel would shift as the panel moves under the pointer, and which
//! events come before the compositor moved it can't be told apart.

use std::sync::atomic::{AtomicBool, Ordering};

use crabshell_ui::Point;
use smithay_client_toolkit::reexports::client::protocol::wl_pointer::WlPointer;
use smithay_client_toolkit::reexports::client::{Connection, Dispatch, QueueHandle, delegate_noop};
use wayland_protocols::wp::relative_pointer::zv1::client::zwp_relative_pointer_manager_v1::ZwpRelativePointerManagerV1;
use wayland_protocols::wp::relative_pointer::zv1::client::zwp_relative_pointer_v1::{
  self, ZwpRelativePointerV1,
};

use crate::platform::Platform;
use crate::windows::WindowId;

impl Platform {
  /// Gives `pointer` a relative pointer while the window it is over is
  /// being moved, and takes it away after, so nothing else hears its
  /// motion twice.
  pub(crate) fn follow_move(&mut self, pointer: &WlPointer, qh: &QueueHandle<Platform>) {
    let Some(ours) = self
      .pointers
      .iter_mut()
      .find(|ours| &ours.pointer == pointer)
    else {
      return;
    };
    let moving = ours
      .cursor
      .focus()
      .and_then(|id| self.windows.get(id))
      .filter(|entry| entry.window.moving())
      .map(|entry| entry.id);
    match (moving, &ours.relative) {
      (Some(id), None) => match &self.relative_pointers {
        Some(manager) => ours.relative = Some(manager.get_relative_pointer(pointer, qh, id)),
        None => {
          static WARNED: AtomicBool = AtomicBool::new(false);
          if !WARNED.swap(true, Ordering::Relaxed) {
            tracing::warn!(
              "the compositor lacks zwp_relative_pointer_manager_v1, so panels can't be dragged"
            );
          }
        }
      },
      (None, Some(_)) => {
        if let Some(relative) = ours.relative.take() {
          relative.destroy();
        }
      }
      _ => {}
    }
  }
}

impl Dispatch<ZwpRelativePointerV1, WindowId> for Platform {
  fn event(
    platform: &mut Platform,
    _: &ZwpRelativePointerV1,
    event: zwp_relative_pointer_v1::Event,
    id: &WindowId,
    _: &Connection,
    _: &QueueHandle<Platform>,
  ) {
    if let zwp_relative_pointer_v1::Event::RelativeMotion { dx, dy, .. } = event
      && let Some(entry) = platform.windows.get(*id)
      && dx.is_finite()
      && dy.is_finite()
    {
      entry.window.move_by(Point::new(dx as f32, dy as f32));
    }
  }
}

delegate_noop!(Platform: ZwpRelativePointerManagerV1);
