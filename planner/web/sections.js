// The parts of the card that are looked up after a click: news, things to do, places to stay and stops.
// Each one loads on its own, so a slow or broken one never holds up the others.
import { ask, button, dayText, distance, kindName, link, make } from "./util.js";
import { spotFrom } from "./dots.js";
import { still } from "./map.js";

const FIRST = 8;  // rows shown before "Show all"
const HOTELS_ON_MAP = 30;  // until "Show all"; a big town has hundreds
const STOP_KINDS = { fuel: "Fuel pumps", ev: "EV chargers", hospital: "Hospitals", clinic: "Clinics and doctors", pharmacy: "Pharmacies",
  police: "Police", repair: "Tyre and vehicle repair", atm: "ATMs", food: "Food", toilets: "Toilets", parking: "Parking" };

// Some of the items, nearest first, with the widest spacing that still gives enough of them.
function spaced(items, enough) {
  for (const gap of [1, 0.7, 0.5, 0.35, 0.25, 0.15, 0.1]) {  // km
    const kept = [];
    for (const item of items) {
      const near = other => Math.hypot(item.lat - other.lat, (item.lon - other.lon) * Math.cos(item.lat * Math.PI / 180)) * 111 < gap;
      if (!kept.some(near)) kept.push(item);
      if (kept.length === enough) return kept;
    }
  }
  return items.slice(0, enough);
}

export function longList(rows, first = FIRST, onAll = () => {}) {
  const box = make("div", "", ...rows.slice(0, first));
  if (rows.length > first) {
    const more = button("quiet", `Show all ${rows.length}`, () => { more.replaceWith(...rows.slice(first)); onAll(); });
    box.append(more);
  }
  return box;
}

// One result with a name that shows it on the map, and its links.
export function spotRow(item, details, links, showSpot, ...extra) {
  const spot = spotFrom(item), row = make("div", "row", button("on-map", "", () => showSpot(spot, true)));
  row.firstChild.title = "Show on the map";
  row.firstChild.dataset.spot = spot.key;
  row.firstChild.append(item.name || `${kindName(item.kind)}, no name on the map`, make("small", "", details));
  const found = links.filter(Boolean);
  row.append(...extra.filter(Boolean));
  if (found.length) row.append(make("div", "links", ...found));
  return row;
}

export const contact = item => [
  item.phone && link(item.phone.split(";")[0].trim(), `tel:${item.phone.split(";")[0].replace(/[^\d+]/g, "")}`),
  item.website && link("Website", item.website)];

const DRAW = {
  news(data) {
    return { count: data.articles.length, none: "No recent news about this place or its area.", rows: data.articles.map(a => {
      const clip = /\b(viral|video|reels?|watch)\b/i.test(a.title);  // same rule as news.py: not road news
      const urgent = clip ? [] : a.topics.filter(t => t === "road" || t === "landslide");
      const area = a.level === "place" ? "" : ` · ${a.level} news: ${a.area}`;
      return make("div", "row", ...urgent.slice(0, 1).map(t => make("span", "tag", t)), link(a.title, a.link) || a.title,
        make("small", "", `${dayText(a.date, { day: "numeric", month: "short", year: "numeric" })} · ${a.source}${area}`));
    }) };
  },

  things(data, showSpot) {
    const total = Object.values(data.found).reduce((a, b) => a + b, 0);
    return { count: total, none: `Nothing found within ${data.radius_km} km.`,
      note: total > data.things.length ? `The best known ${data.things.length} of ${total} within ${data.radius_km} km.` : "",
      rows: data.things.map(t => spotRow(t,
        [kindName(t.kind), `${distance(t.distance_km)} away`, t.elevation_m && `${t.elevation_m.toLocaleString("en-IN")} m`].filter(Boolean).join(" · "),
        t.sources.map(s => link(s.name, s.link)), showSpot,
        t.description && make("p", "", t.description),
        t.freezes && make("p", "", `Freezes: ${t.freezes.text} (${t.freezes.source})`))) };
  },

  hotels(data, showSpot) {
    const rupees = p => new Intl.NumberFormat("en-IN", { style: "currency", currency: p.currency, maximumFractionDigits: 0 }).format(p.per_night);
    return { count: data.hotels.length, none: `No places to stay are on the map within ${data.radius_km} km.`,
      note: data.prices.available
        ? `Prices: ${data.prices.source}, ${data.prices.checkin} to ${data.prices.checkout}, ${data.prices.adults} adults. ${data.prices.reason || ""}`
        : "",
      rows: data.hotels.map(h => spotRow(h, `${kindName(h.kind)} · ${distance(h.distance_km)} away`, contact(h), showSpot,
        h.price && make("p", h.price.stale ? "old" : "", `${rupees(h.price)} a night${h.price.extra_at_hotel?.length ? " + extra to pay there" : ""}, seen ${dayText(h.price.fetched_at, { day: "numeric", month: "short", hour: "numeric", minute: "2-digit" })}${h.price.stale ? " (old price)" : ""}`))) };
  },

  road_stops(data, showSpot) {
    const body = Object.entries(STOP_KINDS).flatMap(([kind, title]) => {
      const stops = data.stops.filter(s => s.kind === kind);
      if (!stops.length) return [];
      return [make("h4", "", `${title} (${stops.length})`), longList(stops.map(s => stopRow(s, `${distance(s.distance_km)} away`, showSpot)), 3)];
    });
    return { count: data.stops.length, none: `No stops are on the map within ${data.radius_km} km.`, body,
      note: `No fuel prices. ${data.fuel_prices.reason}` };
  },
};

export function stopRow(stop, where, showSpot) {
  const details = [where, stop.details.fuels?.join(", "), stop.opening_hours].filter(Boolean).join(" · ");
  return spotRow(stop, details, contact(stop), showSpot);
}

// What the part itself wants to say: old data, missing data, dates and credits.
export function notes(data, tryAgain) {
  const messages = (data.messages || []).filter(m => !/^Map data: \d+ squares/.test(m));  // only a progress count
  const saved = data.fetched_at && `Downloaded ${dayText(data.fetched_at, { day: "numeric", month: "short", year: "numeric" })}.`;
  return [
    ...messages.map(m => make("p", data.stale || data.complete === false ? "small old" : "small", m)),
    data.complete === false ? button("quiet", "Try again", tryAgain) : null,
    make("p", "small", [saved, data.credit].filter(Boolean).join(" ")),
  ].filter(Boolean);
}

export const waiting = seconds => seconds < 10 ? "Looking…"
  : `Still looking (${seconds} s). The first look at a place can take over a minute, because the free services are slow.`;

// Fills one box with one lookup. draw(data) returns the nodes to show.
export async function fill(map, box, address, signal, draw, onState = () => {}) {
  const again = () => fill(map, box, address, signal, draw, onState);
  const status = make("p", "", waiting(0));
  box.replaceChildren(status);
  onState("looking…");
  try {
    const data = await ask(address, { signal, onWait: seconds => { status.textContent = waiting(seconds); } });
    await still(map);
    if (signal.aborted) return null;
    box.replaceChildren(...draw(data), ...notes(data, again));
    return data;
  } catch (error) {
    if (signal.aborted) return null;
    console.error(address, error);
    box.replaceChildren(make("p", "shut", error.message), button("quiet", "Try again", again));
    onState("not available");
    return null;
  }
}

const SECTIONS = [["news", "News"], ["things", "Things to do"], ["hotels", "Places to stay"], ["road_stops", "Fuel and other stops"]];

export function showSections(map, container, placeId, signal, showSpot, showFound) {
  container.replaceChildren(...SECTIONS.map(([part, title]) => {
    const count = make("span", "count"), box = make("div", "");
    const section = make("details", "section fold", make("summary", "", make("h3", "", title), count), box);
    fill(map, box, `/api/place/${part}?id=${encodeURIComponent(placeId)}`, signal, data => {
      const { count: total, none, note, rows, body } = DRAW[part](data, showSpot);
      count.textContent = !total && !data.fetched_at ? "not loaded" : data.stale ? `${total}, old data`
        : data.complete === false ? `${total} so far` : total || "none";
      const items = data.things || data.hotels || data.stops;
      const limited = part === "hotels" && items.length > HOTELS_ON_MAP;
      const limit = limited && make("p", "small", `The map shows ${HOTELS_ON_MAP} of them, spread out. Show all to see the rest.`);
      if (items) showFound(part, limited ? spaced(items, HOTELS_ON_MAP) : items);
      const showAll = () => { if (limited) { limit.remove(); showFound(part, items); } };
      const empty = total || data.complete === false || !data.fetched_at ? null : make("p", "", none);
      return [note && make("p", "small", note), limit, empty, ...(body || [longList(rows, FIRST, showAll)])].filter(Boolean);
    }, state => { count.textContent = state; });
    return section;
  }));
}
