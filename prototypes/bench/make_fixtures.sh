#!/usr/bin/env bash
# Synthetic, isolated fixtures for the UI comparison: no real clips, no user data.
# usage: make_fixtures.sh DIR   -> DIR/thumbs/clip-NN.png (60 x 320x180), DIR/clips/clip-0[1-3].mp4 (10 s 1080p60 h264+aac), DIR/library.tsv
set -euo pipefail
d=${1:?dir}; mkdir -p "$d/thumbs" "$d/clips"
games=(Valorant Apex "Counter-Strike 2" Overwatch Minecraft Fortnite)
: > "$d/library.tsv"
for i in $(seq -w 1 60); do
  g=${games[$((10#$i % 6))]}
  [ -f "$d/thumbs/clip-$i.png" ] || ffmpeg -loglevel error -y -f lavfi -i "testsrc2=size=320x180:rate=1:duration=1,hue=h=$((10#$i * 11))" -frames:v 1 "$d/thumbs/clip-$i.png"
  printf '%s\t%s\t%s\t%s\n' "clip-$i" "$g" "$((8 + 10#$i % 50))s" "$d/thumbs/clip-$i.png" >> "$d/library.tsv"
done
for i in 01 02 03; do
  [ -f "$d/clips/clip-$i.mp4" ] || ffmpeg -loglevel error -y -f lavfi -i "testsrc2=size=1920x1080:rate=60:duration=10" -f lavfi -i "sine=frequency=$((220 * 10#$i)):duration=10" -c:v libx264 -preset veryfast -crf 23 -pix_fmt yuv420p -c:a aac -shortest "$d/clips/clip-$i.mp4"
done
echo "fixtures ready in $d: $(ls "$d/thumbs" | wc -l) thumbs, $(ls "$d/clips" | wc -l) clips"
