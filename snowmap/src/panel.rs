//! Everything flat: dots, names, the left panel and the place card.
use crate::{
    data::{MIN_CM, Place, Planner, SECTIONS, Section, Service, hours},
    roads::{Leg, Looks, Ribbon, show_ahead},
    spots::{GROUPS, Spots},
    view::{Pose, Rig},
    world::World3d,
};
use bevy::prelude::*;
use bevy_egui::{EguiContexts, egui};
use egui::{Align2, Color32, FontId, RichText, Sense, Stroke, StrokeKind, vec2};

const BANDS: [(f32, Color32, &str); 4] = [
    (MIN_CM, Color32::from_rgb(154, 220, 255), "1-10 cm"),
    (10.0, Color32::from_rgb(47, 155, 255), "10-30 cm"),
    (30.0, Color32::from_rgb(88, 96, 255), "30-75 cm"),
    (75.0, Color32::from_rgb(200, 75, 255), "over 75 cm"),
];
pub const PAPER: Color32 = Color32::from_rgb(20, 25, 30);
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
    seen: f32,  // 0 when hidden behind a mountain
    label: f32, // fades names in and out
    clear: bool,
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
    /// For testing: a hotel, stop or sight to pick as soon as it is known.
    pub pick: Option<String>,
}

impl Shown {
    pub fn choose(&mut self, place: usize) {
        self.wanted = Some(place);
    }

    /// Escape: let go of the picked spot, then close the card. False if neither was open.
    pub fn back(&mut self) -> bool {
        if self.spots.unpick() {
            return true;
        }
        self.close = self.chosen.is_some();
        self.close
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
        p.y > 10.5 || p.y > world.ground(p)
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
    let half = world.half_size();

    if shown.dots.is_empty() {
        shown.limit = 12.0;
        shown.all_hours = true;
        shown.dots = planner
            .places
            .iter()
            .map(|p| {
                let at = world.at(p.lat, p.lon);
                Dot { at: at.with_y(world.ground(at)), seen: 0.0, label: 0.0, clear: true }
            })
            .collect();
    }
    if !shown.first_look {
        shown.first_look = true;
        if shown.wanted.is_none() && rig.tour.is_none() {
            // Stand over home and look towards the Himalaya.
            let home = shown.dots[planner.home].at;
            let focus = home + Vec3::new(62.0, 0.0, -78.0);
            rig.fly_to(Pose { focus: focus.with_y(world.ground(focus)), distance: 262.0, bearing: 0.45, pitch: 0.62 });
        }
    }

    // ---------- dots and names ----------
    let mut spots_here = std::mem::take(&mut shown.spots);
    if let Some(i) = shown.chosen {
        spots_here.update(&planner.places[i], &mut service, &world);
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
        if !useful || dot.at.x.abs() > half.x || dot.at.z.abs() > half.z {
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
    let small = spots_here.on_screen(camera, eye, &world, screen, dt);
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

    left_panel(&ctx, shown, &planner, rig, &mut spots_here.on);
    compass(&ctx, rig, shown.chosen.is_some());
    if let Some(chosen) = shown.chosen {
        let act = card(&ctx, chosen, &planner, &mut service, &mut shown.section, &mut spots_here, &world);
        spots_here.details(&ctx, aside(screen));
        match if std::mem::take(&mut shown.close) { Act::Close } else { act } {
            Act::Go(i) => shown.wanted = Some(i),
            Act::Close => {
                shown.chosen = None;
                spots_here.clear();
                service.open("");
                if let Some(looks) = &looks {
                    show_ahead(None, &planner, looks, &mut legs);
                }
            }
            Act::Stay => {}
        }
    }

    // Keep what is picked in the middle of the free part of the map.
    let centred = |at: Vec3, distance: f32, bearing: f32| {
        let right = Vec3::new(bearing.cos(), 0.0, bearing.sin());
        at + right * distance * 0.414 * 2.0 * (aside(screen) / screen.height())
    };
    if let Some(at) = spots_here.fly.take() {
        let (distance, bearing) = (8.0, rig.bearing());
        let focus = centred(at, distance, bearing);
        rig.fly_to(Pose { focus: focus.with_y(world.ground(focus)), distance, bearing, pitch: 0.8 });
    }

    // ---------- choosing a place ----------
    if let Some(i) = shown.wanted.take() {
        shown.chosen = Some(i);
        spots_here.clear();
        service.open(&planner.places[i].id);
        if let Some(looks) = &looks {
            show_ahead(Some(i), &planner, looks, &mut legs);
        }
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
    shown.spots = spots_here;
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

fn left_panel(ctx: &egui::Context, shown: &mut Shown, planner: &Planner, rig: &mut Rig, on: &mut [bool; 6]) {
    egui::Area::new("about".into()).fixed_pos((18.0, 18.0)).show(ctx, |ui| {
        paper().show(ui, |ui| {
            ui.set_width(264.0);
            let limit = shown.limit * 60.0;
            let count = planner.places.iter().filter(|p| p.total() >= MIN_CM && (shown.all_hours || p.minutes.is_some_and(|m| m as f32 <= limit))).count();
            ui.heading(format!("Snow at {count} places\nin the next {} days", planner.forecast_days));
            ui.add_space(4.0);
            let search = ui.add(egui::TextEdit::singleline(&mut shown.search).hint_text("Go to a place...").desired_width(f32::INFINITY).margin(egui::Margin::symmetric(10, 8)));
            let typed = shown.search.trim().to_lowercase();
            if !typed.is_empty() {
                let mut found: Vec<usize> = (0..planner.places.len()).filter(|i| planner.places[*i].name.to_lowercase().contains(&typed)).collect();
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
            egui::CollapsingHeader::new("What to show around a place").show(ui, |ui| {
                for ((name, colour, _), on) in GROUPS.iter().zip(on) {
                    ui.horizontal(|ui| {
                        ui.checkbox(on, "");
                        key(ui, *colour, PAPER, name);
                    });
                }
            });
            for warning in &planner.warnings {
                ui.colored_label(CLOSED, warning);
            }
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
            ui.horizontal(|ui| {
                ui.spacing_mut().item_spacing.x = 4.0;
                for (key, name) in [(None, "Snow and road")].into_iter().chain(SECTIONS.map(|(key, name)| (Some(key), name))) {
                    if ui.selectable_label(*tab == key, name).clicked() {
                        *tab = key;
                    }
                }
            });
            let room = ctx.content_rect().height() - 220.0;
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
    let mut rows = |ui: &mut egui::Ui, list: Vec<(&crate::data::Near, usize)>| {
        for (near, i) in list {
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
    };
    rows(ui, list);
    let around: Vec<_> = shown(false).take(6).collect();
    if !around.is_empty() {
        title(ui, "Other places nearby".into());
        rows(ui, around);
    }
    ui.add_space(6.0);
}

/// The planner reports how many map squares it has loaded, which means nothing to people.
fn only_a_count(message: &str) -> bool {
    message.starts_with("Map data: ") && message.contains("squares")
}

/// News, sights, hotels and stops all arrive as lists, so one routine shows them.
fn extra(ui: &mut egui::Ui, place: &str, section: &'static str, service: &mut Service, spots: &mut Spots, world: &World3d) {
    let text = |v: &serde_json::Value, keys: &[&str]| keys.iter().find_map(|k| v[*k].as_str().filter(|t| !t.is_empty())).unwrap_or("").to_string();
    let mut retry = false;
    match service.sections.get(&(place.to_string(), section)) {
        Some(Section::Ready(reply)) => {
            let list = ["articles", "things", "hotels", "stops"].iter().find_map(|k| reply[*k].as_array());
            let mut items: Vec<_> = list.into_iter().flatten().collect();
            if section == "road_stops" {
                items.sort_by_key(|i| !i["kind"].as_str().is_some_and(|k| k.contains("fuel"))); // pumps first
            }
            for message in reply["messages"].as_array().into_iter().flatten().filter_map(|m| m.as_str()) {
                if only_a_count(message) {
                    continue;
                }
                ui.small(RichText::new(message).color(QUIET));
            }
            if reply["complete"] == false {
                retry = ui.button("Try again").clicked();
            }
            if section != "news" {
                spots.rows(ui, section, &items, world);
                items.clear();
            }
            for item in items.into_iter().take(24) {
                ui.label(RichText::new(text(item, &["title"])).strong());
                let date = text(item, &["date"]);
                let mut facts = vec![
                    text(item, &["source"]),
                    if date.is_empty() { date } else { day_name(&date) },
                    text(item, &["description"]),
                ];
                facts.retain(|f| !f.is_empty());
                ui.small(RichText::new(facts.join(" · ")).color(QUIET));
                ui.add_space(3.0);
            }
            if list.is_none_or(|l| l.is_empty()) {
                ui.label(RichText::new("Nothing found here.").color(QUIET));
            }
            let credit = text(reply, &["credit"]);
            if !credit.is_empty() {
                ui.small(RichText::new(credit).italics().color(QUIET));
            }
        }
        Some(Section::Failed(problem)) => {
            ui.label(RichText::new(if problem.contains("Not found") { "This planner version has no such list yet." } else { problem.as_str() }).color(QUIET));
            retry = ui.button("Try again").clicked();
        }
        _ => {
            ui.horizontal(|ui| {
                ui.spinner();
                ui.label(RichText::new("Looking... the first time can take a minute").color(QUIET));
            });
        }
    }
    if retry {
        service.retry(place, section);
    }
}
