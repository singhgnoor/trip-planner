# Weather

Snow forecasts and drive times, also without the map:

```powershell
.venv\Scripts\python.exe weather\snow.py                    # every place with snow coming, by highway
.venv\Scripts\python.exe weather\snow.py --from shimla      # what is ahead of Shimla, or near it
.venv\Scripts\python.exe weather\snow.py --max-hours 8      # only within 8 hours of home
```

| File | What it does |
|---|---|
| `snow.py` | Forecasts from Open-Meteo, kept for 6 hours; quickest drives; what is further along a road |
| `tiles.py` | Map pictures, each downloaded once and kept in `cache/tiles` |
| `bare_ground.py` | Paints out the old snow in the 2020 satellite photo |
| `config.json` | Home town, forecast length, daily limit, top average speed in the hills |
| `build_terrain.py` | Only in the repository: mountain data for the native map in `snowmap/` |

If the weather service is out of reach, the saved forecast is shown with its age. The planner stops at 2,000 calls a
day and counts one call per place, so a full update costs 238.

Weather by [Open-Meteo](https://open-meteo.com/) (CC BY 4.0). Satellite photo and terrain credits are in the main
[README](../README.md#data-sources-and-attribution). The Open-Meteo and EOX services used here are for non-commercial use.
