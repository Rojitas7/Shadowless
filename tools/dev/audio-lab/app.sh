#!/bin/bash
# Synthetic application: a sine of <hz> played to the default sink under the audio application name <name>. usage: app.sh <name> <hz> [seconds]
exec ffmpeg -v error -re -f lavfi -i "sine=frequency=$2:sample_rate=48000${3:+:duration=$3}" -ac 2 -f pulse -name "$1" -stream_name "$1 stream" default
