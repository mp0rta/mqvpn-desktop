#!/usr/bin/env python3
"""Generates src-tauri/icons/tray/: the tray icon (shield + state dot) and the menu header dots.
Colours are the handoff's light tokens; rerun after changing one."""
from pathlib import Path
from PIL import Image, ImageDraw

STATES = {"connected": "#34c759", "path-lost": "#ff9500", "connecting": "#0071e3",
          "reconnecting": "#ff3b30", "off": "#86868b"}
OUT = Path(__file__).resolve().parent.parent / "src-tauri/icons/tray"
S, K = 64, 64 / 24  # pixel size, scale from the 24-unit shield path

def bez(p0, p1, p2, p3, n=16):
    return [tuple((1-t)**3*a + 3*(1-t)**2*t*b + 3*(1-t)*t**2*c + t**3*d for a, b, c, d in zip(p0, p1, p2, p3))
            for t in (i / n for i in range(1, n + 1))]

# M12 3 l7 3 v6 c0 4.5-3 7.5-7 9 -4-1.5-7-4.5-7-9 V6 z  (the in-window shield)
pts = [(12, 3), (19, 6), (19, 12)] + bez((19, 12), (19, 16.5), (16, 19.5), (12, 21)) \
    + bez((12, 21), (8, 19.5), (5, 16.5), (5, 12)) + [(5, 6), (12, 3)]
pts = [(x * K - 1.5 * K, y * K) for x, y in pts]  # nudge left to make room for the dot

OUT.mkdir(parents=True, exist_ok=True)
for name, col in STATES.items():
    im = Image.new("RGBA", (S, S), (0, 0, 0, 0))
    d = ImageDraw.Draw(im)
    d.line(pts, fill=(0, 0, 0, 150), width=9, joint="curve")      # halo: readable on light panels
    d.line(pts, fill="#f5f5f7", width=5, joint="curve")
    cx, cy, r = 47, 47, 12
    d.ellipse((cx - r - 3, cy - r - 3, cx + r + 3, cy + r + 3), fill=(0, 0, 0, 150))
    d.ellipse((cx - r, cy - r, cx + r, cy + r), fill=col)
    im.save(OUT / f"{name}.png")
    dot = Image.new("RGBA", (32, 32), (0, 0, 0, 0))
    ImageDraw.Draw(dot).ellipse((6, 6, 26, 26), fill=col)
    dot.save(OUT / f"dot-{name}.png")
