"""Quick checks with made-up data. No network.  Run: python hotels/test_hotels.py"""
import json
import os
import tempfile
import time
import unittest
from pathlib import Path
from unittest import mock

import requests

import hotels as H

PLACE = {"id": "testville", "name": "Test Ville", "lat": 32.1, "lon": 77.1, "elevation_m": 2000, "type": "hill"}
ELEMENTS = [
    {"type": "node", "id": 1, "lat": 32.101, "lon": 77.1, "tags": {
        "tourism": "hotel", "name": "होटल", "name:en": "Near Hotel", "contact:phone": "123", "website": "near.example"}},
    {"type": "way", "id": 2, "center": {"lat": 32.12, "lon": 77.1}, "tags": {
        "tourism": "guest_house", "name": "Pine Homestay", "website": "javascript:alert(1)"}},
    {"type": "node", "id": 3, "lat": 32.11, "lon": 77.1, "tags": {"tourism": "camp_site"}},
    {"type": "node", "id": 4, "lat": 32.24, "lon": 77.24, "tags": {"tourism": "hostel", "name": "Far Hostel"}},
    {"type": "node", "id": 5, "lat": 32.1, "lon": 77.1, "tags": {"tourism": "hotel", "access": "private"}}]


def rate(amount, currency="INR", fees=None):
    return {"rates": [{"name": "Double", "boardName": "Room Only", "retailRate": {
        "total": [{"amount": amount, "currency": currency}], "taxesAndFees": fees}}]}


RATES = {"data": [{"hotelId": "lp1", "roomTypes": [
             rate(5000), rate(4000, fees=[{"included": False, "description": "City tax", "amount": 90, "currency": "INR"},
                                          {"included": True, "description": "GST", "amount": 9, "currency": "INR"}])]},
         {"hotelId": "lp2", "roomTypes": [rate(0)]}, {"hotelId": "unknown", "roomTypes": [rate(10)]}],
         "hotels": [{"id": "lp1", "name": "Priced Inn", "latitude": 32.1, "longitude": 77.101},
                    {"id": "lp2", "name": "No Price Inn", "latitude": 32.1, "longitude": 77.1}]}


def reply(body, status=200):
    r = requests.Response()
    r.status_code, r._content = status, json.dumps(body).encode()
    return r


class HotelTests(unittest.TestCase):
    def setUp(self):
        folder = tempfile.TemporaryDirectory()
        self.addCleanup(folder.cleanup)
        self.calls, self.answers = [], {"osm": reply({"elements": ELEMENTS}), "price": reply(RATES)}

        def post(url, **options):
            self.calls.append((url, options))
            answer = self.answers["osm" if url == H.OVERPASS else "price"]
            if isinstance(answer, Exception):
                raise answer
            return answer

        for change in (mock.patch.object(H, "CACHE", Path(folder.name)), mock.patch.object(H, "quiet_until", 0),
                       mock.patch.object(H, "ENV", Path(folder.name) / ".env"),
                       mock.patch.object(H, "quiet_until_price", 0), mock.patch.object(H.time, "sleep"),
                       mock.patch.object(H, "load_places", lambda: {"testville": PLACE}),
                       mock.patch.object(H.requests, "post", post), mock.patch.dict(os.environ, {H.KEY_NAME: ""})):
            change.start()
            self.addCleanup(change.stop)

    def test_locations_without_a_key(self):
        found = H.for_place("Test Ville", 5)
        self.assertEqual([h["name"] for h in found["hotels"]], ["Near Hotel", None, "Pine Homestay"])
        self.assertEqual([h["kind"] for h in found["hotels"]], ["hotel", "camp", "homestay"])
        self.assertEqual(found["hotels"][0]["website"], "https://near.example")
        self.assertIsNone(found["hotels"][2]["website"])
        self.assertTrue(all(h["price"] is None and "LITEAPI_KEY" in h["price_reason"] for h in found["hotels"]))
        self.assertTrue(found["complete"])

    def test_repeat_and_nearby_view_use_the_cache(self):
        H.for_place("testville", 5)
        self.assertEqual(len(self.calls), 1)
        H.for_place("testville", 5)
        self.assertEqual(len(H.in_view(77.05, 32.05, 77.15, 32.15)["hotels"]), 3)
        self.assertEqual(len(self.calls), 1)

    def test_old_data_is_used_and_labelled_when_offline(self):
        H.for_place("testville", 5)
        for path in (H.CACHE / "osm").glob("*.json"):
            saved = json.loads(path.read_text(encoding="utf-8"))
            path.write_text(json.dumps({**saved, "fetched_at": time.time() - 40 * 86400}), encoding="utf-8")
        self.answers["osm"] = requests.ConnectionError()
        found = H.for_place("testville", 5)
        self.assertEqual((len(found["hotels"]), found["stale"]), (3, True))
        self.assertIn("OLD", " ".join(found["messages"]))

    def test_no_data_is_not_called_complete(self):
        self.answers["osm"] = reply({"elements": [], "remark": "runtime error: timed out"})
        found = H.for_place("testville", 5)
        self.assertFalse(found["complete"])
        self.assertIsNone(found["fetched_at"])
        H.for_place("testville", 5)
        self.assertEqual(len(self.calls), 1)  # a failure is not repeated straight away

    def test_daily_limit(self):
        with mock.patch.object(H, "OVERPASS_PER_DAY", 0):
            self.assertIn("limit", " ".join(H.for_place("testville", 5)["messages"]))
        self.assertEqual(self.calls, [])

    def test_real_prices(self):
        os.environ[H.KEY_NAME] = "prod_x"
        found = H.for_place("testville", 5, "2099-01-10", "2099-01-12")
        priced = [h for h in found["hotels"] if h["price"]]
        self.assertEqual([h["name"] for h in priced], ["Priced Inn"])
        price = priced[0]["price"]
        self.assertEqual((price["amount"], price["per_night"], price["currency"]), (4000, 2000, "INR"))
        self.assertEqual((price["checkin"], price["checkout"]), ("2099-01-10", "2099-01-12"))
        self.assertEqual([fee["what"] for fee in price["extra_at_hotel"]], ["City tax"])
        self.assertTrue(price["fetched_at"] and price["source"])
        # Never copied onto an OpenStreetMap hotel.
        self.assertTrue(all(h["price"] is None for h in found["hotels"] if h["source"] == "OpenStreetMap"))
        count = len(self.calls)
        H.for_place("testville", 5, "2099-01-10", "2099-01-12")
        self.assertEqual(len(self.calls), count)

    def test_old_prices_are_labelled_then_deleted(self):
        os.environ[H.KEY_NAME] = "prod_x"
        H.for_place("testville", 5, "2099-01-10")
        self.answers["price"] = requests.ConnectionError()

        def age(hours):
            for path in (H.CACHE / "prices").glob("*.json"):
                saved = json.loads(path.read_text(encoding="utf-8"))
                path.write_text(json.dumps({**saved, "fetched_at": time.time() - hours * 3600}), encoding="utf-8")
                os.utime(path, (time.time() - hours * 3600,) * 2)
        age(5)
        found = H.for_place("testville", 5, "2099-01-10")
        self.assertTrue([h for h in found["hotels"] if h["price"]][0]["price"]["stale"])
        self.assertIn("OLD", found["prices"]["reason"])
        age(30)
        self.assertFalse(H.for_place("testville", 5, "2099-01-10")["prices"]["available"])
        self.assertEqual(list((H.CACHE / "prices").glob("*.json")), [])

    def test_test_prices_are_never_shown(self):
        os.environ[H.KEY_NAME] = "sand_x"
        self.assertIn("sandbox", H.for_place("testville", 5)["prices"]["reason"])
        self.assertTrue(all(url == H.OVERPASS for url, _ in self.calls))
        os.environ[H.KEY_NAME] = "prod_x"
        self.answers["price"] = reply({**RATES, "sandbox": True})
        found = H.for_place("testville", 5)
        self.assertFalse(found["prices"]["available"])
        self.assertTrue(all(h["price"] is None for h in found["hotels"]))

    def test_refused_key_and_no_rooms(self):
        os.environ[H.KEY_NAME] = "prod_secret"
        self.answers["price"] = reply({"error": {"code": 401, "message": "unauthorized"}}, 401)
        found = H.for_place("testville", 5)
        self.assertIn("refused the key", found["prices"]["reason"])
        self.assertNotIn("prod_secret", json.dumps(found))
        with mock.patch.object(H, "quiet_until_price", 0):
            self.answers["price"] = reply({"error": {"code": 2001, "message": "no availability found"}}, 400)
            self.assertIn("no rooms", H.for_place("testville", 5)["prices"]["reason"])

    def test_key_from_env_file(self):
        H.ENV.write_text('OTHER=1\nLITEAPI_KEY="abc"\n', encoding="utf-8")
        self.assertEqual(H.get_key(), "abc")

    def test_bad_questions(self):
        for ask in (lambda: H.for_place("nowhere"), lambda: H.for_place("testville", 0),
                    lambda: H.stay_dates("2020-01-01", None), lambda: H.stay_dates("2099-01-02", "2099-01-01"),
                    lambda: H.in_view(78, 32, 77, 33)):
            self.assertRaises(ValueError, ask)
        self.assertIn("Zoom in", H.in_view(70, 25, 80, 35)["messages"][0])
        self.assertEqual(self.calls, [])


if __name__ == "__main__":
    unittest.main()
