use cosmic_text::fontdb::Weight;
use crabshell_ui::{
  Color, Column, Content, Font, Style, SubpixelOrder, Text, TextInput, synthetic_bold,
};

use super::{Buffer, Scene, node_at};

// Departure Mono 1.500, subset to "Hil " with hb-subset: a pixel font on an
// 11 px grid with one weight.
const PIXEL_FONT: &[u8] = include_bytes!("../../tests/fixtures/pixel.otf");
// Roboto Flex, whose weight axis runs from 100 to 1000.
const AXES_FONT: &[u8] = include_bytes!("../../tests/fixtures/font-axes.ttf");
const REGULAR: Font = Font::new("Departure Mono", 11.0);
const BOLD: Font = REGULAR.weight(700);

fn scene() -> Scene {
  let scene = Scene::new();
  scene.cx.provide(scene.text.clone());
  scene.cx.add_font(PIXEL_FONT);
  scene.cx.add_font(AXES_FONT);
  scene
}

/// The face id of the bundled `family`.
fn face(scene: &Scene, family: &str) -> cosmic_text::fontdb::ID {
  let fonts = scene.text.font_system();
  let face = fonts
    .db()
    .faces()
    .find(|face| face.families.iter().any(|(name, _)| name == family));
  face.expect("the family is bundled").id
}

#[test]
fn bold_widens_each_glyph_of_a_one_weight_face_by_a_pixel() {
  let scene = scene();
  let regular = scene.cx.measure_text("Hil", REGULAR);
  let bold = scene.cx.measure_text("Hil", BOLD);
  assert_eq!(bold.width, regular.width + 3.0, "{regular:?} vs {bold:?}");
  // Two wider advances, and the last glyph's own extra pixel.
  assert_eq!(bold.ink.width, regular.ink.width + 3.0);
  // 600 is only 200 heavier than the face.
  assert_eq!(scene.cx.measure_text("Hil", REGULAR.weight(600)), regular);
}

#[test]
fn a_fields_caret_ends_after_bold_text() {
  let caret = |font: Font| {
    let mut scene = scene();
    let text = scene.cx.signal(String::from("Hil"));
    let field = TextInput::new(text)
      .focus(true)
      .style(Style::new().width(60.0).font(font));
    let panel = scene.panel().child(field);
    let window = scene.window(panel, 80.0, 20.0);
    window.keyboard_enter();
    scene.frame(&window);
    let view = window.view();
    let Content::Input(input) = node_at(view.root(), &[0]).content() else {
      panic!("the panel's child is a field");
    };
    input.caret.expect("the field has the keyboard").x
  };
  assert_eq!(caret(BOLD), caret(REGULAR) + 3.0);
}

#[test]
fn only_a_face_300_lighter_than_a_heavy_weight_gets_bold() {
  let scene = scene();
  let pixel = face(&scene, "Departure Mono");
  let axes = face(&scene, "Roboto Flex");
  let mut fonts = scene.text.font_system();
  assert_eq!(synthetic_bold(&mut fonts, pixel, Weight(700), 11.0), 1.0);
  assert_eq!(synthetic_bold(&mut fonts, pixel, Weight(700), 48.0), 2.0);
  assert_eq!(synthetic_bold(&mut fonts, pixel, Weight(600), 11.0), 0.0);
  // A variable face draws the weight from its axis.
  assert_eq!(synthetic_bold(&mut fonts, axes, Weight(1000), 11.0), 0.0);
}

fn draw(scene: &mut Scene, font: Font, scale: f32) -> Buffer {
  let panel = scene.panel().style(
    Style::new()
      .background(Color::rgb(255, 255, 255))
      .color(Color::rgb(0, 0, 0)),
  );
  let panel = panel.child(Text::new("Hil").style(Style::new().font(font)));
  let window = scene.window(panel, 32.0, 16.0);
  scene.full(&window, scale)
}

fn darkness(buffer: &Buffer) -> u32 {
  let pixels = buffer.pixels.as_chunks::<4>().0;
  pixels.iter().map(|pixel| u32::from(255 - pixel[0])).sum()
}

/// Whether every pixel is black or white, as a pixel font at a whole
/// scale should be. swash's CFF hinting moves edges by up to a 64th of a
/// pixel, which leaves faint fringes.
fn crisp(buffer: &Buffer) -> bool {
  let pixels = buffer.pixels.as_chunks::<4>().0;
  pixels
    .iter()
    .all(|pixel| matches!(pixel[0], 0..=8 | 247..=255))
}

#[test]
fn a_pixel_font_drawn_bold_stays_on_whole_pixels() {
  let mut scene = scene();
  for scale in [1.0, 1.25, 1.5, 1.75, 2.0] {
    let regular = draw(&mut scene, REGULAR, scale);
    let bold = draw(&mut scene, BOLD, scale);
    assert!(darkness(&bold) > darkness(&regular), "{scale}x");
    if scale.fract() == 0.0 {
      assert!(crisp(&regular), "{scale}x regular");
      assert!(crisp(&bold), "{scale}x bold");
    }
  }
}

#[test]
fn a_glyph_drawn_as_large_at_another_scale_keeps_its_own_bold() {
  // 22 px at 1x is a pixel wider; 11 px at 2x is two buffer pixels wider.
  let fresh = draw(&mut scene(), BOLD, 2.0);
  let mut scene = scene();
  draw(
    &mut scene,
    Font::new("Departure Mono", 22.0).weight(700),
    1.0,
  );
  assert!(draw(&mut scene, BOLD, 2.0).pixels == fresh.pixels);
}

#[test]
fn bold_is_drawn_in_lcd_masks_too() {
  let mut scene = scene();
  scene.renderer.set_subpixel_order(SubpixelOrder::Rgb);
  let regular = draw(&mut scene, REGULAR, 1.0);
  let bold = draw(&mut scene, BOLD, 1.0);
  assert!(darkness(&bold) > darkness(&regular));
}

#[test]
#[cfg(feature = "gpu")]
fn bold_is_drawn_on_the_gpu_too() {
  use crate::RenderBackend;

  let mut scene = scene();
  assert_eq!(
    scene.renderer.set_backend(RenderBackend::Gpu),
    RenderBackend::Gpu
  );
  let regular = draw(&mut scene, REGULAR, 1.0);
  let bold = draw(&mut scene, BOLD, 1.0);
  assert!(darkness(&bold) > darkness(&regular), "GPU");
  assert!(crisp(&bold), "GPU bold");
}

#[test]
fn golden() {
  for (scale, suffix) in [(1.0, "1x"), (2.0, "2x")] {
    let mut scene = scene();
    let panel = scene.panel().style(
      Style::new()
        .background(Color::hex("#1e1e2e"))
        .color(Color::hex("#cdd6f4")),
    );
    let lines = Column::new()
      .padding(2, 4)
      .child(Text::new("Hil Hil").style(Style::new().font(REGULAR)))
      .child(Text::new("Hil Hil").style(Style::new().font(BOLD)));
    let window = scene.window(panel.child(lines), 64.0, 32.0);
    let buffer = scene.full(&window, scale);
    super::assert_golden(&format!("synthetic_bold@{suffix}"), &buffer);
  }
}
