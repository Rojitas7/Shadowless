#!/usr/bin/env bash
# Representative clip corpus (synthetic content, real codec/resolution/bitrate/audio-track variety). usage: make_corpus.sh OUTDIR
set -eu; O=${1:?outdir}; mkdir -p "$O"; cd "$O"
src(){ echo "-f lavfi -i testsrc2=size=$1:rate=$2 -f lavfi -i sine=f=440:r=48000 -f lavfi -i sine=f=660:r=48000 -f lavfi -i sine=f=880:r=48000 -t 12"; }
enc(){ # name size fps vcodec vopts bitrate ntracks
  local n=$1 sz=$2 fps=$3 vc=$4 vo=$5 br=$6 tr=$7 maps="-map 0:v -map 1:a"; [ "$tr" -ge 2 ] && maps="$maps -map 2:a"; [ "$tr" -ge 3 ] && maps="$maps -map 3:a"
  ffmpeg -loglevel error -y $(src $sz $fps) $maps -c:v $vc $vo -b:v $br -c:a $([[ $n == *.webm ]] && echo libopus || echo aac) -b:a 128k "$n" && echo "ok $n"; }
have(){ ffmpeg -hide_banner -encoders 2>/dev/null | grep -q " $1 "; }
enc h264_1080p60_8M.mp4 1920x1080 60 libx264 "-preset veryfast -pix_fmt yuv420p" 8M 3
enc h264_1440p60_20M.mp4 2560x1440 60 libx264 "-preset veryfast -pix_fmt yuv420p" 20M 2
enc h264_720p30_3M.mp4 1280x720 30 libx264 "-preset veryfast -pix_fmt yuv420p" 3M 1
enc h264_4k60_40M.mp4 3840x2160 60 libx264 "-preset ultrafast -pix_fmt yuv420p" 40M 2
have libx265 && enc hevc_1080p60_6M.mp4 1920x1080 60 libx265 "-preset ultrafast -pix_fmt yuv420p -x265-params log-level=error" 6M 2 || echo "skip hevc (no libx265)"
have libsvtav1 && enc av1_1080p60_5M.mp4 1920x1080 60 libsvtav1 "-preset 10 -pix_fmt yuv420p" 5M 2 || echo "skip av1 (no libsvtav1)"
have libvpx-vp9 && enc vp9_1080p60_6M.webm 1920x1080 60 libvpx-vp9 "-deadline realtime -cpu-used 8 -pix_fmt yuv420p" 6M 1 || true
