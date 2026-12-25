"""Make the Windows download for a GitHub release:  .venv\\Scripts\\python.exe release\\build.py

It holds the native app, the planner's committed files, a Python of its own and the mountain data, so nothing has to be
installed. Keys, caches and other local files cannot get in, and the result is checked for them.
The version is the newest one in CHANGELOG.md. The result goes in dist/, which git ignores.

Needs Rust, the packages in .venv, and the output of weather/build_terrain.py.
To release: add the version to CHANGELOG.md and snowmap/Cargo.toml, commit, run this, then try the extracted zip before
publishing it with notes in release/notes-<version>.md.
"""
import hashlib
import json
import os
import re
import shutil
import subprocess
import sys
import urllib.request
import zipfile
from pathlib import Path

ROOT = Path(__file__).parent.parent
DIST = ROOT / "dist"
APP = ROOT / "snowmap"
WANTED = ["README.md", "CHANGELOG.md", "LICENSE", ".env.example", "docs", "planner", "places", "weather", "news",
          "things_to_do", "hotels", "road_stops", "snowmap/README.md", "snowmap/assets"]
NOT_WANTED = ["weather/build_terrain.py", "weather/fetch-weather.py"]  # for making the mountain data, and a first try
FORBIDDEN = re.compile(r"(^|/)(\.env|\.venv|\.git|\.idea|\.claude|cache|__pycache__)(/|$)")
TARGET = "x86_64-pc-windows-msvc"
PYTHON = "3.13.12"
PYTHON_ZIP = f"https://www.python.org/ftp/python/{PYTHON}/python-{PYTHON}-embed-amd64.zip"
PYTHON_SHA256 = "76f238f606250c87c6beac75dccd35ee99070a13490555936abb6cb64ecce3d0"


def run(*command, **more):
    return subprocess.run(command, cwd=ROOT, check=True, capture_output=True, text=True, encoding="utf-8", **more).stdout


def build_app():
    """The app without this computer's folder names inside, and without needing Microsoft's C++ package."""
    home = Path(os.environ.get("CARGO_HOME", Path.home() / ".cargo"))
    flags = ["-Ctarget-feature=+crt-static", f"--remap-path-prefix={home}=cargo", f"--remap-path-prefix={ROOT}=trip-planner"]
    subprocess.run(["cargo", "build", "--release", "--locked", "--target", TARGET, "--target-dir", APP / "target/dist"],
                   cwd=APP, check=True, env={**os.environ, "CARGO_ENCODED_RUSTFLAGS": "\x1f".join(flags)})
    return APP / "target/dist" / TARGET / "release/snowmap.exe"


def add_python(folder):
    if sys.version_info[:2] != tuple(map(int, PYTHON.split(".")[:2])):
        sys.exit(f"Run this with Python {PYTHON}, because its packages are copied into the download.")
    saved = DIST / Path(PYTHON_ZIP).name
    if not saved.exists():
        with urllib.request.urlopen(PYTHON_ZIP, timeout=60) as reply:
            saved.write_bytes(reply.read())
    if hashlib.sha256(saved.read_bytes()).hexdigest() != PYTHON_SHA256:
        sys.exit(f"{saved} is not the expected file. Delete it and try again.")
    with zipfile.ZipFile(saved) as bundle:
        bundle.extractall(folder)
    # This file is the whole search path: the bundled Python ignores any other Python on the computer.
    next(folder.glob("python*._pth")).write_text(f"python{PYTHON.replace('.', '')[:3]}.zip\n.\npackages\n..\\planner\n")
    shutil.copytree(Path(sys.prefix) / "Lib/site-packages", folder / "packages",
                    ignore=shutil.ignore_patterns("__pycache__", "tests", "*.pyi", "*.lib", "_virtualenv*", "pip*"))


def rust_licences():
    """The licence texts of everything compiled into the app, each printed once."""
    meta = json.loads(run("cargo", "metadata", "--format-version", "1", "--locked", "--filter-platform", TARGET,
                          "--manifest-path", str(APP / "Cargo.toml")))
    used = {node["id"] for node in meta["resolve"]["nodes"]}
    texts, listed = {}, []
    for package in sorted(meta["packages"], key=lambda p: p["name"]):
        if package["id"] not in used or not package["source"]:
            continue
        name = f"{package['name']} {package['version']}"
        listed.append(f"{name}  ({package['license'] or 'see below'})  {package['repository'] or ''}")
        folder = Path(package["manifest_path"]).parent
        for path in sorted(folder.rglob("*")):
            if path.is_file() and re.match(r"(licen[cs]e|copying|notice|copyright|ofl|ufl)", path.name, re.I) and path.suffix != ".rs":
                texts.setdefault(path.read_text(encoding="utf-8", errors="replace").strip(), []).append(name)
    blocks = ["Libraries compiled into snowmap.exe\n", *listed]
    blocks += [f"\n{'=' * 100}\n{', '.join(dict.fromkeys(names))}\n{'=' * 100}\n\n{text}" for text, names in texts.items()]
    return "\n".join(blocks)


def problems(folder):
    """Keys, local files and this computer's folder names must not be in the download."""
    env = ROOT / ".env"
    lines = env.read_text(encoding="utf-8-sig").splitlines() if env.exists() else []
    values = [line.partition("=")[2].strip().strip("\"'") for line in lines if not line.startswith("#")]
    secrets = [value.encode() for value in values if len(value) >= 8] + [str(Path.home()).encode(), Path.home().as_posix().encode()]
    for path in folder.rglob("*"):
        name = path.relative_to(folder).as_posix()
        if FORBIDDEN.search(name):
            yield name
        elif path.is_file() and path.suffix != ".bin" and any(secret in path.read_bytes() for secret in secrets):
            yield f"{name} (holds a key or a personal folder name)"


def main():
    version = re.search(r"^## (\d+\.\d+\.\d+)", (ROOT / "CHANGELOG.md").read_text(encoding="utf-8"), re.M)[1]
    if f'version = "{version}"' not in (APP / "Cargo.toml").read_text(encoding="utf-8"):
        sys.exit(f"snowmap/Cargo.toml does not say version {version}.")
    if run("git", "status", "--porcelain"):
        sys.exit("Some changes are not committed. Commit them first, because only committed files are packed.")
    app = build_app()

    folder = DIST / f"trip-planner-{version}"
    if folder.exists():
        shutil.rmtree(folder)
    folder.mkdir(parents=True)
    committed = DIST / "committed.zip"
    run("git", "archive", "--format=zip", f"--output={committed}", "HEAD", "--", *WANTED, *(f":!{path}" for path in NOT_WANTED))
    with zipfile.ZipFile(committed) as bundle:
        bundle.extractall(folder)
    committed.unlink()
    shutil.copy2(app, folder)
    for name in ("terrain.bin", "east.bin", "horizon.bin"):
        shutil.copy2(APP / "assets" / name, folder / "snowmap/assets")
    add_python(folder / "python")
    (folder / "THIRD-PARTY.txt").write_text(rust_licences(), encoding="utf-8")

    if bad := list(problems(folder)):
        sys.exit(f"These must not be in the download: {', '.join(bad[:10])}")
    out = DIST / f"trip-planner-{version}-windows.zip"
    files = sorted(path for path in folder.rglob("*") if path.is_file())
    with zipfile.ZipFile(out, "w", zipfile.ZIP_DEFLATED, compresslevel=6) as bundle:
        for path in files:
            bundle.write(path, path.relative_to(DIST))
    print(f"{out.relative_to(ROOT)}  {len(files)} files, {out.stat().st_size / 1e6:.0f} MB")


if __name__ == "__main__":
    main()
