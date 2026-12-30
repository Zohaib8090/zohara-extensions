#!/usr/bin/python3
"""Makes the sounds of the extension Key sounds: extensions/key-sounds/sounds/SET/*.wav

No recordings: every sound is worked out here, as the parts that make it in the real thing. Something hits something, which rings
at a few pitches that die away (`ring`), with a short hiss of the hit itself (`hiss`). Run it again after a change:

  python3 scripts/key-sounds.py              writes the files
  python3 scripts/key-sounds.py demo DIR     writes a line of typing with each set, to listen to
"""
import math, random, struct, sys, wave
from pathlib import Path

RATE = 48000
TO = Path(__file__).resolve().parent.parent / "extensions/key-sounds/sounds"


class Sound:
    def __init__(self, seconds, seed):
        self.s = [0.0] * int(RATE * seconds)
        self.r = random.Random(seed)

    def near(self, value, part):
        return value * (1 + self.r.uniform(-part, part))

    def ring(self, at, pitches, loud=1.0, rise=0.0004):
        """`pitches`: how high (Hz), how long until it has almost gone (ms), how loud."""
        for hz, ms, amp in pitches:
            hz, amp = self.near(hz, 0.025), self.near(amp, 0.15) * loud
            fall, start, turn = ms / 1000 / 4.6, int(at / 1000 * RATE), self.r.uniform(-0.4, 0.4)
            for i in range(start, len(self.s)):
                t = (i - start) / RATE
                e = math.exp(-t / fall)
                if e < 1e-4:
                    break
                self.s[i] += amp * min(1, t / rise) * e * math.sin(2 * math.pi * hz * t + turn)

    def hiss(self, at, low, high, ms, loud):
        """Noise between two pitches that dies away."""
        fall, start = ms / 1000 / 4.6, int(at / 1000 * RATE)
        a, b = 1 - math.exp(-2 * math.pi * high / RATE), 1 - math.exp(-2 * math.pi * low / RATE)
        l1 = l2 = h1 = h2 = 0.0
        loud *= self.near(1, 0.12) * 1.8
        for i in range(start, len(self.s)):
            t = (i - start) / RATE
            e = math.exp(-t / fall)
            if e < 1e-4:
                break
            l1 += a * (self.r.uniform(-1, 1) - l1)
            l2 += a * (l1 - l2)
            h1 += b * (l2 - h1)
            h2 += b * (l2 - h1 - h2)
            self.s[i] += loud * min(1, t / 0.0002) * e * (l2 - h1 - h2)

    def drop(self, at, low, high, ms, loud):
        """A pitch that climbs, as a bubble closing under water does."""
        fall, start, angle = ms / 1000 / 4.6, int(at / 1000 * RATE), 0.0
        low, high = self.near(low, 0.12), self.near(high, 0.12)
        for i in range(start, len(self.s)):
            t = (i - start) / RATE
            e = math.exp(-t / fall)
            if e < 1e-4:
                break
            angle += 2 * math.pi * (low + (high - low) * (1 - math.exp(-t * 28))) / RATE
            self.s[i] += loud * min(1, t / 0.003) * e * math.sin(angle)


def clicky(k, s):
    big = {"other": 1.0, "space": 0.72, "enter": 0.85}[k.kind]
    if k.down:
        s.hiss(0, 3000, 9500, 7, 0.75)
        s.ring(0, [(4150, 9, 0.35), (5900, 6, 0.22)])
        at = s.near(11, 0.15)
        s.hiss(at, 700, 5200, 14, 0.8)
        s.ring(at, [(235 * big, 48, 0.34), (610 * big, 32, 0.3), (1480 * big, 17, 0.26), (2550 * big, 11, 0.2)])
    else:
        s.hiss(0, 2600, 9000, 6, 0.55)
        s.ring(0, [(4600, 7, 0.2)])
        at = s.near(8, 0.15)
        s.hiss(at, 1100, 6000, 9, 0.5)
        s.ring(at, [(840 * big, 22, 0.17), (2150 * big, 11, 0.17), (3300 * big, 8, 0.1)])


def deep(k, s):
    big = {"other": 1.0, "space": 0.68, "enter": 0.82}[k.kind]
    if k.down:
        s.hiss(0, 250, 1900, 20, 0.75)
        s.ring(0, [(178 * big, 85, 0.55), (312 * big, 62, 0.5), (540 * big, 36, 0.3), (980 * big, 17, 0.16)], rise=0.0009)
    else:
        s.hiss(0, 500, 2600, 12, 0.45)
        s.ring(0, [(390 * big, 40, 0.24), (760 * big, 24, 0.2), (1420 * big, 12, 0.1)], rise=0.0007)


def soft(k, s):
    big = {"other": 1.0, "space": 0.75, "enter": 0.87}[k.kind]
    if k.down:
        s.hiss(0, 350, 3000, 13, 0.6)
        s.ring(0, [(270 * big, 34, 0.26), (690 * big, 18, 0.16)], rise=0.0016)
    else:
        s.hiss(0, 700, 3800, 8, 0.4)
        s.ring(0, [(620 * big, 16, 0.1)], rise=0.0012)


def spring(k, s):
    """The heavy keyboards of the eighties: a spring gives way inside, and goes on singing for a moment."""
    big = {"other": 1.0, "space": 0.7, "enter": 0.84}[k.kind]
    if k.down:
        s.hiss(0, 1600, 7500, 9, 0.9)
        s.ring(0, [(2320, 95, 0.12), (3470, 75, 0.09), (4980, 50, 0.05)])
        at = s.near(7, 0.2)
        s.hiss(at, 450, 4300, 17, 0.9)
        s.ring(at, [(205 * big, 62, 0.42), (470 * big, 42, 0.36), (1130 * big, 24, 0.28), (1900 * big, 15, 0.16)])
    else:
        s.hiss(0, 1300, 6500, 9, 0.65)
        s.ring(0, [(560 * big, 30, 0.22), (1350 * big, 18, 0.2), (2450, 70, 0.07), (3600, 50, 0.05)])


def typewriter(k, s):
    if not k.down:
        s.hiss(0, 900, 5200, 9, 0.35)
        s.ring(0, [(710, 24, 0.12), (1680, 16, 0.12), (2900, 22, 0.05)])
        return
    if k.kind == "other":
        # the levers start, then the type hits the paper on its roller, and falls back
        s.hiss(0, 1500, 5000, 7, 0.22)
        s.ring(0, [(1250, 14, 0.08)])
        at = s.near(17, 0.12)
        s.hiss(at, 900, 8500, 15, 1.35)
        s.ring(at, [(215, 58, 0.46), (655, 38, 0.34), (1540, 30, 0.24), (2870, 42, 0.13), (4300, 26, 0.09)])
        s.hiss(at + s.near(34, 0.12), 1200, 5200, 10, 0.24)
        return
    # the carriage goes one tooth on
    s.hiss(0, 500, 3800, 15, 0.75)
    s.ring(0, [(165, 72, 0.42), (430, 44, 0.32), (1080, 24, 0.2)])
    if k.kind == "space":
        s.hiss(s.near(26, 0.1), 1600, 6500, 8, 0.45)
        s.ring(26, [(2050, 20, 0.12)])
        return
    # the lever turns the roller, and the bell
    for n in range(4):
        s.hiss(16 + n * 15, 1700, 6500, 7, 0.4)
        s.ring(16 + n * 15, [(1900, 11, 0.12), (980, 14, 0.09)])
    s.ring(84, [(2093, 780, 0.26), (4210, 520, 0.12), (6120, 300, 0.05), (2101, 700, 0.1)], rise=0.001)


def wood(k, s):
    big = {"other": 1.0, "space": 0.67, "enter": 0.8}[k.kind]
    if k.down:
        big *= s.r.choice([0.94, 1.0, 1.06])
        s.hiss(0, 900, 4200, 5, 0.4)
        s.ring(0, [(610 * big, 68, 0.62), (1690 * big, 28, 0.24), (3150 * big, 12, 0.1)], rise=0.0008)
    else:
        s.hiss(0, 900, 3600, 4, 0.2)
        s.ring(0, [(930 * big, 30, 0.2), (2400 * big, 12, 0.07)], rise=0.0008)


def drops(k, s):
    big = {"other": 1.0, "space": 0.66, "enter": 0.8}[k.kind]
    if k.down:
        s.drop(0, 480 * big, 1080 * big, 95, 0.6)
        if k.kind != "other":
            s.drop(70, 620 * big, 1500 * big, 70, 0.3)
    else:
        s.drop(0, 900 * big, 1500 * big, 40, 0.18)


# the maker, how long it lasts at most, and how loud beside the others
SETS = {"clicky": (clicky, 0.16, 1.0), "deep": (deep, 0.2, 1.0), "soft": (soft, 0.14, 0.62), "spring": (spring, 0.22, 1.05),
        "typewriter": (typewriter, 0.22, 1.1), "wood": (wood, 0.16, 0.9), "drops": (drops, 0.26, 0.85)}
# how many of each, so that the same one is not heard twice in a row
KEYS = {("down", "other"): 6, ("up", "other"): 4, ("down", "space"): 2, ("up", "space"): 2, ("down", "enter"): 2, ("up", "enter"): 2}


class Key:
    def __init__(self, down, kind):
        self.down, self.kind = down, kind


def loudness(s):
    """The loudest 10 ms, as the ear takes a short sound: low pitches count for less."""
    b, low, best, run, block = 1 - math.exp(-2 * math.pi * 500 / RATE), 0.0, 0.0, 0.0, RATE // 100
    squares = []
    for v in s:
        low += b * (v - low)
        squares.append((v - 0.65 * low) ** 2)
    for i, q in enumerate(squares):
        run += q - (squares[i - block] if i >= block else 0)
        best = max(best, run)
    return math.sqrt(best / block)


def made(name):
    make, seconds, loud = SETS[name]
    out = {}
    for (way, kind), count in KEYS.items():
        for n in range(1, count + 1):
            bell = name == "typewriter" and (way, kind) == ("down", "enter")
            s = Sound(1.0 if bell else seconds, f"{name} {way} {kind} {n}")
            make(Key(way == "down", kind), s)
            out[f"{way}-{kind}-{n}"] = s.s
    downs = [loudness(s) for n, s in out.items() if n.startswith("down-other")]
    scale = 0.17 * loud / (sum(downs) / len(downs))
    for n, s in out.items():
        s = [v * scale for v in s]
        peak = max(abs(v) for v in s)
        # a very sharp one is bent a little and not cut off
        if peak > 0.85:
            s = [math.tanh(v * 1.1) / math.tanh(peak * 1.1) * 0.85 for v in s]
        last = max(i for i, v in enumerate(s) if abs(v) > 0.0006)
        s = s[:last + 1]
        fade = min(len(s), RATE // 200)
        for i in range(fade):
            s[-1 - i] *= i / fade
        out[n] = s
    return out


def save(file, s):
    file.parent.mkdir(parents=True, exist_ok=True)
    with wave.open(str(file), "wb") as w:
        w.setparams((1, 2, RATE, 0, "NONE", ""))
        w.writeframes(b"".join(struct.pack("<h", round(max(-1, min(1, v)) * 32767)) for v in s))


def demo(name, sounds, text="the quick brown fox\njumps over it\n"):
    r, at, out = random.Random(name), 0.15, [0.0] * int(RATE * 7)
    last = None
    for c in text:
        kind = {" ": "space", "\n": "enter"}.get(c, "other")
        n = r.choice([i for i in range(1, KEYS["down", kind] + 1) if (kind, i) != last])
        last = (kind, n)
        for way, t, i in (("down", at, n), ("up", at + r.uniform(0.075, 0.11), r.randint(1, KEYS["up", kind]))):
            for j, v in enumerate(sounds[f"{way}-{kind}-{i}"]):
                out[int(t * RATE) + j] += v * r.uniform(0.98, 1.0)
        at += r.uniform(0.1, 0.17) + (0.45 if c == "\n" else 0.03 if c == " " else 0)
    return out[:int((at + 0.5) * RATE)]


if __name__ == "__main__":
    for name in SETS:
        sounds = made(name)
        if sys.argv[1:2] == ["demo"]:
            save(Path(sys.argv[2]) / f"{name}.wav", demo(name, sounds))
            continue
        for key, s in sounds.items():
            save(TO / name / f"{key}.wav", s)
