#!/bin/bash
# For a container, as root: puts everything of Zohara Extensions on it from a channel, and takes it away again.
# usage: tests/from-channel.sh FOLDER-FOR-PICTURES, with SOURCE as another address than the alpha channel's
set -euo pipefail
mkdir -p "$1"
pictures=$(readlink -f "$1")
add() { printf '\n[%s]\nSigLevel = Optional TrustAll\nServer = %s\n' "$1" "$2" >> /etc/pacman.conf; }
alpha=https://github.com/Zohaib8090/zohara-packages/releases/download/channel-alpha
add zohara-alpha "${SOURCE:-$alpha}"
# what these packages need of the others comes from the real one also in a rehearsal
[ -z "${SOURCE:-}" ] || add zohara "$alpha"
pacman -Sy --noconfirm

echo "--- what the Store asks"
pacman -Ss '^zohara-extension-'
expected="stream-chat touch-controls $(ls "$(dirname "$0")/../keyboard-themes" | sed 's/^/keyboard-/' | tr '\n' ' ')"
for e in $expected; do pacman -Si "zohara-extension-$e" > /dev/null; done

pacman -S --noconfirm zohara-settings zohara-store
[ ! -e /usr/bin/zohara-extensions ] || { echo "Settings brings the extensions along although nobody turned them on"; exit 1; }
echo "--- the switch in Settings does this"
pacman -S --needed --noconfirm zohara-extensions

export HOME; HOME=$(mktemp -d)
export XDG_CONFIG_HOME=$HOME/.config XDG_RUNTIME_DIR=$HOME/run DISPLAY=:79 GSK_RENDERER=cairo GDK_BACKEND=x11 NO_AT_BRIDGE=1 ADW_DEBUG_COLOR_SCHEME=prefer-dark
mkdir -p "$XDG_CONFIG_HOME/zohara"; mkdir -m700 "$XDG_RUNTIME_DIR"
echo '{"format":1,"enabled":true}' > "$XDG_CONFIG_HOME/zohara/extensions.json"
Xvfb :79 -screen 0 1180x1250x24 > /dev/null 2>&1 &
screen=$!
trap 'kill $screen' EXIT
sleep 2
picture() { import -window root "$pictures/$1.png"; echo "PICTURE $1.png $(magick "$pictures/$1.png" -quality 70 jpg:- | base64 -w0)"; }
dbus-run-session -- zohara-store --page extensions > /tmp/store.log 2>&1 &
sleep 12
window=$(xdotool search --onlyvisible --name . | tail -1)
xdotool windowmove "$window" 0 0 windowsize "$window" 1180 1250
sleep 3
picture store-1-offered

echo "--- pressing Get and then Remove on the first one, with the Store as administrator"
first=$(pacman -Ssq '^zohara-extension-' | grep -v keyboard | sort | head -1)
# where its button is in a window of this size, and Install in the window that asks
press() { xdotool mousemove 532 268 click 1; }
install() { xdotool mousemove ${INSTALL:-672 836} click 1; }
is_there() { pacman -Q "$first" > /dev/null 2>&1; }
choices=$XDG_CONFIG_HOME/zohara/extensions.json
press
sleep 3
picture store-2-asks
if is_there; then echo "It was installed without a question"; exit 1; fi
xdotool key Escape
sleep 2
if is_there || grep -q allow "$choices"; then echo "Cancel did something"; exit 1; fi
press
sleep 2
# shellcheck disable=SC2086
install
for _ in $(seq 40); do is_there && break; sleep 1; done
sleep 4
picture store-3-installed
is_there || { cat /tmp/store.log; exit 1; }
cat "$choices"
# it has what its extension.json declares, and is off
python3 - "$choices" /usr/share/zohara/extensions/os.zohara.stream-chat/extension.json <<'PY'
import json, sys
choice = json.load(open(sys.argv[1]))["extensions"]["os.zohara.stream-chat"]
assert choice == {"on": False, "allow": sorted(json.load(open(sys.argv[2]))["needs"]), "asked": sorted(json.load(open(sys.argv[2]))["needs"])}, choice
PY
xdotool key Escape
sleep 1
press
for _ in $(seq 30); do is_there || break; sleep 1; done
sleep 3
picture store-4-removed
if is_there || grep -q stream-chat "$choices"; then echo "Remove did nothing"; exit 1; fi

echo "--- all of them"
# shellcheck disable=SC2046
pacman -S --needed --noconfirm $(pacman -Ssq '^zohara-extension-')
for e in /usr/share/zohara/extensions/*; do zohara-extensions check "$e"; done
[ "$(ls /usr/share/zohara/extensions | wc -l)" = "$(wc -w <<< "$expected")" ]

echo "--- and away again"
# shellcheck disable=SC2046
pacman -Rns --noconfirm $(pacman -Qq | grep '^zohara-extension')
[ ! -e /usr/share/zohara/extensions ] && [ ! -e /usr/bin/zohara-extensions ]
