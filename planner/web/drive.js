// A drive between two places: the road, the snow on the way, the stops in order and long gaps without fuel.
import { $, ask, hours, isNarrow, make, snowTotal } from "./util.js";
import { NO_KEYS } from "./map.js";
import { fill, longList, stopRow } from "./sections.js";
import { placeButton } from "./place.js";

const LISTS = { "Fuel and charging": ["fuel", "ev"], "Hospitals, police, repair": ["hospital", "clinic", "pharmacy", "police", "repair"],
  "Food": ["food"], "ATMs, toilets, parking": ["atm", "toilets", "parking"], "Everything": null };

export function setUpDrive(map, data, pilot, dots, places) {
  let stop = null;

  function drawStops(found) {
    dots.showDriveStops(found.stops);
    const pick = make("select", "", ...Object.keys(LISTS).map(name => new Option(name)));
    pick.ariaLabel = "Which stops to list";
    const list = make("div");
    const draw = () => {
      const kinds = LISTS[pick.value], stops = found.stops.filter(s => !kinds || kinds.includes(s.kind));
      const where = s => `km ${Math.round(s.km)}${s.off_road_km >= 0.2 ? `, ${s.off_road_km.toFixed(1)} km off the road` : ""}`;
      list.replaceChildren(stops.length ? longList(stops.map(s => stopRow(s, where(s), dots.showSpot)), 12) : make("p", "", "None on the map along this road."));
    };
    pick.onchange = draw;
    draw();
    const gaps = found.fuel_gaps?.length ? found.fuel_gaps.map(g => make("div", "gap", g.text))
      : found.fuel_gaps ? [make("p", "", "No stretch over 40 km without a pump on the map. Pumps can still be shut or dry.")] : [];
    return [...gaps, make("p", "small", `Within ${found.near_km} km of the road, in driving order.`), pick, list];
  }

  function frame(route) {  // fit the whole road on the screen
    const bounds = new maplibregl.LngLatBounds(), keys = new Set(route.keys);
    for (const road of data.roads) if (keys.has(road.key)) for (const at of road.line) bounds.extend(at);
    const padding = isNarrow() ? { top: 60, left: 30, right: 30, bottom: 30 } : { top: 70, left: 340, right: 60, bottom: 60 };
    const height = isNarrow() ? 0.5 : 1, width = isNarrow() ? 0 : 390;
    // Work out the zoom for the part of the screen that the card leaves free.
    const { zoom, center } = map.cameraForBounds(bounds, { bearing: 0, pitch: 0,
      padding: { ...padding, right: padding.right + width, bottom: padding.bottom + innerHeight * (1 - height) } });
    pilot.fly({ center: isNarrow() ? center : bounds.getCenter(), zoom: Math.min(zoom - 0.1, 11), pitch: 30, bearing: 0 }, true);
  }

  async function show(from, to) {
    places.close();
    close();
    const mine = stop = new AbortController();
    const names = [from, to].map(id => places.byId.get(id).name);
    $("from").value = from;
    $("to").value = to;
    $("drive-name").textContent = names.join(" to ");
    $("drive-facts").textContent = "Working out the road…";
    for (const id of ["drive-warnings", "drive-places", "drive-stops"]) $(id).replaceChildren();
    $("drive-snow").textContent = "";
    $("drive").hidden = false;
    $("drive").scrollTop = 0;
    $("drive-name").focus({ preventScroll: true });
    if (isNarrow()) $("panel").open = false;

    const question = `from=${encodeURIComponent(from)}&to=${encodeURIComponent(to)}`;
    let route;
    try {
      route = await ask(`/api/drive?${question}`, { signal: mine.signal });
    } catch (error) {
      if (!mine.signal.aborted) $("drive-facts").textContent = error.message;
      return;
    }
    $("drive-facts").textContent = `${route.km} km · about ${hours(route.minutes)}`;
    if (route.stops.some(s => s.closed)) $("drive-warnings").replaceChildren(make("div", "gap", "Part of this road is usually closed at this time of year, and there is no other way on this map."));
    const onWay = route.stops.filter(s => places.byId.get(s.id).type !== "junction" || s.access);
    const snowy = onWay.filter(s => snowTotal(places.byId.get(s.id)));
    const known = onWay.some(s => places.byId.get(s.id).snow);
    $("drive-snow").textContent = !known ? "On the way (no forecast available)" : snowy.length
      ? `Snow at ${snowy.length} of ${onWay.length} places on the way` : "No snow due on the way";
    $("drive-places").replaceChildren(...onWay.map(s => placeButton(places.byId.get(s.id), s, places.choose)));
    map.setFilter("drive", ["in", ["get", "key"], ["literal", route.keys]]);
    frame(route);
    fill($("drive-stops"), `/api/drive/stops?${question}`, mine.signal, drawStops);
  }

  function close() {
    stop?.abort();
    stop = null;
    $("drive").hidden = true;
    dots.hideSpot();
    dots.showDriveStops([]);
    map.setFilter("drive", NO_KEYS);
  }

  $("drive-form").onsubmit = e => {
    e.preventDefault();
    show($("from").value, $("to").value);
  };
  $("drive-here").onclick = () => show(data.home, $("drive-here").dataset.id);

  return { close, active: () => stop !== null };
}
