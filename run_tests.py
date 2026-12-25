"""Run every part's tests, each on its own, as the parts do not depend on each other. No network or keys needed."""
import subprocess
import sys
from pathlib import Path

ROOT = Path(__file__).parent
tests = sorted(ROOT.glob("*/test_*.py"))
running = [(path, subprocess.Popen([sys.executable, str(path)], stdout=subprocess.PIPE, stderr=subprocess.STDOUT, text=True))
           for path in tests]
failed = []
for path, process in running:
    output = process.communicate()[0]
    print(f"{'ok    ' if process.returncode == 0 else 'FAILED'}  {path.relative_to(ROOT).as_posix()}")
    if process.returncode:
        print(output)
        failed.append(path)
sys.exit(f"{len(failed)} of {len(tests)} test files failed" if failed or not tests else 0)
