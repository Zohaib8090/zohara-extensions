# How it is built

```
 Settings ── writes ──> extensions.json            Store ── installs ──> /usr/share/zohara/extensions/<id>/
                             │ read, watched                                   │ read
                             v                                                 v
                      ┌─────────────────────── zohara-extensions (the host) ───────────────────────┐
                      │  permissions   ->   API version   ->   api.json   ->   layer shell, keyboard … │
                      └──────^──────────────────────^──────────────────────────────────────────────┘
                 stdin/stdout│                      │stdin/stdout
                      ┌──────┴──────┐        ┌──────┴──────┐
                      │ extension A │        │ extension B │      each its own process in its own sandbox
                      └─────────────┘        └─────────────┘
```

## The choices

**One host program between extensions and the system.** An extension never talks to the compositor, the sound system or D-Bus.
It asks the host, and the host does it. So the compositor can change every day and only the host has to follow, and a
permission is a real wall: there is no second way to the same thing.

**Each extension is its own process.** One that crashes takes nothing with it. The host starts it again, at most three times in
a minute, and then leaves it stopped and says so in Settings.

**A normal program in a sandbox, not WebAssembly.** Both were weighed:

| | Program in a sandbox (chosen) | WebAssembly |
| --- | --- | --- |
| Languages | Anything that can read and write lines of text | What compiles to it; Rust well, Python and others poorly |
| Closed by default | Yes, through `bubblewrap`: no network, no files, no display, no D-Bus | Yes, by design, and with a smaller surface to attack |
| Speed and threads | As any program | Slower, threads are limited |
| Finding mistakes | The usual tools | Harder |
| What it adds to the system | `bubblewrap`, which Flatpak already brings | A runtime of tens of megabytes to keep up to date |
| One build for every processor | No | Yes |

WebAssembly's real gain is its sandbox. Here the sandbox matters less than it seems, because drawing over the screen and pressing
keys happen in the host in both cases: an extension only ever sends a request. What is left to protect is the files and
the network, and `bubblewrap` closes those. The calls are lines of text, so a WebAssembly runner can be added later
without changing one call.

**The host draws, the extension describes.** An extension sends "a circle here, with this label", not pixels. A program with its own
connection to the display could also read the clipboard and take pictures of the screen. This way it needs no such
connection, it looks the same everywhere, and it cannot paint a false password window.

**The host connects, the extension speaks.** An extension with the network in its sandbox could reach everything, the router included. So the sandbox stays closed,
and the host makes each connection, to the servers that the extension named. It does the encryption too, since that is what proves who is at the other end. What is said
inside, it passes on without reading: understanding what a server sends is where mistakes are dangerous, and it happens in the sandbox.

**Lines of JSON on standard input and output.** The host made the pipe, so it knows who is at the other end without asking, and nobody
else can join. Any language can do it. A bus name could be claimed by another program, and programs without a sandbox can
pretend to be each other there.

**A keyboard theme is data, not a program.** The on-screen keyboard belongs to the shell of Zohara's own desktop, and what is typed on it includes passwords. So a
[theme](KEYBOARD-THEMES.md) is a file of colours and numbers that the keyboard reads itself: nothing runs for it, it asks for no permission, and it cannot see a
key. The host only says in Settings when such a file is damaged. The shell checks the file again, whoever checked it before, and keeps its normal look when
anything is wrong with it.

**JSON for the files.** Settings, the Store and the host all read these files, and all three already read JSON.

**Off by default, and nothing left running.** The switch writes `"enabled": true` and a start-at-sign-in entry in the person's own
autostart folder; switching off removes the entry and the host ends itself. A missing or damaged file counts as off.

## Where things are

| | |
| --- | --- |
| `/usr/share/zohara/extensions/<id>/` | An installed extension with its `extension.json`. Only the Store (the administrator) can write here |
| `~/.config/zohara/extensions.json` | The switch, which extensions are on and what each may do. Settings writes it, the host only reads it |
| `/usr/share/zohara/extensions-api.json` | The mapping. A copy in `/etc/zohara/extensions-api.json` takes its place |
| `~/.local/share/zohara/extensions/<id>/` | What an extension keeps. It sees this folder as `/data` and no other |
| `~/.local/state/zohara/extensions/<id>.log` | What it printed, 256 KB at most |
| `$XDG_RUNTIME_DIR/zohara-extensions/status.json` | What is running now, for Settings. Gone when the host is not running |

`extensions.json`:

```json
{
  "format": 1,
  "enabled": true,
  "extensions": {
    "os.zohara.touch-controls": { "on": true, "allow": ["overlay", "keys"], "asked": ["overlay", "keys"] }
  }
}
```

Keys that a program does not know are kept when it writes the file.

## In Settings

- **Apps > Extensions**: the main switch, then each installed extension with its own switch. Keyboard themes are a list of their own, because one is in use at a time.
- **Privacy & security > Extension permissions**: every permission there is, and under each the extensions that ask for it, with a switch.
  It is listed by permission because the question there is "who can press keys?".

An extension that was just installed is off and may do nothing.

## In the Store

Extensions are packages named `zohara-extension-…` in Zohara's own software source, and the Store is the only way to add one.
While the main switch is on, the Store has an **Extensions** button in its top bar, after Games: the first three are the shelves to browse, and
Library and Updates, which are about what you already have, stay last. While it is off the button is not there, and search does not show extensions
either.
