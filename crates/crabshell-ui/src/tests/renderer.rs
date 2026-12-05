//! Each window's own renderer: what its builder asks for, a change
//! repainting that window whole, and a panicking binding.

use super::{Harness, capture_logs};
use crate::{
  Button, FloatingWindow, Icon, Lock, Output, Point, PointerButton, PopupWindow, Rect,
  RenderBackend, Row, SessionLock, Size, Window,
};

#[test]
fn a_window_without_a_renderer_leaves_it_to_the_shell() {
  let mut h = Harness::new();
  assert_eq!(h.window(h.panel(), 200.0, 30.0).renderer(), None);
}

#[test]
fn a_renderer_change_repaints_only_that_window_whole() {
  let mut h = Harness::new();
  let gpu = h.cx.signal(false);
  let picker = h.window(
    h.panel().renderer(move || {
      if gpu.get() {
        RenderBackend::Gpu
      } else {
        RenderBackend::Cpu
      }
    }),
    200.0,
    30.0,
  );
  let bar = h.window(h.panel().renderer(RenderBackend::Cpu), 200.0, 30.0);
  assert_eq!(picker.renderer(), Some(RenderBackend::Cpu));
  assert_eq!(bar.renderer(), Some(RenderBackend::Cpu));
  picker.take_damage();
  bar.take_damage();
  assert!(picker.take_surface_changed());

  gpu.set(true);
  h.frame(&picker);
  assert_eq!(picker.renderer(), Some(RenderBackend::Gpu));
  assert_eq!(picker.take_damage(), [Rect::new(0.0, 0.0, 200.0, 30.0)]);
  assert!(
    bar.take_damage().is_empty(),
    "the other window keeps its pixels"
  );
  assert!(
    !picker.take_surface_changed(),
    "the compositor hears nothing of it"
  );

  // The same value again is no change.
  gpu.set(true);
  h.frame(&picker);
  assert!(picker.take_damage().is_empty());
}

#[test]
fn every_window_builder_takes_a_renderer() {
  let mut h = Harness::new();
  let floating = Window::floating(&h.cx, FloatingWindow::new().renderer(RenderBackend::Gpu));
  floating.set_size(Size::new(200.0, 100.0));
  h.frame(&floating);
  assert_eq!(floating.renderer(), Some(RenderBackend::Gpu));

  let button = Button::new(Icon::new("x").size(20)).on_click(|cx| {
    cx.open_popup(|_| PopupWindow::new().renderer(RenderBackend::Gpu));
  });
  let bar = h.window(h.panel().child(Row::new().child(button)), 200.0, 30.0);
  bar.pointer_motion(Point::new(5.0, 5.0));
  bar.pointer_button(PointerButton::Left, true);
  bar.pointer_button(PointerButton::Left, false);
  let popup = bar.take_popups().pop().expect("the click opened a popup");
  h.frame(&popup);
  assert_eq!(popup.renderer(), Some(RenderBackend::Gpu));

  let lock = Lock::new(&h.cx, SessionLock::new().renderer(RenderBackend::Gpu));
  let surface = lock.surface(&Output::new("DP-1")).expect("the lock lives");
  h.frame(&surface);
  assert_eq!(surface.renderer(), Some(RenderBackend::Gpu));
}

#[test]
fn a_panicking_renderer_is_logged_with_its_path_and_leaves_the_shells_choice() {
  let mut h = Harness::new();
  let logs = capture_logs(|| {
    let panel = h
      .panel()
      .renderer(|| -> RenderBackend { panic!("no adapter") });
    let window = h.window(panel, 200.0, 30.0);
    assert_eq!(window.renderer(), None);
    // The window goes on: it still lays out and takes a new size.
    window.set_size(Size::new(100.0, 30.0));
    h.frame(&window);
  });
  assert!(
    logs.contains("PanelWindow[DP-1].renderer panicked and is disabled"),
    "{logs}"
  );
}
