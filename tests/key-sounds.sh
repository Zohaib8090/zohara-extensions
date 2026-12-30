#!/bin/bash
# The key sounds on Zohara's own desktop, with its shell, on a screen that nobody sees and with a sound system that nobody hears: what would come out of the
# loudspeaker is recorded and measured. For a container: .github/workflows/key-sounds.yml puts the programs and the packages in /usr.
# usage: tests/key-sounds.sh DESKTOP-CHECKOUT FOLDER-FOR-PICTURES
set -eu
desktop=$(readlink -f "$1")
here=$(dirname "$(readlink -f "$0")")
mkdir -p "$2"; pictures=$(readlink -f "$2")
export HOME; HOME=$(mktemp -d)
export XDG_RUNTIME_DIR=$HOME/run XDG_CONFIG_HOME=$HOME/.config XDG_STATE_HOME=$HOME/.local/state
export LIBGL_ALWAYS_SOFTWARE=1 GSK_RENDERER=cairo NO_AT_BRIDGE=1
mkdir -p "$XDG_CONFIG_HOME/zohara" "$XDG_STATE_HOME/zohara"; mkdir -m700 "$XDG_RUNTIME_DIR"
choices=$XDG_CONFIG_HOME/zohara/extensions.json
eval "$(dbus-launch --sh-syntax)"
trap 'kill $(jobs -p) $DBUS_SESSION_BUS_PID 2>/dev/null || true' EXIT
failed=0
fail() { echo "FAILED: $*"; failed=1; }
until_there() { for _ in $(seq 150); do [ -e "$1" ] && return; sleep 0.1; done; echo "no $1"; tail -50 "$pictures"/*.log; exit 1; }

# the loudspeaker, and an ear at it
export PULSE_SERVER=unix:$XDG_RUNTIME_DIR/sound
pulseaudio -n --daemonize=no --use-pid-file=no --exit-idle-time=-1 -L "module-native-protocol-unix auth-anonymous=1 socket=$XDG_RUNTIME_DIR/sound" \
    -L "module-null-sink sink_name=ear rate=48000 channels=1" > "$pictures/pulse.log" 2>&1 &
until_there "$XDG_RUNTIME_DIR/sound"
sleep 0.5
heard=$HOME/heard.raw
parec -d ear.monitor --raw --format=s16le --rate=48000 --channels=1 --latency-msec=10 > "$heard" &

# the screen: Sway without one, with the desktop in a window that fills it
printf 'output HEADLESS-1 resolution 1280x800\ndefault_border none\nxwayland disable\nfor_window [app_id=".*"] fullscreen enable\n' > "$HOME/sway"
WLR_BACKENDS=headless WLR_LIBINPUT_NO_DEVICES=1 WLR_RENDERER=pixman sway -c "$HOME/sway" > "$pictures/sway.log" 2>&1 &
until_there "$XDG_RUNTIME_DIR/wayland-1"
export WAYLAND_DISPLAY=wayland-1
sleep 1
xkbcli compile-keymap --layout us > "$HOME/keymap"
mkfifo "$HOME/mouse" "$HOME/keys"
python3 "$here/pointer.py" "$desktop/compositor/vm/guest" "$HOME/mouse" 2> "$pictures/pointer.log" &
python3 "$here/keyboard.py" "$desktop/compositor/vm/guest" "$HOME/keys" "$HOME/keymap" 2> "$pictures/keyboard.log" &
exec 7<> "$HOME/mouse" 8<> "$HOME/keys"

# what is typed lands in a file, key by key
printf '#!/bin/sh\nstty -icanon -echo\nexec cat > %s\n' "$HOME/typed" > "$HOME/typing.sh"
chmod +x "$HOME/typing.sh"
zohara-shell --config-dir /nonexistent --print-settings > "$XDG_CONFIG_HOME/zohara/desktop.toml"
sounds=os.zohara.key-sounds
# as Settings does it: written beside, then moved
choose() { printf '{"format":1,"enabled":true,"extensions":{"%s":{"on":%s,"allow":["key-sounds"],"options":{%s}}}}' "$sounds" "$1" "$2" > "$choices.new"; mv "$choices.new" "$choices"; sleep 1; }
choose true ''
XDG_CURRENT_DESKTOP=Zohara zohara-session --nested --shell --run "foot $HOME/typing.sh" > "$pictures/session.log" 2>&1 &
until_there "$XDG_RUNTIME_DIR/wayland-2"
until_there "$HOME/typed"
sleep 6
WAYLAND_DISPLAY=wayland-2 XDG_CURRENT_DESKTOP=Zohara zohara-extensions run || fail "the desktop did not start the extensions"
sleep 2
status=$XDG_RUNTIME_DIR/zohara-extensions/status.json
grep -q '"key-sounds/1":"zohara-key-line"' "$status" || { fail "no line for keys"; cat "$status"; }

typed() { tr -d '\n' < "$HOME/typed"; }
key() { echo "down $1" >&8; sleep "${2:-0.08}"; echo "up $1" >&8; }
# where the pointer points the mouse goes, and where Q is on the on-screen keyboard was measured with a picture
tap() { echo "move $1 $2" >&7; sleep 0.2; echo down >&7; sleep 0.1; echo up >&7; }
# ear NAME LEAST MOST [FROM-MS] -- COMMAND: the loudest of what is heard within a second of the command, of 32767. FROM-MS leaves the first part out
ear() {
    local name=$1 least=$2 most=$3 from=0
    shift 3; [ "$1" = -- ] || { from=$1; shift; }; shift
    sleep 0.4
    local at; at=$(stat -c %s "$heard")
    "$@"
    sleep 1
    python3 - "$heard" "$at" "$from" "$least" "$most" "$name" <<'PY' || failed=1
import struct, sys
file, at, begin, least, most, name = sys.argv[1], *map(int, sys.argv[2:6]), sys.argv[6]
data = open(file, 'rb').read()[at & ~1:]
s = [abs(v) for v, in struct.iter_unpack('<h', data[:len(data) & ~1])]
first = next((i for i, v in enumerate(s) if v > 50), None)
loud = max(s[begin * 48:] or [0])
ok = least <= loud <= most
print('ok:' if ok else 'FAILED:', name, f'- {loud} of 32767' + (f', heard {first / 48:.0f} ms after the key was sent' if first is not None else ', silence'))
sys.exit(not ok)
PY
}

ear "nothing is pressed" 0 0 -- true
ear "A on a real keyboard" 4000 20000 -- key 30
ear "held down for long, it sounds once and comes up more quietly" 1000 9000 300 -- key 30 0.45
ear "Space" 4000 20000 -- key 57
[ "$(typed)" = 'aaaaaaaaaaaa ' ] || echo "typed so far: '$(typed)'"
choose true '"sound":"typewriter"'
ear "Enter on the typewriter rings after the key is up" 300 20000 400 -- key 28
ear "Another key does not" 0 60 500 -- key 30
grim "$pictures/desk.png"

# the on-screen keyboard
WAYLAND_DISPLAY=wayland-2 zohara-shell --toggle keyboard; sleep 2
grim "$pictures/on-screen-keyboard.png"
top=$(magick "$pictures/desk.png" "$pictures/on-screen-keyboard.png" -crop 16x740+14+0 +repage -compose difference -composite -threshold 5% -format '%@' info: | sed 's/.*+//')
echo "the on-screen keyboard starts at $top"
q=$((top - 8 + 34))
before=$(typed)
ear "Q on the on-screen keyboard" 4000 20000 -- tap 61 $q
[ "$(typed)" = "${before}q" ] || fail "the tap typed '$(typed)' and not '${before}q'"
choose true '"from":"screen"'
ear "a real key, with sounds only for the on-screen keyboard" 0 0 -- key 30
ear "Q on the on-screen keyboard still" 4000 20000 -- tap 61 $q
choose true '"from":"real"'
ear "and the other way round" 0 0 -- tap 61 $q
choose true ''

# a password box of an ordinary program
field() { cat "$XDG_RUNTIME_DIR/zohara-text-input-wayland-2"; }
WAYLAND_DISPLAY=wayland-2 zenity --password --title Password > "$HOME/password" 2> "$pictures/zenity.log" &
for _ in $(seq 50); do field | grep -q secret && break; sleep 0.2; done
field | grep -q secret || { fail "no password box came up"; field; tail -20 "$pictures/zenity.log"; }
grim "$pictures/password.png"
ear "A in a password box" 0 0 -- key 30
ear "Q on the on-screen keyboard in a password box" 0 0 -- tap 61 $q
ear "Enter in it, which closes it" 0 0 -- key 28
echo "the password box got: $(cat "$HOME/password")"
[ "$(cat "$HOME/password")" = aq ] || fail "the keys did not reach the password box"
sleep 1
ear "and after it" 4000 20000 -- key 30
WAYLAND_DISPLAY=wayland-2 zenity --entry --text Name > /dev/null 2>&1 &
sleep 3
field
ear "A in an ordinary text box" 4000 20000 -- key 30
key 28; sleep 1

# off in Settings: nothing comes, and nothing is even said
choose false ''
ear "the extension is off" 0 0 -- key 30
choose true ''
ear "and on again" 4000 20000 -- key 30

# the lock screen, last: it is not opened again
echo "down 125" >&8; sleep 0.1; key 38; echo "up 125" >&8
for _ in $(seq 30); do grep -qs on "$XDG_RUNTIME_DIR/zohara-locked-wayland-2" && break; sleep 0.2; done
grim "$pictures/locked.png"
before=$(typed)
ear "A on the lock screen" 0 0 -- key 30
[ "$(typed)" = "$before" ] || fail "it was not locked"

grep -i 'extension' "$pictures/session.log" | tail -20
grep -iE 'panick' "$pictures/session.log" && failed=1
exit $failed
