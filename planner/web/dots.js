// Hotels, stops and sights as dots on the map: those of the open place, or the stops along the open drive.
// They are map layers, not HTML elements, so they cost little to draw.
import { $, button, collection, distance, isNarrow, kindName, link, make, point, recall, remember } from "./util.js";
import { HALO, LABEL, covered, makeRoom } from "./map.js";

const GROUPS = {
  stay: ["Places to stay", "#ff8ad1"],
  fuel: ["Fuel and charging", "#ff9d2e", ["fuel", "ev"]],
  help: ["Hospitals, police, repair", "#ff5a5a", ["hospital", "clinic", "pharmacy", "police", "repair"]],
  food: ["Food", "#b7e35a", ["food"]],
  other: ["ATMs, toilets, parking", "#c9b8ff", ["atm", "toilets", "parking"]],
  sights: ["Things to see", "#5ce1d2"],
};
const START_ON = { clouds: true, stay: true, fuel: true, help: true, food: false, other: false, sights: true };
const SPOT_ZOOM = 13.5;  // close enough to tell neighbouring hotels apart

const groupOf = item => item.sources ? "sights" : Object.keys(GROUPS).find(g => GROUPS[g][2]?.includes(item.kind)) || "stay";

// Only plain values, because map layers turn anything else into text.
export const spotFrom = item => ({ key: `${item.lat},${item.lon},${item.kind}`, lat: item.lat, lon: item.lon, group: groupOf(item), kind: item.kind, name: item.name || "",
  where: item.km !== undefined ? `km ${Math.round(item.km)} of the drive` : item.distance_km !== undefined ? `${distance(item.distance_km)} away` : "",
  phone: item.phone || "", website: item.website || item.link || "", hours: item.opening_hours || "" });

// The marker of the picked spot, in the colour of its group.
function pinImage(colour) {
  const scale = 2, canvas = make("canvas"), pen = canvas.getContext("2d", { willReadFrequently: true });
  canvas.width = 34 * scale;
  canvas.height = 44 * scale;
  pen.scale(scale, scale);
  const shape = new Path2D("M17 42C17 42 31 26 31 16A14 14 0 1 0 3 16C3 26 17 42 17 42Z"), hole = new Path2D();
  hole.arc(17, 16, 5.5, 0, 7);
  pen.fillStyle = colour;
  pen.strokeStyle = pen.shadowColor = "#0a1420";
  pen.fill(shape);
  pen.lineWidth = 4;
  pen.stroke(shape);
  pen.strokeStyle = "#ffffff";
  pen.lineWidth = 2.2;
  pen.stroke(shape);
  pen.fillStyle = "#ffffff";
  pen.fill(hole);
  return [pen.getImageData(0, 0, canvas.width, canvas.height), { pixelRatio: scale }];
}

export function setUpDots(map, pilot, showClouds) {
  const on = { ...START_ON, ...recall("layers", {}) };
  const filter = () => ["in", ["get", "group"], ["literal", Object.keys(GROUPS).filter(g => on[g])]];

  // One source for everything: the map works out which tiles of each source are in view on every frame,
  // even for an empty one. So fewer sources, and bigger tiles, mean less work.
  let atPlace = false, found = {}, drive = [], picked = null, drawn = 0;
  function draw() {
    const dots = (atPlace ? Object.values(found).flat() : drive).filter(s => s.key !== picked?.key).map(s => point(s, s));
    if (picked) dots.push(point(picked, { group: "spot", pin: `pin-${picked.group}`, name: picked.name || kindName(picked.kind) }));
    if (!dots.length && !drawn) return;
    drawn = dots.length;
    map.getSource("dots").setData(collection(dots));
  }

  map.addSource("dots", { type: "geojson", data: collection([]), maxzoom: 10 });
  map.addLayer({ id: "dots", type: "circle", source: "dots", filter: filter(), paint: {
    "circle-radius": ["interpolate", ["linear"], ["zoom"], 8, 2.5, 11, 4.5, 14, 7], "circle-stroke-width": 1.5, "circle-stroke-color": "#0a1420",
    "circle-color": ["match", ["get", "group"], ...Object.entries(GROUPS).flatMap(([g, [, colour]]) => [g, colour]), "#fff"] } }, "other");
  map.addLayer({ id: "dots-names", type: "symbol", source: "dots", minzoom: 12.5, filter: filter(),
    layout: { ...LABEL, "text-field": ["get", "name"], "text-size": 11.5 }, paint: HALO }, "other-names");
  // On top of everything, and shown even when its group is turned off.
  for (const [group, [, colour]] of Object.entries(GROUPS)) map.addImage(`pin-${group}`, ...pinImage(colour));
  map.addLayer({ id: "spot", type: "symbol", source: "dots", filter: ["==", ["get", "group"], "spot"],
    layout: { "icon-image": ["get", "pin"], "icon-anchor": "bottom", "icon-allow-overlap": true, "text-allow-overlap": true, "text-font": LABEL["text-font"],
      "text-field": ["get", "name"], "text-size": 15, "text-anchor": "left", "text-justify": "left", "text-offset": [1.4, -1.7] }, paint: HALO });

  // ---------- one hotel, stop or sight ----------

  function markRow() {
    for (const row of document.querySelectorAll("[data-spot]")) row.ariaCurrent = row.dataset.spot === picked?.key ? "true" : null;
  }

  function showSpot(spot, fly = false) {
    picked = spot;
    draw();
    markRow();
    const kind = kindName(spot.kind);
    $("spot").replaceChildren(
      make("b", "", spot.name || `${kind}, no name on the map`),
      make("small", "", [spot.name && kind, spot.where, spot.hours].filter(Boolean).join(" · ")),
      ...[spot.phone && link(spot.phone, `tel:${spot.phone.replace(/[^\d+]/g, "")}`), " ", spot.website && link("Open its page", spot.website)].filter(Boolean),
      button("close", "×", hideSpot));
    $("spot").lastChild.ariaLabel = "Close";
    $("spot").hidden = false;
    if (!fly) return;
    makeRoom();
    pilot.fly({ center: [spot.lon, spot.lat], zoom: Math.max(map.getZoom(), SPOT_ZOOM) },
      { ...covered(), ...(isNarrow() && { top: 110 }) }, true);  // on a phone, below the box with its name
  }

  function hideSpot() {
    $("spot").hidden = true;
    picked = null;
    draw();
    markRow();
  }

  function spotAt({ x, y }, reach = 6) {
    return map.queryRenderedFeatures([[x - reach, y - reach], [x + reach, y + reach]], { layers: ["dots"] })[0]?.properties;
  }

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
    };
    return make("label", "", input, dot, title);
  };
  $("layers").append(toggle("clouds", "Drifting snow clouds", "#f4f9ff"), ...Object.entries(GROUPS).map(([key, [title, colour]]) => toggle(key, title, colour)));
  showClouds(on.clouds);

  // An open place shows only its own dots; the stops of a drive wait until it is closed.
  function setPlace(open) {
    atPlace = open;
    found = {};
    hideSpot();
  }

  return { showSpot, hideSpot, spotAt, openPlace: () => setPlace(true), closePlace: () => setPlace(false),
    showFound(part, items) { found[part] = items.map(spotFrom); draw(); },
    showDriveStops(stops) { drive = stops.map(spotFrom); draw(); } };
}
