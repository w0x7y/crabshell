use crabshell::prelude::*;

#[derive(Clone, Copy)]
pub struct Bt {
  adapters: ReadSignal<Vec<BluetoothAdapter>>,
  pub available: Memo<bool>,
  pub enabled: Memo<bool>,
  pub connected: Memo<Vec<String>>,
}

impl Bt {
  pub fn new(cx: &Cx) -> Bt {
    let bluetooth = cx.bluetooth();
    let (adapters, devices) = (bluetooth.adapters(), bluetooth.devices());
    let enabled = cx.memo(move || adapters.with(|a| a.first().is_some_and(|a| a.powered)));
    Bt {
      adapters,
      available: cx.memo(move || adapters.with(|a| !a.is_empty())),
      enabled,
      connected: cx.memo(move || {
        if !enabled.get() {
          return Vec::new();
        }
        devices.with(|d| d.iter().filter(|d| d.connected).map(|d| d.name.clone()).collect())
      }),
    }
  }

  pub fn summary(self) -> String {
    let connected = self.connected.get();
    if !self.enabled.get() {
      "Off".into()
    } else if connected.len() == 1 {
      connected[0].clone()
    } else if connected.len() > 1 {
      format!("{} devices", connected.len())
    } else {
      "On · no devices".into()
    }
  }

  // md-bluetooth F00AF, md-bluetooth_connect F00B1, md-bluetooth_off F00B2
  pub fn glyph(self) -> u32 {
    if !self.enabled.get() {
      0xF00B2
    } else if !self.connected.get().is_empty() {
      0xF00B1
    } else {
      0xF00AF
    }
  }

  pub fn set_enabled(self, cx: &Cx, on: bool) {
    if let Some(path) = self.adapters.with_untracked(|a| a.first().map(|a| a.path.clone())) {
      cx.bluetooth().set_powered(&path, on);
    }
  }
}
