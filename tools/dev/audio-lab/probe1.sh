cd /work; /lab/app.sh Discord 440 & sleep 2
timeout -s INT 4 gpu-screen-recorder -a "app:Discord" -o p.mp3 >p.log 2>&1; echo "rc=$?"; cat p.log | head -12; ls -la p.mp3 2>&1 | cut -c1-80
