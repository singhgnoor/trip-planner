//! Snow map: a native 3D map of North India's mountains, their snow and their roads.
#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")] // no console window behind the map

mod clouds;
mod data;
mod mountains;
mod panel;
mod roads;
mod settings;
mod spots;
mod touchpad;
mod view;
mod world;

use bevy::{
    asset::embedded_asset,
    core_pipeline::tonemapping::{DebandDither, Tonemapping},
    diagnostic::LogDiagnosticsPlugin,
    ecs::system::NonSendMarker,
    prelude::*,
    render::{
        RenderPlugin,
        diagnostic::RenderDiagnosticsPlugin,
        renderer::RenderAdapterInfo,
        settings::{Backends, PowerPreference, RenderCreation, WgpuSettings},
        view::screenshot::{Screenshot, save_to_disk},
    },
    window::{MonitorSelection, PresentMode, WindowMode},
};
use bevy_egui::{EguiContexts, EguiPlugin, EguiPrimaryContextPass, egui};
use std::{num::NonZeroU32, path::PathBuf, time::Instant};
use view::Rig;
use world::World3d;

// ---------- what to run ----------

#[derive(Resource, Clone, Default)]
struct Options {
    port: u16,
    gpu: Option<String>,
    backend: Option<Backends>,
    vsync_off: bool,
    smoothing: Option<u32>,
    queue: Option<NonZeroU32>,
    bench: Option<f32>,
    calm: bool,
    profile: bool,
    shot: Option<PathBuf>,
    select: Option<String>,
    section: Option<String>,
    pick: Option<String>,
    drive: Option<String>,
    without: Vec<String>,
}

const HELP: &str = "snowmap [--port 8000] [--gpu radeon|nvidia] [--select PLACE_ID]
For testing: [--bench SECONDS] [--calm] [--no-vsync] [--smoothing 1|2|4] [--queue 1..3] [--profile] [--shot FILE.png] [--section NAME] [--pick NAME] [--drive FROM>TO] [--without clouds|roads|panel]";

fn options() -> Options {
    let mut o = Options { port: 8000, ..default() };
    let mut args = std::env::args().skip(1);
    while let Some(arg) = args.next() {
        let mut value = || args.next().unwrap_or_else(|| panic!("{arg} needs a value"));
        match arg.as_str() {
            "--port" => o.port = value().parse().expect("--port needs a number"),
            "--gpu" => o.gpu = Some(value()),
            "--select" => o.select = Some(value()),
            "--section" => o.section = Some(value()),
            "--drive" => o.drive = Some(value()),
            "--pick" => o.pick = Some(value()), // a hotel, stop or sight near the selected place
            "--without" => o.without.push(value()), // leave out clouds, roads or panel, to see what each costs
            "--no-vsync" => o.vsync_off = true,
            "--smoothing" => o.smoothing = Some(value().parse().expect("--smoothing needs 1, 2 or 4")),
            "--queue" => o.queue = Some(value().parse().expect("--queue needs 1 to 3")),
            "--bench" => o.bench = Some(value().parse().expect("--bench needs seconds")),
            "--calm" => o.calm = true, // test at the normal flying speed
            "--profile" => o.profile = true,
            "--shot" => o.shot = Some(value().into()),
            _ => {
                println!("{HELP}");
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

/// A message box, because there is no console to read.
fn tell(message: &str) {
    #[cfg(windows)]
    {
        use windows_sys::Win32::UI::WindowsAndMessaging::{MB_ICONERROR, MessageBoxW};
        let wide = |s: &str| s.encode_utf16().chain([0]).collect::<Vec<u16>>();
        let (text, title) = (wide(message), wide("Trip planner"));
        unsafe { MessageBoxW(std::ptr::null_mut(), text.as_ptr(), title.as_ptr(), MB_ICONERROR) };
    }
    #[cfg(not(windows))]
    let _ = message;
}

fn main() {
    let options = options();
    let world = match World3d::load(&mountains::terrain_file()) {
        Ok(world) => world,
        Err(problem) => {
            let help = format!("Could not load the mountains.\n\n{problem}\n\nIf you downloaded a release, extract the whole zip first and start snowmap.exe from that folder.\n\nIn a copy of the repository, build them once with:\n.venv\\Scripts\\python.exe weather\\build_terrain.py");
            eprintln!("{help}");
            tell(&help);
            std::process::exit(1);
        }
    };
    let mut world = world;
    // Without it the map still works, but ends in haze.
    world.east = World3d::load(&mountains::east_file()).ok().map(Box::new);
    world.horizon = World3d::load(&mountains::horizon_file()).ok().map(Box::new);
    touchpad::watch();
    let settings = settings::Settings::load();
    let mut app = App::new();
    app.add_plugins(
        DefaultPlugins
            .set(WindowPlugin {
                primary_window: Some(Window {
                    title: "Trip planner".into(),
                    mode: WindowMode::BorderlessFullscreen(MonitorSelection::Current),
                    present_mode: if options.vsync_off { PresentMode::AutoNoVsync } else { PresentMode::AutoVsync },
                    desired_maximum_frame_latency: options.queue,
                    ..default()
                }),
                ..default()
            })
            .set(RenderPlugin {
                render_creation: RenderCreation::Automatic(Box::new(WgpuSettings {
                    power_preference: PowerPreference::HighPerformance, // the fast card, if there are two
                    adapter_name: options.gpu.clone(),
                    backends: options.backend,
                    ..default()
                })),
                ..default()
            }),
    );
    embedded_asset!(app, "terrain.wesl");
    embedded_asset!(app, "sky.wesl");
    embedded_asset!(app, "road.wesl");
    embedded_asset!(app, "cloud.wesl");
    if options.profile {
        app.add_plugins((RenderDiagnosticsPlugin, LogDiagnosticsPlugin::default()));
    }
    app.add_plugins((
        EguiPlugin::default(),
        MaterialPlugin::<mountains::Ground>::default(),
        MaterialPlugin::<mountains::Sky>::default(),
        MaterialPlugin::<roads::Ribbon>::default(),
        MaterialPlugin::<clouds::Cloud>::default(),
    ))
    .insert_resource(ClearColor(Color::linear_rgb(0.34, 0.52, 0.74)))
    .insert_resource(data::Service::connect(options.port, &settings.home))
    .insert_resource(settings)
    .insert_resource(options)
    .insert_resource(world)
    .init_resource::<panel::Shown>()
    .insert_resource(Frames { last: Instant::now(), ready: None, recent: vec![], bench: vec![], show: false })
    .add_systems(Startup, (mountains::build, build_camera))
    .add_systems(Update, show_logo)
    .add_systems(
        Update,
        (
            data::receive,
            (roads::build.run_if(drawn("roads")), clouds::build.run_if(drawn("clouds")), begin)
                .run_if(first_answer),
            clouds::show,
            keys,
            view::control,
            mountains::choose_detail,
            count_frames,
            take_shot,
        )
            .chain(),
    )
    .add_systems(EguiPrimaryContextPass, (panel::style, panel::draw.run_if(drawn("panel")), show_counter).chain())
    .run();
    data::stop_service();
}

/// Puts the logo from the exe on the window, which the taskbar and Alt+Tab show.
fn show_logo(_main_thread: NonSendMarker, mut done: Local<bool>) {
    if *done {
        return;
    }
    #[cfg(windows)]
    {
        use windows_sys::{
            Win32::{
                Foundation::{HWND, LPARAM},
                System::{LibraryLoader::GetModuleHandleW, Threading::GetCurrentThreadId},
                UI::WindowsAndMessaging::{EnumThreadWindows, ICON_BIG, ICON_SMALL, IMAGE_ICON, IsWindowVisible, LR_SHARED, LoadImageW, SendMessageW, WM_SETICON},
            },
            core::BOOL,
        };
        unsafe extern "system" fn set(window: HWND, done: LPARAM) -> BOOL {
            // SAFETY: Windows passes a valid window, and `done` points to the caller's bool, which outlives the search.
            unsafe {
                if IsWindowVisible(window) != 0 {
                    for (which, size) in [(ICON_SMALL, 24), (ICON_BIG, 64)] {
                        // 1 is the number that build.rs gives the logo.
                        let icon = LoadImageW(GetModuleHandleW(std::ptr::null()), 1 as *const u16, IMAGE_ICON, size, size, LR_SHARED);
                        if !icon.is_null() {
                            SendMessageW(window, WM_SETICON, which as usize, icon as isize);
                        }
                    }
                    *(done as *mut bool) = true;
                }
            }
            1
        }
        // SAFETY: this runs on the thread that owns the window, and `done` lives through the call.
        unsafe { EnumThreadWindows(GetCurrentThreadId(), Some(set), &mut *done as *mut bool as LPARAM) };
    }
    #[cfg(not(windows))]
    {
        *done = true;
    }
}

/// True once, when the planner's first answer arrives. Another home town brings a new answer, but the same roads.
fn first_answer(planner: Option<Res<data::Planner>>, mut done: Local<bool>) -> bool {
    let first = planner.is_some() && !*done;
    *done |= first;
    first
}

fn drawn(part: &'static str) -> impl Fn(Res<Options>) -> bool + Clone {
    move |options| !options.without.iter().any(|w| w == part)
}

fn build_camera(
    mut commands: Commands,
    world: Res<World3d>,
    options: Res<Options>,
    mut meshes: ResMut<Assets<Mesh>>,
    mut skies: ResMut<Assets<mountains::Sky>>,
) {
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
            view::projection(),
            Transform::default(),
            Rig::new(&world),
        ))
        .with_child(mountains::sky(&mut meshes, &mut skies));
}

/// Runs once, when the planner's data arrives.
fn begin(
    options: Res<Options>,
    planner: Res<data::Planner>,
    mut shown: ResMut<panel::Shown>,
    mut rig: Single<&mut Rig>,
    mut frames: ResMut<Frames>,
) {
    frames.ready = Some(Instant::now());
    info!("The map is ready with {} places", planner.places.len());
    if options.bench.is_some() {
        rig.tour_seconds = if options.calm { view::TOUR_SECONDS } else { 30.0 };
        rig.tour = Some(0.0);
        frames.show = true;
    }
    if let Some((from, to)) = options.drive.as_ref().and_then(|d| d.split_once('>')) {
        if let (Some(from), Some(to)) = (planner.index.get(from), planner.index.get(to)) {
            shown.plan(*from, *to);
            shown.pick = options.pick.clone();
        }
    }
    if let Some(i) = options.select.as_ref().and_then(|id| planner.index.get(id)) {
        shown.choose(*i);
        shown.pick = options.pick.clone();
        shown.section = data::SECTIONS.iter().map(|s| s.0).find(|s| options.section.as_deref() == Some(s));
    }
}

fn keys(
    keys: Res<ButtonInput<KeyCode>>,
    typing: Res<bevy_egui::input::EguiWantsInput>,
    mut window: Single<&mut Window>,
    mut rig: Single<&mut Rig>,
    mut frames: ResMut<Frames>,
    mut shown: ResMut<panel::Shown>,
    mut exit: MessageWriter<AppExit>,
) {
    if keys.just_pressed(KeyCode::Escape) {
        if !shown.back() {
            exit.write(AppExit::Success); // Escape closes what is open first, then the app
        }
    }
    if keys.just_pressed(KeyCode::F11) {
        window.mode = if window.mode == WindowMode::Windowed {
            WindowMode::BorderlessFullscreen(MonitorSelection::Current)
        } else {
            WindowMode::Windowed
        };
    }
    if typing.wants_any_keyboard_input() {
        return;
    }
    if keys.just_pressed(KeyCode::KeyT) {
        rig.tour = if rig.tour.is_some() { None } else { Some(0.0) };
    }
    if keys.just_pressed(KeyCode::KeyF) {
        frames.show = !frames.show;
    }
}

// ---------- counting frames ----------

#[derive(Resource)]
struct Frames {
    last: Instant,
    ready: Option<Instant>,
    recent: Vec<f32>, // milliseconds, newest last
    bench: Vec<f32>,
    show: bool,
}

/// Average frames a second, the same for the slowest 1% of frames, and the worst frame.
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
    let (Some(seconds), Some(ready)) = (options.bench, frames.ready) else { return };
    let running = (now - ready).as_secs_f32();
    if running > 4.0 {
        frames.bench.push(ms); // the first seconds are loading, not flying
    }
    if running > seconds + 4.0 {
        let (fps, low, worst) = summary(&frames.bench);
        let late = frames.bench.iter().filter(|ms| **ms > 12.5).count() as f32 * 100.0 / frames.bench.len() as f32;
        info!(
            "BENCH {} [{:?}] {}x{} vsync={} | average {fps:.0} fps | slowest 1% {low:.0} fps | worst frame {worst:.1} ms | over 12.5 ms: {late:.2}% | frames {}",
            adapter.name, adapter.backend, window.physical_width(), window.physical_height(), !options.vsync_off, frames.bench.len()
        );
        exit.write(AppExit::Success);
    }
}

fn show_counter(frames: Res<Frames>, adapter: Res<RenderAdapterInfo>, mut contexts: EguiContexts, mut text: Local<(f32, String)>, time: Res<Time<Real>>) -> Result {
    if frames.show {
        if time.elapsed_secs() - text.0 > 0.25 {
            let (fps, low, worst) = summary(&frames.recent);
            *text = (time.elapsed_secs(), format!("{fps:.0} fps   slowest 1%: {low:.0}   worst: {worst:.1} ms   {}", adapter.name));
        }
        egui::Area::new("counter".into()).anchor(egui::Align2::CENTER_TOP, egui::vec2(0.0, 12.0)).interactable(false).show(contexts.ctx_mut()?, |ui| {
            egui::Frame::new().fill(egui::Color32::from_black_alpha(170)).corner_radius(6).inner_margin(8).show(ui, |ui| ui.label(&text.1));
        });
    }
    Ok(())
}

fn take_shot(mut commands: Commands, options: Res<Options>, frames: Res<Frames>, mut done: Local<bool>, mut exit: MessageWriter<AppExit>) {
    let (Some(path), Some(ready)) = (&options.shot, frames.ready) else { return };
    let running = ready.elapsed().as_secs_f32();
    if !*done && running > 9.0 {
        *done = true;
        commands.spawn(Screenshot::primary_window()).observe(save_to_disk(path.clone()));
    }
    if running > 12.0 {
        exit.write(AppExit::Success);
    }
}
