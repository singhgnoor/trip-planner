// The 3D map itself: pictures, mountains, roads and the dots of the places.
import { $, BANDS, EXAGGERATION, MIN_CM, collection, hours, isNarrow, point, snowTotal } from "./util.js";

const FONT = ["Segoe UI Semibold, Open Sans, sans-serif"];
const SHARPNESS = [1.5, 1.25, 1].map(r => Math.min(r, devicePixelRatio)).filter((r, i, all) => all.indexOf(r) === i);
export const NO_KEYS = ["in", ["get", "key"], ["literal", []]];
export const HALO = { "text-color": "#ffffff", "text-halo-color": "#0a1420", "text-halo-width": 1.6 };
export const LABEL = { "text-font": FONT, "text-variable-anchor": ["left", "right", "top", "bottom"], "text-radial-offset": 1.1, "text-justify": "auto" };

// If this computer cannot keep up while the map moves, lower the sharpness one step.
function keepSmooth(map) {
  let level = 0, last = 0, frames = [];
  map.on("movestart", () => { last = 0; frames = []; });
  map.on("render", () => {
    const now = performance.now();
    if (last && map.isMoving() && !document.hidden && now - last < 250) frames.push(now - last);
    last = now;
  });
  map.on("moveend", () => {
    if (frames.length < 30 || level === SHARPNESS.length - 1) return;
    const typical = frames.sort((a, b) => a - b)[frames.length >> 1];
    if (typical > 24) map.setPixelRatio(SHARPNESS[++level]);  // under about 40 frames a second
  });
}

function mapStyle() {
  const tiles = (kind, maxzoom) => ({ tiles: [`${location.origin}/tiles/${kind}/{z}/{x}/{y}`], tileSize: 256, maxzoom });
  const terrain = { type: "raster-dem", encoding: "terrarium", ...tiles("terrain", 12) };
  return {
    version: 8,
    // Round Earth when zoomed out; flat when close, which is what allows blue sky and haze.
    projection: { type: ["interpolate", ["linear"], ["zoom"], 5.5, "vertical-perspective", 6.5, "mercator"] },
    // There is no "glyphs" address on purpose: names are then drawn with this computer's own fonts.
    sources: {
      satellite: { type: "raster", ...tiles("bare", 14), attribution: '<a href="https://cloudless.eox.at">EOxCloudless</a> by EOX IT Services GmbH (Contains modified Copernicus Sentinel data 2020), old snow removed' },
      ground: { ...terrain, attribution: 'Terrain: <a href="https://github.com/tilezen/joerd/blob/master/docs/attribution.md">Mapzen, SRTM and others</a>' },
    },
    terrain: { source: "ground", exaggeration: EXAGGERATION },
    sky: { "sky-color": "#2f6fb5", "horizon-color": "#c9dff0", "fog-color": "#b4cbdc", "sky-horizon-blend": 0.7, "horizon-fog-blend": 0.7, "fog-ground-blend": 0.82,
      "atmosphere-blend": ["interpolate", ["linear"], ["zoom"], 0, 1, 5, 0.9, 6.5, 0] },
    layers: [
      { id: "background", type: "background", paint: { "background-color": "#0b1a2a" } },
      { id: "satellite", type: "raster", source: "satellite", paint: { "raster-saturation": 0.1, "raster-contrast": -0.08, "raster-brightness-min": 0.1, "raster-fade-duration": 150 } },
    ],
  };
}

export async function makeMap(home, showWarning) {
  // Stand on the plains at home and look north-east, towards the Himalaya.
  const map = new maplibregl.Map({
    container: "map", style: mapStyle(), center: [home.lon + 0.75, home.lat + 0.85], zoom: isNarrow() ? 6.3 : 7.3, pitch: 58, bearing: 28,
    minZoom: 2.5, maxZoom: 14, maxPitch: 78, attributionControl: false,
    // Speed: 200% Windows scaling would mean drawing 4x the pixels, for little visible gain.
    pixelRatio: SHARPNESS[0], fadeDuration: 150, maxTileCacheZoomLevels: 6,
    canvasContextAttributes: { powerPreference: "high-performance", antialias: false },
  });
  keepSmooth(map);
  map.addControl(new maplibregl.NavigationControl({ visualizePitch: true }), "top-right");
  map.addControl(new maplibregl.AttributionControl({ compact: isNarrow(), customAttribution:
    'Weather: <a href="https://open-meteo.com/">Open-Meteo</a> (CC BY 4.0) | Roads, hotels and stops: &copy; <a href="https://www.openstreetmap.org/copyright">OpenStreetMap contributors</a>, roads via <a href="https://project-osrm.org/">OSRM</a>' }));
  let failures = 0;
  map.on("error", e => {
    console.error("Map error:", e.sourceId || "", e.error && e.error.message);
    if (++failures === 5) showWarning("Some map pictures are not loading. Check your internet connection.");
  });
  await new Promise(done => map.once("style.load", done));  // show places at once, terrain fills in behind
  return map;
}

export function addPlaces(map, data) {
  const places = data.places.map(p => {
    const cm = snowTotal(p);
    return point(p, { id: p.id, name: p.name, cm, closed: p.closed, home: p.id === data.home,
      detail: `${Math.round(cm)} cm` + (p.minutes === null ? "" : ` · ${hours(p.minutes)}`) });
  });
  map.addSource("places", { type: "geojson", data: collection(places), maxzoom: 10 });
  map.addSource("roads", { type: "geojson", data: collection(data.roads.map(r => ({
    type: "Feature", properties: { key: r.key, closed: r.closed }, geometry: { type: "LineString", coordinates: r.line } }))) });

  const width = (...sizes) => ["interpolate", ["linear"], ["zoom"], ...[5, 9, 13].flatMap((zoom, i) => [zoom, sizes[i]])];
  const snowy = [">=", ["get", "cm"], MIN_CM], isHome = ["get", "home"];
  const plain = ["all", ["!", snowy], ["!", isHome]], round = { "line-join": "round", "line-cap": "round" };

  map.addLayer({ id: "drive", type: "line", source: "roads", filter: NO_KEYS, layout: round, paint: { "line-color": "#3dffb5", "line-width": width(6, 10, 16) } });
  map.addLayer({ id: "roads", type: "line", source: "roads", filter: ["!", ["get", "closed"]], layout: round, paint: { "line-color": "#ffe08a", "line-opacity": 0.9, "line-width": width(1.2, 3, 6) } });
  map.addLayer({ id: "roads-closed", type: "line", source: "roads", filter: ["get", "closed"], paint: { "line-color": "#ff5a4f", "line-width": width(1.2, 3, 6), "line-dasharray": [2, 1.5] } });
  map.addLayer({ id: "roads-ahead", type: "line", source: "roads", filter: NO_KEYS, layout: round, paint: { "line-color": "#ffffff", "line-width": width(2.5, 5, 9) } });
  map.addLayer({ id: "chosen", type: "circle", source: "places", filter: ["==", ["get", "id"], ""], paint: { "circle-radius": 21, "circle-color": "#ffffff40", "circle-stroke-color": "#ffffff", "circle-stroke-width": 2.5 } });
  map.addLayer({ id: "other", type: "circle", source: "places", minzoom: 7.5, filter: plain, paint: { "circle-radius": 4, "circle-color": "#ffffff", "circle-stroke-color": "#0a1420", "circle-stroke-width": 1.5 } });
  map.addLayer({ id: "snow", type: "circle", source: "places", filter: ["all", snowy, ["!", isHome]], layout: { "circle-sort-key": ["get", "cm"] }, paint: {
    "circle-radius": ["interpolate", ["linear"], ["get", "cm"], 1, 6, 30, 10, 100, 15],
    "circle-color": ["step", ["get", "cm"], BANDS[0][1], ...BANDS.slice(1).flatMap(([from, colour]) => [from, colour])],
    "circle-stroke-color": ["case", ["get", "closed"], "#ff5a4f", "#ffffff"], "circle-stroke-width": 2.5 } });
  map.addLayer({ id: "home", type: "circle", source: "places", filter: isHome, paint: { "circle-radius": 9, "circle-color": "#ffc21a", "circle-stroke-color": "#ffffff", "circle-stroke-width": 3 } });

  map.addLayer({ id: "other-names", type: "symbol", source: "places", minzoom: 8.5, filter: plain, layout: { ...LABEL, "text-field": ["get", "name"], "text-size": 12 }, paint: HALO });
  map.addLayer({ id: "snow-names", type: "symbol", source: "places", filter: ["all", snowy, ["!", isHome]], layout: { ...LABEL, "symbol-sort-key": ["-", ["get", "cm"]],
    "text-field": ["format", ["get", "name"], {}, "\n", {}, ["get", "detail"], { "font-scale": 0.86 }], "text-size": 14 }, paint: HALO });
  map.addLayer({ id: "home-name", type: "symbol", source: "places", filter: isHome, layout: { ...LABEL, "text-field": ["concat", ["get", "name"], " (home)"], "text-size": 15 }, paint: HALO });
}

// The nearest place to a click, or null. Forgiving, so small dots are easy to hit.
const PLACE_DOTS = ["snow", "home", "other"], PLACE_NAMES = ["snow-names", "home-name", "other-names"];
export function placeAt(map, { x, y }, reach = 8) {
  const hits = map.queryRenderedFeatures([[x - reach, y - reach], [x + reach, y + reach]], { layers: [...PLACE_DOTS, ...PLACE_NAMES] });
  if (!hits.length) return null;
  const distance = f => { const q = map.project(f.geometry.coordinates); return Math.hypot(q.x - x, q.y - y); };
  const onName = map.queryRenderedFeatures([x, y], { layers: PLACE_NAMES })[0];
  const onDot = hits.filter(f => PLACE_DOTS.includes(f.layer.id)).sort((a, b) => distance(a) - distance(b))[0];
  return (onDot || onName || hits[0]).properties.id;
}

// A hand over anything that can be clicked. One search for all layers, a few times a second, never while moving.
export function pointerOver(map, layers) {
  let last = 0;
  map.on("mousemove", e => {
    if (map.isMoving() || e.originalEvent.timeStamp - last < 60) return;
    last = e.originalEvent.timeStamp;
    map.getCanvas().style.cursor = map.queryRenderedFeatures(e.point, { layers }).length ? "pointer" : "";
  });
}

// Wait until the map stands still, the short glide after a flight included. Filling lists and adding dots
// while it moves makes it stutter. On a slow connection "idle" can take long, so do not wait for it forever.
export async function still(map) {
  while (map.isMoving()) {
    await new Promise(done => map.once("moveend", done));
    await new Promise(done => { map.once("idle", done); setTimeout(done, 1500); });
  }
}
export { PLACE_DOTS };

// How much of each side of the screen is covered, so the camera can aim at the middle of what is left.
export function covered({ card = true, panel = $("panel").open } = {}) {
  if (isNarrow()) return { top: 0, left: 0, right: 0, bottom: card ? Math.round(innerHeight * 0.55) : 0 };
  return { top: 0, left: panel ? 320 : 0, right: card ? 430 : 0, bottom: 0 };
}

// Fold the panel where it and a card would leave too little of the map.
export function makeRoom() {
  if (innerWidth < 1100) $("panel").open = false;
}

// Moves the camera. MapLibre keeps the old ground height during a flight. freezeElevation makes it take
// the real height on landing, which moves the view slightly, so glide the last bit to the target.
export function makePilot(map, calm) {
  let settling = null;
  map.on("movestart", e => { if (e.originalEvent) settling = null; });  // the user took over
  map.on("idle", () => {
    if (!settling) return;
    const view = settling, now = map.getCenter();
    settling = null;
    const near = 0.003 * 2 ** (10.6 - view.zoom);  // about 7 pixels
    if (Math.hypot(now.lng - view.center[0], now.lat - view.center[1]) < near && Math.abs(map.getZoom() - view.zoom) < 0.05) return;
    calm.matches ? map.jumpTo(view) : map.easeTo({ ...view, duration: 600, freezeElevation: true });
  });
  return {
    fly(view, padding, settle = false) {
      settling = settle ? { center: view.center, zoom: view.zoom } : null;
      const whole = { ...view, padding };
      calm.matches ? map.jumpTo(whole) : map.flyTo({ ...whole, duration: 2600, curve: 1.3, freezeElevation: true });
    },
    stop() { settling = null; },
  };
}
