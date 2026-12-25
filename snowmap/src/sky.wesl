// A big sphere around the camera: pale at the horizon, deep blue above, with a soft sun.
import bevy_pbr::render::mesh_functions::get_world_from_local;
import bevy_pbr::render::view_transformations::position_world_to_clip;
import bevy_pbr::render::mesh_view_bindings::view;

struct Varying {
    @builtin(position) clip: vec4<f32>,
    @location(0) world: vec3<f32>,
}

@vertex
fn vertex(@builtin(instance_index) instance: u32, @location(0) position: vec3<f32>) -> Varying {
    let world = (get_world_from_local(instance) * vec4(position, 1.0)).xyz;
    return Varying(position_world_to_clip(world), world);
}

@fragment
fn fragment(in: Varying) -> @location(0) vec4<f32> {
    let ray = normalize(in.world - view.world_position);
    let up = pow(clamp(ray.y, 0.0, 1.0), 0.55);
    let sky = mix(vec3(0.34, 0.52, 0.74), vec3(0.06, 0.18, 0.45), up);
    let sun = pow(max(dot(ray, normalize(vec3(-0.6, 0.55, -0.58))), 0.0), 220.0);
    return vec4(sky + vec3(1.0, 0.92, 0.75) * sun, 1.0);
}
