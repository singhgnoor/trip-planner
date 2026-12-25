//! Reads terrain.bin, made by weather/build_terrain.py.
use bevy::prelude::*;
use std::f64::consts::PI;

pub const EXAGGERATION: f32 = 1.4;

pub struct Chunk {
    pub samples: usize, // heights along a side, edges shared with neighbours
    pub heights: Vec<u16>,
    pub photo_size: u32,
    pub photo_mips: u32,
    pub photo: Vec<u8>,
    pub lowest: f32,
    pub highest: f32,
}

#[derive(Resource)]
pub struct World3d {
    pub columns: usize,
    pub rows: usize,
    pub chunk_km: f32,
    tile_x0: f64,
    tile_y0: f64,
    tiles_round_earth: f64,
    pub chunks: Vec<Chunk>,
}

impl World3d {
    pub fn load(path: &std::path::Path) -> Result<Self, String> {
        let data = std::fs::read(path).map_err(|e| format!("{}: {e}", path.display()))?;
        let too_short = || "terrain.bin is damaged, run weather/build_terrain.py again".to_string();
        let length = u32::from_le_bytes(data.get(..4).ok_or_else(too_short)?.try_into().unwrap()) as usize;
        let header: serde_json::Value =
            serde_json::from_slice(data.get(4..4 + length).ok_or_else(too_short)?).map_err(|e| e.to_string())?;
        let number = |key: &str| header[key].as_f64().ok_or_else(too_short);
        let (columns, rows) = (number("columns")? as usize, number("rows")? as usize);

        let sharp = header["sharp"].as_array().ok_or_else(too_short)?;
        let mut body = &data[4 + length..];
        let mut chunks = Vec::with_capacity(columns * rows);
        for sharp in sharp {
            // Places have sharp chunks around them. The rest are lighter.
            let (samples, photo_size, photo_mips) = if sharp == 1 { (257, 512u32, 8) } else { (129, 256u32, 7) };
            let height_bytes = samples * samples * 2;
            let photo_bytes: usize = (0..photo_mips).map(|m| ((photo_size >> m) as usize / 4).pow(2) * 8).sum();
            let (chunk, rest) = body.split_at_checked(height_bytes + photo_bytes).ok_or_else(too_short)?;
            body = rest;
            let heights: Vec<u16> =
                chunk[..height_bytes].chunks_exact(2).map(|b| u16::from_le_bytes([b[0], b[1]])).collect();
            let km = |m: u16| m as f32 / 1000.0 * EXAGGERATION;
            chunks.push(Chunk {
                samples,
                lowest: km(*heights.iter().min().unwrap()),
                highest: km(*heights.iter().max().unwrap()),
                heights,
                photo_size,
                photo_mips,
                photo: chunk[height_bytes..].to_vec(),
            });
        }
        if chunks.len() != columns * rows || !body.is_empty() {
            return Err(too_short());
        }
        Ok(Self {
            columns,
            rows,
            chunk_km: number("chunk_km")? as f32,
            tile_x0: number("x0")?,
            tile_y0: number("y0")?,
            tiles_round_earth: 2f64.powf(number("zoom")?),
            chunks,
        })
    }

    /// From the middle of the map to its edges.
    pub fn half_size(&self) -> Vec3 {
        Vec3::new(self.columns as f32, 0.0, self.rows as f32) * self.chunk_km / 2.0 + Vec3::Y * 100.0
    }

    /// Corner of a chunk in the 3D world. One unit is one kilometre, and the map's middle is 0, 0.
    pub fn corner(&self, column: usize, row: usize) -> Vec3 {
        Vec3::new(
            (column as f32 - self.columns as f32 / 2.0) * self.chunk_km,
            0.0,
            (row as f32 - self.rows as f32 / 2.0) * self.chunk_km,
        )
    }

    /// Latitude and longitude to the 3D world, at sea level.
    pub fn at(&self, lat: f64, lon: f64) -> Vec3 {
        let x = (lon + 180.0) / 360.0 * self.tiles_round_earth - self.tile_x0;
        let y = (1.0 - lat.to_radians().tan().asinh() / PI) / 2.0 * self.tiles_round_earth - self.tile_y0;
        Vec3::new(
            (x as f32 - self.columns as f32 / 2.0) * self.chunk_km,
            0.0,
            (y as f32 - self.rows as f32 / 2.0) * self.chunk_km,
        )
    }

    /// Drawn height of the ground below a point.
    pub fn ground(&self, at: Vec3) -> f32 {
        let x = (at.x / self.chunk_km + self.columns as f32 / 2.0).clamp(0.0, self.columns as f32 - 0.001);
        let z = (at.z / self.chunk_km + self.rows as f32 / 2.0).clamp(0.0, self.rows as f32 - 0.001);
        let chunk = &self.chunks[z as usize * self.columns + x as usize];
        let across = chunk.samples as f32 - 1.0;
        let (u, v) = (x.fract() * across, z.fract() * across);
        let (i, j) = (u as usize, v as usize);
        let h = |i: usize, j: usize| chunk.heights[j.min(chunk.samples - 1) * chunk.samples + i.min(chunk.samples - 1)] as f32;
        let top = h(i, j).lerp(h(i + 1, j), u.fract());
        let bottom = h(i, j + 1).lerp(h(i + 1, j + 1), u.fract());
        top.lerp(bottom, v.fract()) / 1000.0 * EXAGGERATION
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn world() -> World3d {
        World3d::load(&crate::mountains::terrain_file()).unwrap()
    }

    #[test]
    fn towns_are_at_their_real_height() {
        let w = world();
        for (name, lat, lon, metres) in
            [("Shimla", 31.1048, 77.1734, 2200.0), ("Manali", 32.2432, 77.1892, 2050.0), ("Kaza", 32.2260, 78.0710, 3650.0),
             ("Srinagar", 34.0837, 74.7973, 1585.0), ("Leh", 34.1642, 77.5848, 3500.0), ("Nainital", 29.3919, 79.4542, 2000.0)]
        {
            let ground = w.ground(w.at(lat, lon)) / EXAGGERATION * 1000.0;
            assert!((ground - metres).abs() < 200.0, "{name} is at {ground} m");
        }
    }

    #[test]
    fn chunks_meet_without_gaps() {
        let w = world();
        for row in 0..w.rows {
            for column in 0..w.columns - 1 {
                let (a, b) = (&w.chunks[row * w.columns + column], &w.chunks[row * w.columns + column + 1]);
                for j in 0..129 {
                    let at = |c: &Chunk, i: usize| c.heights[j * (c.samples / 128) * c.samples + i];
                    assert_eq!(at(a, a.samples - 1), at(b, 0));
                }
            }
        }
    }
}
