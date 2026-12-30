#!/bin/bash
# Shows the keyboard themes on Zohara's own desktop, on a screen that nobody sees, types on them, and takes pictures. For a container: it reads the
# themes that are installed in /usr, and the desktop's programs are in /usr/bin (.github/workflows/keyboard.yml puts both there).
# usage: tests/keyboard-themes.sh DESKTOP-CHECKOUT FOLDER-FOR-PICTURES
set -eu
desktop=$(readlink -f "$1")
here=$(dirname "$(readlink -f "$0")")
mkdir -p "$2"; pictures=$(readlink -f "$2")
export HOME; HOME=$(mktemp -d)
export XDG_RUNTIME_DIR=$HOME/run XDG_CONFIG_HOME=$HOME/.config XDG_STATE_HOME=$HOME/.local/state
export LIBGL_ALWAYS_SOFTWARE=1 GSK_RENDERER=cairo NO_AT_BRIDGE=1
mkdir -p "$XDG_CONFIG_HOME/zohara" "$XDG_STATE_HOME/zohara"; mkdir -m700 "$XDG_RUNTIME_DIR"
choices=$XDG_CONFIG_HOME/zohara/extensions.json look=$XDG_CONFIG_HOME/zohara/desktop.toml
eval "$(dbus-launch --sh-syntax)"
trap 'kill $(jobs -p) $DBUS_SESSION_BUS_PID 2>/dev/null || true' EXIT
failed=0
check() { if [ "$2" = "$3" ]; then echo "ok: $1"; else echo "FAILED: $1: $2, not $3"; failed=1; fi; }
until_there() { for _ in $(seq 150); do [ -e "$1" ] && return; sleep 0.1; done; echo "no $1"; tail -50 "$pictures"/*.log; exit 1; }

# the screen: Sway without one, with the desktop in a window that fills it
printf 'output HEADLESS-1 resolution 1280x800\ndefault_border none\nxwayland disable\nfor_window [app_id=".*"] fullscreen enable\n' > "$HOME/sway"
WLR_BACKENDS=headless WLR_LIBINPUT_NO_DEVICES=1 WLR_RENDERER=pixman sway -c "$HOME/sway" > "$pictures/sway.log" 2>&1 &
until_there "$XDG_RUNTIME_DIR/wayland-1"
export WAYLAND_DISPLAY=wayland-1
sleep 1
mkfifo "$HOME/mouse"
python3 "$here/pointer.py" "$desktop/compositor/vm/guest" "$HOME/mouse" 2> "$pictures/pointer.log" &
exec 7<> "$HOME/mouse"

# what is typed lands in a file, key by key
printf '#!/bin/sh\nstty -icanon -echo\nexec cat > %s\n' "$HOME/typed" > "$HOME/typing.sh"
chmod +x "$HOME/typing.sh"
zohara-shell --config-dir /nonexistent --print-settings > "$look"
XDG_CURRENT_DESKTOP=Zohara zohara-session --nested --shell --run "foot $HOME/typing.sh" > "$pictures/session.log" 2>&1 &
until_there "$XDG_RUNTIME_DIR/wayland-2"
until_there "$HOME/typed"
sleep 6

keyboard() { WAYLAND_DISPLAY=wayland-2 zohara-shell --toggle keyboard; sleep 1.5; }
picture() { grim "$pictures/$1.png"; }
mode() { sed -i "0,/^mode = .*/s//mode = \"$1\"/" "$look"; sleep 1.5; }
# as Settings does it: written beside, then moved
choose() { printf '{"format":1,"enabled":%s,"extensions":{"%s":{"on":true}}}' "$1" "$2" > "$choices.new"; mv "$choices.new" "$choices"; sleep 1.2; }
# a corner of the board, left of the first key: its colour says which look is there
corner() { magick "$pictures/$1.png" -format '%[hex:p{2,'"$top"'}]' info: | cut -c1-6; }
# in a window the desktop turns its output upside down for the drawing, and takes the mouse upside down too (absolute_location in its input.rs); on a real
# screen neither happens
press() { echo "move $1 $((800 - $2))" >&7; sleep 0.2; echo down >&7; sleep 0.4; [ -z "${3:-}" ] || picture "$3"; echo up >&7; sleep 0.3; }
typed() { tr -d '\n' < "$HOME/typed"; }

picture 0-desktop
keyboard
picture 1-normal-dark
# where the keyboard starts: the Q key is the first thing that changed there, 8 pixels below its upper edge
top=$(magick "$pictures/0-desktop.png" "$pictures/1-normal-dark.png" -crop 16x740+14+0 +repage -compose difference -composite -threshold 5% -format '%@' info: | sed 's/.*+//')
top=$((top - 8))
echo "the keyboard starts at $top"
[ "$top" -gt 300 ] && [ "$top" -lt 500 ] || { echo "FAILED: no keyboard was shown"; tail -50 "$pictures"/*.log; exit 1; }
q=$((top + 34)) shift=$((top + 34 + 116))
top=$((top + 2))
normal=$(corner 1-normal-dark)
press 61 $q; press 166 $q
check "the normal keyboard types" "$(typed)" qw

want=qw
for folder in /usr/share/zohara/extensions/os.zohara.keyboard-*; do
    name=${folder##*keyboard-}
    choose true "${folder##*/}"
    picture "$name-dark"
    board() { python3 -c 'import json,sys; print(json.load(open(sys.argv[1]))[sys.argv[2]]["board"][1:].upper())' "$folder/theme.json" "$1"; }
    # stripes and lines are drawn over the board, so those cannot be told by one pixel
    grep -q '"pattern": "[gs]' "$folder/theme.json" || check "$name, dark" "$(corner "$name-dark")" "$(board dark)"
    press 61 $q "$name-pressed"; want=${want}q
    check "$name types" "$(typed)" "$want"
    press 87 $shift
    picture "$name-shift"
    press 61 $q; want=${want}Q
    check "$name types with Shift" "$(typed)" "$want"
    mode light
    picture "$name-light"
    grep -q '"pattern": "[gs]' "$folder/theme.json" || check "$name, light" "$(corner "$name-light")" "$(board light)"
    mode dark
done

# every way back to the normal look, while the keyboard is up
last=${folder##*/}
choose false "$last"; picture 2-switched-off
check "the main switch gives the normal look" "$(corner 2-switched-off)" "$normal"
choose true "$last"; picture 3-on-again
[ "$(corner 3-on-again)" != "$normal" ] || { echo "FAILED: the theme did not come back"; failed=1; }
choose true os.zohara.keyboard-not-there; picture 4-not-there
check "a theme that is not there gives the normal look" "$(corner 4-not-there)" "$normal"
bad=/usr/share/zohara/extensions/org.example.broken
if mkdir "$bad" 2> /dev/null; then
    echo '{"format":1,"id":"org.example.broken","name":"Broken","summary":"-","publisher":"-","version":"1","keyboard-theme":"theme.json"}' > "$bad/extension.json"
    sed 's/"letter": "#[0-9a-f]*"/"letter": "#101010"/' "$folder/theme.json" > "$bad/theme.json"
    choose true "$last"; choose true org.example.broken; picture 5-broken
    check "a theme that cannot be read gives the normal look" "$(corner 5-broken)" "$normal"
    press 61 $q; want=${want}q
    check "and types" "$(typed)" "$want"
    rm -r "$bad"
else
    echo "FAILED: no broken theme could be put there"; failed=1
fi

# the small floating keyboard: Shape is the third key of the last row
choose true os.zohara.keyboard-big-print
bottom=$((top + 264))
press 350 $bottom
for folder in /usr/share/zohara/extensions/os.zohara.keyboard-*; do
    name=${folder##*keyboard-}
    choose true "${folder##*/}"; picture "$name-floating"
done
grep -q 'keyboard theme.s look' "$pictures/session.log" && { echo "FAILED: GTK did not understand a theme"; grep 'keyboard theme' "$pictures/session.log" | head; failed=1; }
grep -iE 'panick' "$pictures/session.log" && failed=1
exit $failed
