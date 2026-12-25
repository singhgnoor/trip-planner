# Trip planner

Where to go in the North Indian mountains, what the weather will do, and what is there.

| Folder | What it holds |
|---|---|
| `places/` | The shared list of places, highways and road times. Every other part reads this. |
| `weather/` | Snow forecasts and the web map. |
| `snowmap/` | The native Windows map, in Rust. |
| `news/` | Recent news for a place. |
| `things_to_do/` | Treks, waterfalls, lakes and sights near a place. |

Rules that keep the parts apart:

- `places/locations.jsonl` is the only link between parts. Refer to a place by its `id`.
- A part writes only inside its own folder, and keeps downloads in its own `cache/`, which git ignores.
- Keys live in `.env`, which git ignores.

## Run

```powershell
uv pip install -r weather/requirements.txt
.venv\Scripts\python.exe weather\snow.py --from shimla
.venv\Scripts\python.exe weather\server.py
```

The map is then at http://127.0.0.1:8000. After editing `places/`, run `places\build_roads.py`.
