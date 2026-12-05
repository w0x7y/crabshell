//! Each output's work area: the size a layer surface anchored to all four
//! edges, with an exclusive zone of 0, is given once other layers' zones
//! are taken off. No protocol tells it otherwise, so while a watch is on
//! each output holds such a "probe", committed once without a buffer, and
//! each configure's size is its work area. A configure says no position.

use smithay_client_toolkit::reexports::client::protocol::wl_output::WlOutput;
use smithay_client_toolkit::shell::WaylandSurface;
use smithay_client_toolkit::shell::wlr_layer::{
  Anchor, KeyboardInteractivity, Layer, LayerSurface,
};

use crate::events::Event;
use crate::platform::Platform;

/// The watches on, and each output's probe while there is one.
#[derive(Default)]
pub(crate) struct WorkAreas {
  watches: usize,
  probes: Vec<(WlOutput, LayerSurface)>,
}

/// A watch from [`Platform::watch_work_areas`], to end with
/// [`Platform::unwatch_work_areas`].
#[derive(Debug, PartialEq, Eq)]
pub struct WorkAreaWatch(());

impl Platform {
  /// Keeps each output's [`work_area`](crate::OutputInfo::work_area),
  /// for every output there and each one announced later, until the
  /// last watch ends. Changes are told as [`Event::OutputChanged`]. The
  /// compositor configures a probe only when the work area may change,
  /// so it wakes nothing at rest.
  pub fn watch_work_areas(&mut self) -> WorkAreaWatch {
    self.work_areas.watches += 1;
    let outputs: Vec<WlOutput> = self
      .known
      .iter()
      .map(|(output, _)| output.clone())
      .collect();
    for output in &outputs {
      self.probe_output(output);
    }
    WorkAreaWatch(())
  }

  /// Ends a watch. After the last, the probes are destroyed and every
  /// work area is `None` again.
  pub fn unwatch_work_areas(&mut self, _: WorkAreaWatch) {
    self.work_areas.watches -= 1;
    if self.work_areas.watches == 0 {
      self.work_areas.probes.clear();
      for (_, info) in &mut self.known {
        info.work_area = None;
      }
    }
  }

  /// How many outputs hold a probe, as tests check.
  pub fn work_area_probes(&self) -> usize {
    self.work_areas.probes.len()
  }

  /// Makes `output`'s probe, just announced, while a watch is on.
  pub(crate) fn probe_output(&mut self, output: &WlOutput) {
    let areas = &self.work_areas;
    if areas.watches == 0 || areas.probes.iter().any(|(probed, _)| probed == output) {
      return;
    }
    let surface = self.compositor.create_surface(&self.qh);
    let layer = self.layer_shell.create_layer_surface(
      &self.qh,
      surface,
      Layer::Background,
      Some("crabshell-work-area"),
      Some(output),
    );
    layer.set_anchor(Anchor::all());
    layer.set_exclusive_zone(0);
    layer.set_keyboard_interactivity(KeyboardInteractivity::None);
    // An empty commit asks for the first configure; none follows.
    layer.commit();
    self.work_areas.probes.push((output.clone(), layer));
  }

  /// Drops `output`'s probe, as the output went.
  pub(crate) fn probe_gone(&mut self, output: &WlOutput) {
    self
      .work_areas
      .probes
      .retain(|(probed, _)| probed != output);
  }

  /// Takes a configure of `layer` as its output's work area, if it is a
  /// probe. A side of 0, which a compositor shouldn't send a surface
  /// anchored to both edges, leaves it unknown.
  pub(crate) fn probe_configured(
    &mut self,
    layer: &LayerSurface,
    (width, height): (u32, u32),
  ) -> bool {
    let probes = &self.work_areas.probes;
    let Some((output, _)) = probes.iter().find(|(_, probe)| probe == layer) else {
      return false;
    };
    let area = (width > 0 && height > 0).then_some((width, height));
    let known = self.known.iter_mut().find(|(known, _)| known == output);
    if let Some((_, info)) = known
      && info.work_area != area
    {
      info.work_area = area;
      let info = info.clone();
      self.notify(Event::OutputChanged(info));
    }
    true
  }

  /// Drops a probe the compositor closed, as when its output goes.
  pub(crate) fn probe_closed(&mut self, layer: &LayerSurface) -> bool {
    let before = self.work_areas.probes.len();
    self.work_areas.probes.retain(|(_, probe)| probe != layer);
    self.work_areas.probes.len() < before
  }
}
