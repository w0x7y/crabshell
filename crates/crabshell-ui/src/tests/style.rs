//! Colors, fonts and styles.

use super::all;
use crate::{
  Animate, Border, BorderSide, Color, Font, Gradient, GradientShape, Mask, Padding, Point, Radii,
  Rect, Shadow, Style,
};

#[test]
fn hex_parses_both_forms_in_either_case() {
  assert_eq!(Color::hex("#1e1E2e"), Color::rgb(0x1e, 0x1e, 0x2e));
  assert_eq!(Color::hex("#CDD6F480"), Color::rgba(0xcd, 0xd6, 0xf4, 0x80));
}

#[test]
fn hex_works_in_a_const() {
  const THEME: Color = Color::hex("#45475a");
  assert_eq!(THEME, Color::rgb(0x45, 0x47, 0x5a));
}

#[test]
#[should_panic(expected = "Color::hex takes")]
fn hex_rejects_a_missing_hash() {
  Color::hex("1e1e2e");
}

#[test]
#[should_panic(expected = "isn't a hex digit")]
fn hex_rejects_other_characters() {
  Color::hex("#1e1e2g");
}

#[test]
fn builders_set_their_fields_and_nothing_else() {
  const WS: Style = Style::new().padding(2, 8).radius(4.0);
  assert_eq!(
    WS,
    Style {
      padding: Some(Padding {
        top: 2,
        right: 8,
        bottom: 2,
        left: 8
      }),
      radius: Some(Radii::all(4.0)),
      ..Style::new()
    }
  );
  let bordered = Style::new().border(1.5, Color::rgb(1, 2, 3)).opacity(0.5);
  assert_eq!(
    bordered.border,
    Some(Border::all(BorderSide::new(1.5, Color::rgb(1, 2, 3))))
  );
  assert_eq!(bordered.opacity, Some(0.5));
  assert_eq!(bordered.background, None);
}

#[test]
fn each_side_sets_its_own_padding_and_keeps_the_others() {
  const PILL: Style = Style::new()
    .padding(2, 8)
    .padding_left(12)
    .padding_bottom(5);
  assert_eq!(
    PILL.padding,
    Some(Padding {
      top: 2,
      right: 8,
      bottom: 5,
      left: 12
    })
  );
  // On a style with no padding, the other sides are 0.
  const TOP: Style = Style::new().padding_top(3);
  const RIGHT: Style = Style::new().padding_right(4);
  let sides = |style: Style| style.padding.map(|p| (p.top, p.right, p.bottom, p.left));
  assert_eq!(sides(TOP), Some((3, 0, 0, 0)));
  assert_eq!(sides(RIGHT), Some((0, 4, 0, 0)));
  // A later `padding` sets every side again.
  assert_eq!(sides(PILL.padding(1, 1)), Some((1, 1, 1, 1)));
  assert!(!PILL.same_layout(&PILL.padding_left(13)));
}

#[test]
fn merge_takes_the_fields_the_top_style_sets() {
  let base = Style::new()
    .background(Color::rgb(1, 1, 1))
    .color(Color::rgb(2, 2, 2))
    .padding(2, 8);
  let hover = Style::new().background(Color::rgb(9, 9, 9));
  let merged = base.merge(hover);
  assert_eq!(merged.background, Some(Color::rgb(9, 9, 9)));
  assert_eq!(merged.color, Some(Color::rgb(2, 2, 2)));
  assert_eq!(merged.padding, base.padding);
  assert_eq!(Style::new().merge(base), base);
}

#[test]
fn only_font_and_padding_affect_layout() {
  let base = Style::new().padding(2, 8).font(Font::new("Inter", 13.0));
  assert!(
    base.same_layout(
      &base
        .background(Color::rgb(1, 2, 3))
        .radius(9.0)
        .opacity(0.1)
    )
  );
  assert!(!base.same_layout(&base.padding(3, 8)));
  assert!(!base.same_layout(&base.font(Font::new("Inter", 14.0))));
  assert!(!base.same_layout(&base.font(Font::new("Inter", 13.0).weight(700))));
}

#[test]
fn font_defaults_to_regular_weight() {
  const BOLD: Font = Font::new("Inter", 13.0).weight(700);
  assert_eq!(Font::new("Inter", 13.0).weight, 400);
  assert_eq!(BOLD.weight, 700);
  assert_eq!(BOLD.family, "Inter");
}

#[test]
fn a_style_blends_its_paint_fields_and_takes_the_rest_from_the_end() {
  let from = Style::new()
    .background(Color::rgb(0, 0, 0))
    .radius(0.0)
    .font(Font::new("a", 10.0));
  let to = Style::new()
    .border(4.0, Color::rgb(200, 0, 0))
    .opacity(0.0)
    .font(Font::new("b", 12.0));
  let half = from.lerp(&to, all(0.5));
  // A background only one side sets fades to its transparent self.
  assert_eq!(half.background, Some(Color::rgba(0, 0, 0, 128)));
  let border = half.border.expect("a border on the way");
  assert_eq!(
    border
      .sides()
      .map(|side| (side.width, side.color, side.inner)),
    [(2.0, Color::rgba(200, 0, 0, 128), None); 4]
  );
  assert_eq!(half.radius, Some(Radii::all(0.0)));
  assert_eq!(half.opacity, Some(0.5), "unset opacity is 1");
  assert_eq!(
    half.font,
    Some(Font::new("b", 12.0)),
    "the rest is the end's"
  );
  assert_eq!(
    from.lerp(&to, all(1.0)).background,
    Some(Color::rgba(0, 0, 0, 0))
  );
}

#[test]
fn a_gradient_keeps_its_ends_and_the_stops_between_in_order() {
  const RED: Color = Color::rgb(255, 0, 0);
  const BLUE: Color = Color::rgb(0, 0, 255);
  const SKY: Style = Style::new().gradient(
    Gradient::linear(90.0, RED, BLUE)
      .stop(0.25, Color::rgb(0, 255, 0))
      .stop(0.75, Color::rgb(9, 9, 9)),
  );
  let gradient = SKY.gradient.expect("set by the builder");
  assert_eq!(gradient.shape, GradientShape::Linear(90.0));
  assert_eq!(
    gradient.stops(),
    [
      (0.0, RED),
      (0.25, Color::rgb(0, 255, 0)),
      (0.75, Color::rgb(9, 9, 9)),
      (1.0, BLUE)
    ]
  );
  assert_eq!(
    Gradient::radial(RED, BLUE).stops(),
    [(0.0, RED), (1.0, BLUE)]
  );
  assert_eq!(Style::new().merge(SKY).gradient, Some(gradient));
  assert!(Style::new().same_layout(&SKY), "a gradient is paint only");
}

#[test]
fn a_gradient_holds_eight_colors() {
  const BLACK: Color = Color::rgb(0, 0, 0);
  const WHITE: Color = Color::rgb(255, 255, 255);
  const EIGHT: Gradient = Gradient::linear(0.0, BLACK, WHITE)
    .stop(0.1, WHITE)
    .stop(0.2, BLACK)
    .stop(0.3, WHITE)
    .stop(0.4, BLACK)
    .stop(0.5, WHITE)
    .stop(0.6, BLACK);
  assert_eq!(EIGHT.stops().len(), 8);
  assert_eq!(EIGHT.stops()[6], (0.6, BLACK));
  assert_eq!(EIGHT.stops()[7], (1.0, WHITE));
}

#[test]
#[should_panic(expected = "at most eight colors")]
fn a_ninth_gradient_color_is_refused() {
  let black = Color::rgb(0, 0, 0);
  let mut gradient = Gradient::radial(black, black);
  for index in 0..7 {
    gradient = gradient.stop(index as f32 / 10.0, black);
  }
}

#[test]
fn a_gradient_is_centered_and_reaches_the_farthest_corner_by_default() {
  const BLACK: Color = Color::rgb(0, 0, 0);
  let radial = Gradient::radial(BLACK, BLACK);
  assert_eq!(radial.center, Point::new(0.5, 0.5));
  assert_eq!(radial.radius, None);
  const GLOW: Gradient = Gradient::radial(
    Color::rgba(255, 255, 255, 89),
    Color::rgba(255, 255, 255, 0),
  )
  .center(0.7, 0.3)
  .radius(42.0);
  assert_eq!(GLOW.center, Point::new(0.7, 0.3));
  assert_eq!(GLOW.radius, Some(42.0));
  assert_eq!(GLOW.shape, GradientShape::Radial);
  const ART: Gradient = Gradient::sweep(0.0, BLACK, BLACK).center(0.35, 0.65);
  assert_eq!(ART.center, Point::new(0.35, 0.65));
}

#[test]
fn a_center_and_a_radius_blend_or_switch_at_once() {
  let black = Color::rgb(0, 0, 0);
  let from = Style::new().gradient(Gradient::radial(black, black).center(0.0, 0.0).radius(10.0));
  let to = Style::new().gradient(Gradient::radial(black, black).center(1.0, 0.5).radius(30.0));
  let half = from.lerp(&to, all(0.5)).gradient.expect("both set one");
  assert_eq!(half.center, Point::new(0.5, 0.25));
  assert_eq!(half.radius, Some(20.0));
  // A radius only one side sets has nothing to blend from.
  let reaching = Style::new().gradient(Gradient::radial(black, black));
  assert_eq!(from.lerp(&reaching, all(0.5)).gradient, reaching.gradient);
  assert_eq!(reaching.lerp(&from, all(0.5)).gradient, from.gradient);
}

#[test]
fn gradients_blend_when_they_have_the_same_shape_and_colors() {
  let black = Color::rgb(0, 0, 0);
  let white = Color::rgb(200, 200, 200);
  let from = Style::new().gradient(Gradient::linear(0.0, black, black));
  let to = Style::new().gradient(Gradient::linear(90.0, white, black));
  let half = from.lerp(&to, all(0.5)).gradient.expect("both set one");
  assert_eq!(half.shape, GradientShape::Linear(45.0));
  assert_eq!(half.stops()[0], (0.0, Color::rgb(100, 100, 100)));
  // One that appears fades in from transparent.
  let appearing = Style::new()
    .lerp(&to, all(0.5))
    .gradient
    .expect("on its way");
  assert_eq!(appearing.stops()[0].1, Color::rgba(200, 200, 200, 128));
  // Different shapes, or a different number of colors, switch at once.
  let radial = Style::new().gradient(Gradient::radial(black, white));
  assert_eq!(from.lerp(&radial, all(0.5)).gradient, radial.gradient);
  let three = Style::new().gradient(Gradient::linear(0.0, black, white).stop(0.5, black));
  assert_eq!(from.lerp(&three, all(0.5)).gradient, three.gradient);
}

#[test]
fn a_shadow_reaches_past_the_box_by_its_offset_spread_and_blur() {
  const LIFTED: Style =
    Style::new().shadow(Shadow::new(2.0, 4.0, 8.0, Color::rgba(0, 0, 0, 128)).spread(1.0));
  let shadow = LIFTED.shadow.expect("set by the builder");
  assert_eq!(
    (shadow.x, shadow.y, shadow.blur, shadow.spread),
    (2.0, 4.0, 8.0, 1.0)
  );
  // Moved by 2, 4, grown by the spread and one and a half blurs.
  let reach = shadow.reach(Rect::new(10.0, 10.0, 20.0, 10.0));
  assert_eq!(reach, Rect::new(-1.0, 1.0, 46.0, 36.0));
  assert_eq!(Style::new().merge(LIFTED).shadow, Some(shadow));
  // A spread that swallows the box still reaches between its edges, so a
  // fade from it to another shadow stays inside the two.
  let gone = Shadow::new(-100.0, 0.0, 0.0, Color::rgb(0, 0, 0)).spread(-50.0);
  assert_eq!(
    gone.reach(Rect::new(10.0, 10.0, 20.0, 20.0)),
    Rect::new(-120.0, -20.0, 80.0, 80.0)
  );
  // A shadow nobody can draw reaches nowhere past the box.
  let box_ = Rect::new(10.0, 10.0, 20.0, 10.0);
  assert_eq!(
    Shadow::new(f32::NAN, 0.0, 1.0, Color::rgb(0, 0, 0)).reach(box_),
    box_
  );
}

#[test]
fn an_inset_shadow_stays_inside_its_box_and_is_cast_by_it() {
  const PRESSED: Style = Style::new().shadow(
    Shadow::new(0.0, 2.0, 6.0, Color::rgba(0, 0, 0, 128))
      .spread(1.0)
      .inset()
      .follow_content(),
  );
  let shadow = PRESSED.shadow.expect("set by the builder");
  assert!(shadow.inset);
  assert!(!Shadow::new(0.0, 0.0, 0.0, Color::rgb(0, 0, 0)).inset);
  // It paints nothing past the box, so damage stays inside it.
  let box_ = Rect::new(10.0, 10.0, 20.0, 10.0);
  assert_eq!(shadow.reach(box_), box_);
  // Inside the box, the box casts it, never the content.
  assert!(!shadow.casts_from_content());
  // A fade turns it inset at once, as it does cut out.
  let outer = Shadow::new(0.0, 2.0, 6.0, Color::rgba(0, 0, 0, 128));
  let half = Style::new().shadow(outer).lerp(&PRESSED, all(0.5));
  assert!(half.shadow.expect("both set").inset);
}

#[test]
fn shadows_blend_and_fade_in_from_clear() {
  let gray = Color::rgba(0, 0, 0, 200);
  let from = Style::new().shadow(Shadow::new(0.0, 0.0, 2.0, gray));
  let to = Style::new().shadow(Shadow::new(0.0, 4.0, 10.0, gray).spread(2.0));
  let half = from.lerp(&to, all(0.5)).shadow.expect("both set one");
  assert_eq!((half.y, half.blur, half.spread), (2.0, 6.0, 1.0));
  let appearing = Style::new().lerp(&to, all(0.5)).shadow.expect("on its way");
  assert_eq!(
    (appearing.y, appearing.color),
    (4.0, Color::rgba(0, 0, 0, 100))
  );
  let going = to
    .lerp(&Style::new(), all(0.75))
    .shadow
    .expect("on its way out");
  assert_eq!(going.color, Color::rgba(0, 0, 0, 50));
}

#[test]
fn merge_takes_each_place_field_from_the_style_on_top() {
  const BASE: Style = Style::new()
    .grow(1.0)
    .min_width(10.0)
    .left(4.0)
    .z(2)
    .span(2, 1);
  const OVER: Style = Style::new()
    .grow(2.0)
    .max_height(8.0)
    .align_self(crate::Align::End)
    .top(1.0);
  let merged = BASE.merge(OVER);
  assert_eq!(merged.grow, Some(2.0));
  assert_eq!(merged.min_width, Some(10.0));
  assert_eq!(merged.max_height, Some(8.0));
  assert_eq!(merged.align_self, Some(crate::Align::End));
  assert_eq!((merged.left, merged.top), (Some(4.0), Some(1.0)));
  assert_eq!(merged.z, Some(2));
  assert_eq!(merged.span, Some((2, 1)));
}

#[test]
fn place_fields_change_the_layout_and_z_only_the_paint() {
  let base = Style::new();
  for other in [
    base.grow(1.0),
    base.shrink(0.0),
    base.basis(4.0),
    base.min_width(1.0),
    base.min_height(1.0),
    base.max_width(1.0),
    base.max_height(1.0),
    base.align_self(crate::Align::Center),
    base.justify_self(crate::Align::Center),
    base.left(1.0),
    base.top(1.0),
    base.right(1.0),
    base.bottom(1.0),
    base.span(2, 2),
  ] {
    assert!(!base.same_layout(&other), "{other:?}");
  }
  assert!(base.same_layout(&base.z(3)));
}

#[test]
fn hsl_gives_the_colors_css_does() {
  // Each against what CSS's `hsl()` gives.
  const STEEL: Color = Color::hsl(210.0, 0.5, 0.4);
  assert_eq!(STEEL, Color::rgb(51, 102, 153));
  assert_eq!(Color::hsl(0.0, 1.0, 0.5), Color::rgb(255, 0, 0));
  assert_eq!(Color::hsl(120.0, 1.0, 0.25), Color::rgb(0, 128, 0));
  assert_eq!(Color::hsl(300.0, 0.76, 0.72), Color::rgb(238, 129, 238));
  assert_eq!(Color::hsl(30.0, 1.0, 0.5), Color::rgb(255, 128, 0));
  assert_eq!(Color::hsl(0.0, 0.0, 0.5), Color::rgb(128, 128, 128));
  // A hue wraps around; the others clamp.
  assert_eq!(Color::hsl(570.0, 0.5, 0.4), STEEL);
  assert_eq!(Color::hsl(-150.0, 0.5, 0.4), STEEL);
  assert_eq!(Color::hsl(10.0, 2.0, 1.5), Color::rgb(255, 255, 255));
  assert_eq!(Color::hsl(10.0, -1.0, 0.5), Color::rgb(128, 128, 128));
  assert_eq!(
    Color::hsla(210.0, 0.5, 0.4, 0.5),
    Color::rgba(51, 102, 153, 128)
  );
  assert_eq!(Color::hsla(210.0, 0.5, 0.4, 7.0).a, 255);
  // Not a number anywhere gives opaque black.
  for (h, s, l, a) in [
    (f32::NAN, 0.5, 0.5, 1.0),
    (0.0, f32::NAN, 0.5, 1.0),
    (0.0, 0.5, f32::NAN, 1.0),
    (0.0, 0.5, 0.5, f32::NAN),
    (f32::INFINITY, 0.5, 0.5, 1.0),
  ] {
    assert_eq!(
      Color::hsla(h, s, l, a),
      Color::rgb(0, 0, 0),
      "{h} {s} {l} {a}"
    );
  }
}

#[test]
fn lighter_and_darker_move_the_hsl_lightness() {
  const STEEL: Color = Color::rgb(51, 102, 153);
  const LIGHT: Color = STEEL.lighter(0.1);
  // hsl(210, 50%, 50%) and hsl(210, 50%, 30%).
  assert_eq!(LIGHT, Color::rgb(64, 128, 191));
  assert_eq!(STEEL.darker(0.1), Color::rgb(38, 77, 115));
  // They keep the alpha, clamp the lightness and the amount, and a NaN
  // leaves the color as it was.
  let clear = Color::rgba(51, 102, 153, 40);
  assert_eq!(clear.lighter(0.1), Color::rgba(64, 128, 191, 40));
  assert_eq!(STEEL.lighter(5.0), Color::rgb(255, 255, 255));
  assert_eq!(STEEL.darker(5.0), Color::rgb(0, 0, 0));
  assert_eq!(STEEL.lighter(-1.0), STEEL);
  assert_eq!(STEEL.darker(f32::NAN), STEEL);
  // Going through HSL and back keeps every color.
  for color in [
    Color::rgb(0x1e, 0x1e, 0x2e),
    Color::rgb(0xcd, 0xd6, 0xf4),
    Color::rgb(0xf3, 0x8b, 0xa8),
    Color::rgb(255, 0, 255),
    Color::rgb(1, 2, 3),
    Color::rgb(254, 255, 253),
  ] {
    assert_eq!(color.lighter(0.0), color);
  }
}

#[test]
fn with_alpha_and_mix_work_on_srgb_channels() {
  const BASE: Color = Color::hex("#1e1e2e");
  const VEIL: Color = BASE.with_alpha(0.5);
  assert_eq!(VEIL, Color::rgba(0x1e, 0x1e, 0x2e, 128));
  assert_eq!(BASE.with_alpha(2.0).a, 255);
  assert_eq!(BASE.with_alpha(-1.0).a, 0);
  assert_eq!(VEIL.with_alpha(f32::NAN), VEIL);
  // Each channel on its own, alpha included, as a style fade blends.
  const RED: Color = Color::rgb(255, 0, 0);
  const HALF: Color = RED.mix(Color::rgba(0, 0, 255, 0), 0.5);
  assert_eq!(HALF, Color::rgba(128, 0, 128, 128));
  assert_eq!(RED.mix(BASE, 0.0), RED);
  assert_eq!(RED.mix(BASE, 1.0), BASE);
  assert_eq!(RED.mix(BASE, 9.0), BASE);
  assert_eq!(RED.mix(BASE, -1.0), RED);
  assert_eq!(RED.mix(BASE, f32::NAN), RED);
  assert_eq!(
    Color::rgb(0, 100, 200).mix(Color::rgb(100, 0, 0), 0.25),
    Color::rgb(25, 75, 150)
  );
}

#[test]
fn radii_sets_each_corner_and_radius_all_four() {
  const TAB: Style = Style::new().radii(8.0, 8.0, 0.0, 2.0);
  assert_eq!(
    TAB.radius,
    Some(Radii {
      top_left: 8.0,
      top_right: 8.0,
      bottom_right: 0.0,
      bottom_left: 2.0,
    })
  );
  assert_eq!(Style::new().radius(3.0).radius, Some(Radii::all(3.0)));
  assert_eq!(
    Style::new().radius(3.0).radius,
    Style::new().radii(3.0, 3.0, 3.0, 3.0).radius
  );
  // The style on top takes all four corners.
  assert_eq!(
    TAB.merge(Style::new().radius(1.0)).radius,
    Some(Radii::all(1.0))
  );
  assert_eq!(Style::new().radius(1.0).merge(TAB).radius, TAB.radius);
  assert!(Style::new().same_layout(&TAB), "corners are paint only");
}

#[test]
fn radii_are_fitted_by_one_factor_over_the_four_sides_as_css_does() {
  let tab = Radii {
    top_left: 30.0,
    top_right: 0.0,
    bottom_right: 4.0,
    bottom_left: 6.0,
  };
  // Every side has room: nothing changes, though 30 is past half of 40.
  assert_eq!(tab.fit(200.0, 40.0), tab);
  // The left side, 30 by 20, takes 36 of radius: every corner shrinks by
  // the same 20 / 36.
  let squeezed = tab.fit(200.0, 20.0);
  let f = 20.0 / 36.0;
  for (got, want) in squeezed.corners().into_iter().zip(tab.corners()) {
    assert!((got - want * f).abs() < 1e-5, "{squeezed:?}");
  }
  // Equal corners still stop at half the shorter side, a pill's.
  assert_eq!(Radii::all(100.0).fit(80.0, 20.0), Radii::all(10.0));
  assert_eq!(Radii::all(f32::INFINITY).fit(80.0, 20.0), Radii::all(10.0));
  // Numbers that can't be corners are square ones.
  let odd = Radii {
    top_left: f32::NAN,
    top_right: -3.0,
    bottom_right: 5.0,
    bottom_left: 0.0,
  };
  assert_eq!(odd.fit(40.0, 40.0).corners(), [0.0, 0.0, 5.0, 0.0]);
  // A box with no size has no corners.
  assert_eq!(Radii::all(4.0).fit(0.0, 20.0), Radii::all(0.0));
  assert_eq!(Radii::all(4.0).fit(f32::NAN, 20.0), Radii::all(0.0));
}

#[test]
fn a_fade_moves_each_corner_from_where_it_was() {
  let round = Style::new().radius(4.0);
  let tab = Style::new().radii(0.0, 8.0, 16.0, 4.0);
  let half = round.lerp(&tab, all(0.5)).radius.expect("both set corners");
  assert_eq!(
    [
      half.top_left,
      half.top_right,
      half.bottom_right,
      half.bottom_left
    ],
    [2.0, 6.0, 10.0, 4.0]
  );
  // Corners only one side sets fade from or to square ones.
  let appearing = Style::new()
    .lerp(&tab, all(0.25))
    .radius
    .expect("on its way");
  assert_eq!(
    appearing,
    Radii::all(0.0).lerp(&tab.radius.expect("set"), 0.25)
  );
  assert_eq!(appearing.bottom_right, 4.0);
  let going = tab
    .lerp(&Style::new(), all(0.75))
    .radius
    .expect("on its way out");
  assert_eq!(going.bottom_right, 4.0);
}

#[test]
fn a_sweep_gradient_blends_with_another_sweep_only() {
  const RED: Color = Color::rgb(255, 0, 0);
  const BLUE: Color = Color::rgb(0, 0, 255);
  const RING: Gradient = Gradient::sweep(45.0, RED, BLUE).stop(0.5, RED);
  assert_eq!(RING.shape, GradientShape::Sweep(45.0));
  assert_eq!(RING.stops(), [(0.0, RED), (0.5, RED), (1.0, BLUE)]);
  let from = Style::new().gradient(Gradient::sweep(0.0, RED, BLUE));
  let to = Style::new().gradient(Gradient::sweep(90.0, BLUE, BLUE));
  let half = from.lerp(&to, all(0.5)).gradient.expect("both set one");
  assert_eq!(half.shape, GradientShape::Sweep(45.0));
  assert_eq!(half.stops()[0], (0.0, Color::rgb(128, 0, 128)));
  let linear = Style::new().gradient(Gradient::linear(0.0, RED, BLUE));
  assert_eq!(from.lerp(&linear, all(0.5)).gradient, linear.gradient);
  assert_eq!(linear.lerp(&from, all(0.5)).gradient, from.gradient);
}

#[test]
fn border_sides_sets_each_side_clockwise_and_widths_drop_bad_ones() {
  const LIGHT: Color = Color::rgb(255, 255, 255);
  const FACE: Color = Color::rgb(192, 192, 192);
  const DARK: Color = Color::rgb(0, 0, 0);
  const STYLE: Style = Style::new().border_sides([
    BorderSide::new(1.0, LIGHT),
    BorderSide::new(2.0, DARK).inner(FACE),
    BorderSide::new(f32::NAN, LIGHT),
    BorderSide::new(-3.0, LIGHT),
  ]);
  let border = STYLE.border.expect("a border");
  assert_eq!(border.top, BorderSide::new(1.0, LIGHT));
  assert_eq!(border.right.inner, Some(FACE));
  assert_eq!(border.right.color, DARK);
  assert_eq!(border.widths(), [1.0, 2.0, 0.0, 0.0]);
  assert_eq!(
    Style::new()
      .border(f32::INFINITY, LIGHT)
      .border
      .map(|b| b.widths()),
    Some([0.0; 4])
  );
  assert!(Style::new().same_layout(&STYLE), "a border is paint only");
}

#[test]
fn a_side_fades_each_color_and_an_inner_one_from_the_side_color() {
  let gray = Color::rgb(100, 100, 100);
  let white = Color::rgb(200, 200, 200);
  let from = Style::new().border_sides([
    BorderSide::new(2.0, white),
    BorderSide::new(2.0, white).inner(gray),
    BorderSide::new(0.0, white),
    BorderSide::new(4.0, gray),
  ]);
  let to = Style::new().border(2.0, gray);
  let half = from.lerp(&to, all(0.5)).border.expect("a border");
  let mid = Color::rgb(150, 150, 150);
  assert_eq!(half.top, BorderSide::new(2.0, mid));
  // The end has no inner color, so it fades to the side's own.
  assert_eq!(half.right, BorderSide::new(2.0, mid).inner(gray));
  assert_eq!(half.bottom.width, 1.0);
  assert_eq!(half.left, BorderSide::new(3.0, gray));
  // A border only one end has fades in from nothing, each side alike.
  let shown = Style::new().lerp(&from, all(0.5)).border.expect("a border");
  assert_eq!(shown.right.width, 1.0);
  assert_eq!(shown.right.color, Color::rgba(200, 200, 200, 128));
  assert_eq!(shown.right.inner, Some(Color::rgba(100, 100, 100, 128)));
}

#[test]
fn a_side_dashes_on_its_own_and_a_fade_takes_the_end_dash() {
  const WHITE: Color = Color::rgb(255, 255, 255);
  const DASHED: BorderSide = BorderSide::new(2.0, WHITE).dash(6.0, 4.0);
  assert_eq!(DASHED.dash, Some((6.0, 4.0)));
  assert_eq!(BorderSide::new(2.0, WHITE).dash, None);
  let solid = BorderSide::new(2.0, WHITE);
  const TOP_ONLY: Style = Style::new().border_sides([
    DASHED,
    BorderSide::new(2.0, WHITE),
    BorderSide::new(2.0, WHITE),
    BorderSide::new(2.0, WHITE),
  ]);
  let border = TOP_ONLY.border.expect("a border");
  assert_eq!(border.right.dash, None);
  let to = Style::new().border_sides([solid, DASHED, solid, solid]);
  let half = TOP_ONLY.lerp(&to, all(0.5)).border.expect("a border");
  assert_eq!((half.top.dash, half.right.dash), (None, Some((6.0, 4.0))));
}

#[test]
fn border_dash_is_a_field_of_its_own() {
  const DASHED: Style = Style::new()
    .border(2.0, Color::rgb(1, 2, 3))
    .border_dash(6.0, 4.0);
  assert_eq!(DASHED.border_dash, Some((6.0, 4.0)));
  assert_eq!(DASHED.border.map(|b| b.widths()), Some([2.0; 4]));
  // Either order gives the same style.
  const DOTTED: Style = Style::new()
    .border_dash(0.0, 4.0)
    .border(2.0, Color::rgb(1, 2, 3));
  assert_eq!(DOTTED.border_dash, Some((0.0, 4.0)));
  // A dash alone sets no border.
  assert_eq!(Style::new().border_dash(1.0, 1.0).border, None);
  assert!(Style::new().same_layout(&DASHED), "a dash is paint only");
}

#[test]
fn a_hover_style_can_dash_a_border_another_style_sets() {
  const CARD: Style = Style::new().border(2.0, Color::rgb(1, 2, 3)).radius(8.0);
  const HOVER: Style = Style::new().border_dash(4.0, 2.0);
  let hovered = CARD.merge(HOVER);
  assert_eq!(hovered.border, CARD.border, "the card's border stays");
  assert_eq!(hovered.border_dash, Some((4.0, 2.0)));
  assert_eq!(
    CARD.border_dash(1.0, 1.0).merge(HOVER).border_dash,
    Some((4.0, 2.0)),
    "the dash on top wins"
  );
  // And a style that sets another border keeps the dash under it.
  let thick = hovered.merge(Style::new().border(4.0, Color::rgb(0, 0, 0)));
  assert_eq!(thick.border_dash, Some((4.0, 2.0)));
}

#[test]
fn a_fading_border_takes_its_dash_from_the_end() {
  let solid = Style::new().border(2.0, Color::rgb(0, 0, 0));
  let dashed = solid.border(4.0, Color::rgb(0, 0, 0)).border_dash(6.0, 4.0);
  let half = solid.lerp(&dashed, all(0.5));
  assert_eq!(half.border.map(|b| b.top.width), Some(3.0));
  assert_eq!(half.border_dash, Some((6.0, 4.0)));
  let back = dashed.lerp(&solid, all(0.5));
  assert_eq!(back.border.map(|b| b.top.width), Some(3.0));
  assert_eq!(back.border_dash, None);
  // Only the dash changing is no fade: it is the end's at once.
  assert_eq!(
    solid
      .lerp(&solid.border_dash(1.0, 1.0), all(0.1))
      .border_dash,
    Some((1.0, 1.0))
  );
}

#[test]
fn a_mask_is_a_const_paint_field_that_merges_and_changes_at_once() {
  const FADE: Gradient = Gradient::linear(180.0, Color::rgb(0, 0, 0), Color::rgba(0, 0, 0, 0));
  const ROUND: Style = Style::new().mask(Mask::ellipse());
  const FADING: Style = ROUND.mask(Mask::gradient(FADE));
  const STAR: Style = Style::new().mask(Mask::image("/star.png"));
  assert_eq!(ROUND.mask, Some(Mask::Ellipse));
  assert_eq!(FADING.mask, Some(Mask::Gradient(FADE)));
  assert_eq!(STAR.mask, Some(Mask::Image("/star.png")));
  assert_eq!(ROUND.merge(Style::new()).mask, ROUND.mask);
  assert_eq!(ROUND.merge(STAR).mask, STAR.mask);
  assert!(ROUND.same_layout(&Style::new()), "a paint property");
  // A fade takes the end style's mask from its start.
  for t in [0.0, 0.5] {
    assert_eq!(ROUND.lerp(&STAR, all(t)).mask, STAR.mask);
    assert_eq!(ROUND.lerp(&Style::new(), all(t)).mask, None);
    assert_eq!(Style::new().lerp(&ROUND, all(t)).mask, ROUND.mask);
  }
}

#[test]
fn a_content_shadow_blends_as_a_box_shadow_and_switches_kind_at_once() {
  let gray = Color::rgba(0, 0, 0, 200);
  const LIFTED: Shadow = Shadow::new(0.0, 2.0, 4.0, Color::rgb(0, 0, 0)).follow_content();
  const { assert!(LIFTED.follow_content) };
  assert!(!LIFTED.cut_out && !Shadow::new(0.0, 0.0, 0.0, gray).follow_content);
  assert!(LIFTED.cut_out().follow_content, "the two go together");
  let from = Style::new().shadow(Shadow::new(0.0, 0.0, 2.0, gray));
  let to = Style::new().shadow(Shadow::new(0.0, 4.0, 10.0, gray).follow_content());
  let half = from.lerp(&to, all(0.5)).shadow.expect("both set one");
  assert_eq!((half.y, half.blur, half.follow_content), (2.0, 6.0, true));
  let back = to.lerp(&from, all(0.5)).shadow.expect("both set one");
  assert!(!back.follow_content);
  // It reaches past what casts it as far as a box shadow does.
  let rect = Rect::new(10.0, 10.0, 20.0, 10.0);
  assert_eq!(
    LIFTED.reach(rect),
    Shadow::new(0.0, 2.0, 4.0, gray).reach(rect)
  );
}

#[test]
fn merge_keeps_the_bottom_styles_transition_out() {
  use crate::Transition;

  let own = Style::new().transition_out(Transition::new(300));
  let hover = Style::new().transition_out(Transition::new(100));
  assert_eq!(own.merge(hover).transition_out, own.transition_out);
  assert_eq!(Style::new().merge(hover).transition_out, None);
}

#[test]
fn color_parses_formats_and_round_trips_through_json() {
  assert_eq!(Color::parse("#1e1e2e"), Some(Color::rgb(0x1e, 0x1e, 0x2e)));
  assert_eq!(
    Color::parse("#1E1E2E80"),
    Some(Color::rgba(0x1e, 0x1e, 0x2e, 0x80))
  );
  assert_eq!(Color::parse("1e1e2e"), None);
  assert_eq!(Color::parse("#12345"), None);
  assert_eq!(Color::parse("#12345g"), None);
  assert_eq!(Color::parse(""), None);

  let opaque = Color::rgb(0x7a, 0xa4, 0xe4);
  let translucent = Color::rgba(0x23, 0x27, 0x2e, 0x9e);
  assert_eq!(opaque.to_string(), "#7aa4e4");
  assert_eq!(translucent.to_string(), "#23272e9e");
  assert_eq!("#7aa4e4".parse::<Color>(), Ok(opaque));
  assert_eq!("#23272e9e".parse::<Color>(), Ok(translucent));
  assert!("not-a-color".parse::<Color>().is_err());

  // JSON writes hex strings and reads either hex strings or channel objects.
  assert_eq!(serde_json::to_string(&opaque).unwrap(), "\"#7aa4e4\"");
  assert_eq!(
    serde_json::to_string(&translucent).unwrap(),
    "\"#23272e9e\""
  );
  assert_eq!(
    serde_json::from_str::<Color>("\"#7aa4e4\"").unwrap(),
    opaque
  );
  assert_eq!(
    serde_json::from_str::<Color>("\"#23272e9e\"").unwrap(),
    translucent
  );
  assert_eq!(
    serde_json::from_str::<Color>(r#"{"r":122,"g":164,"b":228}"#).unwrap(),
    opaque
  );
  assert_eq!(
    serde_json::from_str::<Color>(r#"{"r":35,"g":39,"b":46,"a":158}"#).unwrap(),
    translucent
  );
  assert!(serde_json::from_str::<Color>("\"#bad\"").is_err());
  assert!(serde_json::from_str::<Color>(r#"{"r":300,"g":0,"b":0}"#).is_err());
}

#[test]
fn font_named_interns_repeated_families_and_guards_outside_input() {
  let first = Font::named("Inter", 14.0);
  let second = Font::named(" Inter ", 16.0);
  assert_eq!(first.family, "Inter");
  assert_eq!(second.family, "Inter");
  assert!(
    std::ptr::eq(first.family.as_ptr(), second.family.as_ptr()),
    "reloading the same family name must reuse the interned slice"
  );
  assert_eq!(first.size, 14.0);
  assert_eq!(second.size, 16.0);

  // Empty, control characters, and oversized names fall back to sans-serif.
  assert_eq!(Font::named("", 13.0).family, "sans-serif");
  assert_eq!(Font::named("   ", 13.0).family, "sans-serif");
  assert_eq!(Font::named("Bad\0Font", 13.0).family, "sans-serif");
  assert_eq!(Font::named("Bad\nFont", 13.0).family, "sans-serif");
  assert_eq!(Font::named(&"a".repeat(300), 13.0).family, "sans-serif");
}

#[test]
fn font_named_interner_stops_at_its_cap() {
  use crate::style::FontInterner;

  let mut interner = FontInterner::new(2);
  let a = interner.intern("Alpha");
  let b = interner.intern("Beta");
  assert_eq!(a, "Alpha");
  assert_eq!(b, "Beta");
  // Existing entries still resolve at the cap.
  assert!(std::ptr::eq(interner.intern("Alpha").as_ptr(), a.as_ptr()));
  // A third distinct entry falls back instead of growing unbounded.
  assert_eq!(interner.intern("Gamma"), "sans-serif");
}
