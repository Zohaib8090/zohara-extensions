# What is not decided, and what comes next

## Next

1. **Keys on Zohara's own desktop.** Its compositor gives the virtual keyboard to its shell and the input method alone. It has to give it to the host too, on a
   connection it hands over itself, the way it does for the shell's on-screen keyboard. Until then the touch controls show there, and say that keys are unavailable.
2. **The package** in Zohara's software source, so that the switch in Settings can install it and the Store has something to show. The project has to be public for that.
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
