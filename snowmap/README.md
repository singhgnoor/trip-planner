# Snow map, native

Himachal's real mountains in a Windows app written in Rust with Bevy. This is the smoothness
test: a flying camera and a frame counter, with no places or weather yet.

```powershell
.venv\Scripts\python.exe weather\build_terrain.py          # once: downloads and packs the mountains
cargo run --release --manifest-path snowmap\Cargo.toml
```

W A S D fly, E and Q go up and down, drag to look, scroll changes speed, Shift goes faster,
T starts the tour, V switches vsync, F11 leaves full screen, Esc quits.

`--gpu radeon` or `--gpu nvidia` picks the graphics chip. `--bench 15 --calm` flies the tour for
15 seconds and prints the frame rate. Close other heavy programs first, as they change the result.

Why it is fast: everything is loaded before you fly, near ground is drawn finely and far ground
coarsely, and the graphics card shapes one shared grid into every mountain.
