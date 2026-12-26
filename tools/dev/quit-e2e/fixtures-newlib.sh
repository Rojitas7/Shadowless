#!/bin/bash
# New library folder for W-scenarios: spaces, Unicode and a nested game folder. usage: fixtures-newlib.sh <clips-dir>  (env FFMPEG)
set -e
F=${FFMPEG:-ffmpeg}; L="$(dirname "$1")/nueva biblioteca ñ 日本"
mkdir -p "$L/Juego Uno"; chmod 700 "$L"
g() { "$F" -v error -y "$@"; }
g -f lavfi -i testsrc2=size=640x360:rate=30:duration=4 -f lavfi -i sine=frequency=440:duration=4 -c:v libx264 -preset ultrafast -pix_fmt yuv420p -c:a aac "$L/Replay_2026-12-10_10-00-01 uno.mp4"
g -f lavfi -i smptebars=size=640x360:rate=30:duration=4 -f lavfi -i sine=frequency=660:duration=4 -c:v libx264 -preset ultrafast -pix_fmt yuv420p -c:a aac "$L/Replay_2026-12-10_10-00-02 dos.mp4"
g -f lavfi -i testsrc2=size=640x360:rate=30:duration=4 -c:v libx264 -preset ultrafast -pix_fmt yuv420p "$L/Juego Uno/Replay_2026-12-10_10-00-03 anidado.mp4"
