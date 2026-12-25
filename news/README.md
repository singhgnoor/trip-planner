# News

Recent headlines for a place, with road closures and landslides first, then snow.

```powershell
.venv\Scripts\python.exe news\news.py shimla
.venv\Scripts\python.exe news\news.py shimla --sample   # made-up data, no key needed
.venv\Scripts\python.exe news\test_news.py              # tests, no network
```

Needs a free key from [gnews.io](https://gnews.io). Put it in `.env` at the top of the project:

```
GNEWS_KEY=your_key
```

## How it works

- It asks for the place first. With fewer than 3 stories it adds the district, then the state. Each story says which level it is for.
- Answers are kept in `news/cache/` for 6 hours, empty ones too. Neighbouring places share the district and state answers.
- One click costs 0 to 3 GNews calls. It stops at 90 a day; the free limit is 100.
- When offline or out of calls, it shows the saved news and says how old it is.
- News about another place with the same name is dropped. Names of up to 5 letters, and the ones in `config.json` under `ambiguous_names`, must also mention the district or state.

## From Python

`news.for_place("shimla")` returns:

| Field | Meaning |
|---|---|
| `place_id` | The id asked for |
| `level` | Smallest level that had news: `place`, `district`, `state`, or `None` |
| `articles` | Up to 10, best first. Each has `title`, `source`, `date` (UTC), `link`, `description`, `topics`, `level`, `area` |
| `fetched_at` | When the oldest part was downloaded (UTC) |
| `stale` | `True` when saved news is shown because a download failed |
| `sample` | `True` only when `sample=True` was passed |
| `messages` | Text to show the user, such as a missing key |
| `credit` | Must be shown wherever the news is shown |

`topics` holds any of `road`, `landslide`, `snow`, `weather`, `festival`, `travel`. An unknown id raises `KeyError`.

## Sources and limits

- [GNews](https://gnews.io/docs) free plan: non-commercial use, 100 calls a day, 10 stories a call, 12 hours behind, last 30 days. So it is not live road status.
- District names © OpenStreetMap contributors, from Nominatim. Asked once per place, then kept.
- `samples/` is invented data in the same layout, for testing only.
