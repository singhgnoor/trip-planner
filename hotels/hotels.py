"""Places to stay near a place, with prices when a price source is set up.

  hotels.py manali                        what is within 8 km
  hotels.py manali --radius 3 --limit 50  closer in, longer list
  hotels.py manali --checkin 2027-01-10 --checkout 2027-01-12 --adults 2
  hotels.py manali --refresh              ignore the cache and download again

Locations (c) OpenStreetMap contributors (ODbL). Prices need LITEAPI_KEY in .env, see RESEARCH.md.
"""
import argparse
import json
import math
import os
import re
import sys
import threading
import time
from datetime import date, datetime, timedelta, timezone
from pathlib import Path

import requests

HERE = Path(__file__).parent
DATA = HERE.parent / "places"  # shared by every part of the planner
ENV = HERE.parent / ".env"
CACHE = HERE / "cache"
IST = timezone(timedelta(hours=5, minutes=30))
LOCK = threading.Lock()
quiet_until_price = 0
quiet_until = 0  # after a failed request, leave the service alone until then

OVERPASS = "https://overpass-api.de/api/interpreter"
AGENT = {"User-Agent": "trip-planner/0.1 (personal, non-commercial)"}
CREDIT = "Locations (c) OpenStreetMap contributors (ODbL)."
SQUARE = 0.25  # degrees, about 25 km
SQUARES_PER_CALL = 4  # small questions, so that less is lost when the service is busy and one fails
MAX_VIEW_SQUARES = 16
LOCATION_DAYS = 30
OVERPASS_PER_DAY = 100
VERSION = 1  # raise this when read_element or FILTERS changes

KINDS = {"hotel": "hotel", "motel": "hotel", "guest_house": "guest house", "hostel": "hostel",
         "chalet": "cottage", "apartment": "apartment", "camp_site": "camp", "caravan_site": "camp",
         "alpine_hut": "mountain hut", "wilderness_hut": "mountain hut"}
FILTERS = [f'[tourism~"^({"|".join(KINDS)})$"]', "[leisure=resort]"]

LITEAPI = "https://api.liteapi.travel/v3.0/hotels/rates"
KEY_NAME = "LITEAPI_KEY"
PRICE_SOURCE = "LiteAPI (Nuitee Connect)"
CURRENCY = "INR"
PRICE_HOURS = 3
OLD_PRICE_HOURS = 24  # older prices are deleted, the terms do not allow keeping a database
PRICE_CALLS_PER_DAY = 40
MAX_PRICE_SQUARES = 4
MAX_PRICED = 500  # hotels per request
NOT_LINKED = ("This entry comes from OpenStreetMap, which has no prices. The price source does not allow its "
              "prices to be matched to other maps, so its hotels are listed separately.")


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
    """One OpenStreetMap object as a place to stay, or None."""
    tags, (lat, lon) = element.get("tags", {}), position(element)
    kind = KINDS.get(tags.get("tourism")) or ("resort" if tags.get("leisure") == "resort" else None)
    if lat is None or lon is None or not kind or tags.get("access") in ("private", "no"):
        return None
    name = first(tags, "name:en", "name", "brand")
    if kind == "guest house" and (tags.get("guest_house") == "homestay"
                                  or re.search(r"home ?stay", name or "", re.IGNORECASE)):
        kind = "homestay"
    return {"id": f"osm/{element['type']}/{element['id']}", "name": name, "kind": kind, "lat": lat, "lon": lon,
            "phone": first(tags, "phone", "contact:phone", "mobile", "contact:mobile"),
            "website": web_link(first(tags, "website", "contact:website", "url")),
            "source": "OpenStreetMap"}


# ---------- prices ----------

def get_key():
    if os.environ.get(KEY_NAME, "").strip():
        return os.environ[KEY_NAME].strip()
    try:
        lines = ENV.read_text(encoding="utf-8-sig").splitlines()
    except OSError:
        return None
    for line in lines:
        name, _, value = line.partition("=")
        if name.strip() == KEY_NAME:
            return value.strip().strip("\"'") or None
    return None


def stay_dates(checkin, checkout):
    """Fill in and check the dates. The default is one night from tomorrow."""
    today = datetime.now(IST).date()
    start = date.fromisoformat(checkin) if checkin else today + timedelta(days=1)
    end = date.fromisoformat(checkout) if checkout else start + timedelta(days=1)
    if start < today:
        raise ValueError("check-in is in the past")
    if not 1 <= (end - start).days <= 30:
        raise ValueError("check-out must be 1 to 30 nights after check-in")
    return start.isoformat(), end.isoformat()


def number(value):
    return (isinstance(value, (int, float)) and not isinstance(value, bool)
            and math.isfinite(value) and value > 0)


def cheapest(entry):
    """The lowest offer in one hotel's answer: (amount, currency, room, meals, extra to pay there)."""
    best = None
    for offer in entry.get("roomTypes") or []:
        rates = offer.get("rates") or []
        totals = [(r.get("retailRate") or {}).get("total") or [] for r in rates]
        if not rates or not all(t and number(t[0].get("amount")) and t[0].get("currency") for t in totals):
            continue
        if len({t[0]["currency"] for t in totals}) != 1:
            continue
        amount = sum(t[0]["amount"] for t in totals)
        if best is None or amount < best[0]:
            extra = [{"what": fee.get("description"), "amount": fee.get("amount"), "currency": fee.get("currency")}
                     for r in rates for fee in (r.get("retailRate") or {}).get("taxesAndFees") or []
                     if fee.get("included") is False]
            best = (amount, totals[0][0]["currency"], rates[0].get("name"), rates[0].get("boardName"), extra)
    return best


def read_prices(body, checkin, checkout, adults, fetched_at):
    """Turn LiteAPI's answer into hotels that each carry a real, dated price."""
    details = {h.get("id"): h for h in body.get("hotels") or []}
    nights = (date.fromisoformat(checkout) - date.fromisoformat(checkin)).days
    result = []
    for entry in body.get("data") or []:
        hotel, offer = details.get(entry.get("hotelId")), cheapest(entry)
        if not hotel or not offer or not all(
                isinstance(hotel.get(k), (int, float)) for k in ("latitude", "longitude")):
            continue
        amount, currency, room, meals, extra = offer
        result.append({
            "id": f"liteapi/{hotel['id']}", "name": hotel.get("name"), "kind": "hotel",
            "lat": hotel["latitude"], "lon": hotel["longitude"], "phone": None, "website": None,
            "source": PRICE_SOURCE,
            "price": {"amount": round(amount, 2), "per_night": round(amount / nights, 2), "currency": currency,
                      "source": PRICE_SOURCE, "checkin": checkin, "checkout": checkout, "nights": nights,
                      "adults": adults, "room": room, "meals": meals, "extra_at_hotel": extra,
                      "fetched_at": iso(fetched_at), "stale": False}})
    return result


def ask_liteapi(key, square, checkin, checkout, adults):
    west, south, east, north = square_box(square)
    lat, lon = (south + north) / 2, (west + east) / 2
    count_call("liteapi", PRICE_CALLS_PER_DAY)
    reply = requests.post(LITEAPI, headers={**AGENT, "X-API-Key": key}, timeout=40, json={
        "latitude": lat, "longitude": lon, "radius": math.ceil(1000 * max(
            km_between(lat, lon, south, west), km_between(lat, lon, north, west))),
        "checkin": checkin, "checkout": checkout, "currency": CURRENCY, "guestNationality": "IN",
        "occupancies": [{"adults": adults}], "maxRatesPerHotel": 1, "limit": MAX_PRICED,
        "includeHotelData": True, "timeout": 12})
    if reply.status_code == 204:
        return {"data": []}
    body = reply.json() if reply.content else {}
    if (body.get("error") or {}).get("code") == 2001:  # "no availability found"
        return {"data": []}
    reply.raise_for_status()
    if not isinstance(body.get("data"), list):
        raise ValueError("LiteAPI sent an answer without prices")
    return body


def delete_old_prices():
    for path in (CACHE / "prices").glob("*.json"):
        try:
            if time.time() - path.stat().st_mtime > OLD_PRICE_HOURS * 3600:
                path.unlink()
        except OSError:
            pass


def get_prices(squares, checkin, checkout, adults, refresh=False):
    """Return (hotels with prices, {available, reason, ...})."""
    global quiet_until_price
    info = {"available": False, "reason": None, "source": PRICE_SOURCE, "checkin": checkin,
            "checkout": checkout, "adults": adults}
    delete_old_prices()
    key = get_key()
    if not key:
        info["reason"] = f"No price source is set up. Add {KEY_NAME} to .env, see hotels/RESEARCH.md."
        return [], info
    if key.startswith("sand_"):
        info["reason"] = f"{KEY_NAME} is a sandbox (test) key, so its prices are not shown. Use the production key."
        return [], info
    if len(squares) > MAX_PRICE_SQUARES:
        info["reason"] = "Zoom in to see prices."
        return [], info

    hotels, problems = [], []
    for square in sorted(squares):
        path = CACHE / "prices" / f"{square[0]}_{square[1]}_{checkin}_{checkout}_{adults}.json"
        with LOCK:
            saved = read_json(path)
            if not isinstance(saved, dict) or not isinstance(saved.get("hotels"), list):
                saved = None
            if refresh or not saved or time.time() - saved["fetched_at"] > PRICE_HOURS * 3600:
                try:
                    if time.time() < quiet_until_price:
                        raise Busy
                    now = time.time()
                    body = ask_liteapi(key, square, checkin, checkout, adults)
                    if body.get("sandbox"):
                        info["reason"] = "The price source answered with test data, so no prices are shown."
                        return [], info
                    if len(body["data"]) >= MAX_PRICED:
                        problems.append("There are more priced hotels here than one request can return.")
                    west, south, east, north = square_box(square)
                    fresh = [h for h in read_prices(body, checkin, checkout, adults, now)
                             if west <= h["lon"] < east and south <= h["lat"] < north]
                    saved = {"fetched_at": now, "hotels": fresh}
                    write_json(path, saved)
                except BudgetReached:
                    problems.append("Today's limit of price requests is used up.")
                except Busy:
                    problems.append("The price source failed a moment ago, so it was not asked again yet.")
                except requests.HTTPError as error:
                    quiet_until_price = time.time() + 60
                    code = error.response.status_code
                    problems.append("The price source refused the key." if code in (401, 403)
                                    else f"The price source answered with error {code}.")
                except (requests.RequestException, ValueError, KeyError, TypeError, AttributeError) as error:
                    quiet_until_price = time.time() + 60
                    problems.append(f"Could not get prices ({type(error).__name__}).")
            if saved and time.time() - saved["fetched_at"] <= OLD_PRICE_HOURS * 3600:
                old = time.time() - saved["fetched_at"] > PRICE_HOURS * 3600
                hotels += [{**h, "price": {**h["price"], "stale": old}} for h in saved["hotels"]]
    info["available"] = bool(hotels)
    if problems:
        info["reason"] = " ".join(dict.fromkeys(problems))
    elif not hotels:
        info["reason"] = "The price source has no rooms here for these dates."
    if any(h["price"]["stale"] for h in hotels):
        info["reason"] = f"{info['reason'] or ''} Showing OLD prices.".strip()
    return hotels, info


# ---------- what the map calls ----------

def collect(squares, keep, checkin, checkout, adults, prices, refresh):
    checkin, checkout = stay_dates(checkin, checkout)
    saved, messages = get_squares(squares, refresh)
    if prices:
        priced, info = get_prices(squares, checkin, checkout, adults, refresh)
    else:
        priced, info = [], {"available": False, "reason": "Prices were not asked for."}
    reason = NOT_LINKED if info["available"] else info["reason"]
    hotels = [{**item, "price": None, "price_reason": reason}
              for square in saved.values() for item in square["items"] if keep(item)]
    hotels += [{**h, "price_reason": None} for h in priced if keep(h)]
    if info["available"] and not any(h["price"] for h in hotels):  # priced hotels nearby, none in range
        info = {**info, "available": False, "reason": "The price source has no rooms here for these dates."}
        hotels = [{**h, "price_reason": info["reason"]} for h in hotels]
    return hotels, {"prices": info, "messages": messages, **summary(squares, saved)}


def for_place(place_id, radius_km=8, checkin=None, checkout=None, adults=2, prices=True, refresh=False):
    """Places to stay near a place, nearest first. Dates are YYYY-MM-DD, by default tomorrow night."""
    if not 0 < radius_km <= 50:
        raise ValueError("the radius must be between 0 and 50 km")
    place = find_place(place_id, load_places())
    lat, lon = place["lat"], place["lon"]
    hotels, rest = collect(squares_in(*box_around(lat, lon, radius_km)),
                           lambda h: km_between(lat, lon, h["lat"], h["lon"]) <= radius_km,
                           checkin, checkout, adults, prices, refresh)
    for h in hotels:
        h["distance_km"] = round(km_between(lat, lon, h["lat"], h["lon"]), 2)
    hotels.sort(key=lambda h: (h["distance_km"], h["id"]))
    return {"place": place["id"], "name": place["name"], "radius_km": radius_km, "hotels": hotels, **rest}


def in_view(west, south, east, north, checkin=None, checkout=None, adults=2, prices=True, refresh=False):
    """Places to stay inside a map view. Asks you to zoom in when the view is too wide."""
    check_box(west, south, east, north)
    view = {"view": [west, south, east, north], "hotels": []}
    squares = squares_in(west, south, east, north)
    if len(squares) > MAX_VIEW_SQUARES:
        return {**view, "prices": {"available": False, "reason": "Zoom in to see prices."},
                "messages": ["Zoom in to see places to stay."], "complete": False, "fetched_at": None,
                "stale": False, "credit": CREDIT}
    hotels, rest = collect(squares, lambda h: west <= h["lon"] <= east and south <= h["lat"] <= north,
                           checkin, checkout, adults, prices, refresh)
    hotels = [{**h, "distance_km": None} for h in hotels]
    hotels.sort(key=lambda h: (h["name"] or "~", h["id"]))
    return {**view, "hotels": hotels, **rest}


# ---------- printing ----------

def price_text(price):
    if not price:
        return ""
    text = f"{price['currency']} {price['per_night']:,.0f} a night"
    if price["extra_at_hotel"]:
        text += " + extra to pay there"
    return text + (" (OLD)" if price["stale"] else "")


def main():
    parser = argparse.ArgumentParser(description="Places to stay near a place.")
    parser.add_argument("place")
    parser.add_argument("--radius", type=float, default=8, help="km in a straight line (default 8)")
    parser.add_argument("--checkin", help="YYYY-MM-DD, default tomorrow")
    parser.add_argument("--checkout", help="YYYY-MM-DD, default one night later")
    parser.add_argument("--adults", type=int, choices=range(1, 7), default=2)
    parser.add_argument("--limit", type=int, default=25, help="how many to print (default 25)")
    parser.add_argument("--json", action="store_true", help="print everything as JSON")
    parser.add_argument("--refresh", action="store_true", help="download again even if the cache is fresh")
    args = parser.parse_args()
    sys.stdout.reconfigure(encoding="utf-8")
    try:
        found = for_place(args.place, args.radius, args.checkin, args.checkout, args.adults, refresh=args.refresh)
    except ValueError as error:
        parser.error(str(error))
    if args.json:
        print(json.dumps(found, ensure_ascii=False, indent=1))
        return
    print("\n".join(found["messages"]))
    hotels, prices = found["hotels"], found["prices"]
    print(f"\n{found['name']}: {len(hotels)} places to stay within {args.radius:g} km")
    for h in hotels[:args.limit]:
        contact = h["phone"] or h["website"] or ""
        print(f"  {h['distance_km']:5.1f} km  {h['kind']:<12}  {h['name'] or '(no name on the map)':<40.40}  "
              f"{price_text(h['price']) or contact}")
    if len(hotels) > args.limit:
        print(f"  ... and {len(hotels) - args.limit} more, use --limit")
    if prices["available"]:
        print(f"\nPrices: {prices['source']}, {prices['checkin']} to {prices['checkout']}, {prices['adults']} adults, "
              f"fetched {min(h['price']['fetched_at'] for h in hotels if h['price'])}. {prices['reason'] or ''}")
    else:
        print(f"\nPrices: none. {prices['reason']}")
    print(f"Distances are in a straight line. {found['credit']}")


if __name__ == "__main__":
    main()
