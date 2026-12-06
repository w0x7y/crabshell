#!/usr/bin/env python3
"""Recompose lvl374's 1-bit pixel art (Wallhaven k8kdqm) for the Glyph Dots layout.

The source is 640 x 360 art pixels drawn at 4x. At 2x on a 1920 x 1080 screen the art
is 960 x 540. The girl moves into the gap between the greeting and the widget column,
the moon into the gap between the clock and the gauges, and the railing with the city
lights runs along the bottom. The cream ink becomes white; the shell's shader decides
how bright it shows.

Usage: python3 -I compose.py SOURCE.png OUT.png
"""
import sys

import numpy as np
from PIL import Image

src, out = sys.argv[1], sys.argv[2]
art = np.array(Image.open(src).convert("L").resize((640, 360), Image.NEAREST)) > 128

W, H = 960, 540
canvas = np.zeros((H, W), bool)

# The railing and city lights: art rows 249..359, without the girl (columns 185..440).
band = np.concatenate([art[249:, 440:640], art[249:, 0:185]], axis=1)
reps = -(-W // band.shape[1])
canvas[H - band.shape[0]:, :] = np.tile(band, (1, reps))[:, :W]

# The girl with the railing behind her, bottom-aligned, body centred near x = 440.
girl = art[:, 185:440]
gx, gy = 315, H - 360
region = canvas[gy:gy + 360, gx:gx + girl.shape[1]]
# Above the railing, keep only her pixels so the sky stays clean.
region[:249] = girl[:249]
region[249:] = girl[249:]

# The moon, high and to the right of the clock.
moon = art[14:88, 436:496]
mx, my = 490, 58
canvas[my:my + moon.shape[0], mx:mx + moon.shape[1]] |= moon

Image.fromarray((canvas * 255).astype(np.uint8), "L").save(out, optimize=True)
print(f"wrote {out} ({W}x{H})")
