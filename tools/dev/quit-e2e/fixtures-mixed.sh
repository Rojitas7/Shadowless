#!/bin/bash
# Extra fixtures for clip-switch scenarios (P*): different codecs, sizes, orientation and audio layouts. usage: fixtures-mixed.sh <clips-dir>  (env FFMPEG)
set -e
F=${FFMPEG:-ffmpeg}; D=$1
g() { "$F" -v error -y "$@"; }
g -f lavfi -i testsrc2=size=1920x1080:rate=60:duration=12 -f lavfi -i sine=frequency=330:duration=12 -f lavfi -i sine=frequency=660:duration=12 -f lavfi -i sine=frequency=990:duration=12 \
  -map 0:v -map 1:a -map 2:a -map 3:a -c:v libx265 -preset ultrafast -pix_fmt yuv420p -tag:v hvc1 -c:a aac "$D/Replay_hevc1080.mp4"
g -f lavfi -i testsrc2=size=720x1280:rate=30:duration=10 -c:v libx264 -preset ultrafast -pix_fmt yuv420p "$D/Replay_tall_noaudio.mp4"
g -f lavfi -i smptebars=size=2560x1440:rate=30:duration=10 -f lavfi -i sine=frequency=500:duration=10 -map 0:v -map 1:a -c:v libx264 -preset ultrafast -pix_fmt yuv420p10le -c:a aac "$D/Replay_1440_10bit.mp4"
