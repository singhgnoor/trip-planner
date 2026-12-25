# Architecture

```
 browser (planner/web)
    |  http://127.0.0.1:8000
 planner/  server.py, trip.py, parts.py
    |-- weather/       Open-Meteo, map tiles
    |-- news/          GNews
    |-- things_to_do/  OpenStreetMap, Wikipedia, Wikivoyage, Wikidata
    |-- hotels/        OpenStreetMap, LiteAPI
    |-- road_stops/    OpenStreetMap
    '-- places/        shared list of places and roads
```

## Principles

- **Modules are linked only by place `id`.** They do not import each other; only `planner/` knows them all.
- **Each module runs on its own** from the command line and keeps downloads in its own `cache/`. A failure affects only
  its section of the card. `weather/` and `places/` are required.
- **Missing data is reported.** Old data is labelled with its date, and "not loaded" is never shown as "nothing there".

## Design decisions

**Local server and browser.** There is nothing to host, and API keys stay on the machine. The server listens only on
127.0.0.1 and rejects requests from other websites, which could otherwise use up the daily API limits.

**No web framework.** The server has only a few routes. The dependencies are `requests` for downloads, and `numpy` and
`pillow` for removing old snow from the satellite imagery.

**Polling for slow lookups.** A first lookup can take over a minute, and browsers open only six connections per server,
so waiting requests would block map tiles. The server answers "working" at once and the page polls every second.

**Serialised Overpass requests.** Hotels, stops and sights share one lock in `planner/parts.py`, because Overpass is a
free shared service. Queued lookups are dropped when the user moves to another place.

**Limited area for map dots.** Once the map has been still for 0.7 seconds and is zoomed in, the page requests the four
cached squares around the centre, about 50 km across. Prices are left out because their daily limit is small.

**Caching.** Forecasts and news are kept for 6 hours, OpenStreetMap data for 30 days and map tiles indefinitely. The map
library is downloaded once and verified against a known hash.

**Drive times.** OSRM is too optimistic on hill roads, so the average speed above 500 m is capped at 40 km/h. Roads that
are usually closed are used only when there is no alternative.

## Rendering performance

- Dots, labels and roads are map layers, not HTML elements, which would each have to move on every frame.
- Terrain heights are never looked up while drawing. Doing so for the snow clouds cost 24 ms per frame.
- Clouds have their own canvas, so their movement does not redraw the 3D map.
- The pixel ratio is capped at 1.5 and drops further on slow machines.
- Hotels, stops and sights share one map source, which is emptied before a flight. Cards are filled after landing.
- After a flight the camera takes the real ground height, which shifts the view. `makePilot` in `map.js` smooths this.

Measured on 25 December 2026 at 2880x1800 on a Radeon 780M, in headless Chrome, over twelve flights between Manali and
Shimla per version. Values are medians, with the range in brackets. Other programs were running, and a visible browser
window was not measured.

| | Snow map only | All modules |
|---|---|---|
| Browser work per frame | 14.6 ms (12.4 to 18.9) | 15.5 ms (12.6 to 17.3) |
| Frames slower than 33 ms | 2.0% (0 to 5.7) | 0.9% (0 to 7.5) |

## Native client

`snowmap/` is an optional Windows client in Rust. It contains no trip logic and uses the same `/api/map` and
`/api/place/` routes as the page, so changes to those routes must stay backward compatible. See its
[README](https://github.com/singhgnoor/trip-planner/blob/master/snowmap/README.md).

It was measured at about 119 frames per second on an RTX 5060 and 115 on a Radeon 780M, at 2880x1800 with a 120 Hz limit.
Its terrain files, `terrain.bin` and `horizon.bin`, contain EOX imagery and must not be redistributed.
