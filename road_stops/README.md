# Road stops

Fuel pumps, EV chargers, ATMs, hospitals, clinics, pharmacies, police, repair, toilets, food and
parking, from OpenStreetMap. No key needed.

```powershell
.venv\Scripts\python.exe road_stops\road_stops.py shimla
.venv\Scripts\python.exe road_stops\road_stops.py shimla narkanda
.venv\Scripts\python.exe road_stops\road_stops.py manali keylong --kinds fuel,repair
.venv\Scripts\python.exe road_stops\test_road_stops.py
```

## For the map

```python
for_place(place_id, radius_km=10, kinds=None, refresh=False)
in_view(west, south, east, north, kinds=None, refresh=False)
along(start_id, end_id, kinds=None, near_km=1, refresh=False)
```

`kinds` is a list from `fuel, ev, atm, hospital, clinic, pharmacy, police, repair, toilets, food, parking`.
Each returns a dictionary that can be sent as JSON:

| Key | Meaning |
|---|---|
| `stops` | List of `id`, `kind`, `name` (can be `None`), `lat`, `lon`, `phone`, `website`, `opening_hours`, `details`, `source` |
| `complete` | `False` when some map data could not be loaded |
| `stale`, `fetched_at` | Whether old saved data is in use, and the oldest date |
| `fuel_prices` | Always unavailable for now, with the reason. See [the research](../hotels/RESEARCH.md) |
| `messages`, `credit` | Notes to show, and the credit that must be shown |

`for_place` adds `distance_km` to each stop. `along` puts stops in driving order, adds `km` (from the
start) and `off_road_km`, and also returns `via`, the total `km`, and `fuel_gaps`: stretches over 40 km
with no mapped pump, each with a ready `text`. `fuel_gaps` is `None` when map data is missing.

Bad input raises `ValueError`. Downloads can take several seconds, so do not call from a drawing thread.

## Good to know

- The map can miss pumps, and does not know if one is shut or dry. Never plan fuel on it alone.
- `along` uses the roads in `places/roads.json`. It avoids roads that `places/routes.json` lists as
  usually closed this month if there is another way, and says so if there is not.
- Data is kept for 30 days. If the internet is down, old data is used and labelled.
- Daily limit: 100 map requests, set at the top of `road_stops.py`.
