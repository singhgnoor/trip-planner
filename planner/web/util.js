// Small helpers that every part of the page uses.

export const $ = id => document.getElementById(id);
export const MIN_CM = 1;  // same cut-off as snow.py: less than this is not worth a trip
export const BANDS = [[MIN_CM, "#9adcff", "1–10 cm"], [10, "#2f9bff", "10–30 cm"], [30, "#3f4dff", "30–75 cm"], [75, "#c13bff", "over 75 cm"]];
export const EXAGGERATION = 1.4;  // how much taller the mountains are drawn
export const calm = matchMedia("(prefers-reduced-motion: reduce)");

export const hours = m => `${Math.floor(m / 60)}h${String(m % 60).padStart(2, "0")}`;
export const snowTotal = p => (p.snow || []).map(([, cm]) => cm).filter(cm => cm >= MIN_CM).reduce((a, b) => a + b, 0);
export const colourOf = cm => BANDS.findLast(([from]) => cm >= from)?.[1] || "#8796a3";
export const collection = features => ({ type: "FeatureCollection", features });
export const point = (item, properties) => ({ type: "Feature", properties, geometry: { type: "Point", coordinates: [item.lon, item.lat] } });
export const isNarrow = () => innerWidth <= 700;
export const dayText = (date, options = { day: "numeric", month: "short" }) => new Date(date).toLocaleDateString("en-IN", options);
export const distance = km => km < 1 ? `${Math.round(km * 100) * 10} m` : `${km < 10 ? km.toFixed(1) : Math.round(km)} km`;
const KINDS = { fuel: "Fuel pump", ev: "EV charger", atm: "ATM" };
export const kindName = kind => KINDS[kind] || kind[0].toUpperCase() + kind.slice(1);
export const accessText = text => text.replace("ROAD USUALLY CLOSED", "Road usually closed").replace("check road", "Check road");

export function make(tag, className, ...content) {  // text is always added as text, never as HTML
  const e = document.createElement(tag);
  if (className) e.className = className;
  e.append(...content.filter(c => c !== null && c !== undefined && c !== ""));
  return e;
}

export function link(text, address) {
  if (!/^(https?:\/\/|tel:)/i.test(address || "")) return null;
  const a = make("a", "", text);
  a.href = address;
  a.target = "_blank";
  a.rel = "noopener noreferrer";
  return a;
}

export function button(className, text, onclick) {
  const b = make("button", className, text);
  b.type = "button";
  b.onclick = onclick;
  return b;
}

const pause = (ms, signal) => new Promise((done, stop) => {
  const timer = setTimeout(done, ms);
  signal?.addEventListener("abort", () => { clearTimeout(timer); stop(signal.reason); }, { once: true });
});

// Ask the planner. Slow lookups answer "working" at first, so ask again every second until they are done.
export async function ask(address, { signal, onWait } = {}) {
  for (;;) {
    let reply, body;
    try {
      reply = await fetch(address, { signal });
      body = await reply.json();
    } catch (error) {
      if (signal?.aborted) throw error;
      throw new Error("The planner is not answering. Is its window still open?");
    }
    if (!reply.ok || body.state === "failed") throw new Error(body.message);
    if (!body.state) return body;
    if (body.state === "done") return body.data;
    onWait?.(body.seconds);
    await pause(1000, signal);
  }
}

export function remember(key, value) {
  try { localStorage.setItem(key, JSON.stringify(value)); } catch { /* private window: just not remembered */ }
}

export function recall(key, otherwise) {
  try { return JSON.parse(localStorage.getItem(key)) ?? otherwise; } catch { return otherwise; }
}
