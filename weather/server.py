"""Local web server for the 3D snow map. Run it, then open http://127.0.0.1:8000

Only the map page, the map data and map tiles are served, never other project
files, and only to this computer.
"""
import json
import os
import re
import sys
import threading
from http.server import BaseHTTPRequestHandler, ThreadingHTTPServer

import requests

import snow
from bare_ground import remove_snow

PORT = 8000
PAGE = snow.HERE / "web" / "index.html"
TILE_CACHE = snow.HERE / "cache" / "tiles"
TILE_PATH = re.compile(r"/tiles/(terrain|bare)/(\d{1,2})/(\d{1,5})/(\d{1,5})")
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
weather_lock = threading.Lock()  # two open tabs must not download the same forecast twice


NEARBY_MINUTES = 4 * 60  # same limit as "snow.py --from"


def daily_forecast(entry):
    """One dictionary per day, from today onwards."""
    daily, today = entry["daily"], snow.today_ist().isoformat()
    names = {"snow": "snowfall_sum", "high": "temperature_2m_max", "low": "temperature_2m_min",
             "code": "weather_code", "chance": "precipitation_probability_max", "gust": "wind_gusts_10m_max"}
    return [{"date": day, **{short: daily[field][i] for short, field in names.items()}}
            for i, day in enumerate(daily["time"]) if day >= today]


def nearby(roads, start):
    """Places a short drive from start, nearest first, marked if they are further along the road."""
    ahead = roads.ahead(start)
    found = [{"id": i, "minutes": minutes, "ahead": i in ahead, "access": snow.access_label(rules),
              "closed": any(r["status"] == "closed" for r in rules)}
             for i, (minutes, rules) in roads.reach(start).items() if i != start and minutes <= NEARBY_MINUTES]
    return sorted(found, key=lambda p: p["minutes"])


def map_data():
    """Everything the page needs: places with their snow, and the roads between them."""
    places, config = snow.load_places(), snow.load_json(snow.HERE / "config.json")
    with weather_lock:
        forecasts, messages = snow.get_forecasts(places, config)
    print("\n".join(messages))

    home = config["home"].lower().replace(" ", "_")
    if home not in places:
        raise ValueError(f"home '{home}' in config.json is not in locations.jsonl")
    roads = snow.Roads(snow.today_ist().month, places, config["mountain_max_kmh"])
    reach = roads.reach(home)

    result = []
    for i, place in places.items():
        minutes, rules = reach.get(i, (None, []))
        days = snow.snowy_days(forecasts[i], 0.1) if i in forecasts else None
        result.append({
            **{k: place[k] for k in ("id", "name", "state", "lat", "lon", "elevation_m", "type")},
            "minutes": minutes,
            "closed": any(r["status"] == "closed" for r in rules),
            "access": snow.access_label(rules),
            "snow": days,  # None means there is no forecast, which is not the same as no snow
            "daily": daily_forecast(forecasts[i]) if i in forecasts else None,
            "nearby": nearby(roads, i),
        })
    lines = []
    for key, leg in roads.legs.items():
        rule = roads.access.get(tuple(key.split(">")))
        lines.append({"key": key, "line": leg["line"], "closed": rule is not None and rule["status"] == "closed"})
    return {
        "home": home,
        "forecast_days": config["forecast_days"],
        "fetched_at": min((e["fetched_at"] for e in forecasts.values()), default=None),
        "warnings": [m for m in messages if not m.startswith("Weather:")],
        "places": result,
        "roads": lines,
    }


def map_tile(kind, z, x, y):
    """Tiles do not change, so each one is made or downloaded once, when first viewed, and kept."""
    path = TILE_CACHE / kind / str(z) / str(x) / str(y)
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


class Handler(BaseHTTPRequestHandler):
    protocol_version = "HTTP/1.1"  # reuse connections, much faster for hundreds of tiles
    timeout = 60  # let idle connections go

    def send(self, status, body, kind, cache="no-store"):
        self.send_response(status)
        self.send_header("Content-Type", kind)
        self.send_header("Content-Length", str(len(body)))
        self.send_header("Cache-Control", cache)
        self.end_headers()
        self.wfile.write(body)

    def do_GET(self):
        path = self.path.split("?")[0]
        tile = TILE_PATH.fullmatch(path)
        try:
            if path == "/":
                self.send(200, PAGE.read_bytes(), "text/html; charset=utf-8")
            elif path == "/api/map":
                self.send(200, json.dumps(map_data()).encode(), "application/json")
            elif tile:
                kind, (z, x, y) = tile[1], map(int, tile.groups()[1:])
                if z > TILES[kind]["max_zoom"] or x >= 2 ** z or y >= 2 ** z:
                    self.send(404, b"No such tile", "text/plain")
                else:
                    self.send(200, map_tile(kind, z, x, y), TILES[kind]["type"], "max-age=2592000")
            else:
                self.send(404, b"Not found", "text/plain")
        except (ConnectionError, TimeoutError):
            self.close_connection = True  # the browser moved on before the reply was ready
        except Exception as error:
            print(f"Error on {path}: {error!r}")
            self.send(502, str(error).encode(), "text/plain; charset=utf-8")

    def log_message(self, *args):
        pass  # hundreds of tile requests would bury the useful messages


class MapServer(ThreadingHTTPServer):
    request_queue_size = 128  # the default of 5 refuses connections when a map asks for many tiles
    daemon_threads = True
    allow_reuse_address = False  # on Windows, True would let two copies share the port

    def handle_error(self, request, client_address):
        # Browsers drop requests they no longer need as the map moves. That is not a problem.
        if not isinstance(sys.exc_info()[1], (ConnectionError, TimeoutError)):
            super().handle_error(request, client_address)


if __name__ == "__main__":
    try:
        server = MapServer(("127.0.0.1", PORT), Handler)
    except OSError:
        sys.exit(f"Port {PORT} is busy. The map may already be running: http://127.0.0.1:{PORT}")
    print(f"Snow map running at http://127.0.0.1:{PORT}  (Ctrl+C to stop)", flush=True)
    try:
        server.serve_forever()
    except KeyboardInterrupt:
        pass
