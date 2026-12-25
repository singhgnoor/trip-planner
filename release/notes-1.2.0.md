The Windows app now does everything the browser version does.

### New

- **Drive planner:** the road between two places, the snow on the way, stops in driving order, and warnings for closed roads
  and long gaps without fuel
- **Links:** news, websites, phone numbers and sources open with a click
- **Home town:** choose it in the left panel; drive times start there
- **Eastern places:** Darjeeling, Gangtok, Lachung, Tsomgo Lake, Siliguri, Tezpur, Bomdila, Dirang and Tawang
- Snow clouds can be turned off, and stops are grouped by type

### Installation

Requires 64-bit Windows 10 or 11 and a graphics card that supports Vulkan or DirectX 12.

Extract all of `trip-planner-1.2.0-windows.zip` to a new folder and run `snowmap.exe`. It opens full screen: F11 leaves full
screen, and Esc closes what is open, then the app. Windows may warn that the publisher is unknown, because the app is not
signed.

### Known limitations

- Road closures are typical winter patterns, not live status.
- Drive times are estimates, and OpenStreetMap data can be incomplete.
- The eastern places have no saved road to the rest of the map.
- News needs a free GNews key; see the [README](https://github.com/singhgnoor/trip-planner#configuration).
- For non-commercial use, as required by the weather, news and satellite services. The terrain data is under CC BY-NC-SA 4.0.
