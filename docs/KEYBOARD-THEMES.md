# Keyboard themes

A theme changes how the on-screen keyboard of Zohara's own desktop looks: colours, the shape of the keys, the kind of letter, what is behind them, and what a
pressed key does. It does not change which keys there are or where they stand. On Plasma the keyboard is another program, and themes do nothing there.

It is an extension with no program in it:

```
extension.json
theme.json
```

```json
{
  "format": 1,
  "id": "org.example.ink",
  "name": "Ink",
  "summary": "Black on white, white on black",
  "publisher": "Your name",
  "version": "1.0",
  "keyboard-theme": "theme.json"
}
```

`keyboard-theme` takes the place of `run`. There is no `needs`: a theme cannot do anything, so there is nothing to allow.

## theme.json

```json
{
  "format": 1,
  "keys": { "corners": 8, "gap": 6, "edge": "line", "edge-width": 2, "press": "sink" },
  "letters": { "font": "sans", "weight": 400, "size": 18, "place": "middle" },
  "board": { "pattern": "dots", "step": 24 },
  "dark": {
    "board": "#101010", "pattern": "#2a2a2a",
    "key": "#000000", "letter": "#ffffff",
    "special": "#262626", "special-letter": "#ffffff",
    "pressed": "#ffffff", "pressed-letter": "#000000",
    "held": "#ffd400", "held-letter": "#000000",
    "edge": "#777777"
  },
  "light": {
    "board": "#e6e6e6", "pattern": "#d0d0d0",
    "key": "#ffffff", "letter": "#000000",
    "special": "#d8d8d8", "special-letter": "#000000",
    "pressed": "#000000", "pressed-letter": "#ffffff",
    "held": "#003c9e", "held-letter": "#ffffff",
    "edge": "#777777"
  }
}
```

`keys`, `letters` and `board` can be left out, and so can anything in them.

| | |
| --- | --- |
| `keys.corners` | How round, 0 to 29 pixels. Or four numbers: top left, top right, bottom right, bottom left |
| `keys.gap` | The space between keys, 0 to 14. The keyboard always takes the same room, so a smaller gap means larger keys |
| `keys.edge` | `none`, `line` (around the key), `raised` (its front side shows below) or `shadow`. `edge-width` is 1 to 6 |
| `keys.press` | `colour`, `sink` or `grow`. A pressed key takes the colour `pressed` in every case |
| `letters.font` | `sans`, `serif` or `mono`. The system picks the font, so it is always there |
| `letters.weight`, `letters.size` | 300 to 900, and 16 to 26 pixels. Words such as Shift are smaller, and all are smaller on the floating keyboard |
| `letters.place` | `middle`, or `corner` for the top left |
| `board.pattern` | `none`, `grid`, `dots` or `stripes`. `step` is the size of one piece, 6 to 64 |
| `dark`, `light` | The colours while the desktop is dark, and while it is light. Both have to be there |
| `key` | The keys that type. Or a list of three colours, one for each row of letters |
| `special` | Shift, Esc, the arrows and so on. `enter` with `enter-letter` gives Enter a colour of its own |
| `held` | Shift, Ctrl and the like while they are on |

## What is refused

`zohara-extensions check FOLDER` says what is wrong, and the keyboard makes the same check before it uses a theme:

- Letters that are hard to read: each pair needs a contrast of 4.5 to 1, in dark and in light.
- See-through colours, since what is behind the keyboard would decide whether it can be read.
- A pressed key that looks like the others, and Shift that does not show that it is on.
- Any word that is not in the table above. There is no way to put in CSS, a picture or an address.

## What cannot go wrong

- **There is always a keyboard.** A theme that is missing, damaged or refused gives the normal look. So does switching Extensions off.
- **A theme never sees a key.** Nothing of it runs.
- **Passwords.** In a password box no key shows that it is pressed, whatever the theme says, as without one.
- **The lock screen** has a keyboard of its own, which has no themes.

## Choosing one

Settings > Apps > Extensions > Keyboard theme. The choice is the theme's own `"on"` in `extensions.json`, as for every extension. Settings switches the
others off; if a file has two on, the first by `id` that is good is used.

The ones in `keyboard-themes/` each come as a package, `zohara-extension-keyboard-NAME`.
