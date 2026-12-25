// Mountains: one flat grid is shared by every chunk, and the graphics card lifts it to shape.
import bevy_pbr::render::mesh_functions::get_world_from_local;
import bevy_pbr::render::view_transformations::position_world_to_clip;
import bevy_pbr::render::mesh_view_bindings::view;

struct Params {
    chunk_km: f32,
    exaggeration: f32,
    haze_km: f32,
    skirt_km: f32,
}

@group(constants::MATERIAL_BIND_GROUP) @binding(0) var<uniform> params: Params;
@group(constants::MATERIAL_BIND_GROUP) @binding(1) var heights: texture_2d<u32>;
@group(constants::MATERIAL_BIND_GROUP) @binding(2) var photo: texture_2d<f32>;
@group(constants::MATERIAL_BIND_GROUP) @binding(3) var photo_sampler: sampler;

struct Vertex {
    @builtin(instance_index) instance: u32,
    @location(0) position: vec3<f32>,  // x and z run 0 to 1 across the chunk, y is 1 on the skirt
}

struct Varying {
    @builtin(position) clip: vec4<f32>,
    @location(0) world: vec3<f32>,
    @location(1) uv: vec2<f32>,
}

@vertex
fn vertex(in: Vertex) -> Varying {
    let uv = in.position.xz;
    let metres = f32(textureLoad(heights, vec2<i32>(round(uv * 256.0)), 0).r);
    let height = metres / 1000.0 * params.exaggeration - in.position.y * params.skirt_km;
    let local = vec4(uv.x * params.chunk_km, height, uv.y * params.chunk_km, 1.0);
    let world = (get_world_from_local(in.instance) * local).xyz;
    return Varying(position_world_to_clip(world), world, uv);
}

@fragment
fn fragment(in: Varying) -> @location(0) vec4<f32> {
    let colour = textureSample(photo, photo_sampler, in.uv).rgb;
    let ray = in.world - view.world_position;
    let away = length(ray);
    let haze = 1.0 - exp(-pow(away / params.haze_km, 1.5));
    // Must match the horizon colour in sky.wesl.
    return vec4(mix(colour * 1.25, vec3(0.34, 0.52, 0.74), haze), 1.0);
}
