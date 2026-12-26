cd /work; Xwayland :9 -noreset >/work/xwl.log 2>&1 & sleep 2; export DISPLAY=:9
echo "DISPLAY=$DISPLAY WAYLAND_DISPLAY=${WAYLAND_DISPLAY:-} xprop-root: $(xprop -root -len 40 2>&1 | head -1 | cut -c1-60)"
/lab/app.sh Discord 440 >/dev/null 2>&1 & sleep 2
timeout -s INT 4 gpu-screen-recorder -a "app:Discord" -o q.mp3 >q.log 2>&1; echo "rc=$? $(head -c 300 q.log | tr '\n' ' ')"; ls -la q.mp3 | awk '{print $5}'
python3 /lab/freqs.py q.mp3 | cut -c1-200
