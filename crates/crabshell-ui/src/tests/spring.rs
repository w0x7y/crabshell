//! Springs: true physics, mass and epsilon, and a clock that stops the
//! frame one settles.

use std::time::{Duration, Instant};

use super::Harness;
use crate::animation::next_wake;
use crate::{Spring, advance_animations, animating, fire_timers};

const BOUNCY: Spring = Spring::new(200.0, 0.4);

fn tick(start: Instant, ms: u64) -> bool {
  let at = start + Duration::from_millis(ms);
  fire_timers(at);
  advance_animations(at)
}

/// Where a value on `spring` is, and how fast it goes, `seconds` after it
/// was at `x` going `v` toward `goal`: m x'' = -k (x - goal) - c x', with
/// c = 2 damping √k, stepped finely with Runge-Kutta, apart from the
/// closed form the toolkit uses.
fn physics(spring: Spring, x: f64, v: f64, goal: f64, seconds: f64) -> (f64, f64) {
  let k = f64::from(spring.stiffness);
  let c = 2.0 * f64::from(spring.damping) * k.sqrt();
  let m = f64::from(spring.mass);
  let accel = |x: f64, v: f64| (-k * (x - goal) - c * v) / m;
  let steps = (seconds * 100_000.0).ceil().max(1.0) as u64;
  let dt = seconds / steps as f64;
  let (mut x, mut v) = (x, v);
  for _ in 0..steps {
    let (k1x, k1v) = (v, accel(x, v));
    let (k2x, k2v) = (
      v + k1v * dt / 2.0,
      accel(x + k1x * dt / 2.0, v + k1v * dt / 2.0),
    );
    let (k3x, k3v) = (
      v + k2v * dt / 2.0,
      accel(x + k2x * dt / 2.0, v + k2v * dt / 2.0),
    );
    let (k4x, k4v) = (v + k3v * dt, accel(x + k3x * dt, v + k3v * dt));
    x += dt / 6.0 * (k1x + 2.0 * k2x + 2.0 * k3x + k4x);
    v += dt / 6.0 * (k1v + 2.0 * k2v + 2.0 * k3v + k4v);
  }
  (x, v)
}

fn near(got: f32, want: f64) -> bool {
  (f64::from(got) - want).abs() < 0.01
}

#[test]
fn a_spring_moves_as_the_physics_says() {
  let h = Harness::new();
  let target = h.cx.signal(0.0_f32);
  let x = h.cx.spring(move || target.get(), BOUNCY).value();
  h.runtime.flush();
  target.set(100.0);
  h.runtime.flush();
  let start = Instant::now();
  tick(start, 0);
  for ms in [16, 100, 250, 600] {
    tick(start, ms);
    let (want, _) = physics(BOUNCY, 0.0, 0.0, 100.0, ms as f64 / 1000.0);
    assert!(near(x.get(), want), "{} at {ms} ms, not {want}", x.get());
  }
}

#[test]
fn a_spring_stops_waking_the_loop_the_frame_it_settles() {
  let h = Harness::new();
  let target = h.cx.signal(0.0_f32);
  let spring = Spring::default();
  let slide = h.cx.spring(move || target.get(), spring);
  h.runtime.flush();
  target.set(100.0);
  h.runtime.flush();
  let start = Instant::now();
  let (near, slow) = (f64::from(spring.epsilon), f64::from(spring.epsilon) * 10.0);
  for frame in 0..200_u64 {
    let still = tick(start, frame * 16);
    let (x, v) = physics(spring, 0.0, 0.0, 100.0, frame as f64 * 0.016);
    let settled = (x - 100.0).abs() < near && v.abs() < slow;
    if settled {
      assert_eq!(slide.value().get(), 100.0, "it lands on the target");
      assert!(!still && !animating(), "and the clock stops that frame");
      assert_eq!(next_wake(), None, "with nothing asleep");
      assert!(!slide.running().get());
      assert!(frame > 10, "it took a while: {frame}");
      return;
    }
    assert!(still, "still moving at frame {frame}");
    assert_ne!(slide.value().get(), 100.0, "not landed at frame {frame}");
  }
  panic!("it never settled");
}

#[test]
fn mass_slows_a_spring_and_lets_it_bounce_more() {
  let h = Harness::new();
  let target = h.cx.signal(0.0_f32);
  let light = Spring::new(200.0, 0.8);
  let heavy = light.mass(4.0);
  let a = h.cx.spring(move || target.get(), light).value();
  let b = h.cx.spring(move || target.get(), heavy).value();
  h.runtime.flush();
  target.set(100.0);
  h.runtime.flush();
  let start = Instant::now();
  let (mut peak_light, mut peak_heavy) = (0.0_f32, 0.0_f32);
  for frame in 0..120_u64 {
    tick(start, frame * 16);
    if frame == 6 {
      assert!(
        b.get() < a.get(),
        "heavier is slower: {} {}",
        b.get(),
        a.get()
      );
      let (want, _) = physics(heavy, 0.0, 0.0, 100.0, 0.096);
      assert!(near(b.get(), want), "{} not {want}", b.get());
    }
    peak_light = peak_light.max(a.get());
    peak_heavy = peak_heavy.max(b.get());
  }
  // Damping 0.8 over √4 behaves as 0.4: about 25% over, not 1.5%.
  assert!(peak_light < 102.0, "{peak_light}");
  assert!(peak_heavy > 120.0, "{peak_heavy}");
}

#[test]
fn a_larger_epsilon_lands_sooner_and_closer_than_it() {
  let h = Harness::new();
  let target = h.cx.signal(0.0_f32);
  let fine = h.cx.spring(move || target.get(), Spring::default());
  let loose = h
    .cx
    .spring(move || target.get(), Spring::default().epsilon(0.25));
  h.runtime.flush();
  target.set(400.0);
  h.runtime.flush();
  let start = Instant::now();
  let (mut fine_at, mut loose_at) = (None, None);
  let mut before = 0.0_f32;
  for frame in 0..200_u64 {
    tick(start, frame * 16);
    if loose_at.is_none() && !loose.running().get() {
      loose_at = Some(frame);
      assert!((400.0 - before).abs() < 0.25, "jumped from {before}");
    }
    if fine_at.is_none() && !fine.running().get() {
      fine_at = Some(frame);
    }
    before = loose.value().get();
  }
  let (fine_at, loose_at) = (fine_at.unwrap(), loose_at.unwrap());
  assert!(loose_at + 4 < fine_at, "{loose_at} vs {fine_at}");
}

#[test]
fn a_spring_that_cant_settle_jumps() {
  let h = Harness::new();
  let target = h.cx.signal(0.0_f32);
  let values: Vec<_> = [
    Spring::new(200.0, 0.0),
    Spring::new(200.0, 0.5).mass(0.0),
    Spring::new(200.0, 0.5).epsilon(0.0),
    Spring::new(f32::NAN, 0.5),
  ]
  .into_iter()
  .map(|spring| h.cx.spring(move || target.get(), spring).value())
  .collect();
  h.runtime.flush();
  target.set(10.0);
  h.runtime.flush();
  for value in values {
    assert_eq!(value.get(), 10.0);
  }
  assert!(!animating());
}
