//! The land: every chunk shares a few flat grids, and the graphics card lifts them into shape.
//!
//! All heights and photos sit in two stacks of textures, one for sharp chunks and one for light
//! ones. A chunk only carries its place in the stack, so the whole land needs a few draw calls.
//! With a material for each chunk, the processor spent 27 ms a frame on them.
use crate::world::{Chunk, EXAGGERATION, World3d};
use bevy::{
    asset::RenderAssetUsages,
    camera::{primitives::Aabb, visibility::{NoAutoAabb, NoFrustumCulling}},
    image::{ImageAddressMode, ImageFilterMode, ImageSampler, ImageSamplerDescriptor},
    mesh::{Indices, MeshTag, PrimitiveTopology},
    prelude::*,
    render::render_resource::{AsBindGroup, Extent3d, ShaderType, TextureDimension, TextureFormat},
    shader::ShaderRef,
};
use std::path::PathBuf;

/// Grid steps per chunk side, finest first, and how near (km) a chunk must be to use each.
const DETAIL: [(usize, f32); 5] = [(256, 14.0), (128, 34.0), (64, 75.0), (32, 150.0), (16, f32::MAX)];

pub fn terrain_file() -> PathBuf {
    crate::data::project().join("snowmap/assets/terrain.bin")
}

pub fn east_file() -> PathBuf {
    crate::data::project().join("snowmap/assets/east.bin")
}

pub fn horizon_file() -> PathBuf {
    crate::data::project().join("snowmap/assets/horizon.bin")
}

#[derive(ShaderType, Clone, Copy)]
struct Params {
    half_size: Vec2, // of the sharp map
    chunk_km: f32,
    exaggeration: f32,
    skirt_km: f32,
    outside: f32, // 1 for the land around the map, which leaves a hole for it
    fades: f32,   // 1 if nothing lies beyond, so the edge should melt into the haze
    east: Vec4,   // the eastern map: lowest x and z, then highest
}

#[derive(Asset, TypePath, AsBindGroup, Clone)]
pub struct Ground {
    #[uniform(0)]
    params: Params,
    #[texture(1, dimension = "2d_array", sample_type = "u_int", visibility(vertex))]
    heights: Handle<Image>,
    #[texture(2, dimension = "2d_array")]
    #[sampler(3)]
    photo: Handle<Image>,
}

impl Material for Ground {
    fn vertex_shader() -> ShaderRef {
        "embedded://snowmap/terrain.wesl".into()
    }
    fn fragment_shader() -> ShaderRef {
        "embedded://snowmap/terrain.wesl".into()
    }
    fn enable_prepass() -> bool {
        false
    }
    fn enable_shadows() -> bool {
        false
    }
}

#[derive(Asset, TypePath, AsBindGroup, Clone)]
pub struct Sky {}

impl Material for Sky {
    fn vertex_shader() -> ShaderRef {
        "embedded://snowmap/sky.wesl".into()
    }
    fn fragment_shader() -> ShaderRef {
        "embedded://snowmap/sky.wesl".into()
    }
    fn enable_prepass() -> bool {
        false
    }
    fn enable_shadows() -> bool {
        false
    }
}

/// The sky moves with the camera, so it is made as the camera's child.
pub fn sky(meshes: &mut Assets<Mesh>, skies: &mut Assets<Sky>) -> impl Bundle {
    (
        Mesh3d(meshes.add(Sphere::new(3300.0).mesh().uv(48, 32))),
        MeshMaterial3d(skies.add(Sky {})),
        Transform::from_scale(Vec3::new(-1.0, 1.0, 1.0)), // inside out, as we are inside it
        NoFrustumCulling,
    )
}

#[derive(Resource)]
pub struct Grids(Vec<Handle<Mesh>>);

#[derive(Component)]
pub struct Piece {
    detail: usize,
    finest: usize,
    scale: f32, // a chunk this many times bigger can be coarser from further away
    low: Vec3,
    high: Vec3,
}

/// A flat square of n by n steps, with a skirt hanging from its edge to hide gaps
/// where a finely drawn chunk meets a coarse one.
fn grid(n: usize) -> Mesh {
    let side = n + 1;
    let mut points: Vec<[f32; 3]> = Vec::with_capacity(side * side + 4 * side);
    let mut triangles: Vec<u32> = Vec::with_capacity(n * n * 6 + n * 24);
    for j in 0..side {
        for i in 0..side {
            points.push([i as f32 / n as f32, 0.0, j as f32 / n as f32]);
        }
    }
    for j in 0..n {
        for i in 0..n {
            let a = (j * side + i) as u32;
            let (b, c, d) = (a + 1, a + side as u32, a + side as u32 + 1);
            triangles.extend([a, c, b, b, c, d]);
        }
    }
    // Walk each edge so that its skirt faces outwards.
    let edges: [Vec<usize>; 4] = [
        (0..side).rev().collect(),
        (0..side).map(|j| j * side).collect(),
        (0..side).map(|i| n * side + i).collect(),
        (0..side).rev().map(|j| j * side + n).collect(),
    ];
    for edge in edges {
        let first = points.len() as u32;
        for &top in &edge {
            let [x, _, z] = points[top];
            points.push([x, 1.0, z]);
        }
        for k in 0..n {
            let (a, b) = (edge[k] as u32, edge[k + 1] as u32);
            let (c, d) = (first + k as u32, first + k as u32 + 1);
            triangles.extend([a, c, b, b, c, d]);
        }
    }
    Mesh::new(PrimitiveTopology::TriangleList, RenderAssetUsages::RENDER_WORLD)
        .with_inserted_attribute(Mesh::ATTRIBUTE_POSITION, points)
        .with_inserted_indices(Indices::U32(triangles))
}

pub fn build(
    mut commands: Commands,
    mut world: ResMut<World3d>,
    mut meshes: ResMut<Assets<Mesh>>,
    mut images: ResMut<Assets<Image>>,
    mut grounds: ResMut<Assets<Ground>>,
) {
    let grids: Vec<_> = DETAIL.iter().map(|(n, _)| meshes.add(grid(*n))).collect();
    let size = world.chunk_km;
    let half = world.half_size();
    let fades = if world.horizon.is_some() { 0.0 } else { 1.0 };
    let mut east = world.east.take();
    let east_edges = east.as_ref().map_or(Vec4::ZERO, |e| {
        let (low, high) = (world.east_corner(e, 0, 0), world.east_corner(e, e.columns, e.rows));
        Vec4::new(low.x, low.z, high.x, high.z)
    });
    // One stack of textures for each kind of chunk.
    let mut pile = |chunks: &mut Vec<Chunk>, samples: usize, chunk_km: f32, outside: f32| {
        let mut layers = 0;
        let (mut heights, mut photos, mut side, mut mips) = (Vec::new(), Vec::new(), 0, 0);
        for chunk in chunks.iter_mut().filter(|c| c.samples == samples) {
            layers += 1;
            heights.extend(chunk.heights.iter().flat_map(|h| h.to_le_bytes()));
            photos.append(&mut chunk.photo);
            (side, mips) = (chunk.photo_size, chunk.photo_mips);
        }
        let stack = |side: u32| Extent3d { width: side, height: side, depth_or_array_layers: layers };
        let heights = Image::new(
            stack(samples as u32),
            TextureDimension::D2,
            heights,
            TextureFormat::R16Uint,
            RenderAssetUsages::RENDER_WORLD,
        );
        let mut photo =
            Image::new_uninit(stack(side), TextureDimension::D2, TextureFormat::Bc1RgbaUnormSrgb, RenderAssetUsages::RENDER_WORLD);
        photo.data = Some(photos);
        photo.texture_descriptor.mip_level_count = mips;
        photo.sampler = ImageSampler::Descriptor(ImageSamplerDescriptor {
            address_mode_u: ImageAddressMode::ClampToEdge,
            address_mode_v: ImageAddressMode::ClampToEdge,
            mag_filter: ImageFilterMode::Linear,
            min_filter: ImageFilterMode::Linear,
            mipmap_filter: ImageFilterMode::Linear,
            anisotropy_clamp: 8, // keeps slopes sharp when seen at a low angle
            ..default()
        });
        grounds.add(Ground {
            params: Params {
                half_size: half.xz(),
                chunk_km,
                exaggeration: EXAGGERATION,
                skirt_km: if outside > 0.0 { 4.0 } else { 0.6 },
                outside,
                fades,
                east: east_edges,
            },
            heights: images.add(heights),
            photo: images.add(photo),
        })
    };
    let stacks = [pile(&mut world.chunks, 257, size, 0.0), pile(&mut world.chunks, 129, size, 0.0)];

    let mut maps = vec![(stacks, (0..world.chunks.len()).map(|n| (&world.chunks[n], world.corner(n % world.columns, n / world.columns))).collect::<Vec<_>>())];
    if let Some(east) = &mut east {
        let stacks = [pile(&mut east.chunks, 257, size, 0.0), pile(&mut east.chunks, 129, size, 0.0)];
        let east = &*east;
        maps.push((stacks, (0..east.chunks.len()).map(|n| (&east.chunks[n], world.east_corner(east, n % east.columns, n / east.columns))).collect()));
    }
    for (stacks, chunks) in &maps {
        let mut used = [0, 0];
        for (chunk, corner) in chunks {
            let corner = *corner;
            let kind = if chunk.samples == 257 { 0 } else { 1 };
            let layer = used[kind];
            used[kind] += 1;
            let (low, high) = (Vec3::new(0.0, chunk.lowest - 0.6, 0.0), Vec3::new(size, chunk.highest, size));
            let coarsest = DETAIL.len() - 1;
            commands.spawn((
                Mesh3d(grids[coarsest].clone()),
                MeshMaterial3d(stacks[kind].clone()),
                MeshTag::new(layer), // which layer of the stack is this chunk
                Transform::from_translation(corner),
                // The grid itself is flat, so say how tall it really is, and stop Bevy measuring it.
                Aabb::from_min_max(low, high),
                NoAutoAabb,
                Piece { detail: coarsest, finest: kind, scale: 1.0, low: corner + low, high: corner + high },
            ));
        }
    }

    drop(maps);
    world.east = east;
    if let Some(mut far) = world.horizon.take() {
        let scale = (world.tiles_across() / far.tiles_across()) as f32;
        let size = size * scale;
        let stack = pile(&mut far.chunks, 257, size, 1.0);
        for (layer, chunk) in far.chunks.iter().enumerate() {
            let corner = world.horizon_corner(&far, layer % far.columns, layer / far.columns);
            let (low, high) = (Vec3::new(0.0, chunk.lowest - 4.0, 0.0), Vec3::new(size, chunk.highest, size));
            commands.spawn((
                Mesh3d(grids[DETAIL.len() - 1].clone()),
                MeshMaterial3d(stack.clone()),
                MeshTag::new(layer as u32),
                Transform::from_translation(corner),
                Aabb::from_min_max(low, high),
                NoAutoAabb,
                Piece { detail: DETAIL.len() - 1, finest: 0, scale, low: corner + low, high: corner + high },
            ));
        }
        world.horizon = Some(far);
    }
    commands.insert_resource(Grids(grids));
}

/// Near chunks get fine grids, far ones coarse grids.
pub fn choose_detail(
    camera: Single<&Transform, With<Camera3d>>,
    grids: Res<Grids>,
    mut pieces: Query<(&mut Piece, &mut Mesh3d)>,
) {
    let eye = camera.translation;
    let mut changes = 0; // a few each frame, as many at once would cause a hitch
    for (mut piece, mut mesh) in &mut pieces {
        let away = eye.distance(eye.clamp(piece.low, piece.high)) / piece.scale;
        let wanted = DETAIL.iter().position(|(_, km)| away < *km).unwrap_or(DETAIL.len() - 1);
        let detail = wanted.max(piece.finest);
        // Wait for a clear change, so a chunk on the border does not flicker between two grids.
        let clear = detail < piece.detail || away > DETAIL[piece.detail].1 * 1.1;
        if detail != piece.detail && clear && changes < 12 {
            changes += 1;
            piece.detail = detail;
            mesh.0 = grids.0[detail].clone();
        }
    }
}
