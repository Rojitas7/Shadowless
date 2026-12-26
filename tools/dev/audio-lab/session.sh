#!/bin/bash
# Audio-capture validation lab: a SANDBOXED private PipeWire + WirePlumber + pipewire-pulse session.
# Isolation (all enforced by bubblewrap, not by convention):
#   - new user/ipc/pid/net/uts namespaces: no abstract-socket access (X11, D-Bus), no network;
#   - /run, /tmp are fresh tmpfs: the user's /run/user/<uid> (PipeWire, PulseAudio, Wayland, portals, system bus) does not exist inside;
#   - the user's home is NOT mounted (HOME is inside the lab directory); /usr and /etc are read-only;
#   - /dev is minimal (null, zero, urandom, tty, shm): no /dev/dri (no GPU/KMS => no screen capture is possible), no /dev/snd (no sound hardware);
#   - the only audio devices are two null nodes defined below ("Test Output", "Test Mic"); WirePlumber has ALSA/Bluetooth/camera monitors disabled.
# usage: session.sh <base-dir> <command...>   (a fresh mktemp directory under <base-dir> is created and printed; it is never deleted by this script)
#        the command runs inside the sandbox; the lab directory is /work, this folder is /lab (read-only).
set -eu
HERE=$(cd "$(dirname "$0")" && pwd)
BASE=$(readlink -f "$1"); shift
W=$(mktemp -d -p "$BASE" audio-lab.XXXXXX); chmod 700 "$W"
mkdir -p "$W/xdg" "$W/home" "$W/config/pipewire/pipewire.conf.d" "$W/config/wireplumber/wireplumber.conf.d" "$W/state" "$W/cache" "$W/data"; chmod 700 "$W/xdg"
cat > "$W/config/pipewire/pipewire.conf.d/10-lab.conf" <<'CONF'
context.objects = [
  { factory = adapter
    args = { factory.name = support.null-audio-sink node.name = lab_output node.description = "Test Output"
             media.class = Audio/Sink audio.position = [ FL FR ] object.linger = true } }
  { factory = adapter
    args = { factory.name = support.null-audio-sink node.name = lab_headset node.description = "Test Headset"
             media.class = Audio/Sink audio.position = [ FL FR ] object.linger = true } }
  { factory = adapter
    args = { factory.name = support.null-audio-sink node.name = lab_mic node.description = "Test Mic"
             media.class = Audio/Source/Virtual audio.position = [ FL FR ] object.linger = true } }
]
CONF
cat > "$W/config/wireplumber/wireplumber.conf.d/90-lab.conf" <<'CONF'
wireplumber.profiles = { main = { monitor.alsa = disabled, monitor.alsa-midi = disabled, monitor.bluez = disabled, monitor.bluez-midi = disabled, monitor.libcamera = disabled, monitor.v4l2 = disabled } }
CONF
cat > "$W/inner.sh" <<'CONF'
#!/bin/bash
pipewire >/work/pipewire.log 2>&1 & PW=$!
sleep 1; wireplumber >/work/wireplumber.log 2>&1 & WP=$!
pipewire-pulse >/work/pulse.log 2>&1 & PP=$!
sleep 2
if [ -n "${LAB_WAYLAND:-}" ]; then   # an EMPTY private headless compositor (pixman, no GPU): some GSR code paths want a display connection
  if [ -n "${LAB_RENDER_NODE:-}" ]; then R="WLR_RENDERER=gles2 WLR_RENDER_DRM_DEVICE=$LAB_RENDER_NODE"; else R="WLR_RENDERER=pixman"; fi
  env WLR_BACKENDS=headless $R WLR_LIBINPUT_NO_DEVICES=1 sway -c /dev/null >/work/sway.log 2>&1 & SW=$!
  for i in $(seq 40); do ls /work/xdg/wayland-[0-9] >/dev/null 2>&1 && break; sleep 0.2; done
  export WAYLAND_DISPLAY=$(cd /work/xdg && ls wayland-[0-9] 2>/dev/null | head -1)
fi
pactl set-default-sink lab_output; pactl set-default-source lab_mic
"$@"; rc=$?
kill ${SW:-} $PP $WP $PW 2>/dev/null; wait 2>/dev/null; exit $rc
CONF
echo "audio-lab: $W" >&2
RENDER=(); [ -z "${LAB_RENDER_NODE:-}" ] || RENDER=(--dev-bind "$LAB_RENDER_NODE" "$LAB_RENDER_NODE")   # optional: ONE render node (cannot scan out or read any screen)
[ -z "${LAB_NVIDIA:-}" ] || for n in /dev/nvidia0 /dev/nvidiactl /dev/nvidia-modeset /dev/nvidia-uvm; do RENDER+=(--dev-bind "$n" "$n"); done   # GPU compute/encode nodes only (no display, no KMS)
if [ -n "${LAB_RENDER_NODE:-}" ]; then   # same recipe as e2e-capture/run.sh: libdrm resolves the render FD via sysfs; NVIDIA EGL reads its module metadata
  read -r maj min < <(stat -Lc '%t %T' -- "$LAB_RENDER_NODE"); sl="/sys/dev/char/$((16#$maj)):$((16#$min))"
  if sr=$(realpath -e -- "$sl") && sg=$(realpath -e -- "$sl/device"); then RENDER+=(--ro-bind "$sg" "$sg" --dir /sys/dev/char --symlink "$sr" "$sl"); fi
  [ -z "${LAB_NVIDIA:-}" ] || RENDER+=(--ro-bind /sys/module/nvidia /sys/module/nvidia --ro-bind-try /sys/module/nvidia_uvm /sys/module/nvidia_uvm)
  # NVIDIA EGL also opens the GPU's primary node; never DRM master here (no CAP_SYS_ADMIN), so no scanout is readable
  if [ -n "${LAB_NVIDIA:-}" ] && [ -n "${sg:-}" ]; then for c in "$sg"/drm/card[0-9]*; do cd_=/dev/dri/${c##*/}; [ -c "$cd_" ] || continue
    read -r cmaj cmin < <(stat -Lc '%t %T' -- "$cd_"); RENDER+=(--dev-bind "$cd_" "$cd_" --symlink "$c" "/sys/dev/char/$((16#$cmaj)):$((16#$cmin))"); break; done; fi
fi
[ -z "${LAB_ENGINE_BIN:-}" ] || RENDER+=(--ro-bind "$LAB_ENGINE_BIN" /engine)   # optional: read-only engine binary under test
[ -z "${LAB_CORE_BIN:-}" ] || RENDER+=(--ro-bind "$LAB_CORE_BIN" /core-bin)   # optional: read-only shadowless-core binary under test
[ -z "${LAB_BENCH_DIR:-}" ] || RENDER+=(--ro-bind "$LAB_BENCH_DIR" /bench)   # optional: read-only audio-bench directory
exec bwrap --unshare-all --die-with-parent --new-session \
  --ro-bind /usr /usr --symlink usr/lib /lib --symlink usr/lib /lib64 --symlink usr/bin /bin --symlink usr/bin /sbin --ro-bind /etc /etc \
  --proc /proc --dev /dev --tmpfs /tmp --tmpfs /run \
  "${RENDER[@]}" --bind "$W" /work --ro-bind "$HERE" /lab \
  --clearenv --setenv PATH /usr/bin --setenv HOME /work/home --setenv LANG C.UTF-8 --setenv XDG_RUNTIME_DIR /work/xdg --setenv XDG_CONFIG_HOME /work/config \
  --setenv XDG_STATE_HOME /work/state --setenv XDG_CACHE_HOME /work/cache --setenv XDG_DATA_HOME /work/data --setenv TMPDIR /tmp --setenv LAB_WAYLAND "${LAB_WAYLAND:-}" --setenv LAB_RENDER_NODE "${LAB_RENDER_NODE:-}" \
  --chdir /work \
  dbus-run-session -- bash /work/inner.sh "$@"
