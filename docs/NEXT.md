# What is not decided, and what comes next

## What was tried

The tests put a finger on the touch controls, and a window gets the key: on a stand-in for the desktop, and with the installed packages on Sway and on KWin
(Plasma's own compositor), each without a real screen. Not tried yet: a real touch screen, a whole Plasma session, a game, and Zohara's own desktop.

## Next

1. **Keys on Zohara's own desktop.** Its compositor gives the virtual keyboard to its shell and the input method alone (`may_send_keys` in
   `compositor/src/session/input_method.rs`). It has to give it to this host too, on a connection that it hands over itself, the way it does for the
   shell's on-screen keyboard. Until then the touch controls show there and say that keys are off.
2. **The packages in Zohara's software source**, so that the switch in Settings can install the first one and the Store has something to show.
3. **A real touch screen**, and real games.

4. **More for keyboard themes**, if people ask: pictures behind the keys, and the same look for the lock screen's keyboard, which is another program.

## Not decided

- **The license for people who write extensions.** The No-AI License forbids giving this code to AI tools. Many people write programs with such a tool, and
  using the Rust crate or pasting `API.md` into one would break the license. The crate and the documents could have a plain MIT License, while the host keeps this one.
- **Who may publish in the Store**, who looks at an extension before it is there, and how one is taken back.
- **Other apps than the one in use.** "Only in this game" needs an API that says which program is in front, which is private too.
- **Limits** on memory and processor time for each extension.
- **More than one screen.** Version 1 uses the screen that the desktop picks.
- **Taking input, and the microphone.** [What has to hold first](PERMISSIONS.md#for-later-seeing-all-input).
- **WebAssembly** as a second way to run an extension. [Why not first](ARCHITECTURE.md#the-choices).
