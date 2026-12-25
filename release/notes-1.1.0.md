The release is now the native Windows app. Nothing else has to be installed.

### New

- Hotels, sights, fuel and medical stops appear around the open place, and only there
- Choosing one marks it with a named pin and highlights it in the list
- Big towns start with 30 hotels, spread out; **Show all** adds the rest
- Each category can be turned on or off

### Installation

Requires 64-bit Windows 10 or 11 and a graphics card that supports Vulkan or DirectX 12.

Extract all of `trip-planner-1.1.0-windows.zip` and run `snowmap.exe`. It opens full screen: F11 leaves full screen, and Esc
closes what is open, then the app. Windows may warn that the publisher is unknown, because the app is not signed.

The browser version, which also plans drives, is at <http://127.0.0.1:8000> while the app is running.

### Known limitations

- The app has no drive planner yet.
- Road closures are typical winter patterns, not live status.
- Drive times are estimates, and OpenStreetMap data can be incomplete.
- News needs a free GNews key; see the [README](https://github.com/singhgnoor/trip-planner#configuration).
- For non-commercial use, as required by the weather, news and satellite services. The terrain data is under CC BY-NC-SA 4.0.
