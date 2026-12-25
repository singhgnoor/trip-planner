# Hotels

Hotels, guest houses, homestays, hostels and camps near a place. Locations come from OpenStreetMap
and need no key. Prices need a key; [RESEARCH.md](RESEARCH.md) says which one and how to get it.
Prices are untested and the planner does not ask for them; only the command line does.

```powershell
.venv\Scripts\python.exe hotels\hotels.py manali
.venv\Scripts\python.exe hotels\hotels.py manali --checkin 2027-01-10 --checkout 2027-01-12
.venv\Scripts\python.exe hotels\test_hotels.py
```

## Python API

```python
for_place(place_id, radius_km=8, checkin=None, checkout=None, adults=2, prices=True, refresh=False)
in_view(west, south, east, north, checkin=None, checkout=None, adults=2, prices=True, refresh=False)
```

Both return a dictionary that can be sent as JSON:

| Key | Meaning |
|---|---|
| `hotels` | List of `id`, `name` (can be `None`), `kind`, `lat`, `lon`, `distance_km`, `phone`, `website`, `source`, `price`, `price_reason` |
| `prices` | `available` and, when something is missing, a plain `reason` to show |
| `complete` | `False` when some map data could not be loaded, so an empty list does not mean "no hotels" |
| `stale`, `fetched_at` | Whether old saved locations are in use, and the oldest date |
| `messages`, `credit` | Notes to show, and the credit that must be shown |

`price` is `None`, or: `amount` (whole stay), `per_night`, `currency`, `source`, `checkin`, `checkout`,
`nights`, `adults`, `room`, `meals`, `extra_at_hotel` (fees paid on arrival), `fetched_at`, `stale`.

`distance_km` is a straight line, and `None` from `in_view`. Wide views return "Zoom in" instead of a list.
Bad input raises `ValueError`. Downloads can take several seconds, so do not call from a drawing thread.

## Notes

- Priced hotels are separate entries, because the price source forbids matching its hotels to other
  maps. The same hotel can appear twice.
- Locations are kept for 30 days and prices for 3 hours. If the internet is down, old data is used and
  labelled. Prices are deleted after 24 hours.
- Daily limits: 100 map requests and 40 price requests. They are at the top of `hotels.py`.
- OpenStreetMap is made by volunteers. Hotels can be missing, closed or in the wrong category.
