// Starts the page: gets the forecast, makes the map and connects the parts.
import { $, BANDS, MIN_CM, ask, calm, isNarrow, make, recall, remember, snowTotal } from "./util.js";
import { PLACE_DOTS, addPlaces, covered, makeMap, makePilot, placeAt, pointerOver } from "./map.js";
import { snowClouds } from "./clouds.js";
import { setUpDots } from "./dots.js";
import { setUpPlaces } from "./place.js";
import { setUpDrive } from "./drive.js";

const showWarning = text => { $("warning").textContent = text; $("warning").hidden = false; $("panel").open = true; };

function drawLegend() {
  for (const [colour, text] of BANDS.map(b => [b[1], b[2]])) {
    const dot = make("i", "dot");
    dot.style.background = colour;
    $("legend").append(make("li", "", dot, text));
  }
  const ring = make("i", "dot");
  ring.style.cssText = "border:3px solid var(--closed)";
  $("legend").append(make("li", "wide", ring, "red ring: road usually closed in winter"));
}

async function loadData() {
  const home = recall("home", "");
  try {
    return await ask(`/api/map${home ? `?home=${encodeURIComponent(home)}` : ""}`);
  } catch (error) {
    if (!home) throw error;
    remember("home", "");  // the remembered home town may have been taken off the list
    return ask("/api/map");
  }
}

function describe(data, home) {
  const count = data.places.filter(p => snowTotal(p) >= MIN_CM).length, known = data.places.some(p => p.daily);
  $("title").textContent = known ? `Snow at ${count} places in the next ${data.forecast_days} days` : "No forecast available";
  const updated = data.fetched_at && new Date(data.fetched_at * 1000).toLocaleString("en-IN", { day: "numeric", month: "short", hour: "numeric", minute: "2-digit" });
  $("sub").textContent = `Click a dot to fly there. Labels show total snow and the estimated drive from ${home.name}.` + (updated ? ` Forecast updated ${updated}.` : "");
  if (data.warnings.length) showWarning(data.warnings.join(" "));
}

function fillMenus(data) {
  const sorted = data.places.filter(p => p.type !== "junction").sort((a, b) => a.name.localeCompare(b.name));
  const options = named => sorted.map(p => new Option(named(p), p.id));
  $("go").append(...options(p => { const cm = snowTotal(p); return p.name + (cm ? ` (${Math.round(cm)} cm)` : ""); }));
  $("from").append(...options(p => p.name));
  $("to").append(...options(p => p.name));
  $("home").append(...options(p => p.name));
  $("from").value = $("home").value = data.home;
  $("home").onchange = () => { remember("home", $("home").value); location.reload(); };
}

async function start() {
  drawLegend();
  if (innerHeight < 700) $("legend-panel").open = false;
  if (innerHeight < 560 || isNarrow()) $("panel").open = false;  // leave room for the map
  if (!window.maplibregl) throw new Error("The 3D map library could not be loaded. The first start needs internet: connect, then reload this page.");
  const data = await loadData();
  const home = data.places.find(p => p.id === data.home);
  fillMenus(data);
  describe(data, home);

  const map = await makeMap(home, showWarning);
  addPlaces(map, data);
  const overview = { center: map.getCenter(), zoom: map.getZoom(), pitch: map.getPitch(), bearing: map.getBearing() };
  const pilot = makePilot(map, calm);
  const dots = setUpDots(map, pilot, snowClouds(map, data));
  const places = setUpPlaces(map, data, pilot, dots);
  const drive = setUpDrive(map, data, pilot, dots, places);

  const closeCard = () => {  // closing a place that was opened from a drive goes back to the drive
    if (!$("place").hidden) {
      places.close();
      $("drive").hidden = !drive.active();
    } else drive.close();
  };
  map.on("click", e => {
    const id = placeAt(map, e.point), spot = !id && dots.spotAt(e.point);
    if (id) places.choose(id); else if (spot) dots.showSpot(spot);
  });
  pointerOver(map, [...PLACE_DOTS, "dots"]);
  $("go").onchange = () => $("go").value && places.choose($("go").value);
  for (const x of document.querySelectorAll(".card .close")) x.onclick = closeCard;
  for (const back of document.querySelectorAll(".card .back")) back.onclick = () => { places.close(); drive.close(); pilot.fly(overview, covered({ card: false, panel: false })); };
  addEventListener("keydown", e => {
    if (e.key === "Escape") $("spot").hidden ? closeCard() : dots.hideSpot();
  });
}

start().catch(error => { console.error(error); $("title").textContent = "The map could not load"; showWarning(error.message); });
