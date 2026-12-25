//! Everything flat: dots, names, the left panel and the place card.
use crate::{
    data::{MIN_CM, Near, Place, Planner, SECTIONS, Section, Service, hours},
    roads::{Leg, Looks, Ribbon, light_up},
    settings::Settings,
    spots::{AT_PLACE, GROUPS, ON_DRIVE, ROWS, Spots, group, safe},
    view::{Pose, Rig},
    world::World3d,
};
use bevy::prelude::*;
use bevy_egui::{EguiContexts, egui};
use egui::{Align2, Color32, FontId, RichText, Sense, Stroke, StrokeKind, vec2};
use serde_json::Value;
use std::collections::HashSet;

const BANDS: [(f32, Color32, &str); 4] = [
    (MIN_CM, Color32::from_rgb(154, 220, 255), "1-10 cm"),
    (10.0, Color32::from_rgb(47, 155, 255), "10-30 cm"),
    (30.0, Color32::from_rgb(88, 96, 255), "30-75 cm"),
    (75.0, Color32::from_rgb(200, 75, 255), "over 75 cm"),
];
pub const PAPER: Color32 = Color32::from_rgb(20, 25, 30);
pub const LINK: Color32 = Color32::from_rgb(143, 208, 255);
pub const QUIET: Color32 = Color32::from_rgb(178, 191, 201);
const CLOSED: Color32 = Color32::from_rgb(255, 120, 108);
const HOME: Color32 = Color32::from_rgb(255, 194, 26);
const CARD: f32 = 384.0;
const PANEL: f32 = 296.0;
const EDGE: f32 = 18.0; // between a panel and the side of the screen

fn colour(cm: f32) -> Color32 {
    BANDS.iter().rev().find(|b| cm >= b.0).map_or(Color32::from_rgb(135, 150, 163), |b| b.1)
}

struct Dot {
    at: Vec3,
    covered: bool, // is there mountain data here?
    seen: f32,  // 0 when hidden behind a mountain
    label: f32, // fades names in and out
    clear: bool,
}

/// An open drive between two places.
struct Trip {
    from: usize,
    to: usize,
    key: String, // "from>to", as the service knows it
    framed: bool,
}

#[derive(Resource, Default)]
pub struct Shown {
    pub chosen: Option<usize>,
    wanted: Option<usize>,
    search: String,
    limit: f32,
    all_hours: bool,
    dots: Vec<Dot>,
    turn: usize,
    first_look: bool,
    pub close: bool,
    /// The open tab of the card. None is snow and road. It stays the same from place to place.
    pub section: Option<&'static str>,
    spots: Spots,
    drive: Option<Trip>,
    drive_spots: Spots,
    /// The group of stops listed for the drive. None is all of them.
    drive_group: Option<usize>,
    wanted_drive: Option<(usize, usize)>,
    /// What the two menus of the drive planner say.
    ends: (Option<usize>, Option<usize>),
    /// What the roads were last lit up for, and the home town the view was last set for.
    lit: String,
    seen_from: Option<usize>,
    /// For testing: a hotel, stop or sight to pick as soon as it is known.
    pub pick: Option<String>,
}

impl Shown {
    pub fn choose(&mut self, place: usize) {
        self.wanted = Some(place);
    }

    /// Escape: let go of the picked spot, then close the card. False if neither was open.
    pub fn back(&mut self) -> bool {
        let spots = if self.chosen.is_some() { &mut self.spots } else { &mut self.drive_spots };
        if spots.unpick() {
            return true;
        }
        self.close = self.chosen.is_some() || self.drive.is_some();
        self.close
    }

    pub fn plan(&mut self, from: usize, to: usize) {
        self.drive_group = Some(1); // fuel first
        self.wanted_drive = Some((from, to));
    }
}

pub fn style(mut contexts: EguiContexts, mut done: Local<bool>) {
    let Ok(ctx) = contexts.ctx_mut() else { return };
    if *done {
        return;
    }
    *done = true;
    // Windows' own font reads better on a map. Other systems keep the built-in one.
    if let Ok(font) = std::fs::read("C:/Windows/Fonts/segoeui.ttf") {
        let mut fonts = egui::FontDefinitions::default();
        fonts.font_data.insert("segoe".into(), std::sync::Arc::new(egui::FontData::from_owned(font)));
        fonts.families.entry(egui::FontFamily::Proportional).or_default().insert(0, "segoe".into());
        ctx.set_fonts(fonts);
    }
    ctx.all_styles_mut(|s| {
        use egui::{FontFamily::Proportional, TextStyle::*};
        s.text_styles = [(Heading, 24.0), (Body, 15.0), (Button, 15.0), (Small, 12.5), (Monospace, 14.0)]
            .map(|(k, size)| (k, FontId::new(size, Proportional)))
            .into();
        s.visuals = egui::Visuals::dark();
        s.visuals.override_text_color = Some(Color32::WHITE);
        s.visuals.weak_text_color = Some(QUIET);
        s.visuals.extreme_bg_color = Color32::from_rgb(38, 46, 54);
        s.visuals.widgets.inactive.bg_fill = Color32::from_rgb(58, 69, 80); // checkboxes and sliders
        s.visuals.widgets.inactive.bg_stroke = Stroke::new(1.0, Color32::from_rgb(120, 135, 148));
        s.spacing.item_spacing = vec2(8.0, 5.0);
    });
}

fn paper() -> egui::Frame {
    egui::Frame::new().fill(PAPER).corner_radius(10).inner_margin(16)
}

/// Is a straight line from the eye to the dot clear of mountains?
pub fn clear_view(world: &World3d, eye: Vec3, at: Vec3) -> bool {
    let target = at + Vec3::Y * (0.25 + eye.distance(at) * 0.004);
    let steps = 60;
    (1..steps).all(|k| {
        let p = eye.lerp(target, k as f32 / steps as f32);
        p.y > 12.2 || p.y > world.ground(p)
    })
}

/// White text with a dark edge, readable on any ground.
pub fn outlined(painter: &egui::Painter, at: egui::Pos2, text: std::sync::Arc<egui::Galley>, see: f32) {
    let dark = Color32::from_rgb(8, 16, 26).gamma_multiply(see * 0.85);
    for o in [vec2(1.2, 0.0), vec2(-1.2, 0.0), vec2(0.0, 1.2), vec2(0.0, -1.2)] {
        painter.galley_with_override_text_color(at + o, text.clone(), dark);
    }
    painter.galley_with_override_text_color(at, text, Color32::WHITE.gamma_multiply(see));
}

/// How far the middle of the free map is to the left of the middle of the screen, with the card open.
fn aside(screen: egui::Rect) -> f32 {
    let both = CARD + PANEL + 2.0 * EDGE;
    // On a narrow window the left panel would leave no room, so only keep clear of the card.
    if screen.width() - both > 260.0 { (CARD - PANEL) / 2.0 } else { CARD / 2.0 }
}

pub fn draw(
    mut contexts: EguiContexts,
    mut shown: ResMut<Shown>,
    mut settings: ResMut<Settings>,
    planner: Option<Res<Planner>>,
    mut service: ResMut<Service>,
    world: Res<World3d>,
    looks: Option<Res<Looks>>,
    time: Res<Time<Real>>,
    mut camera: Single<(&Camera, &GlobalTransform, &mut Rig)>,
    mut legs: Query<(&Leg, &mut MeshMaterial3d<Ribbon>)>,
) -> Result {
    let ctx = contexts.ctx_mut()?.clone();
    let shown = &mut *shown;
    let Some(planner) = planner else {
        egui::Area::new("loading".into()).fixed_pos((18.0, 18.0)).show(&ctx, |ui| {
            paper().show(ui, |ui| match &service.problem {
                Some(problem) => {
                    ui.set_max_width(320.0);
                    ui.heading("The planner is not running");
                    ui.label(problem);
                }
                None => {
                    ui.horizontal(|ui| {
                        ui.spinner();
                        ui.label("Fetching the snow forecast...");
                    });
                }
            });
        });
        return Ok(());
    };
    let (camera, eye, rig) = &mut *camera;
    let saved = settings.clone();

    if shown.dots.is_empty() {
        shown.limit = 12.0;
        shown.all_hours = true;
        shown.dots = planner
            .places
            .iter()
            .map(|p| {
                let at = world.at(p.lat, p.lon);
                Dot { at: at.with_y(world.ground(at)), covered: world.covers(at), seen: 0.0, label: 0.0, clear: true }
            })
            .collect();
    }
    if shown.seen_from != Some(planner.home) {
        shown.ends.0 = Some(planner.home);
        shown.first_look &= shown.chosen.is_some() || shown.drive.is_some();
        shown.seen_from = Some(planner.home);
    }
    if !shown.first_look {
        shown.first_look = true;
        if shown.wanted.is_none() && shown.wanted_drive.is_none() && rig.tour.is_none() {
            // Stand over home and look towards the Himalaya.
            let home = shown.dots[planner.home].at;
            let focus = home + Vec3::new(62.0, 0.0, -78.0);
            rig.fly_to(Pose { focus: focus.with_y(world.ground(focus)), distance: 262.0, bearing: 0.45, pitch: 0.62 });
        }
    }

    // ---------- dots and names ----------
    let at_place = shown.chosen.is_some();
    service.open(shown.chosen.map(|i| planner.places[i].id.clone()).into_iter().chain(shown.drive.as_ref().map(|d| d.key.clone())).collect());
    // An open place shows only its own dots. The stops of a drive wait until it is closed.
    let mut spots_here = std::mem::take(if at_place { &mut shown.spots } else { &mut shown.drive_spots });
    if let Some(trip) = &shown.drive {
        service.ask(&trip.key, "drive");
    }
    let looked_up = shown.chosen.map(|i| (planner.places[i].id.clone(), AT_PLACE)).or(shown.drive.as_ref().map(|d| (d.key.clone(), ON_DRIVE)));
    if let Some((key, lists)) = looked_up {
        spots_here.update(&key, lists, &mut service, &world);
        if shown.pick.as_ref().is_some_and(|name| spots_here.pick_named(name, &world)) {
            shown.pick = None;
        }
    }
    let dt = time.delta_secs().min(0.1);
    let painter = ctx.layer_painter(egui::LayerId::background());
    let screen = ctx.content_rect();
    let position = eye.translation();
    let turn = shown.turn;
    shown.turn += 1;
    let fits = |p: &Place| shown.all_hours || p.minutes.is_some_and(|m| m as f32 <= shown.limit * 60.0);
    let mut spots: Vec<(usize, egui::Pos2, f32, f32)> = vec![]; // place, screen point, snow, distance
    for (i, place) in planner.places.iter().enumerate() {
        let dot = &mut shown.dots[i];
        let cm = place.total();
        let special = i == planner.home || shown.chosen == Some(i);
        let away = position.distance(dot.at);
        let useful = special || (fits(place) && (cm >= MIN_CM || (away < 95.0 && place.kind != "junction")));
        if !useful || !dot.covered {
            dot.seen = 0.0;
            continue;
        }
        let Ok(p) = camera.world_to_viewport(eye, dot.at) else {
            dot.seen = 0.0;
            continue;
        };
        if i % 4 == turn % 4 {
            dot.clear = clear_view(&world, position, dot.at);
        }
        let to = if dot.clear || special { 1.0 } else { 0.0 };
        dot.seen += (to - dot.seen) * (1.0 - (-10.0 * dt).exp());
        let p = egui::pos2(p.x, p.y);
        if dot.seen > 0.03 && screen.expand(30.0).contains(p) {
            spots.push((i, p, cm, away));
        }
    }
    let size = |i: usize, cm: f32| if i == planner.home { 8.0 } else if cm < MIN_CM { 4.0 } else { 6.0 + (cm / 100.0).min(1.0) * 7.0 };
    // The pointer picks the nearest dot, with some forgiveness.
    let near = |at: egui::Pos2| {
        spots.iter().map(|s| (s.0, s.1.distance(at) - size(s.0, s.2))).filter(|s| s.1 < 9.0).min_by(|a, b| a.1.total_cmp(&b.1)).map(|s| s.0)
    };
    let small = spots_here.on_screen(camera, eye, &world, screen, &settings.groups, dt);
    let hovered = ctx.pointer_hover_pos().filter(|_| !ctx.egui_wants_pointer_input()).and_then(near);
    let hovered_spot = ctx.pointer_hover_pos().filter(|_| hovered.is_none() && !ctx.egui_wants_pointer_input()).and_then(|at| Spots::near(&small, at));
    if hovered.is_some() || hovered_spot.is_some() {
        ctx.set_cursor_icon(egui::CursorIcon::PointingHand);
    }
    if let Some(at) = rig.clicked.take() {
        let at = egui::pos2(at.x, at.y);
        if let Some(i) = near(at) {
            shown.wanted = Some(i);
        } else if let Some(i) = Spots::near(&small, at) {
            spots_here.pick_dot(i, &world);
        }
    }
    // Most important last, so it is drawn on top. Names are handed out from the other end.
    let weight = |s: &(usize, egui::Pos2, f32, f32)| {
        if shown.chosen == Some(s.0) || hovered == Some(s.0) { 1e6 } else if s.0 == planner.home { 1e5 }
        else { (s.2 + 0.5) / (s.3 / 60.0).max(0.4) * if shown.dots[s.0].label > 0.5 { 1.35 } else { 1.0 } }
    };
    spots.sort_by(|a, b| weight(a).total_cmp(&weight(b)));
    spots_here.draw_dots(&painter, &small);
    for (i, p, cm, _) in &spots {
        let (place, seen) = (&planner.places[*i], shown.dots[*i].seen);
        let radius = size(*i, *cm);
        let fill = if *i == planner.home { HOME } else if *cm < MIN_CM { Color32::WHITE } else { colour(*cm) };
        if shown.chosen == Some(*i) {
            painter.circle(*p, radius + 8.0, Color32::from_white_alpha(50), Stroke::new(2.0, Color32::WHITE));
        }
        let ring = if place.closed && *i != planner.home { CLOSED } else if *cm < MIN_CM { Color32::from_rgb(30, 40, 52) } else { Color32::WHITE };
        painter.circle(*p, radius, fill.gamma_multiply(seen), Stroke::new(2.0, ring.gamma_multiply(seen)));
    }
    let mut taken: Vec<egui::Rect> = spots.iter().map(|s| egui::Rect::from_center_size(s.1, egui::Vec2::splat(size(s.0, s.2) * 1.5))).collect();
    let pin = spots_here.pin(&painter, camera, eye);
    taken.extend(pin.iter().flat_map(|p| p.covers()));
    let mut names = 0;
    for (i, p, cm, away) in spots.iter().rev() {
        let place = &planner.places[*i];
        let important = shown.chosen == Some(*i) || hovered == Some(*i) || *i == planner.home;
        let mut spot = None;
        if important || (names < 42 && (*cm >= MIN_CM || *away < 60.0)) {
            let second = match (place.minutes, *cm >= MIN_CM) {
                _ if *i == planner.home => "home".to_string(),
                (Some(m), true) => format!("{cm:.0} cm · {}", hours(m)),
                (None, true) => format!("{cm:.0} cm"),
                _ => String::new(),
            };
            let name = painter.layout_no_wrap(place.name.clone(), FontId::proportional(14.0), Color32::WHITE);
            let info = painter.layout_no_wrap(second, FontId::proportional(12.0), Color32::WHITE);
            let block = vec2(name.size().x.max(info.size().x), 17.0 + if info.size().x > 0.0 { 14.0 } else { 0.0 });
            let gap = size(*i, *cm) + 5.0;
            let options = [vec2(gap, -block.y / 2.0), vec2(-gap - block.x, -block.y / 2.0), vec2(-block.x / 2.0, gap - 2.0), vec2(-block.x / 2.0, -gap - block.y)];
            spot = options.iter().map(|o| egui::Rect::from_min_size(*p + *o, block)).find(|r| important || !taken.iter().any(|t| t.intersects(*r))).map(|r| (r, name, info));
        }
        let dot = &mut shown.dots[*i];
        dot.label += (if spot.is_some() { 1.0 } else { 0.0 } - dot.label) * (1.0 - (-12.0 * dt).exp());
        if let Some((rect, name, info)) = spot {
            names += 1;
            taken.push(rect);
            let see = dot.label.max(if important { 1.0 } else { 0.0 }) * dot.seen;
            for (galley, y) in [(name, 0.0), (info, 16.5)] {
                outlined(&painter, rect.min + vec2(0.0, y), galley, see);
            }
        }
    }
    spots_here.draw_names(&painter, &small, hovered_spot, &mut taken, dt);
    if let Some(pin) = pin {
        pin.draw(&painter);
    }

    left_panel(&ctx, shown, &planner, rig, &mut settings, &mut service);
    compass(&ctx, rig, shown.chosen.is_some() || shown.drive.is_some());
    let act = if let Some(chosen) = shown.chosen {
        card(&ctx, chosen, &planner, &mut service, &mut shown.section, &mut spots_here, &world)
    } else if let Some(trip) = &shown.drive {
        drive_card(&ctx, trip, &planner, &mut service, &mut shown.drive_group, &mut spots_here, &world)
    } else {
        Act::Stay
    };
    if shown.chosen.is_some() || shown.drive.is_some() {
        spots_here.details(&ctx, aside(screen));
    }

    // Keep what is picked in the middle of the free part of the map.
    let centred = |at: Vec3, distance: f32, bearing: f32| {
        let right = Vec3::new(bearing.cos(), 0.0, bearing.sin());
        at + right * distance * 0.414 * 2.0 * (aside(screen) / screen.height())
    };
    let fly = spots_here.fly.take();
    *(if at_place { &mut shown.spots } else { &mut shown.drive_spots }) = spots_here;
    match if std::mem::take(&mut shown.close) { Act::Close } else { act } {
        Act::Go(i) => shown.wanted = Some(i),
        Act::Drive(from, to) => shown.plan(from, to),
        Act::Close if at_place => {
            shown.chosen = None;
            shown.spots.clear();
        }
        Act::Close => {
            shown.drive = None;
            shown.drive_spots.clear();
        }
        Act::Stay => {}
    }
    if *settings != saved {
        settings.save();
    }
    if let Some(at) = fly {
        let (distance, bearing) = (8.0, rig.bearing());
        let focus = centred(at, distance, bearing);
        rig.fly_to(Pose { focus: focus.with_y(world.ground(focus)), distance, bearing, pitch: 0.8 });
    }

    // ---------- choosing a place ----------
    if let Some(i) = shown.wanted.take() {
        shown.chosen = Some(i);
        shown.spots.clear();
        let here = shown.dots[i].at;
        // Look along the road, towards the snowiest place further on.
        let next = planner.places[i].nearby.iter().filter(|n| n.ahead && !n.closed).filter_map(|n| planner.index.get(&n.id))
            .max_by(|a, b| planner.places[**a].total().total_cmp(&planner.places[**b].total()));
        let bearing = next.map_or(rig.bearing(), |n| {
            let way = shown.dots[*n].at - here;
            way.x.atan2(-way.z)
        });
        let distance = 42.0;
        rig.fly_to(Pose { focus: centred(here, distance, bearing), distance, bearing, pitch: 0.5 });
    }

    // ---------- choosing a drive ----------
    if let Some((from, to)) = shown.wanted_drive.take() {
        shown.chosen = None;
        shown.spots.clear();
        shown.drive_spots.clear();
        shown.ends = (Some(from), Some(to));
        shown.drive = Some(Trip { from, to, key: format!("{}>{}", planner.places[from].id, planner.places[to].id), framed: false });
    }
    let reply = shown.drive.as_ref().and_then(|d| service.ready(&d.key, "drive"));
    let route: HashSet<&str> = reply.into_iter().flat_map(|r| r["keys"].as_array()).flatten().filter_map(|k| k.as_str()).collect();
    if let Some(trip) = shown.drive.as_mut().filter(|d| !d.framed && !route.is_empty() && shown.chosen.is_none()) {
        trip.framed = true;
        // Fit the whole road into the free part of the map, looking north from high up.
        let ends = planner.roads.iter().filter(|r| route.contains(r.key.as_str())).flat_map(|r| &r.line).map(|[lon, lat]| world.at(*lat, *lon));
        let (low, high) = ends.fold((Vec3::MAX, Vec3::MIN), |(low, high), p| (low.min(p), high.max(p)));
        let (size, middle, pitch) = (high - low, (low + high) / 2.0, 1.0f32);
        let free = (screen.width() - 2.0 * (CARD + EDGE - aside(screen)) - 60.0).max(200.0) / screen.height();
        let distance = (size.x / (0.828 * free)).max(size.z * pitch.sin() / (0.828 * 0.72)).clamp(12.0, 1000.0) * 1.12;
        let focus = centred(middle, distance, 0.0);
        rig.fly_to(Pose { focus: focus.with_y(world.ground(focus)), distance, bearing: 0.0, pitch });
    }
    // Light up the road ahead of a place, and the road of a drive.
    let lit = format!("{:?} {:?} {} {}", shown.chosen, shown.drive.as_ref().map(|d| &d.key), route.len(), planner.home);
    if let Some(looks) = looks.filter(|_| lit != shown.lit) {
        light_up(shown.chosen, &route, &planner, &looks, &mut legs);
        shown.lit = lit;
    }
    Ok(())
}

/// Click to face north, click again to look straight down, or drag to turn and tilt.
fn compass(ctx: &egui::Context, rig: &mut Rig, card_open: bool) {
    let aside = if card_open { CARD + 14.0 } else { 0.0 };
    egui::Area::new("compass".into()).anchor(Align2::RIGHT_TOP, vec2(-18.0 - aside, 18.0)).show(ctx, |ui| {
        let (rect, response) = ui.allocate_exact_size(vec2(64.0, 64.0), Sense::click_and_drag());
        let response = response.on_hover_text("Click: face north\nClick again: look straight down\nDrag: turn and tilt");
        if response.clicked() {
            rig.compass();
        }
        if response.dragged() {
            let by = response.drag_delta();
            rig.swing(by.x * 0.012, by.y * 0.010);
        }
        let (paint, middle) = (ui.painter(), rect.center());
        paint.circle(middle, 31.0, if response.hovered() { Color32::from_rgb(38, 46, 54) } else { PAPER }, Stroke::new(1.5, Color32::from_white_alpha(70)));
        // The needle lies on the ground, so it flattens as the view tilts.
        let flat = rig.pitch().sin().max(0.3);
        let on_ground = |angle: f32, far: f32| middle + vec2(angle.sin() * far, -angle.cos() * far * flat);
        let north = -rig.bearing();
        let quarter = std::f32::consts::FRAC_PI_2;
        let sides = [on_ground(north - quarter, 6.5), on_ground(north + quarter, 6.5)];
        for (tip, shade) in [(on_ground(north, 19.0), CLOSED), (on_ground(north + 2.0 * quarter, 19.0), Color32::from_gray(225))] {
            paint.add(egui::Shape::convex_polygon(vec![tip, sides[1], sides[0]], shade, Stroke::NONE));
        }
        paint.text(on_ground(north, 25.5), Align2::CENTER_CENTER, "N", FontId::proportional(11.0), Color32::WHITE);
    });
}

/// A menu of all places on the map, by name.
fn place_menu(ui: &mut egui::Ui, id: &str, chosen: &mut Option<usize>, planner: &Planner, dots: &[Dot]) -> bool {
    let before = *chosen;
    let name = chosen.map_or("Choose a place...", |i| planner.places[i].name.as_str());
    egui::ComboBox::from_id_salt(id).selected_text(name).width(180.0).height(420.0).show_ui(ui, |ui| {
        let mut all: Vec<usize> = (0..planner.places.len()).filter(|i| dots[*i].covered && planner.places[*i].kind != "junction").collect();
        all.sort_by_key(|i| &planner.places[*i].name);
        for i in all {
            ui.selectable_value(chosen, Some(i), &planner.places[i].name);
        }
    });
    *chosen != before
}

fn left_panel(ctx: &egui::Context, shown: &mut Shown, planner: &Planner, rig: &mut Rig, settings: &mut Settings, service: &mut Service) {
    egui::Area::new("about".into()).fixed_pos((18.0, 18.0)).show(ctx, |ui| {
        paper().show(ui, |ui| {
            ui.set_width(264.0);
            let room = ctx.content_rect().height() - 90.0;
            egui::ScrollArea::vertical().max_height(room).min_scrolled_height(room).show(ui, |ui| {
            let limit = shown.limit * 60.0;
            let count = planner.places.iter().zip(&shown.dots).filter(|(p, dot)| dot.covered && p.total() >= MIN_CM && (shown.all_hours || p.minutes.is_some_and(|m| m as f32 <= limit))).count();
            ui.heading(format!("Snow at {count} places\nin the next {} days", planner.forecast_days));
            ui.add_space(4.0);
            let search = ui.add(egui::TextEdit::singleline(&mut shown.search).hint_text("Go to a place...").desired_width(f32::INFINITY).margin(egui::Margin::symmetric(10, 8)));
            let typed = shown.search.trim().to_lowercase();
            if !typed.is_empty() {
                let mut found: Vec<usize> = (0..planner.places.len()).filter(|i| shown.dots[*i].covered && planner.places[*i].name.to_lowercase().contains(&typed)).collect();
                found.sort_by_key(|i| !planner.places[*i].name.to_lowercase().starts_with(&typed));
                let enter = search.lost_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter));
                let mut go = if enter { found.first().copied() } else { None };
                for i in found.iter().take(7) {
                    let p = &planner.places[*i];
                    let cm = p.total();
                    let text = if cm >= MIN_CM { format!("{}   {cm:.0} cm", p.name) } else { p.name.clone() };
                    if ui.add(egui::Button::new(text).frame(false).min_size(vec2(240.0, 26.0))).clicked() {
                        go = Some(*i);
                    }
                }
                if found.is_empty() {
                    ui.weak("No place with that name");
                }
                if let Some(i) = go {
                    shown.wanted = Some(i);
                    shown.search.clear();
                }
            }
            ui.add_space(4.0);
            let home = &planner.places[planner.home].name;
            let mut near = !shown.all_hours;
            ui.checkbox(&mut near, format!("Only within a drive of {home}"));
            shown.all_hours = !near;
            if near {
                ui.spacing_mut().slider_width = 180.0;
                ui.add(egui::Slider::new(&mut shown.limit, 2.0..=24.0).step_by(1.0).suffix(" h"));
            }
            ui.add_space(4.0);
            egui::Grid::new("legend").num_columns(2).spacing(vec2(22.0, 4.0)).show(ui, |ui| {
                for (n, (_, colour, text)) in BANDS.iter().enumerate() {
                    ui.horizontal(|ui| key(ui, *colour, Color32::WHITE, text));
                    if n % 2 == 1 {
                        ui.end_row();
                    }
                }
            });
            ui.horizontal(|ui| key(ui, Color32::TRANSPARENT, CLOSED, "road usually closed in winter"));
            ui.small(RichText::new("Clouds show snow due today or tomorrow.\nDrag to move, right-drag to turn. Mouse wheel or pinch to zoom.").color(QUIET));
            ui.checkbox(&mut rig.fingers_tilt, "Two-finger scroll tilts the view");
            egui::CollapsingHeader::new("Plan a drive").show(ui, |ui| {
                egui::Grid::new("ends").num_columns(2).show(ui, |ui| {
                    ui.label("From");
                    place_menu(ui, "from", &mut shown.ends.0, planner, &shown.dots);
                    ui.end_row();
                    ui.label("To");
                    place_menu(ui, "to", &mut shown.ends.1, planner, &shown.dots);
                    ui.end_row();
                });
                let ready = shown.ends.0.zip(shown.ends.1).filter(|(from, to)| from != to);
                if ui.add_enabled(ready.is_some(), egui::Button::new("Show the drive")).clicked() {
                    let (from, to) = ready.unwrap();
                    shown.plan(from, to);
                }
            });
            egui::CollapsingHeader::new("Home town").show(ui, |ui| {
                let mut chosen = Some(planner.home);
                if place_menu(ui, "home", &mut chosen, planner, &shown.dots) && !service.loading {
                    settings.home = planner.places[chosen.unwrap()].id.clone();
                    service.load(&settings.home);
                }
                if service.loading {
                    ui.horizontal(|ui| {
                        ui.spinner();
                        ui.label("Working out the drive times...");
                    });
                }
                ui.small(RichText::new("Drive times start here.").color(QUIET));
            });
            if let Some(problem) = &service.problem {
                ui.colored_label(CLOSED, problem);
            }
            egui::CollapsingHeader::new("What to show").show(ui, |ui| {
                ui.horizontal(|ui| {
                    ui.checkbox(&mut settings.clouds, "");
                    key(ui, Color32::from_rgb(244, 249, 255), PAPER, "Snow clouds");
                });
                ui.small(RichText::new("Around the open place or drive:").color(QUIET));
                for ((name, colour, _), on) in GROUPS.iter().zip(&mut settings.groups) {
                    ui.horizontal(|ui| {
                        ui.checkbox(on, "");
                        key(ui, *colour, PAPER, name);
                    });
                }
            });
            for warning in &planner.warnings {
                ui.colored_label(CLOSED, warning);
            }
            if ui.button("Back to the full map").clicked() {
                shown.chosen = None;
                shown.drive = None;
                shown.first_look = false;
            }
            });
        });
    });
    egui::Area::new("credit".into()).anchor(Align2::LEFT_BOTTOM, vec2(10.0, -6.0)).interactable(false).show(ctx, |ui| {
        ui.set_width(ctx.content_rect().width() - 20.0);
        ui.small(RichText::new("Imagery: EOxCloudless (cloudless.eox.at) by EOX IT Services GmbH, contains modified Copernicus Sentinel data 2020, old snow removed  |  Terrain: Mapzen, SRTM and others  |  Weather: Open-Meteo.com (CC BY 4.0)  |  Roads and places: © OpenStreetMap contributors").size(10.5).color(Color32::from_white_alpha(190)));
    });
}

fn key(ui: &mut egui::Ui, fill: Color32, ring: Color32, text: &str) {
    let (rect, _) = ui.allocate_exact_size(vec2(14.0, 14.0), Sense::hover());
    ui.painter().circle(rect.center(), 5.5, fill, Stroke::new(2.0, ring));
    ui.label(text);
}

enum Act {
    Stay,
    Go(usize),
    Drive(usize, usize),
    Close,
}

fn tidy(access: &str) -> String {
    access.replace("ROAD USUALLY CLOSED", "Road usually closed").replace("check road", "Check road")
}

/// 2026-12-28 as "Mon 28 Dec".
fn day_name(date: &str) -> String {
    let part = |r: std::ops::Range<usize>| date.get(r).and_then(|t| t.parse::<i64>().ok());
    let (Some(y), Some(m), Some(d)) = (part(0..4), part(5..7), part(8..10)) else { return date.into() };
    // Zeller's rule for the day of the week.
    let (yy, mm) = if m < 3 { (y - 1, m + 12) } else { (y, m) };
    let week = (d + 13 * (mm + 1) / 5 + yy + yy / 4 - yy / 100 + yy / 400) % 7;
    let months = ["Jan", "Feb", "Mar", "Apr", "May", "Jun", "Jul", "Aug", "Sep", "Oct", "Nov", "Dec"];
    format!("{} {d} {}", ["Sat", "Sun", "Mon", "Tue", "Wed", "Thu", "Fri"][week as usize], months[(m - 1).clamp(0, 11) as usize])
}

fn sky(code: f32) -> &'static str {
    match code as u32 {
        0 => "Clear", 1 => "Mostly clear", 2 => "Partly cloudy", 3 => "Cloudy", 45..=48 => "Fog", 51..=55 => "Drizzle",
        56 | 57 | 66 | 67 => "Freezing rain", 61..=65 => "Rain", 71..=77 | 85 | 86 => "Snow", 80..=82 => "Showers",
        95..=99 => "Thunderstorm", _ => "",
    }
}

fn card(ctx: &egui::Context, chosen: usize, planner: &Planner, service: &mut Service, tab: &mut Option<&'static str>, spots: &mut Spots, world: &World3d) -> Act {
    let place = &planner.places[chosen];
    let mut act = Act::Stay;
    egui::Area::new("card".into()).anchor(Align2::RIGHT_TOP, vec2(-18.0, 18.0)).show(ctx, |ui| {
        paper().show(ui, |ui| {
            ui.set_width(CARD - 48.0);
            ui.horizontal(|ui| {
                ui.heading(&place.name);
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    if ui.add(egui::Button::new(RichText::new("×").size(22.0)).frame(false)).on_hover_text("Close").clicked() {
                        act = Act::Close;
                    }
                });
            });
            let home = &planner.places[planner.home].name;
            let drive = match place.minutes {
                _ if chosen == planner.home => "home".into(),
                Some(m) => format!("{} from {home}", hours(m)),
                None => format!("no road link from {home}"),
            };
            ui.label(RichText::new(format!("{} · {:.0} m · {drive}", place.state, place.elevation_m)).color(QUIET));
            if !place.access.is_empty() {
                ui.colored_label(CLOSED, tidy(&place.access));
            }
            if chosen != planner.home && place.minutes.is_some() && ui.button("Show the drive here").clicked() {
                act = Act::Drive(planner.home, chosen);
            }
            ui.horizontal(|ui| {
                ui.spacing_mut().item_spacing.x = 4.0;
                for (key, name) in [(None, "Snow and road")].into_iter().chain(SECTIONS.map(|(key, name)| (Some(key), name))) {
                    if ui.selectable_label(*tab == key, name).clicked() {
                        *tab = key;
                    }
                }
            });
            let room = ctx.content_rect().height() - 260.0;
            egui::ScrollArea::vertical().id_salt((&place.id, *tab)).max_height(room).min_scrolled_height(room).show(ui, |ui| {
                ui.set_width(CARD - 64.0);
                match *tab {
                    None => {
                        forecast(ui, place);
                        road(ui, place, planner, &mut act);
                    }
                    Some(section) => {
                        ui.add_space(6.0);
                        service.ask(&place.id, section);
                        extra(ui, &place.id, section, service, spots, world);
                    }
                }
                ui.add_space(6.0);
                ui.small(RichText::new("Drive times are estimates without snow or traffic. Check the road is open before you leave.").color(QUIET));
            });
        });
    });
    act
}

fn title(ui: &mut egui::Ui, text: String) {
    ui.add_space(8.0);
    ui.label(RichText::new(text).size(16.0).strong());
}

fn forecast(ui: &mut egui::Ui, place: &Place) {
    let Some(days) = &place.daily else {
        title(ui, "No forecast available".into());
        return;
    };
    let cm = place.total();
    title(ui, if cm >= MIN_CM { format!("{cm:.0} cm of snow in {} days", days.len()) } else { format!("No snow in the next {} days", days.len()) });
    let most = days.iter().filter_map(|d| d.snow).fold(10.0, f32::max);
    for day in days {
        let cm = day.snow.unwrap_or(0.0);
        let (rect, _) = ui.allocate_exact_size(vec2(ui.available_width(), if cm >= 0.1 { 32.0 } else { 23.0 }), Sense::hover());
        let paint = ui.painter();
        paint.text(rect.left_center(), Align2::LEFT_CENTER, day_name(&day.date), FontId::proportional(14.0), Color32::WHITE);
        let middle = rect.left() + 92.0;
        let room = rect.width() - 92.0 - 74.0;
        let code = day.code.unwrap_or(0.0);
        let chance = day.chance.filter(|_| cm >= 0.1 || code >= 51.0).map_or(String::new(), |c| format!(" · {c:.0}% likely"));
        let text = if cm >= 1.0 { format!("{cm:.0} cm{chance}") } else if cm >= 0.1 { format!("{cm:.1} cm{chance}") } else { format!("{}{chance}", sky(code)) };
        if cm >= 0.1 {
            let bar = egui::Rect::from_min_size(egui::pos2(middle, rect.top() + 4.0), vec2((room * cm / most).max(3.0), 7.0));
            paint.rect_filled(bar, 3.5, colour(cm));
            paint.text(egui::pos2(middle, rect.bottom() - 2.0), Align2::LEFT_BOTTOM, text, FontId::proportional(12.5), QUIET);
        } else {
            paint.text(egui::pos2(middle, rect.center().y), Align2::LEFT_CENTER, text, FontId::proportional(12.5), QUIET);
        }
        if let (Some(low), Some(high)) = (day.low, day.high) {
            paint.text(rect.right_center(), Align2::RIGHT_CENTER, format!("{:.0}° / {:.0}°", low.round() + 0.0, high.round() + 0.0), FontId::proportional(13.5), QUIET);
        }
    }
}

fn road(ui: &mut egui::Ui, place: &Place, planner: &Planner, act: &mut Act) {
    let shown = |ahead: bool| {
        place.nearby.iter().filter(move |n| n.ahead == ahead).filter_map(|n| planner.index.get(&n.id).map(|i| (n, *i)))
            .filter(|(_, i)| planner.places[*i].kind != "junction" && *i != planner.home)
    };
    let list: Vec<_> = shown(true).collect();
    title(ui, if list.is_empty() { format!("Nothing further within 4 hours of {}", place.name) } else { format!("If you drive on from {}", place.name) });
    place_rows(ui, &list, planner, act);
    let around: Vec<_> = shown(false).take(6).collect();
    if !around.is_empty() {
        title(ui, "Other places nearby".into());
        place_rows(ui, &around, planner, act);
    }
    ui.add_space(6.0);
}

/// Places with their drive time and snow. Clicking one opens it.
fn place_rows(ui: &mut egui::Ui, list: &[(&Near, usize)], planner: &Planner, act: &mut Act) {
        for &(near, i) in list {
            let there = &planner.places[i];
            let cm = there.total();
            let note = if !near.access.is_empty() { tidy(&near.access) }
                else if cm >= MIN_CM { there.snowiest().map_or(String::new(), |d| format!("most on {}", &day_name(&d.date)[4..])) } else { String::new() };
            let small = ui.painter().layout(note, FontId::proportional(12.5), if near.closed { CLOSED } else { QUIET }, ui.available_width() - 125.0);
            let tall = 26.0 + small.size().y * (small.size().x > 0.0) as u8 as f32;
            let (rect, response) = ui.allocate_exact_size(vec2(ui.available_width(), tall), Sense::click());
            let paint = ui.painter();
            if response.hovered() {
                paint.rect(rect, 5.0, Color32::from_white_alpha(22), Stroke::NONE, StrokeKind::Inside);
                ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
            }
            let y = rect.top() + 13.0;
            paint.text(egui::pos2(rect.left() + 4.0, y), Align2::LEFT_CENTER, hours(near.minutes), FontId::proportional(14.0), QUIET);
            paint.text(egui::pos2(rect.left() + 56.0, y), Align2::LEFT_CENTER, &there.name, FontId::proportional(15.0), Color32::WHITE);
            let (text, shade) = if there.daily.is_none() { ("no data".into(), QUIET) } else if cm >= MIN_CM { (format!("{cm:.0} cm"), colour(cm).lerp_to_gamma(Color32::WHITE, 0.35)) } else { ("no snow".into(), QUIET) };
            paint.text(egui::pos2(rect.right() - 6.0, y), Align2::RIGHT_CENTER, text, FontId::proportional(14.0), shade);
            paint.galley(egui::pos2(rect.left() + 56.0, rect.top() + 23.0), small, QUIET);
            if response.clicked() {
                *act = Act::Go(i);
            }
        }
}

/// The card of a drive: the snow on the way, the stops in order, and long gaps without fuel.
fn drive_card(ctx: &egui::Context, trip: &Trip, planner: &Planner, service: &mut Service, listed: &mut Option<usize>, spots: &mut Spots, world: &World3d) -> Act {
    let mut act = Act::Stay;
    let mut retry = None;
    egui::Area::new("drive".into()).anchor(Align2::RIGHT_TOP, vec2(-EDGE, EDGE)).show(ctx, |ui| {
        paper().show(ui, |ui| {
            ui.set_width(CARD - 48.0);
            ui.horizontal(|ui| {
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Min), |ui| {
                    if ui.add(egui::Button::new(RichText::new("×").size(22.0)).frame(false)).on_hover_text("Close").clicked() {
                        act = Act::Close;
                    }
                    ui.with_layout(egui::Layout::top_down(egui::Align::Min), |ui| {
                        ui.heading(format!("{} to {}", planner.places[trip.from].name, planner.places[trip.to].name));
                    });
                });
            });
            let route = match service.sections.get(&(trip.key.clone(), "drive")) {
                Some(Section::Ready(route)) => route,
                Some(Section::Failed(problem)) => {
                    ui.label(RichText::new(problem).color(QUIET));
                    if ui.button("Try again").clicked() {
                        retry = Some("drive");
                    }
                    return;
                }
                _ => {
                    ui.label(RichText::new("Working out the road...").color(QUIET));
                    return;
                }
            };
            ui.label(RichText::new(format!("{} km · about {}", route["km"], hours(route["minutes"].as_u64().unwrap_or(0) as u32))).color(QUIET));
            let room = ctx.content_rect().height() - 170.0;
            egui::ScrollArea::vertical().id_salt(&trip.key).max_height(room).min_scrolled_height(room).show(ui, |ui| {
                ui.set_width(CARD - 64.0);
                let stops: Vec<Near> = route["stops"].as_array().into_iter().flatten().filter_map(|s| serde_json::from_value(s.clone()).ok()).collect();
                if stops.iter().any(|s| s.closed) {
                    gap(ui, "Part of this road is usually closed at this time of year, and there is no other way on this map.");
                }
                let on_way: Vec<(&Near, usize)> = stops.iter().filter_map(|s| planner.index.get(&s.id).map(|i| (s, *i)))
                    .filter(|(s, i)| planner.places[*i].kind != "junction" || !s.access.is_empty()).collect();
                let snowy = on_way.iter().filter(|(_, i)| planner.places[*i].total() >= MIN_CM).count();
                title(ui, if on_way.iter().all(|(_, i)| planner.places[*i].daily.is_none()) { "On the way (no forecast available)".into() }
                    else if snowy > 0 { format!("Snow at {snowy} of {} places on the way", on_way.len()) } else { "No snow due on the way".into() });
                place_rows(ui, &on_way, planner, &mut act);

                title(ui, "Fuel and stops on the way".into());
                match service.sections.get(&(trip.key.clone(), "drive_stops")) {
                    Some(Section::Ready(found)) => {
                        for long in found["fuel_gaps"].as_array().into_iter().flatten().filter_map(|g| g["text"].as_str()) {
                            gap(ui, long);
                        }
                        if found["fuel_gaps"].as_array().is_some_and(|g| g.is_empty()) {
                            ui.small(RichText::new("No stretch over 40 km without a pump on the map. Pumps can still be shut or dry.").color(QUIET));
                        }
                        let name = |g: Option<usize>| g.map_or("Everything", |g| GROUPS[g].0);
                        egui::ComboBox::from_id_salt("listed").selected_text(name(*listed)).width(230.0).show_ui(ui, |ui| {
                            for choice in [Some(1), Some(2), Some(3), Some(4), None] {
                                ui.selectable_value(listed, choice, name(choice));
                            }
                        });
                        let items: Vec<&Value> = found["stops"].as_array().into_iter().flatten()
                            .filter(|s| listed.is_none_or(|g| group("drive_stops", s["kind"].as_str().unwrap_or("")) == g)).collect();
                        if items.is_empty() {
                            ui.label(RichText::new("None on the map along this road.").color(QUIET));
                        }
                        spots.rows(ui, name(*listed), "drive_stops", &items, ROWS, world);
                        if notes(ui, found) {
                            retry = Some("drive_stops");
                        }
                    }
                    Some(Section::Failed(problem)) => {
                        ui.label(RichText::new(problem).color(QUIET));
                        if ui.button("Try again").clicked() {
                            retry = Some("drive_stops");
                        }
                    }
                    _ => looking(ui),
                }
                ui.add_space(6.0);
                ui.small(RichText::new("Drive times are estimates without snow or traffic. Check the road is open before you leave.").color(QUIET));
            });
        });
    });
    if let Some(section) = retry {
        service.retry(&trip.key, section);
    }
    act
}

/// A warning on a dark orange strip.
fn gap(ui: &mut egui::Ui, text: &str) {
    egui::Frame::new().fill(Color32::from_rgb(74, 50, 19)).corner_radius(6).inner_margin(9).show(ui, |ui| {
        ui.set_width(ui.available_width());
        ui.label(RichText::new(text).size(14.0));
    });
}

fn looking(ui: &mut egui::Ui) {
    ui.horizontal(|ui| {
        ui.spinner();
        ui.label(RichText::new("Looking... the first time can take a minute").color(QUIET));
    });
}

/// What the lookup itself wants to say: problems, its date and its credit. True if "Try again" was clicked.
fn notes(ui: &mut egui::Ui, reply: &Value) -> bool {
    for message in reply["messages"].as_array().into_iter().flatten().filter_map(|m| m.as_str()).filter(|m| !only_a_count(m)) {
        ui.small(RichText::new(message).color(QUIET));
    }
    let retry = reply["complete"] == false && ui.button("Try again").clicked();
    if let Some(date) = reply["fetched_at"].as_str() {
        ui.small(RichText::new(format!("Downloaded {}.", day_name(date))).color(QUIET));
    }
    if let Some(credit) = reply["credit"].as_str().filter(|c| !c.is_empty()) {
        ui.small(RichText::new(credit).italics().color(QUIET));
    }
    retry
}

/// The planner reports how many map squares it has loaded, which means nothing to people.
fn only_a_count(message: &str) -> bool {
    message.starts_with("Map data: ") && message.contains("squares")
}

/// The kinds of road stop, in the order they are listed.
const STOP_KINDS: [(&str, &str); 11] = [
    ("fuel", "Fuel pumps"), ("ev", "EV chargers"), ("hospital", "Hospitals"), ("clinic", "Clinics and doctors"), ("pharmacy", "Pharmacies"),
    ("police", "Police"), ("repair", "Tyre and vehicle repair"), ("atm", "ATMs"), ("food", "Food"), ("toilets", "Toilets"), ("parking", "Parking"),
];

/// One tab of a place's card: news, sights, hotels or stops.
fn extra(ui: &mut egui::Ui, place: &str, section: &'static str, service: &mut Service, spots: &mut Spots, world: &World3d) {
    let mut retry = false;
    match service.sections.get(&(place.to_string(), section)) {
        Some(Section::Ready(reply)) => {
            let list = ["articles", "things", "hotels", "stops"].iter().find_map(|k| reply[*k].as_array());
            let items: Vec<&Value> = list.into_iter().flatten().collect();
            if items.is_empty() && reply["complete"] != false {
                ui.label(RichText::new("Nothing found here.").color(QUIET));
            }
            match section {
                "news" => items.iter().take(ROWS).for_each(|item| story(ui, item)),
                "road_stops" => {
                    for (kind, name) in STOP_KINDS {
                        let these: Vec<&Value> = items.iter().copied().filter(|i| i["kind"] == kind).collect();
                        if !these.is_empty() {
                            title(ui, format!("{name} ({})", these.len()));
                            spots.rows(ui, kind, section, &these, 3, world);
                        }
                    }
                }
                _ => spots.rows(ui, section, section, &items, ROWS, world),
            }
            ui.add_space(4.0);
            retry = notes(ui, reply);
        }
        Some(Section::Failed(problem)) => {
            ui.label(RichText::new(if problem.contains("Not found") { "This planner version has no such list yet." } else { problem.as_str() }).color(QUIET));
            retry = ui.button("Try again").clicked();
        }
        _ => looking(ui),
    }
    if retry {
        service.retry(place, section);
    }
}

/// One headline, which opens the article.
fn story(ui: &mut egui::Ui, item: &Value) {
    let text = |key: &str| item[key].as_str().unwrap_or("");
    let headline = text("title");
    // The same rule as news.py: a viral clip of a road is not road news.
    let words = headline.to_lowercase();
    let clip = words.split(|c: char| !c.is_alphanumeric()).any(|w| ["viral", "video", "reel", "reels", "watch"].contains(&w));
    let urgent = item["topics"].as_array().into_iter().flatten().filter_map(|t| t.as_str()).find(|t| ["road", "landslide"].contains(t));
    if let Some(tag) = urgent.filter(|_| !clip) {
        ui.label(RichText::new(format!(" {tag} ")).size(12.5).background_color(Color32::from_rgb(91, 45, 42)));
    }
    if safe(text("link")) {
        ui.hyperlink_to(RichText::new(headline).size(15.0).color(LINK), text("link"));
    } else {
        ui.label(headline);
    }
    let area = if text("level") == "place" { String::new() } else { format!("{} news: {}", text("level"), text("area")) };
    let facts: Vec<String> = [day_name(text("date")), text("source").into(), area].into_iter().filter(|f| !f.is_empty()).collect();
    ui.small(RichText::new(facts.join(" · ")).color(QUIET));
    ui.add_space(5.0);
}
