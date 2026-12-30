#!/bin/bash
# Starts a real desktop without a screen and runs crates/host/tests/live.rs on it with the installed program.
# usage: tests/on-desktop.sh sway|kwin|zohara
# zohara is the compositor of zohara-desktop, built with its feature `nested`, as a window on Sway; ZOHARA_SESSION is its program
set -eu
cd "$(dirname "$0")/.."
which=$1
export XDG_RUNTIME_DIR; XDG_RUNTIME_DIR=$(mktemp -d); chmod 700 "$XDG_RUNTIME_DIR"
mkdir -p pictures
export ZOHARA_EXTENSIONS=/usr/bin/zohara-extensions ZOHARA_TRY=/usr/share/zohara/extensions/os.zohara.touch-controls
test=$(cargo test --locked --no-run -p zohara-extensions --test live --message-format=json 2>/dev/null | sed -n 's/.*"executable":"\([^"]*live-[^"]*\)".*/\1/p' | tail -1)
[ -x "$test" ] || { echo "the test was not built"; exit 1; }

case $which in
  sway | zohara)
    export WLR_BACKENDS=headless WLR_LIBINPUT_NO_DEVICES=1 WLR_RENDERER=pixman XDG_CURRENT_DESKTOP=sway
    printf 'output HEADLESS-1 resolution 1280x720\noutput * bg #35506b solid_color\ndefault_border none\n' > "$XDG_RUNTIME_DIR/config"
    sway -c "$XDG_RUNTIME_DIR/config" > pictures/sway.log 2>&1 &
    export ZOHARA_PICTURE="grim pictures/sway.png"
    ;;
  kwin)
    # the test itself needs to touch the screen, which KWin allows a program with an entry like this one; ours has its own from the package
    mkdir -p ~/.local/share/applications
    printf '[Desktop Entry]\nType=Application\nName=Test\nExec=%s\nX-KDE-Wayland-Interfaces=org_kde_kwin_fake_input\n' "$test" > ~/.local/share/applications/zohara-live-test.desktop
    export XDG_CURRENT_DESKTOP=KDE QT_QPA_PLATFORM=offscreen
    kbuildsycoca6 2>/dev/null || true
    eval "$(dbus-launch --sh-syntax)"
    kwin_wayland --virtual --width 1280 --height 720 --no-lockscreen --socket wayland-0 > pictures/kwin.log 2>&1 &
    ;;
esac
desktop=$!
trap 'kill $desktop 2>/dev/null || true' EXIT
for _ in $(seq 100); do
  socket=$(find "$XDG_RUNTIME_DIR" -name 'wayland-*' ! -name '*.lock' -printf '%f\n' | head -1)
  [ -n "$socket" ] && break
  sleep 0.1
done
[ -n "$socket" ] || { echo "$which did not start"; cat "pictures/$which.log"; exit 1; }
sleep 1
if [ "$which" = zohara ]; then
  # what Settings writes when the person switches it on and allows both
  export XDG_CONFIG_HOME=$XDG_RUNTIME_DIR/home XDG_CURRENT_DESKTOP=Zohara ZOHARA_RUN=1 ZOHARA_OUTSIDE=$socket
  mkdir -p "$XDG_CONFIG_HOME/zohara"
  echo '{"format":1,"enabled":true,"extensions":{"os.zohara.touch-controls":{"on":true,"allow":["overlay","keys"]}}}' > "$XDG_CONFIG_HOME/zohara/extensions.json"
  export ZOHARA_PICTURE="WAYLAND_DISPLAY=$socket grim pictures/zohara.png"
  WAYLAND_DEBUG=1 LIBGL_ALWAYS_SOFTWARE=1 WAYLAND_DISPLAY=$socket "$ZOHARA_SESSION" --nested > pictures/zohara.log 2>&1 &
  desktop="$desktop $!"
  socket=
  for _ in $(seq 100); do
    control=$(find "$XDG_RUNTIME_DIR" -name 'zohara-control-*' -printf '%f\n' | head -1)
    [ -n "$control" ] && socket=${control#zohara-control-} && break
    sleep 0.1
  done
  [ -n "$socket" ] || { echo "the compositor did not start"; cat pictures/zohara.log; exit 1; }
  sleep 2
fi
WAYLAND_DISPLAY=$socket "$test" --ignored --nocapture || { grep -a 'wl_pointer\|wl_touch\|virtual_keyboard\|wl_keyboard\|input_region\|zohara-' "pictures/$which.log" | grep -v 'wl_pointer.*frame' | tail -150 | cut -c1-220; exit 1; }
