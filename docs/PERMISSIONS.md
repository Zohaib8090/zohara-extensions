# Permissions, and what could go wrong

A new extension may do nothing. The person allows each permission in Settings, and can take it back at any time; it stops at once, without
a restart. The host checks every single call.

## Who we protect against

An extension that was made to do harm, or one that was taken over, on a computer whose owner allowed it one thing and not another. Not: a
program that already runs outside the sandbox as the same person. That one could change `extensions.json` itself, as it could change any file of theirs.

## The sandbox

`bubblewrap` starts each extension with nothing but the system's programs and libraries to read, its own folder, and `/data` to write. No network, no
home folder, no display, no sound, no D-Bus, no view of other processes, and an empty environment. Without `bubblewrap` nothing is started.

What is left: a hole in the Linux kernel, a full disk or a busy processor ([not decided](NEXT.md)).

## Each permission

### `overlay`: show controls on the screen

| Could try to | What stops it |
| --- | --- |
| Copy a password window | Only simple shapes with short labels, and no icon of a lock, a password, a bank card or a company; it never gets the keyboard |
| Cover the screen so that nothing else can be used | 40% at most, checked by the host |
| Catch touches meant for a program | Only touches on a visible control are taken. An `opacity` under 0.2 is refused, so there are no invisible ones |
| Learn what you type | It does not see keys, nor touches elsewhere |

What stays possible: a control that sits on top of a real button and takes its touches. You can see it, and the switch in Settings ends it.

### `keys`: press keys

This is the strongest one here. **Whoever can press keys can type a command into a terminal**, so it is worded that way in Settings.

| Could try to | What stops it |
| --- | --- |
| Type while you are not looking | Keys only work while your finger is on its control |
| Type a whole command in one touch | Four different keys for each touch |
| Type on the lock screen | The lock screen is above every control, so there is no touch, and without a touch no key |
| Leave a key stuck | The host remembers what is held and releases it |
| Close the session or open a console | Super and the Ctrl+Alt combinations are refused |

A key may stay down after the finger has lifted, as with a switch for running. The control shows it, and hiding the controls, turning the extension off or
taking the permission back lets go.

What stays possible: a dishonest extension can press other keys than its label says, a few with each touch.

### `pointer`: move the pointer and click

**Whoever can click can say yes to a question on the screen**, so it is a permission of its own, and Settings says that a click can confirm things.

| Could try to | What stops it |
| --- | --- |
| Click while you are not looking | It only works while your finger is on its control |
| Unlock or answer for you | Nothing works on the lock screen. On Zohara's own desktop it cannot press while the password dialog or the picker of a screen share is open |
| Leave a button stuck | The host remembers what is held and releases it, and so does the desktop |

What stays possible: a dishonest extension can click somewhere else than you meant while your finger is on its control.

### `key-sounds`: play a sound for each key

A program that hears every key is a keylogger, so here **the extension hears nothing at all**. It names its sounds, and the host plays them. What each side knows:

| | Knows about a key press |
| --- | --- |
| The extension | Nothing, not even that there was one |
| The host | That a key went down or up, whether it was Space, Enter or another, and whether it was on the screen. It keeps none of it, and has no word for more: [three letters](../crates/protocol/src/key_sounds.rs) |
| The compositor | The key, as always. It stays there |

| Could try to | What stops it |
| --- | --- |
| Learn what you type | It is told nothing, and has no sound system, no microphone and no network to find out |
| Give every key its own sound, so that a recording tells them apart | There are lists for Space, Enter and all others, and chance picks from them |
| Learn how long a password is, by ear | Nothing is said, so nothing sounds, on the lock screen, in the password dialog, and in every box that its program marks as a password or PIN |
| Play files of yours | Only from its own folder, also through links |

What stays possible: somebody near you hears that you type and how fast, as with a loud keyboard. The desktop cannot recognise a password in a terminal (`sudo`) or in most
programs made for X11, so the keys sound there too, without saying which.

**Only on Zohara's own desktop.** Its compositor can say that little. Plasma and the others tell an ordinary program nothing of the keys, and the ways around that (reading the keyboard's device
as an administrator, or a plugin in KWin) give every key, passwords too. That is not worth a sound.

## For later: seeing all input

Zohara Extensions is meant to allow taking input too, and that needs its own API with its own permission. Seeing every key means seeing every password. Before
it is built, these have to hold:

- It names the keys or the device it wants, and gets those only: "the side buttons of the mouse", "F13". Everything else is a second, separate permission with a plain warning.
- Nothing while a password box is in use or the screen is locked.
- A way out that no extension can take: Super+Escape gives everything back, as it does for games now.
- A sign in the bar for as long as it lasts.

## For later: the microphone

- The host opens the microphone and hands over the sound; the extension never reaches the sound system, so stopping it always works.
- The orange dot that Zohara already shows names the extension, not the host.
- Only while the extension is doing something you can see, unless "in the background" is allowed too.
- With no network in the sandbox, sound cannot leave the computer. An extension that asks for both microphone and network has to say so in one sentence in Settings:
  "Can listen and send what it hears".

That last rule holds in general: what two permissions can do *together* is said to the person, not left for them to work out.
