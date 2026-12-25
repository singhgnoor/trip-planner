# Trip planner

**Where is it snowing, when, how far is it, and what else is on that road?**
One 3D map of the North Indian mountains that answers all four, for 238 places from Kashmir to Arunachal.

![The map: 3D mountains, roads from Jalandhar, and coloured dots showing how much snow is due at each place](docs/map.jpg)

It runs on your own computer and opens in your browser. It is free and needs no account.

## Why it exists

It started with a simple wish: to drive from Jalandhar into the mountains and be there when it snows. That
meant checking the weather for one hill station, then the next, then the next, and then working out for each
one how far it was, whether its road was open, and what lay beyond it. This map puts those answers in one place.

## What it does

- **Snow, at a glance.** Every place shows its total snow for the next 10 days and the drive time from home.
  Clouds drift over places with snow due today or tomorrow.
- **A card for each place.** Click a dot to see snow and temperature day by day, and what you reach if you
  drive on, with the snow there too.
- **What is happening there.** Recent news with dates, treks, lakes, waterfalls and temples, places to stay,
  fuel pumps, hospitals, ATMs and more.
- **Plan a drive.** Pick a start and an end. You get the road, the time, the snow at each place on the way,
  the stops in driving order, and a warning for any stretch over 40 km with no fuel pump on the map.
- **Winter roads.** Roads that are usually shut at this time of year are red.
- **It remembers.** Everything you look at is saved, so it is quick next time and still opens offline.

| Click a place | Plan a drive |
|---|---|
| ![The card for Manali, with its forecast and hotels as dots on the map](docs/place.jpg) | ![The drive from Shimla to Narkanda, with a fuel warning](docs/drive.jpg) |

## Start it on Windows

1. **Get Python**, if you do not have it: download it from [python.org](https://www.python.org/downloads/)
   and tick **Add python.exe to PATH** in the installer. You need version 3.11 or newer.
2. **Get the planner**: download `trip-planner-….zip` from the
   [Releases page](https://github.com/singhgnoor/trip-planner/releases). Right-click it, choose
   **Extract All**, and open the new folder.
3. **Double-click `start.bat`.** If Windows says it protected your PC, that is because the file is not signed.
   You can open it in Notepad to read what it does, then choose **More info** and **Run anyway**.

The first start sets itself up, which takes a minute or two. Then your browser opens the map at
<http://127.0.0.1:8000>. Keep the black window open while you use it, and close it to stop.

The mountains sharpen over the first few seconds as pictures download. They are saved, so later starts are faster.

### macOS and Linux

In a terminal, inside the folder, run `sh start.sh`. This has not been tried by hand on either system yet. If it
does not work for you, please open an issue.

### With Git, by hand

```powershell
git clone https://github.com/singhgnoor/trip-planner.git
cd trip-planner
python -m venv .venv
.venv\Scripts\python.exe -m pip install -r requirements.txt
.venv\Scripts\python.exe planner\server.py --open
```

## Add keys, if you want more

Everything except news and hotel prices works without a key. To add one, copy `.env.example`, name the copy
`.env`, and put your key after the `=` sign. Then restart the planner. Never share your `.env` file.

| Key | What it adds | How to get it |
|---|---|---|
| `GNEWS_KEY` | News for each place | Free, from [gnews.io](https://gnews.io). Confirm your email, then copy the key from your dashboard |
| `LITEAPI_KEY` | Hotel prices | Needs an account with a payment card. Read [hotels/RESEARCH.md](hotels/RESEARCH.md) first. **Never tested with a real key** |

## The native Windows map (optional)

There is also a Windows app with the same places, roads, cards and snow clouds, written in Rust. It adds a search box and
a filter for places within a chosen number of hours from home. It gets its data from this planner, and starts it if needed.

It is not in the download. You need the repository, [Rust](https://rustup.rs), and one run of `weather/build_terrain.py`,
which makes about 360 MB of mountain data. Everyone has to make their own, because the licence of the satellite photo does
not allow sharing it. The [snowmap README](https://github.com/singhgnoor/trip-planner/blob/master/snowmap/README.md) has
the setup and controls.

## Make it yours

**Change the home town.** Open **Home town** in the left panel and choose yours. Drive times then start there,
and your browser remembers it. To change it for every browser, edit `home` in `weather/config.json`.

**Add a place.** This takes two small edits and one command. For example, to add Ludhiana:

1. Add a line at the end of `places/locations.jsonl`. The `id` must be new, in small letters without spaces.
   `type` is `hill`, `town`, `pass`, `lake`, `junction`, or `hub` for a city on fast roads.

   ```json
   {"id":"ludhiana","name":"Ludhiana","state":"Punjab","lat":30.9010,"lon":75.8573,"elevation_m":247,"type":"hub"}
   ```
2. Connect it to a road in `places/routes.json`, inside `routes`. List the stops from the plains upwards.

   ```json
   {"id": "ludhiana-jalandhar", "name": "Ludhiana - Jalandhar", "stops": ["ludhiana", "jalandhar"]},
   ```
3. Work out the new road, then restart the planner:

   ```powershell
   .venv\Scripts\python.exe places\build_roads.py
   ```

## If something goes wrong

| What you see | What to do |
|---|---|
| "Python 3.11 or newer was not found" | Install Python from python.org with **Add python.exe to PATH** ticked, then try again |
| "Port 8000 is busy" | The planner may already be open: try <http://127.0.0.1:8000>. Or, in a terminal inside the folder, run `.\start.bat --port 8010` |
| "The setup did not finish" | Check your internet, delete the `.venv` folder and start again. Do the same if you moved the folder |
| "The planner is not answering" | Its black window was closed. Start it again |
| Hotels or stops stay on "Looking…", or "The free OpenStreetMap service is busy" | That shared service is often slow. Wait a minute and press **Try again** |
| The map is not smooth | Under **What to show on the map**, turn off the snow clouds. Check that your browser uses graphics acceleration |
| A place shows "no forecast" | The weather service was out of reach. Reload the page once you are online |

## Know its limits

Please read these before you trust it with a trip.

- **It does not know whether a road is open today.** Red roads show the usual winter pattern, by month. Check with
  the police, the BRO or locals before you leave.
- **Drive times are estimates.** They assume no snow, traffic or stops, and at most 40 km/h on average in the hills.
- **Forecasts change**, most of all beyond a few days. Mountain weather differs from one valley to the next.
- **The map can miss things.** Hotels, pumps and hospitals come from OpenStreetMap, which volunteers make. It does
  not know if a pump is shut or dry. Never plan fuel on it alone.
- **News is limited and late.** GNews's free plan runs 12 hours behind and allows 100 calls a day. One click uses up to 3.
- **Hotel prices are off.** They need a production key from LiteAPI, and that code has only run on made-up answers.
- **The satellite photo is from 2020**, with its old snow painted out. The white you see is the forecast, not a photo.
- **Personal, non-commercial use only.** The free weather, news and satellite services require this.

## What it sends, and where

The planner has no tracking and only answers your own computer. To get its data it asks the services below about the
places you look at. Your keys go only to the service they belong to.

## Credits

| Data | Source | Terms |
|---|---|---|
| Weather | [Open-Meteo](https://open-meteo.com/) | CC BY 4.0; free service for non-commercial use |
| Satellite photo | [EOxCloudless](https://cloudless.eox.at) by EOX IT Services GmbH (contains modified Copernicus Sentinel data 2020), old snow removed | Non-commercial use, with credit |
| Mountains | [Terrain Tiles](https://github.com/tilezen/joerd/blob/master/docs/attribution.md) by Mapzen, from SRTM and others | See the link for every source |
| Hotels, stops, sights, districts | © [OpenStreetMap contributors](https://www.openstreetmap.org/copyright), through Overpass and Nominatim | ODbL |
| Roads | © OpenStreetMap contributors, through [OSRM](https://project-osrm.org/) | ODbL |
| Descriptions of sights | [Wikipedia](https://en.wikipedia.org), [Wikivoyage](https://en.wikivoyage.org), [Wikidata](https://www.wikidata.org) | CC BY-SA 4.0; Wikidata is CC0 |
| News | [GNews](https://gnews.io) | Free plan: non-commercial use |
| 3D map software | [MapLibre GL JS](https://maplibre.org/) | BSD 3-Clause |

## Look inside

| Folder | What it holds |
|---|---|
| [`planner/`](planner/README.md) | The page and the small web server that join everything |
| [`places/`](places/README.md) | The shared list of places, roads and winter closures |
| [`weather/`](weather/README.md) | Snow forecasts, drive times and map pictures |
| [`news/`](news/README.md) | Recent news for a place |
| [`things_to_do/`](things_to_do/README.md) | Treks, waterfalls, lakes and sights |
| [`hotels/`](hotels/README.md) | Places to stay |
| [`road_stops/`](road_stops/README.md) | Fuel, food, help and other stops |

[docs/DESIGN.md](docs/DESIGN.md) explains how it works and why. [CONTRIBUTING.md](CONTRIBUTING.md) is for anyone who
wants to help, and [CHANGELOG.md](CHANGELOG.md) lists what changed.
