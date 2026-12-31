//! `extension.json`: what an extension says about itself.

use std::collections::BTreeMap;
use std::path::Path;

use serde::{Deserialize, Serialize};

use crate::keyboard_theme::KeyboardTheme;
use crate::network;

pub const FILE: &str = "extension.json";

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case", deny_unknown_fields)]
pub struct Manifest {
    pub format: u32,
    pub id: String,
    pub name: String,
    pub summary: String,
    pub publisher: String,
    pub version: String,
    /// The program, in the same folder.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub run: Option<String>,
    /// Or, instead of a program, a theme for the on-screen keyboard: its file, in the same folder. Nothing runs for it.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub keyboard_theme: Option<String>,
    /// The APIs it cannot do without, with their versions.
    #[serde(default)]
    pub needs: BTreeMap<String, u32>,
    /// The ones it can.
    #[serde(default)]
    pub can_use: BTreeMap<String, u32>,
    /// The servers it speaks with through `network`, and no others.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub hosts: Vec<String>,
}

fn text(name: &str, value: &str, most: usize) -> Result<(), String> {
    if value.trim().is_empty() {
        return Err(format!("{name} is empty"));
    }
    if value.chars().count() > most {
        return Err(format!("{name} is longer than {most} characters"));
    }
    if value.chars().any(|c| c.is_control()) {
        return Err(format!("{name} has characters that cannot be shown"));
    }
    Ok(())
}

/// `org.example.hello`: it is a folder's name too, so nothing else will do.
pub fn is_id(id: &str) -> bool {
    let part = |p: &str| {
        p.bytes().next().is_some_and(|b| b.is_ascii_lowercase())
            && p.bytes().all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b == b'-')
    };
    id.len() <= 100 && id.split('.').count() >= 2 && id.split('.').all(part)
}

impl Manifest {
    pub fn parse(json: &str) -> Result<Self, String> {
        let m: Self = serde_json::from_str(json).map_err(|e| e.to_string())?;
        if m.format != 1 {
            return Err(format!("format {} is newer than this system knows", m.format));
        }
        if !is_id(&m.id) {
            return Err(format!("id has to look like org.example.hello, not {:?}", m.id));
        }
        text("name", &m.name, 40)?;
        text("summary", &m.summary, 120)?;
        text("publisher", &m.publisher, 60)?;
        text("version", &m.version, 30)?;
        let (name, file) = match (&m.run, &m.keyboard_theme) {
            (Some(program), None) => ("run", program),
            (None, Some(theme)) => ("keyboard-theme", theme),
            _ => return Err("it needs either run or keyboard-theme".into()),
        };
        text(name, file, 100)?;
        if file.contains('/') || file.starts_with('.') || file.starts_with('-') {
            return Err(format!("{name} has to be the name of a file in the same folder"));
        }
        if m.keyboard_theme.is_some() && m.all().next().is_some() {
            return Err("a keyboard theme uses no API: it has neither needs nor can-use".into());
        }
        if m.run.is_some() && m.all().next().is_none() {
            return Err("it declares no permission: needs or can-use has to name each API that it uses".into());
        }
        if let Some(both) = m.needs.keys().find(|api| m.can_use.contains_key(*api)) {
            return Err(format!("{both} is in both needs and can-use"));
        }
        m.check_network()?;
        Ok(m)
    }

    fn check_network(&self) -> Result<(), String> {
        if let Some(bad) = self.hosts.iter().find(|h| network::host(h).is_none()) {
            return Err(format!(
                "hosts has {bad:?}, which is not a server's name like example.org or example.org:6697"
            ));
        }
        if self.hosts.len() > network::MOST_HOSTS {
            return Err(format!("hosts has more than {} names", network::MOST_HOSTS));
        }
        if self.uses("network").is_some() == self.hosts.is_empty() {
            return Err("network and hosts go together: hosts names the servers it speaks with".into());
        }
        // docs/PERMISSIONS.md: somebody far away could then press keys or click here
        if self.uses("network").is_some()
            && let Some(other) = ["keys", "pointer"].into_iter().find(|api| self.uses(api).is_some())
        {
            return Err(format!("an extension cannot have both network and {other}"));
        }
        Ok(())
    }

    /// Reads the one in `folder`, whose name has to be the id unless `any_name`.
    pub fn read(folder: &Path, any_name: bool) -> Result<Self, String> {
        let file = folder.join(FILE);
        let json = std::fs::read_to_string(&file).map_err(|e| format!("{}: {e}", file.display()))?;
        let m = Self::parse(&json).map_err(|e| format!("{FILE}: {e}"))?;
        if !any_name && folder.file_name().and_then(|n| n.to_str()) != Some(&m.id) {
            return Err(format!("{FILE}: its folder is not called {}", m.id));
        }
        if let Some(program) = &m.run
            && !folder.join(program).is_file()
        {
            return Err(format!("the program {program} is not in the folder"));
        }
        if let Some(theme) = &m.keyboard_theme {
            let json = std::fs::read_to_string(folder.join(theme)).map_err(|e| format!("{theme}: {e}"))?;
            KeyboardTheme::parse(&json).map_err(|e| format!("{theme}: {e}"))?;
        }
        Ok(m)
    }

    /// The version it uses of an API.
    pub fn uses(&self, api: &str) -> Option<u32> {
        self.needs.get(api).or_else(|| self.can_use.get(api)).copied()
    }

    /// Every API it uses, with its version.
    pub fn all(&self) -> impl Iterator<Item = (&str, u32)> {
        self.needs.iter().chain(&self.can_use).map(|(api, version)| (api.as_str(), *version))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const GOOD: &str = r#"{"format":1,"id":"org.example.hello","name":"Hello","summary":"One button","publisher":"Me",
        "version":"1.0","run":"hello","needs":{"overlay":1},"can-use":{"keys":1}}"#;

    #[test]
    fn a_good_one() {
        let m = Manifest::parse(GOOD).unwrap();
        assert_eq!((m.uses("overlay"), m.uses("keys"), m.uses("microphone")), (Some(1), Some(1), None));
    }

    #[test]
    fn a_keyboard_theme_has_no_program_and_no_api() {
        let theme = r#"{"format":1,"id":"org.example.ink","name":"Ink","summary":"Black on white","publisher":"Me","version":"1.0",
            "keyboard-theme":"theme.json"}"#;
        let m = Manifest::parse(theme).unwrap();
        assert_eq!((m.run, m.keyboard_theme.as_deref()), (None, Some("theme.json")));
        for more in [r#""run":"ink","format""#, r#""needs":{"keys":1},"format""#, r#""can-use":{"overlay":1},"format""#]
        {
            assert!(Manifest::parse(&theme.replace("\"format\"", more)).is_err(), "{more}");
        }
        let silent = GOOD.replace(r#","needs":{"overlay":1},"can-use":{"keys":1}"#, "");
        assert!(Manifest::parse(&silent).unwrap_err().starts_with("it declares no permission"));
        assert!(Manifest::parse(&theme.replace("theme.json", "../theme.json")).is_err());
        assert!(Manifest::parse(&GOOD.replace("\"run\":\"hello\",", "")).is_err(), "neither of the two");
    }

    #[test]
    fn the_network() {
        let with = |uses: &str, hosts: &str| {
            let json = GOOD.replace("\"can-use\":{\"keys\":1}", &format!("\"can-use\":{uses},\"hosts\":{hosts}"));
            Manifest::parse(&json)
        };
        let m = with(r#"{"network":1}"#, r#"["example.org","irc.example.org:6697"]"#).unwrap();
        assert_eq!(m.hosts.len(), 2);
        assert!(with(r#"{"network":1}"#, "[]").is_err(), "it has to say where to");
        assert!(with("{}", r#"["example.org"]"#).is_err());
        assert!(with(r#"{"network":1}"#, r#"["192.168.1.1"]"#).is_err());
        assert!(with(r#"{"network":1}"#, r#"["*"]"#).is_err());
        assert!(with(r#"{"network":1,"keys":1}"#, r#"["example.org"]"#).is_err(), "keys pressed from far away");
        assert!(with(r#"{"network":1,"pointer":1}"#, r#"["example.org"]"#).is_err(), "clicks from far away");
    }

    #[test]
    fn bad_ones() {
        for (from, to) in [
            ("\"format\":1", "\"format\":2"),
            ("org.example.hello", "../../etc"),
            ("org.example.hello", "hello"),
            ("org.example.hello", "org..hello"),
            ("\"run\":\"hello\"", "\"run\":\"/bin/sh\""),
            ("\"run\":\"hello\"", "\"run\":\"..\""),
            ("\"run\":\"hello\"", "\"run\":\"--help\""),
            ("One button", " "),
            ("\"can-use\":{\"keys\"", "\"can-use\":{\"overlay\""),
            ("\"publisher\"", "\"sandbox\":false,\"publisher\""),
        ] {
            assert!(Manifest::parse(&GOOD.replace(from, to)).is_err(), "{to}");
        }
    }
}
