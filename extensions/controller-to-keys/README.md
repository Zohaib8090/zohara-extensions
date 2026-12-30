# Controller to keys

The buttons and sticks of a game controller press the keys you choose, move the pointer and click, for games that only know a keyboard and a mouse.

It works right away: the left stick is W A S D, the right one looks around, the triggers are the two mouse buttons.

## Change it

Open the picture of the controller with the small button at the top of the screen, with the button in the middle of the controller (Guide, PS or Home), or by
holding View and Menu together for a second. While it is open the controller presses nothing. Then **press the button you want to change**, or click it on the picture.

- **A button** gets a key, a click, a step of the wheel, or a key together with Shift, Ctrl or Alt. It can hold it, keep it down until the next press, repeat it, or press
  it once. The arrows of the cross and the two triggers are buttons too; for the triggers you choose how far to pull.
- **A stick** presses four keys, in 8 ways or in 4, or moves the pointer, or turns the wheel, or does nothing. **Rest** is how far it has to go before it counts: more of it helps
  when an old stick does not come back to the middle. For the pointer there is the speed, **Fine middle** for aiming, and **Up is down**.
- **Sets**, up to 8, one for each game. A new one begins as Shooter, Minecraft, Racing, Arrow keys, Old games or Desktop. A button can change to the next set.
- **Turn off** leaves the controller to games that know it. Do this before you play one: it would get both.
- **Options**: **Other apps: Hear nothing** keeps the controller from other programs. **Small button: Hidden** takes the button from the screen while a controller is connected.

It is all kept in `sets.json`, in the extension's own folder (`~/.local/share/zohara/extensions/os.zohara.controller-to-keys/`).

## Which controllers

Those that Linux itself knows as a controller, on a cable or over Bluetooth: Xbox and the many made like them, PlayStation 4 and 5, Nintendo Switch Pro, 8BitDo. The picture shows
the names that are printed on yours. One without a name works too; if its buttons are in the wrong places on the picture, pressing one still opens the right page.
What was really tried is in [NEXT.md](../../docs/NEXT.md#what-was-tried).

Not yet: vibration, tilting the controller, the touchpad of a PlayStation controller, and a second player with other keys.

**Steam** has its own way to make a controller into keys and does it on the desktop too. With both, everything happens twice: turn one of them off.

## For who looks inside

`app.rs` decides, without a screen, a controller or a clock, so its tests are quick. `sets.rs` is what can be chosen and the file, `pages.rs` what is on the screen, `names.rs` what it is
called. `main.rs` only passes things on.
