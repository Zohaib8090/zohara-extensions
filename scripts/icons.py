#!/usr/bin/env python3
"""Makes crates/protocol/src/icons.txt from Tabler Icons (MIT, https://github.com/tabler/tabler-icons).

usage: npm pack @tabler/icons && tar xzf tabler-icons-*.tgz && scripts/icons.py package > crates/protocol/src/icons.txt

To add an icon, put its name into a group below. A = B gives Tabler's B the name A. A group has at most 40: that is a page in Touch controls.
Left out on purpose: locks, passwords, bank cards, and signs of companies. An extension must not be able to look like something it is not.
"""
import math
import pathlib
import re
import sys

GROUPS = {
    "Arrows": """up=chevron-up down=chevron-down left=chevron-left right=chevron-right move=arrows-move
        double-up=chevrons-up double-down=chevrons-down double-left=chevrons-left double-right=chevrons-right
        arrow-up arrow-down arrow-left arrow-right arrow-up-left arrow-up-right arrow-down-left arrow-down-right
        arrow-back-up arrow-forward-up arrow-big-up arrow-big-down arrow-big-left arrow-big-right arrow-bar-to-up arrow-bar-to-down
        arrows-horizontal arrows-vertical arrows-maximize arrows-minimize arrows-shuffle rotate rotate-clockwise refresh
        caret-up caret-down caret-left caret-right switch-horizontal switch-vertical corner-down-left""",
    "Moves": """run run-sprint walk swimming parachute karate play-football play-basketball play-volleyball
        ski-jumping skateboarding snowboarding kayak bike climb=stairs-up descend=stairs-down stairs ladder
        jump=arrow-bounce crouch=arrow-bar-down stretching yoga treadmill barbell shoe hand-stop hand-grab hand-finger
        thumb-up thumb-down door-enter door-exit eye eye-off ear gymnastics ball-football ball-basketball ball-tennis""",
    "Fight": """sword swords axe bow bomb shield shield-half shield-bolt shield-heart target target-arrow crosshair focus-2
        flame bolt skull ghost explosion=confetti spiral hammer pick shovel tools slice wand sparkles
        circle-dot viewfinder zoom-in zoom-out reload repeat flag flag-2 military-award radar radioactive biohazard""",
    "Things": """backpack heart heart-plus first-aid-kit pill bottle potion=flask flask-2 meat apple egg cookie bread
        treasure-chest diamond coin coins gift box package shopping-bag map map-pin compass book notebook scroll=script
        bulb lamp campfire tent fish carrot plant leaf trees feather crown trophy""",
    "Vehicles": """steering-wheel car car-4wd bus truck tractor motorbike scooter train plane plane-departure plane-arrival helicopter rocket
        ship speedboat sailboat submarine ufo tank gas-station engine gauge manual-gearbox car-fan bell-ringing horn=speakerphone
        wind propeller anchor parking traffic-lights road wheel tir forklift crane car-turbine drone""",
    "Media": """player-play player-pause player-stop player-record player-skip-back player-skip-forward player-track-prev player-track-next
        player-eject volume volume-2 volume-off microphone microphone-off music headphones camera camera-off photo video screenshot
        message messages phone mood-smile mood-angry mood-happy speakerphone broadcast device-tv device-speaker
        guitar-pick piano metronome vinyl wave-sine equalizer=adjustments brightness-up brightness-down""",
    "Work": """copy cut paste=clipboard trash pencil eraser brush color-picker bucket=bucket-droplet highlight search zoom-reset
        device-floppy folder file printer download upload share link home settings adjustments-horizontal
        layers-difference crop resize ruler grid-dots layout-grid select=marquee-2 text-size bold italic underline list calendar clock
        plus minus check""",
    "Signs": """menu=menu-2 close=x circle square triangle hexagon star star-half cross=letter-x
        letter-a letter-b letter-x letter-y letter-l letter-r number-1 number-2 number-3 number-4
        dots dots-vertical question-mark exclamation-mark info-circle alert-triangle ban moon sun snowflake cloud droplet
        paw cat dog user users robot device-gamepad device-gamepad-2 infinity""",
}

# Drawn for Zohara: Tabler has none that says which button of a mouse.
MOUSE = "M12 3C15.31 3 18 5.69 18 9L18 15C18 18.31 15.31 21 12 21C8.69 21 6 18.31 6 15L6 9C6 5.69 8.69 3 12 3Z"
OWN = {
    "mouse-left": MOUSE + "M6 11L18 11M12 3L12 11M9 6L9 9",
    "mouse-right": MOUSE + "M6 11L18 11M12 3L12 11M15 6L15 9",
    "mouse-middle": MOUSE + "M12 6L12 10",
    "wheel-up": MOUSE + "M9 9L12 6L15 9M12 6L12 13",
    "wheel-down": MOUSE + "M9 10L12 13L15 10M12 6L12 13",
    "pointer": "M5 3L19 12L12.5 13.5L9.5 20Z",
    "trackpad": "M4 4L20 4L20 20L4 20ZM4 15L20 15M12 15L12 20",
}


def numbers(text):
    return re.findall(r"[a-zA-Z]|-?(?:\d*\.\d+|\d+\.?)(?:e-?\d+)?", text)


def arc(x0, y0, rx, ry, turn, large, sweep, x, y):
    """The curves of an arc, after the SVG specification, F.6."""
    if (x0, y0) == (x, y):
        return
    if not rx or not ry:
        yield x0, y0, x, y, x, y
        return
    rx, ry, phi = abs(rx), abs(ry), math.radians(turn)
    c, s = math.cos(phi), math.sin(phi)
    dx, dy = (x0 - x) / 2, (y0 - y) / 2
    u, v = c * dx + s * dy, -s * dx + c * dy
    grow = (u / rx) ** 2 + (v / ry) ** 2
    if grow > 1:
        rx, ry = rx * math.sqrt(grow), ry * math.sqrt(grow)
    below = (rx * v) ** 2 + (ry * u) ** 2
    k = math.sqrt(max(0, ((rx * ry) ** 2 - below) / below)) * (-1 if large == sweep else 1)
    mu, mv = k * rx * v / ry, -k * ry * u / rx
    cx, cy = c * mu - s * mv + (x0 + x) / 2, s * mu + c * mv + (y0 + y) / 2
    a = math.atan2((v - mv) / ry, (u - mu) / rx)
    b = math.atan2((-v - mv) / ry, (-u - mu) / rx) - a
    if sweep and b < 0:
        b += math.tau
    if not sweep and b > 0:
        b -= math.tau
    parts = max(1, math.ceil(abs(b) / (math.pi / 2) - 1e-6))
    step = b / parts
    t = 4 / 3 * math.tan(step / 4)

    def at(p, q):
        return c * rx * p - s * ry * q + cx, s * rx * p + c * ry * q + cy

    for n in range(parts):
        e, f = a + n * step, a + (n + 1) * step
        yield (*at(math.cos(e) - t * math.sin(e), math.sin(e) + t * math.cos(e)),
               *at(math.cos(f) + t * math.sin(f), math.sin(f) - t * math.cos(f)), *at(math.cos(f), math.sin(f)))


def plain(d):
    """The same path with only M, L, C and Z, from the corner of the picture."""
    out, todo = [], re.findall(r"[a-zA-Z][^a-zA-Z]*", d)
    x = y = sx = sy = 0.0
    handle, before = None, ""

    def put(letter, *values):
        out.append(letter + " ".join(f"{round(v, 2):g}" for v in values))

    for piece in todo:
        c, rest = piece[0], piece[1:]
        if c in "aA":
            # the two flags may stand together with what follows them
            n = r"\s*,?\s*(-?(?:\d*\.\d+|\d+\.?))"
            v = [float(i) for m in re.findall(n * 3 + r"\s*,?\s*([01])\s*,?\s*([01])" + n * 2, rest) for i in m]
        else:
            v = [float(i) for i in numbers(rest)]
        size = {"m": 2, "l": 2, "h": 1, "v": 1, "c": 6, "s": 4, "q": 4, "t": 2, "a": 7, "z": 0}[c.lower()]
        if c in "zZ":
            out.append("Z")
            x, y = sx, sy
            handle, before = None, c
            continue
        assert v and len(v) % size == 0, (d, piece)
        for i in range(0, len(v), size):
            p, (ox, oy) = v[i:i + size], ((x, y) if c.islower() else (0, 0))
            k = c.lower()
            if k == "m" and i:
                k = "l"
            new = None
            if k in "ml":
                x, y = p[0] + ox, p[1] + oy
                if k == "m":
                    sx, sy = x, y
                put(k.upper(), x, y)
            elif k in "hv":
                x, y = (p[0] + ox, y) if k == "h" else (x, p[0] + oy)
                put("L", x, y)
            elif k in "cs":
                if k == "s":
                    first = handle if before in "cs" and handle else (x, y)
                    p = [first[0] - ox, first[1] - oy, *p]
                p = [n + (ox, oy)[j % 2] for j, n in enumerate(p)]
                put("C", *p)
                x, y = p[4:]
                new = (2 * x - p[2], 2 * y - p[3])
            elif k in "qt":
                if k == "t":
                    bend = handle if before in "qt" and handle else (x, y)
                    ex, ey = p[0] + ox, p[1] + oy
                else:
                    bend, ex, ey = (p[0] + ox, p[1] + oy), p[2] + ox, p[3] + oy
                put("C", x + (bend[0] - x) * 2 / 3, y + (bend[1] - y) * 2 / 3, ex + (bend[0] - ex) * 2 / 3, ey + (bend[1] - ey) * 2 / 3, ex, ey)
                x, y = ex, ey
                new = (2 * x - bend[0], 2 * y - bend[1])
            elif k == "a":
                tx, ty = p[5] + ox, p[6] + oy
                for curve in arc(x, y, p[0], p[1], p[2], p[3], p[4], tx, ty):
                    put("C", *curve)
                x, y = tx, ty
            else:
                raise SystemExit(f"{c} is not known: {d}")
            handle, before = new, k
    return "".join(out)


def main():
    folder = pathlib.Path(sys.argv[1]) / "icons" / "outline"
    print("# Made by scripts/icons.py from Tabler Icons. Copyright (c) 2020-2026 Paweł Kuna, MIT License: see icons-license.txt.")
    seen, missing = set(), []
    for group, names in GROUPS.items():
        print(f"= {group}")
        count = 0
        for name in names.split():
            name, _, theirs = name.partition("=")
            theirs = theirs or name
            file = folder / f"{theirs}.svg"
            if name in seen or not file.exists():
                missing.append(f"{group}: {name}" + (" twice" if name in seen else ""))
                continue
            seen.add(name)
            count += 1
            text = file.read_text()
            other = set(re.findall(r"<(\w+)", text)) - {"svg", "path"}
            assert not other, (name, other)
            paths = [d for d in re.findall(r'<path[^>]*\bd="([^"]+)"', text) if d != "M0 0h24v24H0z"]
            print(name, "".join(map(plain, paths)))
        assert count <= 40, (group, count)
        print(group, count, file=sys.stderr)
    print("= Mouse")
    for name, path in OWN.items():
        assert name not in seen, name
        print(name, path)
    print("not there:", missing, file=sys.stderr)


main()
