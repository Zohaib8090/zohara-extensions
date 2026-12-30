//! `extension.json`: what an extension says about itself.

use std::collections::BTreeMap;
use std::path::Path;

use serde::{Deserialize, Serialize};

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
    pub run: String,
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
        text("run", &m.run, 100)?;
        if m.run.contains('/') || m.run.starts_with('.') || m.run.starts_with('-') {
            return Err("run has to be the name of a file in the same folder".into());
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
        // docs/PERMISSIONS.md: somebody far away could then press keys here
        if self.uses("network").is_some() && self.uses("keys").is_some() {
            return Err("an extension cannot have both network and keys".into());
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
        if !folder.join(&m.run).is_file() {
            return Err(format!("the program {} is not in the folder", m.run));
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
