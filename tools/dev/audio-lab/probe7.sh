cd /work; /lab/app.sh Discord 440 >/dev/null 2>&1 & sleep 2
t() { timeout -s INT 3 "$@" >q.log 2>&1; echo "rc=$? :: $* :: $(head -c 160 q.log | tr '\n' ' ')"; }
t gpu-screen-recorder -a default_output -o q.mp3
t gpu-screen-recorder -a default_output -ac aac -o q.m4a
t gpu-screen-recorder -a default_output -o q.opus
t gpu-screen-recorder -a default_output -o q.ogg
t gpu-screen-recorder -a default_output -f 30 -o q.mp3
t gpu-screen-recorder -w screen -a default_output -o q.mkv
t gpu-screen-recorder -w portal -a default_output -o q.mkv
