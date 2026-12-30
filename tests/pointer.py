"""A mouse for a desktop without one, for tests/keyboard-themes.sh. pointer.py WIRE-FOLDER PIPE: reads `move X Y`, `down` and `up` from the pipe. It speaks
Wayland with the small helper of zohara-desktop's own tests (compositor/vm/guest/wire.py)."""
import sys, time

sys.path.insert(0, sys.argv[1])
from wire import Wire, u

SIZE = (1280, 800)
LEFT = 0x110
w = Wire('/dev/stderr')
manager = w.bind('zwlr_virtual_pointer_manager_v1', 1)
mouse = w.new()
w.send(manager, 0, u(0, mouse))
now = lambda: int(time.monotonic() * 1000)

def command(line):
    what, *at = line.split()
    if what == 'move':
        w.send(mouse, 1, u(now(), int(at[0]), int(at[1]), *SIZE))
    else:
        w.send(mouse, 2, u(now(), LEFT, int(what == 'down')))
    w.send(mouse, 4)

w.roundtrip()
w.run(sys.argv[2], command)
