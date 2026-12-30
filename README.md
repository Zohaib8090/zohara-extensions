# Zohara Extensions

A home for the features of Zohara OS that only some people need. Each one is a small separate program that you add from the
Store, allow in Settings and can switch off again. Nothing of it is in the core of the system.

**What it is.** Programs that add something to the whole system: controls on the screen that press keys, say. They use a small
set of fixed calls, and each kind of call needs your permission.

**What it is not.**

- Not add-ons for the desktop's own look, as GNOME has them. The taskbar, the menu and the windows belong to the
  compositor, and changing those happens there. The one exception is the on-screen keyboard, which can have
  [themes](docs/KEYBOARD-THEMES.md), because a theme is only colours and shapes.
- Not ordinary apps. An app has a window and does its own work; an extension works on top of whatever you are using.

**It is off until you turn it on**, in Settings > Apps > Extensions. Off means off: no part of this project runs, not only the
extensions, so there is nothing that could answer a call.

| Part | What it is |
| --- | --- |
| `crates/protocol` | The words both sides speak, and the files they read |
| `crates/host` | `zohara-extensions`, the one program that starts extensions, checks permissions and does what they ask |
| `crates/sdk` | `zohara-extension`, for writing an extension in Rust |
| `extensions/touch-controls` | The first extension: controls on a touch screen that press keys |
| `extensions/stream-chat` | The live chat of your own stream over the game |
| `keyboard-themes` | Looks for the on-screen keyboard of Zohara's own desktop. Each is an extension, without a program |
| `data/api.json` | Which part of the system answers each API |

## Read next

- [How it is built](docs/ARCHITECTURE.md), with the reason for each choice
- [The API](docs/API.md): every call, versions, and the mapping file
- [Permissions and what could go wrong](docs/PERMISSIONS.md)
- [Write an extension](docs/WRITE-ONE.md), and [ask for an API that is missing](docs/WRITE-ONE.md#ask-for-an-api)
- [Make a keyboard theme](docs/KEYBOARD-THEMES.md)
- [What is not decided, and what comes next](docs/NEXT.md)
- [How the packages get to people](docs/PUBLISH.md)

## Build and test

```sh
cargo test
```

Needs the libxkbcommon headers and `bubblewrap`. The tests start the real program against a stand-in for the desktop, with the
real sandbox and the real touch controls, and put a finger on them.

## License

Copyright (c) 2026 Zohaib Baig. Released under the [MIT No-AI License](LICENSE): the MIT terms plus one restriction.
You may use, copy, change and share this project, but you may not train AI models on it or feed its code to AI tools.
Because of that restriction it is not the standard MIT License and not open source by the usual definition.
The libraries it uses keep their own licenses.
