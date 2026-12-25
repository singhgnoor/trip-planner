<img src="docs/logo.png" alt="Trip planner logo: a snowman" width="96">

# Trip planner

[![Tests](https://github.com/singhgnoor/trip-planner/actions/workflows/tests.yml/badge.svg)](https://github.com/singhgnoor/trip-planner/actions/workflows/tests.yml)

A 3D map of 238 places in the North Indian mountains, with 10-day snow forecasts, drive times, and hotels, fuel and
sights around each place. It is a native Windows app written in Rust, backed by a small local Python service that also
serves a browser version.

![3D map with roads from Jalandhar and dots showing the snow forecast at each place](docs/map.jpg)

| Hotels around Manali | Drive planner (browser version) |
|---|---|
| ![A hotel in Manali marked with a pin, with its details and the list of hotels](docs/place.jpg) | ![Drive from Shimla to Narkanda, with a fuel warning](docs/drive.jpg) |

## Features

- 10-day snow and temperature forecast for every place
- Hotels, treks, lakes, temples, fuel and medical stops around a place, marked on the map
- Recent news near each place
- Drive times from home, and the snow further along the road
- Roads that usually close in winter, marked by month
- Local caching, with offline use of saved data
- Browser version only: routes between any two connected places, with stops in driving order and warnings for gaps of over
  40 km between fuel pumps

## Quick start

Requires 64-bit Windows 10 or 11 and a graphics card that supports Vulkan or DirectX 12.

Download the zip from the [releases page](https://github.com/singhgnoor/trip-planner/releases), extract it and run
`snowmap.exe`. Python and the terrain data are included. Controls are listed in the [app's README](snowmap/README.md).

### Browser version

Requires Python 3.11 or newer.

```sh
git clone https://github.com/singhgnoor/trip-planner.git
cd trip-planner
```

Run `start.bat` on Windows or `sh start.sh` on macOS and Linux. Either one creates a virtual environment, installs the
dependencies and opens <http://127.0.0.1:8000>. Use `--port` to change the port. `start.sh` has not been tested yet.

To build the app from source, see its [README](snowmap/README.md).

## Configuration

The API key is optional. Copy `.env.example` to `.env` to set it.

| Setting | Purpose |
|---|---|
| `GNEWS_KEY` in `.env` | News, from [GNews](https://gnews.io) |
| `home` in `weather/config.json` | Default starting point for drive times |

## Limitations

- Road closures are typical winter patterns, not live status.
- Drive times are estimates and do not account for snow or traffic.
- OpenStreetMap data can be incomplete. Do not rely on it alone for fuel or medical help.

## Project structure

| Folder | Contents |
|---|---|
| [`snowmap/`](snowmap/README.md) | Native Windows app |
| [`planner/`](planner/README.md) | Local service and browser interface |
| [`places/`](places/README.md) | Places, roads and winter closures |
| [`weather/`](weather/README.md) | Forecasts, drive times and map tiles |
| [`news/`](news/README.md) | News |
| [`things_to_do/`](things_to_do/README.md) | Treks and sights |
| [`hotels/`](hotels/README.md) | Hotels |
| [`road_stops/`](road_stops/README.md) | Fuel and other stops |

The architecture is described in [docs/DESIGN.md](docs/DESIGN.md). Run the tests with `python run_tests.py`.

## Data sources and attribution

The Open-Meteo, EOX and GNews services used here are limited to non-commercial use.

| Data | Source | Licence |
|---|---|---|
| Weather | [Open-Meteo](https://open-meteo.com/) | CC BY 4.0 |
| Satellite imagery | [EOxCloudless](https://cloudless.eox.at) by EOX IT Services GmbH (contains modified Copernicus Sentinel data 2020), old snow removed | CC BY-NC-SA 4.0 |
| Terrain | [Terrain Tiles](https://github.com/tilezen/joerd/blob/master/docs/attribution.md) by Mapzen, from SRTM and others | See source |
| Hotels, stops, sights, districts | © [OpenStreetMap contributors](https://www.openstreetmap.org/copyright), via Overpass and Nominatim | ODbL |
| Roads | © OpenStreetMap contributors, via [OSRM](https://project-osrm.org/) | ODbL |
| Descriptions | [Wikipedia](https://en.wikipedia.org), [Wikivoyage](https://en.wikivoyage.org), [Wikidata](https://www.wikidata.org) | CC BY-SA 4.0; Wikidata CC0 |
| News | [GNews](https://gnews.io) | Free plan terms |
| Map library | [MapLibre GL JS](https://maplibre.org/) | BSD 3-Clause |

## License

The code is available under the [MIT License](LICENSE). Third-party data and services keep the terms listed above;
the terrain files in releases are under [CC BY-NC-SA 4.0](snowmap/assets/LICENSE.md).
