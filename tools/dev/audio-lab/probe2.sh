cd /work; /lab/app.sh Discord 440 & sleep 2
for a in "default_output" "device:lab_output.monitor" "app:Discord"; do
  timeout -s INT 3 gpu-screen-recorder -v yes -a "$a" -o q.mp3 >q.log 2>&1; echo "[$a] rc=$? $(head -c 300 q.log | tr '\n' ' ')"
done
which gdb valgrind strace 2>/dev/null; ls /usr/bin | grep -c gdb
