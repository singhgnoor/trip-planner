# Helping out

Ideas, corrections and code are welcome. Places you know well are especially useful: a missing village, a wrong
height, or a road that shuts earlier than the map says.

1. Set the project up as in the [README](README.md#with-git-by-hand), and read [docs/DESIGN.md](docs/DESIGN.md).
2. Make your change in the folder it belongs to. Keep the parts independent.
3. Run all the tests. They need no network and no keys, and GitHub runs them too.

   ```powershell
   .venv\Scripts\python.exe run_tests.py
   ```
4. Open a pull request that says what changed and how you checked it.

## House rules

- Simple, readable code. Comments explain why, not what.
- Never invent data. Every fact on the map needs a source that allows this use, and its credit must be shown.
- Respect the free services: read the cache first, one request at a time, and keep the daily limits.
- Text from outside, such as headlines and hotel names, goes on the page as text, never as HTML.
- Never commit `.env`, a key or a cache.

## Making a release

1. Add the version and its changes at the top of `CHANGELOG.md`, and commit.
2. Run `.venv\Scripts\python.exe release\build.py`. It makes `dist\trip-planner-<version>.zip` from committed files
   only, and stops if a key or cache got in.
3. Unzip it into an empty folder, double-click `start.bat` and look at a place and a drive.
