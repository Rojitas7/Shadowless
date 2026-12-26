cd /work; Xwayland :9 -noreset >/work/xwl.log 2>&1 & sleep 2; export DISPLAY=:9
SDL_VIDEODRIVER=x11 ffplay -v error -f lavfi -i testsrc2=size=640x360:rate=30 -x 640 -y 360 >/work/ffplay.log 2>&1 & sleep 3
xprop -root _NET_CLIENT_LIST 2>&1 | head -2; xprop -root 2>&1 | grep -i "client\|WIN" | head -3
ids=$(xprop -root _NET_CLIENT_LIST 2>/dev/null | grep -o '0x[0-9a-f]*'); echo "ids=$ids"
