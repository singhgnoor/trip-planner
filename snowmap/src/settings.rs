//! What the user chose, kept in snowmap/settings.json from one start to the next.
use crate::{data::project, spots::GROUPS};
use bevy::prelude::*;
use serde::{Deserialize, Serialize};

#[derive(Resource, Serialize, Deserialize, Clone, PartialEq)]
#[serde(default)]
pub struct Settings {
    /// Id of the home town. Empty means the one in weather/config.json.
    pub home: String,
    pub clouds: bool,
    /// Which groups of dots are shown, in the order of `GROUPS`.
    pub groups: [bool; 6],
}

impl Default for Settings {
    fn default() -> Self {
        Self { home: String::new(), clouds: true, groups: GROUPS.map(|g| g.2) }
    }
}

fn file() -> std::path::PathBuf {
    project().join("snowmap/settings.json")
}

impl Settings {
    /// The saved choices, or the usual ones if there are none or they cannot be read.
    pub fn load() -> Self {
        std::fs::read_to_string(file()).ok().and_then(|text| serde_json::from_str(&text).ok()).unwrap_or_default()
    }

    pub fn save(&self) {
        let text = serde_json::to_string_pretty(self).unwrap_or_default();
        if let Err(problem) = std::fs::write(file(), text) {
            warn!("The settings could not be saved: {problem}");
        }
    }
}
