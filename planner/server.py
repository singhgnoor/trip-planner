"""The trip planner. Run it, then open http://127.0.0.1:8000

  server.py               start the planner
  server.py --open        start it and open the browser
  server.py --port 8010   use another port

It serves the page in web/, the map data and map tiles, never other project files,
and only to this computer.
"""
import argparse
import base64
import hashlib
import json
import re
import sys
import threading
import time
import webbrowser
from http.server import BaseHTTPRequestHandler, ThreadingHTTPServer
from pathlib import Path
from urllib.parse import parse_qsl, urlsplit

HERE = Path(__file__).parent
sys.path.insert(0, str(HERE.parent / "weather"))
if sys.version_info < (3, 11):
    sys.exit("The trip planner needs Python 3.11 or newer. Get it from https://www.python.org/downloads/")
try:
    import tiles
    import parts
    import trip
except ModuleNotFoundError as missing:
    sys.exit(f"The Python package '{missing.name}' is missing. Run:  python -m pip install -r requirements.txt")

PORT = 8000
WEB = HERE / "web"
TYPES = {".html": "text/html; charset=utf-8", ".css": "text/css; charset=utf-8", ".js": "text/javascript; charset=utf-8",
         ".png": "image/png"}
PAGES = {f"/{path.name}": path for path in WEB.iterdir() if path.suffix in TYPES}
TILE_PATH = re.compile(r"/tiles/(terrain|bare)/(\d{1,2})/(\d{1,5})/(\d{1,5})")

# The 3D map library is downloaded once, checked against these fingerprints, and kept,
# so the map also opens without internet later.
LIBRARY = "https://unpkg.com/maplibre-gl@5.24.2/dist/"
LIBRARY_FILES = {
    "maplibre-gl.js": "X6kbdejl82fAIaiA17OIV7LfhWyT6rQvwuUjE6h1+vcrMM+DMjVkzy6lgHDrNksF",
    "maplibre-gl.css": "uTttxo/aOKbdE5RlD/SPzSDoDmNvGlUYPjONi2MN/b7c9HPSvW07OIuyP7uL6jxK",
}
LIBRARY_CACHE = HERE / "cache"

PARTS = parts.load_all()
JOBS = parts.Jobs()
last_tile_error = 0


class NotFound(Exception):
    pass


def library_file(name):
    path, wanted = LIBRARY_CACHE / name, LIBRARY_FILES[name]

    def genuine(data):
        return base64.b64encode(hashlib.sha384(data).digest()).decode() == wanted

    if path.exists() and genuine(data := path.read_bytes()):
        return data
    try:
        reply = tiles.web.get(LIBRARY + name, timeout=60)
        reply.raise_for_status()
    except OSError as error:  # what requests raises when there is no internet
        raise ValueError("The 3D map library is not saved yet, and downloading it needs internet.") from error
    if not genuine(reply.content):
        raise ValueError(f"{name} is not the file that was expected, so it was not used.")
    path.parent.mkdir(exist_ok=True)
    path.write_bytes(reply.content)
    return reply.content


# ---------- questions from the page ----------

def known_place(question, name):
    place_id = question.get(name, "")
    if place_id not in trip.snow.load_places():
        raise NotFound(f"There is no place called '{place_id}'.")
    return place_id


def need(part):
    if PARTS[part] is None:
        raise ValueError("This part of the planner could not be loaded. Its window says why.")
    return PARTS[part]


def view_box(question):
    try:
        west, south, east, north = map(float, question.get("box", "").split(","))
    except ValueError:
        raise ValueError("The box must be west,south,east,north.") from None
    if not (0 < east - west <= 0.5 and 0 < north - south <= 0.5):  # about 50 km, so one small question
        raise ValueError("The box must be at most half a degree wide and high.")
    return west, south, east, north


def answer(path, question):
    """The reply to one /api/ address. Slow lookups answer {"state": "working"} until they are ready."""
    if path == "/api/map":
        return trip.map_data(question.get("home"))
    if path == "/api/drive":
        return trip.drive(need("road_stops"), known_place(question, "from"), known_place(question, "to"))
    if path == "/api/drive/stops":
        start, end = known_place(question, "from"), known_place(question, "to")
        return JOBS.ask((path, start, end), lambda: need("road_stops").along(start, end))
    if path.startswith("/api/place/") and (part := path.removeprefix("/api/place/")) in PARTS:
        place_id = known_place(question, "id")
        extra = {"prices": False} if part == "hotels" else {}  # the price source has never worked, so do not ask it
        return JOBS.ask((path, place_id), lambda: need(part).for_place(place_id, **extra))
    if path in ("/api/view/hotels", "/api/view/road_stops"):
        box, part = view_box(question), path.removeprefix("/api/view/")
        extra = {"prices": False} if part == "hotels" else {}
        return JOBS.ask((path, box), lambda: need(part).in_view(*box, **extra))
    raise NotFound("Not found")


class Handler(BaseHTTPRequestHandler):
    protocol_version = "HTTP/1.1"  # reuse connections, much faster for hundreds of tiles
    timeout = 60  # let idle connections go

    def send(self, status, body, kind, cache="no-store"):
        self.send_response(status)
        self.send_header("Content-Type", kind)
        self.send_header("Content-Length", str(len(body)))
        self.send_header("Cache-Control", cache)
        self.send_header("X-Content-Type-Options", "nosniff")
        self.end_headers()
        self.wfile.write(body)

    def send_json(self, status, value):
        self.send(status, json.dumps(value, ensure_ascii=False).encode(), "application/json; charset=utf-8")

    def from_this_computer(self):
        """Other websites must not be able to use up the daily limits, or read answers under a borrowed name."""
        host = self.headers.get("Host", "").rsplit(":", 1)[0]
        return host in ("127.0.0.1", "localhost") and self.headers.get("Sec-Fetch-Site") != "cross-site"

    def do_GET(self):
        address = urlsplit(self.path)
        path = "/index.html" if address.path == "/" else address.path
        try:
            if path in PAGES:
                self.send(200, PAGES[path].read_bytes(), TYPES[PAGES[path].suffix], "no-cache")
            elif not self.from_this_computer():
                self.send(403, b"Only the planner's own page may ask this", "text/plain")
            elif tile := TILE_PATH.fullmatch(path):
                self.send_tile(tile[1], *map(int, tile.groups()[1:]))
            elif path.startswith("/library/") and path.removeprefix("/library/") in LIBRARY_FILES:
                name = path.removeprefix("/library/")
                self.send(200, library_file(name), TYPES[Path(name).suffix], "max-age=2592000")
            else:
                self.send_json(200, answer(path, dict(parse_qsl(address.query))))
        except (ConnectionError, TimeoutError):
            self.close_connection = True  # the browser moved on before the reply was ready
        except NotFound as error:
            self.send_json(404, {"message": str(error)})
        except ValueError as error:
            self.send_json(400, {"message": str(error)})
        except Exception as error:
            print(f"Error on {path}: {error!r}", flush=True)
            self.send_json(500, {"message": f"Something went wrong ({type(error).__name__})."})

    def send_tile(self, kind, z, x, y):
        global last_tile_error
        if not tiles.exists(kind, z, x, y):
            raise NotFound("No such tile")
        try:
            image = tiles.map_tile(kind, z, x, y)
        except (OSError, ValueError) as error:  # no internet, or not a picture
            if time.time() - last_tile_error > 60:  # hundreds can fail at once, so say it once a minute
                last_tile_error = time.time()
                print(f"Some map pictures could not be downloaded ({type(error).__name__}).", flush=True)
            self.send(502, b"This tile could not be downloaded", "text/plain")
            return
        self.send(200, image, tiles.TILES[kind]["type"], "max-age=2592000")

    def log_message(self, *args):
        pass  # hundreds of tile requests would bury the useful messages


class MapServer(ThreadingHTTPServer):
    request_queue_size = 128  # the default of 5 refuses connections when a map asks for many tiles
    daemon_threads = True
    allow_reuse_address = sys.platform != "win32"  # on Windows, True would let two copies share the port

    def handle_error(self, request, client_address):
        # Browsers drop requests they no longer need as the map moves. That is not a problem.
        if not isinstance(sys.exc_info()[1], (ConnectionError, TimeoutError)):
            super().handle_error(request, client_address)


def main():
    parser = argparse.ArgumentParser(description="The trip planner: a 3D map in your browser.")
    parser.add_argument("--port", type=int, default=PORT)
    parser.add_argument("--open", action="store_true", help="open the browser too")
    args = parser.parse_args()
    address = f"http://127.0.0.1:{args.port}"
    try:
        server = MapServer(("127.0.0.1", args.port), Handler)
    except OSError:
        sys.exit(f"Port {args.port} is busy. The planner may already be running: {address}\n"
                 f"To use another port, add:  --port {args.port + 1}")
    print(f"The trip planner is running at {address}\nKeep this window open. Press Ctrl+C to stop.", flush=True)
    if args.open:
        webbrowser.open(address)
    try:
        server.serve_forever()
    except KeyboardInterrupt:
        pass


if __name__ == "__main__":
    main()
