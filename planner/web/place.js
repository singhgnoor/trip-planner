// The card of one place: its snow, the road ahead, and the parts that load after the click.
import { $, accessText, button, colourOf, dayText, hours, isNarrow, make, snowTotal } from "./util.js";
import { NO_KEYS, covered } from "./map.js";
import { showSections } from "./sections.js";

function skyText(code) {  // WMO weather codes, as used by Open-Meteo
  if (code === null) return "";
  if (code >= 95) return "Thunderstorm";
  if ((code >= 71 && code <= 77) || code === 85 || code === 86) return "Snow";
  if ([56, 57, 66, 67].includes(code)) return "Freezing rain";
  if (code >= 80) return "Showers";
  if (code >= 61) return "Rain";
  if (code >= 51) return "Drizzle";
  if (code >= 45) return "Fog";
  return ["Clear", "Mostly clear", "Partly cloudy", "Cloudy"][code] || "";
}

function dayRow(day, most) {
  const cm = day.snow || 0, bar = make("div", "bar");
  bar.style.cssText = `width:${cm / most * 100}%;background:${colourOf(cm)}`;
  const text = cm >= 0.1 ? `${cm < 1 ? cm.toFixed(1) : Math.round(cm)} cm` : skyText(day.code);
  const chance = day.chance === null || (cm < 0.1 && day.code < 51) ? "" : ` · ${day.chance}% likely`;
  const temp = day.high === null || day.low === null ? "–" : `${Math.round(day.low)}° / ${Math.round(day.high)}°`;
  return make("div", "day", make("div", "", dayText(day.date + "T00:00", { weekday: "short", day: "numeric", month: "short" })),
    make("div", "", cm >= 0.1 ? bar : null, make("small", "", text + chance)), make("div", "temp", temp));
}

// A place in a list: drive time, name, its snow and any warning. Also used by the drive card.
export function placeButton(place, stop, choose) {
  const cm = snowTotal(place);
  const best = (place.snow || []).reduce((a, b) => b[1] > a[1] ? b : a, ["", 0]);
  const snowText = make("b", "", place.snow === null ? "no data" : cm ? `${Math.round(cm)} cm` : "no snow");
  if (cm) snowText.style.color = cm >= 30 ? "#a9b4ff" : "#9adcff"; else snowText.style.cssText = "font-weight:400;color:var(--quiet)";
  const row = button("stop", "", () => choose(place.id));
  row.append(make("span", "", hours(stop.minutes)),
    make("div", "", place.name, cm ? make("small", "", `most on ${dayText(best[0] + "T00:00")}`) : null,
      stop.access ? make("small", stop.closed ? "shut" : "", accessText(stop.access)) : null), snowText);
  return row;
}

export function setUpPlaces(map, data, pilot, dots) {
  const byId = new Map(data.places.map(p => [p.id, p])), home = byId.get(data.home);
  let stop = null;

  function choose(id) {
    const place = byId.get(id), cm = snowTotal(place);
    stop?.abort();
    stop = new AbortController();
    dots.hideSpot();
    dots.clearDots();

    $("name").textContent = place.name;
    $("facts").textContent = [place.state, `${place.elevation_m.toLocaleString("en-IN")} m`,
      id === data.home ? "home" : place.minutes === null ? `no road link from ${home.name}` : `${hours(place.minutes)} from ${home.name}`].join(" · ");
    $("access").textContent = accessText(place.access);
    $("access").hidden = !place.access;
    $("drive-here").hidden = id === data.home || place.minutes === null;
    $("drive-here").dataset.id = id;
    $("total").textContent = !place.daily ? "No forecast available" : cm ? `${Math.round(cm)} cm of snow in ${place.daily.length} days` : `No snow in the next ${place.daily.length} days`;
    const most = Math.max(10, ...(place.daily || []).map(d => d.snow || 0));
    $("days").replaceChildren(...(place.daily || []).map(d => dayRow(d, most)));

    const isPlace = n => byId.get(n.id).type !== "junction";
    const ahead = place.nearby.filter(n => n.ahead && isPlace(n));
    const around = place.nearby.filter(n => !n.ahead && n.id !== data.home && isPlace(n)).slice(0, 6);
    const buttons = list => list.map(n => placeButton(byId.get(n.id), n, choose));
    $("ahead-title").textContent = ahead.length ? `If you drive on from ${place.name}` : `Nothing further within 4 hours of ${place.name}`;
    $("ahead").replaceChildren(...buttons(ahead));
    $("around").replaceChildren(...buttons(around));
    $("around-title").hidden = !around.length;

    // Light up the road ahead, and turn the camera to look along it.
    const onward = new Set([id, ...place.nearby.filter(n => n.ahead).map(n => n.id)]);
    const keys = data.roads.map(r => r.key).filter(key => key.split(">").every(end => onward.has(end)));
    map.setFilter("roads-ahead", ["all", ["!", ["get", "closed"]], ["in", ["get", "key"], ["literal", keys]]]);
    map.setFilter("chosen", ["==", ["get", "id"], id]);
    const target = ahead.filter(n => !n.closed).map(n => byId.get(n.id)).sort((a, b) => snowTotal(b) - snowTotal(a))[0];
    const bearing = target ? Math.atan2((target.lon - place.lon) * Math.cos(place.lat * Math.PI / 180), target.lat - place.lat) * 180 / Math.PI : map.getBearing();

    $("drive").hidden = true;
    $("place").hidden = false;
    $("place").scrollTop = 0;
    $("name").focus({ preventScroll: true });
    if (isNarrow()) $("panel").open = false;
    pilot.fly({ center: [place.lon, place.lat], zoom: 10.6, pitch: 64, bearing }, covered(), true);

    // A short wait, so skipping through places does not start lookups for each one.
    const { signal } = stop;
    $("sections").replaceChildren();
    setTimeout(() => signal.aborted || showSections(map, $("sections"), id, signal, dots.showSpot, dots.showSights), 500);
  }

  function close() {
    stop?.abort();
    stop = null;
    pilot.stop();
    $("place").hidden = true;
    $("go").value = "";
    dots.hideSpot();
    dots.showSights([]);
    map.setFilter("roads-ahead", NO_KEYS);
    map.setFilter("chosen", ["==", ["get", "id"], ""]);
  }

  return { choose, close, byId };
}
