// Hotels, stops and sights as dots on the map. They are map layers, not HTML elements, so they cost little to draw.
import { $, ask, button, collection, link, make, point, recall, remember } from "./util.js";
import { HALO, LABEL, covered, still } from "./map.js";

const GROUPS = {
  stay: ["Places to stay", "#ff8ad1"],
  fuel: ["Fuel and charging", "#ff9d2e", ["fuel", "ev"]],
  help: ["Hospitals, police, repair", "#ff5a5a", ["hospital", "clinic", "pharmacy", "police", "repair"]],
  food: ["Food", "#b7e35a", ["food"]],
  other: ["ATMs, toilets, parking", "#c9b8ff", ["atm", "toilets", "parking"]],
  sights: ["Things to see at the chosen place", "#5ce1d2"],
};
const START_ON = { clouds: true, stay: true, fuel: true, help: true, food: false, other: false, sights: true };
const MIN_ZOOM = 10.5;
const SQUARE = 0.25;  // degrees; hotels.py and road_stops.py save their data in squares of this size

const groupOf = item => item.sources ? "sights" : Object.keys(GROUPS).find(g => GROUPS[g][2]?.includes(item.kind)) || "stay";

// Only plain values, because map layers turn anything else into text.
export const spotFrom = item => ({ lat: item.lat, lon: item.lon, group: groupOf(item), kind: item.kind, name: item.name || "",
  phone: item.phone || "", website: item.website || item.link || "", hours: item.opening_hours || "" });

export function setUpDots(map, pilot, showClouds) {
  const on = { ...START_ON, ...recall("layers", {}) };
  const filter = () => ["in", ["get", "group"], ["literal", Object.keys(GROUPS).filter(g => on[g])]];

  // One source for everything: the map works out which tiles of each source are in view on every frame,
  // even for an empty one. So fewer sources, and bigger tiles, mean less work.
  const sets = { sights: [], drive: [], view: [], spot: [] };
  const put = (set, items) => {
    if (!items.length && !sets[set].length) return;
    sets[set] = items;
    map.getSource("dots").setData(collection(Object.values(sets).flat()));
  };
  const dotsFor = items => items.map(i => { const s = spotFrom(i); return point(s, s); });

  map.addSource("dots", { type: "geojson", data: collection([]), maxzoom: 10 });
  map.addLayer({ id: "dots", type: "circle", source: "dots", filter: filter(), paint: {
    "circle-radius": ["interpolate", ["linear"], ["zoom"], 8, 2.5, 11, 4.5, 14, 7], "circle-stroke-width": 1.5, "circle-stroke-color": "#0a1420",
    "circle-color": ["match", ["get", "group"], ...Object.entries(GROUPS).flatMap(([g, [, colour]]) => [g, colour]), "#fff"] } }, "other");
  map.addLayer({ id: "dots-names", type: "symbol", source: "dots", minzoom: 12.5, filter: filter(),
    layout: { ...LABEL, "text-field": ["get", "name"], "text-size": 11.5 }, paint: HALO }, "other-names");
  map.addLayer({ id: "spot", type: "circle", source: "dots", filter: ["==", ["get", "group"], "spot"],
    paint: { "circle-radius": 13, "circle-color": "#ffffff30", "circle-stroke-color": "#ffffff", "circle-stroke-width": 2.5 } });

  // ---------- one hotel, stop or sight ----------

  function showSpot(spot, fly = false) {
    put("spot", [point(spot, { group: "spot" })]);
    const kind = spot.kind[0].toUpperCase() + spot.kind.slice(1);
    $("spot").replaceChildren(
      make("b", "", spot.name || `${kind}, no name on the map`),
      make("small", "", [spot.name && kind, spot.hours].filter(Boolean).join(" · ")),
      ...[spot.phone && link(spot.phone, `tel:${spot.phone.replace(/[^\d+]/g, "")}`), " ", spot.website && link("Open its page", spot.website)].filter(Boolean),
      button("close", "×", hideSpot));
    $("spot").lastChild.ariaLabel = "Close";
    $("spot").hidden = false;
    if (fly) pilot.fly({ center: [spot.lon, spot.lat], zoom: Math.max(map.getZoom(), 12.5) }, covered({ card: !!document.querySelector(".card:not([hidden])") }));
  }

  function hideSpot() {
    $("spot").hidden = true;
    put("spot", []);
  }

  function spotAt({ x, y }, reach = 6) {
    return map.queryRenderedFeatures([[x - reach, y - reach], [x + reach, y + reach]], { layers: ["dots"] })[0]?.properties;
  }

  // ---------- hotels and stops in view ----------

  let timer = null, shown = "", stop = null, view = {};
  const say = text => { $("looking").textContent = text; $("looking").hidden = !text; };
  const parts = () => [on.stay && "hotels", (on.fuel || on.help || on.food || on.other) && "road_stops"].filter(Boolean);

  // The four saved squares nearest the middle of the screen: about 50 km across, one small question.
  function box() {
    const { lng, lat } = map.getCenter();
    const [west, south] = [lng, lat].map(v => (Math.round(v / SQUARE) - 1) * SQUARE);
    return [west, south, west + 2 * SQUARE - 0.0001, south + 2 * SQUARE - 0.0001].join(",");
  }

  async function look() {
    const near = map.getZoom() >= MIN_ZOOM, where = box(), wanted = parts();
    const key = near ? `${where} ${wanted}` : "";
    if (key === shown) return;
    shown = key;
    stop?.abort();
    if (!near || !wanted.length) { say(""); return; }  // dots stay where they are, small, until the next look
    const mine = stop = new AbortController();
    const waitingFor = new Set(wanted), problems = new Set();
    await Promise.all(wanted.map(async part => {
      try {
        const data = await ask(`/api/view/${part}?box=${where}`, { signal: mine.signal, onWait: s => s >= 2 && say("Looking for hotels and stops here…") });
        await still(map);
        if (mine.signal.aborted) return;
        view[part] = data.hotels || data.stops;
        if (data.complete === false) problems.add("Some hotels or stops here could not be loaded.");
        put("view", dotsFor(Object.values(view).flat()));
      } catch (error) {
        if (!mine.signal.aborted) problems.add(error.message);
      }
      waitingFor.delete(part);
    }));
    if (mine.signal.aborted) return;
    say([...problems].join(" "));
    if (problems.size) shown = "";  // ask again the next time the map moves
  }

  // Wait until the map has been still for a moment.
  const lookSoon = () => { clearTimeout(timer); timer = setTimeout(() => map.isMoving() ? lookSoon() : look(), 700); };
  map.on("moveend", lookSoon);

  // ---------- what to show ----------

  const toggle = (key, title, colour) => {
    const input = make("input"), dot = make("i", "dot");
    input.type = "checkbox";
    input.checked = on[key];
    dot.style.background = colour;
    input.onchange = () => {
      on[key] = input.checked;
      remember("layers", on);
      if (key === "clouds") return showClouds(on.clouds);
      for (const layer of ["dots", "dots-names"]) map.setFilter(layer, filter());
      lookSoon();
    };
    return make("label", "", input, dot, title);
  };
  $("layers").append(toggle("clouds", "Drifting snow clouds", "#f4f9ff"), ...Object.entries(GROUPS).map(([key, [title, colour]]) => toggle(key, title, colour)));
  showClouds(on.clouds);

  // Hundreds of dots make a flight stutter, and they belong to the place being left. They load again on landing.
  function clearDots() {
    stop?.abort();
    shown = "";
    view = {};
    put("view", []);
    put("sights", []);
  }

  return { clearDots, showSpot, hideSpot, spotAt, showSights: things => put("sights", dotsFor(things)), showDriveStops: stops => put("drive", dotsFor(stops)) };
}
