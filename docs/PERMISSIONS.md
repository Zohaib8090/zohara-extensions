# Permissions, and what could go wrong

Every extension declares what it uses in its `extension.json`: `needs`, `can-use`, and `hosts` for the internet. There is no second file: a separate list
could say something else than the one the host goes by.

1. **Before the installation** the Store shows that list, before the password and before anything is downloaded. The build copies the declaration onto the package
   as `provides` (`zohara-needs-keys=1`), so it is in the package list that the computer already has. Cancel installs nothing. What `can-use` names can be left out there.
2. **Installed is not on.** The extension stays off until it is turned on in Settings. Settings does not ask again about what the Store asked; it asks about an extension
   that came another way.
3. **An update that asks for more** does not get it. The extension goes on with what it had, and Settings says so until it is decided.
4. **At any time** a permission can be taken back in Settings; it stops at once, without a restart. The host checks every single call.

**What is not declared is refused**, in two places. `zohara-extensions check` looks for the names of the calls in the program, and no package is made when one is there that
`extension.json` does not declare. A program could hide the name; so the host refuses every undeclared call while it runs, whatever is allowed in Settings.

What stays possible: an update that speaks with another server under the internet permission it already has. It is in the list of servers in Settings, but nobody is asked.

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

### `text`: show writing on the screen

| Could try to | What stops it |
| --- | --- |
| Look like a window that asks for a password | It takes no click, touch or key, and the host writes the extension's name on each box |
| Cover the screen | A quarter of it at most, and what is below still gets every click |
| Pass off a stranger's words as something else | Characters that end a line or turn the direction of the writing are refused |

What stays possible: a box that says something untrue. Extensions that show what strangers write have to expect this too.

### `network`: use the internet

The sandbox still has no network. The extension asks the host, and the host connects.

| Could try to | What stops it |
| --- | --- |
| Speak with anybody | Only with the servers in its `extension.json`, by name, checked for every connection |
| Reach the router or another device in the house | Only encrypted connections to a name with a certificate, and never to an address that is not on the internet |
| Be told lies by somebody on the way | The certificate has to be good and made out to that name |
| Fill the computer with data | Four connections, about 400 KB a second each |

What stays possible: **it can send everything it knows to its servers.** By itself it knows little: its own folder, the size of the screen, and what is done with its
own controls. It gets more dangerous with each other permission, so:

**`network` does not go together with `keys` or `pointer`.** Whoever runs the server could then press keys or click on this computer from far away, even if only while a finger is on a
control. Such an extension is refused: `zohara-extensions check` says so, and the host does not start it. If one ever has a good reason, Settings first has to be able to say in
one sentence what the two do together.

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
