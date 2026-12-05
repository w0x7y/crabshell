use crabshell_ui::{Color, Font, FontAxis, Style, SubpixelOrder, Text};

use super::{Buffer, Scene};

// Roboto Flex at 04263028f0fe6dbb0cac9df9fc69e3dd69668b26, subset to H with hb-subset.
const AXES_FONT: &[u8] = include_bytes!("../../tests/fixtures/font-axes.ttf");
const BASE: Font = Font::new("Roboto Flex", 40.0);
const SMALL_AXES: &[FontAxis] = &[FontAxis::new(*b"opsz", 8.0)];
const LARGE_AXES: &[FontAxis] = &[FontAxis::new(*b"opsz", 144.0)];
const LIGHT_AXES: &[FontAxis] = &[
  FontAxis::new(*b"opsz", 144.0),
  FontAxis::new(*b"GRAD", -200.0),
];
const DARK_AXES: &[FontAxis] = &[
  FontAxis::new(*b"opsz", 144.0),
  FontAxis::new(*b"GRAD", 150.0),
];
const SMALL: Font = BASE.axes(SMALL_AXES);
const LARGE: Font = BASE.axes(LARGE_AXES);
const LIGHT: Font = BASE.axes(LIGHT_AXES);
const DARK: Font = BASE.axes(DARK_AXES);

fn scene() -> Scene {
  let scene = Scene::new();
  scene.cx.provide(scene.text.clone());
  scene.cx.add_font(AXES_FONT);
  scene
}

#[test]
fn optical_size_changes_advance_and_ink() {
  let scene = scene();
  let small = scene.cx.measure_text("H", SMALL);
  let large = scene.cx.measure_text("H", LARGE);
  assert!(small.width > large.width + 1.0, "{small:?} vs {large:?}");
  assert!(
    small.ink.width > large.ink.width + 1.0,
    "{small:?} vs {large:?}"
  );
}

fn axis_sets() -> [[FontAxis; 1]; 129] {
  std::array::from_fn(|i| [FontAxis::new(*b"opsz", (i + 8) as f32)])
}

#[test]
fn a_new_axis_set_past_the_cap_uses_the_defaults() {
  use std::sync::LazyLock;

  static SETS: LazyLock<[[FontAxis; 1]; 129]> = LazyLock::new(axis_sets);
  let scene = scene();
  let default = scene.cx.measure_text("H", BASE);
  for set in &SETS[..128] {
    scene.cx.measure_text("H", BASE.axes(set));
  }
  assert_eq!(scene.cx.measure_text("H", BASE.axes(&SETS[128])), default);
  assert_ne!(scene.cx.measure_text("H", SMALL), default);
}

fn draw(scene: &mut Scene, font: Font, scale: f32) -> Buffer {
  let panel = scene
    .panel()
    .style(Style::new().background(Color::rgb(255, 255, 255)))
    .child(Text::new("H").style(Style::new().font(font)));
  let window = scene.window(panel, 64.0, 60.0);
  scene.full(&window, scale)
}

fn darkness(buffer: &Buffer) -> u32 {
  buffer
    .pixels
    .as_chunks::<4>()
    .0
    .iter()
    .map(|pixel| u32::from(255 - pixel[0]))
    .sum()
}

#[test]
fn a_custom_axis_changes_the_cpu_glyph_and_lcd_mask() {
  let mut scene = scene();
  for scale in [1.0, 1.25, 1.5, 1.75, 2.0] {
    let light = darkness(&draw(&mut scene, LIGHT, scale));
    let dark = draw(&mut scene, DARK, scale);
    let dark_ink = darkness(&dark);
    assert!(
      dark_ink > light,
      "{scale}x gray grade {light} vs {dark_ink}"
    );
    if scale == 1.0 {
      super::assert_golden("font_axes@1x", &dark);
    }
  }
  scene.renderer.set_subpixel_order(SubpixelOrder::Rgb);
  let light = draw(&mut scene, LIGHT, 1.0);
  let dark = draw(&mut scene, DARK, 1.0);
  assert!(darkness(&dark) > darkness(&light));
  assert!(
    dark
      .pixels
      .as_chunks::<4>()
      .0
      .iter()
      .any(|pixel| pixel[0] != pixel[2])
  );
}

#[test]
#[cfg(feature = "gpu")]
fn a_custom_axis_changes_the_gpu_glyph() {
  use crate::RenderBackend;

  let mut scene = scene();
  assert_eq!(
    scene.renderer.set_backend_now(RenderBackend::Gpu),
    RenderBackend::Gpu
  );
  let light = darkness(&draw(&mut scene, LIGHT, 1.0));
  let dark = darkness(&draw(&mut scene, DARK, 1.0));
  assert!(dark > light, "GPU grade {light} vs {dark}");
}
