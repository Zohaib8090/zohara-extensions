//! What an extension declares in `extension.json`, carried on its package too, so that the Store can show it before anything is downloaded.
//!
//! A package's `provides` are in the package list that every computer already has, next to the version that would be installed. They are
//! made from `extension.json` when the package is built (packaging/PKGBUILD), so the two cannot say different things.

use crate::manifest::Manifest;

/// Every call there is, by the name an extension makes it with. `check` looks for these in a program.
pub const CALLS: &[&str] = &[
    "overlay/1.show",
    "text/1.show",
    "network/1.open",
    "network/1.send",
    "network/1.close",
    "keys/1.press",
    "keys/1.release",
    "keys/1.release-all",
    "pointer/1.press",
    "pointer/1.release",
    "pointer/1.release-all",
    "pointer/1.move",
    "pointer/1.scroll",
];

/// The lines for `provides`. The first is there for every extension: without it, nobody knows whether it wants nothing or did not say.
pub fn provides(m: &Manifest) -> Vec<String> {
    let mut all = vec!["zohara-permissions=1".to_owned()];
    all.extend(m.needs.iter().map(|(api, version)| format!("zohara-needs-{api}={version}")));
    all.extend(m.can_use.iter().map(|(api, version)| format!("zohara-can-use-{api}={version}")));
    all.extend(m.hosts.iter().map(|host| {
        let (name, port) = host.split_once(':').unwrap_or((host, "443"));
        format!("zohara-host-{name}={port}")
    }));
    all
}

/// Which APIs a program calls although `extension.json` does not declare them, found by the names of the calls in it. A program that hides
/// the name gets past this; the host then refuses the call itself.
pub fn undeclared(m: &Manifest, program: &[u8]) -> Vec<String> {
    let has = |call: &str| {
        let is_here = |at: usize, what: &str| program[at..].starts_with(what.as_bytes());
        // these two calls are also the beginnings of events, which the Rust crate knows in every program
        (0..program.len())
            .any(|i| is_here(i, call) && !is_here(i, "network/1.opened") && !is_here(i, "network/1.closed"))
    };
    let mut found: Vec<String> = Vec::new();
    for call in CALLS {
        let api = call.split('.').next().unwrap_or(call);
        let (name, version) = api.split_once('/').unwrap_or((api, ""));
        let is_declared = m.uses(name).is_some_and(|v| v.to_string() == version);
        if !is_declared && !found.iter().any(|f| f == api) && has(call) {
            found.push(api.to_owned());
        }
    }
    found
}

#[cfg(test)]
mod tests {
    use super::*;

    fn manifest(uses: &str) -> Manifest {
        let json =
            r#"{"format":1,"id":"org.example.chat","name":"Chat","summary":"A chat","publisher":"Me","version":"1.0","#;
        Manifest::parse(&format!("{json}{uses}}}")).unwrap()
    }

    #[test]
    fn a_package_says_what_the_extension_declares() {
        let m = manifest(
            r#""run":"chat","needs":{"overlay":1,"network":1},"can-use":{"text":1},"hosts":["a.example.org","irc.example.org:6697"]"#,
        );
        let expected = [
            "zohara-permissions=1",
            "zohara-needs-network=1",
            "zohara-needs-overlay=1",
            "zohara-can-use-text=1",
            "zohara-host-a.example.org=443",
            "zohara-host-irc.example.org=6697",
        ];
        assert_eq!(provides(&m), expected);
        // a theme says that it wants nothing, which is not the same as saying nothing
        assert_eq!(provides(&manifest(r#""keyboard-theme":"theme.json""#)), ["zohara-permissions=1"]);
    }

    #[test]
    fn calls_that_are_not_declared() {
        let m = manifest(r#""run":"chat","needs":{"overlay":1}"#);
        assert_eq!(undeclared(&m, b"..overlay/1.show..network/1.opened..network/1.closed..keys/1"), [""; 0]);
        assert_eq!(undeclared(&m, b"keys/1.release-allkeys/1.pressnetwork/1.open"), ["network/1", "keys/1"]);
        assert_eq!(undeclared(&m, b"network/1.openednetwork/1.openpointer/1.move"), ["network/1", "pointer/1"]);
    }
}
