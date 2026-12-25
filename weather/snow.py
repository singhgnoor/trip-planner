"""Where is it going to snow, and how far is it?

  snow.py                          every place with snow coming, by highway
  snow.py --from shimla            what is ahead of Shimla, or a short detour away
  snow.py --max-hours 12           only places within 12 hours of home
  snow.py --refresh                ignore the cache and download again

Weather data by Open-Meteo.com (CC BY 4.0).
"""
import argparse
import heapq
import json
import os
import time
from datetime import date, datetime, timedelta, timezone
from pathlib import Path

import requests

HERE = Path(__file__).parent
DATA = HERE.parent / "places"  # shared by every part of the planner
CACHE = HERE / "cache" / "forecast.json"
API = "https://api.open-meteo.com/v1/forecast"
BATCH = 50  # places per request
FIELDS = ["snowfall_sum", "weather_code", "temperature_2m_max", "temperature_2m_min",
          "precipitation_sum", "precipitation_probability_max", "wind_gusts_10m_max"]
IST = timezone(timedelta(hours=5, minutes=30))


# ---------- loading ----------

def load_json(path):
    return json.loads(path.read_text(encoding="utf-8"))


def load_places():
    lines = (DATA / "locations.jsonl").read_text(encoding="utf-8").splitlines()
    return {p["id"]: p for p in (json.loads(line) for line in lines if line.strip())}


def today_ist():
    return datetime.now(IST).date()


# ---------- weather, cached on disk ----------

def load_cache():
    try:
        cache = load_json(CACHE)
        if isinstance(cache.get("places"), dict) and isinstance(cache.get("calls"), dict):
            return cache
    except (OSError, ValueError, AttributeError):
        pass
    return {"places": {}, "calls": {}}


def save_cache(cache):
    CACHE.parent.mkdir(exist_ok=True)
    temp = CACHE.with_suffix(".tmp")
    temp.write_text(json.dumps(cache), encoding="utf-8")
    os.replace(temp, CACHE)  # swap in one go, so a crash cannot leave half a file


def signature(place, days):
    """Changes when the question changes, which makes the old answer unusable."""
    return [place["lat"], place["lon"], place["elevation_m"], days, FIELDS]


def download(places, days):
    reply = requests.get(API, timeout=60, params={
        "latitude": ",".join(str(p["lat"]) for p in places),
        "longitude": ",".join(str(p["lon"]) for p in places),
        "elevation": ",".join(str(p["elevation_m"]) for p in places),
        "daily": ",".join(FIELDS),
        "timezone": "Asia/Kolkata",
        "forecast_days": days,
    })
    reply.raise_for_status()
    body = reply.json()
    results = body if isinstance(body, list) else [body]  # one place comes back bare
    if len(results) != len(places):
        raise ValueError("Open-Meteo returned the wrong number of places")
    return [r["daily"] for r in results]


def get_forecasts(places, config, refresh=False):
    """Return ({place id: {fetched_at, daily}}, messages). Only downloads what is out of date."""
    cache, messages = load_cache(), []
    days, max_age = config["forecast_days"], config["cache_hours"] * 3600
    now, today = time.time(), today_ist().isoformat()

    def usable(p):
        entry = cache["places"].get(p["id"])
        return entry is not None and entry["signature"] == signature(p, days)

    needed = [p for p in places.values()
              if refresh or not usable(p) or now - cache["places"][p["id"]]["fetched_at"] > max_age]
    downloaded = 0
    for i in range(0, len(needed), BATCH):
        batch = needed[i:i + BATCH]
        # Count every place as a call, plus extra beyond 14 days, to stay on the safe side.
        cost = len(batch) * max(1, days / 14)
        used = cache["calls"].get(today, 0)
        if used + cost > config["max_api_calls_per_day"]:
            messages.append("Daily API budget reached, using saved data.")
            break
        cache["calls"] = {today: round(used + cost, 1)}
        try:
            for place, daily in zip(batch, download(batch, days)):
                cache["places"][place["id"]] = {
                    "fetched_at": now, "signature": signature(place, days), "daily": daily}
            downloaded += len(batch)
        except (requests.RequestException, ValueError, KeyError) as error:
            messages.append(f"Could not reach Open-Meteo ({type(error).__name__}), using saved data.")
            break
    if needed:
        save_cache(cache)

    result = {p["id"]: cache["places"][p["id"]] for p in places.values() if usable(p)}
    messages.append(f"Weather: {downloaded} places downloaded, {len(result) - downloaded} from cache. "
                    f"API calls today: about {cache['calls'].get(today, 0):.0f} "
                    f"of {config['max_api_calls_per_day']} allowed.")
    if result:
        age = (now - min(e["fetched_at"] for e in result.values())) / 3600
        if age * 3600 > max_age:
            messages.append(f"WARNING: some of this forecast is {age:.0f} hours old.")
    if len(result) < len(places):
        messages.append(f"WARNING: no forecast for {len(places) - len(result)} places.")
    return result, messages


def snowy_days(entry, min_cm):
    """[(date, cm)] from today onwards. Matched by date because a cache can cross midnight."""
    today = today_ist().isoformat()
    daily = entry["daily"]
    return [(d, cm) for d, cm in zip(daily["time"], daily["snowfall_sum"])
            if d >= today and cm is not None and cm >= min_cm]


# ---------- roads ----------

class Roads:
    def __init__(self, month, places, mountain_kmh):
        info = load_json(DATA / "routes.json")
        self.routes = info["routes"]
        self.legs = load_json(DATA / "roads.json")
        self.access = {(a["from"], a["to"]): a for a in info["winter_access"] if month in a["months"]}
        self.links, self.onward = {}, {}
        for route in self.routes:
            for a, b in zip(route["stops"], route["stops"][1:]):
                leg = self.legs[f"{a}>{b}"]
                minutes = leg["minutes"]
                # Hub cities such as Dehradun sit high but are reached by fast plains roads.
                if any(places[p]["elevation_m"] >= 500 and places[p]["type"] != "hub" for p in (a, b)):
                    # The routing service is too optimistic on hill roads, so cap the average speed.
                    minutes = max(minutes, round(leg["km"] / mountain_kmh * 60))
                rule = self.access.get((a, b))
                self.links.setdefault(a, []).append((b, minutes, rule))
                self.links.setdefault(b, []).append((a, minutes, rule))
                self.onward.setdefault(a, []).append(b)

    def reach(self, start):
        """Quickest drive from start to everywhere: {id: (minutes, [access rules on the way])}.

        Seasonally closed roads are used only when there is no open way round.
        """
        best, queue = {}, [((0, 0), start, [])]
        while queue:
            (closed, minutes), here, rules = heapq.heappop(queue)
            if here in best:
                continue
            best[here] = (minutes, rules)
            for there, extra, rule in self.links.get(here, []):
                if there not in best:
                    shut = closed + (rule is not None and rule["status"] == "closed")
                    # The place id breaks ties, so the rules lists are never compared.
                    heapq.heappush(queue, ((shut, minutes + extra), there, rules + [rule] if rule else rules))
        return best

    def ahead(self, start):
        """Everything further along the road from start, side roads included."""
        found, todo = set(), [start]
        while todo:
            for there in self.onward.get(todo.pop(), []):
                if there not in found:
                    found.add(there)
                    todo.append(there)
        return found


def access_label(rules):
    closed = [r for r in rules if r["status"] == "closed"]
    if closed:
        return "ROAD USUALLY CLOSED: " + closed[0]["note"]
    return "check road: " + rules[-1]["note"] if rules else ""


# ---------- printing ----------

def hours(minutes):
    return f"{minutes // 60}h{minutes % 60:02d}"


def snow_text(days):
    if not days:
        return "-"
    return ", ".join(f"{date.fromisoformat(d):%d %b} {cm:.0f}cm" for d, cm in days)


def print_place(place, minutes, days, note=""):
    time_text = hours(minutes) if minutes is not None else "  -"
    print(f"  {time_text:>6}  {place['name']:<20} {place['elevation_m']:>5}m  {snow_text(days)}"
          + (f"  [{note}]" if note else ""))


def main():
    parser = argparse.ArgumentParser(description="Find snowfall along Indian mountain highways.")
    parser.add_argument("--from", dest="start", metavar="PLACE", help="show what is ahead of and near a place")
    parser.add_argument("--max-hours", type=float, help="limit driving time (from home, or from --from; default 4 there)")
    parser.add_argument("--min-cm", type=float, default=1, help="ignore days with less snow than this (default 1)")
    parser.add_argument("--refresh", action="store_true", help="download again even if the cache is fresh")
    args = parser.parse_args()

    places, config = load_places(), load_json(HERE / "config.json")
    start = (args.start or config["home"]).lower().replace(" ", "_")
    if start not in places:
        parser.error(f"unknown place '{start}'. Choose from: {', '.join(sorted(places))}")

    forecasts, messages = get_forecasts(places, config, args.refresh)
    print("\n".join(messages))
    roads = Roads(today_ist().month, places, config["mountain_max_kmh"])
    reach = roads.reach(start)
    snow = {i: snowy_days(e, args.min_cm) for i, e in forecasts.items()}

    if args.start:
        limit = (4 if args.max_hours is None else args.max_hours) * 60
        ahead = roads.ahead(start)
        near = sorted((m, i) for i, (m, _) in reach.items() if i != start and m <= limit)
        print(f"\n{places[start]['name']}: {snow_text(snow.get(start, []))}")
        for title, wanted in (("AHEAD (drive on)", True), ("OTHER DIRECTIONS", False)):
            print(f"\n{title}")
            for minutes, i in near:
                if (i in ahead) == wanted:
                    print_place(places[i], minutes, snow.get(i, []), access_label(reach[i][1]))
    else:
        print(f"\nDrive times are from {places[start]['name']}.")
        limit = args.max_hours * 60 if args.max_hours is not None else None
        for route in roads.routes:
            rows = []
            for i in route["stops"]:
                minutes, rules = reach.get(i, (None, []))
                if snow.get(i) and (limit is None or (minutes is not None and minutes <= limit)):
                    rows.append((places[i], minutes, snow[i], access_label(rules)))
            if rows:
                print(f"\n{route['name']}")
                for row in rows:
                    print_place(*row)
    print("\nDrive times are estimates without snow, traffic or stops. Check road status before leaving.")
    print("Weather data by Open-Meteo.com (CC BY 4.0). Roads (c) OpenStreetMap contributors, via OSRM.")


if __name__ == "__main__":
    main()
