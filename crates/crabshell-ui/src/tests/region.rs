//! Input regions: shapes, the operations joining them, and cutting them to
//! the window.

use crate::Region;

#[test]
fn a_rect_is_itself_cut_to_the_window() {
  assert_eq!(
    Region::rect(10, 5, 20, 10).rects(200, 30),
    [[10, 5, 20, 10]]
  );
  assert_eq!(
    Region::rect(-10, -10, 50, 20).rects(30, 30),
    [[0, 0, 30, 10]]
  );
  assert_eq!(
    Region::rect(300, 0, 20, 10).rects(200, 30),
    Vec::<[i32; 4]>::new()
  );
  assert_eq!(Region::empty().rects(200, 30), Vec::<[i32; 4]>::new());
}

#[test]
fn rects_join_union_subtract_intersect_and_xor() {
  let a = || Region::rect(0, 0, 20, 10);
  let b = || Region::rect(10, 0, 20, 10);
  assert_eq!(a().union(b()).rects(100, 10), [[0, 0, 30, 10]]);
  assert_eq!(a().subtract(b()).rects(100, 10), [[0, 0, 10, 10]]);
  assert_eq!(a().intersect(b()).rects(100, 10), [[10, 0, 10, 10]]);
  assert_eq!(
    a().xor(b()).rects(100, 10),
    [[0, 0, 10, 10], [20, 0, 10, 10]]
  );
  // In call order: (a + b) - a.
  assert_eq!(
    a().union(b()).subtract(a()).rects(100, 10),
    [[20, 0, 10, 10]]
  );
  // A hole splits the rows into three bands.
  let holed = Region::rect(0, 0, 30, 30).subtract(Region::rect(10, 10, 10, 10));
  assert_eq!(
    holed.rects(100, 100),
    [
      [0, 0, 30, 10],
      [0, 10, 10, 10],
      [20, 10, 10, 10],
      [0, 20, 30, 10]
    ]
  );
}

/// The covered columns on each row of `region` in a 100 by 100 window.
fn widths(region: &Region) -> Vec<i32> {
  let mut widths = vec![0; 100];
  for [_, y, width, height] in region.rects(100, 100) {
    for row in &mut widths[y as usize..(y + height) as usize] {
      *row += width;
    }
  }
  widths
}

#[test]
fn an_ellipse_is_widest_at_its_middle_and_symmetric() {
  let widths = widths(&Region::ellipse(0, 0, 40, 20));
  assert_eq!(widths[10], 40);
  assert!(widths[0] > 0 && widths[0] < 20, "{widths:?}");
  assert_eq!(
    widths[..20],
    widths[..20].iter().rev().copied().collect::<Vec<_>>()[..]
  );
  assert!(widths[20..].iter().all(|width| *width == 0));
}

#[test]
fn one_large_corner_beside_square_ones_keeps_its_radius_as_in_css() {
  // A 30 pixel corner on a 40 by 40 square fits along both its sides, so
  // it isn't cut down to 20. Five rows down, a 30 pixel circle cuts 13.4
  // pixels in, a 20 pixel one 6.8.
  let widths = widths(&Region::rect(0, 0, 40, 40).radii(30.0, 0.0, 0.0, 0.0));
  assert_eq!(widths[5], 40 - 13, "{widths:?}");
}

#[test]
fn rounded_corners_cut_only_their_rows_and_sides() {
  let rounded = widths(&Region::rect(0, 0, 40, 40).radii(10.0, 0.0, 0.0, 0.0));
  assert!(rounded[0] < 40 && rounded[0] > 30, "{rounded:?}");
  assert!(
    rounded[10..40].iter().all(|width| *width == 40),
    "{rounded:?}"
  );
  let rects = Region::rect(0, 0, 40, 40)
    .radii(10.0, 0.0, 0.0, 0.0)
    .rects(100, 100);
  // Only the left edge moves: every rect ends at the right side.
  assert!(
    rects.iter().all(|[x, _, width, _]| x + width == 40),
    "{rects:?}"
  );
  // A radius larger than half a side is clamped, so a square becomes a
  // circle, not something wider.
  assert_eq!(
    widths(&Region::rect(0, 0, 20, 20).radius(50.0)),
    widths(&Region::ellipse(0, 0, 20, 20))
  );
  // An ellipse ignores radii.
  assert_eq!(
    Region::ellipse(0, 0, 20, 20).radius(5.0),
    Region::ellipse(0, 0, 20, 20)
  );
}

#[test]
fn huge_shapes_stop_at_the_window() {
  let region = Region::rect(-1_000_000, -1_000_000, u32::MAX, u32::MAX).union(Region::ellipse(
    0,
    0,
    u32::MAX,
    u32::MAX,
  ));
  assert_eq!(region.rects(50, 20), [[0, 0, 50, 20]]);
}

#[test]
fn a_quad_covers_the_columns_between_its_edges_on_each_row() {
  // A parallelogram 40 wide whose top edge sits 20 to the right of its
  // bottom one: each row's span slides left by one pixel per row.
  let slanted = Region::quad([(20.0, 0.0), (60.0, 0.0), (40.0, 20.0), (0.0, 20.0)]);
  let rects = slanted.rects(100, 100);
  assert_eq!(rects.len(), 20, "one rect a row: {rects:?}");
  assert_eq!(rects[0], [20, 0, 40, 1]);
  assert_eq!(rects[19], [1, 19, 40, 1]);
  assert!(widths(&slanted)[20..].iter().all(|width| *width == 0));
  // Its corners can be given either way round, and it is cut to the window.
  let backwards = Region::quad([(0.0, 20.0), (40.0, 20.0), (60.0, 0.0), (20.0, 0.0)]);
  assert_eq!(backwards.rects(100, 100), rects);
  assert_eq!(slanted.rects(30, 100)[0], [20, 0, 10, 1]);
  // It joins other shapes as they do.
  assert_eq!(
    slanted
      .intersect(Region::rect(0, 0, 100, 1))
      .rects(100, 100),
    [[20, 0, 40, 1]]
  );
}

#[test]
fn a_quad_with_corners_that_are_not_finite_covers_nothing() {
  let broken = Region::quad([(f32::NAN, 0.0), (10.0, 0.0), (10.0, 10.0), (0.0, 10.0)]);
  assert_eq!(broken.rects(100, 100), Vec::<[i32; 4]>::new());
  assert_eq!(broken.shape(), crate::RegionShape::Empty);
}

#[test]
fn opacity_multiplies_is_clamped_and_leaves_input_whole() {
  let half = Region::rect(0, 0, 10, 10).opacity(0.5);
  assert_eq!(half.alpha(), 0.5);
  assert_eq!(half.clone().opacity(0.5).alpha(), 0.25);
  assert_eq!(Region::empty().opacity(2.0).alpha(), 1.0);
  assert_eq!(Region::empty().opacity(-1.0).alpha(), 0.0);
  assert_eq!(Region::empty().opacity(f32::INFINITY).alpha(), 1.0);
  assert_ne!(
    half,
    Region::rect(0, 0, 10, 10),
    "a new opacity is a new region"
  );
  // Pointer input is all or nothing.
  assert_eq!(half.rects(20, 20), [[0, 0, 10, 10]]);
  let holed = Region::rect(0, 0, 10, 10).subtract(Region::rect(0, 0, 5, 10).opacity(0.1));
  assert_eq!(holed.rects(20, 20), [[5, 0, 5, 10]]);
}
