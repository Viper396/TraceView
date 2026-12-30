use serde_json::{Value, json};
use std::{fs, io, path::PathBuf};
#[derive(Clone, Debug, PartialEq)]
pub struct Appearance {
    pub light: bool,
    pub motion: bool,
    pub opacity: u8,
    pub colors: [[Option<[u8; 3]>; 6]; 2],
}
impl Default for Appearance {
    fn default() -> Self {
        Self {
            light: false,
            motion: true,
            opacity: 100,
            colors: [[None; 6]; 2],
        }
    }
}
impl Appearance {
    fn path() -> io::Result<PathBuf> {
        let root = std::env::var_os("LOCALAPPDATA")
            .or_else(|| std::env::var_os("XDG_CONFIG_HOME"))
            .map(PathBuf::from)
            .or_else(|| std::env::var_os("HOME").map(|v| PathBuf::from(v).join(".config")))
            .ok_or_else(|| io::Error::other("Missing user settings directory"))?;
        Ok(root.join("TraceView").join("appearance.json"))
    }
    fn decode(value: Value) -> Self {
        Self {
            light: value["light"].as_bool().unwrap_or(false),
            motion: value["motion"].as_bool().unwrap_or(true),
            opacity: value["opacity"].as_u64().unwrap_or(100).clamp(75, 100) as u8,
            colors: serde_json::from_value(value["colors"].clone()).unwrap_or_default(),
        }
    }
    fn encode(&self) -> Value {
        json!({"light":self.light,"opacity":self.opacity,"motion":self.motion,"colors":self.colors})
    }
    pub fn load() -> Self {
        Self::path()
            .ok()
            .and_then(|path| fs::read(path).ok())
            .and_then(|v| serde_json::from_slice(&v).ok())
            .map(Self::decode)
            .unwrap_or_default()
    }
    pub fn save(&self) -> io::Result<()> {
        let path = Self::path()?;
        fs::create_dir_all(path.parent().unwrap())?;
        let temp = path.with_extension(format!("{}.tmp", std::process::id()));
        fs::write(&temp, self.encode().to_string())?;
        fs::rename(temp, path)
    }
}
#[test]
fn settings_roundtrip() {
    let mut a = Appearance::default();
    a.colors[0][1] = Some([30, 45, 90]);
    assert_eq!(Appearance::decode(a.encode()), a);
    assert_eq!(Appearance::decode(json!({"opacity":0})).opacity, 75)
}
