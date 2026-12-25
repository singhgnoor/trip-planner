# Planner

Joins the other parts into one page: a 3D map with a card for each place, dots for hotels and stops, and drives.

```powershell
.venv\Scripts\python.exe planner\server.py --open           # http://127.0.0.1:8000
.venv\Scripts\python.exe planner\server.py --port 8010
.venv\Scripts\python.exe planner\test_planner.py            # tests, no network
```

| File | What it does |
|---|---|
| `server.py` | The web server: the page, map tiles and the API below |
| `trip.py` | Puts forecast, places and roads together; works out a drive |
| `parts.py` | Loads each part and runs slow lookups in the background |
| `web/app.js` | Starts the page |
| `web/map.js`, `clouds.js`, `dots.js` | What is drawn on the map |
| `web/place.js`, `sections.js`, `drive.js` | The cards |

## HTTP API

| Route | Response |
|---|---|
| `/api/map?home=shimla` | Every place with its forecast, and all roads. `home` is optional |
| `/api/drive?from=shimla&to=narkanda` | Road, time, and the places on the way |
| `/api/place/<part>?id=manali` | `for_place` of `news`, `things`, `hotels` or `road_stops` |
| `/api/view/<part>?box=77,32,77.5,32.5` | `in_view` of `hotels` or `road_stops`: west, south, east, north, at most 0.5 degrees. Not used by the page |
| `/api/drive/stops?from=shimla&to=narkanda` | `road_stops.along` |

The last three can be slow. They answer `{"state": "working"}` until the result is ready, so ask again every second.
Then they answer `{"state": "done", "data": …}` or `{"state": "failed", "message": …}`. A lookup that nobody has
asked about for 5 seconds is dropped if it has not started.
