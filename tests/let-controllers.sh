#!/bin/bash
# For a computer without udev, as a container is: lets everybody make a controller (/dev/uinput) and open the ones that were made, as
# udev does for the person at the screen. Goes on in the background. Only for tests.
set -eu
chmod 666 /dev/uinput
nohup bash -c 'while sleep 0.1; do
  for about in /sys/devices/virtual/input/input*/event*; do
    file=/dev/input/${about##*/}
    [ ! -c "$file" ] || [ "$(stat -c %a "$file")" = 666 ] || ! grep -q "X-Box" "${about%/*}/name" || chmod 666 "$file"
  done
done' > /dev/null 2>&1 &
