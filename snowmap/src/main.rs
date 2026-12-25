//! Smoothness test: fly over Himachal with a live frame counter.
mod world;

use bevy::{
    asset::{RenderAssetUsages, embedded_asset},
    camera::{primitives::Aabb, visibility::{NoAutoAabb, NoFrustumCulling}},
    core_pipeline::tonemapping::{DebandDither, Tonemapping},
    image::{ImageAddressMode, ImageFilterMode, ImageSampler, ImageSamplerDescriptor},
    input::mouse::{AccumulatedMouseMotion, AccumulatedMouseScroll},
    mesh::{Indices, PrimitiveTopology},
    prelude::*,
    diagnostic::LogDiagnosticsPlugin,
    render::{
        RenderPlugin,
        diagnostic::RenderDiagnosticsPlugin,
        render_resource::{AsBindGroup, Extent3d, ShaderType, TextureDimension, TextureFormat},
        renderer::RenderAdapterInfo,
        settings::{Backends, PowerPreference, RenderCreation, WgpuSettings},
        view::screenshot::{Screenshot, save_to_disk},
    },
    shader::ShaderRef,
    window::{MonitorSelection, PresentMode, WindowMode},
};
use std::{f32::consts::PI, num::NonZeroU32, path::PathBuf, time::Instant};
use world::{EXAGGERATION, PHOTO_MIPS, SAMPLES, World3d};

/// Grid steps per chunk side, finest first, and how near (km) a chunk must be to use each.
const DETAIL: [(usize, f32); 5] = [(256, 14.0), (128, 34.0), (64, 75.0), (32, 150.0), (16, f32::MAX)];
const TOUR_SECONDS: f32 = 150.0;
const BENCH_TOUR_SECONDS: f32 = 24.0;
const TOUR_ABOVE: f32 = 5.0; // km over the ground

pub fn terrain_file() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("assets/terrain.bin")
}

// ---------- what to run ----------

#[derive(Resource, Clone, Default)]
struct Options {
    bench: Option<f32>,
    vsync_off: bool,
    gpu: Option<String>,
    shot: Option<(PathBuf, f32)>,
    smoothing: Option<u32>,
    profile: bool,
    queue: Option<NonZeroU32>,
    backend: Option<Backends>,
    calm: bool,
}

fn options() -> Options {
    let mut o = Options::default();
    let mut args = std::env::args().skip(1);
    while let Some(arg) = args.next() {
        let mut value = || args.next().unwrap_or_else(|| panic!("{arg} needs a value"));
        match arg.as_str() {
            "--bench" => o.bench = Some(value().parse().expect("--bench needs seconds")),
            "--no-vsync" => o.vsync_off = true,
            "--smoothing" => o.smoothing = Some(value().parse().expect("--smoothing needs 1, 2 or 4")),
            "--profile" => o.profile = true,
            "--queue" => o.queue = Some(value().parse().expect("--queue needs 1 to 3")),
            "--calm" => o.calm = true, // test at the normal flying speed
            "--gpu" => o.gpu = Some(value()),
            // A picture from a point along the tour, 0 to 1.
            "--shot" => o.shot = Some((value().into(), value().parse().expect("--shot needs a path and 0 to 1"))),
            _ => {
                println!("snowmap [--gpu radeon|nvidia] [--no-vsync] [--smoothing 1|2|4] [--profile] [--queue 1..3] [--calm] [--bench SECONDS] [--shot FILE.png 0..1]");
                std::process::exit(2);
            }
        }
    }
    // Settings that measured best on each kind of chip. A separate card has to hand every picture
    // over to the chip that runs the screen, and a longer queue hides small delays in that step.
    let built_in = o.gpu.as_ref().is_some_and(|g| g.to_lowercase().contains("radeon"));
    o.smoothing = o.smoothing.or(Some(if built_in { 1 } else { 4 }));
    o.queue = o.queue.or(NonZeroU32::new(if built_in { 2 } else { 3 }));
    o.backend = Some(if built_in { Backends::DX12 } else { Backends::VULKAN });
    o
}

fn main() {
    let options = options();
    let world = World3d::load(&terrain_file()).unwrap_or_else(|e| {
        eprintln!("Could not load the mountains. {e}");
        std::process::exit(1);
    });
    let mut app = App::new();
    app.add_plugins(
        DefaultPlugins
            .set(WindowPlugin {
                primary_window: Some(Window {
                    title: "Snow map".into(),
                    mode: WindowMode::BorderlessFullscreen(MonitorSelection::Current),
                    present_mode: if options.vsync_off { PresentMode::AutoNoVsync } else { PresentMode::AutoVsync },
                    desired_maximum_frame_latency: options.queue,
                    ..default()
                }),
                ..default()
            })
            .set(RenderPlugin {
                render_creation: RenderCreation::Automatic(Box::new(WgpuSettings {
                    power_preference: PowerPreference::HighPerformance, // the RTX, not the built-in chip
                    adapter_name: options.gpu.clone(),
                    backends: options.backend,
                    ..default()
                })),
                ..default()
            }),
    );
    embedded_asset!(app, "terrain.wesl");
    embedded_asset!(app, "sky.wesl");
    if options.profile {
        app.add_plugins((RenderDiagnosticsPlugin, LogDiagnosticsPlugin::default()));
    }
    app.add_plugins((MaterialPlugin::<Ground>::default(), MaterialPlugin::<Sky>::default()))
        .insert_resource(ClearColor(Color::linear_rgb(0.34, 0.52, 0.74)))
        .insert_resource(options)
        .insert_resource(world)
        .insert_resource(Frames { last: Instant::now(), started: Instant::now(), recent: vec![], bench: vec![] })
        .add_systems(Startup, (build_mountains, build_view))
        .add_systems(Update, (keys, fly, choose_detail, count_frames, show_counter, take_shot).chain())
        .run();
}

// ---------- mountains ----------

#[derive(ShaderType, Clone, Copy)]
struct Params {
    chunk_km: f32,
    exaggeration: f32,
    haze_km: f32,
    skirt_km: f32,
}

#[derive(Asset, TypePath, AsBindGroup, Clone)]
struct Ground {
    #[uniform(0)]
    params: Params,
    #[texture(1, sample_type = "u_int", visibility(vertex))]
    heights: Handle<Image>,
    #[texture(2)]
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
struct Sky {}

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

#[derive(Resource)]
struct Grids(Vec<Handle<Mesh>>);

#[derive(Component)]
struct Piece {
    detail: usize,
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

fn build_mountains(
    mut commands: Commands,
    mut world: ResMut<World3d>,
    mut meshes: ResMut<Assets<Mesh>>,
    mut images: ResMut<Assets<Image>>,
    mut grounds: ResMut<Assets<Ground>>,
) {
    let grids: Vec<_> = DETAIL.iter().map(|(n, _)| meshes.add(grid(*n))).collect();
    let size = world.chunk_km;
    for row in 0..world.rows {
        for column in 0..world.columns {
            let corner = world.corner(column, row);
            let index = row * world.columns + column;
            let chunk = &mut world.chunks[index];

            let heights = Image::new(
                Extent3d { width: SAMPLES as u32, height: SAMPLES as u32, depth_or_array_layers: 1 },
                TextureDimension::D2,
                chunk.heights.iter().flat_map(|h| h.to_le_bytes()).collect(),
                TextureFormat::R16Uint,
                RenderAssetUsages::RENDER_WORLD,
            );
            let mut photo = Image::new_uninit(
                Extent3d { width: 512, height: 512, depth_or_array_layers: 1 },
                TextureDimension::D2,
                TextureFormat::Bc1RgbaUnormSrgb,
                RenderAssetUsages::RENDER_WORLD,
            );
            photo.data = Some(std::mem::take(&mut chunk.photo));
            photo.texture_descriptor.mip_level_count = PHOTO_MIPS;
            photo.sampler = ImageSampler::Descriptor(ImageSamplerDescriptor {
                address_mode_u: ImageAddressMode::ClampToEdge,
                address_mode_v: ImageAddressMode::ClampToEdge,
                mag_filter: ImageFilterMode::Linear,
                min_filter: ImageFilterMode::Linear,
                mipmap_filter: ImageFilterMode::Linear,
                anisotropy_clamp: 8, // keeps slopes sharp when seen at a low angle
                ..default()
            });

            let (low, high) = (Vec3::new(0.0, chunk.lowest - 0.6, 0.0), Vec3::new(size, chunk.highest, size));
            let coarsest = DETAIL.len() - 1;
            commands.spawn((
                Mesh3d(grids[coarsest].clone()),
                MeshMaterial3d(grounds.add(Ground {
                    params: Params { chunk_km: size, exaggeration: EXAGGERATION, haze_km: 210.0, skirt_km: 0.6 },
                    heights: images.add(heights),
                    photo: images.add(photo),
                })),
                Transform::from_translation(corner),
                // The grid itself is flat, so say how tall it really is, and stop Bevy measuring it.
                Aabb::from_min_max(low, high),
                NoAutoAabb,
                Piece { detail: coarsest, low: corner + low, high: corner + high },
            ));
        }
    }
    commands.insert_resource(Grids(grids));
}

/// Near chunks get fine grids, far ones coarse grids.
fn choose_detail(
    camera: Single<&Transform, With<Camera3d>>,
    grids: Res<Grids>,
    mut pieces: Query<(&mut Piece, &mut Mesh3d)>,
) {
    let eye = camera.translation;
    let mut changes = 0; // a few each frame, as many at once would cause a hitch
    for (mut piece, mut mesh) in &mut pieces {
        let away = eye.distance(eye.clamp(piece.low, piece.high));
        let detail = DETAIL.iter().position(|(_, km)| away < *km).unwrap_or(DETAIL.len() - 1);
        // Wait for a clear change, so a chunk on the border does not flicker between two grids.
        let clear = detail < piece.detail || away > DETAIL[piece.detail].1 * 1.1;
        if detail != piece.detail && clear && changes < 6 {
            changes += 1;
            piece.detail = detail;
            mesh.0 = grids.0[detail].clone();
        }
    }
}

// ---------- flying ----------

#[derive(Component)]
struct Pilot {
    touring: bool,
    along: f32, // 0 to 1 round the tour
    velocity: Vec3,
    yaw: f32,
    pitch: f32,
    pace: f32,
    tour: Vec<Vec3>,
}

#[derive(Component)]
struct Counter;

fn build_view(
    mut commands: Commands,
    world: Res<World3d>,
    options: Res<Options>,
    mut meshes: ResMut<Assets<Mesh>>,
    mut skies: ResMut<Assets<Sky>>,
) {
    // Shimla, Narkanda, Jalori, Kullu, Manali, Rohtang, Keylong, Chandratal, Kaza, Kalpa, Chitkul.
    let tour = [
        (31.10, 77.17), (31.26, 77.46), (31.53, 77.37), (31.96, 77.11), (32.24, 77.19), (32.37, 77.25),
        (32.57, 77.03), (32.48, 77.61), (32.22, 78.07), (31.54, 78.27), (31.35, 78.44), (31.20, 77.80),
    ]
    .map(|(lat, lon)| world.at(lat, lon))
    .to_vec();
    let along = options.shot.as_ref().map_or(0.0, |s| s.1);
    commands
        .spawn((
            Camera3d::default(),
            Tonemapping::None, // the photo already has the colours we want
            DebandDither::Disabled,
            match options.smoothing {
                Some(1) => Msaa::Off,
                Some(2) => Msaa::Sample2,
                _ => Msaa::Sample4,
            },
            Projection::Perspective(PerspectiveProjection { fov: 55f32.to_radians(), near: 0.05, far: 900.0, ..default() }),
            Transform::default(),
            Pilot { touring: true, along, velocity: Vec3::ZERO, yaw: 0.0, pitch: -0.3, pace: 1.0, tour },
        ))
        .with_child((
            Mesh3d(meshes.add(Sphere::new(800.0).mesh().uv(48, 32))),
            MeshMaterial3d(skies.add(Sky {})),
            Transform::from_scale(Vec3::new(-1.0, 1.0, 1.0)), // inside out, as we are inside it
            NoFrustumCulling,
        ));
    commands.spawn((
        Text::new("Starting…"),
        TextFont { font_size: FontSize::Px(17.0), ..default() },
        Node { position_type: PositionType::Absolute, left: px(18), top: px(18), padding: UiRect::all(px(12)), ..default() },
        BackgroundColor(Color::srgba(0.06, 0.08, 0.1, 0.78)),
        Counter,
    ));
}

/// A smooth curve through the tour's points, which loops.
fn tour_point(tour: &[Vec3], along: f32) -> Vec3 {
    let n = tour.len();
    let at = along.rem_euclid(1.0) * n as f32;
    let (i, t) = (at as usize % n, at.fract());
    let p = |k: usize| tour[(i + n + k - 1) % n];
    let (a, b, c, d) = (p(0), p(1), p(2), p(3));
    0.5 * (2.0 * b + (c - a) * t + (2.0 * a - 5.0 * b + 4.0 * c - d) * t * t + (3.0 * b - a - 3.0 * c + d) * t * t * t)
}

/// Average ground height along the way, so the camera rides over ridges instead of jumping.
fn smooth_ground(world: &World3d, tour: &[Vec3], along: f32) -> f32 {
    let samples = (-12..=16).map(|k| world.ground(tour_point(tour, along + k as f32 * 0.0035)));
    let list: Vec<f32> = samples.collect();
    let highest = list.iter().copied().fold(f32::MIN, f32::max);
    (list.iter().sum::<f32>() / list.len() as f32 + highest) / 2.0
}

fn fly(
    time: Res<Time<Real>>,
    keys: Res<ButtonInput<KeyCode>>,
    buttons: Res<ButtonInput<MouseButton>>,
    motion: Res<AccumulatedMouseMotion>,
    scroll: Res<AccumulatedMouseScroll>,
    world: Res<World3d>,
    options: Res<Options>,
    mut pilot: Single<(&mut Transform, &mut Pilot)>,
) {
    let (transform, pilot) = &mut *pilot;
    let dt = time.delta_secs().min(0.1);
    let mut push = Vec3::ZERO;
    for (key, way) in [
        (KeyCode::KeyW, Vec3::NEG_Z), (KeyCode::KeyS, Vec3::Z), (KeyCode::KeyA, Vec3::NEG_X),
        (KeyCode::KeyD, Vec3::X), (KeyCode::KeyE, Vec3::Y), (KeyCode::KeyQ, Vec3::NEG_Y),
    ] {
        if keys.pressed(key) {
            push += way;
        }
    }
    let looking = buttons.pressed(MouseButton::Left) || buttons.pressed(MouseButton::Right);
    if options.bench.is_none() && options.shot.is_none() && (push != Vec3::ZERO || looking || scroll.delta.y != 0.0) {
        pilot.touring = false;
    }

    if pilot.touring {
        // The test flies about six times faster than normal, to be sure of a margin.
        let seconds = if options.bench.is_some() && !options.calm { BENCH_TOUR_SECONDS } else { TOUR_SECONDS };
        if options.shot.is_none() {
            pilot.along += dt / seconds;
        }
        let (here, next) = (tour_point(&pilot.tour, pilot.along), tour_point(&pilot.tour, pilot.along + 0.03));
        let height = smooth_ground(&world, &pilot.tour, pilot.along) + TOUR_ABOVE;
        let eye = Vec3::new(here.x, height.max(world.ground(here) + 2.0), here.z);
        let target = Vec3::new(next.x, height - TOUR_ABOVE * 1.15, next.z);
        **transform = Transform::from_translation(eye).looking_at(target, Vec3::Y);
        let (yaw, pitch, _) = transform.rotation.to_euler(EulerRot::YXZ);
        (pilot.yaw, pilot.pitch) = (yaw, pitch);
        pilot.velocity = Vec3::ZERO;
        return;
    }

    if looking {
        pilot.yaw -= motion.delta.x * 0.0025;
        pilot.pitch = (pilot.pitch - motion.delta.y * 0.0025).clamp(-PI / 2.05, PI / 2.05);
    }
    transform.rotation = Quat::from_euler(EulerRot::YXZ, pilot.yaw, pilot.pitch, 0.0);
    pilot.pace = (pilot.pace * 1.15f32.powf(scroll.delta.y.clamp(-4.0, 4.0))).clamp(0.1, 10.0);
    // Faster when high up, gentle near the ground.
    let above = (transform.translation.y - world.ground(transform.translation)).max(0.3);
    let boost = if keys.pressed(KeyCode::ShiftLeft) { 4.0 } else { 1.0 };
    let wanted = transform.rotation * push.normalize_or_zero() * (1.0 + above * 1.2) * pilot.pace * boost;
    let blend = 1.0 - (-6.0 * dt).exp(); // eases in and out the same at any frame rate
    pilot.velocity = pilot.velocity.lerp(wanted, blend);
    transform.translation += pilot.velocity * dt;
    let floor = world.ground(transform.translation) + 0.15;
    transform.translation.y = transform.translation.y.clamp(floor, 250.0);
}

fn keys(
    keys: Res<ButtonInput<KeyCode>>,
    mut window: Single<&mut Window>,
    mut pilot: Single<&mut Pilot>,
    mut exit: MessageWriter<AppExit>,
) {
    if keys.just_pressed(KeyCode::Escape) {
        exit.write(AppExit::Success);
    }
    if keys.just_pressed(KeyCode::KeyT) {
        pilot.touring = true;
    }
    if keys.just_pressed(KeyCode::KeyV) {
        window.present_mode =
            if window.present_mode == PresentMode::AutoVsync { PresentMode::AutoNoVsync } else { PresentMode::AutoVsync };
    }
    if keys.just_pressed(KeyCode::F11) {
        window.mode = if window.mode == WindowMode::Windowed {
            WindowMode::BorderlessFullscreen(MonitorSelection::Current)
        } else {
            WindowMode::Windowed
        };
    }
}

// ---------- counting frames ----------

#[derive(Resource)]
struct Frames {
    last: Instant,
    started: Instant,
    recent: Vec<f32>, // milliseconds, newest last
    bench: Vec<f32>,
}

/// Average frames a second, and the same for the slowest 1% of frames.
fn summary(times: &[f32]) -> (f32, f32, f32) {
    let mut sorted = times.to_vec();
    sorted.sort_by(f32::total_cmp);
    let average = sorted.iter().sum::<f32>() / sorted.len().max(1) as f32;
    let slowest = &sorted[sorted.len() - sorted.len().div_ceil(100)..];
    let slow = slowest.iter().sum::<f32>() / slowest.len().max(1) as f32;
    (1000.0 / average, 1000.0 / slow, sorted.last().copied().unwrap_or(0.0))
}

fn count_frames(
    mut frames: ResMut<Frames>,
    options: Res<Options>,
    adapter: Res<RenderAdapterInfo>,
    window: Single<&Window>,
    mut exit: MessageWriter<AppExit>,
) {
    let now = Instant::now();
    let ms = (now - frames.last).as_secs_f32() * 1000.0;
    frames.last = now;
    frames.recent.push(ms);
    if frames.recent.len() > 600 {
        frames.recent.remove(0);
    }
    let Some(seconds) = options.bench else { return };
    let running = (now - frames.started).as_secs_f32();
    if running > 4.0 {
        frames.bench.push(ms); // the first seconds are loading, not flying
    }
    if running > seconds + 4.0 {
        let (fps, low, worst) = summary(&frames.bench);
        let late = |limit: f32| frames.bench.iter().filter(|ms| **ms > limit).count() as f32 * 100.0 / frames.bench.len() as f32;
        println!(
            "BENCH {} [{:?}] {}x{} vsync={} | average {fps:.0} fps | slowest 1% {low:.0} fps | worst frame {worst:.1} ms | over 12.5 ms: {:.2}% | frames {}",
            adapter.name, adapter.backend, window.physical_width(), window.physical_height(), !options.vsync_off, late(12.5), frames.bench.len()
        );
        exit.write(AppExit::Success);
    }
}

fn show_counter(
    frames: Res<Frames>,
    adapter: Res<RenderAdapterInfo>,
    window: Single<&Window>,
    mut text: Single<&mut Text, With<Counter>>,
    mut shown: Local<Option<Instant>>,
) {
    if shown.is_some_and(|t| t.elapsed().as_millis() < 250) {
        return;
    }
    *shown = Some(Instant::now());
    let (fps, low, worst) = summary(&frames.recent);
    text.0 = format!(
        "{fps:.0} fps   slowest 1%: {low:.0} fps   worst: {worst:.1} ms\n{}   {} x {}   vsync {}\n\nW A S D fly   E Q up, down   drag to look   scroll speed   Shift faster\nT tour   V vsync   F11 window   Esc quit",
        adapter.name, window.physical_width(), window.physical_height(),
        if window.present_mode == PresentMode::AutoVsync { "on" } else { "off" },
    );
}

fn take_shot(mut commands: Commands, options: Res<Options>, frames: Res<Frames>, mut done: Local<bool>, mut exit: MessageWriter<AppExit>) {
    let Some((path, _)) = &options.shot else { return };
    if !*done && frames.started.elapsed().as_secs_f32() > 9.0 {
        *done = true;
        commands.spawn(Screenshot::primary_window()).observe(save_to_disk(path.clone()));
    }
    if frames.started.elapsed().as_secs_f32() > 12.0 {
        exit.write(AppExit::Success);
    }
}
