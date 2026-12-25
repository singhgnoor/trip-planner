# Places

The list that every other part reads.

| File | What it holds |
|---|---|
| `locations.jsonl` | One place per line: `id`, `name`, `state`, `lat`, `lon`, `elevation_m`, `type` |
| `routes.json` | `routes`: highways as lists of stops, from the plains upwards. `winter_access`: roads that are usually `closed`, or need a `check`, in which months, and why |
| `roads.json` | Made by `build_roads.py`: length, time and shape of every leg |

After editing the first two, run this. It asks the free OSRM service only about new roads.

```powershell
.venv\Scripts\python.exe places\build_roads.py
```

The order of `stops` matters: it decides what counts as "further along the road". The main
[README](../README.md#make-it-yours) shows how to add a place, step by step.

Winter closures are typical patterns, not live status. Roads © OpenStreetMap contributors (ODbL), via OSRM.
