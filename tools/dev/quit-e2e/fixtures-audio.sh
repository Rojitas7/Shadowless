#!/bin/bash
# Fixtures for the Quick Editor audio-group scenarios (A*): one clip WITH a recording-time group map, one legacy clip WITHOUT it
# (track names only), one clip with a legacy custom group id. usage: fixtures-audio.sh <clips-dir>  (env FFMPEG)
set -e
F=${FFMPEG:-ffmpeg}; D=$1
tag() { local rec="$1"; printf 'v1;%s;E:%s' "$rec" "${#rec}"; }
base=(-f lavfi -i testsrc2=size=640x360:rate=30:duration=12 -f lavfi -i sine=frequency=330:duration=12 -f lavfi -i sine=frequency=660:duration=12 -f lavfi -i sine=frequency=990:duration=12 -f lavfi -i sine=frequency=1320:duration=12)
mk() { "$F" -v error -y "${base[@]}" -map 0:v -map 1:a -map 2:a -map 3:a -map 4:a -c:v libx264 -preset ultrafast -pix_fmt yuv420p -c:a aac -movflags use_metadata_tags "$@"; }
rec='G:game,Game,i;G:chat,Chat,c;G:mic,Microphone,i;G:pc,PC,i;S:0,game,app:celeste;S:1,chat,app:discord+app:teamspeak;S:2,pc,system;S:3,mic,mic'
mk -metadata:g shadowless_audio_layout="$(tag "$rec")" -metadata:s:a:0 handler_name=celeste -metadata:s:a:1 handler_name=Chat -metadata:s:a:2 handler_name=PC -metadata:s:a:3 handler_name=Microphone "$D/Replay_zz_with_groups.mp4"
mk -metadata:s:a:0 handler_name="System (all audio)" -metadata:s:a:1 handler_name="Discord (app)" -metadata:s:a:2 handler_name="Spotify (app)" -metadata:s:a:3 handler_name="Microphone" "$D/Replay_zz_legacy_titles.mp4"
rec2='G:custom1,My%20old%20group,i;G:pc,PC,i;S:0,custom1,app:celeste;S:1,custom1,app:discord;S:2,pc,system;S:3,pc,mic'
mk -metadata:g shadowless_audio_layout="$(tag "$rec2")" -metadata:s:a:0 handler_name=celeste -metadata:s:a:1 handler_name=discord -metadata:s:a:2 handler_name=PC -metadata:s:a:3 handler_name=Microphone "$D/Replay_zz_legacy_custom_group.mp4"
