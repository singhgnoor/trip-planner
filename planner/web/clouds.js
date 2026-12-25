import { $, EXAGGERATION, MIN_CM, calm } from "./util.js";

// Drifting snow clouds over places with snow due today or tomorrow.
// They live on their own canvas, so the drift never makes the 3D map redraw.
export function snowClouds(map, data) {
  const canvas = $("clouds"), ctx = canvas.getContext("2d");
  const spots = data.places.map((p, i) => ({ at: [p.lon, p.lat], up: p.elevation_m * EXAGGERATION, seed: i * 2.4,
    cm: (p.daily || []).slice(0, 2).reduce((sum, d) => sum + (d.snow || 0), 0) })).filter(s => s.cm >= MIN_CM);

  // Soft puffs are painted once here, then only copied.
  const puffs = [0, 1, 2].map(n => {
    const c = document.createElement("canvas"), g = c.getContext("2d");
    c.width = 256; c.height = 160;
    for (let i = 0; i < 26; i++) {
      const angle = i * 2.4 + n, far = Math.sqrt(i / 26), r = 26 + (i * 37 + n * 19) % 26;
      const x = 128 + Math.cos(angle) * far * 74, y = 84 + Math.sin(angle) * far * 30;
      const soft = g.createRadialGradient(x, y, 0, x, y, r);
      soft.addColorStop(0, "#f4f9ff48"); soft.addColorStop(1, "#f4f9ff00");
      g.fillStyle = soft; g.fillRect(0, 0, 256, 160);
    }
    return c;
  });

  // map.project() searches the terrain for the height every time, which took 24 ms a frame
  // for all clouds. We already know how high each town is, so hand that over instead.
  function onScreen(spot, east, north) {
    const at = new maplibregl.LngLat(spot.at[0] + east, spot.at[1] + north), height = () => spot.up;
    return map.transform.locationToScreenPoint
      ? map.transform.locationToScreenPoint(at, { getElevationForLngLat: height, getElevationForLngLatZoom: height }) : map.project(at);
  }

  function place() {  // where each cloud sits on the screen, only needed when the map moves
    for (const s of spots) {
      const q = onScreen(s, 0, 0), side = onScreen(s, 0.12, 0), up = onScreen(s, 0, 0.12);
      const size = Math.max(Math.hypot(side.x - q.x, side.y - q.y), Math.hypot(up.x - q.x, up.y - q.y)) * 4.4;
      s.x = q.x; s.y = q.y;
      s.w = Math.min(520, Math.max(40, size * (0.8 + Math.min(s.cm, 60) / 100)));
      s.show = q.x > -s.w && q.y > -s.w && q.x < innerWidth + s.w && q.y < innerHeight + s.w && !map.transform.isLocationOccluded?.(maplibregl.LngLat.convert(s.at));
    }
  }

  function draw(now) {
    const t = calm.matches ? 0 : now / 1000;
    ctx.clearRect(0, 0, canvas.width, canvas.height);
    for (const s of spots) {
      if (!s.show) continue;
      const h = s.w * 0.62, top = s.y - h * 0.95, strength = 0.34 + Math.min(s.cm, 50) / 50 * 0.3;
      const count = s.cm >= 20 ? 3 : 2;
      for (let n = 0; n < count; n++) {
        const phase = t * (0.16 + n * 0.05) + s.seed + n * 2.1;
        ctx.globalAlpha = strength * (0.8 + 0.2 * Math.sin(phase * 1.3));
        ctx.drawImage(puffs[n], s.x - s.w / 2 + Math.sin(phase) * s.w * 0.16, top + Math.cos(phase * 0.8) * h * 0.06, s.w, h);
      }
      if (s.w < 60) continue;
      ctx.fillStyle = "#fff";  // a few falling flakes, so it reads as snow and not just cloud
      const flakes = Math.min(16, 5 + Math.round(s.cm / 4));
      for (let i = 0; i < flakes; i++) {
        const fall = (i * 0.618 + t * (0.1 + i % 3 * 0.03) + s.seed) % 1;
        const x = s.x + ((i * 0.382 + s.seed) % 1 - 0.5) * s.w * 0.62 + Math.sin(t + i) * 4, r = Math.min(2, s.w / 130) + i % 2 * 0.5;
        ctx.globalAlpha = Math.sin(fall * Math.PI) * 0.9;
        ctx.fillRect(x, top + h * (0.6 + fall * 0.75), r, r);
      }
    }
  }

  function resize() { canvas.width = innerWidth; canvas.height = innerHeight; place(); draw(performance.now()); }
  let last = 0, on = false;
  function drift(now) {  // 20 frames a second is plenty for a slow drift; browsers pause this in hidden tabs
    if (!on) return;
    if (now - last >= 48 && !map.isMoving()) { last = now; draw(now); }
    requestAnimationFrame(drift);
  }
  addEventListener("resize", () => on && resize());
  map.on("render", () => {
    if (!on) return;
    place();
    if (map.isMoving() || calm.matches) draw(performance.now());
  });

  return function show(wanted) {
    if (wanted === on) return;
    on = wanted;
    canvas.hidden = !on;
    if (!on) return;
    resize();
    if (!calm.matches) requestAnimationFrame(drift);
  };
}
