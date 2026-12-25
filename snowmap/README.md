# Snow map, native

The trip planner as a native Windows app, written in Rust with Bevy: North India's real mountains,
snow clouds where snow is due in the next two days, roads, and a card for every place. It reads
everything from the planner's local service, so it always agrees with the browser map.

## Run it

You need the planner set up first (see the main README), [Rust](https://rustup.rs), and a graphics
card that supports Vulkan or DirectX 12.

```powershell
.venv\Scripts\python.exe weather\build_terrain.py          # once: downloads and packs the mountains (360 MB)
cargo run --release --manifest-path snowmap\Cargo.toml
```

The first build takes several minutes. The app starts the planner's service itself if it is not running.

| Do this | To |
|---|---|
| Drag | move |
| Right-drag, or Q and E | turn and tilt |
| Mouse wheel, or pinch on a touchpad | zoom to the pointer |
| Two-finger scroll on a touchpad, or Shift and the wheel | tilt the view, from straight down to the horizon |
| Click the compass | face north; click again to look straight down; again to tilt back |
| Drag the compass | turn and tilt |
| Click a dot, or type in the search box | fly there and open its card |
| T | take a tour |
| F | show the frame rate |
| F11 | leave full screen |
| Esc | close the card, then the app |

`--gpu radeon` or `--gpu nvidia` picks the graphics chip, and `--port` picks the planner's port.

## How it works

| File | Job |
|---|---|
| `data.rs` | asks the planner for places, roads, forecasts, news, hotels and stops, in the background |
| `world.rs` | reads `assets/terrain.bin`, and the coarser land around it in `horizon.bin` |
| `mountains.rs`, `terrain.wesl` | the land |
| `roads.rs`, `clouds.rs` and their `.wesl` files | roads and snow clouds |
| `view.rs`, `touchpad.rs` | the camera, and telling a pinch from a scroll |
| `panel.rs` | dots, names, the search panel and the card |

It is fast because everything is loaded before you fly, near ground is drawn finely and far ground
coarsely, and the whole land is drawn in a few batches. Measure with `--bench 15 --calm`, and find
what is slow with `--profile` and `--without clouds|roads|panel`. Close other heavy programs first.

`terrain.bin` and `horizon.bin` are made from EOX satellite imagery, whose licence does not allow passing it on.
Everyone builds their own copy, for non-commercial use.
