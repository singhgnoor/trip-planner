"""Work out road distance, drive time and shape for every leg in routes.json.

Run this only after editing locations.jsonl or routes.json. Results are saved in
data/roads.json, so the app itself never calls the routing service.
"""
import json
import time
from pathlib import Path

import requests

DATA = Path(__file__).parent / "data"
OUT = DATA / "roads.json"
OSRM = "https://router.project-osrm.org/route/v1/driving/"


def simplify(points, tolerance=0.0003):
    """Drop points that barely change the line's shape (Douglas-Peucker)."""
    keep = {0, len(points) - 1}
    stack = [(0, len(points) - 1)]
    while stack:
        a, b = stack.pop()
        (ax, ay), (bx, by) = points[a], points[b]
        dx, dy = bx - ax, by - ay
        length2 = dx * dx + dy * dy
        worst, index = 0, None
        for i in range(a + 1, b):
            x, y = points[i]
            t = max(0, min(1, ((x - ax) * dx + (y - ay) * dy) / length2)) if length2 else 0
            distance2 = (x - ax - t * dx) ** 2 + (y - ay - t * dy) ** 2
            if distance2 > worst:
                worst, index = distance2, i
        if index is not None and worst > tolerance ** 2:
            keep.add(index)
            stack += [(a, index), (index, b)]
    return [points[i] for i in sorted(keep)]


def main():
    places = {}
    for line in (DATA / "locations.jsonl").read_text(encoding="utf-8").splitlines():
        if line.strip():
            place = json.loads(line)
            places[place["id"]] = place
    routes = json.loads((DATA / "routes.json").read_text(encoding="utf-8"))["routes"]
    old = json.loads(OUT.read_text(encoding="utf-8")) if OUT.exists() else {}

    def coords(place_id):
        return [places[place_id]["lon"], places[place_id]["lat"]]

    roads = {}
    for route in routes:
        stops = route["stops"]
        pairs = list(zip(stops, stops[1:]))
        ends = {f"{a}>{b}": [coords(a), coords(b)] for a, b in pairs}
        if all(k in old and old[k]["ends"] == e for k, e in ends.items()):
            roads.update({k: old[k] for k in ends})
            continue

        path = ";".join(f"{lon},{lat}" for lon, lat in map(coords, stops))
        reply = requests.get(OSRM + path, timeout=60, params={
            "steps": "true", "overview": "false", "geometries": "geojson"})
        reply.raise_for_status()
        body = reply.json()
        for stop, point in zip(stops, body["waypoints"]):
            if point["distance"] > 1000:
                print(f"  WARNING {stop}: nearest road is {point['distance']:.0f} m away")
        for (key, end), leg in zip(ends.items(), body["routes"][0]["legs"]):
            line = [p for step in leg["steps"] for p in step["geometry"]["coordinates"]]
            roads[key] = {
                "km": round(leg["distance"] / 1000, 1),
                "minutes": round(leg["duration"] / 60),
                "ends": end,
                "line": [[round(x, 5), round(y, 5)] for x, y in simplify(line)],
            }
            print(f"  {key}: {roads[key]['km']} km, {roads[key]['minutes']} min")
        time.sleep(1)  # the public routing server allows one request per second

    OUT.write_text(json.dumps(roads, separators=(",", ":")), encoding="utf-8")
    print(f"Saved {len(roads)} road legs to {OUT.name}")


if __name__ == "__main__":
    main()
