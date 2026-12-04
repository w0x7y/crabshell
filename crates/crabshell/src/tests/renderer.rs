//! `CRABSHELL_RENDERER` and `cx.set_renderer`: backend selection, override
//! precedence, and graceful handling outside a running shell.

use std::time::Duration;

use crabshell_reactive::Runtime;
use crabshell_ui::Cx;
use crabshell_wayland::EventLoop;
use smithay_client_toolkit::reexports::client::Connection;

use super::fake::{Fake, Globals};

use crate::prelude::*;
use crate::shell::{Shell, renderer_backend};

#[test]
fn crabshell_renderer_names_cpu_or_gpu() {
  assert_eq!(renderer_backend(None), (None, None));
  assert_eq!(renderer_backend(Some("")), (None, None));
  assert_eq!(renderer_backend(Some("  ")), (None, None));
  assert_eq!(
    renderer_backend(Some("cpu")),
    (Some(RenderBackend::Cpu), None)
  );
  assert_eq!(
    renderer_backend(Some(" GPU ")),
    (Some(RenderBackend::Gpu), None)
  );
  let (backend, problem) = renderer_backend(Some("vulkan"));
  assert_eq!(backend, None);
  assert_eq!(
    problem.as_deref(),
    Some("CRABSHELL_RENDERER=\"vulkan\" isn't a renderer (cpu or gpu); keeping the default")
  );
}

#[test]
fn set_renderer_outside_shell_logs_an_error() {
  let cx = Cx::new(Runtime::current().new_owner());
  let logs = super::capture_logs(|| cx.set_renderer(RenderBackend::Gpu));
  assert!(
    logs.contains("cx.set_renderer needs the shell crabshell::run starts"),
    "{logs}"
  );
  cx.owner().dispose();
}

#[test]
fn renderer_override_ignores_config_set_renderer() {
  let (_fake, stream) = Fake::start(Globals::default());
  let connection = Connection::from_socket(stream).expect("a connection");
  let event_loop = EventLoop::with_connection(connection).expect("the platform starts");
  let mut shell = None;
  let logs = super::capture_logs(|| {
    let built = Shell::build(
      event_loop,
      serde_json::Map::new(),
      None,
      None,
      false,
      Some(RenderBackend::Cpu),
      |cx| {
        cx.set_renderer(RenderBackend::Gpu);
      },
    )
    .expect("root runs");
    shell = Some(built);
  });
  let mut shell = shell.expect("the shell");
  shell
    .dispatch(Some(Duration::from_millis(10)))
    .expect("the connection works");
  assert!(
    logs.contains("CRABSHELL_RENDERER forces Cpu; ignoring cx.set_renderer(Gpu)"),
    "{logs}"
  );
  assert_eq!(shell.platform().renderer_backend(), RenderBackend::Cpu);
}

#[test]
fn set_renderer_reaches_the_platform() {
  let (_fake, stream) = Fake::start(Globals::default());
  let connection = Connection::from_socket(stream).expect("a connection");
  let event_loop = EventLoop::with_connection(connection).expect("the platform starts");
  let mut shell = Shell::new(event_loop, |cx| {
    cx.set_renderer(RenderBackend::Gpu);
  })
  .expect("root runs");
  let logs = super::capture_logs(|| {
    shell
      .dispatch(Some(Duration::from_millis(10)))
      .expect("the connection works");
  });
  #[cfg(not(feature = "gpu"))]
  {
    assert_eq!(shell.platform().renderer_backend(), RenderBackend::Cpu);
    assert!(logs.contains("gpu"), "fallback warning logged: {logs}");
  }
  #[cfg(feature = "gpu")]
  {
    let active = shell.platform().renderer_backend();
    assert!(
      active == RenderBackend::Gpu || logs.contains("falling back to CPU"),
      "either GPU activated or fallback was logged: {active:?}, {logs}"
    );
  }
}

#[test]
fn text_hinting_and_subpixel_order_reach_the_platform() {
  let cx = Cx::new(Runtime::current().new_owner());
  let logs = super::capture_logs(|| {
    cx.set_text_hinting(TextHinting::Normal);
    cx.set_subpixel_order(SubpixelOrder::Auto);
  });
  assert!(
    logs.contains("cx.set_text_hinting needs the shell crabshell::run starts"),
    "{logs}"
  );
  assert!(
    logs.contains("cx.set_subpixel_order needs the shell crabshell::run starts"),
    "{logs}"
  );
  cx.owner().dispose();

  let (_fake, stream) = Fake::start(Globals::default());
  let connection = Connection::from_socket(stream).expect("a connection");
  let event_loop = EventLoop::with_connection(connection).expect("the platform starts");
  let mut shell = Shell::new(event_loop, |cx| {
    cx.set_text_hinting(TextHinting::Normal);
    cx.set_subpixel_order(SubpixelOrder::Auto);
  })
  .expect("root runs");
  shell
    .dispatch(Some(Duration::from_millis(10)))
    .expect("the connection works");
  assert_eq!(shell.platform().subpixel_order(), SubpixelOrder::Auto);
  assert_eq!(
    shell.platform().text_system().hinting(),
    TextHinting::Normal
  );
}
