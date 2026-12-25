"""Quick tests, no network:  python things_to_do/test_things.py"""
import tempfile
import unittest
from pathlib import Path
from unittest import mock

import requests

import things

MANALI = things.load_places()["manali"]
LAKE_PAGE = """{{Infobox lake | name = X | location = {{nowrap|India}} | frozen = }}
'''Bhrigu Lake''' is a [[lake]] at {{convert|4300|m|ft}}.<ref>a</ref> The lake freezes in winter.
== Gallery ==
[[File:Frozen.jpg|thumb|A [[frozen]] lake]]"""


def node(number, lat=32.25, lon=77.19, **tags):
    return {"type": "node", "id": number, "lat": lat, "lon": lon, "tags": {k.replace("__", ":"): v for k, v in tags.items()}}


OSM = {"elements": [
    node(1, natural="water", water="lake", name="Bhrigu Lake", wikipedia="en:Bhrigu Lake", ele="4300 m"),
    node(2, waterway="waterfall", name="Jogini Falls"),
    node(3, amenity="place_of_worship", religion="hindu", name="Mandir"),
    node(4, amenity="place_of_worship", religion="hindu", name="Hadimba Devi Temple"),
    node(5, amenity="place_of_worship", religion="muslim", name="Some Masjid"),
    node(6, natural="peak", name="P. 6447"),
    node(7, highway="path", name="Hampta Pass Trek"),
    node(8, highway="path", name="Hampta Pass Trek", lat=32.30),
    node(9, highway="footway", name="Mall Road"),
    node(10, natural="water", water="reservoir", name="Hydro Project Barrage"),
]}
WIKIDATA = {"results": {"bindings": [{k: {"value": v} for k, v in row.items()} for row in [
    {"item": "http://www.wikidata.org/entity/Q1", "itemLabel": "Hidimba Devi Temple, Manali", "where": "Point(77.191 32.251)",
     "type": "http://www.wikidata.org/entity/Q842402", "article": "https://en.wikipedia.org/wiki/Hidimba_Devi_Temple"},
    {"item": "http://www.wikidata.org/entity/Q2", "itemLabel": "Q2", "where": "Point(77.19 32.25)",
     "type": "http://www.wikidata.org/entity/Q8502"}]]}}
WIKIVOYAGE = {"query": {"pages": [{"title": "Manali", "coordinates": [{"lat": 32.24, "lon": 77.19}], "revisions": [
    {"slots": {"main": {"content": "{{see|name=Jogini Falls|lat=32.2501|long=77.1901|content=A [[fall|high fall]].}}"
                                   "{{see|name=Fun park|content=Rides}}"}}}]}]}}


def answer(url, params):
    """Stands in for every website."""
    if url == things.OVERPASS:
        return OSM
    if url == things.WIKIDATA:
        return WIKIDATA
    if url == things.WIKIVOYAGE:
        return WIKIVOYAGE
    if params["prop"] == "extracts":
        return {"query": {"pages": [{"title": t, "extract": f"{t} is a sight."} for t in params["titles"].split("|")]}}
    return {"query": {"pages": [{"title": t, "revisions": [{"slots": {"main": {"content": LAKE_PAGE}}}]}
                                for t in params["titles"].split("|")]}}


class ThingsTest(unittest.TestCase):
    def setUp(self):
        folder = tempfile.TemporaryDirectory()
        self.addCleanup(folder.cleanup)
        self.down = set()  # websites that are out of reach
        self.requests = mock.Mock(side_effect=self.reply)
        for target, value in {"things.CACHE": Path(folder.name) / "cache" / "things.json", "things.time.sleep": mock.Mock(),
                              "requests.sessions.Session.request": self.requests}.items():
            patch = mock.patch(target, value)
            patch.start()
            self.addCleanup(patch.stop)

    def reply(self, method, url, params=None, data=None, **_):
        if url in self.down or "all" in self.down:
            raise requests.ConnectionError()
        return mock.Mock(status_code=200, json=lambda: answer(url, params or data))

    def age_cache(self, days):
        cache = things.load_cache()
        cache["places"]["manali"]["fetched_at"] -= days * 86400
        things.save_cache(cache)

    def test_sources_are_joined_and_junk_is_dropped(self):
        found = {t["name"]: t for t in things.for_place("manali")["things"]}
        self.assertEqual(set(found), {"Bhrigu Lake", "Jogini Falls", "Hadimba Devi Temple", "Hampta Pass Trek"})
        self.assertEqual([s["name"] for s in found["Hadimba Devi Temple"]["sources"]], ["Wikipedia", "OpenStreetMap", "Wikidata"])
        self.assertEqual(found["Jogini Falls"]["description"], "A high fall.")
        self.assertEqual(found["Bhrigu Lake"]["elevation_m"], 4300)
        self.assertEqual(found["Bhrigu Lake"]["freezes"]["text"], "The lake freezes in winter.")
        self.assertIsNone(found["Jogini Falls"]["freezes"])
        self.assertTrue(all(t["link"].startswith("https://") for t in found.values()))

    def test_repeat_call_uses_the_cache(self):
        first = things.for_place("manali")
        count = self.requests.call_count
        self.assertEqual(things.for_place("manali"), first)
        self.assertEqual(self.requests.call_count, count)

    def test_saved_data_is_labelled_when_offline(self):
        first = things.for_place("manali")
        self.age_cache(40)
        self.down.add("all")
        result = things.for_place("manali")
        self.assertTrue(result["stale"])
        self.assertIn("40 days old", result["messages"][0])
        self.assertEqual(result["things"], first["things"])

    def test_missing_source_is_reported_and_tried_again_soon(self):
        self.down.add(things.WIKIDATA)
        self.assertIn("Wikidata", things.for_place("manali")["messages"][0])
        self.age_cache(0.1)
        self.down.clear()
        self.assertEqual(things.for_place("manali")["messages"], [])

    def test_offline_with_nothing_saved(self):
        self.down.add("all")
        result = things.for_place("manali")
        self.assertEqual((result["things"], result["fetched_at"]), ([], None))
        self.assertIn("nothing is saved", result["messages"][0])

    def test_daily_limit(self):
        today = things.datetime.now(things.timezone.utc).date().isoformat()
        things.save_cache({"places": {}, "calls": {today: 500}})
        self.assertIn("BudgetReached", things.for_place("manali")["messages"][0])
        self.requests.assert_not_called()

    def test_namesake_guide_is_ignored(self):
        far = {**MANALI, "lat": 13.0}
        self.assertEqual(things.get_wikivoyage(things.Web({"calls": {}}, 9), far), (None, ""))

    def test_freezing_needs_a_clear_statement(self):
        for text in ("The lake remains frozen during the winter.", "It gets cold, freezing the lake.", "It freezes over."):
            self.assertEqual(things.freezing_sentence(text), text)
        for text in ("The lake does not freeze.", "It never freezes.", "Hills of frozen memories frame the lake.", "A deep lake."):
            self.assertIsNone(things.freezing_sentence(text))

        self.assertEqual(things.freezing_months("{{Infobox lake\n| frozen = December-March\n}}"), "Frozen: December-March")
        self.assertIsNone(things.freezing_months("{{Infobox lake\n| frozen = \n| area = 5}}"))

    def test_names(self):
        self.assertTrue(things.same_name("Hadimba Devi Temple", "Hidimba Devi Temple, Manali", False))
        self.assertFalse(things.same_name("Upper Jogini Falls", "Lower Jogini Falls", False))
        self.assertFalse(things.same_name("Durga Devi Temple", "Hidimba Devi Temple", False))


if __name__ == "__main__":
    unittest.main()
