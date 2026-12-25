"""Quick checks with made-up data. No network.  Run: python road_stops/test_road_stops.py"""
import json
import tempfile
import unittest
from pathlib import Path
from unittest import mock

import requests

import road_stops as R


def place(key, lat, lon):
    return {"id": key, "name": key.title(), "lat": lat, "lon": lon, "elevation_m": 2000, "type": "hill"}


# A road running east: aa - bb - cc, 0.6 degrees of longitude (about 66 km) per leg.
PLACES = {p["id"]: p for p in (place("aa", 10.1, 77.1), place("bb", 10.1, 77.7), place("cc", 10.1, 78.3),
                               place("lonely", 12, 80))}
LEGS = {"aa>bb": {"km": 70, "minutes": 100, "line": [[77.1, 10.1], [77.4, 10.1], [77.7, 10.1]]},
        "bb>cc": {"km": 70, "minutes": 100, "line": [[77.7, 10.1], [78.3, 10.1]]},
        "aa>cc": {"km": 90, "minutes": 100, "line": [[77.1, 10.1], [77.7, 10.5], [78.3, 10.1]]}}


def node(number, lat, lon, **tags):
    return {"type": "node", "id": number, "lat": lat, "lon": lon, "tags": tags}


ELEMENTS = [
    node(1, 10.12, 77.09, amenity="fuel", name="Start Pump"),
    node(2, 10.101, 77.65, amenity="fuel", name="Middle Pump", **{"fuel:diesel": "yes"}),
    node(3, 10.099, 77.3, amenity="restaurant", name="Dhaba"),
    node(4, 10.15, 77.3, amenity="cafe", name="Too Far"),
    node(5, 10.1, 77.4, shop="tyres"), node(6, 10.1, 77.5, amenity="bank", atm="yes", name="Bank"),
    node(7, 10.1, 77.5, amenity="toilets", access="private"),
    node(9, 10.1, 77.12, amenity="hospital", name="Hospital"), node(10, 10.1, 77.11, amenity="clinic", name="Dentist"),
    node(8, 10.1, 77.69, amenity="charging_station", name="Charger")]


class StopTests(unittest.TestCase):
    def setUp(self):
        folder = tempfile.TemporaryDirectory()
        self.addCleanup(folder.cleanup)
        root = Path(folder.name)
        (root / "roads.json").write_text(json.dumps(LEGS), encoding="utf-8")
        self.calls, self.fail = [], None

        def post(url, **options):
            self.calls.append(options["data"]["data"])
            if self.fail:
                raise self.fail
            answer = requests.Response()
            answer.status_code, answer._content = 200, json.dumps({"elements": ELEMENTS}).encode()
            return answer

        for change in (mock.patch.object(R, "CACHE", root / "cache"), mock.patch.object(R, "DATA", root),
                       mock.patch.object(R, "quiet_until", 0), mock.patch.object(R.time, "sleep"),
                       mock.patch.object(R, "load_places", lambda: PLACES),
                       mock.patch.object(R.requests, "post", post)):
            change.start()
            self.addCleanup(change.stop)
        self.rules([])

    def rules(self, rules):
        (R.DATA / "routes.json").write_text(json.dumps({"winter_access": rules}), encoding="utf-8")

    def test_driving_order_both_ways(self):
        self.rules([{"from": "aa", "to": "cc", "status": "closed", "months": list(range(1, 13)), "note": "snow"}])
        there = R.along("aa", "cc")  # the short road is closed, so it goes round
        self.assertEqual((there["via"], there["km"]), (["bb"], 140))
        names = [s["name"] or s["kind"] for s in there["stops"]]
        self.assertEqual(names, ["Dentist", "Hospital", "Dhaba", "repair", "Bank", "Middle Pump", "Charger"])
        self.assertAlmostEqual(there["stops"][2]["km"], 23.3, delta=0.2)
        back = R.along("cc", "aa")
        self.assertEqual([s["name"] or s["kind"] for s in back["stops"]], names[::-1])
        self.assertAlmostEqual(back["stops"][-3]["km"], 140 - 23.3, delta=0.2)

    def test_closed_road_is_reported_when_it_is_the_only_one(self):
        (R.DATA / "roads.json").write_text(json.dumps({"aa>bb": LEGS["aa>bb"]}), encoding="utf-8")
        self.rules([{"from": "aa", "to": "bb", "status": "closed", "months": list(range(1, 13)), "note": "snow"}])
        self.assertIn("usually closed", " ".join(R.along("bb", "aa")["messages"]))

    def test_fuel_gaps(self):
        gaps = R.along("aa", "bb")["fuel_gaps"]
        self.assertEqual([(g["from"], g["to"]) for g in gaps], [("Start Pump", "Middle Pump")])
        self.assertAlmostEqual(gaps[0]["km"], 64.2, delta=0.3)
        self.assertIn("map can miss pumps", gaps[0]["text"])
        self.assertEqual(len(R.fuel_gaps([], 60, "A", "B")), 1)
        self.assertEqual(R.fuel_gaps([(20, "x")], 60, "A", "B"), [])

    def test_missing_data_gives_no_fuel_claim(self):
        self.fail = requests.ConnectionError()
        found = R.along("aa", "bb")
        self.assertIsNone(found["fuel_gaps"])
        self.assertFalse(found["complete"])

    def test_repeat_uses_the_cache(self):
        R.along("aa", "bb")
        count = len(self.calls)
        R.along("aa", "bb")
        R.along("bb", "aa", ["fuel"])
        R.for_place("aa", 2)
        self.assertEqual(len(self.calls), count)

    def test_place_and_view(self):
        near = R.for_place("aa", 10)
        self.assertEqual([s["kind"] for s in near["stops"]], ["clinic", "hospital", "fuel"])
        view = R.in_view(77.35, 10.05, 77.7, 10.15)
        self.assertEqual([s["kind"] for s in view["stops"]], ["atm", "ev", "fuel", "repair"])
        self.assertEqual(view["stops"][2]["details"]["fuels"], ["diesel"])
        self.assertEqual(len(R.in_view(77.35, 10.05, 77.7, 10.15, ["fuel"])["stops"]), 1)
        self.assertIn("Zoom in", R.in_view(70, 5, 80, 15)["messages"][0])
        self.assertFalse(near["fuel_prices"]["available"])

    def test_bad_questions(self):
        for ask in (lambda: R.along("aa", "aa"), lambda: R.along("aa", "lonely"), lambda: R.for_place("nowhere"),
                    lambda: R.for_place("aa", kinds=["pizza"]), lambda: R.in_view(1, 2, 0, 3)):
            self.assertRaises(ValueError, ask)
        self.assertEqual(self.calls, [])


if __name__ == "__main__":
    unittest.main()
