"""What is there to see and do near a place?

  things.py manali             best known first, then nearest
  things.py manali --all       everything found, not just the first few of each kind
  things.py manali --refresh   ignore the cache and download again

Map data (c) OpenStreetMap contributors (ODbL). Text from Wikipedia and Wikivoyage (CC BY-SA 4.0)
and Wikidata (CC0).
"""
import argparse
import html
import json
import math
import os
import re
import sys
import threading
import time
from datetime import datetime, timezone
from difflib import SequenceMatcher
from pathlib import Path
from urllib.parse import quote

import requests

HERE = Path(__file__).parent
PLACES = HERE.parent / "places" / "locations.jsonl"
CACHE = HERE / "cache" / "things.json"
OVERPASS = "https://overpass-api.de/api/interpreter"
WIKIDATA = "https://query.wikidata.org/sparql"
WIKIPEDIA = "https://en.wikipedia.org/w/api.php"
WIKIVOYAGE = "https://en.wikivoyage.org/w/api.php"
AGENT = {"User-Agent": "trip-planner/0.1 (personal, non-commercial)"}
CREDIT = ("Map data (c) OpenStreetMap contributors (ODbL). "
          "Text: Wikipedia and Wikivoyage (CC BY-SA 4.0), Wikidata (CC0).")
VERSION = 1  # raise this when the code below would give a different answer
RETRY_HOURS = 1  # an answer with a source missing is kept only this long
LOCK = threading.Lock()  # one request at a time, as the free services ask
OVERPASS_LOCK = threading.Lock()  # the planner shares this one with the other parts that ask Overpass

KINDS = {"trek": "TREKS AND TRAILS", "waterfall": "WATERFALLS", "lake": "LAKES", "viewpoint": "VIEWPOINTS",
         "peak": "PEAKS", "pass": "PASSES", "monastery": "MONASTERIES", "temple": "TEMPLES",
         "gurdwara": "GURDWARAS", "church": "CHURCHES", "mosque": "MOSQUES", "ski": "SKI AREAS"}
WIKIDATA_KINDS = {
    "Q2143825": "trek", "Q628179": "trek", "Q34038": "waterfall", "Q23397": "lake", "Q211302": "lake",
    "Q204324": "lake", "Q6017969": "viewpoint", "Q8502": "peak", "Q207326": "peak", "Q133056": "pass",
    "Q44613": "monastery", "Q54074585": "monastery", "Q1559394": "monastery", "Q5393308": "monastery",
    "Q842402": "temple", "Q44539": "temple", "Q337986": "gurdwara", "Q16970": "church", "Q32815": "mosque",
    "Q130003": "ski", "Q3034650": "ski"}
RELIGIONS = {"hindu": "temple", "buddhist": "monastery", "sikh": "gurdwara", "christian": "church", "muslim": "mosque"}
NAME_KINDS = [  # first match wins
    ("trek", r"\b(trek|trail|hike)\b"), ("waterfall", r"\b(water)?falls?\b"),
    ("lake", r"\b(lake|tal|taal|sar|kund|jheel|tso)\b"), ("pass", r"\b(pass|jot|la)$"),
    ("monastery", r"\b(monastery|gompa)\b"), ("temple", r"\b(temple|mandir)\b"),
    ("gurdwara", r"\bgurud?wara\b"), ("church", r"\b(church|cathedral)\b"), ("mosque", r"\b(mosque|masjid)\b"),
    ("viewpoint", r"\bview ?point\b"), ("peak", r"\b(peak|tibba)\b"), ("ski", r"\bski(ing)?\b")]
KIND_WORDS = set("""a an and the of to trek trail trails hike track falls fall waterfall waterfalls lake pass jot peak mount
    mt mountain mountains temple mandir hindu buddhist monastery gompa gurudwara gurdwara church mosque masjid
    viewpoint view point ski resort small big""".split())
STREET = r"\b(road|bridge|walk|walkway|walkaway|pathway|market|link|tunnel|chowk|colony|street)\b"
SAME_WITHIN_KM = {"lake": 4, "peak": 2, "pass": 2, "waterfall": 2, "ski": 4}  # others 1 km


# ---------- loading and cache ----------

def load_json(path):
    return json.loads(path.read_text(encoding="utf-8"))


def load_places():
    lines = PLACES.read_text(encoding="utf-8").splitlines()
    return {p["id"]: p for p in (json.loads(line) for line in lines if line.strip())}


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
    temp.write_text(json.dumps(cache, ensure_ascii=False), encoding="utf-8")
    os.replace(temp, CACHE)  # swap in one go, so a crash cannot leave half a file


# ---------- downloads ----------

class BudgetReached(Exception):
    pass


class Web:
    """Polite requests: one at a time, a pause after each, one retry when busy, a daily limit."""

    def __init__(self, cache, limit):
        self.cache, self.limit = cache, limit

    def fetch(self, url, params, post=False):
        for attempt in (1, 2):
            today = datetime.now(timezone.utc).date().isoformat()
            used = self.cache["calls"].get(today, 0)
            if used >= self.limit:
                raise BudgetReached
            self.cache["calls"] = {today: used + 1}
            reply = (requests.post(url, data=params, headers=AGENT, timeout=90) if post
                     else requests.get(url, params=params, headers=AGENT, timeout=60))
            if attempt == 1 and reply.status_code in (429, 503, 504):
                wait = reply.headers.get("Retry-After", "")
                time.sleep(min(int(wait) if wait.isdigit() else 10, 30))
                continue
            time.sleep(1)
            reply.raise_for_status()
            return reply.json()


def get_osm(web, place, radius):
    here = f"(around:{radius * 1000},{place['lat']},{place['lon']})"
    wanted = ["[waterway=waterfall]", "[natural=water]", "[tourism=viewpoint]", '[natural~"^(peak|saddle)$"]',
              "[mountain_pass=yes]", "[amenity=place_of_worship]", "[landuse=winter_sports]", '["piste:type"]']
    parts = [f"nwr{w}[name]{here};" for w in wanted]
    parts += [f"relation[route=hiking][name]{here};", f'way[highway~"^(path|footway|track)$"][name]{here};']
    with OVERPASS_LOCK:
        body = web.fetch(OVERPASS, {"data": f"[out:json][timeout:60];({''.join(parts)});out tags center;"}, post=True)
    if "remark" in body and "error" in body["remark"]:
        raise ValueError("Overpass gave up part way")  # it still answers 200 with half the data
    return body["elements"]


def get_wikidata(web, place, radius):
    kinds = " ".join(f"wd:{q}" for q in WIKIDATA_KINDS)
    query = f"""SELECT ?item ?itemLabel ?itemDescription ?where ?type ?article WHERE {{
      SERVICE wikibase:around {{ ?item wdt:P625 ?where.
        bd:serviceParam wikibase:center "Point({place['lon']} {place['lat']})"^^geo:wktLiteral;
                        wikibase:radius "{radius}". }}
      VALUES ?type {{ {kinds} }} ?item wdt:P31 ?type.
      OPTIONAL {{ ?article schema:about ?item; schema:isPartOf <https://en.wikipedia.org/>. }}
      SERVICE wikibase:label {{ bd:serviceParam wikibase:language "en". }} }}"""
    rows = web.fetch(WIKIDATA, {"query": query, "format": "json"})["results"]["bindings"]
    return [{k: v["value"] for k, v in row.items()} for row in rows]


def get_wikivoyage(web, place):
    """Return (page title, wikitext), or (None, '') when there is no guide for this very place."""
    page = web.fetch(WIKIVOYAGE, {
        "action": "query", "prop": "revisions|coordinates", "rvprop": "content", "rvslots": "main",
        "titles": re.sub(r"\s*\(.*?\)", "", place["name"]), "redirects": 1, "format": "json", "formatversion": 2,
    })["query"]["pages"][0]
    where = page.get("coordinates")
    if not where or distance_km(place, where[0]) > 30:  # missing, or a namesake elsewhere
        return None, ""
    return page["title"], page["revisions"][0]["slots"]["main"]["content"]


def get_articles(web, titles, size, params, text_of):
    """{title asked for: (title of the page, text)}, in batches to keep requests few."""
    found, titles = {}, sorted(titles)
    for i in range(0, len(titles), size):
        batch = titles[i:i + size]
        answer = web.fetch(WIKIPEDIA, {"action": "query", "titles": "|".join(batch), "redirects": 1,
                                       "format": "json", "formatversion": 2, **params})["query"]
        renamed = {r["from"]: r["to"] for key in ("normalized", "redirects") for r in answer.get(key, [])}
        pages = {p["title"]: text_of(p) for p in answer["pages"] if "missing" not in p}
        for asked in batch:
            title = asked
            for _ in range(2):  # tidied up first, then redirected
                title = renamed.get(title, title)
            if pages.get(title):
                found[asked] = (title, pages[title])
    return found


def get_openings(web, titles):
    return get_articles(web, titles, 20, {"prop": "extracts", "exintro": 1, "explaintext": 1, "exlimit": 20},
                        lambda page: page.get("extract", ""))


def get_full_texts(web, titles):
    return get_articles(web, titles, 20, {"prop": "revisions", "rvprop": "content", "rvslots": "main"},
                        lambda page: page["revisions"][0]["slots"]["main"]["content"])


# ---------- text ----------

def distance_km(a, b):
    lat1, lat2 = math.radians(a["lat"]), math.radians(b["lat"])
    dlon = math.radians(b["lon"] - a["lon"])
    h = math.sin((lat2 - lat1) / 2) ** 2 + math.cos(lat1) * math.cos(lat2) * math.sin(dlon / 2) ** 2
    return 12742 * math.asin(math.sqrt(h))


def number(text):
    match = re.match(r"\s*-?\d+(\.\d+)?", text or "")
    return float(match[0]) if match else None


def sentences(text):
    return [s.strip() for s in re.split(r"(?<=[.!?])\s+(?=[A-Z])|\n+", text) if s.strip()]


def shorten(text, limit=300):
    short = ""
    for sentence in sentences(text):
        if short and len(short) + len(sentence) > limit or len(short) > 120:
            break
        short = f"{short} {sentence}".strip()
    return short if len(short) <= limit else short[:limit].rsplit(" ", 1)[0] + "..."


def freezing_sentence(text):
    """The sentence that says a lake freezes, or None. None means no source says so, not that it stays open."""
    yes = (r"\b(lake|it|water|surface)\b[^.;]{0,60}\b(freezes|froze|(is|remains|gets|becomes|stays) (\w+ )?frozen)\b"
           r"|\b(freez(es|ing)|froze|frozen) (\w+ )?(lake|water|surface)\b")
    no = r"\b(not|never|rarely|without|seldom)\b|n't"
    for s in sentences(text):
        if re.search(yes, s, re.I) and not re.search(no, s, re.I):
            return s if len(s) <= 300 else s[:300].rsplit(" ", 1)[0] + "..."
    return None


def freezing_months(wikitext):
    """The 'frozen' line of a Wikipedia lake box: 'Frozen: December-March', or None."""
    match = re.search(r"\|\s*frozen\s*=([^\n|}]*)", wikitext)
    value = plain(match[1]) if match else ""
    return f"Frozen: {value}" if value and not re.match(r"(no|never|none|not|rarely)\b", value, re.I) else None


def words(name):
    """The words that tell this thing from others of its kind: 'Hidimba Devi Temple' -> [hidimba, devi]."""
    return [w for w in re.findall(r"[^\W_]+", name.lower()) if w not in KIND_WORDS and not re.fullmatch(r"\d+m?", w)]


def kind_from_name(name):
    return next((kind for kind, pattern in NAME_KINDS if re.search(pattern, name, re.I)), None)


def plain(wikitext):
    text = re.sub(r"<ref[^>]*/>|<ref.*?</ref>|<!--.*?-->|<gallery.*?</gallery>|<[^>]+>", "", wikitext, flags=re.S)
    text = re.sub(r"^=+.*=+\s*$", "", text, flags=re.M)
    text = re.sub(r"\{\{(?:convert|cvt)\|([^|}]*)\|([^|}]*)[^}]*\}\}", r"\1 \2", text)
    before = None
    while before != text:  # boxes and links sit inside each other, so work from the inside out
        before = text
        text = re.sub(r"\{\{[^{}]*\}\}|\[\[(?:File|Image):[^\[\]]*\]\]", "", text)
        text = re.sub(r"\[\[(?!File:|Image:)(?:[^|\[\]]*\|)?([^\[\]]*)\]\]", r"\1", text)
    text = re.sub(r"\[https?://\S+ ?([^\]]*)\]", r"\1", text)
    text = html.unescape(text).replace("'''", "").replace("''", "")
    return re.sub(r"[^\S\n]+", " ", re.sub(r"\s*\n\s*", "\n", text)).strip()


def listings(wikitext):
    """The {{see|name=...|lat=...}} boxes of a Wikivoyage page, as dictionaries."""
    for start in re.finditer(r"\{\{\s*(?:see|do|listing)\s*\|", wikitext, re.I):
        depth, i, fields, field = 1, start.end(), [], ""
        while i < len(wikitext) and depth:
            two = wikitext[i:i + 2]
            if two in ("{{", "[[", "}}", "]]"):
                depth += 1 if two in ("{{", "[[") else -1
                field, i = field + two, i + 2
            elif wikitext[i] == "|" and depth == 1:
                fields, field, i = fields + [field], "", i + 1
            else:
                field, i = field + wikitext[i], i + 1
        fields.append(field.removesuffix("}}"))
        yield {k.strip(): v.strip() for k, _, v in (f.partition("=") for f in fields)}


# ---------- turning each source into the same shape ----------

def thing(name, kind, lat, lon, source, link, **more):
    return {"name": name, "kind": kind, "lat": lat, "lon": lon, "elevation_m": None, "wikidata": None, "article": None,
            "texts": {}, "full_text": "", "sources": {source: link}, **more}


def osm_kind(tags):
    name = tags["name"]
    if tags.get("waterway") == "waterfall":
        return "waterfall"
    if tags.get("natural") == "peak":
        return None if re.match(r"(p|pt|point|peak)\b\.? ?\d+", name, re.I) else "peak"  # only a survey height
    if tags.get("natural") == "saddle" or tags.get("mountain_pass") == "yes":
        return "pass"
    if tags.get("natural") == "water":
        dammed = re.search(r"\b(hydro|barrage|dam|reservoir)\b", name, re.I)
        return "lake" if not dammed and (tags.get("water") == "lake" or kind_from_name(name) == "lake") else None
    if tags.get("amenity") == "place_of_worship":
        return kind_from_name(name) if "religion" not in tags else RELIGIONS.get(tags["religion"])
    if tags.get("tourism") == "viewpoint":
        return "viewpoint"
    if tags.get("landuse") == "winter_sports" or "piste:type" in tags:
        return "ski"
    if tags.get("route") == "hiking":
        return "trek"
    if "highway" in tags and not re.search(STREET, name, re.I):
        walk = tags.get("sac_scale", "village_path") != "village_path" or kind_from_name(name) == "trek"
        return "trek" if walk else None
    return None


def from_osm(elements, place):
    found, treks = [], {}
    for e in elements:
        tags, spot = e["tags"], e.get("center", e)
        kind = osm_kind(tags)
        if not kind:
            continue
        wiki = tags.get("wikipedia", "")
        new = thing(tags.get("name:en") or tags["name"], kind, spot["lat"], spot["lon"],
                    "OpenStreetMap", f"https://www.openstreetmap.org/{e['type']}/{e['id']}",
                    elevation_m=number(tags.get("ele")), wikidata=tags.get("wikidata"),
                    article=wiki[3:].replace("_", " ") if wiki.startswith("en:") else None)
        if not words(new["name"]):
            continue  # just "Temple" or "Mandir"
        if tags.get("description"):
            new["texts"]["OpenStreetMap"] = tags["description"]
        if kind == "trek":  # drawn in many pieces: keep the piece nearest the place
            key = new["name"].lower()
            if key in treks and distance_km(place, treks[key]) <= distance_km(place, new):
                continue
            treks[key] = new
        else:
            found.append(new)
    return found + list(treks.values())


def from_wikidata(rows):
    found = {}
    for row in rows:
        qid, name = row["item"].rsplit("/", 1)[1], row.get("itemLabel", "")
        point = re.match(r"Point\((\S+) (\S+)\)", row["where"])
        if qid in found or not point or re.fullmatch(r"Q\d+", name) or not words(name):
            continue
        new = thing(name, WIKIDATA_KINDS[row["type"].rsplit("/", 1)[1]], float(point[2]), float(point[1]),
                    "Wikidata", f"https://www.wikidata.org/wiki/{qid}", wikidata=qid)
        if "article" in row:
            new["article"] = requests.utils.unquote(row["article"].rsplit("/wiki/", 1)[1]).replace("_", " ")
        about = row.get("itemDescription", "")
        if len(about.split()) > 6:  # shorter ones only say "mountain in India"
            new["texts"]["Wikidata"] = about
        found[qid] = new
    return list(found.values())


def from_wikivoyage(title, wikitext):
    found = []
    for box in listings(wikitext):
        name = plain(box.get("name", ""))
        kind, text = kind_from_name(name), plain(box.get("content", ""))
        if not kind or not words(name):
            continue
        new = thing(name, kind, number(box.get("lat")), number(box.get("long")), "Wikivoyage",
                    f"https://en.wikivoyage.org/wiki/{quote(title.replace(' ', '_'))}", wikidata=box.get("wikidata") or None)
        if text:
            new["texts"]["Wikivoyage"] = text
        found.append(new)
    return found


# ---------- putting the sources together ----------

def same_name(a, b, strict):
    """'Hadimba Devi Temple' and 'Hidimba Devi Temple, Manali' are the same; strict allows no extra words."""
    short, long = sorted((words(a), words(b)), key=len)
    if strict and len(short) != len(long):
        return False
    return all(any(SequenceMatcher(None, s, w).ratio() >= 0.8 for w in long) for s in short)


def find_same(new, things):
    if new["wikidata"]:
        for old in things:
            if old["wikidata"] == new["wikidata"]:
                return old
    if new["lat"] is None or new["lon"] is None:
        return None
    limit = SAME_WITHIN_KM.get(new["kind"], 1)
    near = [(distance_km(old, new), i) for i, old in enumerate(things)
            if old["kind"] == new["kind"] and (not old["wikidata"] or not new["wikidata"])
            and same_name(old["name"], new["name"], strict=bool(old["sources"].keys() & new["sources"].keys()))]
    near = [n for n in near if n[0] <= limit]
    return things[min(near)[1]] if near else None


def combine(candidates):
    things = []
    for new in candidates:
        old = find_same(new, things)
        if old:
            for key in ("elevation_m", "wikidata", "article"):
                old[key] = old[key] or new[key]
            old["texts"] = {**new["texts"], **old["texts"]}
            old["sources"] = {**new["sources"], **old["sources"]}
        elif new["lat"] is not None and new["lon"] is not None:  # no position, no pin
            things.append(new)
    return things


def one_per_article(things):
    """Two entries whose article turned out to be the same page are one thing. Villages are not sights."""
    kept = {}
    for item in things:
        if re.search(r"\bis a (small )?(village|town|hamlet)\b", item["texts"].get("Wikipedia", "")[:200]):
            continue
        key = (item["kind"], item["sources"].get("Wikipedia") or id(item))
        kept.setdefault(key, item)
    return list(kept.values())


def finish(item, place):
    """The public form of one thing."""
    ranking = ["Wikipedia", "Wikivoyage", "OpenStreetMap", "Wikidata"]
    text_from = next((s for s in ranking if s in item["texts"]), None)
    sources = [{"name": s, "link": item["sources"][s]} for s in ranking if s in item["sources"]]
    freezes = None
    if item["kind"] == "lake":
        for s in ranking:
            full = plain(item["full_text"]) if s == "Wikipedia" else ""
            sentence = freezing_sentence(full or item["texts"].get(s, ""))
            if not sentence and full:
                sentence = freezing_months(item["full_text"])
            if sentence:
                freezes = {"text": sentence, "source": s, "link": item["sources"][s]}
                break
    return {"name": item["name"], "kind": item["kind"], "lat": round(item["lat"], 5), "lon": round(item["lon"], 5),
            "distance_km": round(distance_km(place, item), 1),
            "elevation_m": round(item["elevation_m"]) if item["elevation_m"] else None,
            "description": shorten(item["texts"][text_from]) if text_from else None,
            "description_source": text_from, "freezes": freezes, "link": sources[0]["link"], "sources": sources}


def known(item):
    return item["sources"][0]["name"] in ("Wikipedia", "Wikivoyage")


def order(item):
    """Written about first, then nearest. Among treks, ones named after a goal come before forest loops."""
    goal = r"\b(trek|pass|jot|lake|tal|kund|peak|tibba|glacier|base camp|falls|kailash)\b"
    minor = item["kind"] == "trek" and not re.search(goal, item["name"], re.I)
    return not known(item), minor, item["distance_km"]


def download(place, radius, web):
    """Return (things, names of sources that failed)."""
    failed = []

    def attempt(source, get, default):
        try:
            return get()
        except (requests.RequestException, ValueError, KeyError, IndexError, TypeError, BudgetReached) as error:
            failed.append(f"{source} ({type(error).__name__})")
            return default

    candidates = attempt("OpenStreetMap", lambda: from_osm(get_osm(web, place, radius), place), [])
    candidates += attempt("Wikidata", lambda: from_wikidata(get_wikidata(web, place, radius)), [])
    candidates += attempt("Wikivoyage", lambda: from_wikivoyage(*get_wikivoyage(web, place)), [])
    # A trek counts when any part of it is in range, though its pin, the middle, may be further out.
    things = [t for t in combine(candidates) if t["kind"] == "trek" or distance_km(place, t) <= radius]

    def add_openings():
        articles = get_openings(web, {t["article"] for t in things if t["article"]})
        for t in things:
            if t["article"] in articles:
                title, text = articles[t["article"]]
                t["texts"]["Wikipedia"] = text
                t["sources"]["Wikipedia"] = f"https://en.wikipedia.org/wiki/{quote(title.replace(' ', '_'))}"

    def add_lake_texts():  # freezing is rarely in the opening lines
        lakes = [t for t in things if t["kind"] == "lake" and "Wikipedia" in t["sources"]]
        articles = get_full_texts(web, {t["article"] for t in lakes})
        for t in lakes:
            t["full_text"] = articles.get(t["article"], ("", ""))[1]

    attempt("Wikipedia", add_openings, None)
    attempt("Wikipedia", add_lake_texts, None)

    done = [finish(t, place) for t in one_per_article(things)]
    # A city has hundreds of small mosques and churches, so list only those somebody wrote about.
    done = [t for t in done if t["kind"] not in ("mosque", "church", "gurdwara") or len(t["sources"]) > 1 or known(t)]
    return sorted(done, key=order), sorted(set(failed))


# ---------- the answer ----------

def for_place(place_id, refresh=False, everything=False):
    """What is near a place. See README.md for the fields. Raises KeyError for an unknown id."""
    place, config = load_places()[place_id], load_json(HERE / "config.json")
    radius, now, messages = config["radius_km"], time.time(), []
    signature = [place["lat"], place["lon"], radius, VERSION]
    with LOCK:
        cache = load_cache()
        entry = cache["places"].get(place_id)
        if entry and entry["signature"] != signature:
            entry = None
        max_age = RETRY_HOURS * 3600 if entry and entry["failed"] else config["cache_days"] * 86400
        stale = False
        if refresh or not entry or now - entry["fetched_at"] > max_age:
            things, failed = download(place, radius, Web(cache, config["max_requests_per_day"]))
            if failed and entry and not (entry["failed"] and things):
                stale = True  # the saved answer is more complete than the new one
                messages.append(f"Could not reach {', '.join(failed)}. Showing saved data, "
                                f"{(now - entry['fetched_at']) / 86400:.0f} days old.")
            elif things or not failed:
                entry = {"fetched_at": now, "signature": signature, "failed": failed, "things": things}
                cache["places"][place_id] = entry
            else:
                messages.append(f"Could not reach {', '.join(failed)}, and nothing is saved for this place.")
            save_cache(cache)
    things = entry["things"] if entry else []
    if entry and entry["failed"] and not stale:
        messages.append(f"Some things may be missing: could not reach {', '.join(entry['failed'])}.")
    found, shown = {}, []
    for t in things:
        found[t["kind"]] = found.get(t["kind"], 0) + 1
        if everything or found[t["kind"]] <= config["max_per_kind"]:
            shown.append(t)
    return {"place_id": place_id, "radius_km": radius, "things": shown, "found": found,
            "fetched_at": datetime.fromtimestamp(entry["fetched_at"], timezone.utc).isoformat(timespec="seconds")
            if entry else None, "stale": stale, "messages": messages, "credit": CREDIT}


def main():
    sys.stdout.reconfigure(encoding="utf-8")
    parser = argparse.ArgumentParser(description="What is there to see and do near a place?")
    parser.add_argument("place", help="place id, such as manali")
    parser.add_argument("--all", action="store_true", help="show everything found")
    parser.add_argument("--refresh", action="store_true", help="download again even if the cache is fresh")
    args = parser.parse_args()
    place_id = args.place.lower().replace(" ", "_")
    try:
        result = for_place(place_id, args.refresh, args.all)
    except KeyError:
        parser.error(f"unknown place '{place_id}'. The ids are in places/locations.jsonl")

    print("\n".join(result["messages"]))
    if not result["things"]:
        print("Nothing found.")
    for kind, title in KINDS.items():
        rows = [t for t in result["things"] if t["kind"] == kind]
        if rows:
            total = result["found"][kind]
            print(f"\n{title}" + (f" ({len(rows)} of {total})" if total > len(rows) else ""))
        for t in rows:
            height = f"  {t['elevation_m']}m" if t["elevation_m"] else ""
            print(f"  {t['distance_km']:>4} km  {t['name']}{height}  ({t['lat']}, {t['lon']})")
            if t["description"]:
                print(f"           {t['description']} [{t['description_source']}]")
            if t["freezes"]:
                print(f"           FREEZES: {t['freezes']['text']} [{t['freezes']['source']}]")
            print(f"           {t['link']}")
    print(f"\nWithin {result['radius_km']} km in a straight line; the road or walk is longer.\n{result['credit']}")


if __name__ == "__main__":
    main()
