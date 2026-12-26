# Private environment for the portal lab. SOURCE this; never run against the real session.
# Everything lives under $LAB (default: scratch dir); real XDG_*, WAYLAND_DISPLAY, DBUS are replaced.
: "${LAB:?set LAB to a short private dir, e.g. /tmp/pl}"
export LAB
export XDG_RUNTIME_DIR="$LAB/run"
export XDG_DATA_HOME="$LAB/data" XDG_CONFIG_HOME="$LAB/config" XDG_STATE_HOME="$LAB/state" XDG_CACHE_HOME="$LAB/cache"
export DBUS_SESSION_BUS_ADDRESS="unix:path=$LAB/run/bus"
export XDG_CURRENT_DESKTOP=sway XDG_SESSION_TYPE=wayland XDG_SESSION_DESKTOP=sway
export HOME_REAL="$HOME"
unset WAYLAND_DISPLAY DISPLAY HYPRLAND_INSTANCE_SIGNATURE HYPRLAND_CMD DBUS_SYSTEM_BUS_ADDRESS \
      PIPEWIRE_REMOTE PIPEWIRE_RUNTIME_DIR PULSE_SERVER PULSE_RUNTIME_PATH SWAYSOCK
export WLR_BACKENDS=headless WLR_RENDERER=${WLR_RENDERER:-gles2} WLR_RENDER_DRM_DEVICE=${WLR_RENDER_DRM_DEVICE:-/dev/dri/renderD128} WLR_LIBINPUT_NO_DEVICES=1
