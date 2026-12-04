//! Spectrum meters: the analyzer on synthetic sines, and the meter's
//! stream against the fake server, which sends no sound. The
//! private-server tests hear a real tone.

use std::f32::consts::TAU;
use std::time::{Duration, Instant};

use crabshell_reactive::Runtime;

use super::fake::{CREATE_RECORD_STREAM, FakePulse};
use super::{NORM, NOTHING, connected, libpulse_shared, logs_of, node_info};
use crate::ServicesExt;
use crate::audio::spectrum::{Analyzer, FALL, RATE};
use crate::audio::{Event, NodeInfo, PeakTarget};

/// `samples` of a sine at `hz` as loud as `amplitude`, as the server
/// sends them.
fn sine(hz: f32, amplitude: f32, samples: usize) -> Vec<u8> {
  let at = |n: usize| amplitude * (TAU * hz * n as f32 / RATE as f32).sin();
  (0..samples).flat_map(|n| at(n).to_ne_bytes()).collect()
}

/// The band each of `bands` log-spaced bands from 50 Hz to 10 kHz puts
/// `hz` in.
fn band_of(hz: f32, bands: usize) -> usize {
  let pitch = (hz / 50.0).ln() / (10_000.0_f32 / 50.0).ln();
  (pitch * bands as f32) as usize
}

/// The middle of `band` of `bands`, in pitch.
fn middle(band: usize, bands: usize) -> f32 {
  50.0 * 200.0_f32.powf((band as f32 + 0.5) / bands as f32)
}

/// The loudest band.
fn loudest(levels: &[f32]) -> usize {
  let louder = |a: &(usize, &f32), b: &(usize, &f32)| a.1.total_cmp(b.1);
  levels.iter().enumerate().max_by(louder).expect("a band").0
}

/// An analyzer after hearing `bytes` long enough for its levels to settle.
fn settled(bands: usize, bytes: &[u8]) -> Analyzer {
  let mut analyzer = Analyzer::new(bands);
  for _ in 0..30 {
    analyzer.push(bytes);
    analyzer.update();
  }
  analyzer
}

#[test]
fn a_sine_shows_loudest_in_its_own_band() {
  for bands in [8, 16, 32] {
    for band in [1, bands / 4, bands / 2, bands - 2] {
      let hz = middle(band, bands);
      assert_eq!(band_of(hz, bands), band);
      let levels = settled(bands, &sine(hz, 0.5, 2048)).levels;
      assert_eq!(loudest(&levels), band, "{hz} Hz in {bands}: {levels:?}");
      // Half of full scale is 6 dB down, a tenth of the 60 dB shown. A
      // sine between two bins loses up to 1.42 dB to the Hann window.
      let expected = 1.0 - 20.0 * 2.0_f32.log10() / 60.0;
      let level = levels[band];
      assert!(
        (expected - 0.025..=expected + 0.001).contains(&level),
        "{hz} Hz: {level}"
      );
    }
  }
}

#[test]
fn a_sine_far_from_a_band_leaves_it_dark() {
  let bands = 16;
  let levels = settled(bands, &sine(middle(12, bands), 0.5, 2048)).levels;
  assert!(levels[2] < 0.1, "{levels:?}");
  assert_eq!(levels[0], 0.0, "{levels:?}");
}

#[test]
fn silence_and_samples_that_are_not_numbers_show_nothing() {
  let logs = logs_of(|| {
    let mut garbage = Vec::new();
    for sample in [f32::NAN, f32::INFINITY, f32::NEG_INFINITY, 0.0] {
      garbage.extend(sample.to_ne_bytes().repeat(600));
    }
    // A loud tone first, which the garbage must push out.
    let mut analyzer = settled(16, &sine(1000.0, 1.0, 2048));
    for _ in 0..30 {
      analyzer.push(&garbage);
      // Half a sample, left out.
      analyzer.push(&[0x7f, 0x7f]);
      analyzer.update();
    }
    assert_eq!(analyzer.levels, [0.0; 16]);
  });
  assert_eq!(logs.matches("isn't a number").count(), 1, "{logs}");
}

#[test]
fn a_band_rises_fast_and_falls_to_zero_in_a_bounded_time() {
  let tone = sine(1000.0, 1.0, 600);
  let mut analyzer = Analyzer::new(16);
  let band = band_of(1000.0, 16);
  for _ in 0..4 {
    analyzer.push(&tone);
    analyzer.update();
  }
  assert!(analyzer.levels[band] > 0.9, "{:?}", analyzer.levels);
  let peak = analyzer.levels[band];
  // One reading of silence lowers it by one step, not to 0.
  analyzer.push(&[0; 2048 * 4]);
  analyzer.update();
  assert_eq!(analyzer.levels[band], peak - FALL);
  let mut steps = 1;
  while analyzer.fall() {
    steps += 1;
  }
  assert!(steps <= 24, "{steps} steps");
  assert_eq!(analyzer.levels, [0.0; 16]);
}

fn speakers(running: bool) -> Event {
  Event::Sinks(vec![NodeInfo {
    running,
    ..node_info(3, "speakers", &[NORM; 2], false)
  }])
}

#[test]
fn a_spectrum_records_mono_at_its_rate_only_while_its_sink_plays() {
  let _one = libpulse_shared();
  let fake = FakePulse::new("spectrum-opens");
  let (shell, mut client) = connected(&fake);
  shell.send(speakers(false));
  let levels = shell
    .cx
    .audio()
    .spectrum(PeakTarget::Sink("speakers".to_owned()), 8);
  Runtime::current().flush();
  assert_eq!(levels.get_untracked(), [0.0; 8]);
  assert_eq!(client.command_numbers(), NOTHING, "suspended");
  shell.send(speakers(true));
  let sent = client.commands();
  assert_eq!(sent.len(), 1, "{sent:?}");
  let (command, rest) = &sent[0];
  assert_eq!(*command, CREATE_RECORD_STREAM);
  assert!(String::from_utf8_lossy(rest).contains("speakers.monitor"));
  // 32-bit floats, one channel, 24000 a second.
  let float = if cfg!(target_endian = "little") { 5 } else { 6 };
  let spec = [b'a', float, 1, 0, 0, 0x5d, 0xc0];
  assert!(rest.windows(spec.len()).any(|w| w == spec), "{rest:?}");
}

#[test]
fn a_quiet_spectrum_falls_to_zero_then_wakes_nothing() {
  let _one = libpulse_shared();
  let fake = FakePulse::new("spectrum-falls");
  let (mut shell, _client) = connected(&fake);
  shell.send(speakers(true));
  let levels = shell
    .cx
    .audio()
    .spectrum(PeakTarget::Sink("speakers".to_owned()), 4);
  Runtime::current().flush();
  // As a loud reading left them.
  {
    let service = shell.service();
    let mut pulse = service.pulse.borrow_mut();
    let meter = &mut pulse.as_mut().expect("libpulse started").meters[0];
    let analyzer = meter.analyzer.as_mut().expect("a spectrum");
    analyzer.levels = vec![1.0; 4];
    meter.peaks.set(vec![1.0; 4]);
  }
  shell.send(speakers(false));
  assert_eq!(levels.get_untracked(), [1.0; 4], "falls, not drops");
  let start = Instant::now();
  shell.run_until(|_| levels.get_untracked()[0] < 1.0);
  let first = levels.get_untracked()[0];
  assert!(first > 0.5, "one step: {first}");
  shell.run_until(|_| levels.get_untracked() == [0.0; 4]);
  let took = start.elapsed();
  assert!(took < Duration::from_millis(900), "{took:?}");
  // One wakeup: the one that ends the run.
  assert_eq!(shell.run_for(Duration::from_secs(1)), 1);
  assert!(!shell.service().falling.get());
}

#[test]
fn a_spectrum_closes_with_its_context_and_logs_a_panicking_target() {
  let _one = libpulse_shared();
  let fake = FakePulse::new("spectrum-goes");
  let (shell, mut client) = connected(&fake);
  shell.send(speakers(true));
  let runtime = Runtime::current();
  let before = runtime.node_count();
  let logs = logs_of(|| {
    let cx = shell.cx.child();
    let which = cx.signal(false);
    let levels = cx.audio().spectrum(
      move || {
        assert!(which.get(), "no target yet");
        Some(PeakTarget::Sink("speakers".to_owned()))
      },
      300,
    );
    runtime.flush();
    assert_eq!(levels.get_untracked().len(), 256);
    assert_eq!(client.command_numbers(), NOTHING);
    which.set(true);
    runtime.flush();
    assert_eq!(client.command_numbers(), [CREATE_RECORD_STREAM]);
    cx.owner().dispose();
    assert!(shell.service().meters.borrow().is_empty());
    assert_eq!(levels.try_get(), None);
  });
  assert_eq!(runtime.node_count(), before);
  let panicked = logs
    .lines()
    .find(|line| line.contains("panicked choosing its target: no target yet"))
    .unwrap_or_else(|| panic!("{logs}"));
  let logged =
    "cx.audio().spectrum (called at crates/crabshell-services/src/audio/tests/spectrum.rs";
  assert!(panicked.contains(logged), "{panicked}");
  assert!(logs.contains("asked for 300 bands; it gets 256"), "{logs}");
}

#[test]
fn no_bands_record_nothing() {
  let _one = libpulse_shared();
  let fake = FakePulse::new("spectrum-none");
  let (shell, mut client) = connected(&fake);
  shell.send(speakers(true));
  let levels = shell
    .cx
    .audio()
    .spectrum(PeakTarget::Sink("speakers".to_owned()), 0);
  Runtime::current().flush();
  assert_eq!(levels.get_untracked(), Vec::<f32>::new());
  assert_eq!(client.command_numbers(), NOTHING);
}
