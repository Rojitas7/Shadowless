cd /work; ls -la /work/xdg | head -8; tail -3 /work/sway.log 2>/dev/null; echo "WAYLAND_DISPLAY=${WAYLAND_DISPLAY:-}"
gdb -batch -ex run -ex "info sharedlibrary" --args gpu-screen-recorder -a default_output -o q.mp3 2>&1 | grep -E "^(0x|From)|/usr/lib" | awk '{print $NF}' | grep -E "EGL|wayland|X11|GL|drm|pipewire|pulse|nvidia|vaapi" | head -12
