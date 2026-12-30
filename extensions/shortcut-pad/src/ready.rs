//! Shortcuts and pads that are ready to be added.

use zohara_extension_pages::Way;

/// A name of up to 12 characters, the keys, a picture (or none, and then the name is on the button) and what a touch does.
pub type Ready = (&'static str, &'static [&'static str], &'static str, Way);

pub const COPY: Ready = ("Copy", &["Ctrl", "C"], "copy", Way::Once);
pub const PASTE: Ready = ("Paste", &["Ctrl", "V"], "paste", Way::Once);
pub const CUT: Ready = ("Cut", &["Ctrl", "X"], "cut", Way::Once);
pub const SELECT_ALL: Ready = ("Select all", &["Ctrl", "A"], "select", Way::Once);
pub const UNDO: Ready = ("Undo", &["Ctrl", "Z"], "arrow-back-up", Way::Repeats);
pub const REDO: Ready = ("Redo", &["Ctrl", "Shift", "Z"], "arrow-forward-up", Way::Repeats);
const FIND: Ready = ("Find", &["Ctrl", "F"], "search", Way::Once);
const SAVE: Ready = ("Save", &["Ctrl", "S"], "device-floppy", Way::Once);
const BACKSPACE: Ready = ("Backspace", &["Backspace"], "eraser", Way::Repeats);
const ENTER: Ready = ("Enter", &["Enter"], "corner-down-left", Way::Once);
const ESCAPE: Ready = ("Esc", &["Escape"], "", Way::Once);
const TAB: Ready = ("Tab", &["Tab"], "", Way::Once);
const SHIFT: Ready = ("Shift", &["Shift"], "", Way::Stays);
const CTRL: Ready = ("Ctrl", &["Ctrl"], "", Way::Stays);
const BACK: Ready = ("Back", &["Alt", "Left"], "arrow-left", Way::Once);
const FORWARD: Ready = ("Forward", &["Alt", "Right"], "arrow-right", Way::Once);
const RELOAD: Ready = ("Reload", &["F5"], "refresh", Way::Once);
const NEW_TAB: Ready = ("New tab", &["Ctrl", "T"], "plus", Way::Once);
const CLOSE_TAB: Ready = ("Close tab", &["Ctrl", "W"], "close", Way::Once);
const LAST_TAB: Ready = ("Last tab", &["Ctrl", "Shift", "Tab"], "caret-left", Way::Once);
const NEXT_TAB: Ready = ("Next tab", &["Ctrl", "Tab"], "caret-right", Way::Once);
const ZOOM_IN: Ready = ("Zoom in", &["Ctrl", "="], "zoom-in", Way::Repeats);
const ZOOM_OUT: Ready = ("Zoom out", &["Ctrl", "-"], "zoom-out", Way::Repeats);
const SWITCH: Ready = ("Other window", &["Alt", "Tab"], "switch-horizontal", Way::Once);
const CLOSE_WINDOW: Ready = ("Close window", &["Alt", "F4"], "ban", Way::Once);

/// So many fit on a page.
#[cfg(test)]
pub const MOST_IN_A_GROUP: usize = 18;

pub const GROUPS: [(&str, &[Ready]); 4] = [
    (
        "Text",
        &[
            COPY,
            PASTE,
            CUT,
            SELECT_ALL,
            UNDO,
            REDO,
            FIND,
            SAVE,
            BACKSPACE,
            ("Delete", &["Delete"], "trash", Way::Repeats),
            ("Bold", &["Ctrl", "B"], "bold", Way::Once),
            ("Italic", &["Ctrl", "I"], "italic", Way::Once),
            ("Underline", &["Ctrl", "U"], "underline", Way::Once),
            // some programs know only this one
            ("Redo Ctrl+Y", &["Ctrl", "Y"], "arrow-forward-up", Way::Repeats),
            // in a terminal Ctrl+C stops what is running
            ("Term copy", &["Ctrl", "Shift", "C"], "", Way::Once),
            ("Term paste", &["Ctrl", "Shift", "V"], "", Way::Once),
        ],
    ),
    (
        "Web",
        &[
            BACK,
            FORWARD,
            RELOAD,
            NEW_TAB,
            CLOSE_TAB,
            LAST_TAB,
            NEXT_TAB,
            ("Reopen tab", &["Ctrl", "Shift", "T"], "rotate", Way::Once),
            ("Address", &["Ctrl", "L"], "link", Way::Once),
            ("Bookmark", &["Ctrl", "D"], "star", Way::Once),
            ("History", &["Ctrl", "H"], "clock", Way::Once),
            ("Downloads", &["Ctrl", "J"], "download", Way::Once),
        ],
    ),
    (
        "Program",
        &[
            ("New", &["Ctrl", "N"], "file", Way::Once),
            ("Open", &["Ctrl", "O"], "folder", Way::Once),
            SAVE,
            ("Save as", &["Ctrl", "Shift", "S"], "download", Way::Once),
            ("Print", &["Ctrl", "P"], "printer", Way::Once),
            ZOOM_IN,
            ZOOM_OUT,
            ("Usual size", &["Ctrl", "0"], "zoom-reset", Way::Once),
            ("Full screen", &["F11"], "arrows-maximize", Way::Once),
            ("Rename", &["F2"], "pencil", Way::Once),
            ("Settings", &["Ctrl", ","], "settings", Way::Once),
            ("Help", &["F1"], "question-mark", Way::Once),
            SWITCH,
            CLOSE_WINDOW,
            ("Quit", &["Ctrl", "Q"], "door-exit", Way::Once),
        ],
    ),
    (
        "Keys",
        &[
            ENTER,
            ESCAPE,
            TAB,
            BACKSPACE,
            ("Space", &["Space"], "", Way::Once),
            ("Up", &["Up"], "up", Way::Repeats),
            ("Down", &["Down"], "down", Way::Repeats),
            ("Left", &["Left"], "left", Way::Repeats),
            ("Right", &["Right"], "right", Way::Repeats),
            ("Page up", &["PageUp"], "double-up", Way::Repeats),
            ("Page down", &["PageDown"], "double-down", Way::Repeats),
            ("Home", &["Home"], "", Way::Once),
            ("End", &["End"], "", Way::Once),
            SHIFT,
            CTRL,
            ("Alt", &["Alt"], "", Way::Stays),
        ],
    ),
];

/// What a new pad can begin with.
pub const PADS: [(&str, &[Ready]); 5] = [
    ("Everyday", &[COPY, PASTE, CUT, SELECT_ALL, UNDO, REDO]),
    ("Writing", &[UNDO, REDO, COPY, PASTE, FIND, SAVE, BACKSPACE, ENTER]),
    ("Web", &[BACK, FORWARD, RELOAD, LAST_TAB, NEXT_TAB, NEW_TAB, CLOSE_TAB]),
    ("Choosing", &[SHIFT, CTRL, SELECT_ALL, COPY, CUT, PASTE]),
    ("Empty", &[]),
];

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn all_of_them_make_sense() {
        for (name, group) in GROUPS.iter().chain(&PADS) {
            assert!(group.len() <= MOST_IN_A_GROUP, "{name}");
            for (n, (name, keys, icon, _)) in group.iter().enumerate() {
                assert!(name.chars().count() <= 12, "{name}");
                assert!(keys.iter().all(|k| zohara_extension::keys::code(k).is_some()), "{name}");
                assert!(icon.is_empty() || zohara_extension::Icon::named(icon).is_some(), "{name}: {icon}");
                assert!(!group[..n].iter().any(|other| other.0 == *name), "{name} twice");
                let keys: Vec<String> = keys.iter().map(|k| k.to_string()).collect();
                assert!(!zohara_extension_pages::is_the_systems(&keys), "{name}");
            }
        }
    }
}
