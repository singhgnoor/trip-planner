import bevy_pbr::render::view_transformations::position_world_to_clip;
import bevy_pbr::render::mesh_view_bindings::view;

@group(constants::MATERIAL_BIND_GROUP) @binding(0) var<uniform> colour: vec4<f32>;
@group(constants::MATERIAL_BIND_GROUP) @binding(1) var<uniform> shape: vec4<f32>;

struct Varying {
    @builtin(position) clip: vec4<f32>,
    @location(0) along: f32,
    @location(1) away: f32,
}

@vertex
fn vertex(
    @location(0) position: vec3<f32>,
    @location(1) way: vec3<f32>,
    @location(2) side: vec2<f32>,
) -> Varying {
    let away = distance(position, view.world_position);
    // Pull the road towards the eye, so far-off ground drawn coarsely does not swallow it.
    // Moving along the line of sight changes its depth but not its place on screen.
    let pulled = mix(position, view.world_position, shape.z + min(0.06 / away, 0.1));
    var clip = position_world_to_clip(pulled);
    let ahead = position_world_to_clip(pulled + way * away * 0.002);
    if (clip.w > 0.05 && ahead.w > 0.05) {
        let screen = view.viewport.zw;
        let line = (ahead.xy / ahead.w - clip.xy / clip.w) * screen;
        let across = normalize(vec2(-line.y, line.x) + vec2(1e-6, 0.0));
        let points = screen.y / 900.0;                       // the same on any screen
        let width = shape.x * points * clamp(60.0 / away, 0.45, 1.6);
        clip = vec4(clip.xy + across * side.x * width / screen * clip.w, clip.zw);
    }
    return Varying(clip, side.y, away);
}

@fragment
fn fragment(in: Varying) -> @location(0) vec4<f32> {
    if (shape.y > 0.0) {
        let dash = shape.y * max(1.0, in.away / 60.0);
        if (fract(in.along / dash) > 0.6) { discard; }
    }
    let haze = 1.0 - exp(-pow(in.away / (260.0 + view.world_position.y * 3.0), 1.7));
    return vec4(mix(colour.rgb, vec3(0.34, 0.52, 0.74), haze * 0.8), 1.0);
}
