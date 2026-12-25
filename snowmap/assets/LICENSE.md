# Terrain data

`terrain.bin`, `east.bin` and `horizon.bin` are adapted from the sources below and are licensed under
[CC BY-NC-SA 4.0](https://creativecommons.org/licenses/by-nc-sa/4.0/). They may be shared and adapted for non-commercial
purposes, with this attribution and under the same licence. The MIT License of the code does not apply to them.

- Imagery: [EOxCloudless](https://cloudless.eox.at) by [EOX IT Services GmbH](https://eox.at) (Contains modified
  Copernicus Sentinel data 2020), [CC BY-NC-SA 4.0](https://cloudless.eox.at/license-non-commercial)
- Heights: [Terrain Tiles](https://github.com/tilezen/joerd/blob/master/docs/attribution.md) by Mapzen, from SRTM and others

Changes: old snow was painted out of the imagery, and both were cropped to the areas shown, scaled, compressed and packed into
these files by `weather/build_terrain.py`.
