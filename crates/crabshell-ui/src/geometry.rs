//! Points, sizes and rectangles. Every unit is a logical pixel; the renderer
//! multiplies by the output's scale.

/// A point in logical pixels, measured from the window's top-left corner.
#[derive(Clone, Copy, Debug, Default, PartialEq, serde::Serialize, serde::Deserialize)]
pub struct Point {
  /// Distance from the left edge.
  pub x: f32,
  /// Distance from the top edge.
  pub y: f32,
}

impl Point {
  /// A point at `x`, `y`.
  pub const fn new(x: f32, y: f32) -> Point {
    Point { x, y }
  }
}

/// A width and height in logical pixels.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Size {
  /// The width.
  pub width: f32,
  /// The height.
  pub height: f32,
}

impl Size {
  /// A size of `width` by `height`.
  pub const fn new(width: f32, height: f32) -> Size {
    Size { width, height }
  }
}

/// A rectangle in logical pixels: its top-left corner and its size.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Rect {
  /// The left edge.
  pub x: f32,
  /// The top edge.
  pub y: f32,
  /// The width.
  pub width: f32,
  /// The height.
  pub height: f32,
}

impl Rect {
  /// A rectangle with its top-left corner at `x`, `y`.
  pub const fn new(x: f32, y: f32, width: f32, height: f32) -> Rect {
    Rect {
      x,
      y,
      width,
      height,
    }
  }

  /// The right edge.
  pub fn right(&self) -> f32 {
    self.x + self.width
  }

  /// The bottom edge.
  pub fn bottom(&self) -> f32 {
    self.y + self.height
  }

  /// Whether the rectangle covers no area.
  pub fn is_empty(&self) -> bool {
    self.width <= 0.0 || self.height <= 0.0
  }

  /// Whether `point` lies inside. The left and top edges count as inside,
  /// the right and bottom edges don't, so two rectangles that touch never
  /// both contain a point.
  pub fn contains(&self, point: Point) -> bool {
    point.x >= self.x && point.x < self.right() && point.y >= self.y && point.y < self.bottom()
  }

  /// The smallest rectangle that covers both. An empty rectangle adds
  /// nothing.
  pub fn union(&self, other: Rect) -> Rect {
    if other.is_empty() {
      return *self;
    }
    if self.is_empty() {
      return other;
    }
    let x = self.x.min(other.x);
    let y = self.y.min(other.y);
    Rect::new(
      x,
      y,
      self.right().max(other.right()) - x,
      self.bottom().max(other.bottom()) - y,
    )
  }

  /// The area both cover, or an empty rectangle if they don't overlap.
  pub fn intersect(&self, other: Rect) -> Rect {
    let x = self.x.max(other.x);
    let y = self.y.max(other.y);
    let right = self.right().min(other.right());
    let bottom = self.bottom().min(other.bottom());
    if right > x && bottom > y {
      Rect::new(x, y, right - x, bottom - y)
    } else {
      Rect::default()
    }
  }
}

impl Rect {
  /// This rectangle grown by `by` on every side. An empty one stays as
  /// it is.
  pub(crate) fn outset(&self, by: f32) -> Rect {
    if self.is_empty() {
      return *self;
    }
    Rect::new(
      self.x - by,
      self.y - by,
      self.width + 2.0 * by,
      self.height + 2.0 * by,
    )
  }
}

/// A 2D affine transform, in the order tiny-skia's `Transform::from_row`
/// takes: a point `(x, y)` goes to `(sx·x + kx·y + tx, ky·x + sy·y + ty)`.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Affine {
  /// How far x moves along x.
  pub sx: f32,
  /// How far x moves along y.
  pub ky: f32,
  /// How far y moves along x.
  pub kx: f32,
  /// How far y moves along y.
  pub sy: f32,
  /// Added to x.
  pub tx: f32,
  /// Added to y.
  pub ty: f32,
}

impl Affine {
  /// Where `point` goes.
  pub(crate) fn map(&self, point: Point) -> Point {
    Point::new(
      self.sx * point.x + self.kx * point.y + self.tx,
      self.ky * point.x + self.sy * point.y + self.ty,
    )
  }

  /// The smallest rectangle covering where `rect` goes, or an empty one
  /// if that isn't made of finite numbers.
  pub(crate) fn map_rect(&self, rect: Rect) -> Rect {
    let corners = [
      Point::new(rect.x, rect.y),
      Point::new(rect.right(), rect.y),
      Point::new(rect.x, rect.bottom()),
      Point::new(rect.right(), rect.bottom()),
    ]
    .map(|corner| self.map(corner));
    let (mut left, mut top) = (f32::INFINITY, f32::INFINITY);
    let (mut right, mut bottom) = (f32::NEG_INFINITY, f32::NEG_INFINITY);
    for corner in corners {
      left = left.min(corner.x);
      top = top.min(corner.y);
      right = right.max(corner.x);
      bottom = bottom.max(corner.y);
    }
    let mapped = Rect::new(left, top, right - left, bottom - top);
    if [mapped.x, mapped.y, mapped.width, mapped.height]
      .iter()
      .all(|n| n.is_finite())
    {
      mapped
    } else {
      Rect::default()
    }
  }

  /// `inner`, then this transform.
  pub(crate) fn after(&self, inner: &Affine) -> Affine {
    let at = self.map(Point::new(inner.tx, inner.ty));
    Affine {
      sx: self.sx * inner.sx + self.kx * inner.ky,
      ky: self.ky * inner.sx + self.sy * inner.ky,
      kx: self.sx * inner.kx + self.kx * inner.sy,
      sy: self.ky * inner.kx + self.sy * inner.sy,
      tx: at.x,
      ty: at.y,
    }
  }

  /// How many times its own resolution a layer drawn through this
  /// transform, from the window down, is drawn at, so what it scales up
  /// stays sharp: the most it stretches a length, rounded up to a quarter
  /// and kept from 1 to 4. A scale-down draws at its own size, and an
  /// animated scale-up changes it only every quarter.
  ///
  /// ```
  /// use crabshell_ui::Affine;
  ///
  /// let scale = |s: f32| Affine { sx: s, ky: 0.0, kx: 0.0, sy: s, tx: 0.0, ty: 0.0 };
  /// assert_eq!(scale(3.0).layer_zoom(), 3.0);
  /// assert_eq!(scale(1.1).layer_zoom(), 1.25);
  /// assert_eq!(scale(0.5).layer_zoom(), 1.0);
  /// assert_eq!(scale(9.0).layer_zoom(), 4.0);
  /// ```
  pub fn layer_zoom(&self) -> f32 {
    let (a, b, c, d) = (self.sx, self.kx, self.ky, self.sy);
    // The larger singular value of the 2 by 2 part.
    let sum = a * a + b * b + c * c + d * d;
    let det = a * d - b * c;
    let stretch = ((sum + (sum * sum - 4.0 * det * det).max(0.0).sqrt()) / 2.0).sqrt();
    // A turn's rounding leaves a hair past 1, which shouldn't count.
    let quarters = (stretch * 4.0 - 1e-3).ceil() / 4.0;
    if quarters.is_nan() {
      1.0
    } else {
      quarters.clamp(1.0, 4.0)
    }
  }

  /// The transform that undoes this one, or `None` when it squashes the
  /// plane flat, as a scale of 0 does.
  pub(crate) fn invert(&self) -> Option<Affine> {
    let det = self.sx * self.sy - self.kx * self.ky;
    if det == 0.0 || !det.is_finite() {
      return None;
    }
    let (sx, ky, kx, sy) = (self.sy / det, -self.ky / det, -self.kx / det, self.sx / det);
    Some(Affine {
      sx,
      ky,
      kx,
      sy,
      tx: -(sx * self.tx + kx * self.ty),
      ty: -(ky * self.tx + sy * self.ty),
    })
  }
}

/// A 4x4 column-major 3D transform matrix (`cols[col][row]`), matching CSS
/// `matrix3d` and OpenGL conventions (`+x` right, `+y` down, `+z` toward
/// the viewer).
///
/// Build one with [`Matrix4::perspective`], [`Matrix4::translate`],
/// [`Matrix4::scale`], [`Matrix4::rotate_x`], [`Matrix4::rotate_y`],
/// [`Matrix4::rotate_z`] and chain transforms in application order with
/// [`Matrix4::then`].
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Matrix4 {
  /// The four columns, each `[row0, row1, row2, row3]`.
  pub cols: [[f32; 4]; 4],
}

impl Default for Matrix4 {
  fn default() -> Matrix4 {
    Matrix4::IDENTITY
  }
}

impl Matrix4 {
  /// The identity matrix.
  pub const IDENTITY: Matrix4 = Matrix4 {
    cols: [
      [1.0, 0.0, 0.0, 0.0],
      [0.0, 1.0, 0.0, 0.0],
      [0.0, 0.0, 1.0, 0.0],
      [0.0, 0.0, 0.0, 1.0],
    ],
  };

  /// A matrix with explicit column-major entries `cols[col][row]`.
  pub const fn new(cols: [[f32; 4]; 4]) -> Matrix4 {
    Matrix4 { cols }
  }

  /// Perspective projection with camera at `z = +distance` logical pixels
  /// looking toward `z = 0`, as CSS `perspective(distance)`. Non-positive
  /// distances return the identity matrix.
  pub const fn perspective(distance: f32) -> Matrix4 {
    let w = if distance > 0.0 { -1.0 / distance } else { 0.0 };
    Matrix4 {
      cols: [
        [1.0, 0.0, 0.0, 0.0],
        [0.0, 1.0, 0.0, 0.0],
        [0.0, 0.0, 1.0, w],
        [0.0, 0.0, 0.0, 1.0],
      ],
    }
  }

  /// Translation by `(x, y, z)` logical pixels.
  pub const fn translate(x: f32, y: f32, z: f32) -> Matrix4 {
    Matrix4 {
      cols: [
        [1.0, 0.0, 0.0, 0.0],
        [0.0, 1.0, 0.0, 0.0],
        [0.0, 0.0, 1.0, 0.0],
        [x, y, z, 1.0],
      ],
    }
  }

  /// Non-uniform scale by `(x, y, z)`.
  pub const fn scale(x: f32, y: f32, z: f32) -> Matrix4 {
    Matrix4 {
      cols: [
        [x, 0.0, 0.0, 0.0],
        [0.0, y, 0.0, 0.0],
        [0.0, 0.0, z, 0.0],
        [0.0, 0.0, 0.0, 1.0],
      ],
    }
  }

  /// Rotation around the X axis by `degrees` (CSS `rotateX`).
  pub fn rotate_x(degrees: f32) -> Matrix4 {
    let (sin, cos) = degrees_sin_cos(degrees);
    Matrix4 {
      cols: [
        [1.0, 0.0, 0.0, 0.0],
        [0.0, cos, sin, 0.0],
        [0.0, -sin, cos, 0.0],
        [0.0, 0.0, 0.0, 1.0],
      ],
    }
  }

  /// Rotation around the Y axis by `degrees` (CSS `rotateY`).
  pub fn rotate_y(degrees: f32) -> Matrix4 {
    let (sin, cos) = degrees_sin_cos(degrees);
    Matrix4 {
      cols: [
        [cos, 0.0, -sin, 0.0],
        [0.0, 1.0, 0.0, 0.0],
        [sin, 0.0, cos, 0.0],
        [0.0, 0.0, 0.0, 1.0],
      ],
    }
  }

  /// Clockwise rotation around the Z axis by `degrees` (CSS `rotateZ`,
  /// matching [`Style::rotate`](crate::Style::rotate)).
  pub fn rotate_z(degrees: f32) -> Matrix4 {
    let (sin, cos) = degrees_sin_cos(degrees);
    Matrix4 {
      cols: [
        [cos, sin, 0.0, 0.0],
        [-sin, cos, 0.0, 0.0],
        [0.0, 0.0, 1.0, 0.0],
        [0.0, 0.0, 0.0, 1.0],
      ],
    }
  }

  /// Applies `self` first, then `next` (matrix product `next * self`).
  pub const fn then(self, next: Matrix4) -> Matrix4 {
    let mut out = [[0.0; 4]; 4];
    let mut col = 0;
    while col < 4 {
      let mut row = 0;
      while row < 4 {
        out[col][row] = next.cols[0][row] * self.cols[col][0]
          + next.cols[1][row] * self.cols[col][1]
          + next.cols[2][row] * self.cols[col][2]
          + next.cols[3][row] * self.cols[col][3];
        row += 1;
      }
      col += 1;
    }
    Matrix4 { cols: out }
  }

  /// Element-wise linear interpolation toward `to`.
  pub fn lerp(&self, to: &Matrix4, t: f32) -> Matrix4 {
    let cols = std::array::from_fn(|col| {
      std::array::from_fn(|row| self.cols[col][row] + (to.cols[col][row] - self.cols[col][row]) * t)
    });
    Matrix4 { cols }
  }
}

/// Each of the sixteen numbers moves on its own.
impl crate::Animate for Matrix4 {
  fn lerp(&self, to: &Matrix4, t: f32) -> Matrix4 {
    Matrix4::lerp(self, to, t)
  }

  fn numbers(&self, out: &mut Vec<f32>) {
    out.extend(self.cols.as_flattened());
  }

  fn with_numbers(&self, numbers: &mut std::slice::Iter<'_, f32>) -> Matrix4 {
    let cols = self
      .cols
      .map(|col| col.map(|n| crate::Animate::with_numbers(&n, numbers)));
    Matrix4 { cols }
  }
}

/// Exact quarter turns so 90/180/270-degree rotations stay crisp.
fn degrees_sin_cos(degrees: f32) -> (f32, f32) {
  let degrees = if degrees.is_finite() {
    degrees.rem_euclid(360.0)
  } else {
    0.0
  };
  match degrees {
    0.0 => (0.0, 1.0),
    90.0 => (1.0, 0.0),
    180.0 => (0.0, -1.0),
    270.0 => (-1.0, 0.0),
    _ => degrees.to_radians().sin_cos(),
  }
}

/// A 3x3 row-major planar projective transform (homography) mapping points on
/// a widget's `z = 0` plane into its parent's 2D plane:
/// `(x, y) -> ((m00*x + m01*y + m02) / w, (m10*x + m11*y + m12) / w)` where
/// `w = m20*x + m21*y + m22`.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Projective {
  /// Row-major entries `m[row][col]`.
  pub m: [[f32; 3]; 3],
}

impl Projective {
  /// The planar homography a [`Matrix4`] induces on the `z = 0` plane.
  pub const fn from_matrix4(mat: &Matrix4) -> Projective {
    Projective {
      m: [
        [mat.cols[0][0], mat.cols[1][0], mat.cols[3][0]],
        [mat.cols[0][1], mat.cols[1][1], mat.cols[3][1]],
        [mat.cols[0][3], mat.cols[1][3], mat.cols[3][3]],
      ],
    }
  }

  /// Projects `point`, returning `None` if it lands at or behind the camera
  /// (`w <= 1e-4`) or produces non-finite coordinates.
  pub fn map(&self, point: Point) -> Option<Point> {
    let w = self.m[2][0] * point.x + self.m[2][1] * point.y + self.m[2][2];
    if !w.is_finite() || w <= 1e-4 {
      return None;
    }
    let x = (self.m[0][0] * point.x + self.m[0][1] * point.y + self.m[0][2]) / w;
    let y = (self.m[1][0] * point.x + self.m[1][1] * point.y + self.m[1][2]) / w;
    (x.is_finite() && y.is_finite()).then(|| Point::new(x, y))
  }

  /// The inverse homography, or `None` when the transform is singular.
  pub fn invert(&self) -> Option<Projective> {
    let m = self.m;
    let c00 = m[1][1] * m[2][2] - m[1][2] * m[2][1];
    let c01 = -(m[1][0] * m[2][2] - m[1][2] * m[2][0]);
    let c02 = m[1][0] * m[2][1] - m[1][1] * m[2][0];
    let det = m[0][0] * c00 + m[0][1] * c01 + m[0][2] * c02;
    if !det.is_finite() || det.abs() < 1e-12 {
      return None;
    }
    let inv_det = 1.0 / det;
    let c10 = -(m[0][1] * m[2][2] - m[0][2] * m[2][1]);
    let c11 = m[0][0] * m[2][2] - m[0][2] * m[2][0];
    let c12 = -(m[0][0] * m[2][1] - m[0][1] * m[2][0]);
    let c20 = m[0][1] * m[1][2] - m[0][2] * m[1][1];
    let c21 = -(m[0][0] * m[1][2] - m[0][2] * m[1][0]);
    let c22 = m[0][0] * m[1][1] - m[0][1] * m[1][0];
    let out = [
      [c00 * inv_det, c10 * inv_det, c20 * inv_det],
      [c01 * inv_det, c11 * inv_det, c21 * inv_det],
      [c02 * inv_det, c12 * inv_det, c22 * inv_det],
    ];
    out
      .iter()
      .flatten()
      .all(|v| v.is_finite())
      .then_some(Projective { m: out })
  }

  /// Tight axis-aligned bounding box of `rect`'s projected corners, or an
  /// empty rectangle if any corner falls behind the camera or isn't finite.
  pub fn map_rect(&self, rect: Rect) -> Rect {
    if rect.is_empty() {
      return Rect::default();
    }
    let corners = [
      Point::new(rect.x, rect.y),
      Point::new(rect.right(), rect.y),
      Point::new(rect.x, rect.bottom()),
      Point::new(rect.right(), rect.bottom()),
    ];
    let (mut left, mut top) = (f32::INFINITY, f32::INFINITY);
    let (mut right, mut bottom) = (f32::NEG_INFINITY, f32::NEG_INFINITY);
    for corner in corners {
      let Some(mapped) = self.map(corner) else {
        return Rect::default();
      };
      left = left.min(mapped.x);
      top = top.min(mapped.y);
      right = right.max(mapped.x);
      bottom = bottom.max(mapped.y);
    }
    let mapped = Rect::new(left, top, right - left, bottom - top);
    if [mapped.x, mapped.y, mapped.width, mapped.height]
      .iter()
      .all(|n| n.is_finite())
    {
      mapped
    } else {
      Rect::default()
    }
  }

  /// Maximum edge stretch of `rect` under this projection, rounded up to
  /// quarters and clamped to `1.0..=4.0`, so projected layers stay sharp.
  pub fn layer_zoom(&self, rect: Rect) -> f32 {
    if rect.is_empty() {
      return 1.0;
    }
    let (Some(tl), Some(tr), Some(bl), Some(br)) = (
      self.map(Point::new(rect.x, rect.y)),
      self.map(Point::new(rect.right(), rect.y)),
      self.map(Point::new(rect.x, rect.bottom())),
      self.map(Point::new(rect.right(), rect.bottom())),
    ) else {
      return 1.0;
    };
    let dist = |a: Point, b: Point| (b.x - a.x).hypot(b.y - a.y);
    let sx = dist(tl, tr).max(dist(bl, br)) / rect.width;
    let sy = dist(tl, bl).max(dist(tr, br)) / rect.height;
    let stretch = sx.max(sy);
    let quarters = (stretch * 4.0 - 1e-3).ceil() / 4.0;
    if quarters.is_nan() {
      1.0
    } else {
      quarters.clamp(1.0, 4.0)
    }
  }
}
