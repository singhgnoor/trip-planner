//! The camera: it always looks at a point on the ground, like Google Earth.
use crate::world::World3d;
use bevy::{input::mouse::{AccumulatedMouseMotion, AccumulatedMouseScroll, MouseScrollUnit}, prelude::*};
use bevy_egui::input::EguiWantsInput;
use std::f32::consts::{PI, TAU};

const FOV: f32 = 45.0;
const TOP_VIEW: f32 = 1.55; // straight down
const LOWEST_VIEW: f32 = 0.02; // along the ground, to the horizon
pub const TOUR_SECONDS: f32 = 150.0;

#[derive(Clone, Copy)]
pub struct Pose {
    pub focus: Vec3,
    pub distance: f32,
    pub bearing: f32, // which way we look, clockwise from north
    pub pitch: f32,   // how steeply we look down
}

struct Flight {
    from: Pose,
    to: Pose,
    seconds: f32,
    done: f32,
}

#[derive(Component)]
pub struct Rig {
    now: Pose,
    aim: Pose,
    flight: Option<Flight>,
    pub tour: Option<f32>, // 0 to 1 round the tour
    pub tour_seconds: f32,
    tour_points: Vec<Vec3>,
    pressed: Option<Vec2>,
    cursor: Vec2,
    pub clicked: Option<Vec2>,
    /// Two fingers on a touchpad change the viewing angle, as in Google Maps. If not, they zoom.
    pub fingers_tilt: bool,
    touchpad_until: f32,
}

impl Rig {
    pub fn new(world: &World3d) -> Self {
        // Until the planner answers: over the plains, looking at the mountains.
        let start = Pose { focus: world.at(32.0, 76.6), distance: 260.0, bearing: 0.45, pitch: 0.62 };
        // Shimla, Narkanda, Jalori, Manali, Keylong, Kaza, Kalpa, Harsil, Auli, Munsiyari, Nainital, Dehradun,
        // Dalhousie, Patnitop, Srinagar, Gulmarg, Sonamarg, Kargil, Leh, Padum, Manali.
        let tour_points = [
            (31.10, 77.17), (31.26, 77.46), (31.53, 77.37), (32.24, 77.19), (32.57, 77.03), (32.22, 78.07), (31.54, 78.27),
            (31.04, 78.74), (30.53, 79.57), (30.07, 80.24), (29.39, 79.45), (30.32, 78.03), (32.54, 75.97), (33.09, 75.33),
            (34.08, 74.80), (34.05, 74.38), (34.30, 75.29), (34.56, 76.13), (34.16, 77.58), (33.47, 76.88), (32.24, 77.19),
        ]
        .map(|(lat, lon)| world.at(lat, lon))
        .to_vec();
        Self { now: start, aim: start, flight: None, tour: None, tour_seconds: TOUR_SECONDS, tour_points, pressed: None, cursor: Vec2::ZERO, clicked: None, fingers_tilt: true, touchpad_until: 0.0 }
    }

    pub fn fly_to(&mut self, to: Pose) {
        let across = self.now.focus.distance(to.focus);
        self.glide(to, 1.6 + (across / 90.0).min(1.8));
    }

    /// The compass was clicked: face north, then look straight down, then tilt back up.
    pub fn compass(&mut self) {
        let off_north = (self.now.bearing + PI).rem_euclid(TAU) - PI;
        let pitch = if off_north.abs() > 0.02 { self.now.pitch } else if self.now.pitch < TOP_VIEW - 0.05 { TOP_VIEW } else { 0.62 };
        self.glide(Pose { bearing: 0.0, pitch, ..self.now }, 0.8);
    }

    /// Turn and tilt by hand.
    pub fn swing(&mut self, bearing: f32, pitch: f32) {
        self.flight = None;
        self.tour = None;
        self.aim.bearing += bearing;
        self.aim.pitch = (self.aim.pitch + pitch).clamp(LOWEST_VIEW, TOP_VIEW);
    }

    fn glide(&mut self, to: Pose, seconds: f32) {
        self.tour = None;
        let mut from = self.now;
        // Turn the short way round.
        from.bearing = to.bearing + (from.bearing - to.bearing + PI).rem_euclid(TAU) - PI;
        self.flight = Some(Flight { from, to, seconds, done: 0.0 });
    }

    pub fn bearing(&self) -> f32 {
        self.now.bearing
    }
    pub fn pitch(&self) -> f32 {
        self.now.pitch
    }
}

pub fn projection() -> Projection {
    Projection::Perspective(PerspectiveProjection { fov: FOV.to_radians(), near: 0.1, far: 3600.0, ..default() })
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

pub fn control(
    time: Res<Time<Real>>,
    keys: Res<ButtonInput<KeyCode>>,
    buttons: Res<ButtonInput<MouseButton>>,
    motion: Res<AccumulatedMouseMotion>,
    scroll: Res<AccumulatedMouseScroll>,
    panel: Res<EguiWantsInput>,
    window: Single<&Window>,
    world: Res<World3d>,
    mut camera: Single<(&mut Transform, &mut Rig)>,
) {
    let (transform, rig) = &mut *camera;
    let dt = time.delta_secs().min(0.1);
    rig.clicked = None;

    // ---------- mouse and keys move the aim, and the view follows smoothly ----------
    let over_panel = panel.wants_any_pointer_input();
    let km_per_pixel = 2.0 * rig.aim.distance * (FOV.to_radians() / 2.0).tan() / window.height();
    let forward = Vec3::new(rig.aim.bearing.sin(), 0.0, -rig.aim.bearing.cos());
    let right = Vec3::new(-forward.z, 0.0, forward.x);
    let mut move_by = Vec3::ZERO;
    let mut touched = false;
    let cursor = window.cursor_position().unwrap_or(rig.cursor);
    let slid = cursor - rig.cursor;
    rig.cursor = cursor;

    if buttons.just_pressed(MouseButton::Left) && !over_panel {
        rig.pressed = window.cursor_position();
    }
    let dragging = |rig: &Rig| rig.pressed.zip(window.cursor_position()).is_some_and(|(a, b)| a.distance(b) > 5.0);
    if buttons.just_released(MouseButton::Left) && rig.pressed.is_some() {
        if !dragging(rig) {
            rig.clicked = window.cursor_position();
        }
        rig.pressed = None;
    }
    if rig.pressed.is_some() && slid != Vec2::ZERO {
        let up_screen = 1.0 / rig.aim.pitch.sin().max(0.35);
        move_by += (forward * slid.y * up_screen - right * slid.x) * km_per_pixel;
        touched = dragging(rig);
    }
    if buttons.pressed(MouseButton::Right) && !over_panel && motion.delta != Vec2::ZERO {
        rig.aim.bearing += motion.delta.x * 0.0022;
        rig.aim.pitch += motion.delta.y * 0.0018;
        touched = true;
    }
    // A touchpad scrolls in small fractions, while a mouse wheel moves in whole steps.
    let clock = time.elapsed_secs();
    let fraction = |v: f32| (v - v.round()).abs() > 0.01;
    if scroll.delta != Vec2::ZERO && (fraction(scroll.delta.x) || fraction(scroll.delta.y) || clock < rig.touchpad_until) {
        rig.touchpad_until = clock + 0.5;
    }
    let ctrl = keys.any_pressed([KeyCode::ControlLeft, KeyCode::ControlRight]) || crate::touchpad::pinching();
    let shift = keys.any_pressed([KeyCode::ShiftLeft, KeyCode::ShiftRight]);
    let tilting = !ctrl && (shift || (rig.fingers_tilt && clock < rig.touchpad_until));
    if scroll.delta != Vec2::ZERO && tilting && !over_panel {
        // Fingers up lowers the view towards the horizon, and fingers down raises it to look straight down.
        rig.aim.pitch += scroll.delta.y * 0.07;
        rig.aim.bearing -= scroll.delta.x * 0.05;
        touched = true;
    } else if scroll.delta.y != 0.0 && !over_panel {
        let steps = if scroll.unit == MouseScrollUnit::Pixel { scroll.delta.y / 100.0 } else { scroll.delta.y };
        let old = rig.aim.distance;
        rig.aim.distance = (old * 0.82f32.powf(steps.clamp(-5.0, 5.0))).clamp(3.0, 1100.0);
        // Zoom towards whatever is under the pointer.
        if let Some(cursor) = window.cursor_position() {
            let off = cursor - window.size() / 2.0;
            let up_screen = 1.0 / rig.aim.pitch.sin().max(0.35);
            move_by += (right * off.x - forward * off.y * up_screen) * km_per_pixel * (1.0 - rig.aim.distance / old);
        }
        touched = true;
    }
    if !panel.wants_any_keyboard_input() {
        let mut push = Vec3::ZERO;
        for (key, way) in [(KeyCode::KeyW, forward), (KeyCode::KeyS, -forward), (KeyCode::KeyA, -right), (KeyCode::KeyD, right)] {
            if keys.pressed(key) {
                push += way;
            }
        }
        if push != Vec3::ZERO {
            move_by += push.normalize_or_zero() * rig.aim.distance * 0.7 * dt;
            touched = true;
        }
        for (key, turn) in [(KeyCode::KeyQ, -1.0), (KeyCode::KeyE, 1.0)] {
            if keys.pressed(key) {
                rig.aim.bearing += turn * dt;
                touched = true;
            }
        }
    }
    if touched && (rig.flight.is_some() || rig.tour.is_some()) {
        // The user took over, from exactly here.
        rig.flight = None;
        rig.tour = None;
    }
    let beyond = if world.horizon.is_some() { 700.0 } else { -12.0 };
    let edge = world.half_size() + Vec3::new(beyond, 0.0, beyond);
    let far = world.east.as_ref().map_or(edge, |e| world.east_corner(e, e.columns, e.rows).max(edge));
    rig.aim.focus = (rig.aim.focus + move_by).clamp(-edge, far);
    rig.aim.pitch = rig.aim.pitch.clamp(LOWEST_VIEW, TOP_VIEW);

    // ---------- where the view is this frame ----------
    if let Some(along) = rig.tour {
        let along = along + dt / rig.tour_seconds;
        rig.tour = Some(along);
        let (here, next) = (tour_point(&rig.tour_points, along), tour_point(&rig.tour_points, along + 0.012));
        let way = next - here;
        let ground = (-6..=6).map(|k| world.ground(tour_point(&rig.tour_points, along + k as f32 * 0.002))).sum::<f32>() / 13.0;
        let wanted = way.x.atan2(-way.z);
        let turn = (wanted - rig.now.bearing + PI).rem_euclid(TAU) - PI;
        rig.now = Pose {
            focus: here.with_y(ground),
            distance: 34.0,
            bearing: rig.now.bearing + turn * (1.0 - (-dt * 90.0 / rig.tour_seconds).exp()),
            pitch: 0.42,
        };
        rig.aim = rig.now;
    } else if let Some(flight) = &mut rig.flight {
        flight.done = (flight.done + dt / flight.seconds).min(1.0);
        let t = flight.done;
        let s = t * t * t * (t * (t * 6.0 - 15.0) + 10.0); // gentle start and stop
        let (a, b) = (flight.from, flight.to);
        let rise = a.focus.distance(b.focus) * 0.55 * (4.0 * s * (1.0 - s)); // climb on long flights
        let pose = Pose {
            focus: a.focus.lerp(b.focus, s),
            distance: (a.distance.ln().lerp(b.distance.ln(), s)).exp() + rise,
            bearing: a.bearing.lerp(b.bearing, s),
            pitch: a.pitch.lerp(b.pitch, s),
        };
        let landed = t >= 1.0;
        rig.now = pose;
        rig.aim = pose;
        if landed {
            rig.flight = None;
        }
    } else {
        rig.aim.focus.y = world.ground(rig.aim.focus);
        let ease = 1.0 - (-14.0 * dt).exp(); // the same at any frame rate
        rig.now = Pose {
            focus: rig.now.focus.lerp(rig.aim.focus, ease),
            distance: rig.now.distance.lerp(rig.aim.distance, ease),
            bearing: rig.now.bearing.lerp(rig.aim.bearing, ease),
            pitch: rig.now.pitch.lerp(rig.aim.pitch, ease),
        };
    }

    let p = rig.now;
    let back = Vec3::new(-p.bearing.sin() * p.pitch.cos(), p.pitch.sin(), p.bearing.cos() * p.pitch.cos());
    let mut eye = p.focus + back * p.distance;
    eye.y = eye.y.max(world.ground(eye) + 0.5);
    **transform = Transform::from_translation(eye).looking_at(p.focus, Vec3::Y);
}
