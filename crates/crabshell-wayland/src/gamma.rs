//! Night light: every output's gamma ramps tinted toward a color
//! temperature, through `wlr-gamma-control-unstable-v1`.

use std::io::{Seek, Write};
use std::os::fd::AsFd;

use smithay_client_toolkit::reexports::client::protocol::wl_output::WlOutput;
use smithay_client_toolkit::reexports::client::{Connection, Dispatch, QueueHandle};
use wayland_protocols_wlr::gamma_control::v1::client::zwlr_gamma_control_manager_v1::{
  self, ZwlrGammaControlManagerV1,
};
use wayland_protocols_wlr::gamma_control::v1::client::zwlr_gamma_control_v1::{
  self, ZwlrGammaControlV1,
};

use crate::platform::Platform;

/// The lowest and highest temperatures taken, in kelvin; others are
/// clamped to them.
pub(crate) const KELVIN: (u32, u32) = (1000, 10000);

/// The most entries a ramp may have: a compositor's size past it is
/// logged and skipped. Real ones are 256 to 4096.
const MAX_RAMP: u32 = 65536;

/// The gamma manager, the temperature asked for, and each output's control.
pub(crate) struct Gamma {
  manager: Option<ZwlrGammaControlManagerV1>,
  kelvin: Option<u32>,
  controls: Vec<Control>,
  /// Whether night light was asked for without the protocol, logged once.
  warned: bool,
}

impl Gamma {
  pub(crate) fn new(manager: Option<ZwlrGammaControlManagerV1>) -> Gamma {
    Gamma {
      manager,
      kelvin: None,
      controls: Vec::new(),
      warned: false,
    }
  }
}

/// One output's gamma control. Destroying it gives the output back its
/// own ramps.
struct Control {
  output: WlOutput,
  control: ZwlrGammaControlV1,
  /// The ramps' size, once the compositor gave it.
  size: Option<u32>,
  /// The compositor refused it, as when another program, such as
  /// wlsunset, holds the output's gamma; asked again only after night
  /// light is turned off and on.
  failed: bool,
}

impl Drop for Control {
  fn drop(&mut self) {
    self.control.destroy();
  }
}

impl Platform {
  /// Tints every output, and each one announced later, toward `kelvin`,
  /// clamped to 1000 to 10000; 6500 shows colors as they are. `None` gives
  /// every output back its own ramps. The compositor lets one program hold
  /// an output's gamma, so one it refuses is logged and skipped, and a
  /// shell that isn't [alone](Self::set_alone) waits until it is. Without
  /// `wlr-gamma-control-unstable-v1` nothing changes, and that is logged
  /// once.
  pub fn set_night_light(&mut self, kelvin: Option<u32>) {
    let kelvin = kelvin.map(|kelvin| kelvin.clamp(KELVIN.0, KELVIN.1));
    if self.gamma.kelvin != kelvin {
      self.gamma.kelvin = kelvin;
      self.apply_night_light();
    }
  }

  /// Sends the temperature asked for to every output, or gives them back.
  pub(crate) fn apply_night_light(&mut self) {
    let Some(kelvin) = self.gamma.kelvin else {
      self.gamma.controls.clear();
      return;
    };
    if self.gamma.manager.is_none() {
      if !std::mem::replace(&mut self.gamma.warned, true) {
        tracing::warn!(
          "the compositor lacks wlr-gamma-control-unstable-v1, so night light does nothing"
        );
      }
      return;
    }
    let outputs: Vec<WlOutput> = self
      .known
      .iter()
      .map(|(output, _)| output.clone())
      .collect();
    for output in &outputs {
      self.gamma_output(output);
    }
    for control in &self.gamma.controls {
      control.apply(kelvin);
    }
  }

  /// Asks for a gamma control on `output`, just announced, while night
  /// light is on and the shell is alone.
  pub(crate) fn gamma_output(&mut self, output: &WlOutput) {
    let gamma = &mut self.gamma;
    let (Some(manager), Some(_), true) = (&gamma.manager, gamma.kelvin, self.alone) else {
      return;
    };
    if gamma
      .controls
      .iter()
      .any(|control| control.output == *output)
    {
      return;
    }
    let control = manager.get_gamma_control(output, &self.qh, ());
    gamma.controls.push(Control {
      output: output.clone(),
      control,
      size: None,
      failed: false,
    });
  }

  /// Drops `output`'s control, as the output went.
  pub(crate) fn gamma_output_gone(&mut self, output: &WlOutput) {
    self
      .gamma
      .controls
      .retain(|control| control.output != *output);
  }

  /// How many outputs night light holds the gamma of, as tests check.
  pub fn night_light_outputs(&self) -> usize {
    let held = self.gamma.controls.iter();
    held
      .filter(|control| !control.failed && control.size.is_some())
      .count()
  }

  /// The name of the output `output` is, for the log.
  fn output_name(&self, output: &WlOutput) -> String {
    let known = self.known.iter().find(|(known, _)| known == output);
    known.map_or_else(|| String::from("an output"), |(_, info)| info.name.clone())
  }
}

impl Control {
  /// Marks it refused and destroys it, as the protocol asks; it stays
  /// listed so it isn't asked for again.
  fn fail(&mut self) {
    self.failed = true;
    self.control.destroy();
  }

  /// Sends ramps for `kelvin`, if the size is known and the compositor
  /// didn't refuse.
  fn apply(&self, kelvin: u32) {
    let Some(size) = self.size.filter(|_| !self.failed) else {
      return;
    };
    if let Err(error) = self.send(size, kelvin) {
      tracing::warn!(%error, "couldn't write the gamma ramps; night light skips an output");
    }
  }

  fn send(&self, size: u32, kelvin: u32) -> std::io::Result<()> {
    let ramps = ramps(size as usize, kelvin);
    let bytes: Vec<u8> = ramps.iter().flat_map(|entry| entry.to_ne_bytes()).collect();
    let fd = rustix::fs::memfd_create("crabshell-gamma", rustix::fs::MemfdFlags::CLOEXEC)?;
    let mut file = std::fs::File::from(fd);
    file.write_all(&bytes)?;
    file.rewind()?;
    self.control.set_gamma(file.as_fd());
    Ok(())
  }
}

/// The red, green and blue ramps, one after another, each `size` entries
/// from 0 to that channel's share of white at `kelvin`.
pub(crate) fn ramps(size: usize, kelvin: u32) -> Vec<u16> {
  let white = white_point(kelvin);
  let last = size.saturating_sub(1).max(1) as f64;
  let channel =
    |share: f64| (0..size).map(move |i| (i as f64 / last * share * 65535.0).round() as u16);
  white.into_iter().flat_map(channel).collect()
}

/// How much of each channel shows at `kelvin`, from 0 to 1, with 6500 K
/// as 1, 1, 1: Tanner Helland's fit to the black-body colors, over its
/// value at 6500 K.
pub(crate) fn white_point(kelvin: u32) -> [f64; 3] {
  let fit = |kelvin: u32| {
    let t = f64::from(kelvin) / 100.0;
    let red = if t <= 66.0 {
      255.0
    } else {
      329.698_727_446 * (t - 60.0).powf(-0.133_204_759_2)
    };
    let green = if t <= 66.0 {
      99.470_802_586_1 * t.ln() - 161.119_568_166_1
    } else {
      288.122_169_528_3 * (t - 60.0).powf(-0.075_514_849_2)
    };
    let blue = if t >= 66.0 {
      255.0
    } else if t <= 19.0 {
      0.0
    } else {
      138.517_731_223_1 * (t - 10.0).ln() - 305.044_792_730_7
    };
    [red, green, blue].map(|channel: f64| channel.clamp(0.0, 255.0))
  };
  let (at, neutral) = (fit(kelvin), fit(6500));
  [0, 1, 2].map(|i| (at[i] / neutral[i]).clamp(0.0, 1.0))
}

impl Dispatch<ZwlrGammaControlV1, ()> for Platform {
  fn event(
    platform: &mut Platform,
    proxy: &ZwlrGammaControlV1,
    event: zwlr_gamma_control_v1::Event,
    _: &(),
    _: &Connection,
    _: &QueueHandle<Platform>,
  ) {
    let kelvin = platform.gamma.kelvin;
    let Some(index) = platform
      .gamma
      .controls
      .iter()
      .position(|c| c.control == *proxy)
    else {
      return;
    };
    let output = platform.gamma.controls[index].output.clone();
    match event {
      zwlr_gamma_control_v1::Event::GammaSize { size } if (1..=MAX_RAMP).contains(&size) => {
        let control = &mut platform.gamma.controls[index];
        control.size = Some(size);
        if let Some(kelvin) = kelvin {
          control.apply(kelvin);
        }
      }
      zwlr_gamma_control_v1::Event::GammaSize { size } => {
        let name = platform.output_name(&output);
        tracing::warn!(
          size,
          "{name} gave a gamma size out of 1 to {MAX_RAMP}; night light skips it"
        );
        platform.gamma.controls[index].fail();
      }
      zwlr_gamma_control_v1::Event::Failed => {
        let name = platform.output_name(&output);
        tracing::warn!(
          "the compositor refused {name}'s gamma, as when another program such as wlsunset \
           holds it; night light skips it"
        );
        platform.gamma.controls[index].fail();
      }
      _ => {}
    }
  }
}

impl Dispatch<ZwlrGammaControlManagerV1, ()> for Platform {
  fn event(
    _: &mut Platform,
    _: &ZwlrGammaControlManagerV1,
    _: zwlr_gamma_control_manager_v1::Event,
    _: &(),
    _: &Connection,
    _: &QueueHandle<Platform>,
  ) {
  }
}
