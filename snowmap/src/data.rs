//! Talks to the planner's local service, which holds the weather, roads and places.
//! Everything runs on background threads, so the map never waits for it.
use bevy::prelude::*;
use serde::Deserialize;
use std::{
    collections::HashMap,
    io::{Read, Write},
    net::{SocketAddr, TcpStream},
    path::{Path, PathBuf},
    process::{Child, Command, Stdio},
    sync::{Arc, Mutex, mpsc},
    time::{Duration, Instant},
};

pub const MIN_CM: f32 = 1.0; // less snow than this is not worth a trip

#[derive(Deserialize, Clone)]
pub struct Day {
    pub date: String,
    pub snow: Option<f32>,
    pub high: Option<f32>,
    pub low: Option<f32>,
    pub code: Option<f32>,
    pub chance: Option<f32>,
}

#[derive(Deserialize, Clone)]
pub struct Near {
    pub id: String,
    pub minutes: u32,
    #[serde(default)]
    pub ahead: bool,
    pub access: String,
    pub closed: bool,
}

#[derive(Deserialize, Clone)]
pub struct Place {
    pub id: String,
    pub name: String,
    pub state: String,
    pub lat: f64,
    pub lon: f64,
    pub elevation_m: f32,
    #[serde(rename = "type")]
    pub kind: String,
    pub minutes: Option<u32>,
    pub closed: bool,
    pub access: String,
    pub daily: Option<Vec<Day>>,
    pub nearby: Vec<Near>,
}

impl Place {
    /// Snow over the whole forecast, counting only days that matter.
    pub fn total(&self) -> f32 {
        self.days().filter_map(|d| d.snow).filter(|cm| *cm >= MIN_CM).sum()
    }
    /// Snow due today and tomorrow, which is what the clouds show.
    pub fn soon(&self) -> f32 {
        self.days().take(2).filter_map(|d| d.snow).sum()
    }
    pub fn snowiest(&self) -> Option<&Day> {
        self.days().max_by(|a, b| a.snow.unwrap_or(0.0).total_cmp(&b.snow.unwrap_or(0.0)))
    }
    fn days(&self) -> impl Iterator<Item = &Day> {
        self.daily.iter().flatten()
    }
}

#[derive(Deserialize)]
pub struct Road {
    pub key: String,
    pub line: Vec<[f64; 2]>,
    pub closed: bool,
}

#[derive(Deserialize)]
struct Reply {
    home: String,
    forecast_days: u32,
    warnings: Vec<String>,
    places: Vec<Place>,
    roads: Vec<Road>,
}

/// The planner's answer, ready for the map.
#[derive(Resource)]
pub struct Planner {
    pub places: Vec<Place>,
    pub index: HashMap<String, usize>,
    pub roads: Vec<Road>,
    pub home: usize,
    pub forecast_days: u32,
    pub warnings: Vec<String>,
}

/// The card's tabs after the first, as the planner names them and as people read them.
pub const SECTIONS: [(&str, &str); 4] = [("news", "News"), ("things", "To do"), ("hotels", "Stay"), ("road_stops", "Stops")];

pub enum Section {
    Loading,
    Ready(serde_json::Value),
    Failed(String),
}

/// The answer is None if the lookup was dropped because the card had closed.
type Extra = (String, &'static str, Option<Result<serde_json::Value, String>>);

#[derive(Resource)]
pub struct Service {
    port: u16,
    send_main: mpsc::Sender<Result<Planner, String>>,
    main: Mutex<mpsc::Receiver<Result<Planner, String>>>,
    /// A new home town was chosen, and its drive times are on their way.
    pub loading: bool,
    extras: Mutex<mpsc::Receiver<Extra>>,
    send_extra: mpsc::Sender<Extra>,
    /// What has been asked for so far: (place, section). For a drive, the place is "from>to".
    pub sections: HashMap<(String, &'static str), Section>,
    pub problem: Option<String>,
    /// The places and drives whose cards are open. Lookups for any others stop.
    open: Arc<Mutex<Vec<String>>>,
}

/// The service this app started, if it was not already running. Stopped when the app closes.
static STARTED: Mutex<Option<Child>> = Mutex::new(None);

pub fn stop_service() {
    if let Some(mut child) = STARTED.lock().unwrap().take() {
        let _ = child.kill();
    }
}

fn get(port: u16, path: &str, patience: Duration) -> Result<Vec<u8>, String> {
    let address = SocketAddr::from(([127, 0, 0, 1], port));
    let mut stream = TcpStream::connect_timeout(&address, Duration::from_secs(2)).map_err(|e| e.to_string())?;
    stream.set_read_timeout(Some(patience)).map_err(|e| e.to_string())?;
    write!(stream, "GET {path} HTTP/1.1\r\nHost: 127.0.0.1:{port}\r\nConnection: close\r\n\r\n").map_err(|e| e.to_string())?;
    let mut reply = Vec::new();
    stream.read_to_end(&mut reply).map_err(|e| e.to_string())?;
    let split = reply.windows(4).position(|w| w == b"\r\n\r\n").ok_or("The planner sent an odd reply")?;
    let head = String::from_utf8_lossy(&reply[..split]).into_owned();
    let body = reply.split_off(split + 4);
    if head.split_whitespace().nth(1) == Some("200") {
        return Ok(body);
    }
    let text = String::from_utf8_lossy(&body).into_owned();
    let plain = serde_json::from_str::<serde_json::Value>(&text).ok().and_then(|v| Some(v["message"].as_str()?.to_string()));
    Err(plain.unwrap_or(text))
}

/// The project folder: the nearest one above that holds the planner.
pub fn project() -> PathBuf {
    let exe = std::env::current_exe().unwrap_or_default();
    exe.ancestors()
        .find(|f| f.join("places/locations.jsonl").exists())
        .unwrap_or(Path::new("."))
        .to_path_buf()
}

fn start_service(port: u16) -> Result<(), String> {
    let root = project();
    let script = ["planner/server.py", "weather/server.py"].iter().map(|s| root.join(s)).find(|p| p.exists());
    let script = script.ok_or("Could not find the planner's Python files")?;
    // The release brings its own Python; a copy of the repository has one in .venv.
    let own = ["python/python.exe", ".venv/Scripts/python.exe"].iter().map(|p| root.join(p)).find(|p| p.exists());
    let mut command = Command::new(own.unwrap_or("python".into()));
    command.arg("-u").arg(&script).current_dir(&root).stdout(Stdio::null()).stderr(Stdio::null());
    if port != 8000 {
        command.arg("--port").arg(port.to_string());
    }
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        command.creation_flags(0x0800_0000); // no black console window
    }
    let child = command.spawn().map_err(|e| format!("Could not start the planner: {e}"))?;
    *STARTED.lock().unwrap() = Some(child);
    Ok(())
}

fn load(port: u16, mut home: String) -> Result<Planner, String> {
    let began = Instant::now();
    let mut started = false;
    let body = loop {
        let path = if home.is_empty() { "/api/map".into() } else { format!("/api/map?home={home}") };
        match get(port, &path, Duration::from_secs(90)) {
            Ok(body) => break body,
            Err(e) if !home.is_empty() && e.contains("home town") => home.clear(), // no longer in the list
            Err(_) if !started => {
                start_service(port)?;
                started = true;
            }
            Err(e) if began.elapsed() > Duration::from_secs(90) => return Err(format!("The planner did not answer: {e}")),
            Err(_) => std::thread::sleep(Duration::from_millis(300)),
        }
    };
    let reply: Reply = serde_json::from_slice(&body).map_err(|e| format!("The planner's data could not be read: {e}"))?;
    let index: HashMap<_, _> = reply.places.iter().enumerate().map(|(i, p)| (p.id.clone(), i)).collect();
    let home = *index.get(&reply.home).ok_or("The home town is not in the list of places")?;
    Ok(Planner { places: reply.places, index, roads: reply.roads, home, forecast_days: reply.forecast_days, warnings: reply.warnings })
}

/// One question about a place. None means the planner is still working on it.
fn look_up(port: u16, place: &str, section: &str) -> Result<Option<serde_json::Value>, String> {
    let path = match (section, place.split_once('>')) {
        ("drive", Some((from, to))) => format!("/api/drive?from={from}&to={to}"),
        ("drive_stops", Some((from, to))) => format!("/api/drive/stops?from={from}&to={to}"),
        _ => format!("/api/place/{section}?id={place}"),
    };
    let body = get(port, &path, Duration::from_secs(30))?;
    let mut reply: serde_json::Value = serde_json::from_slice(&body).map_err(|e| e.to_string())?;
    match reply["state"].as_str() {
        Some("working") => Ok(None),
        Some("failed") => Err(reply["message"].as_str().unwrap_or("The lookup failed").to_string()),
        Some(_) => Ok(Some(reply["data"].take())),
        None => Ok(Some(reply)), // quick questions are answered at once
    }
}

impl Service {
    pub fn connect(port: u16, home: &str) -> Self {
        let (send_main, main) = mpsc::channel();
        let (send_extra, extras) = mpsc::channel();
        let mut service = Self {
            port, send_main, main: Mutex::new(main), loading: false, extras: Mutex::new(extras), send_extra,
            sections: HashMap::new(), problem: None, open: default(),
        };
        service.load(home);
        service
    }

    /// Fetch all places, with drive times from this home town.
    pub fn load(&mut self, home: &str) {
        self.loading = true;
        let (port, home, send) = (self.port, home.to_string(), self.send_main.clone());
        std::thread::spawn(move || send.send(load(port, home)));
    }

    /// Ask for one part of a place's card, unless it is already here or on its way.
    pub fn ask(&mut self, place: &str, section: &'static str) {
        let key = (place.to_string(), section);
        if self.sections.contains_key(&key) {
            return;
        }
        self.sections.insert(key, Section::Loading);
        let (port, place, send, open) = (self.port, place.to_string(), self.send_extra.clone(), self.open.clone());
        std::thread::spawn(move || {
            let answer = loop {
                if !open.lock().unwrap().contains(&place) {
                    break None;
                }
                match look_up(port, &place, section) {
                    Ok(None) => std::thread::sleep(Duration::from_secs(1)), // still working
                    Ok(Some(value)) => break Some(Ok(value)),
                    Err(problem) => break Some(Err(problem)),
                }
            };
            let _ = send.send((place, section, answer));
        });
    }

    /// The cards now show these places and drives.
    pub fn open(&mut self, keys: Vec<String>) {
        *self.open.lock().unwrap() = keys;
    }

    /// An answer, if it has arrived.
    pub fn ready(&self, place: &str, section: &'static str) -> Option<&serde_json::Value> {
        match self.sections.get(&(place.to_string(), section)) {
            Some(Section::Ready(reply)) => Some(reply),
            _ => None,
        }
    }

    pub fn retry(&mut self, place: &str, section: &'static str) {
        self.sections.remove(&(place.to_string(), section));
        self.ask(place, section);
    }
}

pub fn receive(mut commands: Commands, mut service: ResMut<Service>) {
    let answer = service.main.lock().unwrap().try_recv();
    service.loading &= answer.is_err();
    match answer {
        Ok(Ok(planner)) => {
            service.problem = None;
            commands.insert_resource(planner);
        }
        Ok(Err(problem)) => service.problem = Some(problem),
        Err(_) => {}
    }
    let extras: Vec<Extra> = service.extras.lock().unwrap().try_iter().collect();
    for (place, section, answer) in extras {
        let key = (place, section);
        match answer {
            Some(Ok(value)) => service.sections.insert(key, Section::Ready(value)),
            Some(Err(problem)) => service.sections.insert(key, Section::Failed(problem)),
            None => service.sections.remove(&key),
        };
    }
}

pub fn hours(minutes: u32) -> String {
    format!("{}h{:02}", minutes / 60, minutes % 60)
}
