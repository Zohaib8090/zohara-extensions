# What is not decided, and what comes next

## What was tried

The tests put a finger on the touch controls, and a window gets the key: on a stand-in for the desktop, and with the installed packages on Sway and on KWin
(Plasma's own compositor), each without a real screen. On Zohara's own compositor, in a window, the same is done with a mouse press and with fingers.
On KWin and on Zohara's a trackpad also moves the pointer to a window, clicks there and scrolls
(`.github/workflows/zohara-desktop.yml`). Not tried yet: a real touch screen, a whole Plasma or Zohara session, a game.

Controllers were tried without a real one. Linux itself takes them from the test, so everything after the cable is the real thing:

- An Xbox 360 controller, made from what Linux's driver for it says about one: a key, both sticks, the triggers, the cross, unplugged while buttons are held, and plugged in again. The
  same with the installed packages on Sway, on KWin and on Zohara's own compositor in a window, where a key and a click reach a window.
- A PlayStation 5 controller, whose reports go through Linux's own driver for it.
- A keyboard that also claims to be a controller: its file is never opened. And a locked screen, with a stand-in for `logind`.

Not tried: a real controller on any of these, Bluetooth, Nintendo and Xbox Series controllers (only their numbers, in `controllers.rs`), the lock of a real Plasma session.

## Next

1. **Keys on Zohara's own desktop** and the mouse there need the branch `mouse-and-trackpad` of `zohara-desktop`. An older one shows the controls, and says at the top that keys are off.
2. **The packages in Zohara's software source**, so that the switch in Settings can install the first one and the Store has something to show.
3. **A real touch screen**, and real games.

## Not decided

- **The license for people who write extensions.** The No-AI License forbids giving this code to AI tools. Many people write programs with such a tool, and
  using the Rust crate or pasting `API.md` into one would break the license. The crate and the documents could have a plain MIT License, while the host keeps this one.
- **Who may publish in the Store**, who looks at an extension before it is there, and how one is taken back.
- **Other apps than the one in use.** "Only in this game" needs an API that says which program is in front, which is private too.
- **Limits** on memory and processor time for each extension.
- **More than one screen.** Version 1 uses the screen that the desktop picks.
- **Taking input, and the microphone.** [What has to hold first](PERMISSIONS.md#for-later-seeing-all-input).
- **WebAssembly** as a second way to run an extension. [Why not first](ARCHITECTURE.md#the-choices).
