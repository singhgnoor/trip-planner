"""Recent news for a place, with the headlines that matter to a traveller first.

  news.py shimla             recent headlines, wider area if the place has few
  news.py chitkul --sample   made-up sample data, needs no key and no network
  news.py shimla --refresh   ignore the cache and download again

News by GNews (gnews.io). District names (c) OpenStreetMap contributors, via Nominatim.
"""
import argparse
import json
import os
import re
import sys
import threading
import time
from datetime import datetime, timezone
from pathlib import Path

import requests

HERE = Path(__file__).parent
PLACES = HERE.parent / "places" / "locations.jsonl"
CACHE = HERE / "cache" / "news.json"
SAMPLES = HERE / "samples" / "articles.json"
GNEWS = "https://gnews.io/api/v4/search"
NOMINATIM = "https://nominatim.openstreetmap.org/reverse"
CREDIT = ("News by GNews (gnews.io). Free plan: 12 hours behind, last 30 days. "
          "District names (c) OpenStreetMap contributors.")
AGENT = {"User-Agent": "trip-planner/0.1 (personal, non-commercial)"}
LOCK = threading.Lock()  # one request at a time: the free plan allows one per second

QUERY_TOPICS = ("(snow OR snowfall OR landslide OR avalanche OR road OR highway OR flood"
                " OR weather OR tourists OR festival)")
# Shown in this order. Stems, so "road" also finds "roads".
TOPICS = {
    "road": r"\b(road|highway|traffic|tunnel|pass|bro)s?\b.*\b(clos|block|shut|reopen|open|restor|stuck|strand|suspend|jam)"
            r"|\b(clos|block|shut|reopen|open|restor|stuck|strand|suspend)\w*\b.*\b(road|highway|traffic|tunnel|pass)s?\b",
    "landslide": r"\b(landslide|landslip|mudslide|avalanche|cloudburst|flash flood|flood)",
    "snow": r"\b(snow|blizzard|cold wave|icy)",
    "weather": r"\b(weather|rain|orange alert|yellow alert|red alert|imd)",
    "festival": r"\b(festival|carnival|fair|mela|dussehra|celebrat)",
    "travel": r"\b(touris|travel|trek|hotel|ski)",
}
# Only used to spot a namesake. Plains neighbours are left out: their people are the tourists.
OTHER_REGIONS = ["Himachal", "Uttarakhand", "Garhwal", "Kashmir", "Ladakh", "Sikkim", "Arunachal", "Bengal",
                 "Assam", "Uttar Pradesh", "Madhya Pradesh", "Chhattisgarh", "Rajasthan", "Bihar", "Jharkhand",
                 "Odisha", "Gujarat", "Maharashtra", "Karnataka", "Kerala", "Tamil Nadu", "Telangana",
                 "Andhra", "Goa", "Nepal", "Pakistan", "Bangladesh"]


# ---------- loading ----------

def load_json(path):
    return json.loads(path.read_text(encoding="utf-8"))


def load_places():
    lines = PLACES.read_text(encoding="utf-8").splitlines()
    return {p["id"]: p for p in (json.loads(line) for line in lines if line.strip())}


def load_key():
    """GNEWS_KEY from the environment, else from .env at the top of the project."""
    if os.environ.get("GNEWS_KEY"):
        return os.environ["GNEWS_KEY"]
    try:
        lines = (HERE.parent / ".env").read_text(encoding="utf-8-sig").splitlines()
    except OSError:
        return None
    for line in lines:
        name, _, value = line.partition("=")
        if name.strip() == "GNEWS_KEY":
            return value.strip().strip("\"'") or None
    return None


# ---------- cache ----------

def load_cache():
    try:
        cache = load_json(CACHE)
        if all(isinstance(cache.get(k), dict) for k in ("areas", "districts", "calls")):
            return cache
    except (OSError, ValueError, AttributeError):
        pass
    return {"areas": {}, "districts": {}, "calls": {}}


def save_cache(cache):
    CACHE.parent.mkdir(exist_ok=True)
    temp = CACHE.with_suffix(".tmp")
    temp.write_text(json.dumps(cache, ensure_ascii=False), encoding="utf-8")
    os.replace(temp, CACHE)  # swap in one go, so a crash cannot leave half a file


# ---------- downloads ----------

def download_district(place):
    reply = requests.get(NOMINATIM, headers=AGENT, timeout=20, params={
        "lat": place["lat"], "lon": place["lon"], "zoom": 10, "format": "jsonv2", "accept-language": "en"})
    reply.raise_for_status()
    name = reply.json().get("address", {}).get("state_district", "")
    return re.sub(r"\s+district$", "", name, flags=re.I)


def download_news(query, key):
    # The key goes in a header, so it can never show up in a URL or an error message.
    reply = requests.get(GNEWS, headers={**AGENT, "X-Api-Key": key}, timeout=20, params={
        "q": query, "lang": "en", "country": "in", "max": 10, "sortby": "publishedAt"})
    reply.raise_for_status()
    return [{"title": a["title"], "description": a.get("description") or "", "content": a.get("content") or "",
             "source": a["source"]["name"], "date": a["publishedAt"], "link": a["url"]}
            for a in reply.json()["articles"]]


# ---------- where to look ----------

def names_in(text):
    """'Lahaul and Spiti' -> ['Lahaul', 'Spiti'];  'Himachal Pradesh' -> ['Himachal']."""
    parts = re.split(r"\s+(?:and|&)\s+", text)
    return [p.removesuffix(" Pradesh") if p.startswith(("Himachal", "Arunachal")) else p for p in parts if p]


def base_name(place):
    return re.sub(r"\s*\(.*?\)", "", place["name"])


def areas_for(place, district, places, config):
    """The place, its district and its state: smallest first, without repeats."""
    name, state = base_name(place), names_in(place["state"])
    districts = [d for d in names_in(district or "") if d not in state]
    region = districts + state
    # Short names are often also words or surnames (Bir, Aut, Tabo), so ask for proof of the region.
    shared = sum(base_name(p) == name for p in places.values()) > 1
    vague = shared or len(name) <= 5 or name.lower() in config["ambiguous_names"]
    proof = [r for r in region if r != name]
    areas = [{"level": "place", "area": name, "names": [name], "proof": proof if vague else []}]
    if districts and name not in districts:
        areas.append({"level": "district", "area": district, "names": districts, "proof": []})
    if name not in state:
        areas.append({"level": "state", "area": place["state"], "names": state, "proof": []})
    for area in areas:
        area["key"] = f"{area['level']}:{place['state']}:{area['area']}"  # names the samples
        area["region"] = region
    return areas


def query_for(area):
    def any_of(names):
        quoted = [f'"{n}"' for n in names]
        return quoted[0] if len(quoted) == 1 else f"({' OR '.join(quoted)})"
    parts = [any_of(area["names"])] + ([any_of(area["proof"])] if area["proof"] else []) + [QUERY_TOPICS]
    return " AND ".join(parts)


# ---------- sorting the news ----------

def mentions(text, names):
    # Capitals count: "Mandi" is a town, "mandi" is any market. Reports often open with "MANDI, Dec 24:".
    return any(re.search(rf"\b({re.escape(n)}|{re.escape(n.upper())})\b", text) for n in names)


def about_area(article, area):
    text = " ".join((article["title"], article["description"], article["content"]))
    if not mentions(text, area["names"]):
        return False
    if mentions(text, [r for r in area["region"] if r != area["area"]]):
        return True
    if area["proof"]:
        return False
    return not mentions(text, [r for r in OTHER_REGIONS if r not in area["region"]])


def topics_of(article):
    text = f"{article['title']}. {article['description']}".lower()
    return [topic for topic, pattern in TOPICS.items() if re.search(pattern, text)]


def pick(articles, area):
    """Only what is about this area, labelled, without reprints of the same headline."""
    kept, seen = [], set()
    for a in articles:
        title = re.sub(r"\W+", "", a["title"].lower())
        if title not in seen and about_area(a, area):
            seen.add(title)
            kept.append({"title": a["title"], "source": a["source"], "date": a["date"], "link": a["link"],
                         "description": a["description"], "topics": topics_of(a),
                         "level": area["level"], "area": area["area"]})
    return kept


def in_order(articles):
    """Roads and landslides first, then snow, other traveller topics and the rest. Newest first in each."""
    def rank(a):
        if not a["topics"] or re.search(r"\b(viral|video|reels?|watch)\b", a["title"], re.I):
            return 3  # a clip of someone blocking a road is not road news
        return 0 if {"road", "landslide"} & set(a["topics"]) else 1 if "snow" in a["topics"] else 2
    return sorted(sorted(articles, key=lambda a: a["date"], reverse=True), key=rank)


# ---------- the answer ----------

def find_district(place, cache):
    """Asked once per place and kept: districts do not move."""
    where = [place["lat"], place["lon"]]
    entry = cache["districts"].get(place["id"])
    if entry and entry["where"] == where:
        return entry["name"]
    try:
        name = download_district(place)
    except (requests.RequestException, ValueError):
        return None  # carry on with place and state, try again next time
    cache["districts"][place["id"]] = {"where": where, "name": name}
    save_cache(cache)
    return name


def get_area(area, cache, config, key, refresh, problem):
    """Return (cache entry or None, problem or None). Only downloads what is out of date."""
    query, now = query_for(area), time.time()
    entry = cache["areas"].get(query)  # kept by question, so neighbours share their district and state
    if entry and not refresh and now - entry["fetched_at"] <= config["cache_hours"] * 3600:
        return entry, None
    if problem:  # the last request failed, so do not wait for another one to
        return entry, problem
    if not key:
        return entry, "No GNEWS_KEY in .env, so no news could be downloaded."
    today = datetime.now(timezone.utc).date().isoformat()  # GNews resets at midnight UTC
    used = cache["calls"].get(today, 0)
    if used >= config["max_api_calls_per_day"]:
        return entry, "Daily news budget reached."
    cache["calls"] = {today: used + 1}
    save_cache(cache)  # count it first: a failed call may still use up quota
    try:
        articles = download_news(query, key)
    except requests.HTTPError as error:
        reason = {401: "key not accepted", 403: "quota used up or email not verified",
                  429: "too many requests"}.get(error.response.status_code, f"error {error.response.status_code}")
        return entry, f"GNews refused: {reason}."
    except (requests.RequestException, ValueError, KeyError, TypeError) as error:
        return entry, f"Could not reach GNews ({type(error).__name__})."
    finally:
        time.sleep(1.1)
    entry = {"fetched_at": now, "articles": articles}
    cache["areas"][query] = entry  # an empty list is kept too
    save_cache(cache)
    return entry, None


def for_place(place_id, refresh=False, sample=False):
    """Recent news for a place. See README.md for the fields. Raises KeyError for an unknown id."""
    places, config = load_places(), load_json(HERE / "config.json")
    place = places[place_id]
    result = {"place_id": place_id, "level": None, "articles": [], "fetched_at": None,
              "stale": False, "sample": sample, "messages": [], "credit": CREDIT}
    with LOCK:
        if sample:
            samples = load_json(SAMPLES)
            district = samples["districts"].get(place_id)
        else:
            cache, key = load_cache(), load_key()
            district = find_district(place, cache)
        seen, oldest, problem = set(), None, None
        for area in areas_for(place, district, places, config):
            if sample:
                entry, problem = {"fetched_at": time.time(), "articles": samples["areas"].get(area["key"], [])}, None
            else:
                entry, problem = get_area(area, cache, config, key, refresh, problem)
            if problem and problem not in result["messages"]:
                result["messages"].append(problem)
            if entry:
                oldest = min(oldest or entry["fetched_at"], entry["fetched_at"])
                result["stale"] |= problem is not None
                found = [a for a in pick(entry["articles"], area) if a["link"] not in seen]
                seen.update(a["link"] for a in found)
                result["articles"] += in_order(found)
            if len(result["articles"]) >= config["enough_articles"]:
                break
    result["articles"] = result["articles"][:config["max_articles"]]
    if result["articles"]:
        result["level"] = result["articles"][0]["level"]
    if oldest:
        result["fetched_at"] = datetime.fromtimestamp(oldest, timezone.utc).isoformat(timespec="seconds")
    if result["stale"]:
        result["messages"].append(f"Showing saved news, {(time.time() - oldest) / 3600:.0f} hours old.")
    if sample:
        result["messages"].append("SAMPLE DATA: these headlines are made up.")
    return result


def main():
    sys.stdout.reconfigure(encoding="utf-8")
    parser = argparse.ArgumentParser(description="Recent news for a place.")
    parser.add_argument("place", help="place id, such as shimla")
    parser.add_argument("--sample", action="store_true", help="use made-up sample data, no key needed")
    parser.add_argument("--refresh", action="store_true", help="download again even if the cache is fresh")
    args = parser.parse_args()
    place_id = args.place.lower().replace(" ", "_")
    try:
        news = for_place(place_id, args.refresh, args.sample)
    except KeyError:
        parser.error(f"unknown place '{place_id}'. The ids are in places/locations.jsonl")

    print("\n".join(news["messages"]))
    if not news["articles"]:
        print("No recent news.")
    level = None
    for a in news["articles"]:
        if (a["level"], a["area"]) != level:
            level = a["level"], a["area"]
            print(f"\nNEWS FOR {a['level'].upper()}: {a['area']}")
        tags = f"  [{', '.join(a['topics'])}]" if a["topics"] else ""
        print(f"\n  {a['title']}{tags}\n  {a['date'][:10]}, {a['source']}\n  {a['description']}\n  {a['link']}")
    print(f"\n{CREDIT}")


if __name__ == "__main__":
    main()
