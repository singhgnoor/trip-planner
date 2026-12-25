"""Puts the forecast, the places and the roads together for the map."""
import threading

import snow

NEARBY_MINUTES = 4 * 60  # same limit as "snow.py --from"
weather_lock = threading.Lock()  # two open tabs must not download the same forecast twice


def daily_forecast(entry):
    """One dictionary per day, from today onwards."""
    daily, today = entry["daily"], snow.today_ist().isoformat()
    names = {"snow": "snowfall_sum", "high": "temperature_2m_max", "low": "temperature_2m_min",
             "code": "weather_code", "chance": "precipitation_probability_max", "gust": "wind_gusts_10m_max"}
    return [{"date": day, **{short: daily[field][i] for short, field in names.items()}}
            for i, day in enumerate(daily["time"]) if day >= today]


def is_closed(rules):
    return any(r["status"] == "closed" for r in rules)


def nearby(roads, start):
    """Places a short drive from start, nearest first, marked if they are further along the road."""
    ahead = roads.ahead(start)
    found = [{"id": i, "minutes": minutes, "ahead": i in ahead, "access": snow.access_label(rules),
              "closed": is_closed(rules)}
             for i, (minutes, rules) in roads.reach(start).items() if i != start and minutes <= NEARBY_MINUTES]
    return sorted(found, key=lambda p: p["minutes"])


def load_roads():
    places, config = snow.load_places(), snow.load_json(snow.HERE / "config.json")
    return places, config, snow.Roads(snow.today_ist().month, places, config["mountain_max_kmh"])


def map_data(home=None):
    """Everything the page needs at the start: places with their snow, and the roads between them."""
    places, config, roads = load_roads()
    home = (home or config["home"]).lower().replace(" ", "_")
    if home not in places:
        raise ValueError(f"The home town '{home}' is not in places/locations.jsonl.")
    with weather_lock:
        forecasts, messages = snow.get_forecasts(places, config)
    print("\n".join(messages), flush=True)

    reach, result = roads.reach(home), []
    for i, place in places.items():
        minutes, rules = reach.get(i, (None, []))
        result.append({
            **{k: place[k] for k in ("id", "name", "state", "lat", "lon", "elevation_m", "type")},
            "minutes": minutes,
            "closed": is_closed(rules),
            "access": snow.access_label(rules),
            # None means there is no forecast, which is not the same as no snow
            "snow": snow.snowy_days(forecasts[i], 0.1) if i in forecasts else None,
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


def drive(road_stops, start, end):
    """The quickest drive between two places, with the time and distance to every place on the way."""
    places, _, roads = load_roads()
    if start == end:
        raise ValueError("Choose two different places.")
    path = road_stops.find_road(start, end, places)
    if not path:
        raise ValueError(f"No road is saved between {places[start]['name']} and {places[end]['name']}.")
    stops, keys, minutes, km = [{"id": start, "km": 0, "minutes": 0, "access": "", "closed": False}], [], 0, 0
    for here, there, leg, backwards, rule in path:
        minutes += min(m for place, m, _ in roads.links[here] if place == there)
        km += leg["km"]
        rules = [rule] if rule else []
        stops.append({"id": there, "km": round(km), "minutes": minutes,
                      "access": snow.access_label(rules), "closed": is_closed(rules)})
        keys.append(f"{there}>{here}" if backwards else f"{here}>{there}")
    return {"km": round(km), "minutes": minutes, "stops": stops, "keys": keys}
