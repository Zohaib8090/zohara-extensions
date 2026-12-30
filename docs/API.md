# The API

The host starts an extension and speaks with it in lines of JSON: calls come on the extension's standard output, answers and
events go to its standard input. Whatever it prints for people goes to standard error. In Rust, the crate `zohara-extension` does all of this.

## Versions

A call names its API and the version of it: `overlay/1.show`. The number is a promise.

- Version 1 of an API keeps doing exactly what it did, for as long as this project exists. New optional fields may be added.
- Anything that would break an extension becomes version 2, next to version 1. An extension can use either.
- An extension names in its `extension.json` the version of each API that it needs. If the system does not have it, the extension is not
  started, and Settings says why.

## The mapping file

`api.json` says which part of the system answers each version, for each desktop:

```json
"keys": {
  "permission": { "title": "Press keys", "explain": "…" },
  "versions": {
    "1": { "Zohara": ["virtual-keyboard"], "KDE": ["kde-fake-input", "virtual-keyboard"], "*": ["virtual-keyboard"] }
  }
}
```

The first one in the list that this desktop offers is used. When the compositor gets a new way to do something, the new way is written
once in the host and its name is put here; no extension is touched. It maps a whole version and not each call, because a key that is
pressed in one place and released in another would stay down.

**What the file cannot do.** It can change *who* answers, not *how* they behave. If a new part behaves differently, the host has to make
up for it, or it becomes version 2. The tests in `crates/host/tests` say what version 1 does, and every part listed here has to pass them.

| Name | What it is | Where it works |
| --- | --- | --- |
| `layer-shell` | `zwlr_layer_shell_v1` | Zohara's own desktop, Plasma, Sway and others |
| `virtual-keyboard` | `zwp_virtual_keyboard_v1` | Sway and others, and Zohara's own desktop, which gives it only to a program that it started itself. So on that desktop the host asks to be started: `extensions start` on the compositor's control socket |
| `virtual-pointer` | `zwlr_virtual_pointer_v1` | The same as `virtual-keyboard` |
| `kde-fake-input` | `org_kde_kwin_fake_input` | Plasma, for keys and the mouse |
| `tls` | Connections that the host makes itself | Every desktop |

## Lines

```
extension: {"id":1,"call":"overlay/1.show","with":{"controls":[…]}}
host:      {"answer":1,"ok":null}
host:      {"answer":2,"error":{"kind":"denied","message":"…"}}
host:      {"event":"overlay/1.down","with":{"control":"jump","touch":0,"x":3.5,"y":-2.0}}
```

A line is 64 KB at most. Answers come in the order of the calls. An `id` is any number the extension likes.

| Error | Meaning |
| --- | --- |
| `denied` | The person has not allowed it. Not worth trying again until `host/1.access` says otherwise |
| `unavailable` | This desktop has nothing that can do it |
| `invalid` | The call is wrong; the message says how |
| `not-now` | Allowed, but not at this moment (see `keys/1`) |

## `host/1`: always there

`host/1.access` is the first event, and comes again whenever the person changes a permission:

```json
{"event":"host/1.access","with":{"overlay/1":"allowed","keys/1":"denied"}}
```

Each is `allowed`, `denied` or `unavailable`. When the pipe closes, the extension is to end; it is stopped a moment later anyway.

## `overlay/1`: controls on the screen

Permission: `overlay`. Draws simple controls above the windows and says when a finger (or the mouse) is on them. Only touches on a control are taken;
everything between them reaches the program below, and it never gets the keyboard.

**`show`** `{"controls": [Control, …]}` puts these on the screen in place of the ones before. An empty list takes them away.

| Field | | |
| --- | --- | --- |
| `id` | 1 to 32 characters | Comes back in events. Each only once |
| `x`, `y` | 0 to 1 | Where the middle is, as a part of the screen. A control is moved to be wholly on it |
| `w`, `h` | 24 to 400 | Size, in the desktop's own units |
| `shape` | see below | Left out: `box` |
| `label` | up to 12 characters | |
| `icon` | a name | Instead of the label. Over 300, see below |
| `look` | `plain`, `pressed`, `marked`, `warning` | Left out: `plain` |
| `opacity` | 0.2 to 1 | Left out: 0.6 |
| `style` * | `dark`, `solid`, `outline`, `raised` | Left out: `dark` |
| `color` * | `white`, `red`, `orange`, `yellow`, `green`, `teal`, `blue`, `purple`, `pink`, `brown` | |
| `parts` * | up to 4 of `{"label": "PgUp"}` (5 characters) or `{"icon": "up"}` | What stands on the places of a shape that has several, in the order up, left, down, right |
| `at` * | two numbers from -1 to 1 | Where the part that moves is: to the right, and down |

| Shape | | Places | `at` |
| --- | --- | --- | --- |
| `circle`, `box` | `box` has round corners | | |
| `pill`, `diamond`, `hexagon`, `octagon`, `shield`, `trigger-left`, `trigger-right`, `pedal` * | Buttons | | |
| `switch` * | | | On when the first number is above 0 |
| `stick`, `gate` * | A knob on a plate; `gate` shows four ways | 4 | The knob |
| `cross`, `four` * | The cross and the four buttons of a gamepad | 4 | Which one is down |
| `row` * | Next to each other | up to 4 | With the look `pressed`, which one is down |
| `rocker` * | One above the other | 2 | Which one is down |
| `slider` * | Along its longer side | 2 | The knob |
| `wheel` * | | 2 | How far it is turned |

An extension draws none of this itself, and moves nothing by itself: it says where the finger has the knob, with a new `show`. A shape takes touches where you see it,
so between the arms of a cross a touch belongs to the program below.

What has a * is new in version 0.2 of the package `zohara-extensions`, and an older one refuses it. A package that uses it depends on `zohara-extensions>=0.2.0`.

**Icons** are named in [`icons.txt`](../crates/protocol/src/icons.txt), in groups. They are [Tabler Icons](https://github.com/tabler/tabler-icons)
([MIT](../crates/protocol/src/icons-license.txt)); `scripts/icons.py` adds more. There are no locks, passwords, bank cards or signs of companies among them, on purpose.

At most 64 controls, and together at most 40% of the screen, so that nobody can be locked out of their own computer.

**Events**

- `down`, `move`, `up` `{"control", "touch", "x", "y"}`: `touch` is the finger. `x` and `y` are how far the finger is from where the control's middle was
  when it went down, in the desktop's units. A finger stays with its control until it lifts, also when it slides off or the control goes.
- `cancel` `{"touch"}`: the desktop took the finger, as for a system gesture. Treat it as an `up` that should do nothing.
- `size` `{"w", "h"}`: the size of the screen, once at the start and when it changes.

## `keys/1`: press keys

Permission: `keys`. Presses keys in the program that is in use.

- **`press`** `{"key": "W"}` and **`release`** `{"key": "W"}`
- **`release-all`**

Keys are named by where they are on a US keyboard: `A` to `Z`, `0` to `9`, `F1` to `F12`, `Up`, `Down`, `Left`, `Right`, `Enter`, `Space`, `Tab`,
`Escape`, `Backspace`, `Delete`, `Insert`, `Home`, `End`, `PageUp`, `PageDown`, `Shift`, `Ctrl`, `Alt`, `CapsLock`, and `-` `=` `[` `]` `;` `'` `` ` `` `\` `,` `.` `/`.

**A key can only be pressed while a finger is on one of the extension's own controls**, or a quarter of a second after. One touch is
good for four different keys, pressed as often as you like: a stick needs four, and so does Ctrl+Shift+Alt with a key. Otherwise the answer is `not-now`. This keeps an extension from typing by itself; a macro player would need another API, with its own permission.

Refused always: the Super key, and what Ctrl+Alt does with the function keys, Delete and Backspace.

Keys still held are released when the extension ends, crashes, is switched off, or loses the permission.

## `pointer/1`: the mouse

Permission: `pointer`. Moves the pointer, clicks and scrolls. New in version 0.3 of the package `zohara-extensions`.

- **`move`** `{"x": 3.5, "y": -2}`: this far to the right and down, in the desktop's units, at most 1000 each way. A game that holds the pointer still gets it too.
- **`press`** and **`release`** `{"button": "left"}`: `left`, `right`, `middle`, `back` or `forward`
- **`scroll`** `{"y": 1}`: steps of the wheel, to the right (`x`) and down (`y`), at most 10
- **`release-all`**

As with keys, **all of it works only while a finger is on one of the extension's own controls**, or a quarter of a second after; otherwise the answer is `not-now`. Buttons
still held are released when the extension ends, crashes, is switched off, or loses the permission.

- When the person uses a real mouse on a control instead of a finger, nothing happens: the pointer is then on the control, and moving it would move that "finger".
- A click while the pointer is over one of the controls reaches that control and not the program below, and is ignored.
- Plasma and Sway look for what is under the pointer only when no finger is on the screen. A click made while a finger is still down goes to the window that the pointer was
  over when the finger came down. Zohara's own desktop has no such limit.

## `text/1`: boxes with writing

Permission: `text`. For sentences rather than labels: messages, notes, numbers that change. A box only shows. Clicks and touches go through it to the program
below, whatever is in it, and it never gets the keyboard. To let the person do something with it, put a control of `overlay/1` beside it.

**`show`** `{"boxes": [Box, …]}` puts these on the screen in place of the ones before. An empty list takes them away.

| Field | | |
| --- | --- | --- |
| `x`, `y` | 0 to 1 | Where the middle is, as a part of the screen, when the box is full. A box is moved to be wholly on it |
| `w`, `h` | 120 to 800, 40 to 1000 | Its width, and the most it may be high. It is only as high as its lines need |
| `hold` | `top`, `bottom` | The edge that stays where it is while there is little in the box. Left out: `top` |
| `size` | 11 to 32 | Of the letters. Left out: 15 |
| `opacity` | 0.2 to 1 | Of what is behind the letters; the letters are always solid. Left out: 0.5 |
| `lines` | up to 40 | `{"lead", "colour", "text"}`, the oldest first |

`lead` (up to 40 characters) is written strongly at the start of a line, in `colour`: `plain`, `amber`, `green`, `blue`, `coral`, `violet` or `teal`. `text` has
up to 300 characters, and is broken into as many rows as it needs. When there is no room for all lines, the first ones are left out. Every language works, from
the left and from the right, and emoji too, as far as the system has the letters. Line ends and other control characters are refused, and so are those that turn the
direction of the writing around them.

At most 4 boxes, and together at most 25% of the screen. The host writes the extension's name on each.

**Event** `size` `{"w", "h"}`, as in `overlay/1`. An extension that has both hears `overlay/1.size` alone.

## `network/1`: speak with servers

Permission: `network`. The servers have to be in `extension.json`, by name, with the port unless it is 443:

```json
"needs": { "network": 1 },
"hosts": ["api.example.org", "irc.example.org:6697"]
```

The host makes the connection and encrypts it (TLS 1.2 or newer), and checks that the server's certificate is made out to that name. What is said inside is up to
the extension: the host does not know HTTP or anything else.

- **`open`** `{"link": "a", "host": "api.example.org"}` begins to connect. `link` is the extension's own name for the connection, 1 to 32 characters.
- **`send`** `{"link": "a", "data": "aGVsbG8="}` sends up to 32 KB, in base64. It may come right after `open`, and waits until the connection is there.
- **`close`** `{"link": "a"}`

**Events**

- `opened` `{"link"}`
- `data` `{"link", "data"}`: something arrived, in base64. Where one piece ends says nothing: a sentence can come in two.
- `closed` `{"link", "why"}`: it ended, or could not be made. `why` is `null` when the server simply ended it. After `close` there is no event.

At most 4 connections at a time, and about 400 KB a second for each. When the permission is taken back, all of them end at once.

Refused: servers that are not in `hosts`, bare addresses, and names that lead to this computer or to something else in the house. An extension cannot have
`network` together with `keys` or `pointer` ([why](PERMISSIONS.md#network-use-the-internet)).
