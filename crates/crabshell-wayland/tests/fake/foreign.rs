//! One window from another program, `editor`, listed through
//! `wlr-foreign-toplevel-management`, which logs `activate editor`.

use wayland_protocols_wlr::foreign_toplevel::v1::server::{
  zwlr_foreign_toplevel_handle_v1::{self, ZwlrForeignToplevelHandleV1},
  zwlr_foreign_toplevel_manager_v1::ZwlrForeignToplevelManagerV1,
};
use wayland_server::{Client, DataInit, Dispatch, DisplayHandle, GlobalDispatch, New, Resource};

use super::State;

pub(super) fn globals(handle: &DisplayHandle) {
  handle.create_global::<State, ZwlrForeignToplevelManagerV1, ()>(3, ());
}

impl GlobalDispatch<ZwlrForeignToplevelManagerV1, ()> for State {
  fn bind(
    _: &mut State,
    handle: &DisplayHandle,
    client: &Client,
    manager: New<ZwlrForeignToplevelManagerV1>,
    _: &(),
    init: &mut DataInit<'_, State>,
  ) {
    let manager = init.init(manager, ());
    let toplevel = client
      .create_resource::<ZwlrForeignToplevelHandleV1, _, State>(handle, 3, ())
      .expect("a toplevel");
    manager.toplevel(&toplevel);
    toplevel.title("editor".into());
    toplevel.app_id("editor".into());
    toplevel.done();
  }
}

ignore!(ZwlrForeignToplevelManagerV1: ());

impl Dispatch<ZwlrForeignToplevelHandleV1, ()> for State {
  fn request(
    state: &mut State,
    _: &Client,
    _: &ZwlrForeignToplevelHandleV1,
    request: zwlr_foreign_toplevel_handle_v1::Request,
    _: &(),
    _: &DisplayHandle,
    _: &mut DataInit<'_, State>,
  ) {
    if let zwlr_foreign_toplevel_handle_v1::Request::Activate { .. } = request {
      state.log(String::from("activate editor"));
    }
  }
}
