//! Snow clouds over places with snow due today or tomorrow, with flakes falling to the ground.
use crate::{data::{MIN_CM, Planner}, settings::Settings, world::World3d};
use bevy::{
    asset::RenderAssetUsages,
    camera::visibility::NoFrustumCulling,
    mesh::{Indices, MeshVertexBufferLayoutRef, PrimitiveTopology},
    pbr::{MaterialPipeline, MaterialPipelineKey},
    prelude::*,
    render::render_resource::{AsBindGroup, RenderPipelineDescriptor, SpecializedMeshPipelineError},
    shader::ShaderRef,
};

#[derive(Asset, TypePath, AsBindGroup, Clone)]
pub struct Cloud {}

impl Material for Cloud {
    fn vertex_shader() -> ShaderRef {
        "embedded://snowmap/cloud.wesl".into()
    }
    fn fragment_shader() -> ShaderRef {
        "embedded://snowmap/cloud.wesl".into()
    }
    fn alpha_mode(&self) -> AlphaMode {
        AlphaMode::Blend
    }
    fn enable_prepass() -> bool {
        false
    }
    fn enable_shadows() -> bool {
        false
    }
    fn specialize(
        _: &MaterialPipeline,
        descriptor: &mut RenderPipelineDescriptor,
        _: &MeshVertexBufferLayoutRef,
        _: MaterialPipelineKey<Self>,
    ) -> Result<(), SpecializedMeshPipelineError> {
        descriptor.primitive.cull_mode = None;
        Ok(())
    }
}

#[derive(Component)]
pub struct Puffs;

pub fn show(settings: Res<Settings>, mut clouds: Query<&mut Visibility, With<Puffs>>) {
    let wanted = if settings.clouds { Visibility::Inherited } else { Visibility::Hidden };
    for mut cloud in &mut clouds {
        cloud.set_if_neq(wanted);
    }
}

/// Numbers that look random but are the same every time.
fn scatter(seed: usize) -> f32 {
    ((seed as f32 * 12.9898).sin() * 43758.547).rem_euclid(1.0)
}

pub fn build(
    mut commands: Commands,
    planner: Res<Planner>,
    world: Res<World3d>,
    mut meshes: ResMut<Assets<Mesh>>,
    mut clouds: ResMut<Assets<Cloud>>,
) {
    let look = clouds.add(Cloud {});
    for (number, place) in planner.places.iter().enumerate() {
        let cm = place.soon();
        let at = world.at(place.lat, place.lon);
        if cm < MIN_CM || !world.covers(at) {
            continue;
        }
        let at = at.with_y(world.ground(at));
        let heavy = (cm / 40.0).min(1.0);
        let spread = 3.2 + heavy * 3.0;
        // Each quad carries: its centre, (size, strength, seed), and its corner. Flakes have a negative strength.
        let (mut centres, mut facts, mut corners, mut triangles) = (vec![], vec![], vec![], vec![]);
        let mut quad = |centre: Vec3, fact: [f32; 3]| {
            let n = centres.len() as u32;
            for corner in [[-1.0, -1.0], [1.0, -1.0], [-1.0, 1.0], [1.0, 1.0]] {
                centres.push(centre.to_array());
                facts.push(fact);
                corners.push(corner);
            }
            triangles.extend([n, n + 1, n + 2, n + 2, n + 1, n + 3]);
        };
        let puffs = 5 + (heavy * 6.0) as usize;
        for i in 0..puffs {
            let seed = number * 97 + i * 5;
            let (angle, far) = (i as f32 * 2.4 + number as f32, (i as f32 / puffs as f32).sqrt());
            let up = 3.6 + scatter(seed) * 0.9;
            quad(Vec3::new(angle.cos() * far * spread, up, angle.sin() * far * spread),
                 [2.6 + scatter(seed + 1) * 1.8 + heavy, 0.4 + heavy * 0.35, scatter(seed + 2)]);
        }
        for i in 0..30 + (heavy * 60.0) as usize {
            let seed = number * 131 + i * 7;
            let (angle, far) = (scatter(seed) * std::f32::consts::TAU, scatter(seed + 1).sqrt());
            quad(Vec3::new(angle.cos() * far * spread, 3.4, angle.sin() * far * spread), [0.02, -1.0, scatter(seed + 2)]);
        }
        let mesh = Mesh::new(PrimitiveTopology::TriangleList, RenderAssetUsages::RENDER_WORLD)
            .with_inserted_attribute(Mesh::ATTRIBUTE_POSITION, centres)
            .with_inserted_attribute(Mesh::ATTRIBUTE_NORMAL, facts)
            .with_inserted_attribute(Mesh::ATTRIBUTE_UV_0, corners)
            .with_inserted_indices(Indices::U32(triangles));
        commands.spawn((Mesh3d(meshes.add(mesh)), MeshMaterial3d(look.clone()), Transform::from_translation(at), NoFrustumCulling, Puffs));
    }
}
