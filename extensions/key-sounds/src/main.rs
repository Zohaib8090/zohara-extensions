//! Key sounds: says which sounds the keys have, and that is all it does. The system plays them. This program never hears of a key, and it
//! cannot ask.

use std::collections::BTreeMap;
use std::path::Path;

use serde_json::Value;
use zohara_extension::key_sounds::{Files, From, Use};
use zohara_extension::{Access, Event, Extension, Result};

/// The files of one kind of key, `sounds/wood/down-space-1.wav` and so on.
fn files(app: &Path, set: &str, way: &str, kind: &str) -> Vec<String> {
    let folder = format!("sounds/{set}");
    let begin = format!("{way}-{kind}-");
    let all = std::fs::read_dir(app.join(&folder)).into_iter().flatten().flatten();
    let names = all.filter_map(|f| f.file_name().into_string().ok()).filter(|n| n.starts_with(&begin));
    let mut found: Vec<String> = names.map(|n| format!("{folder}/{n}")).collect();
    found.sort();
    found
}

/// The options from Settings, as sounds.
fn sounds(app: &Path, options: &BTreeMap<String, Value>) -> Use {
    let word = |id: &str| options.get(id).and_then(Value::as_str).unwrap_or_default();
    let on = |id: &str| options.get(id).and_then(Value::as_bool).unwrap_or(true);
    let of = |way: &str| {
        let one = |kind: &str| files(app, word("sound"), way, kind);
        let own = |kind: &str| if on("own") { one(kind) } else { Vec::new() };
        Files { other: one("other"), space: own("space"), enter: own("enter") }
    };
    Use {
        volume: options.get("volume").and_then(Value::as_f64).unwrap_or(60.0) / 100.0,
        from: match word("from") {
            "screen" => From::Screen,
            "real" => From::Real,
            _ => From::Both,
        },
        down: of("down"),
        up: if on("up") { of("up") } else { Files::default() },
    }
}

fn main() -> Result {
    let mut zohara = Extension::start();
    let (mut allowed, mut options) = (false, None);
    while let Some(event) = zohara.next() {
        match event {
            Event::Access(access) => allowed = access.get("key-sounds/1") == Some(&Access::Allowed),
            Event::Options(all) => options = Some(all),
            Event::Refused(_, why) => {
                eprintln!("{why}");
                continue;
            }
            _ => continue,
        }
        if let (true, Some(options)) = (allowed, &options) {
            // the system shows an extension its own folder here
            zohara.use_key_sounds(&sounds(Path::new("/app"), options))?;
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    const HERE: &str = env!("CARGO_MANIFEST_DIR");

    fn with(options: Value) -> Use {
        sounds(Path::new(HERE), &serde_json::from_value(options).unwrap()).check().unwrap()
    }

    #[test]
    fn every_sound_in_settings_is_there() {
        let about = std::fs::read_to_string(Path::new(HERE).join("extension.json")).unwrap();
        let about: Value = serde_json::from_str(&about).unwrap();
        let sets = about["options"][0]["choices"].as_array().unwrap();
        assert_eq!(std::fs::read_dir(Path::new(HERE).join("sounds")).unwrap().count(), sets.len());
        for set in sets {
            let u = with(json!({"sound": set["id"], "volume": 50, "up": true, "own": true, "from": "both"}));
            let count = |f: &Files| [f.other.len(), f.space.len(), f.enter.len()];
            assert_eq!((count(&u.down), count(&u.up)), ([6, 2, 2], [4, 2, 2]), "{set}");
        }
    }

    #[test]
    fn what_the_options_do() {
        let u = with(json!({"sound": "wood", "volume": 50, "up": false, "own": false, "from": "screen"}));
        assert_eq!((u.volume, u.from), (0.5, From::Screen));
        assert_eq!(u.down.other[0], "sounds/wood/down-other-1.wav");
        assert_eq!((u.down.all().count(), u.up.all().count()), (6, 0));
    }
}
