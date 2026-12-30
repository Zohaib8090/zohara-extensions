# Touch controls

Buttons, sticks and wheels on a touch screen that press the keys you choose, and trackpads that work as a mouse, for games and programs that only know a keyboard and a mouse.

- **Play**: everything between the controls works as always. A stick or a cross has eight directions.
- **Edit** (at the top): **Add** shows all kinds of controls. Drag a control to move it, or tap it to choose it. Then:
  - **Kind**: make it another kind. Keys that still make sense stay.
  - **Keys**: for a button one key, with Shift, Ctrl or Alt if you like. For the others, first which way, then its key.
  - **Icon**: one of over 300 pictures in place of the name of the key.
  - **Look**: four styles and ten colours, and what a button does: hold its key, keep it down until the next touch, repeat it quickly, or press it once.
    **Clearer** and **Stronger** are for all controls together.
  - The three round handles beside it: pull one for its width, one for its height, and the one at the corner for both.
  - **Size**: the same in steps, with the numbers. **Reset** gives the usual size, **Same kind** gives this size to every control of the kind, and
    **All smaller** and **All larger** change all controls together. They stop where the controls would cover too much of the screen.
  - **Copy** and **Remove**.
- **The button with three lines** hides everything but itself, and brings it back. Nothing stays pressed.

## Trackpads and clicks

You can have several trackpads, and each is set by itself: choose it in **Edit** and tap **Trackpad**.

- **Buttons**: a left button, a right one, both or none, and **where** they are: below, above, or at the left or right side.
- **One finger** and **Two fingers**: what a tap does, a left click, a right click or nothing.
- **Scrolling**: two fingers turn the wheel, and whether the page follows them.
- **Slower** and **Faster**: how far the pointer goes.

Tap and slide at once to drag, or hold a button with one finger and slide with another. Size, place, style and colour work as for every control.

Clicks are also there as buttons of their own (**Add**, then **Left button** or **Right button**), and every other control can have one: **Keys**, then **Mouse**, also
with Shift, Ctrl or Alt, and with the ways of a button: hold, stay down, repeat, once.

| Kinds | |
| --- | --- |
| Buttons | round, square, wide, tall, diamond, hexagon, octagon, shield, left and right trigger, pedal |
| Switch | keeps its key down until you tap it again |
| Four keys | stick, 4-way stick, D-pad, swipe pad (one press for each swipe), 4 buttons, key row |
| Mouse | trackpad, left and right button, scroll up and down |
| Two keys | wheel, side slider, throttle (stays where you put it), rocker |

It starts with a stick for W, A, S and D, and Space, Ctrl, E, R, Shift and Escape. There can be 24 controls. What you change is kept in `layout.json` in the extension's own folder.

It needs two permissions: to show controls, and to press keys. Without the second it says so at the top. For trackpads and clicks there is a third one, to move the pointer and click.
