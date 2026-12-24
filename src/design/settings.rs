//! How a person likes the Design page, kept between runs in `design.json` in the settings
//! folder.

use super::units::Units;
use serde_json::{json, Value};
use std::path::PathBuf;

#[derive(Clone, Debug, Default, PartialEq)]
pub struct DesignSettings {
    /// Where they are saved; `None` keeps them in memory only (tests, check pictures).
    path: Option<PathBuf>,
    pub units: Units,
    /// Whether shapes move and turn along their own axes rather than the plate's.
    pub own_axes: bool,
}

impl DesignSettings {
    /// Where this user's settings live, if a settings folder can be found.
    pub fn default_path() -> Option<PathBuf> {
        Some(crate::fsutil::settings_dir()?.join("design.json"))
    }

    /// Reads the settings; what is missing or damaged keeps its default. With no path,
    /// nothing is ever read or written.
    pub fn load(path: Option<PathBuf>) -> Self {
        let text = path
            .as_deref()
            .and_then(|p| std::fs::read_to_string(p).ok());
        let saved = text.and_then(|t| serde_json::from_str::<Value>(&t).ok());
        let saved = saved.unwrap_or_default();
        let units = |u: &Units| saved["units"] == u.key();
        Self {
            path,
            units: Units::ALL.into_iter().find(units).unwrap_or_default(),
            own_axes: saved["own_axes"] == true,
        }
    }

    /// Writes the settings to their file (nothing without one).
    pub fn save(&self) -> Result<(), String> {
        let Some(path) = &self.path else {
            return Ok(());
        };
        let saved = json!({ "units": self.units.key(), "own_axes": self.own_axes });
        crate::fsutil::write_atomically(path, format!("{saved:#}").as_bytes())
            .map_err(|e| format!("Could not save the Design settings: {e}"))
    }
}
