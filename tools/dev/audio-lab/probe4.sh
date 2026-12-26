cd /work; echo "WAYLAND_DISPLAY=${WAYLAND_DISPLAY:-} node=$(ls /dev/dri 2>&1 | tr '\n' ' ')"
/lab/app.sh Discord 440 >/dev/null 2>&1 & sleep 2
gdb -batch -ex run -ex "x/3i \$pc" -ex "info registers rax rdi rsi" -ex bt --args gpu-screen-recorder -a "app:Discord" -o q.mp3 2>&1 | grep -vE "^\[|warning|Using host|libthread|Missing|^$|Download|debuginfod|This GDB" | cut -c1-150 | head -14
