import bevy_pbr::render::mesh_functions::get_world_from_local;
import bevy_pbr::render::view_transformations::position_world_to_clip;
import bevy_pbr::render::mesh_view_bindings::{view, globals};

struct Varying {
    @builtin(position) clip: vec4<f32>,
    @location(0) corner: vec2<f32>,
    @location(1) strength: f32,
    @location(2) seed: f32,
}

@vertex
fn vertex(
    @builtin(instance_index) instance: u32,
    @location(0) centre: vec3<f32>,
    @location(1) facts: vec3<f32>,   // size, strength (negative for a flake), seed
    @location(2) corner: vec2<f32>,
) -> Varying {
    let time = globals.time;
    let seed = facts.z * 40.0;
    var world = (get_world_from_local(instance) * vec4(centre, 1.0)).xyz;
    var size = facts.x;
    var strength = facts.y;
    let away = distance(world, view.world_position);
    if (strength < 0.0) {
        // A flake falls from the cloud to the ground, swaying, then starts again.
        let fall = fract(facts.z + time * (0.05 + fract(seed) * 0.04));
        world.y -= fall * centre.y;
        world.x += sin(time * 0.7 + seed) * 0.25;
        world.z += cos(time * 0.5 + seed) * 0.25;
        size = max(0.022, away * 0.00085);
        strength = -sin(fall * 3.14159) * (1.0 - smoothstep(90.0, 170.0, away));
    } else {
        world.x += sin(time * 0.05 + seed) * 1.3;
        world.z += cos(time * 0.04 + seed * 1.7) * 1.0;
        size *= 1.0 + 0.06 * sin(time * 0.13 + seed) + clamp((away - 120.0) / 260.0, 0.0, 0.9);
        strength *= smoothstep(1.0, 7.0, away);      // thin out rather than fill the screen
    }
    let right = vec3(view.world_from_view[0].xyz);
    let up = vec3(view.world_from_view[1].xyz);
    let flat = select(0.55, 1.0, facts.y < 0.0);     // clouds are wider than they are tall
    let point = world + (right * corner.x + up * corner.y * flat) * size;
    return Varying(position_world_to_clip(point), corner, strength, seed);
}

fn hash(p: vec2<f32>) -> f32 {
    return fract(sin(dot(p, vec2(127.1, 311.7))) * 43758.5453);
}

fn noise(p: vec2<f32>) -> f32 {
    let i = floor(p);
    let f = fract(p);
    let u = f * f * (3.0 - 2.0 * f);
    return mix(mix(hash(i), hash(i + vec2(1.0, 0.0)), u.x), mix(hash(i + vec2(0.0, 1.0)), hash(i + vec2(1.0, 1.0)), u.x), u.y);
}

@fragment
fn fragment(in: Varying) -> @location(0) vec4<f32> {
    let from_middle = length(in.corner);
    if (in.strength < 0.0) {
        return vec4(1.0, 1.0, 1.0, -in.strength * (1.0 - smoothstep(0.3, 1.0, from_middle)) * 0.95);
    }
    let drift = in.corner * 1.6 + in.seed + vec2(globals.time * 0.015, 0.0);
    let wisps = noise(drift * 1.4) * 0.6 + noise(drift * 3.1) * 0.4;
    let body = smoothstep(1.0, 0.15, from_middle + (wisps - 0.5) * 0.55);
    let light = mix(0.62, 0.98, smoothstep(-0.7, 0.5, in.corner.y + (wisps - 0.5) * 0.5));
    return vec4(vec3(0.93, 0.965, 1.0) * light, body * in.strength);
}
