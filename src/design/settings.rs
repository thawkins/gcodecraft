//! How a person likes the Design page, kept between runs in `design.json` in the settings
//! folder.

use super::shortcut::Shortcut;
use super::units::Units;
use serde_json::{json, Value};
use std::collections::BTreeMap;
use std::path::PathBuf;

/// What the view shows besides the shapes, in the order in which it goes as the detail is
/// turned down.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Aid {
    Notes,
    /// The numbers along the plate.
    Labels,
    /// The size of what is selected.
    Sizes,
    /// Reference points, guide lines and the workplane.
    Guides,
    /// The axis arrows at the plate's corner.
    Axes,
    Grid,
}

/// How much the view shows.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Detail(u8);

impl Default for Detail {
    /// Everything.
    fn default() -> Self {
        Self(Self::MOST)
    }
}

impl Detail {
    /// With this much everything is shown; with 0 only the shapes on a bare plate.
    pub const MOST: u8 = 6;

    pub fn new(level: u8) -> Self {
        Self(level.min(Self::MOST))
    }

    pub fn level(self) -> u8 {
        self.0
    }

    pub fn shows(self, aid: Aid) -> bool {
        aid as u8 >= Self::MOST - self.0
    }

    /// What it leaves out, in words.
    pub fn label(self) -> String {
        const NAMES: [&str; Detail::MOST as usize] =
            ["notes", "numbers", "sizes", "guides", "axis arrows", "grid"];
        match usize::from(Self::MOST - self.0) {
            0 => "Everything is shown".into(),
            hidden => format!("Hidden: {}", NAMES[..hidden].join(", ")),
        }
    }
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct DesignSettings {
    /// Where they are saved; `None` keeps them in memory only (tests, check pictures).
    path: Option<PathBuf>,
    pub units: Units,
    /// Whether shapes move and turn along their own axes rather than the plate's.
    pub own_axes: bool,
    pub detail: Detail,
    /// The commands whose keys were changed, by name, with their keys now, if any.
    pub shortcuts: BTreeMap<String, Option<Shortcut>>,
    /// The names of the commands on the bar beside the menus.
    pub favourites: Vec<String>,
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
        Self {
            path,
            ..Self::from_json(&saved.unwrap_or_default())
        }
    }

    fn from_json(saved: &Value) -> Self {
        let units = |u: &Units| saved["units"] == u.key();
        let detail = saved["detail"].as_u64().map(|d| d.min(255) as u8);
        let shortcuts = saved["shortcuts"].as_object().into_iter().flatten();
        let favourites = saved["favourites"].as_array().into_iter().flatten();
        Self {
            path: None,
            units: Units::ALL.into_iter().find(units).unwrap_or_default(),
            own_axes: saved["own_axes"] == true,
            detail: detail.map_or_else(Detail::default, Detail::new),
            shortcuts: shortcuts
                .filter_map(|(name, keys)| {
                    let keys = match keys.as_str() {
                        Some(keys) => Some(keys.parse().ok()?),
                        None => None,
                    };
                    Some((name.clone(), keys))
                })
                .collect(),
            favourites: favourites
                .filter_map(|name| Some(name.as_str()?.to_owned()))
                .collect(),
        }
    }

    fn to_json(&self) -> Value {
        let keys = |keys: &Option<Shortcut>| keys.map(|k| k.to_string());
        let shortcuts = self.shortcuts.iter();
        let shortcuts: BTreeMap<_, _> = shortcuts.map(|(name, k)| (name, keys(k))).collect();
        json!({
            "units": self.units.key(),
            "own_axes": self.own_axes,
            "detail": self.detail.level(),
            "shortcuts": shortcuts,
            "favourites": self.favourites,
        })
    }

    /// Writes the settings to their file (nothing without one).
    pub fn save(&self) -> Result<(), String> {
        let Some(path) = &self.path else {
            return Ok(());
        };
        crate::fsutil::write_atomically(path, format!("{:#}", self.to_json()).as_bytes())
            .map_err(|e| format!("Could not save the Design settings: {e}"))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use eframe::egui::Key;

    #[test]
    fn test_settings_read_back_and_damage_keeps_the_defaults() {
        let settings = DesignSettings {
            path: None,
            units: Units::Fractions,
            own_axes: true,
            detail: Detail::new(2),
            shortcuts: BTreeMap::from([
                ("Hull".to_string(), Some(Shortcut::ctrl(Key::H))),
                ("Group".to_string(), None),
            ]),
            favourites: vec!["Box".into(), "Fillet".into()],
        };
        assert_eq!(DesignSettings::from_json(&settings.to_json()), settings);
        let damaged = json!({ "units": 3, "detail": "x", "shortcuts": { "Hull": "??" } });
        for wrong in [Value::Null, json!([1]), damaged] {
            assert_eq!(DesignSettings::from_json(&wrong), DesignSettings::default());
        }
    }

    #[test]
    fn test_aids_go_one_by_one_as_the_detail_is_turned_down() {
        let order = [
            Aid::Notes,
            Aid::Labels,
            Aid::Sizes,
            Aid::Guides,
            Aid::Axes,
            Aid::Grid,
        ];
        for hidden in 0..=order.len() {
            let detail = Detail::new(Detail::MOST - hidden as u8);
            let shown: Vec<Aid> = order.into_iter().filter(|a| detail.shows(*a)).collect();
            assert_eq!(shown, order[hidden..]);
        }
    }
}
