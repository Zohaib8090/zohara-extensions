"""A keyboard for a desktop without one, for tests/key-sounds.sh. keyboard.py WIRE-FOLDER PIPE KEYMAP: reads `down CODE` and `up CODE` from the pipe, with the
numbers of Linux's input-event-codes.h. For the desktop in the window it is a real keyboard. It speaks Wayland with the small helper of zohara-desktop's
own tests (compositor/vm/guest/wire.py)."""
import os, sys, time

sys.path.insert(0, sys.argv[1])
from wire import Wire, u

w = Wire('/dev/stderr')
seat, manager, keyboard = w.bind('wl_seat', 1), w.bind('zwp_virtual_keyboard_manager_v1', 1), w.new()
w.send(manager, 0, u(seat, keyboard))
text = open(sys.argv[3], 'rb').read() + b'\0'
fd = os.memfd_create('keymap')
os.write(fd, text)
w.send(keyboard, 0, u(1, len(text)), [fd])
held = set()

def command(line):
    way, code = line.split()
    code = int(code)
    held.add(code) if way == 'down' else held.discard(code)
    w.send(keyboard, 1, u(int(time.monotonic() * 1000), code, int(way == 'down')))
    # Super, the only modifier that is needed
    w.send(keyboard, 2, u(64 if 125 in held else 0, 0, 0, 0))

w.roundtrip()
w.run(sys.argv[2], command)
