//! `options` in `extension.json`: what the person can set for an extension. Settings shows them, writes the answers to `extensions.json`,
//! and the host tells the extension (`host/1.options`).

use std::collections::BTreeMap;

use serde::{Deserialize, Serialize};
use serde_json::Value;

/// With `choices` it is one of a list, with `from` and `to` a number, and with neither a switch.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Setting {
    pub id: String,
    pub title: String,
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub explain: String,
    /// What it is until the person sets it.
    pub usual: Value,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub choices: Vec<OneOf>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub from: Option<i64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub to: Option<i64>,
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub unit: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct OneOf {
    pub id: String,
    pub title: String,
}

/// The most one extension can have.
pub const MOST: usize = 24;

fn is_name(id: &str) -> bool {
    (1..=32).contains(&id.len()) && id.bytes().all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b == b'-')
}

fn is_text(text: &str, most: usize) -> bool {
    !text.trim().is_empty() && text.chars().count() <= most && !text.chars().any(char::is_control)
}

impl Setting {
    /// Whether it can have this value.
    pub fn takes(&self, value: &Value) -> bool {
        if !self.choices.is_empty() {
            return value.as_str().is_some_and(|v| self.choices.iter().any(|c| c.id == v));
        }
        match (self.from, self.to) {
            (Some(from), Some(to)) => value.as_i64().is_some_and(|v| (from..=to).contains(&v)),
            _ => value.is_boolean(),
        }
    }

    fn check(&self) -> Result<(), String> {
        let wrong = |what: &str| Err(format!("the option {:?} {what}", self.id));
        if !is_name(&self.id) || self.choices.iter().any(|c| !is_name(&c.id)) {
            return wrong("needs names of small letters, digits and -");
        }
        if !is_text(&self.title, 40) || self.choices.iter().any(|c| !is_text(&c.title, 40)) {
            return wrong("needs titles of at most 40 characters");
        }
        if !self.explain.is_empty() && !is_text(&self.explain, 160) || !self.unit.is_empty() && !is_text(&self.unit, 8)
        {
            return wrong("has a text that is too long");
        }
        let numbers = (self.from.is_some(), self.to.is_some());
        if numbers.0 != numbers.1 || numbers.0 && !self.choices.is_empty() || self.from > self.to {
            return wrong("is a list, or a number with from and to, or a switch");
        }
        if !self.takes(&self.usual) {
            return wrong("cannot have its usual value");
        }
        Ok(())
    }
}

pub fn check(all: &[Setting]) -> Result<(), String> {
    if all.len() > MOST {
        return Err(format!("at most {MOST} options"));
    }
    for (n, one) in all.iter().enumerate() {
        one.check()?;
        if all[..n].iter().any(|o| o.id == one.id) {
            return Err(format!("the option {:?} is there twice", one.id));
        }
    }
    Ok(())
}

/// The value of each: what the person chose, or the usual one where that is nothing it can have.
pub fn values(all: &[Setting], chosen: &BTreeMap<String, Value>) -> BTreeMap<String, Value> {
    let value = |o: &Setting| chosen.get(&o.id).filter(|v| o.takes(v)).unwrap_or(&o.usual).clone();
    all.iter().map(|o| (o.id.clone(), value(o))).collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn some(value: Value) -> Result<Vec<Setting>, String> {
        let all: Vec<Setting> = serde_json::from_value(value).map_err(|e| e.to_string())?;
        check(&all).map(|()| all)
    }

    #[test]
    fn values_that_make_no_sense_are_the_usual_ones() {
        let all = some(json!([
            {"id": "sound", "title": "Sound", "usual": "a", "choices": [{"id": "a", "title": "A"}, {"id": "b", "title": "B"}]},
            {"id": "volume", "title": "Volume", "usual": 60, "from": 0, "to": 100, "unit": "%"},
            {"id": "up", "title": "Up", "usual": true}
        ]))
        .unwrap();
        let of = |v: Value| Value::from_iter(values(&all, &serde_json::from_value(v).unwrap()));
        assert_eq!(of(json!({})), json!({"sound": "a", "volume": 60, "up": true}));
        assert_eq!(
            of(json!({"sound": "b", "volume": 0, "up": false, "later": 1})),
            json!({"sound": "b", "volume": 0, "up": false})
        );
        assert_eq!(
            of(json!({"sound": "c", "volume": 101, "up": "no"})),
            json!({"sound": "a", "volume": 60, "up": true})
        );
    }

    #[test]
    fn bad_ones() {
        for bad in [
            json!([{"id": "A", "title": "A", "usual": true}]),
            json!([{"id": "a", "title": "", "usual": true}]),
            json!([{"id": "a", "title": "A", "usual": 1}]),
            json!([{"id": "a", "title": "A", "usual": 1, "from": 0}]),
            json!([{"id": "a", "title": "A", "usual": 9, "from": 0, "to": 5}]),
            json!([{"id": "a", "title": "A", "usual": true}, {"id": "a", "title": "B", "usual": true}]),
        ] {
            assert!(some(bad.clone()).is_err(), "{bad}");
        }
    }
}
