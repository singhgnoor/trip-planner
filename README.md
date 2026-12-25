# Trip planner

[![Tests](https://github.com/singhgnoor/trip-planner/actions/workflows/tests.yml/badge.svg)](https://github.com/singhgnoor/trip-planner/actions/workflows/tests.yml)

A 3D map of 238 places in the North Indian mountains, with 10-day snow forecasts, drive times, and hotels, fuel and
sights along the way. It runs locally as a small Python server with a browser interface.

![3D map with roads from Jalandhar and dots showing the snow forecast at each place](docs/map.jpg)

| Place card | Drive |
|---|---|
| ![Forecast card for Manali, with hotels on the map](docs/place.jpg) | ![Drive from Shimla to Narkanda, with a fuel warning](docs/drive.jpg) |

## Features

- 10-day snow and temperature forecast for every place
- Routes between connected places, with drive time and the snow expected on the way
- Fuel, food, medical and other stops in driving order, with warnings for gaps of over 40 km between fuel pumps
- Hotels, treks, lakes, temples and recent news near each place
- Roads that usually close in winter, marked by month
- Local caching, with offline use of saved data

## Quick start

Requires Python 3.11 or newer.

```sh
git clone https://github.com/singhgnoor/trip-planner.git
cd trip-planner
```

Run `start.bat` on Windows or `sh start.sh` on macOS and Linux. Either one creates a virtual environment, installs the
dependencies and opens <http://127.0.0.1:8000>. Use `--port` to change the port. `start.sh` has not been tested yet.

A packaged version is on the [releases page](https://github.com/singhgnoor/trip-planner/releases).

## Configuration

API keys are optional. Copy `.env.example` to `.env` to set them.

| Setting | Purpose |
|---|---|
| `GNEWS_KEY` in `.env` | News, from [GNews](https://gnews.io) |
| `LITEAPI_KEY` in `.env` | Hotel prices, from LiteAPI. Not yet tested with a production key; see [the notes](hotels/RESEARCH.md) |
| `home` in `weather/config.json` | Default starting point for drive times |

## Native Windows client

[`snowmap`](https://github.com/singhgnoor/trip-planner/blob/master/snowmap/README.md) is an optional desktop client
written in Rust with Bevy. It uses the same local API and is built from source.

## Limitations

- Road closures are typical winter patterns, not live status.
- Drive times are estimates and do not account for snow or traffic.
- OpenStreetMap data can be incomplete. Do not rely on it alone for fuel or medical help.

## Project structure

| Folder | Contents |
|---|---|
| [`planner/`](planner/README.md) | Web server and browser interface |
| [`places/`](places/README.md) | Places, roads and winter closures |
| [`weather/`](weather/README.md) | Forecasts, drive times and map tiles |
| [`news/`](news/README.md) | News |
| [`things_to_do/`](things_to_do/README.md) | Treks and sights |
| [`hotels/`](hotels/README.md) | Hotels and prices |
| [`road_stops/`](road_stops/README.md) | Fuel and other stops |

The architecture is described in [docs/DESIGN.md](docs/DESIGN.md). Run the tests with `python run_tests.py`.

## Data sources and attribution

The Open-Meteo, EOX and GNews services used here are limited to non-commercial use.

| Data | Source | Licence |
|---|---|---|
| Weather | [Open-Meteo](https://open-meteo.com/) | CC BY 4.0 |
| Satellite imagery | [EOxCloudless](https://cloudless.eox.at) by EOX IT Services GmbH (contains modified Copernicus Sentinel data 2020), old snow removed | Non-commercial, with attribution |
| Terrain | [Terrain Tiles](https://github.com/tilezen/joerd/blob/master/docs/attribution.md) by Mapzen, from SRTM and others | See source |
| Hotels, stops, sights, districts | © [OpenStreetMap contributors](https://www.openstreetmap.org/copyright), via Overpass and Nominatim | ODbL |
| Roads | © OpenStreetMap contributors, via [OSRM](https://project-osrm.org/) | ODbL |
| Descriptions | [Wikipedia](https://en.wikipedia.org), [Wikivoyage](https://en.wikivoyage.org), [Wikidata](https://www.wikidata.org) | CC BY-SA 4.0; Wikidata CC0 |
| News | [GNews](https://gnews.io) | Free plan terms |
| Map library | [MapLibre GL JS](https://maplibre.org/) | BSD 3-Clause |
