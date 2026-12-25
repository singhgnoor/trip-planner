// Mountains: one flat grid is shared by every chunk, and the graphics card lifts it to shape.
import bevy_pbr::render::mesh_functions::{get_tag, get_world_from_local};
import bevy_pbr::render::view_transformations::position_world_to_clip;
import bevy_pbr::render::mesh_view_bindings::view;

struct Params {
    half_size: vec2<f32>,
    chunk_km: f32,
    exaggeration: f32,
    skirt_km: f32,
    outside: f32,
    fades: f32,
    east: vec4<f32>,
}

@group(constants::MATERIAL_BIND_GROUP) @binding(0) var<uniform> params: Params;
@group(constants::MATERIAL_BIND_GROUP) @binding(1) var heights: texture_2d_array<u32>;
@group(constants::MATERIAL_BIND_GROUP) @binding(2) var photo: texture_2d_array<f32>;
@group(constants::MATERIAL_BIND_GROUP) @binding(3) var photo_sampler: sampler;

struct Vertex {
    @builtin(instance_index) instance: u32,
    @location(0) position: vec3<f32>,  // x and z run 0 to 1 across the chunk, y is 1 on the skirt
}

struct Varying {
    @builtin(position) clip: vec4<f32>,
    @location(0) world: vec3<f32>,
    @location(1) uv: vec2<f32>,
    @location(2) @interpolate(flat) layer: u32,
}

@vertex
fn vertex(in: Vertex) -> Varying {
    let uv = in.position.xz;
    let layer = get_tag(in.instance);
    let last = f32(textureDimensions(heights).x - 1u);
    let metres = f32(textureLoad(heights, vec2<i32>(round(uv * last)), layer, 0).r);
    let height = metres / 1000.0 * params.exaggeration - in.position.y * params.skirt_km;
    let local = vec4(uv.x * params.chunk_km, height, uv.y * params.chunk_km, 1.0);
    let world = (get_world_from_local(in.instance) * local).xyz;
    return Varying(position_world_to_clip(world), world, uv, layer);
}

@fragment
fn fragment(in: Varying) -> @location(0) vec4<f32> {
    let inside = params.half_size - abs(in.world.xz);
    let from_edge = min(inside.x, inside.y);
    let colour = textureSample(photo, photo_sampler, in.uv, in.layer).rgb;
    let away = distance(in.world, view.world_position);
    // Haze thins out as the camera climbs, so the whole region stays clear from high up.
    let reach = 230.0 + view.world_position.y * 3.0;
    let haze = 1.0 - exp(-pow(away / reach, 1.7));
    let at = in.world.xz;
    let in_east = all(at > params.east.xy) && all(at < params.east.zw);
    if (params.outside > 0.5 && (from_edge > 0.0 || in_east)) { discard; }  // the sharp maps go here
    // With nothing beyond, the map melts into the haze instead of stopping dead.
    let edge = params.fades * (1.0 - smoothstep(2.0, 45.0, from_edge));
    // Must match the horizon colour in sky.wesl.
    return vec4(mix(colour * 1.25, vec3(0.34, 0.52, 0.74), max(haze, edge)), 1.0);
}
