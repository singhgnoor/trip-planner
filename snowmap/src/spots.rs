//! Hotels, stops and sights of the open place: dots on the map, a pin on the picked one, and their rows in the card.
use crate::{
    data::Service,
    panel::{LINK, PAPER, QUIET, clear_view, outlined},
    world::World3d,
};
use bevy::prelude::*;
use bevy_egui::egui;
use egui::{Color32, FontId, RichText, Sense, Stroke, StrokeKind, vec2};
use serde_json::Value;
use std::collections::HashMap;

/// Name, colour, and whether it is shown at first.
pub const GROUPS: [(&str, Color32, bool); 6] = [
    ("Places to stay", Color32::from_rgb(255, 138, 209), true),
    ("Fuel and charging", Color32::from_rgb(255, 157, 46), true),
    ("Hospitals, police, repair", Color32::from_rgb(255, 90, 90), true),
    ("Food", Color32::from_rgb(183, 227, 90), false),
    ("ATMs, toilets, parking", Color32::from_rgb(201, 184, 255), false),
    ("Things to see", Color32::from_rgb(92, 225, 210), true),
];
/// What a card looks up that has a position: the section, and the name of its list in the planner's answer.
pub type Lists = &'static [(&'static str, &'static str)];
pub const AT_PLACE: Lists = &[("things", "things"), ("hotels", "hotels"), ("road_stops", "stops")];
pub const ON_DRIVE: Lists = &[("drive_stops", "stops")];
const HOTELS_ON_MAP: usize = 30; // until "Show all"; a big town has hundreds
pub const ROWS: usize = 24; // in the card, until "Show all"
const NAMES: usize = 30;
const NAMES_WITHIN: f32 = 16.0; // km from the eye

pub fn group(section: &str, kind: &str) -> usize {
    match (section, kind) {
        ("things", _) => 5,
        ("hotels", _) => 0,
        (_, "fuel" | "ev") => 1,
        (_, "hospital" | "clinic" | "pharmacy" | "police" | "repair") => 2,
        (_, "food") => 3,
        _ => 4,
    }
}

fn text<'a>(item: &'a Value, key: &str) -> &'a str {
    item[key].as_str().unwrap_or("")
}

fn kind_name(kind: &str) -> String {
    match kind {
        "fuel" => "Fuel pump".into(),
        "ev" => "EV charger".into(),
        "atm" => "ATM".into(),
        _ => {
            let plain = kind.replace('_', " ");
            let mut letters = plain.chars();
            letters.next().map_or(String::new(), |first| first.to_uppercase().chain(letters).collect())
        }
    }
}

fn distance(km: f64) -> String {
    if km < 1.0 { format!("{:.0} m away", (km * 100.0).round() * 10.0) } else if km < 10.0 { format!("{km:.1} km away") } else { format!("{km:.0} km away") }
}

/// Links to a hotel, stop or sight: its website, its phone, and where the facts come from.
fn links(ui: &mut egui::Ui, item: &Value) {
    let mut found = vec![];
    let phone = text(item, "phone").split(';').next().unwrap_or("").trim();
    if !phone.is_empty() {
        let digits: String = phone.chars().filter(|c| c.is_ascii_digit() || *c == '+').collect();
        found.push((phone, format!("tel:{digits}")));
    }
    found.push(("Website", text(item, "website").to_string()));
    for source in item["sources"].as_array().into_iter().flatten() {
        found.push((text(source, "name"), text(source, "link").to_string()));
    }
    found.retain(|(name, address)| !name.is_empty() && safe(address));
    if !found.is_empty() {
        ui.horizontal_wrapped(|ui| {
            ui.add_space(26.0);
            for (name, address) in found {
                ui.hyperlink_to(RichText::new(name).size(13.0).color(LINK), address);
            }
        });
    }
}

/// Only web pages and phone numbers may be opened. These addresses come from outside.
pub fn safe(address: &str) -> bool {
    ["https://", "http://", "tel:"].iter().any(|start| address.to_lowercase().starts_with(start))
}

/// One hotel, stop or sight.
#[derive(Clone)]
struct Spot {
    key: String,
    group: usize,
    title: String,
    named: bool,
    facts: String,
    page: String,
    lat: f64,
    lon: f64,
}

impl Spot {
    fn read(section: &str, item: &Value) -> Option<Self> {
        let (lat, lon) = (item["lat"].as_f64()?, item["lon"].as_f64()?);
        let (kind, name) = (text(item, "kind"), text(item, "name"));
        let facts = [
            kind_name(kind),
            item["distance_km"].as_f64().map_or(String::new(), distance),
            item["km"].as_f64().map_or(String::new(), |km| format!("km {km:.0} of the drive")),
            item["off_road_km"].as_f64().filter(|km| *km >= 0.2).map_or(String::new(), |km| format!("{km:.1} km off the road")),
            item["elevation_m"].as_f64().map_or(String::new(), |m| format!("{m:.0} m high")),
            text(item, "opening_hours").into(),
        ];
        Some(Self {
            key: format!("{section} {lat} {lon} {kind} {name}"),
            group: group(section, kind),
            title: if name.is_empty() { format!("{}, no name on the map", kind_name(kind)) } else { name.into() },
            named: !name.is_empty(),
            facts: facts.into_iter().filter(|f| !f.is_empty()).collect::<Vec<_>>().join(" · "),
            page: [text(item, "website"), text(item, "link")].into_iter().find(|a| safe(a)).unwrap_or("").into(),
            lat,
            lon,
        })
    }

    fn at(&self, world: &World3d) -> Vec3 {
        let at = world.at(self.lat, self.lon);
        at.with_y(world.ground(at))
    }
}

/// Some of the spots, nearest first, with the widest spacing that still gives enough of them.
fn spaced(spots: Vec<Spot>, enough: usize) -> Vec<Spot> {
    if spots.len() <= enough {
        return spots;
    }
    for gap in [1.0, 0.7, 0.5, 0.35, 0.25, 0.15, 0.1] {
        let mut kept: Vec<&Spot> = vec![];
        for spot in &spots {
            let near = |other: &&Spot| (spot.lat - other.lat).hypot((spot.lon - other.lon) * spot.lat.to_radians().cos()) * 111.0 < gap;
            if !kept.iter().any(near) {
                kept.push(spot);
            }
            if kept.len() == enough {
                return kept.into_iter().cloned().collect();
            }
        }
    }
    spots.into_iter().take(enough).collect()
}

struct Dot {
    spot: Spot,
    at: Vec3,
    seen: f32,  // 0 when hidden behind a mountain
    label: f32, // fades names in and out
    clear: bool,
}

/// A dot that is on the screen now: its number, where, and how far from the eye.
pub type OnScreen = (usize, egui::Pos2, f32);

#[derive(Default)]
pub struct Spots {
    dots: Vec<Dot>,
    /// The place the dots belong to, which lists had arrived, and whether all hotels are shown.
    made_for: Option<(String, Vec<bool>, bool)>,
    picked: Option<(Spot, Vec3)>,
    /// Set when a row was clicked: where the camera should go.
    pub fly: Option<Vec3>,
    /// Lists that "Show all" was pressed for.
    all: Vec<&'static str>,
    turn: usize,
}

impl Spots {
    /// Another place was opened, or the card was closed.
    pub fn clear(&mut self) {
        *self = Self::default();
    }

    /// Forget the picked spot. False if there was none.
    pub fn unpick(&mut self) -> bool {
        self.picked.take().is_some()
    }

    fn pick(&mut self, spot: Spot, world: &World3d) -> Vec3 {
        let at = spot.at(world);
        self.picked = Some((spot, at));
        at
    }

    /// For testing: pick the first spot whose name holds this text, once it has arrived.
    pub fn pick_named(&mut self, name: &str, world: &World3d) -> bool {
        let name = name.to_lowercase();
        let Some(spot) = self.dots.iter().map(|d| &d.spot).find(|s| s.title.to_lowercase().contains(&name)).cloned() else { return false };
        self.fly = Some(self.pick(spot, world));
        true
    }

    /// Look up everything around the open place or along the open drive, and make dots of what has arrived.
    pub fn update(&mut self, key: &str, lists: Lists, service: &mut Service, world: &World3d) {
        for (section, _) in lists {
            service.ask(key, section);
        }
        let arrived = lists.iter().map(|(section, _)| service.ready(key, section).is_some()).collect();
        let now = Some((key.to_string(), arrived, self.all.contains(&"hotels")));
        if self.made_for == now {
            return;
        }
        self.made_for = now;
        let mut old: HashMap<String, Dot> = self.dots.drain(..).map(|d| (d.spot.key.clone(), d)).collect();
        for &(section, list) in lists {
            let Some(items) = service.ready(key, section).and_then(|reply| reply[list].as_array()) else { continue };
            let mut spots: Vec<Spot> = items.iter().filter_map(|item| Spot::read(section, item)).collect();
            if section == "hotels" && !self.all.contains(&section) {
                spots = spaced(spots, HOTELS_ON_MAP);
            }
            self.dots.extend(spots.into_iter().map(|spot| {
                old.remove(&spot.key).unwrap_or_else(|| Dot { at: spot.at(world), spot, seen: 0.0, label: 0.0, clear: true })
            }));
        }
    }

    pub fn on_screen(&mut self, camera: &Camera, eye: &GlobalTransform, world: &World3d, screen: egui::Rect, on: &[bool; 6], dt: f32) -> Vec<OnScreen> {
        let position = eye.translation();
        self.turn += 1;
        let mut found = vec![];
        for (i, dot) in self.dots.iter_mut().enumerate() {
            let picked = self.picked.as_ref().is_some_and(|(spot, _)| spot.key == dot.spot.key);
            let point = camera.world_to_viewport(eye, dot.at).ok().map(|p| egui::pos2(p.x, p.y)).filter(|p| screen.expand(20.0).contains(*p));
            let Some(point) = point.filter(|_| on[dot.spot.group] && !picked) else {
                dot.seen = 0.0;
                continue;
            };
            if i % 8 == self.turn % 8 {
                dot.clear = clear_view(world, position, dot.at);
            }
            dot.seen += (if dot.clear { 1.0 } else { 0.0 } - dot.seen) * (1.0 - (-10.0 * dt).exp());
            if dot.seen > 0.03 {
                found.push((i, point, position.distance(dot.at)));
            }
        }
        found.sort_by(|a, b| b.2.total_cmp(&a.2)); // the nearest on top
        found
    }

    pub fn near(found: &[OnScreen], at: egui::Pos2) -> Option<usize> {
        found.iter().map(|s| (s.0, s.1.distance(at) - radius(s.2))).filter(|s| s.1 < 5.0).min_by(|a, b| a.1.total_cmp(&b.1)).map(|s| s.0)
    }

    /// A dot on the map was clicked.
    pub fn pick_dot(&mut self, i: usize, world: &World3d) {
        let spot = self.dots[i].spot.clone();
        self.pick(spot, world);
    }

    pub fn draw_dots(&self, painter: &egui::Painter, found: &[OnScreen]) {
        for (i, point, away) in found {
            let dot = &self.dots[*i];
            let ring = Stroke::new(1.5, Color32::from_rgb(10, 20, 32).gamma_multiply(dot.seen));
            painter.circle(*point, radius(*away), GROUPS[dot.spot.group].1.gamma_multiply(dot.seen), ring);
        }
    }

    /// Names of dots close to the eye, where there is room.
    pub fn draw_names(&mut self, painter: &egui::Painter, found: &[OnScreen], hovered: Option<usize>, taken: &mut Vec<egui::Rect>, dt: f32) {
        let mut names = 0;
        for (i, point, away) in found.iter().rev() {
            let dot = &mut self.dots[*i];
            let important = hovered == Some(*i);
            let mut place = None;
            if important || (dot.spot.named && names < NAMES && *away < NAMES_WITHIN) {
                let name = painter.layout_no_wrap(dot.spot.title.clone(), FontId::proportional(12.5), Color32::WHITE);
                let (size, gap) = (name.size(), radius(*away) + 4.0);
                place = [vec2(gap, -size.y / 2.0), vec2(-gap - size.x, -size.y / 2.0)]
                    .map(|o| egui::Rect::from_min_size(*point + o, size))
                    .into_iter()
                    .find(|r| important || !taken.iter().any(|t| t.intersects(*r)))
                    .map(|r| (r, name));
            }
            dot.label += (if place.is_some() { 1.0 } else { 0.0 } - dot.label) * (1.0 - (-12.0 * dt).exp());
            if let Some((rect, name)) = place {
                names += 1;
                taken.push(rect);
                outlined(painter, rect.min, name, if important { 1.0 } else { dot.label * dot.seen });
            }
        }
    }

    /// Where the pin and its name are, so other names keep clear of them.
    pub fn pin(&self, painter: &egui::Painter, camera: &Camera, eye: &GlobalTransform) -> Option<Pin> {
        let (spot, at) = self.picked.as_ref()?;
        let tip = camera.world_to_viewport(eye, *at).ok()?;
        let tip = egui::pos2(tip.x, tip.y);
        let title = if spot.named { spot.title.clone() } else { spot.title.split(',').next().unwrap_or("").into() };
        let name = painter.layout_no_wrap(title, FontId::proportional(16.0), Color32::WHITE);
        Some(Pin { tip, colour: GROUPS[spot.group].1, name })
    }

    /// The box with what is known about the picked spot, in the middle of the free part of the map.
    pub fn details(&mut self, ctx: &egui::Context, shift: f32) {
        let Some((spot, _)) = &self.picked else { return };
        let mut close = false;
        egui::Area::new("spot".into()).anchor(egui::Align2::CENTER_BOTTOM, vec2(-shift, -34.0)).show(ctx, |ui| {
            egui::Frame::new().fill(PAPER).corner_radius(10).inner_margin(14).show(ui, |ui| {
                ui.set_width(290.0);
                ui.horizontal_top(|ui| {
                    ui.vertical(|ui| {
                        ui.set_width(254.0);
                        ui.label(RichText::new(&spot.title).strong());
                        ui.small(RichText::new(&spot.facts).color(QUIET));
                        if !spot.page.is_empty() {
                            ui.hyperlink_to(RichText::new("Open its page").size(13.0).color(LINK), &spot.page);
                        }
                    });
                    close = ui.add(egui::Button::new(RichText::new("×").size(20.0)).frame(false)).on_hover_text("Close").clicked();
                });
            });
        });
        if close {
            self.picked = None;
        }
    }

    /// The rows of one list, which has a name of its own so that "Show all" knows it. Clicking a row shows it on the map.
    pub fn rows(&mut self, ui: &mut egui::Ui, list: &'static str, section: &str, items: &[&Value], first: usize, world: &World3d) {
        let all = self.all.contains(&list);
        if list == "hotels" && !all && items.len() > HOTELS_ON_MAP {
            ui.small(RichText::new(format!("The map shows {HOTELS_ON_MAP} of {}, spread out. Show all is below the list.", items.len())).color(QUIET));
        }
        for item in items.iter().take(if all { usize::MAX } else { first }) {
            let Some(spot) = Spot::read(section, item) else { continue };
            let picked = self.picked.as_ref().is_some_and(|(p, _)| p.key == spot.key);
            let wide = ui.available_width();
            let name = ui.painter().layout(spot.title.clone(), FontId::proportional(15.0), Color32::WHITE, wide - 32.0);
            let facts = ui.painter().layout(spot.facts.clone(), FontId::proportional(12.5), QUIET, wide - 32.0);
            let (rect, response) = ui.allocate_exact_size(vec2(wide, name.size().y + facts.size().y + 8.0), Sense::click());
            if ui.is_rect_visible(rect) {
                let paint = ui.painter();
                let back = if picked { Color32::from_rgb(44, 95, 138) } else if response.hovered() { Color32::from_white_alpha(22) } else { Color32::TRANSPARENT };
                paint.rect(rect, 5.0, back, Stroke::NONE, StrokeKind::Inside);
                teardrop(paint, rect.left_top() + vec2(12.0, 22.0), 5.0, if picked { Color32::WHITE } else { GROUPS[spot.group].1 });
                let below = name.size().y;
                paint.galley(rect.left_top() + vec2(26.0, 3.0), name, Color32::WHITE);
                paint.galley(rect.left_top() + vec2(26.0, 4.0 + below), facts, QUIET);
            }
            let response = response.on_hover_text("Show on the map");
            if response.hovered() {
                ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
            }
            if response.clicked() {
                self.fly = Some(self.pick(spot, world));
            }
            let about = text(item, "description");
            if !about.is_empty() {
                ui.small(RichText::new(about).color(QUIET));
            }
            if let Some(freezes) = item["freezes"]["text"].as_str() {
                ui.small(format!("Freezes: {freezes} ({})", text(&item["freezes"], "source")));
            }
            links(ui, item);
        }
        if !all && items.len() > first && ui.button(format!("Show all {}", items.len())).clicked() {
            self.all.push(list);
        }
    }
}

fn radius(away: f32) -> f32 {
    (6.8 - away * 0.066).clamp(2.5, 6.5)
}

/// A map pin that points down at `tip`.
fn teardrop(painter: &egui::Painter, tip: egui::Pos2, size: f32, colour: Color32) {
    let middle = tip - vec2(0.0, size * 2.3);
    painter.add(egui::Shape::convex_polygon(vec![tip, middle + vec2(-size * 0.9, size * 0.43), middle + vec2(size * 0.9, size * 0.43)], colour, Stroke::NONE));
    painter.circle_filled(middle, size, colour);
    painter.circle_filled(middle, size * 0.38, PAPER);
}

pub struct Pin {
    tip: egui::Pos2,
    colour: Color32,
    name: std::sync::Arc<egui::Galley>,
}

impl Pin {
    fn name_at(&self) -> egui::Rect {
        egui::Rect::from_min_size(self.tip + vec2(17.0, -36.0), self.name.size())
    }

    pub fn covers(&self) -> [egui::Rect; 2] {
        [self.name_at(), egui::Rect::from_min_max(self.tip - vec2(14.0, 42.0), self.tip + vec2(14.0, 0.0))]
    }

    pub fn draw(self, painter: &egui::Painter) {
        teardrop(painter, self.tip + vec2(0.0, 4.0), 15.0, Color32::from_rgb(10, 20, 32));
        teardrop(painter, self.tip + vec2(0.0, 2.0), 13.8, Color32::WHITE);
        teardrop(painter, self.tip - vec2(0.0, 1.5), 11.8, self.colour);
        painter.circle_filled(self.tip - vec2(0.0, 1.5 + 11.8 * 2.3), 4.5, Color32::WHITE);
        let at = self.name_at().min;
        outlined(painter, at, self.name, 1.0);
    }
}
