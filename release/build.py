"""Make the download for a GitHub release:  python release/build.py

It packs only committed files, so keys, caches and saved map tiles cannot get in, and then checks that.
The version is the newest one in CHANGELOG.md. The result goes in dist/, which git ignores.

To release: add the version to CHANGELOG.md, commit, run this, then try the extracted zip with start.bat before
publishing it with notes in release/notes-<version>.md.
"""
import re
import subprocess
import sys
import zipfile
from pathlib import Path

ROOT = Path(__file__).parent.parent
WANTED = ["README.md", "CHANGELOG.md", ".env.example", "requirements.txt", "start.bat", "start.sh",
          "run_tests.py", "docs", "planner", "places", "weather", "news", "things_to_do", "hotels", "road_stops"]
NOT_WANTED = ["weather/build_terrain.py", "weather/fetch-weather.py"]  # for the native map, and a first try
FORBIDDEN = re.compile(r"(^|/)(\.env|\.venv|\.git|\.idea|\.claude|cache|__pycache__|snowmap)(/|$)|(terrain|horizon)\.bin$")  # they hold EOX pictures, which may not be passed on


def git(*command):
    return subprocess.run(["git", *command], cwd=ROOT, check=True, capture_output=True, text=True).stdout


def main():
    version = re.search(r"^## (\d+\.\d+\.\d+)", (ROOT / "CHANGELOG.md").read_text(encoding="utf-8"), re.M)[1]
    if git("status", "--porcelain"):
        sys.exit("Some changes are not committed. Commit them first, because only committed files are packed.")
    wanted = WANTED + [name for name in ("LICENSE", "LICENSE.md", "LICENSE.txt") if (ROOT / name).exists()]
    out = ROOT / "dist" / f"trip-planner-{version}.zip"
    out.parent.mkdir(exist_ok=True)
    git("archive", f"--prefix=trip-planner-{version}/", f"--output={out}", "HEAD", "--",
        *wanted, *(f":!{path}" for path in NOT_WANTED))

    with zipfile.ZipFile(out) as bundle:
        names = bundle.namelist()
        bad = [name for name in names if FORBIDDEN.search(name)]
        # A key would be a long value after its name, as in GNEWS_KEY=...
        bad += [name for name in names if re.search(rb"_KEY=[A-Za-z0-9_-]{12,}", bundle.read(name))]
    if bad:
        out.unlink()
        sys.exit(f"These must not be in the download: {', '.join(bad)}")
    print(f"{out.relative_to(ROOT)}  {len(names)} files, {out.stat().st_size / 1e6:.1f} MB")


if __name__ == "__main__":
    main()
