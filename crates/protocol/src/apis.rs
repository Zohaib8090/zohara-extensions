//! `api.json`: which part of the system answers each version of each API.

use std::collections::BTreeMap;
use std::path::Path;

use serde::Deserialize;

pub const SYSTEM: &str = "/usr/share/zohara/extensions-api.json";
/// The administrator's own, in place of the system's.
pub const CHANGED: &str = "/etc/zohara/extensions-api.json";

#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
pub struct Apis {
    pub format: u32,
    pub apis: BTreeMap<String, Api>,
}

#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
pub struct Api {
    pub permission: Permission,
    /// By version, then by desktop: the parts to try, the best one first.
    pub versions: BTreeMap<u32, BTreeMap<String, Vec<String>>>,
}

/// How Settings words the permission.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
pub struct Permission {
    pub title: String,
    pub explain: String,
}

impl Apis {
    pub fn parse(json: &str) -> Result<Self, String> {
        let apis: Self = serde_json::from_str(json).map_err(|e| e.to_string())?;
        if apis.format == 1 { Ok(apis) } else { Err(format!("format {} is not known", apis.format)) }
    }

    pub fn read() -> Result<Self, String> {
        let file = if Path::new(CHANGED).exists() { CHANGED } else { SYSTEM };
        Self::read_from(Path::new(file))
    }

    pub fn read_from(file: &Path) -> Result<Self, String> {
        let json = std::fs::read_to_string(file).map_err(|e| format!("{}: {e}", file.display()))?;
        Self::parse(&json).map_err(|e| format!("{}: {e}", file.display()))
    }

    /// The parts to try for a version of an API. `desktops` is `XDG_CURRENT_DESKTOP`, names with colons between.
    pub fn parts(&self, api: &str, version: u32, desktops: &str) -> Option<&[String]> {
        let by_desktop = self.apis.get(api)?.versions.get(&version)?;
        let own = desktops.split(':').find_map(|name| by_desktop.get(name));
        own.or_else(|| by_desktop.get("*")).map(Vec::as_slice)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_file_we_ship() {
        let apis = Apis::parse(include_str!("../../../data/api.json")).unwrap();
        assert_eq!(apis.parts("keys", 1, "KDE").unwrap(), ["kde-fake-input", "virtual-keyboard"]);
        assert_eq!(apis.parts("keys", 1, "Zohara").unwrap(), ["virtual-keyboard"]);
        assert_eq!(apis.parts("keys", 1, "sway:wlroots").unwrap(), ["virtual-keyboard"]);
        assert_eq!(apis.parts("overlay", 1, "").unwrap(), ["layer-shell"]);
        assert_eq!(apis.parts("key-sounds", 1, "Zohara").unwrap(), ["zohara-key-line"]);
        assert_eq!(apis.parts("key-sounds", 1, "KDE").unwrap(), [""; 0], "no safe way there");
        assert!(apis.parts("keys", 2, "KDE").is_none());
        assert!(apis.parts("microphone", 1, "KDE").is_none());
    }
}
