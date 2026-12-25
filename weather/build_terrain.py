"""Pack North India's heights and snow-free photo into one file for the Rust app (../snowmap).

Run once, and again after adding places in new areas. Map tiles are downloaded gently, kept
in cache/tiles, and never fetched twice. The land is cut into square chunks about 16 km wide.
Chunks near a place are sharp (257x257 heights, 512x512 photo); the rest are lighter
(129x129 heights, 256x256 photo). Photos are compressed for graphics cards (BC1) at every size.
"""
import io
import json
import math
import struct
from concurrent.futures import ProcessPoolExecutor, ThreadPoolExecutor
from pathlib import Path

import numpy as np
from PIL import Image

import server
import snow
from bare_ground import remove_snow

EAST_LIMIT = 82      # Sikkim and Arunachal are too far away to share one map
ZOOM = 11            # one chunk is one tile at this zoom, about 16.6 km wide
OUT = Path(__file__).parent.parent / "snowmap" / "assets" / "terrain.bin"


def tile_x(lon, z):
    return (lon + 180) / 360 * 2 ** z


def tile_y(lat, z):
    return (1 - math.asinh(math.tan(math.radians(lat))) / math.pi) / 2 * 2 ** z


TOWNS = [(int(tile_x(p["lon"], ZOOM)), int(tile_y(p["lat"], ZOOM)))
         for p in snow.load_places().values() if p["lon"] < EAST_LIMIT]
X0, X1 = min(x for x, _ in TOWNS) - 1, max(x for x, _ in TOWNS) + 1
Y0, Y1 = min(y for _, y in TOWNS) - 1, max(y for _, y in TOWNS) + 1
SHARP = {(x + i, y + j) for x, y in TOWNS for i in (-1, 0, 1) for j in (-1, 0, 1)}


def download(job):
    server.map_tile(*job)


def height_tile(x, y):
    rgb = np.asarray(Image.open(io.BytesIO(server.map_tile("terrain", ZOOM, x, y))).convert("RGB"), dtype=np.float32)
    return rgb[..., 0] * 256 + rgb[..., 1] + rgb[..., 2] / 256 - 32768


def bc1(rgb):
    """Compress an RGB image (sides divisible by 4) to BC1: 4x4 blocks, two colours and a blend."""
    h, w, _ = rgb.shape
    blocks = rgb.reshape(h // 4, 4, w // 4, 4, 3).swapaxes(1, 2).reshape(-1, 16, 3).astype(np.float32)
    # Fit a line through each block's colours along its strongest direction.
    mean = blocks.mean(axis=1, keepdims=True)
    centred = blocks - mean
    cov = np.einsum("nki,nkj->nij", centred, centred)
    axis = np.ones((len(blocks), 3), dtype=np.float32)
    for _ in range(4):
        axis = np.einsum("nij,nj->ni", cov, axis) + 1e-3
        axis /= np.linalg.norm(axis, axis=1, keepdims=True)
    along = np.einsum("nki,ni->nk", centred, axis)
    ends = [np.clip(mean[:, 0] + axis * along.max(axis=1)[:, None], 0, 255),
            np.clip(mean[:, 0] + axis * along.min(axis=1)[:, None], 0, 255)]

    def pack(c):
        q = np.rint(c * np.array([31, 63, 31]) / 255).astype(np.uint32)
        return (q[:, 0] << 11 | q[:, 1] << 5 | q[:, 2]).astype(np.uint16)

    def unpack(v):
        return np.stack([(v >> 11) * 255 / 31, (v >> 5 & 63) * 255 / 63, (v & 31) * 255 / 31], axis=1).astype(np.float32)

    a, b = pack(ends[0]), pack(ends[1])
    high, low = np.maximum(a, b), np.minimum(a, b)       # high > low selects four-colour mode
    p0, p1 = unpack(high), unpack(low)
    palette = np.stack([p0, p1, (2 * p0 + p1) / 3, (p0 + 2 * p1) / 3], axis=1)
    index = ((blocks[:, :, None] - palette[:, None]) ** 2).sum(axis=3).argmin(axis=2).astype(np.uint32)
    index[high == low] = 0
    bits = (index << (np.arange(16, dtype=np.uint32) * 2)).sum(axis=1).astype(np.uint32)
    out = np.zeros(len(blocks), dtype=[("c0", "<u2"), ("c1", "<u2"), ("bits", "<u4")])
    out["c0"], out["c1"], out["bits"] = high, low, bits
    return out.tobytes()


def bare(zoom, x, y):
    """One photo tile without its old snow, shaped by the terrain tile that contains it."""
    parts = 2 ** (zoom - ZOOM)
    image = remove_snow(server.map_tile("satellite", zoom, x, y),
                        server.map_tile("terrain", ZOOM, x // parts, y // parts), zoom, x, y, ZOOM)
    return np.asarray(Image.open(io.BytesIO(image)).convert("RGB"), dtype=np.float32)


def photo(args):
    """The chunk's photo, gently shaded, as BC1 at every size down to 4."""
    x, y, heights = args
    if (x, y) in SHARP:
        rows = [np.hstack([bare(ZOOM + 1, x * 2 + dx, y * 2 + dy) for dx in range(2)]) for dy in range(2)]
        image = np.vstack(rows)
    else:
        image = bare(ZOOM, x, y)
    size = len(image)
    down, right = np.gradient(heights, 65)
    light = (right * 0.5 + down * 0.5 + 0.707) / np.sqrt(right ** 2 + down ** 2 + 1)
    shade = np.asarray(Image.fromarray((0.72 + 0.4 * light).astype(np.float32)).resize(
        (size, size), Image.Resampling.BICUBIC, box=(0, 0, 256, 256)))
    image = np.clip(image * shade[..., None] * 1.12 + 6, 0, 255)
    data = b""
    while size >= 4:
        data += bc1(image)
        image = image.reshape(size // 2, 2, size // 2, 2, 3).mean(axis=(1, 3))
        size //= 2
    return data


def main():
    jobs = [("terrain", ZOOM, x, y) for x in range(X0, X1 + 2) for y in range(Y0, Y1 + 2)]
    for x in range(X0, X1 + 1):
        for y in range(Y0, Y1 + 1):
            if (x, y) in SHARP:
                jobs += [("satellite", ZOOM + 1, x * 2 + i, y * 2 + j) for i in (0, 1) for j in (0, 1)]
            else:
                jobs.append(("satellite", ZOOM, x, y))
    print(f"{X1 - X0 + 1} x {Y1 - Y0 + 1} chunks, {len(jobs)} tiles", flush=True)
    with ThreadPoolExecutor(12) as pool:
        for n, _ in enumerate(pool.map(download, jobs), 1):
            if n % 500 == 0:
                print(f"  {n} of {len(jobs)} tiles ready", flush=True)

    columns, rows = X1 - X0 + 1, Y1 - Y0 + 1
    mosaic = np.zeros(((rows + 1) * 256, (columns + 1) * 256), dtype=np.float32)
    for j in range(rows + 1):
        for i in range(columns + 1):
            mosaic[j * 256:j * 256 + 256, i * 256:i * 256 + 256] = height_tile(X0 + i, Y0 + j)
    chunks = [(X0 + i, Y0 + j, mosaic[j * 256:j * 256 + 257, i * 256:i * 256 + 257].copy())
              for j in range(rows) for i in range(columns)]

    OUT.parent.mkdir(parents=True, exist_ok=True)
    middle = math.degrees(math.atan(math.sinh(math.pi * (1 - (Y0 + Y1 + 1) / 2 ** ZOOM))))
    header = json.dumps({"x0": X0, "y0": Y0, "columns": columns, "rows": rows, "zoom": ZOOM,
                         "sharp": [int((x, y) in SHARP) for x, y, _ in chunks],
                         "chunk_km": 40075.017 * math.cos(math.radians(middle)) / 2 ** ZOOM}).encode()
    with ProcessPoolExecutor(6) as pool, open(OUT, "wb") as f:
        f.write(struct.pack("<I", len(header)) + header)
        for n, ((x, y, heights), data) in enumerate(zip(chunks, pool.map(photo, chunks, chunksize=4)), 1):
            step = 1 if (x, y) in SHARP else 2
            f.write(np.clip(np.rint(heights[::step, ::step]), 0, 65535).astype("<u2").tobytes() + data)
            if n % 300 == 0:
                print(f"  {n} of {len(chunks)} chunks packed", flush=True)
    print(f"Saved {OUT} ({OUT.stat().st_size / 1e6:.0f} MB)")


if __name__ == "__main__":
    main()
