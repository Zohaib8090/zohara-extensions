#!/bin/bash
# Starts a real desktop without a screen and runs crates/host/tests/live.rs on it with the installed program.
# usage: tests/on-desktop.sh sway|kwin|zohara|zohara-touch [shortcut-pad]
# With the second word it tries the shortcut pad in a text editor, without it the touch controls.
# The last one runs in a window of KWin, the only one that lets a test put a finger on the screen: that is needed to try the mouse.
# zohara is the compositor of zohara-desktop, built with its feature `nested`, as a window on Sway; ZOHARA_SESSION is its program
set -eu
cd "$(dirname "$0")/.."
which=$1 what=${2:-touch-controls}
[ "$what" = shortcut-pad ] && only=the_shortcut_pad || only=a_real_desktop
# a setting that somebody else's program asks for is not to be kept, nor its settings program started
export ZOHARA_EDITOR=${ZOHARA_EDITOR:-mousepad} GSETTINGS_BACKEND=memory GDK_BACKEND=wayland NO_AT_BRIDGE=1
[ "$what" = touch-controls ] || export ZOHARA_HOST_LOG=pictures/host.log
export XDG_RUNTIME_DIR; XDG_RUNTIME_DIR=$(mktemp -d); chmod 700 "$XDG_RUNTIME_DIR"
mkdir -p pictures
export ZOHARA_EXTENSIONS=${ZOHARA_EXTENSIONS:-/usr/bin/zohara-extensions} ZOHARA_TRY=${ZOHARA_TRY:-/usr/share/zohara/extensions/os.zohara.$what}
test=$(cargo test --locked --no-run -p zohara-extensions --test live --message-format=json 2>/dev/null | sed -n 's/.*"executable":"\([^"]*live-[^"]*\)".*/\1/p' | tail -1)
[ -x "$test" ] || { echo "the test was not built"; exit 1; }


# the controls: those of the keys as they usually are, and a trackpad
export XDG_DATA_HOME=$XDG_RUNTIME_DIR/data
mkdir -p "$XDG_DATA_HOME/zohara/extensions/os.zohara.touch-controls"
echo '{"opacity":0.45,"items":[{"x":0.93,"y":0.8,"size":88,"keys":["Space"]},{"x":0.05,"y":0.5,"size":64,"keys":["Shift"]},
  {"x":0.2,"y":0.75,"size":170,"kind":"trackpad","keys":[]},{"x":0.86,"y":0.68,"size":68,"keys":["Right click"]}]}' \
  > "$XDG_DATA_HOME/zohara/extensions/os.zohara.touch-controls/layout.json"

case $which in
  sway | zohara)
    export WLR_BACKENDS=headless WLR_LIBINPUT_NO_DEVICES=1 WLR_RENDERER=pixman XDG_CURRENT_DESKTOP=sway
    printf 'output HEADLESS-1 resolution 1280x720\noutput * bg #35506b solid_color\ndefault_border none\n' > "$XDG_RUNTIME_DIR/config"
    sway -c "$XDG_RUNTIME_DIR/config" > pictures/sway.log 2>&1 &
    export ZOHARA_PICTURE='grim pictures/sway$STEP.png'
    ;;
  kwin | zohara-touch)
    # the test itself needs to touch the screen, which KWin allows a program with an entry like this one; ours has its own from the package
    mkdir -p ~/.local/share/applications "$XDG_RUNTIME_DIR/kwin"
    printf '[Desktop Entry]\nType=Application\nName=Test\nExec=%s\nX-KDE-Wayland-Interfaces=org_kde_kwin_fake_input\n' "$test" > ~/.local/share/applications/zohara-live-test.desktop
    # without a graphics card KWin draws nothing unless it is told to do it by itself, and then no program hears when to draw again
    export XDG_CURRENT_DESKTOP=KDE QT_QPA_PLATFORM=offscreen KWIN_COMPOSE=Q
    # Smithay measures the height of a touch in a window by its width, so that the window for Zohara's desktop has to be a square one
    size="--width 1280 --height 720"
    [ "$which" = kwin ] || size="--width 1000 --height 1000"
    # another desktop in it fills the screen
    [ "$which" = kwin ] || printf '[General]\ncount=1\nrules=1\n[1]\nDescription=all\nfullscreen=true\nfullscreenrule=2\n' > "$XDG_RUNTIME_DIR/kwin/kwinrulesrc"
    env -u XDG_DATA_HOME kbuildsycoca6 2>/dev/null || env -u XDG_DATA_HOME kbuildsycoca5 2>/dev/null || true
    eval "$(dbus-launch --sh-syntax)"
    env -u XDG_DATA_HOME XDG_CONFIG_HOME=$XDG_RUNTIME_DIR/kwin kwin_wayland --virtual $size --no-lockscreen --socket wayland-0 > "pictures/$which-kwin.log" 2>&1 &
    ;;
esac
desktop=$!
trap 'kill $desktop 2>/dev/null || true' EXIT
for _ in $(seq 100); do
  socket=$(find "$XDG_RUNTIME_DIR" -name 'wayland-*' ! -name '*.lock' -printf '%f\n' | head -1)
  [ -n "$socket" ] && break
  sleep 0.1
done
[ -n "$socket" ] || { echo "$which did not start"; cat pictures/"$which"*.log; exit 1; }
sleep 1
export ZOHARA_OUTSIDE=$socket
if [ "${which#zohara}" = "$which" ]; then
  unset ZOHARA_OUTSIDE
else
  # what Settings writes when the person switches it on and allows both
  export XDG_CONFIG_HOME=$XDG_RUNTIME_DIR/home XDG_CURRENT_DESKTOP=Zohara ZOHARA_RUN=1
  mkdir -p "$XDG_CONFIG_HOME/zohara"
  echo '{"format":1,"enabled":true,"extensions":{"os.zohara.'"$what"'":{"on":true,"allow":["overlay","keys","pointer"]}}}' > "$XDG_CONFIG_HOME/zohara/extensions.json"
  unset ZOHARA_PICTURE
  [ "$which" != zohara ] || export ZOHARA_PICTURE="WAYLAND_DISPLAY=$socket grim pictures/zohara\$STEP.png"
  WAYLAND_DEBUG=1 LIBGL_ALWAYS_SOFTWARE=1 WAYLAND_DISPLAY=$socket "$ZOHARA_SESSION" --nested > "pictures/$which.log" 2>&1 &
  desktop="$desktop $!"
  socket=
  for _ in $(seq 100); do
    control=$(find "$XDG_RUNTIME_DIR" -name 'zohara-control-*' -printf '%f\n' | head -1)
    [ -n "$control" ] && socket=${control#zohara-control-} && break
    sleep 0.1
  done
  [ -n "$socket" ] || { echo "the compositor did not start"; cat "pictures/$which.log"; exit 1; }
  sleep 2
fi
WAYLAND_DISPLAY=$socket "$test" "$only" --ignored --nocapture || { grep -a 'wl_pointer\|wl_touch\|virtual_keyboard\|wl_keyboard\|input_region\|zohara-' pictures/"$which"*.log | grep -v 'wl_pointer.*frame' | tail -150 | cut -c1-220
  grep -ai 'compos\|opengl\|render\|painter\|drm' pictures/"$which"-kwin.log | head -20
  [ -z "${ZOHARA_HOST_LOG:-}" ] || grep -av 'wl_region\|global(\|keymap' "$ZOHARA_HOST_LOG" | tail -170 | cut -c1-170
  [ "$what" = touch-controls ] || grep -a 'wl_keyboard\|data_device\|wl_touch\|wl_seat' pictures/editor.log | grep -v keymap | cut -c1-160 | tail -60; exit 1; }
