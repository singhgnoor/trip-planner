# Windows app

The trip planner as a native Windows app, written in Rust with Bevy: North India's real mountains,
snow clouds where snow is due in the next two days, roads, and a card for every place. It reads
everything from the planner's local service, so it always agrees with the browser map.

The [release](https://github.com/singhgnoor/trip-planner/releases) includes everything it needs: extract it and run
`snowmap.exe`.

## Building from source

Requires the planner (see the main README), [Rust](https://rustup.rs), and a graphics
card that supports Vulkan or DirectX 12.

```powershell
.venv\Scripts\python.exe weather\build_terrain.py          # once: downloads and packs the mountains (400 MB)
cargo run --release --manifest-path snowmap\Cargo.toml
```

The first build takes several minutes. The app starts the planner's service itself if it is not running.

## Controls

| Input | Action |
|---|---|
| Drag | move |
| Right-drag, or Q and E | turn and tilt |
| Mouse wheel, or pinch on a touchpad | zoom to the pointer |
| Two-finger scroll on a touchpad, or Shift and the wheel | tilt the view, from straight down to the horizon |
| Click the compass | face north; click again to look straight down; again to tilt back |
| Drag the compass | turn and tilt |
| Click a dot, or type in the search box | fly there and open its card |
| Click a hotel, sight or stop, on the map or in the card | mark it with a pin; from the card, also fly there |
| T | take a tour |
| F | show the frame rate |
| F11 | leave full screen |
| Esc | let go of the pin, then close the card, then the app |

`--gpu radeon` or `--gpu nvidia` picks the graphics chip, and `--port` picks the planner's port.

## How it works

| File | Job |
|---|---|
| `data.rs` | asks the planner for places, roads, forecasts, news, hotels and stops, in the background |
| `world.rs` | reads `assets/terrain.bin`, the eastern places in `east.bin`, and the coarser land around both in `horizon.bin` |
| `mountains.rs`, `terrain.wesl` | the land |
| `roads.rs`, `clouds.rs` and their `.wesl` files | roads and snow clouds |
| `view.rs`, `touchpad.rs` | the camera, and telling a pinch from a scroll |
| `panel.rs` | dots, names, the left panel and the cards |
| `spots.rs` | hotels, sights and stops of the open place or drive: dots, the pin and their rows |
| `settings.rs` | home town and switches, kept in `settings.json` |

It is fast because everything is loaded before you fly, near ground is drawn finely and far ground
coarsely, and the whole land is drawn in a few batches. Measure with `--bench 15 --calm`, and find
what is slow with `--profile` and `--without clouds|roads|panel`. Close other heavy programs first.

`terrain.bin`, `east.bin` and `horizon.bin` are made from EOX satellite imagery, shared under [CC BY-NC-SA 4.0](assets/LICENSE.md).
They are too large for the repository, so build them as above or copy them from a release.
