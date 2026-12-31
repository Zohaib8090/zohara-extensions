#!/bin/bash
# For a container: the keyboard themes as people have them. The desktop's own shell and the themes come from the alpha channel, not from the code, and the
# choice is written as Settings writes it. usage, as root: tests/keyboard-from-channel.sh FOLDER-FOR-PICTURES
set -euo pipefail
here=$(dirname "$(readlink -f "$0")")
mkdir -p "$1"; pictures=$(readlink -f "$1")
theme=os.zohara.keyboard-truck-art

if [ "$(id -u)" = 0 ]; then
    printf '\n[zohara-alpha]\nSigLevel = Optional TrustAll\nServer = https://github.com/Zohaib8090/zohara-packages/releases/download/channel-alpha\n' >> /etc/pacman.conf
    pacman -Sy --noconfirm
    pacman -S --needed --noconfirm zohara-compositor zohara-extensions
    pacman -Q zohara-compositor zohara-extensions
    id tester > /dev/null 2>&1 || useradd -m tester
    chown tester "$pictures"
    # a theme is installed while the desktop runs, as the Store does it
    rm -f /tmp/install-now
    (until [ -e /tmp/install-now ]; do sleep 0.2; done; pacman -S --noconfirm zohara-extension-keyboard-truck-art > /tmp/installed.log 2>&1; chmod a+r /tmp/installed.log; touch /tmp/installed-now) &
    exec su tester -c "bash '$here/$(basename "$0")' '$pictures'"
fi

# nothing but a home folder, as after a real sign-in: no XDG_CONFIG_HOME
export HOME; HOME=$(mktemp -d)
unset XDG_CONFIG_HOME XDG_STATE_HOME
export XDG_RUNTIME_DIR=$HOME/run LIBGL_ALWAYS_SOFTWARE=1 GSK_RENDERER=cairo
mkdir -m700 "$XDG_RUNTIME_DIR"; mkdir -p "$HOME/.config/zohara"
eval "$(dbus-launch --sh-syntax)"
trap 'kill $(jobs -p) $DBUS_SESSION_BUS_PID 2>/dev/null || true' EXIT
printf 'output HEADLESS-1 resolution 1280x800\nxwayland disable\n' > "$HOME/sway"
WLR_BACKENDS=headless WLR_LIBINPUT_NO_DEVICES=1 WLR_RENDERER=pixman sway -c "$HOME/sway" > "$pictures/sway.log" 2>&1 &
sleep 3
export WAYLAND_DISPLAY=wayland-1 XDG_CURRENT_DESKTOP=Zohara
zohara-shell > "$pictures/shell.log" 2>&1 &
sleep 6
picture() { grim "$pictures/$1.png"; }
# how much of the lower half has the theme's own yellow line in it
painted() { magick "$pictures/$1.png" -crop 1280x400+0+400 +repage -fill black +opaque '#f2b632' -fill white -opaque '#f2b632' -format '%[fx:round(mean*w*h)]' info:; }
choose() { printf '{\n  "enabled": true,\n  "extensions": {%s},\n  "format": 1\n}' "$1" > "$HOME/.config/zohara/extensions.new"; mv "$HOME/.config/zohara/extensions.new" "$HOME/.config/zohara/extensions.json"; sleep 1.5; }
failed=0
check() { local n; n=$(painted "$1"); if { [ "$n" -gt 2000 ] && [ "$2" = yes ]; } || { [ "$n" -lt 50 ] && [ "$2" = no ]; }; then echo "ok: $3"; else echo "FAILED: $3 ($n)"; failed=1; fi; }

choose ''
zohara-shell --toggle keyboard; sleep 2
picture 1-before; check 1-before no "extensions on, no theme installed: the normal look"
touch /tmp/install-now; until [ -e /tmp/installed-now ]; do sleep 0.5; done; sleep 2
picture 2-installed
echo "note: installed and nothing chosen: $(painted 2-installed) points of the theme's colour"
choose "\"$theme\": { \"on\": true }"
picture 3-chosen; check 3-chosen yes "chosen while the keyboard shows"
zohara-shell --toggle keyboard; sleep 1; zohara-shell --toggle keyboard; sleep 2
picture 4-again; check 4-again yes "hidden and shown again"
choose "\"$theme\": { \"on\": false }"
picture 5-normal; check 5-normal no "Normal chosen again"
grep -i theme "$pictures/shell.log" || true
exit $failed
