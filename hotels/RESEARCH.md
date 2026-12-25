# Where can hotel locations and prices come from?

Checked on 25 December 2026. "Read" means I opened the official page. "Search" means I only saw
it in search results, so check it before relying on it.

## Short answer

- **Locations: OpenStreetMap.** No key, free to store, works today.
- **Prices: no source is free, keyless and permitted.** The best one an individual can join is
  **LiteAPI, now called Nuitee Connect**. It needs a free account, and real prices need its
  *production* key, which is only unlocked by adding a credit card.

## Comparison

| Source | What it gives | Key | Free limit | Open to one person? | Terms that matter | Use it? |
|---|---|---|---|---|---|---|
| [OpenStreetMap, by Overpass](https://dev.overpass-api.de/overpass-doc/en/preface/commons.html) (read) | Locations, some phones and websites. No prices | None | About 10,000 requests and 1 GB a day | Yes | May be stored. Must credit OpenStreetMap | **Yes, locations** |
| [LiteAPI / Nuitee Connect](https://docs.nuitee.com/docs/faq) (read) | Live room prices for chosen dates | Yes | Rates are [free up to 5000 searches per booking](https://docs.nuitee.com/reference/api-pricing-usage-costs); beyond that they "may be billed" | Self-service sign-up. Card needed for the production key | [Terms](https://connect.nuitee.com/terms/), see below | **Yes, prices, once you have a key** |
| [Hotelbeds APItude](https://developer.hotelbeds.com/documentation/getting-started/) (read) | Room prices | Yes | 50 a day, test system only | Test key yes. Live needs an agreement (search) | Live access is for travel sellers | No |
| [Booking.com Demand API](https://developers.booking.com/demand/docs/getting-started/prerequisites) (read) | Live prices | Yes | Not stated | No: Managed Affiliate Partner with a signed contract | Contract | No |
| [Expedia Rapid](https://developers.expediagroup.com/rapid/setup) (read) | Live prices | Yes | Not stated | No: must be an approved partner, with a site review before launch | Contract | No |
| [Amadeus Self-Service](https://www.phocuswire.com/amadeus-shut-down-self-service-apis-portal-developers) (search) | Was the usual free choice | - | - | Closed on 17 July 2026 | - | Gone |
| [Travelpayouts / Hotellook](https://support.travelpayouts.com/hc/en-us/articles/29534131568530-FAQ-on-the-closure-of-Hotellook) (search) | Was a free price feed | - | - | Closed on 20 October 2025, no replacement | - | Gone |
| [Google Places](https://developers.google.com/maps/documentation/places/web-service/policies) (read) | Hotel details | Yes | Not checked | Yes | No storing beyond small exceptions; results on a map must be on a Google map | No |
| [Tripadvisor Content API](https://tripadvisor-content-api.readme.io/reference/caching-policy) (read) | Hotel details, reviews | Yes | Not checked | Not checked | Nothing may be stored except its location id | No |
| [Xotelo](https://xotelo.com/) (read) | Prices taken from Tripadvisor | None | Not stated | Yes | Unofficial. I found no terms, and no sign that Tripadvisor allows it | No |
| [SerpApi, Google Hotels](https://serpapi.com/pricing) (search) | Prices scraped from Google | Yes | 250 a month | Yes | It scrapes Google. [Google sued over this](https://blog.google/technology/safety-security/serpapi-lawsuit/) in December 2025; SerpApi says the case was dropped in December 2026 | No |

I did not find a public price API from MakeMyTrip, Goibibo, OYO or Agoda that an individual can
join, but I did not check each one in depth. Their websites must not be scraped.

## What LiteAPI's terms mean for the map

From the [Terms of Service](https://connect.nuitee.com/terms/), last updated 12 September 2025:

1. **Its hotels may not be mapped to other datasets.** So the code never attaches a LiteAPI price
   to an OpenStreetMap hotel. LiteAPI hotels are listed as their own entries, with their own
   name and position. The same hotel can therefore appear twice. That is on purpose.
2. **No building a database from it.** The terms give no time limit for caching. The code keeps
   prices for 3 hours, deletes them after 24, and only asks about areas you look at.
3. **It is meant for showing rates to travellers and letting them book.** A personal planner that
   never books is not clearly covered, and it has no bookings to set against the 5000 searches.
   Ask hello@nuitee.com if in doubt, and watch the usage page. The code stops at 40 calls a day.

A **sandbox** key is not enough. Its answers are marked `"sandbox": true` and the documents do not
promise real prices, so the code shows none of them.

## What you need to do for prices

1. Sign up at <https://connect.nuitee.com> and read the terms.
2. Under Payment Methods add a card. This unlocks the production key.
3. Under Developer tools copy the **production** key.
4. Add this line to `.env` in the main folder: `LITEAPI_KEY=your key`

Coverage of small mountain towns is unknown until a real key is tried. Expect good cover in
Shimla, Manali and Srinagar and little or none in places like Kaza.

## Local fuel prices

No permitted source found, so no fuel prices are shown.

| Source | Finding |
|---|---|
| [PPAC](https://ppac.gov.in/consumer-info/petrol-and-diesel-prices) (read) | Official, and [may be reproduced with credit](https://ppac.gov.in/terms-conditions), but its price pages cover the metro cities, not the hills |
| [Indian Oil](https://iocl.com/petrol-diesel-price) (tried) | Official, but the page is behind a bot check, which must not be bypassed |
| [data.gov.in](https://www.data.gov.in/search?title=petrol%20price) (tried) | No local daily price data found |
| News and finance sites (search) | They disagree with each other, and are not official |
