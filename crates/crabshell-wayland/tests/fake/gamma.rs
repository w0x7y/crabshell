//! `wlr-gamma-control-unstable-v1`, with ramps of 4 entries. Logs
//! `gamma control <output>`, then `gamma set <output> <r> <g> <b>` with
//! each ramp's last entry, or `gamma failed <output>` when it refuses,
//! and `gamma destroyed <output>`.

use std::io::Read;

use wayland_protocols_wlr::gamma_control::v1::server::{
  zwlr_gamma_control_manager_v1::{self, ZwlrGammaControlManagerV1},
  zwlr_gamma_control_v1::{self, ZwlrGammaControlV1},
};
use wayland_server::protocol::wl_output::WlOutput;
use wayland_server::{Client, DataInit, Dispatch, DisplayHandle, GlobalDispatch, New};

use super::State;

/// The entries in each ramp.
pub const SIZE: usize = 4;

/// Offers the manager; `refuse` answers every control with `failed`, as
/// when another program holds the gamma.
pub(super) fn globals(handle: &DisplayHandle, refuse: bool) {
  handle.create_global::<State, ZwlrGammaControlManagerV1, bool>(1, refuse);
}

impl GlobalDispatch<ZwlrGammaControlManagerV1, bool> for State {
  fn bind(
    _: &mut State,
    _: &DisplayHandle,
    _: &Client,
    resource: New<ZwlrGammaControlManagerV1>,
    &refuse: &bool,
    init: &mut DataInit<'_, State>,
  ) {
    init.init(resource, refuse);
  }
}

impl State {
  /// `FAKE-1` or `FAKE-2`, by the order the outputs were described.
  fn output_name(&self, output: &WlOutput) -> String {
    let index = self.outputs.iter().position(|known| known == output);
    format!("FAKE-{}", index.map_or(0, |index| index + 1))
  }
}

impl Dispatch<ZwlrGammaControlManagerV1, bool> for State {
  fn request(
    state: &mut State,
    _: &Client,
    _: &ZwlrGammaControlManagerV1,
    request: zwlr_gamma_control_manager_v1::Request,
    &refuse: &bool,
    _: &DisplayHandle,
    init: &mut DataInit<'_, State>,
  ) {
    if let zwlr_gamma_control_manager_v1::Request::GetGammaControl { id, output } = request {
      let name = state.output_name(&output);
      state.log(format!("gamma control {name}"));
      let control = init.init(id, name.clone());
      if refuse {
        state.log(format!("gamma failed {name}"));
        control.failed();
      } else {
        control.gamma_size(SIZE as u32);
      }
    }
  }
}

impl Dispatch<ZwlrGammaControlV1, String> for State {
  fn request(
    state: &mut State,
    _: &Client,
    _: &ZwlrGammaControlV1,
    request: zwlr_gamma_control_v1::Request,
    name: &String,
    _: &DisplayHandle,
    _: &mut DataInit<'_, State>,
  ) {
    match request {
      zwlr_gamma_control_v1::Request::SetGamma { fd } => {
        let mut bytes = Vec::new();
        std::fs::File::from(fd)
          .read_to_end(&mut bytes)
          .expect("the ramps");
        assert_eq!(bytes.len(), SIZE * 3 * 2, "three ramps of u16");
        let entry = |i: usize| u16::from_ne_bytes([bytes[i * 2], bytes[i * 2 + 1]]);
        let [r, g, b] = [1, 2, 3].map(|ramp| entry(ramp * SIZE - 1));
        state.log(format!("gamma set {name} {r} {g} {b}"));
      }
      zwlr_gamma_control_v1::Request::Destroy => state.log(format!("gamma destroyed {name}")),
      _ => {}
    }
  }
}
