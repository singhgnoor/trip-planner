# How it fits together

```
 browser (planner/web)
    |  asks http://127.0.0.1:8000
 planner/  server.py, trip.py, parts.py
    |-- weather/       Open-Meteo, map tiles
    |-- news/          GNews
    |-- things_to_do/  OpenStreetMap, Wikipedia, Wikivoyage, Wikidata
    |-- hotels/        OpenStreetMap, LiteAPI
    |-- road_stops/    OpenStreetMap
    '-- places/        the list they all share
```

## Rules

- **A place `id` is the only link between parts.** No part imports another; only `planner/` knows them all.
- **Each part works alone** from the command line, writes only in its own folder and keeps downloads in its own
  `cache/`. If one breaks, only its section of the card says so. `weather/` and `places/` are the base: without
  them there is no map.
- **Say what is not known.** Old data is labelled with its date. "Not loaded" is never shown as "nothing there".

## Choices, and why

**A local web server and a browser.** Nothing to host or pay for, keys stay on your computer, and the browser is
already good at 3D. The server listens only on this computer and refuses questions from other websites, which could
otherwise use up your daily limits.

**Python without a web framework.** The server has a handful of addresses. Three packages are enough: `requests` for
downloads, `numpy` and `pillow` for painting out old snow.

**Slow lookups are asked about again, not waited for.** A first lookup can take over a minute. A browser opens only
six connections to one server, so four waiting sections would leave the map without pictures. The server therefore
answers "working" at once, and the page asks again every second.

**One question at a time to OpenStreetMap.** Hotels, stops and things to do all use the free Overpass service.
`planner/parts.py` gives them one shared lock. A lookup drops out of the queue when you have moved on to another place.

**Dots load for a small area.** After the map has been still for 0.7 seconds, and only when zoomed in, the page asks
for the four saved squares around the middle, about 50 km across. Prices are left out there, because their daily limit is small.

**Everything is cached.** Forecasts for 6 hours, news 6 hours, map data 30 days, map pictures for good. The map library is
downloaded once and checked against a known fingerprint.

**Drive times** come from OSRM, which is too optimistic on hill roads. Above 500 m the average speed is capped at
40 km/h. Roads that are usually shut are used only when there is no other way.

## Keeping the map smooth

- Dots, names and roads are map layers. HTML elements would each have to be moved on every frame.
- Nothing looks up terrain heights while drawing. Doing so for the snow clouds once cost 24 ms a frame; their known
  heights are used instead. The clouds have their own canvas, so their drift never redraws the 3D map.
- Pictures are drawn at 1.5 times normal sharpness at most, and lower if the computer cannot keep up.
- After a flight the camera takes the real ground height, which shifts the view. `makePilot` in `map.js` glides the last bit.

- All hotels, stops and sights share one map source, and it is emptied before a flight. Card lists are filled after landing.

Measured on 25 December 2026 at 2880x1800 on a Radeon 780M, in headless Chrome: twelve flights between Manali and Shimla
on the old snow-only map and twelve on this one, taking turns. Middle value, with the lowest and highest in brackets:

| | Snow-only map | With everything joined |
|---|---|---|
| Browser work per frame | 14.6 ms (12.4 to 18.9) | 15.5 ms (12.6 to 17.3) |
| Frames slower than 33 ms | 2.0% (0 to 5.7) | 0.9% (0 to 7.5) |

So joining the parts made no clear difference. Other programs were open, which is why single flights vary so much. A
visible browser window was not measured.

## The native map

`snowmap/` is an optional Windows app in Rust. It holds no trip logic: it asks the same `/api/map` and `/api/place/`
addresses as the page, so both always agree. Those addresses must therefore stay stable; adding fields is fine. Its own
[README](https://github.com/singhgnoor/trip-plannar/blob/master/snowmap/README.md) covers its design.

Its author measured about 119 frames a second on an RTX 5060 and 115 on a Radeon 780M, at 2880x1800 with a 120 Hz limit.
`terrain.bin`, its mountain data, contains EOX pictures and must never be put in a download.
