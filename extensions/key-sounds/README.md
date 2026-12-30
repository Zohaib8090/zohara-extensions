# Key sounds

Each key press makes a sound, on the on-screen keyboard and on a real one. **Only on Zohara's own desktop**: [why](../../docs/PERMISSIONS.md#key-sounds-play-a-sound-for-each-key).

In Settings > Apps > Extensions > Key sounds:

| | |
| --- | --- |
| Sound | Clicky switch, Deep switch, Soft switch, Old computer keyboard, Typewriter, Wooden blocks, Water drops |
| Volume | On top of the volume of the computer |
| When a key comes up | A second, quieter sound |
| Space and Enter sound different | Also the typewriter's bell on Enter |
| Keyboards | All, only the on-screen one, or only real ones |

A change is heard with the next key. No key sounds the same twice in a row, by chance and not by which key it is.

## What it knows about your keys

Nothing. It tells the system which sounds to play, and the system plays them. It is not told that a key was pressed, so there is nothing it could keep or
send. There is no sound on the lock screen and in password boxes that the desktop can recognise. It cannot recognise one in a terminal (`sudo`) or in most programs
made for X11, so there you hear typing, as anyone in the room would with a loud keyboard.

## The sounds

All of them are worked out by [`scripts/key-sounds.py`](../../scripts/key-sounds.py) and are not recordings, so they come under this extension's own license, [MIT](LICENSE).

| Folder | Source | License |
| --- | --- | --- |
| `sounds/clicky`, `deep`, `soft`, `spring`, `typewriter`, `wood`, `drops` | `scripts/key-sounds.py` | MIT, Zohaib Baig |

To add a set, make a folder with files of one channel, 16 bits and 48000 a second, named `down-other-1.wav`, `up-space-1.wav` and so on, and name it in `extension.json`.
Write its source and license here.
