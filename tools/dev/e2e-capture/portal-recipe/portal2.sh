#!/bin/bash
export XDG_RUNTIME_DIR=/tmp/xdg HOME=/tmp/home XDG_CONFIG_HOME=/tmp/home/.config; mkdir -m700 -p $XDG_RUNTIME_DIR $HOME/.config/hypr $HOME/.config/xdg-desktop-portal
printf 'screencopy {\n  custom_picker_binary = /probe/picker.sh\n}\n' > $HOME/.config/hypr/xdph.conf
printf '[preferred]\ndefault=hyprland\n' > $HOME/.config/xdg-desktop-portal/portals.conf
printf 'xwayland disable\noutput * mode 1280x720\n' > /tmp/sway.conf
WLR_BACKENDS=headless WLR_RENDERER=gles2 WLR_RENDER_DRM_DEVICE=/dev/dri/renderD128 WLR_LIBINPUT_NO_DEVICES=1 sway -c /tmp/sway.conf >/tmp/sway.log 2>&1 &
for i in $(seq 50); do ls $XDG_RUNTIME_DIR/wayland-? >/dev/null 2>&1 && break; sleep 0.1; done
export WAYLAND_DISPLAY=$(basename $(ls $XDG_RUNTIME_DIR/wayland-? | head -1)) XDG_CURRENT_DESKTOP=Hyprland
pipewire >/tmp/pw.log 2>&1 & sleep 0.5; wireplumber >/tmp/wp.log 2>&1 & sleep 1
/usr/lib/xdg-desktop-portal-hyprland >/tmp/xdph.log 2>&1 &
/usr/lib/xdg-desktop-portal -r >/tmp/xdp.log 2>&1 &
sleep 2
mpv --no-config --vo=gpu --gpu-context=wayland --ao=null --loop=inf --really-quiet 'av://lavfi:testsrc2=s=640x360:r=30' >/probe/out/mpv.log 2>&1 &
sleep 2
timeout -s INT 12 /engine/gpu-screen-recorder -w portal -f 30 -k h264 -encoder gpu -v yes -o /probe/out/portal-gpu.mp4 >/probe/out/gsr-gpu.log 2>&1
echo "gpu exit $?"
timeout -s INT 12 /engine/gpu-screen-recorder -w portal -f 30 -k h264 -encoder cpu -o /probe/out/portal-cpu.mp4 >/probe/out/gsr-cpu.log 2>&1
echo "cpu exit $?"
cp /tmp/xdph.log /tmp/xdp.log /probe/out/ 2>/dev/null
kill $(jobs -p) 2>/dev/null
