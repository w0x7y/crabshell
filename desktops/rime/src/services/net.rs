use crabshell::prelude::*;

#[derive(Clone, Copy)]
pub struct Net {
  pub wifi_enabled: ReadSignal<bool>,
  pub wired: Memo<bool>,
  pub network: Memo<Option<WifiNetwork>>,
  pub connected: Memo<bool>,
}

impl Net {
  pub fn new(cx: &Cx) -> Net {
    let network = cx.network();
    let (devices, wifi) = (network.devices(), network.wifi_networks());
    let wired = cx.memo(move || {
      devices.with(|d| {
        d.iter()
          .any(|d| d.kind == NetworkKind::Ethernet && d.state == NetworkState::Connected)
      })
    });
    let current = cx.memo(move || wifi.with(|w| w.iter().find(|w| w.connected).cloned()));
    Net {
      wifi_enabled: network.wifi_enabled(),
      wired,
      network: current,
      connected: cx.memo(move || wired.get() || current.with(Option::is_some)),
    }
  }

  pub fn ssid(self) -> String {
    self
      .network
      .with(|n| n.as_ref().map(|n| n.ssid.clone()).unwrap_or_default())
  }
  /// 0 to 1.
  pub fn strength(self) -> f32 {
    self
      .network
      .with(|n| n.as_ref().map_or(0.0, |n| n.strength as f32 / 100.0))
  }

  // md-wifi_strength_1..4 (F091F F0922 F0925 F0928), off F092E, wired md-ethernet F0200
  pub fn glyph(self) -> u32 {
    let strength = self.strength();
    if self.wired.get() {
      0xF0200
    } else if !self.wifi_enabled.get() || self.network.with(Option::is_none) {
      0xF092E
    } else if strength > 0.75 {
      0xF0928
    } else if strength > 0.5 {
      0xF0925
    } else if strength > 0.25 {
      0xF0922
    } else {
      0xF091F
    }
  }

  pub fn set_wifi(self, cx: &Cx, on: bool) {
    cx.network().set_wifi_enabled(on);
  }
}
