"""Tests for the planner itself, with made-up answers. No network:  python planner/test_planner.py"""
import functools
import http.client
import json
import threading
import time
import unittest
from unittest import mock

import requests

import parts
import server
import trip

snow, PLACES = trip.snow, trip.snow.load_places()


def wait_for(ask):
    for _ in range(100):
        answer = ask()
        if answer["state"] != "working":
            return answer
        time.sleep(0.02)
    raise AssertionError("no answer")


class JobTests(unittest.TestCase):
    def test_slow_work_says_working_then_done_and_runs_once(self):
        jobs, ready, runs = parts.Jobs(), threading.Event(), []

        def work():
            runs.append(1)
            ready.wait(5)
            return "found"
        self.assertEqual(jobs.ask("a", work, wait=0)["state"], "working")
        self.assertEqual(jobs.ask("a", work, wait=0)["state"], "working")
        ready.set()
        self.assertEqual(wait_for(lambda: jobs.ask("a", work, wait=0.1)), {"state": "done", "data": "found"})
        self.assertEqual(len(runs), 1)

    def test_a_crash_is_reported_without_details(self):
        with mock.patch("builtins.print"):
            answer = wait_for(lambda: parts.Jobs().ask("a", lambda: {}["secret"], wait=1))
        self.assertEqual(answer, {"state": "failed", "message": "Something went wrong (KeyError)."})

    def test_forgotten_lookups_never_start(self):
        gate, jobs, runs = parts.Gate(), parts.Jobs(), []

        def work():
            with gate:
                runs.append(1)
        with mock.patch.object(parts, "NOT_WANTED_AFTER", 0.1):
            with gate:
                jobs.ask("a", work, wait=0)
                job = jobs.jobs["a"]
                self.assertTrue(job.done.wait(3))
        self.assertEqual((runs, job.answer), ([], None))

    def test_parts_share_one_gate_for_openstreetmap(self):
        p = server.PARTS
        self.assertTrue(p["hotels"].LOCK is p["road_stops"].LOCK is p["things"].OVERPASS_LOCK)
        self.assertIsNot(p["news"].LOCK, p["hotels"].LOCK)

    def test_a_part_that_cannot_load_is_only_missing(self):
        with mock.patch("builtins.print"):
            self.assertIsNone(parts.load("no_such_part", "news"))


class TripTests(unittest.TestCase):
    def test_drive_matches_the_drive_times_on_the_map(self):
        loaded, road_stops = trip.load_roads(), server.PARTS["road_stops"]
        roads, read_once = loaded[2], functools.lru_cache(json.loads)  # 476 drives, one read of each file
        for patch in (mock.patch.object(trip, "load_roads", lambda: loaded),
                      mock.patch.object(road_stops, "json", mock.Mock(loads=read_once))):
            patch.start()
            self.addCleanup(patch.stop)
        for start in ("jalandhar", "shimla"):
            for end, (minutes, _) in roads.reach(start).items():
                if end != start:
                    found = trip.drive(road_stops, start, end)
                    self.assertEqual(found["minutes"], minutes, f"{start} to {end}")
                    self.assertTrue(set(found["keys"]) <= roads.legs.keys())

    def test_closed_roads_follow_the_month(self):
        def closed(month):
            with mock.patch.object(snow, "today_ist", lambda: snow.date(2026, month, 10)):
                return next(p for p in trip.map_data()["places"] if p["id"] == "jalori_pass")["closed"]
        with mock.patch.object(snow, "get_forecasts", lambda *_: ({}, [])), mock.patch("builtins.print"):
            self.assertEqual((closed(1), closed(7)), (True, False))

    def test_every_road_leg_and_place_fits_together(self):
        info = snow.load_json(snow.DATA / "routes.json")
        legs = snow.load_json(snow.DATA / "roads.json")
        for route in info["routes"]:
            for a, b in zip(route["stops"], route["stops"][1:]):
                self.assertIn(f"{a}>{b}", legs)
                self.assertTrue(a in PLACES and b in PLACES)


class ServerTests(unittest.TestCase):
    @classmethod
    def setUpClass(cls):
        cls.server = server.MapServer(("127.0.0.1", 0), server.Handler)
        threading.Thread(target=cls.server.serve_forever, daemon=True).start()

    @classmethod
    def tearDownClass(cls):
        cls.server.shutdown()
        cls.server.server_close()

    def setUp(self):
        for patch in (mock.patch("requests.sessions.Session.request", side_effect=requests.ConnectionError),
                      mock.patch("builtins.print")):
            patch.start()
            self.addCleanup(patch.stop)

    def get(self, path, **headers):
        connection = http.client.HTTPConnection("127.0.0.1", self.server.server_port, timeout=10)
        self.addCleanup(connection.close)
        connection.request("GET", path, headers=headers)
        reply = connection.getresponse()
        return reply.status, reply.read()

    def test_page_and_its_files(self):
        status, page = self.get("/")
        self.assertEqual(status, 200)
        for name in ("style.css", "app.js"):
            self.assertIn(f"/{name}".encode(), page)
            self.assertEqual(self.get(f"/{name}")[0], 200)

    def test_project_files_are_never_served(self):
        for path in ("/.env", "/../.env", "/..%2f.env", "/server.py", "/cache/maplibre-gl.js", "/library/../server.py"):
            self.assertEqual(self.get(path)[0], 404, path)

    def test_other_websites_are_refused(self):
        self.assertEqual(self.get("/api/map", Host="evil.example")[0], 403)
        self.assertEqual(self.get("/api/map", **{"Sec-Fetch-Site": "cross-site"})[0], 403)

    def test_bad_questions(self):
        for path, status in (("/api/place/hotels?id=nowhere", 404), ("/api/place/secrets?id=manali", 404),
                             ("/api/view/hotels?box=1,2,3", 400), ("/api/view/hotels?box=70,30,80,35", 400),
                             ("/api/view/hotels?box=nan,30,77,31", 400), ("/api/drive?from=manali&to=manali", 400),
                             ("/api/map?home=nowhere", 400)):
            self.assertEqual(self.get(path)[0], status, path)

    def test_one_broken_part_leaves_the_others_working(self):
        with (mock.patch.dict(server.PARTS, {"news": None}),
              mock.patch.object(server.PARTS["hotels"], "for_place", lambda place, prices: {"place": place, "prices": prices})):
            news = wait_for(lambda: json.loads(self.get("/api/place/news?id=manali")[1]))
            hotels = wait_for(lambda: json.loads(self.get("/api/place/hotels?id=manali")[1]))
        self.assertEqual((news["state"], hotels), ("failed", {"state": "done", "data": {"place": "manali", "prices": False}}))

    def test_map_without_internet_or_saved_forecast(self):
        with (mock.patch.object(snow, "load_cache", lambda: {"places": {}, "calls": {}}),
              mock.patch.object(snow, "save_cache")):
            status, body = self.get("/api/map?home=shimla")
        data = json.loads(body)
        self.assertEqual((status, data["home"], len(data["places"])), (200, "shimla", len(PLACES)))
        self.assertIsNone(data["places"][0]["daily"])
        self.assertTrue(any("Open-Meteo" in warning for warning in data["warnings"]))

    def test_missing_library_says_why(self):
        with mock.patch.object(server, "LIBRARY_CACHE", server.HERE / "no-such-folder"):
            status, body = self.get("/library/maplibre-gl.js")
        self.assertEqual(status, 400)
        self.assertIn(b"needs internet", body)


if __name__ == "__main__":
    unittest.main()
