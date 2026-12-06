#!/usr/bin/env python3
"""Render a wallpaper: two-color pixel art scaled to 1920 x 1080 with whole
screen pixels per art pixel, its light ink in gray 0.30 over a 32 px dot grid
in gray 0.085. With --invert the dark color is the ink, for art that is mostly
light, so the desktop stays black.

Usage: python3 -I still.py ART.png OUT.png [--invert]
"""
import sys

import numpy as np
from PIL import Image

art = np.array(Image.open(sys.argv[1]).convert("L").resize((1920, 1080), Image.NEAREST)) > 127
if "--invert" in sys.argv[3:]:
    art = ~art
ink = art * 0.30

y, x = np.mgrid[0:1080, 0:1920] + 0.5
pitch = 32.0
cx = (np.floor(x / pitch) + 0.5) * pitch
cy = (np.floor(y / pitch) + 0.5) * pitch
d = np.hypot(x - cx, y - cy)
grid = np.clip(1.25 - d + 0.5, 0.0, 1.0) * 0.085

out = np.maximum(ink, grid)
Image.fromarray(np.round(out * 255).astype(np.uint8), "L").save(sys.argv[2], optimize=True)
print(f"wrote {sys.argv[2]}")
