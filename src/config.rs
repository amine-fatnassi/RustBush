//! Settings, kept as readable JSON in %LOCALAPPDATA%\RustBush\config.json. Both windows write, the tray process reads.
use crate::league::{data_dir, Build};
use serde_json::{json, Value};
use std::{collections::BTreeMap, fs, path::PathBuf, time::SystemTime};

#[derive(Clone, PartialEq)]
pub struct Config {
    pub region: String,
    pub riot_id: String, // name#tag
    pub rank: Value,     // last seen in the real client
    pub theme: String,
    pub auto_runes: bool,
    pub auto_items: bool,
    pub auto_spells: bool,
    pub flash_on_d: bool,
    pub open_select: bool,
    pub open_end: bool,
    pub side_at: Value, // [x, y] once the side window has been moved
    pub hold: bool,
    pub hotkey: String,
    pub page_key: String,
    pub builds: BTreeMap<u32, Vec<Build>>,
    base: Value, // as last read or written, to tell our changes from the other window's
}

fn path() -> PathBuf {
    data_dir().join("config.json")
}
fn read() -> Value {
    fs::read_to_string(path()).ok().and_then(|t| serde_json::from_str(&t).ok()).unwrap_or(json!({}))
}
pub fn changed_at() -> Option<SystemTime> {
    fs::metadata(path()).and_then(|m| m.modified()).ok()
}

impl Config {
    pub fn load() -> Self {
        Self::from(&read())
    }

    fn from(v: &Value) -> Self {
        let on = |k: &str, d: bool| v[k].as_bool().unwrap_or(d);
        let s = |k: &str, d: &str| v[k].as_str().unwrap_or(d).to_string();
        let mut c = Self {
            region: s("region", ""),
            riot_id: s("riot_id", ""),
            rank: v["rank"].clone(),
            theme: s("theme", "ember"),
            auto_runes: on("auto_runes", true),
            auto_items: on("auto_items", true),
            auto_spells: on("auto_spells", false),
            flash_on_d: on("flash_on_d", false),
            open_select: on("open_select", true),
            open_end: on("open_end", true),
            side_at: v["side_at"].clone(),
            hold: on("hold", false),
            hotkey: s("hotkey", "Ctrl+X"),
            page_key: s("page_key", "Ctrl+T"),
            builds: v["builds"].as_object().into_iter().flatten()
                .filter_map(|(k, b)| Some((k.parse().ok()?, b.as_array()?.iter().map(Build::parse).collect()))).collect(),
            base: Value::Null,
        };
        c.base = c.json();
        c
    }

    fn json(&self) -> Value {
        let builds: BTreeMap<_, _> = self.builds.iter().map(|(k, b)| (k.to_string(), b.iter().map(Build::to_json).collect::<Vec<_>>())).collect();
        json!({
            "region": self.region, "riot_id": self.riot_id, "rank": self.rank, "theme": self.theme, "auto_runes": self.auto_runes,
            "auto_items": self.auto_items, "auto_spells": self.auto_spells, "flash_on_d": self.flash_on_d, "open_select": self.open_select,
            "open_end": self.open_end, "side_at": self.side_at,
            "hold": self.hold, "hotkey": self.hotkey, "page_key": self.page_key, "builds": builds})
    }

    /// Writes only what changed here, so the main and side windows can't undo each other's settings.
    pub fn save(&mut self) -> Result<(), String> {
        let merged = merge(&self.base, self.json(), read());
        // Write beside, then swap: a crash can't leave half a file and lose the user's playstyles.
        let tmp = path().with_extension(format!("{}.tmp", std::process::id()));
        fs::write(&tmp, serde_json::to_string_pretty(&merged).unwrap()).and_then(|_| fs::rename(&tmp, path())).map_err(|e| format!("Couldn't save settings: {e}"))?;
        *self = Self::from(&merged);
        Ok(())
    }
}

fn merge(base: &Value, mine: Value, mut disk: Value) -> Value {
    if !disk.is_object() {
        disk = json!({});
    }
    for (k, v) in mine.as_object().into_iter().flatten() {
        if disk[k].is_null() || base[k] != *v {
            disk[k] = v.clone();
        }
    }
    disk
}

#[derive(Clone, PartialEq, Debug, Default)]
pub struct Hotkey {
    pub vk: u32,
    pub ctrl: bool,
    pub alt: bool,
    pub shift: bool,
}

const NAMED: [(&str, u32); 16] = [
    ("Tab", 9), ("Space", 32), ("PageUp", 33), ("PageDown", 34), ("End", 35), ("Home", 36), ("Left", 37), ("Up", 38),
    ("Right", 39), ("Down", 40), ("Insert", 45), ("Delete", 46), ("Backspace", 8), ("Tilde", 192), ("Minus", 189), ("Equals", 187),
];

impl Hotkey {
    pub fn parse(text: &str) -> Option<Self> {
        let mut k = Hotkey::default();
        for part in text.split('+') {
            match part.trim().to_ascii_lowercase().as_str() {
                "ctrl" => k.ctrl = true,
                "alt" => k.alt = true,
                "shift" => k.shift = true,
                p if p.len() == 1 && p.as_bytes()[0].is_ascii_alphanumeric() => k.vk = p.to_ascii_uppercase().as_bytes()[0] as u32,
                p => {
                    k.vk = NAMED.iter().find(|n| n.0.eq_ignore_ascii_case(p)).map(|n| n.1)
                        .or_else(|| p.strip_prefix('f')?.parse::<u32>().ok().filter(|n| (1..=24).contains(n)).map(|n| 111 + n))?
                }
            }
        }
        (k.vk != 0).then_some(k)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn two_windows_keep_each_others_changes() {
        let base = json!({"theme": "ember", "auto_runes": true});
        let disk = json!({"theme": "tide", "auto_runes": true, "kept": 1}); // the other window chose a theme
        assert_eq!(merge(&base, json!({"theme": "ember", "auto_runes": false}), disk), json!({"theme": "tide", "auto_runes": false, "kept": 1}));
    }

    #[test]
    fn hotkeys_parse() {
        assert_eq!(Hotkey::parse("Ctrl+Z"), Some(Hotkey { vk: 90, ctrl: true, ..Default::default() }));
        assert_eq!(Hotkey::parse("alt+shift+F5"), Some(Hotkey { vk: 116, alt: true, shift: true, ctrl: false }));
        assert_eq!(Hotkey::parse("Tab").unwrap().vk, 9);
        for bad in ["", "Ctrl", "F99", "Ctrl+banana"] {
            assert_eq!(Hotkey::parse(bad), None, "{bad}");
        }
    }
}
