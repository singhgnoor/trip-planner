//! Roads: ribbons laid on the ground that keep the same width on screen.
use crate::{data::Planner, world::World3d};
use bevy::{
    asset::RenderAssetUsages,
    camera::visibility::NoFrustumCulling,
    mesh::{Indices, MeshVertexBufferLayoutRef, PrimitiveTopology},
    pbr::{MaterialPipeline, MaterialPipelineKey},
    prelude::*,
    render::render_resource::{AsBindGroup, RenderPipelineDescriptor, SpecializedMeshPipelineError},
    shader::ShaderRef,
};
use std::collections::HashSet;

#[derive(Asset, TypePath, AsBindGroup, Clone)]
pub struct Ribbon {
    #[uniform(0)]
    colour: LinearRgba,
    #[uniform(1)]
    shape: Vec4, // width in points, dash length in km (0 for solid), lift towards the camera
}

impl Material for Ribbon {
    fn vertex_shader() -> ShaderRef {
        "embedded://snowmap/road.wesl".into()
    }
    fn fragment_shader() -> ShaderRef {
        "embedded://snowmap/road.wesl".into()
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
        descriptor.primitive.cull_mode = None; // a ribbon can face either way
        Ok(())
    }
}

#[derive(Component)]
pub struct Leg {
    key: String,
    closed: bool,
}

#[derive(Resource)]
pub struct Looks {
    open: Handle<Ribbon>,
    closed: Handle<Ribbon>,
    ahead: Handle<Ribbon>,
    drive: Handle<Ribbon>,
}

pub fn build(
    mut commands: Commands,
    planner: Res<Planner>,
    world: Res<World3d>,
    mut meshes: ResMut<Assets<Mesh>>,
    mut ribbons: ResMut<Assets<Ribbon>>,
) {
    let mut look = |colour: Color, width: f32, dash: f32, lift: f32| {
        ribbons.add(Ribbon { colour: colour.into(), shape: Vec4::new(width, dash, lift, 0.0) })
    };
    let looks = Looks {
        open: look(Color::srgb(1.0, 0.86, 0.5), 2.6, 0.0, 0.012),
        closed: look(Color::srgb(1.0, 0.35, 0.3), 2.6, 2.5, 0.013),
        ahead: look(Color::WHITE, 3.8, 0.0, 0.014),
        drive: look(Color::srgb(0.24, 1.0, 0.71), 5.0, 0.0, 0.015),
    };
    for road in &planner.roads {
        // Follow the ground closely: a point at least every 200 metres.
        let corners: Vec<Vec3> = road.line.iter().map(|[lon, lat]| world.at(*lat, *lon)).collect();
        if corners.iter().any(|p| !world.covers(*p)) {
            continue; // the mountain data does not reach that far
        }
        let mut points: Vec<Vec3> = Vec::new();
        for pair in corners.windows(2) {
            let steps = (pair[0].distance(pair[1]) / 0.2).ceil().max(1.0) as usize;
            points.extend((0..steps).map(|k| pair[0].lerp(pair[1], k as f32 / steps as f32)));
        }
        points.extend(corners.last());
        points.dedup_by(|a, b| a.distance(*b) < 0.02);
        if points.len() < 2 {
            continue;
        }
        for p in &mut points {
            p.y = world.ground(*p) + 0.02;
        }
        let (mut positions, mut ways, mut sides, mut triangles) = (vec![], vec![], vec![], vec![]);
        let mut along = 0.0;
        for i in 0..points.len() {
            let way = (points[(i + 1).min(points.len() - 1)] - points[i.saturating_sub(1)]).normalize_or(Vec3::X);
            if i > 0 {
                along += points[i].distance(points[i - 1]);
                let n = positions.len() as u32;
                triangles.extend([n - 2, n - 1, n, n - 1, n + 1, n]);
            }
            for side in [-1.0, 1.0] {
                positions.push(points[i].to_array());
                ways.push(way.to_array());
                sides.push([side, along]);
            }
        }
        let mesh = Mesh::new(PrimitiveTopology::TriangleList, RenderAssetUsages::RENDER_WORLD)
            .with_inserted_attribute(Mesh::ATTRIBUTE_POSITION, positions)
            .with_inserted_attribute(Mesh::ATTRIBUTE_NORMAL, ways)
            .with_inserted_attribute(Mesh::ATTRIBUTE_UV_0, sides)
            .with_inserted_indices(Indices::U32(triangles));
        commands.spawn((
            Mesh3d(meshes.add(mesh)),
            MeshMaterial3d(if road.closed { looks.closed.clone() } else { looks.open.clone() }),
            NoFrustumCulling,
            Leg { key: road.key.clone(), closed: road.closed },
        ));
    }
    commands.insert_resource(looks);
}

/// Light up the road onwards from a place, and the legs of a drive.
pub fn light_up(from: Option<usize>, drive: &HashSet<&str>, planner: &Planner, looks: &Looks, legs: &mut Query<(&Leg, &mut MeshMaterial3d<Ribbon>)>) {
    let onward: HashSet<&str> = from
        .map(|i| &planner.places[i])
        .into_iter()
        .flat_map(|p| p.nearby.iter().filter(|n| n.ahead).map(|n| n.id.as_str()).chain([p.id.as_str()]))
        .collect();
    for (leg, mut material) in legs {
        let ahead = !leg.closed && leg.key.split('>').all(|end| onward.contains(end));
        let look = if drive.contains(leg.key.as_str()) { &looks.drive } else if leg.closed { &looks.closed } else if ahead { &looks.ahead } else { &looks.open };
        if material.0 != *look {
            material.0 = look.clone();
        }
    }
}
