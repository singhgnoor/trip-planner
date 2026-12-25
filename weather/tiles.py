"""Map tiles for the 3D map: ground heights, the satellite photo, and the photo with its old snow removed.

Tiles do not change, so each one is made or downloaded once, when first viewed, and kept in cache/tiles.
"""
import os
import threading
from pathlib import Path

import requests

from bare_ground import remove_snow

CACHE = Path(__file__).parent / "cache" / "tiles"
TILES = {
    "terrain": {
        "url": "https://s3.amazonaws.com/elevation-tiles-prod/terrarium/{z}/{x}/{y}.png",
        "type": "image/png", "starts": b"\x89PNG", "max_zoom": 12},
    # The satellite photo with its old snow removed (made here from the two others).
    "bare": {"type": "image/jpeg", "max_zoom": 14},
    # Sentinel-2 cloudless 2020 by EOX: free for non-commercial use, with credit on the map.
    "satellite": {
        "url": "https://tiles.maps.eox.at/wmts/1.0.0/s2cloudless-2020_3857/default/g/{z}/{y}/{x}.jpg",
        "type": "image/jpeg", "starts": b"\xff\xd8", "max_zoom": 14},
}
web = requests.Session()  # keeps connections open, so each new tile skips the slow handshake
web.mount("https://", requests.adapters.HTTPAdapter(pool_connections=4, pool_maxsize=24, max_retries=2))


def exists(kind, z, x, y):
    return kind in TILES and z <= TILES[kind]["max_zoom"] and x < 2 ** z and y < 2 ** z


def map_tile(kind, z, x, y):
    path = CACHE / kind / str(z) / str(x) / str(y)
    if path.exists():
        return path.read_bytes()
    if kind == "bare":
        terrain_zoom = min(z, TILES["terrain"]["max_zoom"])
        parts = 2 ** (z - terrain_zoom)
        image = remove_snow(map_tile("satellite", z, x, y),
                            map_tile("terrain", terrain_zoom, x // parts, y // parts), z, x, y, terrain_zoom)
    else:
        reply = web.get(TILES[kind]["url"].format(z=z, x=x, y=y), timeout=30)
        reply.raise_for_status()
        image = reply.content
        if not image.startswith(TILES[kind]["starts"]):
            raise ValueError(f"{kind} tile is not an image")
    path.parent.mkdir(parents=True, exist_ok=True)
    temp = path.with_name(f"{y}.{threading.get_ident()}.tmp")
    temp.write_bytes(image)
    try:
        os.replace(temp, path)
    except PermissionError:  # Windows: another request is reading the same tile it just saved
        temp.unlink(missing_ok=True)
    return image
