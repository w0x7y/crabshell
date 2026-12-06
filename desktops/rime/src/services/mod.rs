//! What the shell reads from the rest of the desktop, one module per rime
//! singleton. Made once in the root closure and shared: `Services::get(cx)`.

pub mod audio;
pub mod bt;
pub mod kbd;
pub mod media;
pub mod net;
pub mod notifs;
pub mod session;
pub mod walls;
pub mod weather;

use crabshell::prelude::*;

/// Night light's color temperature while on.
pub const KELVIN: u32 = 4500;

#[derive(Clone, Copy)]
pub struct Services {
  pub audio: audio::Audio,
  pub bt: bt::Bt,
  pub kbd: kbd::Kbd,
  pub media: media::Media,
  pub net: net::Net,
  pub notifs: notifs::Notifs,
  /// Night light, held at `KELVIN` while on.
  pub night: Signal<bool>,
  pub walls: walls::Walls,
  /// Weather city setting, `"UNSET"` until the user sets one.
  pub weather_location: Signal<String>,
}

impl Services {
  pub fn provide(cx: &Cx) -> Services {
    let services = Services {
      audio: audio::Audio::new(cx),
      bt: bt::Bt::new(cx),
      kbd: kbd::Kbd::new(cx),
      media: media::Media::new(cx),
      net: net::Net::new(cx),
      notifs: notifs::Notifs::new(cx),
      night: cx.signal(false),
      walls: walls::Walls::new(cx),
      weather_location: cx.saved_state("weather_location", String::from(weather::UNSET)),
    };
    cx.provide(services);
    let night = services.night;
    cx.night_light(move || night.get().then_some(KELVIN));
    // Start native clipboard history and register the default Bluetooth pairing agent.
    let _ = cx.clipboard().history();
    cx.bluetooth_agent().make_default();
    services
  }

  pub fn get(cx: &Cx) -> Services {
    *cx
      .service::<Services>()
      .expect("the root closure provides the services")
  }
}
