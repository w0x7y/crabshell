//! Image filters: a tint, brightness, contrast and saturation as CSS's
//! filter functions define them, a wash, a Gaussian blur, then the stylizing
//! ones: pixelation, a halftone and ordered or diffused dithering. They run once on a
//! picture at the size it is drawn, in buffer pixels, and the cache keeps
//! the result.

use crabshell_ui::{Color, Dither, ImageFilters};
use tiny_skia::Pixmap;

/// Runs `filters` on `pixmap` in place, in their order: the tint, then
/// brightness, contrast and saturation, then the wash, then the blur, whose standard
/// deviation is `filters.blur` logical pixels at `scale`, then
/// [`stylize`].
pub(crate) fn apply(pixmap: &mut Pixmap, filters: &ImageFilters, scale: f32) {
  if let Some(tint) = filters.tint {
    self::tint(pixmap.data_mut(), tint);
  }
  colors(pixmap.data_mut(), filters);
  if let Some(color) = filters.wash {
    wash(pixmap.data_mut(), color);
  }
  let sigma = filters.blur * scale;
  if sigma > 0.0 {
    let (width, height) = (pixmap.width() as usize, pixmap.height() as usize);
    blur(pixmap.data_mut(), width, height, sigma);
  }
  stylize(pixmap, filters, scale);
}

/// Whether `filters` pixelate, halftone or dither.
pub(crate) fn stylizes(filters: &ImageFilters) -> bool {
  filters.pixelate > 0.0 || filters.halftone > 0.0 || filters.dither > 1
}

/// Pixelates, then halftones, then dithers `pixmap`, each laid from its
/// corner in whole buffer pixels at `scale`.
pub(crate) fn stylize(pixmap: &mut Pixmap, filters: &ImageFilters, scale: f32) {
  let (width, height) = (pixmap.width() as usize, pixmap.height() as usize);
  let longest = width.max(height);
  let data = pixmap.data_mut();
  // Past the longer side, a block or cell is the whole picture.
  let block = pixels(filters.pixelate, scale).min(longest);
  if block > 1 {
    pixelate(data, width, block);
  }
  let cell = pixels(filters.halftone, scale).min(longest);
  if cell > 0 {
    halftone(data, width, height, cell, filters.min_dot * scale / 2.0);
  }
  if filters.dither > 1 {
    // The pattern's step is a block, or a logical pixel.
    let step = if block > 1 { block } else { pixels(1.0, scale) };
    match filters.dither_mode {
      Dither::Ordered => dither(data, width, filters.dither, step),
      Dither::Diffuse => diffuse(data, width, height, filters.dither, step),
    }
  }
}

/// `logical` pixels as whole buffer pixels at `scale`, rounded half away
/// from zero and at least 1, or 0 when `logical` is 0.
pub(crate) fn pixels(logical: f32, scale: f32) -> usize {
  if logical > 0.0 {
    // `as` saturates.
    ((logical * scale).round() as usize).max(1)
  } else {
    0
  }
}

/// Fills each `block` pixel square, laid from the corner, with its middle
/// pixel, as the pixelate transition does.
fn pixelate(data: &mut [u8], width: usize, block: usize) {
  let height = data.len() / 4 / width;
  let source = data.to_vec();
  for (index, pixel) in data.as_chunks_mut::<4>().0.iter_mut().enumerate() {
    let (x, y) = (index % width, index / width);
    let at = (block_middle(y, block, height) * width + block_middle(x, block, width)) * 4;
    pixel.copy_from_slice(&source[at..at + 4]);
  }
}

/// The middle pixel of the `block` wide block holding pixel `at`, within
/// `end`.
pub(crate) fn block_middle(at: usize, block: usize, end: usize) -> usize {
  (at / block * block + block / 2).min(end - 1)
}

/// Redraws each `cell` pixel square, laid from the corner, as a round dot
/// in its average color whose area is the cell's luminance times the
/// cell's, but at least `least` pixels in radius where the cell isn't
/// clear, centered in the whole cell and cut to it.
fn halftone(data: &mut [u8], width: usize, height: usize, cell: usize, least: f32) {
  for top in (0..height).step_by(cell) {
    for left in (0..width).step_by(cell) {
      let (right, bottom) = ((left + cell).min(width), (top + cell).min(height));
      let index = |x: usize, y: usize| (y * width + x) * 4;
      let mut sum = [0_u64; 4];
      for y in top..bottom {
        for pixel in data[index(left, y)..index(right, y)].as_chunks::<4>().0 {
          for (total, &channel) in sum.iter_mut().zip(pixel) {
            *total += u64::from(channel);
          }
        }
      }
      let count = ((right - left) * (bottom - top)) as f32;
      let average = sum.map(|total| total as f32 / count);
      let luminance = if average[3] > 0.0 {
        (0.2126 * average[0] + 0.7152 * average[1] + 0.0722 * average[2]) / average[3]
      } else {
        0.0
      };
      let mut radius = cell as f32 * (luminance / std::f32::consts::PI).sqrt();
      if average[3] > 0.0 {
        radius = radius.max(least);
      }
      let middle = (
        left as f32 + cell as f32 / 2.0,
        top as f32 + cell as f32 / 2.0,
      );
      for y in top..bottom {
        for x in left..right {
          let distance = (x as f32 + 0.5 - middle.0).hypot(y as f32 + 0.5 - middle.1);
          // A dot smaller than a pixel covers at most its own area.
          let cover = (radius - distance + 0.5)
            .clamp(0.0, 1.0)
            .min(std::f32::consts::PI * radius * radius);
          let at = index(x, y);
          for (channel, value) in data[at..at + 4].iter_mut().zip(average) {
            *channel = (value * cover).round() as u8;
          }
        }
      }
    }
  }
}

/// Reduces each channel to `levels` evenly spaced values of its pixel's
/// alpha, through the 8x8 Bayer matrix laid in squares `step` pixels a
/// side.
fn dither(data: &mut [u8], width: usize, levels: u32, step: usize) {
  let steps = (levels - 1) as f32;
  for (index, pixel) in data.as_chunks_mut::<4>().0.iter_mut().enumerate() {
    if pixel[3] == 0 {
      continue;
    }
    let (x, y) = (index % width / step, index / width / step);
    let threshold = (bayer(x, y) as f32 + 0.5) / 64.0;
    let alpha = f32::from(pixel[3]);
    for channel in &mut pixel[..3] {
      let level = (f32::from(*channel) / alpha * steps + threshold).floor();
      *channel = (level.min(steps) / steps * alpha).round() as u8;
    }
  }
}

/// Reduces each channel to `levels` evenly spaced values of its pixel's
/// alpha by Floyd–Steinberg error diffusion over squares `step` pixels a
/// side: each square rounds its mean color plus the error carried to it,
/// and hands 7, 3, 5 and 1 sixteenths of its own error to the square on
/// its right and the three below. A clear square drops what it's handed.
fn diffuse(data: &mut [u8], width: usize, height: usize, levels: u32, step: usize) {
  let steps = (levels - 1) as f32;
  let columns = width.div_ceil(step);
  // This row's and the next row's carried errors, with a spare square on
  // each side so the edges need no checks.
  let mut errors = vec![[0.0_f32; 3]; columns + 2];
  let mut below = errors.clone();
  for top in (0..height).step_by(step) {
    let bottom = (top + step).min(height);
    for column in 0..columns {
      let (left, right) = (column * step, (column * step + step).min(width));
      let mut sum = [0.0_f32; 4];
      for y in top..bottom {
        for pixel in data[(y * width + left) * 4..(y * width + right) * 4]
          .as_chunks::<4>()
          .0
        {
          for (total, byte) in sum.iter_mut().zip(pixel) {
            *total += f32::from(*byte);
          }
        }
      }
      if sum[3] == 0.0 {
        continue;
      }
      let level: [f32; 3] = std::array::from_fn(|channel| {
        let wanted = sum[channel] / sum[3] + errors[column + 1][channel];
        let rounded = (wanted * steps).round().clamp(0.0, steps) / steps;
        let error = wanted - rounded;
        errors[column + 2][channel] += error * 7.0 / 16.0;
        below[column][channel] += error * 3.0 / 16.0;
        below[column + 1][channel] += error * 5.0 / 16.0;
        below[column + 2][channel] += error / 16.0;
        rounded
      });
      for y in top..bottom {
        let row = &mut data[(y * width + left) * 4..(y * width + right) * 4];
        for pixel in row.as_chunks_mut::<4>().0 {
          let alpha = f32::from(pixel[3]);
          for (byte, level) in pixel[..3].iter_mut().zip(level) {
            *byte = (level * alpha).round() as u8;
          }
        }
      }
    }
    std::mem::swap(&mut errors, &mut below);
    below.fill([0.0; 3]);
  }
}

/// The threshold of the 8x8 Bayer matrix at `x`, `y`, 0 to 63: the bits
/// of `y xor x` and `y` interleaved, then reversed.
pub(crate) fn bayer(x: usize, y: usize) -> usize {
  let (y, mixed) = (y & 7, (x ^ y) & 7);
  (mixed & 1) << 5
    | (y & 1) << 4
    | (mixed & 2) << 2
    | (y & 2) << 1
    | (mixed & 4) >> 1
    | (y & 4) >> 2
}

/// Paints every premultiplied pixel in `tint`, keeping its alpha, times
/// the tint's own.
pub(crate) fn tint(data: &mut [u8], tint: Color) {
  for pixel in data.as_chunks_mut::<4>().0 {
    let alpha = mul(pixel[3], tint.a);
    *pixel = [
      mul(tint.r, alpha),
      mul(tint.g, alpha),
      mul(tint.b, alpha),
      alpha,
    ];
  }
}

/// Lays `color` over every premultiplied pixel at the color's alpha,
/// covering as much of the pixel as the pixel covers, keeping its alpha.
fn wash(data: &mut [u8], color: Color) {
  let keep = 255 - color.a;
  for pixel in data.as_chunks_mut::<4>().0 {
    let cover = mul(color.a, pixel[3]);
    for (channel, value) in pixel.iter_mut().zip([color.r, color.g, color.b]) {
      *channel = mul(*channel, keep) + mul(value, cover);
    }
  }
}

/// Brightness, contrast and saturation, each clamped before the next as
/// CSS does, worked on premultiplied pixels: a channel's range is 0 to the
/// pixel's alpha.
fn colors(data: &mut [u8], filters: &ImageFilters) {
  let ImageFilters {
    brightness,
    contrast,
    saturation,
    ..
  } = *filters;
  if brightness == 1.0 && contrast == 1.0 && saturation == 1.0 {
    return;
  }
  let s = saturation;
  // CSS's saturate() matrix, from Filter Effects Module Level 1.
  let matrix = [
    [0.213 + 0.787 * s, 0.715 - 0.715 * s, 0.072 - 0.072 * s],
    [0.213 - 0.213 * s, 0.715 + 0.285 * s, 0.072 - 0.072 * s],
    [0.213 - 0.213 * s, 0.715 - 0.715 * s, 0.072 + 0.928 * s],
  ];
  for pixel in data.as_chunks_mut::<4>().0 {
    if pixel[3] == 0 {
      continue;
    }
    let alpha = f32::from(pixel[3]);
    let mut rgb = [pixel[0], pixel[1], pixel[2]].map(f32::from);
    if brightness != 1.0 {
      rgb = rgb.map(|channel| (channel * brightness).clamp(0.0, alpha));
    }
    if contrast != 1.0 {
      let middle = alpha / 2.0;
      rgb = rgb.map(|channel| ((channel - middle) * contrast + middle).clamp(0.0, alpha));
    }
    if saturation != 1.0 {
      let [r, g, b] = rgb;
      rgb = matrix.map(|row| (row[0] * r + row[1] * g + row[2] * b).clamp(0.0, alpha));
    }
    for (channel, value) in pixel.iter_mut().zip(rgb) {
      *channel = value.round() as u8;
    }
  }
}

/// A Gaussian blur of standard deviation `sigma` pixels over a `width` by
/// `height` premultiplied picture, as three box blurs each way, the
/// approximation the Filter Effects spec allows. Pixels past an edge
/// repeat the edge pixel, so the picture's edge stays as opaque as it was.
pub(crate) fn blur(data: &mut [u8], width: usize, height: usize, sigma: f32) {
  if width == 0 || height == 0 || sigma.is_nan() || sigma <= 0.0 {
    return;
  }
  // Past the longer side, every pixel is the same edge-weighted average,
  // and box sums stay well inside a u32.
  let sigma = sigma.min(width.max(height) as f32);
  let mut scratch = vec![0; data.len()];
  for radius in box_radii(sigma) {
    if radius == 0 {
      continue;
    }
    rows(data, &mut scratch, width, height, radius);
    columns(&scratch, data, width, height, radius);
  }
  // Rounding in each pass may leave a channel a step above its alpha.
  for pixel in data.as_chunks_mut::<4>().0 {
    let alpha = pixel[3];
    for channel in &mut pixel[..3] {
      *channel = (*channel).min(alpha);
    }
  }
}

/// The radii of three box blurs whose sum is close to a Gaussian of
/// `sigma`: boxes of two odd widths whose variances add up to sigma².
fn box_radii(sigma: f32) -> [usize; 3] {
  let variance = 12.0 * sigma * sigma;
  let ideal = (variance / 3.0 + 1.0).sqrt();
  let mut lower = ideal.floor() as usize;
  if lower.is_multiple_of(2) {
    lower = lower.saturating_sub(1);
  }
  let lower = lower.max(1);
  let upper = lower + 2;
  let low = lower as f32;
  // How many of the three take the lower width.
  let narrow = ((variance - 3.0 * low * low - 12.0 * low - 9.0) / (-4.0 * low - 4.0))
    .round()
    .clamp(0.0, 3.0) as usize;
  std::array::from_fn(|index| {
    let size = if index < narrow { lower } else { upper };
    (size - 1) / 2
  })
}

/// Blurs each row of `source` into `target` with a box `2 × radius + 1`
/// wide.
fn rows(source: &[u8], target: &mut [u8], width: usize, height: usize, radius: usize) {
  let average = Average::new(2 * radius + 1);
  let last = width - 1;
  for y in 0..height {
    let row = &source[y * width * 4..(y + 1) * width * 4];
    let out = &mut target[y * width * 4..(y + 1) * width * 4];
    // The window from -radius to radius; past an edge, the edge repeats.
    let mut sum = [0_u32; 4];
    for x in 0..=2 * radius {
      let x = x.saturating_sub(radius).min(last);
      for channel in 0..4 {
        sum[channel] += u32::from(row[x * 4 + channel]);
      }
    }
    for x in 0..width {
      for channel in 0..4 {
        out[x * 4 + channel] = average.of(sum[channel]);
      }
      let enter = (x + radius + 1).min(last) * 4;
      let leave = x.saturating_sub(radius) * 4;
      for channel in 0..4 {
        sum[channel] =
          sum[channel] + u32::from(row[enter + channel]) - u32::from(row[leave + channel]);
      }
    }
  }
}

/// Blurs each column of `source` into `target`, a row at a time so memory
/// is read in order.
fn columns(source: &[u8], target: &mut [u8], width: usize, height: usize, radius: usize) {
  let average = Average::new(2 * radius + 1);
  let stride = width * 4;
  let last = height - 1;
  let row = |y: usize| &source[y * stride..(y + 1) * stride];
  let mut sums = vec![0_u32; stride];
  for y in 0..=2 * radius {
    let y = y.saturating_sub(radius).min(last);
    for (total, &value) in sums.iter_mut().zip(row(y)) {
      *total += u32::from(value);
    }
  }
  for y in 0..height {
    let out = &mut target[y * stride..(y + 1) * stride];
    for (value, &total) in out.iter_mut().zip(&sums) {
      *value = average.of(total);
    }
    let (enter, leave) = (
      row((y + radius + 1).min(last)),
      row(y.saturating_sub(radius)),
    );
    for ((total, &add), &take) in sums.iter_mut().zip(enter).zip(leave) {
      *total = *total + u32::from(add) - u32::from(take);
    }
  }
}

/// Divides a box's sum by its size, rounded, with a multiply instead of a
/// division.
struct Average {
  factor: u64,
}

impl Average {
  fn new(size: usize) -> Average {
    let size = size as u64;
    Average {
      factor: ((1 << 32) + size / 2) / size,
    }
  }

  fn of(&self, sum: u32) -> u8 {
    ((u64::from(sum) * self.factor + (1 << 31)) >> 32) as u8
  }
}

/// `a × b / 255`, rounded.
fn mul(a: u8, b: u8) -> u8 {
  ((u16::from(a) * u16::from(b) + 127) / 255) as u8
}
