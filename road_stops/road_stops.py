"""Fuel, food, cash, help and other stops near a place or along a road.

  road_stops.py shimla                          what is within 10 km
  road_stops.py shimla narkanda                 stops along the road, in driving order
  road_stops.py manali keylong --kinds fuel,ev  only these kinds
  road_stops.py shimla --refresh                ignore the cache and download again

Data (c) OpenStreetMap contributors (ODbL). It can miss places, so never plan fuel on it alone.
"""
import argparse
import heapq
import json
import math
import os
import re
import sys
import threading
import time
from datetime import datetime, timedelta, timezone
from pathlib import Path

import requests

HERE = Path(__file__).parent
DATA = HERE.parent / "places"  # shared by every part of the planner
CACHE = HERE / "cache"
IST = timezone(timedelta(hours=5, minutes=30))
LOCK = threading.Lock()
quiet_until = 0  # after a failed request, leave the service alone until then

OVERPASS = "https://overpass-api.de/api/interpreter"
AGENT = {"User-Agent": "trip-planner/0.1 (personal, non-commercial)"}
CREDIT = "Stops (c) OpenStreetMap contributors (ODbL). Road shapes (c) OpenStreetMap contributors, via OSRM."
SQUARE = 0.25  # degrees, about 25 km
SQUARES_PER_CALL = 4  # small questions, so that less is lost when the service is busy and one fails
MAX_VIEW_SQUARES = 16
LOCATION_DAYS = 30
OVERPASS_PER_DAY = 100
VERSION = 2  # raise this when read_element or FILTERS changes

KINDS = {"fuel": "Fuel pumps", "ev": "EV chargers", "atm": "ATMs", "hospital": "Hospitals",
         "clinic": "Clinics and doctors", "pharmacy": "Pharmacies", "police": "Police", "repair": "Tyre and vehicle repair",
         "toilets": "Toilets", "food": "Food", "parking": "Parking"}
AMENITIES = {"fuel": "fuel", "charging_station": "ev", "atm": "atm", "hospital": "hospital", "clinic": "clinic",
             "doctors": "clinic", "pharmacy": "pharmacy", "police": "police", "toilets": "toilets",
             "restaurant": "food", "fast_food": "food", "cafe": "food", "food_court": "food", "parking": "parking"}
SHOPS = ("car_repair", "tyres", "motorcycle_repair")
FILTERS = [f'[amenity~"^({"|".join(AMENITIES)})$"]', "[amenity=bank][atm=yes]", f'[shop~"^({"|".join(SHOPS)})$"]']
FUELS = {"fuel:diesel": "diesel", "fuel:octane_91": "petrol", "fuel:octane_95": "petrol", "fuel:cng": "CNG",
         "fuel:lpg": "LPG"}

NEAR_ROAD_KM = 1
LONG_GAP_KM = 40  # warn when no pump is mapped for longer than this
TOWN_KM = 5  # a pump this close to the start or end counts as being there
MOUNTAIN_KMH = 40  # the routing service is too optimistic on hill roads
FUEL_PRICES = {"available": False, "reason": "No official source of local fuel prices allows automatic use, "
                                             "see hotels/RESEARCH.md."}


# ---------- places and small helpers ----------

class BudgetReached(Exception):
    pass


class Busy(Exception):
    pass


def load_places():
    lines = (DATA / "locations.jsonl").read_text(encoding="utf-8").splitlines()
    return {p["id"]: p for p in (json.loads(line) for line in lines if line.strip())}


def find_place(name, places):
    wanted = name.strip().lower()
    for key in (wanted, wanted.replace(" ", "_")):
        if key in places:
            return places[key]
    for place in places.values():
        if place["name"].lower() == wanted:
            return place
    raise ValueError(f"unknown place '{name}'. Choose from: {', '.join(sorted(places))}")


def km_between(lat1, lon1, lat2, lon2):
    a, b = math.radians(lat1), math.radians(lat2)
    h = (math.sin((b - a) / 2) ** 2
         + math.cos(a) * math.cos(b) * math.sin(math.radians(lon2 - lon1) / 2) ** 2)
    return 12742 * math.asin(math.sqrt(h))


def box_around(lat, lon, km):
    up, side = km / 110.6, km / (111.3 * math.cos(math.radians(lat)))
    return lon - side, lat - up, lon + side, lat + up


def check_box(west, south, east, north):
    if not (-180 <= west < east <= 180 and -90 <= south < north <= 90):
        raise ValueError("the view must be west, south, east, north in degrees")


def iso(seconds):
    return datetime.fromtimestamp(seconds, IST).isoformat(timespec="seconds")


def read_json(path):
    try:
        return json.loads(path.read_text(encoding="utf-8"))
    except (OSError, ValueError):
        return None


def write_json(path, value):
    path.parent.mkdir(parents=True, exist_ok=True)
    temp = path.with_name(f"{path.name}.{os.getpid()}.{threading.get_ident()}.tmp")
    temp.write_text(json.dumps(value, ensure_ascii=False), encoding="utf-8")
    for attempt in range(5):
        try:
            os.replace(temp, path)  # swap in one go, so a crash cannot leave half a file
            return
        except PermissionError:  # Windows refuses while someone else is reading the file
            time.sleep(0.05 * (attempt + 1))
    temp.unlink(missing_ok=True)  # the answer is still used, only not saved


def count_call(service, limit):
    """Note one call to a service, or raise if today's limit is used up."""
    path, today = CACHE / "calls.json", datetime.now(IST).date().isoformat()
    saved = read_json(path)
    if not isinstance(saved, dict) or saved.get("date") != today:
        saved = {"date": today}
    if saved.get(service, 0) >= limit:
        raise BudgetReached
    saved[service] = saved.get(service, 0) + 1
    write_json(path, saved)


# ---------- OpenStreetMap, saved in map squares ----------
# Squares let neighbouring places, map views and roads share one download.

def squares_in(west, south, east, north):
    return {(x, y) for x in range(math.floor(west / SQUARE), math.floor(east / SQUARE) + 1)
            for y in range(math.floor(south / SQUARE), math.floor(north / SQUARE) + 1)}


def square_box(square):
    x, y = square
    return x * SQUARE, y * SQUARE, (x + 1) * SQUARE, (y + 1) * SQUARE


def square_file(square):
    return CACHE / "osm" / f"{square[0]}_{square[1]}.json"


def load_square(square):
    saved = read_json(square_file(square))
    if (isinstance(saved, dict) and saved.get("version") == VERSION
            and isinstance(saved.get("items"), list) and isinstance(saved.get("fetched_at"), (int, float))):
        return saved
    return None


def ask_overpass(squares):
    clauses = []
    for square in squares:
        west, south, east, north = square_box(square)
        clauses += [f"nwr{f}({south},{west},{north},{east});" for f in FILTERS]
    query = f"[out:json][timeout:25];({''.join(clauses)});out tags center;"
    for attempt in (1, 2):
        count_call("overpass", OVERPASS_PER_DAY)
        reply = requests.post(OVERPASS, data={"data": query}, headers=AGENT, timeout=35)
        if reply.status_code in (429, 502, 503, 504):
            if attempt == 1:
                wait = reply.headers.get("Retry-After", "")
                time.sleep(min(int(wait) if wait.isdigit() else 5, 10))
                continue
            raise Busy
        reply.raise_for_status()
        body = reply.json()
        if "error" in body.get("remark", ""):
            raise ValueError("Overpass gave up part way")  # it still answers 200 with half the data
        return body["elements"]


def get_squares(squares, refresh=False):
    """Return ({square: {fetched_at, items}}, messages). Only downloads what is missing or old."""
    global quiet_until
    messages, downloaded = [], set()
    max_age = LOCATION_DAYS * 86400

    def old(square):
        saved = load_square(square)
        return saved is None or time.time() - saved["fetched_at"] > max_age

    needed = sorted(s for s in squares if refresh or old(s))
    if needed:
        with LOCK:  # one request at a time
            if not refresh:
                needed = [s for s in needed if old(s)]  # another thread may have just fetched them
            for i in range(0, len(needed), SQUARES_PER_CALL):
                batch = needed[i:i + SQUARES_PER_CALL]
                if time.time() < quiet_until:
                    messages.append("OpenStreetMap could not be reached a moment ago, so it was not asked again yet.")
                    break
                try:
                    elements = ask_overpass(batch)
                    found = {s: {} for s in batch}
                    for element in elements:
                        item = read_element(element)
                        if item:
                            home = (math.floor(item["lon"] / SQUARE), math.floor(item["lat"] / SQUARE))
                            if home in found:  # big areas can have their middle in the next square
                                found[home][item["id"]] = item
                except BudgetReached:
                    messages.append("Today's limit of OpenStreetMap requests is used up.")
                    break
                except (requests.RequestException, Busy, ValueError, KeyError, TypeError) as error:
                    quiet_until = time.time() + 60
                    messages.append("The free OpenStreetMap service is busy. Try again in a minute." if isinstance(error, Busy)
                                    else f"Could not reach OpenStreetMap ({type(error).__name__}).")
                    break
                for square, items in found.items():
                    write_json(square_file(square), {"version": VERSION, "fetched_at": time.time(),
                                                     "items": list(items.values())})
                    downloaded.add(square)
                time.sleep(1)

    result = {s: saved for s in squares if (saved := load_square(s))}
    stale = [saved["fetched_at"] for saved in result.values() if time.time() - saved["fetched_at"] > max_age]
    if stale:
        messages.append(f"Using OLD map data, saved on {iso(min(stale))[:10]}.")
    if len(result) < len(squares):
        messages.append(f"Map data is missing for {len(squares) - len(result)} of {len(squares)} map squares, "
                        "so this list is not complete.")
    messages.append(f"Map data: {len(downloaded)} squares downloaded, {len(result) - len(downloaded)} from cache.")
    return result, messages


def first(tags, *names):
    return next((tags[n].strip() for n in names if tags.get(n, "").strip()), None)


def position(element):
    where = element if "lat" in element else element.get("center", {})
    return where.get("lat"), where.get("lon")


def web_link(text):
    """Only ever hand back a normal web address, because the map will turn it into a link."""
    if not text:
        return None
    text = text.split(";")[0].strip()
    if "://" not in text:
        text = "https://" + text
    return text if re.match(r"https?://[^\s\"'<>]+\.[^\s\"'<>]+$", text) else None


def summary(squares, saved):
    times = [s["fetched_at"] for s in saved.values()]
    return {"complete": len(saved) == len(squares), "fetched_at": iso(min(times)) if times else None,
            "stale": any(time.time() - t > LOCATION_DAYS * 86400 for t in times), "credit": CREDIT}


def read_element(element):
    """One OpenStreetMap object as a road stop, or None."""
    tags, (lat, lon) = element.get("tags", {}), position(element)
    amenity, shop = tags.get("amenity"), tags.get("shop")
    kind = AMENITIES.get(amenity)
    if amenity == "bank" and tags.get("atm") == "yes":
        kind = "atm"
    if not kind and shop in SHOPS:
        kind = "repair"
    if lat is None or lon is None or not kind or tags.get("access") in ("private", "no"):
        return None
    details = {"type": shop if kind == "repair" else amenity,
               "fuels": sorted({name for tag, name in FUELS.items() if tags.get(tag) == "yes"}) or None,
               "fee": tags.get("fee")}
    return {"id": f"osm/{element['type']}/{element['id']}", "kind": kind,
            "name": first(tags, "name:en", "name", "brand", "operator"), "lat": lat, "lon": lon,
            "phone": first(tags, "phone", "contact:phone", "mobile", "contact:mobile", "emergency:phone"),
            "website": web_link(first(tags, "website", "contact:website")),
            "opening_hours": first(tags, "opening_hours"),
            "details": {k: v for k, v in details.items() if v}, "source": "OpenStreetMap"}


# ---------- roads ----------

def find_road(start, end, places):
    """The quickest way between two places: [(from, to, leg, reversed, winter note)], or None.

    Roads that are usually closed this month are used only when there is no other way.
    """
    legs = json.loads((DATA / "roads.json").read_text(encoding="utf-8"))
    month, notes = datetime.now(IST).month, {}
    for rule in (read_json(DATA / "routes.json") or {}).get("winter_access", []):
        if month in rule["months"]:
            notes[(rule["from"], rule["to"])] = rule
    links = {}
    for name, leg in legs.items():
        a, b = name.split(">")
        if a not in places or b not in places:
            continue
        minutes = leg["minutes"]
        if any(places[p]["elevation_m"] >= 500 and places[p]["type"] != "hub" for p in (a, b)):
            minutes = max(minutes, leg["km"] / MOUNTAIN_KMH * 60)
        rule = notes.get((a, b)) or notes.get((b, a))
        closed = int(bool(rule) and rule["status"] == "closed")
        links.setdefault(a, []).append((b, (closed, minutes), (a, b, leg, False, rule)))
        links.setdefault(b, []).append((a, (closed, minutes), (b, a, leg, True, rule)))
    done, queue, order = set(), [((0, 0), 0, start, [])], 0
    while queue:
        (closed, minutes), _, here, path = heapq.heappop(queue)
        if here == end:
            return path
        if here in done:
            continue
        done.add(here)
        for there, (shut, extra), step in links.get(here, []):
            if there not in done:
                order += 1  # breaks ties, so the paths are never compared
                heapq.heappush(queue, ((closed + shut, minutes + extra), order, there, path + [step]))
    return None


def join_road(path):
    """One line for the whole drive: [(lon, lat, km from the start)]."""
    line, start_km = [], 0
    for _, _, leg, backwards, _ in path:
        points = leg["line"][::-1] if backwards else leg["line"]
        steps = [km_between(a[1], a[0], b[1], b[0]) for a, b in zip(points, points[1:])]
        # The saved shape is slightly shorter than the real road, so stretch it to the real length.
        stretch, run = leg["km"] / (sum(steps) or 1), 0
        line.append((*points[0], start_km))
        for point, step in zip(points[1:], steps):
            run += step * stretch
            line.append((*point, start_km + run))
        start_km += leg["km"]
    return line


def road_boxes(line, km):
    """Small boxes that together cover everything within km of the road."""
    for (lon1, lat1, _), (lon2, lat2, _) in zip(line, line[1:]):
        parts = max(1, math.ceil(max(abs(lon2 - lon1), abs(lat2 - lat1)) / 0.05))
        for i in range(parts):
            a, b = i / parts, (i + 1) / parts
            lons = [lon1 + (lon2 - lon1) * t for t in (a, b)]
            lats = [lat1 + (lat2 - lat1) * t for t in (a, b)]
            west, south, _, _ = box_around(min(lats), min(lons), km)
            _, _, east, north = box_around(max(lats), max(lons), km)
            yield west, south, east, north


class Line:
    """Finds how far along the road, and how far off it, a point is."""

    def __init__(self, line, km):
        self.km, self.cells = km, {}
        for a, b in zip(line, line[1:]):
            west, south, _, _ = box_around(min(a[1], b[1]), min(a[0], b[0]), km)
            _, _, east, north = box_around(max(a[1], b[1]), max(a[0], b[0]), km)
            for x in range(math.floor(west * 20), math.floor(east * 20) + 1):
                for y in range(math.floor(south * 20), math.floor(north * 20) + 1):
                    self.cells.setdefault((x, y), []).append((a, b))

    def locate(self, lat, lon):
        """(km along, km off the road), or None when the road is not near."""
        best, side = None, 111.3 * math.cos(math.radians(lat))
        for a, b in self.cells.get((math.floor(lon * 20), math.floor(lat * 20)), []):
            ax, ay, bx, by = (a[0] - lon) * side, (a[1] - lat) * 110.6, (b[0] - lon) * side, (b[1] - lat) * 110.6
            dx, dy = bx - ax, by - ay
            length = dx * dx + dy * dy
            t = max(0, min(1, -(ax * dx + ay * dy) / length)) if length else 0
            off = math.hypot(ax + t * dx, ay + t * dy)
            if off <= self.km and (best is None or off < best[1]):
                best = (a[2] + (b[2] - a[2]) * t, off)
        return best


def fuel_gaps(pumps, total_km, start, end):
    """Stretches longer than LONG_GAP_KM with no mapped pump. pumps is [(km, name)] in driving order."""
    marks = [(0, start, False), *((km, name or "a pump with no name", True) for km, name in pumps),
             (total_km, end, False)]
    gaps = []
    for (km1, name1, _), (km2, name2, _) in zip(marks, marks[1:]):
        if km2 - km1 > LONG_GAP_KM:
            gaps.append({"from_km": round(km1, 1), "to_km": round(km2, 1), "km": round(km2 - km1, 1),
                         "from": name1, "to": name2,
                         "text": f"No fuel pump is on the map for {km2 - km1:.0f} km, from {name1} (km {km1:.0f}) "
                                 f"to {name2} (km {km2:.0f}). The map can miss pumps and does not know if one is "
                                 "shut or dry, so fill up before this stretch and ask locally."})
    return gaps


# ---------- what the map calls ----------

def check_kinds(kinds):
    wanted = set(kinds or KINDS)
    if wanted - set(KINDS):
        raise ValueError(f"unknown kind '{sorted(wanted - set(KINDS))[0]}'. Choose from: {', '.join(KINDS)}")
    return wanted


def for_place(place_id, radius_km=10, kinds=None, refresh=False):
    """Stops near a place, nearest first."""
    if not 0 < radius_km <= 50:
        raise ValueError("the radius must be between 0 and 50 km")
    wanted, place = check_kinds(kinds), find_place(place_id, load_places())
    squares = squares_in(*box_around(place["lat"], place["lon"], radius_km))
    saved, messages = get_squares(squares, refresh)
    stops = []
    for item in (i for s in saved.values() for i in s["items"] if i["kind"] in wanted):
        km = km_between(place["lat"], place["lon"], item["lat"], item["lon"])
        if km <= radius_km:
            stops.append({**item, "distance_km": round(km, 2)})
    stops.sort(key=lambda s: (s["distance_km"], s["id"]))
    return {"place": place["id"], "name": place["name"], "radius_km": radius_km, "stops": stops,
            "fuel_prices": FUEL_PRICES, "messages": messages, **summary(squares, saved)}


def in_view(west, south, east, north, kinds=None, refresh=False):
    """Stops inside a map view. Asks you to zoom in when the view is too wide."""
    check_box(west, south, east, north)
    wanted, squares = check_kinds(kinds), squares_in(west, south, east, north)
    view = {"view": [west, south, east, north], "stops": [], "fuel_prices": FUEL_PRICES}
    if len(squares) > MAX_VIEW_SQUARES:
        return {**view, "messages": ["Zoom in to see stops."], "complete": False, "fetched_at": None,
                "stale": False, "credit": CREDIT}
    saved, messages = get_squares(squares, refresh)
    view["stops"] = sorted((i for s in saved.values() for i in s["items"] if i["kind"] in wanted
                            and west <= i["lon"] <= east and south <= i["lat"] <= north),
                           key=lambda i: (i["kind"], i["name"] or "~", i["id"]))
    return {**view, "messages": messages, **summary(squares, saved)}


def along(start_id, end_id, kinds=None, near_km=NEAR_ROAD_KM, refresh=False):
    """Stops within near_km of the road between two places, in driving order, and long gaps without fuel."""
    if not 0 < near_km <= 10:
        raise ValueError("the distance from the road must be between 0 and 10 km")
    wanted, places = check_kinds(kinds), load_places()
    start, end = find_place(start_id, places), find_place(end_id, places)
    if start["id"] == end["id"]:
        raise ValueError("choose two different places")
    path = find_road(start["id"], end["id"], places)
    if not path:
        raise ValueError(f"no road is saved between {start['name']} and {end['name']}")
    line = join_road(path)
    total, road = line[-1][2], Line(line, near_km)
    squares = set()
    for box in road_boxes(line, near_km):
        squares |= squares_in(*box)
    for place in (start, end):
        squares |= squares_in(*box_around(place["lat"], place["lon"], TOWN_KM))
    saved, messages = get_squares(squares, refresh)

    stops, pumps = [], []
    for item in (i for s in saved.values() for i in s["items"]):
        spot = road.locate(item["lat"], item["lon"])
        if spot and item["kind"] in wanted:
            stops.append({**item, "km": round(spot[0], 1), "off_road_km": round(spot[1], 2)})
        if item["kind"] == "fuel":
            if spot:
                pumps.append((spot[0], item["name"]))
            for place, km in ((start, 0), (end, total)):
                if km_between(place["lat"], place["lon"], item["lat"], item["lon"]) <= TOWN_KM:
                    pumps.append((km, item["name"]))
    stops.sort(key=lambda s: (s["km"], s["id"]))
    pumps.sort(key=lambda p: p[0])
    rest = summary(squares, saved)
    gaps = fuel_gaps(pumps, total, start["name"], end["name"]) if rest["complete"] else None
    if gaps is None:
        messages.append("Fuel gaps were not worked out, because some map data is missing.")
    for a, b, _, _, rule in path:
        if rule:
            messages.append(f"Road {places[a]['name']} to {places[b]['name']} is "
                            f"{'usually closed' if rule['status'] == 'closed' else 'uncertain'} this month: "
                            f"{rule['note']}")
    return {"start": start["id"], "end": end["id"], "via": [step[1] for step in path[:-1]], "km": round(total, 1),
            "near_km": near_km, "stops": stops, "fuel_gaps": gaps, "fuel_prices": FUEL_PRICES,
            "messages": messages, **rest}


# ---------- printing ----------

def print_stop(stop, distance):
    extra = ", ".join(filter(None, [
        ", ".join(stop["details"].get("fuels", [])), stop["opening_hours"], stop["phone"]]))
    print(f"  {distance}  {stop['kind']:<8}  {stop['name'] or '(no name on the map)':<40.40}  {extra}".rstrip())


def main():
    parser = argparse.ArgumentParser(description="Useful stops near a place, or along the road to another.")
    parser.add_argument("place")
    parser.add_argument("to", nargs="?", help="list stops along the road to this place")
    parser.add_argument("--kinds", help=f"comma separated, from: {', '.join(KINDS)}")
    parser.add_argument("--radius", type=float, default=10, help="km around one place (default 10)")
    parser.add_argument("--near", type=float, default=NEAR_ROAD_KM, help="km from the road (default 1)")
    parser.add_argument("--limit", type=int, default=5, help="how many of each kind near one place (default 5)")
    parser.add_argument("--json", action="store_true", help="print everything as JSON")
    parser.add_argument("--refresh", action="store_true", help="download again even if the cache is fresh")
    args = parser.parse_args()
    sys.stdout.reconfigure(encoding="utf-8")
    kinds = [k.strip() for k in args.kinds.split(",") if k.strip()] if args.kinds else None
    try:
        found = (along(args.place, args.to, kinds, args.near, args.refresh) if args.to
                 else for_place(args.place, args.radius, kinds, args.refresh))
    except ValueError as error:
        parser.error(str(error))
    if args.json:
        print(json.dumps(found, ensure_ascii=False, indent=1))
        return
    print("\n".join(found["messages"]))
    if args.to:
        via = f" via {', '.join(found['via'])}" if found["via"] else ""
        print(f"\n{found['start']} to {found['end']}{via}: {found['km']:g} km, {len(found['stops'])} stops")
        for stop in found["stops"]:
            print_stop(stop, f"km {stop['km']:6.1f}")
        if found["fuel_gaps"] is not None:
            print("\nFUEL")
            print("\n".join(f"  {g['text']}" for g in found["fuel_gaps"])
                  or f"  No stretch over {LONG_GAP_KM} km without a mapped pump. Pumps can still be shut or dry.")
    else:
        print(f"\n{found['name']}: {len(found['stops'])} stops within {args.radius:g} km, in a straight line")
        for kind, title in KINDS.items():
            stops = [s for s in found["stops"] if s["kind"] == kind]
            if stops:
                more = f", nearest {args.limit}" if len(stops) > args.limit else ""
                print(f"\n{title.upper()} ({len(stops)}{more})")
                for stop in stops[:args.limit]:
                    print_stop(stop, f"{stop['distance_km']:5.1f} km")
            elif kinds is None or kind in kinds:
                print(f"\n{title.upper()}: none on the map")
    print(f"\nThe map can miss places. {found['credit']}")


if __name__ == "__main__":
    main()
