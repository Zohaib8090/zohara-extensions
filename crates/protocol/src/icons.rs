//! The pictures a control can have. Most are Tabler Icons (MIT), those of the mouse are Zohara's own: `scripts/icons.py` makes `icons.txt` from them.

use std::collections::HashMap;
use std::sync::OnceLock;

use serde::{Deserialize, Deserializer, Serialize, Serializer, de::Error as _};

/// One picture, by its name.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct Icon(&'static str);

pub struct Group {
    pub name: &'static str,
    pub icons: Vec<Icon>,
}

struct All {
    groups: Vec<Group>,
    lines: HashMap<&'static str, &'static str>,
}

fn all() -> &'static All {
    static ALL: OnceLock<All> = OnceLock::new();
    ALL.get_or_init(|| {
        let mut all = All { groups: Vec::new(), lines: HashMap::new() };
        for line in include_str!("icons.txt").lines().filter(|l| !l.starts_with('#')) {
            if let Some(name) = line.strip_prefix("= ") {
                all.groups.push(Group { name, icons: Vec::new() });
            } else if let (Some((name, path)), Some(group)) = (line.split_once(' '), all.groups.last_mut()) {
                group.icons.push(Icon(name));
                all.lines.insert(name, path);
            }
        }
        all
    })
}

/// Every icon, by what it is for.
pub fn groups() -> &'static [Group] {
    &all().groups
}

impl Icon {
    pub const UP: Self = Self("up");
    pub const DOWN: Self = Self("down");
    pub const LEFT: Self = Self("left");
    pub const RIGHT: Self = Self("right");
    pub const MOVE: Self = Self("move");
    pub const MENU: Self = Self("menu");
    pub const CLOSE: Self = Self("close");

    pub fn named(name: &str) -> Option<Self> {
        all().lines.get_key_value(name).map(|(name, _)| Self(name))
    }

    pub fn name(self) -> &'static str {
        self.0
    }

    /// Its lines on a square of 24 by 24, two wide: a path as in SVG with only `M`, `L`, `C` and `Z`.
    pub fn path(self) -> &'static str {
        all().lines.get(self.0).copied().unwrap_or_default()
    }
}

impl Serialize for Icon {
    fn serialize<S: Serializer>(&self, to: S) -> Result<S::Ok, S::Error> {
        to.serialize_str(self.0)
    }
}

impl<'de> Deserialize<'de> for Icon {
    fn deserialize<D: Deserializer<'de>>(from: D) -> Result<Self, D::Error> {
        let name = String::deserialize(from)?;
        Self::named(&name).ok_or_else(|| D::Error::custom(format!("there is no icon {name:?}")))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn they_are_all_there_once() {
        let names: Vec<&str> = groups().iter().flat_map(|g| &g.icons).map(|i| i.name()).collect();
        assert!(names.len() > 300, "{}", names.len());
        assert_eq!(all().lines.len(), names.len(), "a name twice");
        for i in [Icon::UP, Icon::DOWN, Icon::LEFT, Icon::RIGHT, Icon::MOVE, Icon::MENU, Icon::CLOSE] {
            assert!(i.path().starts_with('M'), "{i:?}");
        }
        assert!(Icon::named("lock").is_none() && Icon::named("").is_none());
        assert_eq!(serde_json::from_str::<Icon>("\"sword\"").unwrap().name(), "sword");
        assert!(serde_json::from_str::<Icon>("\"password\"").is_err());
    }
}
