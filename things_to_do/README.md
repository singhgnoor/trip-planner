# Things to do

Treks, waterfalls, lakes, viewpoints, peaks, passes, temples, monasteries and ski areas within 25 km of a place.

```powershell
.venv\Scripts\python.exe things_to_do\things.py manali
.venv\Scripts\python.exe things_to_do\things.py manali --all     # not just the first 8 of each kind
.venv\Scripts\python.exe things_to_do\test_things.py             # tests, no network
```

No key is needed. The first look at a place takes about 10 to 20 seconds; after that it is instant for 30 days.

## From Python

`things.for_place("manali")` returns:

| Field | Meaning |
|---|---|
| `place_id`, `radius_km` | What was asked, and how far it looked |
| `things` | Best known first, then nearest. At most 8 of each kind, or all with `everything=True` |
| `found` | How many of each kind there are in all, such as `{"lake": 12}` |
| `fetched_at` | When it was downloaded (UTC), or `None` |
| `stale` | `True` when old saved data is shown because a download failed |
| `messages` | Text to show the user, such as a source that was out of reach |
| `credit` | Must be shown wherever the data is shown |

Each thing has:

| Field | Meaning |
|---|---|
| `name`, `kind` | `kind` is `trek`, `waterfall`, `lake`, `viewpoint`, `peak`, `pass`, `monastery`, `temple`, `gurdwara`, `church`, `mosque` or `ski` |
| `lat`, `lon`, `distance_km` | Straight-line distance; the road or walk is longer |
| `elevation_m` | Or `None` |
| `description`, `description_source` | Or `None` when no source has one |
| `freezes` | For lakes a source says freeze: `text`, `source`, `link`. `None` means no source says so, not that the lake stays open |
| `link`, `sources` | Best page to open, and every source as `name` and `link` |

An unknown id raises `KeyError`. The first call for a place is slow, so run it off the main thread.

## Sources and limits

- [OpenStreetMap](https://www.openstreetmap.org/copyright) (ODbL) through the Overpass API: positions and heights.
- Wikipedia and Wikivoyage (CC BY-SA 4.0), Wikidata (CC0): descriptions, and which lakes freeze.
- Nothing is made up: every entry links to its source. The sources do have mistakes and gaps, mostly for small places.
- Unnamed waterfalls and viewpoints are left out. Mosques, churches and gurdwaras are listed only when more than one source, Wikipedia or Wikivoyage has them.
- The pin of a trek is the middle of the route, not where it starts. It says nothing about difficulty or whether it is open.
- Requests go one at a time, with a stop at 500 a day (about 6 per new place). If a source is out of reach, the rest is shown and it is tried again after an hour.

Settings are in `config.json`.
