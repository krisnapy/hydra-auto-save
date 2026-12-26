#!/bin/bash
set -eu
openbox >/dev/null 2>&1 &
wm=$!
squashfs-root/AppRun &
pid=$!
trap 'kill "$pid" "$wm" 2>/dev/null || true' EXIT
windows(){ wmctrl -l | awk '/Aether Launcher/ {n++} END {print n+0}'; }
expect(){
 for _ in {1..60}; do
   kill -0 "$pid"
   if [[ "$(windows)" == "$1" ]]; then return; fi
   sleep .25
 done
 wmctrl -l
 exit 1
}
expect 1
for _ in 1 2; do
 wmctrl -c "Aether Launcher"
 expect 0
 timeout 8s squashfs-root/AppRun
 expect 1
done
timeout 8s squashfs-root/AppRun
expect 1
echo "Single Aether owner after close, reopen and second launch"
