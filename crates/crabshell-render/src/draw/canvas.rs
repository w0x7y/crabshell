//! Drawing a [`Canvas`](crabshell_ui::Canvas)'s recorded paths: each one
//! scaled from the canvas's logical pixels onto the pixel grid, cut to
//! the canvas's box, in the order the paint closure drew them.

use crabshell_ui::{CanvasOp, CanvasView, Cap, Join, Paint, Path, PathCommand, Point, Style};
use tiny_skia::{
  FillRule, LineCap, LineJoin, Mask, PathBuilder, PathStroker, PixmapMut, StrokeDash, Transform,
};

use super::gradient::Ramp;
use super::{Painter, visible};

impl Painter<'_> {
  /// `canvas`'s drawing, through a mask of its box with `style`'s
  /// corners. A path or dash pattern tiny-skia refuses is left out. Its
  /// paths are built and stroked once a draw, in its first tile.
  pub(super) fn canvas(
    &mut self,
    pixmap: &mut PixmapMut<'_>,
    canvas: &CanvasView<'_>,
    style: &Style,
  ) {
    if canvas.ops.is_empty() {
      return;
    }
    let Some((area, _)) = self.box_shape(canvas.rect, style) else {
      return;
    };
    if !visible(pixmap, area) {
      return;
    }
    let Some(mask) = self.box_mask(pixmap, canvas.rect, style) else {
      return;
    };
    let scale = self.grid.scale;
    // From the canvas's logical pixels to this pixmap's, its corner on
    // the pixel its box starts at.
    let at = Transform::from_row(scale, 0.0, 0.0, scale, area.left(), area.top());
    // The ops live in the view for the whole draw, so their address
    // names this canvas; a layer may draw it at another scale.
    let key = (canvas.ops.as_ptr() as usize, scale.to_bits());
    if !self.canvases.contains_key(&key) {
      let prepared: Vec<_> = canvas.ops.iter().map(|op| prepare(op, at)).collect();
      self.work.canvas_paths += prepared.iter().flatten().count() as u64;
      self.canvases.insert(key, prepared);
    }
    for (op, prepared) in canvas.ops.iter().zip(&self.canvases[&key]) {
      let Some(prepared) = prepared else {
        continue;
      };
      let paint = match op {
        CanvasOp::Fill(_, paint) | CanvasOp::Stroke(_, crabshell_ui::Stroke { paint, .. }) => paint,
      };
      let ramp = match paint {
        Paint::Color(_) => None,
        Paint::Gradient(gradient) => {
          // Worked out only where the path can paint, not the whole box.
          let reach = match op {
            CanvasOp::Fill(..) => 0.0,
            // A miter reaches at most twice the width past the line.
            CanvasOp::Stroke(_, stroke) => 2.0 * stroke.width.abs(),
          };
          let within = prepared
            .path
            .bounds()
            .outset(reach, reach)
            .and_then(|bounds| bounds.transform(at))
            .and_then(|bounds| bounds.outset(1.0, 1.0))
            .and_then(|bounds| bounds.intersect(&area));
          let size = (pixmap.width(), pixmap.height());
          let Some(ramp) = within.and_then(|within| self.ramp(gradient, area, within, size)) else {
            continue;
          };
          Some(ramp)
        }
      };
      let Some(paint) = tiny_paint(paint, ramp.as_ref(), at) else {
        continue;
      };
      paint_prepared(pixmap, prepared, &paint, at, &mask);
    }
  }
}

/// Paints `prepared` into `pixmap` through `at` and `mask`, as tiny-skia's
/// `fill_path` or `stroke_path` would its op.
fn paint_prepared(
  pixmap: &mut PixmapMut<'_>,
  Prepared { path, stroke }: &Prepared,
  paint: &tiny_skia::Paint<'_>,
  at: Transform,
  mask: &Mask,
) {
  match stroke {
    None => pixmap.fill_path(path, paint, FillRule::Winding, at, Some(mask)),
    // As `stroke_path` fills a stroke over a pixel wide.
    Some(Stroked::Outline(outline)) => {
      pixmap.fill_path(outline, paint, FillRule::Winding, at, Some(mask));
    }
    Some(Stroked::Hairline(stroke)) => pixmap.stroke_path(path, paint, stroke, at, Some(mask)),
  }
}

/// A canvas stroke `op` drawn through `at` into a clear `size` pixmap,
/// prepared as a canvas draws it and straight by tiny-skia's
/// `stroke_path`, for tests.
#[cfg(test)]
pub(crate) fn stroked_both_ways(op: &CanvasOp, at: Transform, size: u32) -> (Vec<u8>, Vec<u8>) {
  let CanvasOp::Stroke(path, stroke) = op else {
    panic!("a test passes a stroke");
  };
  let mask = {
    let mut mask = Mask::new(size, size).expect("a test's size is positive");
    mask.data_mut().fill(255);
    mask
  };
  let paint = tiny_paint(&stroke.paint, None, at).expect("a test's paint is a color");
  let mut prepared = tiny_skia::Pixmap::new(size, size).expect("a test's size is positive");
  if let Some(op) = prepare(op, at) {
    paint_prepared(&mut prepared.as_mut(), &op, &paint, at, &mask);
  }
  let mut straight = tiny_skia::Pixmap::new(size, size).expect("a test's size is positive");
  if let (Some(path), Some(stroke)) = (build(path), tiny_stroke(stroke)) {
    straight.stroke_path(&path, &paint, &stroke, at, Some(&mask));
  }
  (prepared.take(), straight.take())
}

/// A canvas op ready to paint into any tile of a draw at one scale: its
/// path and, for a stroke, how tiny-skia draws it.
pub(super) struct Prepared {
  path: tiny_skia::Path,
  stroke: Option<Stroked>,
}

/// A stroke as tiny-skia's `stroke_path` draws it at a scale.
enum Stroked {
  /// The outline of a stroke over a pixel wide, dashed first, to fill.
  Outline(tiny_skia::Path),
  /// A stroke at most a pixel wide, drawn as a hairline from the path.
  Hairline(tiny_skia::Stroke),
}

/// `op` ready to paint through `at`, whose scale alone matters here, or
/// `None` for a path or dash pattern tiny-skia refuses. Stroking the
/// outline once, as `stroke_path` would in every tile, is what keeps a big
/// canvas from costing a full stroke per tile.
fn prepare(op: &CanvasOp, at: Transform) -> Option<Prepared> {
  let (path, stroke) = match op {
    CanvasOp::Fill(path, _) => (build(path)?, None),
    CanvasOp::Stroke(path, stroke) => {
      let path = build(path)?;
      let stroke = tiny_stroke(stroke)?;
      // `stroke_path`'s choice for a transform that only scales and moves.
      let stroked = if stroke.width * at.sx <= 1.0 {
        Stroked::Hairline(stroke)
      } else {
        let res_scale = PathStroker::compute_resolution_scale(&at);
        let dashed;
        let line = match &stroke.dash {
          Some(dash) => {
            dashed = path.dash(dash, res_scale)?;
            &dashed
          }
          None => &path,
        };
        Stroked::Outline(line.stroke(&stroke, res_scale)?)
      };
      (path, Some(stroked))
    }
  };
  Some(Prepared { path, stroke })
}

/// `paint` as tiny-skia's, a gradient from `ramp`, laid over the box as a
/// style's is. The shader undoes `at`, which tiny-skia applies to shaders
/// as well as paths.
fn tiny_paint<'a>(
  paint: &Paint,
  ramp: Option<&'a Ramp>,
  at: Transform,
) -> Option<tiny_skia::Paint<'a>> {
  let mut out = tiny_skia::Paint {
    anti_alias: true,
    ..tiny_skia::Paint::default()
  };
  match paint {
    Paint::Color(color) => out.set_color_rgba8(color.r, color.g, color.b, color.a),
    Paint::Gradient(_) => {
      let mut shader = ramp?.shader();
      shader.transform(at.invert()?);
      out.shader = shader;
    }
  }
  Some(out)
}

/// `stroke` as tiny-skia's, or `None` for a dash pattern it refuses.
fn tiny_stroke(stroke: &crabshell_ui::Stroke) -> Option<tiny_skia::Stroke> {
  let dash = if stroke.dash.is_empty() {
    None
  } else {
    Some(StrokeDash::new(stroke.dash.clone(), stroke.dash_offset)?)
  };
  Some(tiny_skia::Stroke {
    width: stroke.width,
    line_cap: match stroke.cap {
      Cap::Butt => LineCap::Butt,
      Cap::Round => LineCap::Round,
      Cap::Square => LineCap::Square,
    },
    line_join: match stroke.join {
      Join::Miter => LineJoin::Miter,
      Join::Round => LineJoin::Round,
      Join::Bevel => LineJoin::Bevel,
    },
    dash,
    ..tiny_skia::Stroke::default()
  })
}

/// `path` as tiny-skia's, or `None` when it draws nothing. As on an HTML
/// canvas, a line or curve with no piece started starts one at its first
/// point.
fn build(path: &Path) -> Option<tiny_skia::Path> {
  let mut builder = PathBuilder::new();
  let start = |builder: &mut PathBuilder, at: Point| {
    if builder.is_empty() {
      builder.move_to(at.x, at.y);
    }
  };
  for command in path.commands() {
    match *command {
      PathCommand::MoveTo(to) => builder.move_to(to.x, to.y),
      PathCommand::LineTo(to) => {
        start(&mut builder, to);
        builder.line_to(to.x, to.y);
      }
      PathCommand::QuadTo { control, to } => {
        start(&mut builder, control);
        builder.quad_to(control.x, control.y, to.x, to.y);
      }
      PathCommand::CubicTo { first, second, to } => {
        start(&mut builder, first);
        builder.cubic_to(first.x, first.y, second.x, second.y, to.x, to.y);
      }
      PathCommand::Arc {
        center,
        radius,
        start,
        sweep,
      } => arc(&mut builder, center, radius, start, sweep),
      PathCommand::Close => builder.close(),
    }
  }
  builder.finish()
}

/// Adds an arc of the circle around `center` from `start` degrees through
/// `sweep`, clockwise from 3 o'clock, as cubic curves of at most a
/// quarter turn each, after a line from where the path is.
fn arc(builder: &mut PathBuilder, center: Point, radius: f32, start: f32, sweep: f32) {
  let point = |degrees: f32| {
    let (sin, cos) = degrees.to_radians().sin_cos();
    (center.x + radius * cos, center.y + radius * sin)
  };
  let (x, y) = point(start);
  if builder.is_empty() {
    builder.move_to(x, y);
  } else if builder.last_point() != Some(tiny_skia::Point::from_xy(x, y)) {
    builder.line_to(x, y);
  }
  let sweep = sweep.clamp(-360.0, 360.0);
  if sweep == 0.0 || radius == 0.0 {
    return;
  }
  let parts = (sweep.abs() / 90.0).ceil();
  let step = sweep / parts;
  // How far along each end's tangent the control points sit for a cubic
  // to follow an arc of `step` closely.
  let reach = 4.0 / 3.0 * (step.to_radians() / 4.0).tan() * radius;
  for part in 0..parts as u32 {
    let from = start + step * part as f32;
    let to = start + step * (part + 1) as f32;
    let (x0, y0) = point(from);
    let (x1, y1) = point(to);
    let (sin0, cos0) = from.to_radians().sin_cos();
    let (sin1, cos1) = to.to_radians().sin_cos();
    builder.cubic_to(
      x0 - reach * sin0,
      y0 + reach * cos0,
      x1 + reach * sin1,
      y1 - reach * cos1,
      x1,
      y1,
    );
  }
}
