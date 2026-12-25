"""Remove the old snow from a satellite photo tile.

The photo is from 2020, so its white peaks say nothing about the coming days. Snowy
pixels are replaced with bare rock, shaded from the terrain so the mountains keep
their shape.
"""
import io
import math

import numpy as np
from PIL import Image

LOW_ROCK = np.array([122, 105, 74], dtype=np.float32)
HIGH_ROCK = np.array([126, 112, 88], dtype=np.float32)


def ramp(values, start, end):
    """0 below start, 1 above end, smooth in between."""
    t = np.clip((values - start) / (end - start), 0, 1)
    return t * t * (3 - 2 * t)


def heights(terrain_png, z, x, y, terrain_zoom):
    """Metres above sea level for each pixel of tile z/x/y, cut from its parent if needed."""
    image = Image.open(io.BytesIO(terrain_png)).convert("RGB")
    rgb = np.asarray(image, dtype=np.float32)
    metres = rgb[..., 0] * 256 + rgb[..., 1] + rgb[..., 2] / 256 - 32768
    parts = 2 ** (z - terrain_zoom)
    if parts > 1:
        size = 256 / parts
        left, top = (x % parts) * size, (y % parts) * size
        metres = np.asarray(Image.fromarray(metres).resize(
            (256, 256), Image.Resampling.BICUBIC, box=(left, top, left + size, top + size)))
    return metres


def hill_shade(metres, z, y):
    """Light from the north-west: about 1 on flat ground, brighter or darker on slopes."""
    latitude = math.atan(math.sinh(math.pi * (1 - 2 * (y + 0.5) / 2 ** z)))
    pixel = 156543 * math.cos(latitude) / 2 ** z
    strength = 1.3 * 2 ** (0.65 * max(0, 11 - z))  # far-away tiles are smoothed, so exaggerate them
    down, right = np.gradient(metres, pixel)
    nx, ny = -right * strength, -down * strength
    light = (-0.5 * nx - 0.5 * ny + 0.707) / np.sqrt(nx * nx + ny * ny + 1)
    return np.clip(0.45 + 0.78 * light, 0.4, 1.4)


def remove_snow(photo_jpg, terrain_png, z, x, y, terrain_zoom):
    photo = np.asarray(Image.open(io.BytesIO(photo_jpg)).convert("RGB"), dtype=np.float32)
    metres = heights(terrain_png, z, x, y, terrain_zoom)
    red, blue = photo[..., 0], photo[..., 2]
    darkest, brightest = photo.min(axis=2), photo.max(axis=2)
    grey = 1 - ramp((brightest - darkest) / (brightest + 1), 0.16, 0.34)

    sunny = ramp(darkest, 95, 150) * grey                                # white snow
    shaded = ramp(blue - red, 2, 16) * ramp(darkest, 48, 85) * grey      # bluish snow in shadow
    snow = np.maximum(sunny, shaded) * ramp(metres, 1700, 2500)          # never plains, cities or sea
    if snow.max() < 0.02:
        return photo_jpg

    # Widen and soften the edge a little, so no thin white outline is left.
    mask = Image.fromarray((snow * 255).astype(np.uint8))
    small = mask.resize((128, 128), Image.Resampling.BOX).resize((256, 256), Image.Resampling.BICUBIC)
    snow = np.clip(np.maximum(snow, np.asarray(small, dtype=np.float32) / 255 * 1.25), 0, 1)[..., None]

    height = ramp(metres, 3000, 5500)[..., None]
    rock = (LOW_ROCK * (1 - height) + HIGH_ROCK * height) * hill_shade(metres, z, y)[..., None]
    grain = ((photo.mean(axis=2) - 200) * 0.12)[..., None]               # keep a little real texture
    result = photo * (1 - snow) + (rock + grain) * snow

    out = io.BytesIO()
    Image.fromarray(np.clip(result, 0, 255).astype(np.uint8)).save(out, "JPEG", quality=88)
    return out.getvalue()
