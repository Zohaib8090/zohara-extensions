//! `extensions.json`: what the person decided in Settings. The host only reads it.

use std::collections::{BTreeMap, BTreeSet};
use std::path::{Path, PathBuf};

use serde::Deserialize;
use serde_json::Value;

#[derive(Debug, Clone, Default, PartialEq, Eq, Deserialize)]
pub struct Choices {
    pub format: u32,
    /// The main switch.
    #[serde(default)]
    pub enabled: bool,
    #[serde(default)]
    pub extensions: BTreeMap<String, Choice>,
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Deserialize)]
pub struct Choice {
    #[serde(default)]
    pub on: bool,
    /// The permissions it has.
    #[serde(default)]
    pub allow: BTreeSet<String>,
    /// What was set of the options in its `extension.json`.
    #[serde(default)]
    pub options: BTreeMap<String, Value>,
}

impl Choices {
    /// A file that is missing, damaged or newer than this program counts as everything off.
    pub fn read(file: &Path) -> Self {
        let text = match std::fs::read_to_string(file) {
            Ok(text) => text,
            Err(_) => return Self::default(),
        };
        Self::parse(&text).unwrap_or_else(|e| {
            eprintln!("zohara-extensions: {}: {e}. Everything stays off", file.display());
            Self::default()
        })
    }

    pub fn parse(text: &str) -> Result<Self, String> {
        let choices: Self = serde_json::from_str(text).map_err(|e| e.to_string())?;
        if choices.format == 1 { Ok(choices) } else { Err(format!("format {} is not known", choices.format)) }
    }

    pub fn of(&self, id: &str) -> Choice {
        if self.enabled { self.extensions.get(id).cloned().unwrap_or_default() } else { Choice::default() }
    }
}

/// `~/.config/zohara/extensions.json`
pub fn file() -> Option<PathBuf> {
    Some(folder("XDG_CONFIG_HOME", ".config")?.join("zohara/extensions.json"))
}

/// One of the person's own folders: the variable if it is a full path, or the usual place in the home folder.
pub fn folder(variable: &str, usual: &str) -> Option<PathBuf> {
    let absolute = |name: &str| std::env::var_os(name).map(PathBuf::from).filter(|p| p.is_absolute());
    absolute(variable).or_else(|| Some(absolute("HOME")?.join(usual)))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn everything_is_off_unless_the_file_says_so() {
        assert!(!Choices::read(Path::new("/nowhere")).enabled);
        for damaged in ["", "{", "[]", "{}", r#"{"format":2,"enabled":true}"#, r#"{"format":1,"enabled":"yes"}"#] {
            assert!(Choices::parse(damaged).is_err(), "{damaged}");
        }
        let c = Choices::parse(r#"{"format":1,"later":[1]}"#).unwrap();
        assert!(!c.enabled);
    }

    #[test]
    fn the_main_switch_is_above_the_others() {
        let text = r#"{"format":1,"enabled":true,"extensions":{"a.b":{"on":true,"allow":["keys"],"later":1}}}"#;
        let on = Choices::parse(text).unwrap();
        assert!(on.of("a.b").on && on.of("a.b").allow.contains("keys"));
        assert_eq!(on.of("a.c"), Choice::default());
        let off = Choices::parse(&text.replace("true,\"ext", "false,\"ext")).unwrap();
        assert_eq!(off.of("a.b"), Choice::default());
    }
}
