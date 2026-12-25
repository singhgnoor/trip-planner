"""Loads the separate parts of the planner, and runs their slow lookups in the background.

Each part works on its own. If one cannot be loaded, only its own section of the page says so.
"""
import importlib
import sys
import threading
import time
from pathlib import Path

ROOT = Path(__file__).parent.parent
FOLDERS = {"news": "news", "things": "things_to_do", "hotels": "hotels", "road_stops": "road_stops"}
NOT_WANTED_AFTER = 5  # seconds without a question from the page
current = threading.local()  # the job that this thread is working on


class NotWanted(Exception):
    """The page has moved on, so the lookup was dropped before it started."""


class Gate:
    """A lock that stops waiting when nobody wants the answer any more.

    Without it, clicking ten places would leave ten lookups queueing for the free map service.
    """

    def __init__(self):
        self.lock = threading.Lock()

    def __enter__(self):
        job = getattr(current, "job", None)
        while not self.lock.acquire(timeout=0.5):
            if job and job.forgotten():
                raise NotWanted
        if job and job.forgotten():
            self.lock.release()
            raise NotWanted

    def __exit__(self, *_):
        self.lock.release()


class Job:
    def __init__(self, work):
        self.work, self.answer = work, None
        self.started = self.asked = time.monotonic()
        self.done = threading.Event()
        threading.Thread(target=self.run, daemon=True).start()

    def run(self):
        current.job = self
        try:
            self.answer = {"state": "done", "data": self.work()}
        except NotWanted:
            pass
        except ValueError as error:  # the parts use this for questions they cannot answer
            self.answer = {"state": "failed", "message": str(error)}
        except Exception as error:
            print(f"A lookup failed: {error!r}", flush=True)
            self.answer = {"state": "failed", "message": f"Something went wrong ({type(error).__name__})."}
        finally:
            self.done.set()

    def forgotten(self):
        return time.monotonic() - self.asked > NOT_WANTED_AFTER


class Jobs:
    """Slow lookups. The page asks again every second instead of holding a connection open,

    because a browser allows only six connections, and the map needs those for its pictures.
    """

    def __init__(self):
        self.jobs, self.lock = {}, threading.Lock()

    def ask(self, key, work, wait=0.3):
        with self.lock:
            self.jobs = {k: j for k, j in self.jobs.items() if not (j.done.is_set() and j.forgotten())}
            job = self.jobs.get(key)
            if job is None:
                job = self.jobs[key] = Job(work)
            job.asked = time.monotonic()
        if job.done.wait(wait):
            with self.lock:
                if self.jobs.get(key) is job:
                    del self.jobs[key]  # the parts keep their own saved copies
            if job.answer:
                return job.answer
        return {"state": "working", "seconds": round(time.monotonic() - job.started)}


def load(name, folder):
    """Import one part, or return None and say why."""
    path = str(ROOT / folder)
    if path not in sys.path:
        sys.path.insert(0, path)
    try:
        return importlib.import_module(name)
    except Exception as error:
        print(f"The part in {folder}/ could not be loaded: {error!r}", flush=True)
        return None


def load_all():
    parts = {name: load(name, folder) for name, folder in FOLDERS.items()}
    # These three ask the same free service (Overpass), which wants one question at a time.
    openstreetmap = Gate()
    for name, lock in (("hotels", "LOCK"), ("road_stops", "LOCK"), ("things", "OVERPASS_LOCK")):
        if parts[name]:
            setattr(parts[name], lock, openstreetmap)
    for name in ("news", "things"):
        if parts[name]:
            parts[name].LOCK = Gate()
    return parts
