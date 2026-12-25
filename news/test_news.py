"""Quick tests, no network:  python news/test_news.py"""
import tempfile
import time
import unittest
from pathlib import Path
from unittest import mock

import requests

import news

PLACES = news.load_places()
CONFIG = news.load_json(news.HERE / "config.json")


def article(title, description="", link=None):
    return {"title": title, "description": description, "content": "", "source": "Test",
            "date": "2026-12-20T00:00:00Z", "link": link or f"https://example.com/{title}"}


def area(place_id, district, level="place"):
    return next(a for a in news.areas_for(PLACES[place_id], district, PLACES, CONFIG) if a["level"] == level)


class NewsTest(unittest.TestCase):
    def setUp(self):
        folder = tempfile.TemporaryDirectory()
        self.addCleanup(folder.cleanup)
        self.news = mock.Mock(return_value=[])
        self.district = mock.Mock(return_value="Kinnaur")
        self.key = mock.Mock(return_value="test")
        for name, value in {"CACHE": Path(folder.name) / "cache" / "news.json", "download_news": self.news,
                            "download_district": self.district, "load_key": self.key}.items():
            patch = mock.patch.object(news, name, value)
            patch.start()
            self.addCleanup(patch.stop)
        for target in ("news.time.sleep", "requests.sessions.Session.request"):  # any real request would fail
            patch = mock.patch(target, side_effect=None if "sleep" in target else AssertionError("network used"))
            patch.start()
            self.addCleanup(patch.stop)

    def age_cache(self, hours):
        cache = news.load_cache()
        for entry in cache["areas"].values():
            entry["fetched_at"] -= hours * 3600
        news.save_cache(cache)

    def test_falls_back_to_wider_areas_and_caches_empty_results(self):
        self.news.side_effect = [[], [article("Kinnaur road closed")], [article("Himachal snow alert")]]
        first = news.for_place("chitkul")
        self.assertEqual([a["level"] for a in first["articles"]], ["district", "state"])
        self.assertEqual(first["level"], "district")
        self.assertEqual(news.for_place("chitkul")["articles"], first["articles"])
        self.assertEqual((self.news.call_count, self.district.call_count), (3, 1))

    def test_neighbours_share_district_and_state(self):
        news.for_place("chitkul")
        news.for_place("sangla")
        self.assertEqual(self.news.call_count, 4)

    def test_district_town_and_its_neighbour_share_one_search(self):
        self.district.return_value = "Shimla"
        self.news.return_value = [article(f"Shimla snow {i}") for i in range(3)]
        news.for_place("shimla")
        news.for_place("narkanda")  # asks for Narkanda, then for Shimla district
        self.assertEqual(self.news.call_count, 2)

    def test_stops_when_the_place_has_enough(self):
        self.news.return_value = [article(f"Manali snow {i}") for i in range(3)]
        self.assertEqual(news.for_place("manali")["level"], "place")
        self.assertEqual(self.news.call_count, 1)

    def test_old_news_is_shown_and_labelled_when_offline(self):
        self.news.return_value = [article(f"Manali snow {i}") for i in range(3)]
        news.for_place("manali")
        self.age_cache(8)
        self.news.side_effect = requests.ConnectionError()
        result = news.for_place("manali")
        self.assertTrue(result["stale"])
        self.assertEqual(len(result["articles"]), 3)
        self.assertIn("8 hours old", result["messages"][-1])

    def test_daily_budget(self):
        today = news.datetime.now(news.timezone.utc).date().isoformat()
        news.save_cache({"areas": {}, "districts": {}, "calls": {today: CONFIG["max_api_calls_per_day"]}})
        self.assertIn("Daily news budget reached.", news.for_place("manali")["messages"])
        self.news.assert_not_called()

    def test_missing_key(self):
        self.key.return_value = None
        result = news.for_place("manali")
        self.assertEqual(result["articles"], [])
        self.assertIn("GNEWS_KEY", result["messages"][0])

    def test_namesakes_are_dropped(self):
        srinagar, mandi = area("srinagar", "Srinagar"), area("mandi", "Mandi")
        self.assertFalse(news.about_area(article("Srinagar fair", "Garhwal, Uttarakhand"), srinagar))
        self.assertTrue(news.about_area(article("Srinagar highway shut", "Kashmir cut off"), srinagar))
        self.assertFalse(news.about_area(article("Prices rise at Azadpur Mandi"), mandi))
        self.assertTrue(news.about_area(article("Landslide near Mandi", "Himachal road shut"), mandi))
        self.assertFalse(news.about_area(article("Snow in Chamba", "Uttarakhand"), area("chamba_hp", "Chamba")))
        self.assertTrue(news.about_area(article("Hilly roads closed", "SRINAGAR/ JAMMU, Dec 23: Snow"), srinagar))
        self.assertTrue(news.about_area(article("Manali snow delights Delhi tourists"), area("manali", "Kullu")))

    def test_queries_fit_the_api(self):
        for place in PLACES.values():
            for each in news.areas_for(place, "Lahaul and Spiti", PLACES, CONFIG):
                self.assertLessEqual(len(news.query_for(each)), 200, each["key"])

    def test_traveller_news_comes_first(self):
        found = news.pick([article("Manali poet honoured"), article("Manali carnival festival begins"),
                           article("Watch: man blocks Manali highway for a reel"), article("Manali gets snow"),
                           article("Road to Manali closed")], area("manali", "Kullu"))
        self.assertEqual([a["topics"][:1] for a in news.in_order(found)], [["road"], ["snow"], ["festival"], [], ["road"]])

    def test_samples_are_labelled_and_offline(self):
        for place_id in ("shimla", "manali", "srinagar", "narkanda", "chitkul"):
            result = news.for_place(place_id, sample=True)
            self.assertTrue(result["sample"] and len(result["articles"]) >= 3, place_id)
            self.assertTrue(all(a["title"].startswith("[SAMPLE]") for a in result["articles"]))
        self.news.assert_not_called()
        self.district.assert_not_called()


if __name__ == "__main__":
    unittest.main()
