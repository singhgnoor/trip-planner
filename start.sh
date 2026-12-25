#!/bin/sh
# Starts the trip planner on macOS or Linux. The first time, it also sets it up in a folder called .venv.
set -e
cd "$(dirname "$0")"
if [ ! -x .venv/bin/python ]; then
  echo "Setting up for the first time. This takes a minute or two and needs internet."
  python3 -m venv .venv
fi
.venv/bin/python -c "import requests, numpy, PIL" 2>/dev/null ||
  .venv/bin/python -m pip install --quiet --disable-pip-version-check -r requirements.txt
exec .venv/bin/python planner/server.py --open "$@"
