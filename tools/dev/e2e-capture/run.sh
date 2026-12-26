#!/bin/bash
set -euo pipefail
umask 077
export PATH=/usr/bin OPENBLAS_NUM_THREADS=1
here=$(cd -- "$(dirname -- "${BASH_SOURCE[0]}")" && pwd)
die() { printf 'e2e-capture: %s\n' "$*" >&2; exit 2; }
usage() {
    echo 'Usage: run.sh --bundle DIR --out NEW_DIR [--encoder gpu|cpu] [--scenarios 12] [--group-rules]'
    echo '       run.sh --self-check [--bundle DIR]'
}
bundle= out= selected=12 encoder=gpu check=0 group_rules=0
while (( $# )); do
    case $1 in
        --help|-h) usage; exit ;;
        --self-check) check=1; shift ;;
        --group-rules) group_rules=1; shift ;;
        --bundle|--out|--scenarios|--encoder)
            (( $# >= 2 )) && [[ -n $2 && $2 != --* ]] || die "$1 requires a value"
            case $1 in
                --bundle) bundle=$2 ;;
                --out) out=$2 ;;
                --scenarios) selected=$2 ;;
                --encoder) encoder=$2 ;;
            esac
            shift 2 ;;
        *) usage >&2; die "unknown option $1" ;;
    esac
done
[[ $encoder == gpu || $encoder == cpu ]] || die "invalid encoder: $encoder"
[[ $selected =~ ^([1-9]|1[0-3])(,([1-9]|1[0-3]))*$ ]] || die "invalid scenario list: $selected"
IFS=, read -r -a scenarios <<< "$selected"
declare -A seen=()
for number in "${scenarios[@]}"; do
    [[ ! ${seen[$number]+present} ]] || die "duplicate scenario $number"
    seen[$number]=1
done
deps=(bwrap unshare timeout python3 ffmpeg ffprobe mpv dbus-run-session dbus-daemon dbus-uuidgen
      gdbus sway pipewire wireplumber pipewire-pulse pactl pw-dump pw-link pw-cat cc tee)
[[ ! ${seen[13]+present} ]] || deps+=(grim)
for tool in "${deps[@]}"; do
    [[ -x /usr/bin/$tool ]] || die "required executable /usr/bin/$tool is missing"
done
for tool in xdg-desktop-portal xdg-desktop-portal-hyprland; do
    [[ -x /usr/lib/$tool ]] || die "required executable /usr/lib/$tool is missing"
done
if [[ -n $bundle ]]; then
    bundle=$(realpath -e -- "$bundle") || die 'bundle directory does not exist'
    for binary in bin/shadowless-core bin/shadowless-app engine/gpu-screen-recorder; do
        [[ -f $bundle/$binary && -x $bundle/$binary && ! -L $bundle/$binary ]] ||
            die "bundle executable missing or symlinked: $binary"
        [[ $(realpath -e -- "$bundle/$binary") == "$bundle/$binary" ]] ||
            die "bundle executable escapes directory: $binary"
    done
    [[ -f $bundle/test.sh && ! -L $bundle/test.sh ]] || die 'bundle test.sh missing or symlinked'
fi
render=${E2E_RENDER_NODE:-/dev/dri/renderD128}
nvidia=0
[[ $render =~ ^/dev/dri/renderD[0-9]+$ ]] || die 'E2E_RENDER_NODE must name a DRM render node'
if [[ -c $render && ! -L $render && -r $render && -w $render ]]; then
    # No --remount-ro: bwrap remounts with nodev, which blocks opening the node; a ro mount adds nothing for a char device.
    gpu=(--dir /dev/dri --dev-bind "$render" "$render")
    # libdrm resolves the opened render FD through sysfs to obtain PCI and
    # driver metadata. Only expose that GPU's subtree.
    read -r major minor < <(stat -Lc '%t %T' -- "$render")
    sys_link="/sys/dev/char/$((16#$major)):$((16#$minor))"
    if sys_render=$(realpath -e -- "$sys_link") &&
       sys_gpu=$(realpath -e -- "$sys_link/device") &&
       [[ $sys_gpu == /sys/devices/* && $sys_render == "$sys_gpu/drm/${render##*/}" ]]; then
        gpu+=(--ro-bind "$sys_gpu" "$sys_gpu" --dir /sys/dev/char --symlink "$sys_render" "$sys_link")
    fi
    # The proprietary NVIDIA driver serves EGL/GBM and NVENC only through its own
    # control and compute nodes. Keep nvidia-caps outside the device set.
    if [[ -n ${sys_gpu:-} && $(basename -- "$(realpath -e -- "$sys_gpu/driver" 2>/dev/null)") == nvidia ]]; then
        for node in /dev/nvidiactl /dev/nvidia0 /dev/nvidia-modeset /dev/nvidia-uvm; do
            [[ -c $node && ! -L $node ]] && gpu+=(--dev-bind "$node" "$node")
        done
        # NVIDIA EGL reads its own module metadata (version, params); nothing else of /sys/module.
        gpu+=(--ro-bind /sys/module/nvidia /sys/module/nvidia
              --ro-bind-try /sys/module/nvidia_uvm /sys/module/nvidia_uvm
              --setenv E2E_GPU_DRIVER nvidia)
        nvidia=1
        # Keep the primary node allowed by the verified recipe. The sandbox is never
        # DRM master (the user's compositor is) and has no CAP_SYS_ADMIN, so the kernel
        # withholds framebuffer handles: no KMS scanout can be read through it.
        for card in "$sys_gpu"/drm/card[0-9]*; do
            card_dev=/dev/dri/${card##*/}
            [[ -c $card_dev && ! -L $card_dev ]] || continue
            read -r cmaj cmin < <(stat -Lc '%t %T' -- "$card_dev")
            gpu+=(--dev-bind "$card_dev" "$card_dev"
                  --symlink "$card" "/sys/dev/char/$((16#$cmaj)):$((16#$cmin))"
                  --setenv E2E_CARD_NODE "$card_dev")
            break
        done
    fi
else
    gpu=()
fi
foundation=(--unshare-user --unshare-ipc --unshare-pid --unshare-uts
    --cap-drop ALL --disable-userns --die-with-parent --new-session --clearenv
    --ro-bind /usr /usr --symlink usr/lib /lib --symlink usr/lib /lib64
    --symlink usr/bin /bin --symlink usr/bin /sbin
    --proc /proc --dev /dev --dir /etc --tmpfs /tmp --tmpfs /run --tmpfs /var --tmpfs /work
    --ro-bind "$here" /harness --chdir /work
    --setenv PATH /usr/bin --setenv LANG C.UTF-8 --setenv TMPDIR /tmp
    --setenv HOME /work/home --setenv XDG_RUNTIME_DIR /work/xdg
    --setenv XDG_CONFIG_HOME /work/config --setenv XDG_CACHE_HOME /work/cache
    --setenv XDG_STATE_HOME /work/state --setenv XDG_DATA_HOME /work/data
    --setenv OPENBLAS_NUM_THREADS 1 --setenv PYTHONDONTWRITEBYTECODE 1
    --setenv HOST_PID_NS "$(readlink /proc/self/ns/pid)"
    --setenv HOST_IPC_NS "$(readlink /proc/self/ns/ipc)"
    --setenv HOST_USER_NS "$(readlink /proc/self/ns/user)"
    --setenv HOST_NET_NS "$(readlink /proc/self/ns/net)"
    --setenv E2E_RENDER_NODE "$render" --setenv E2E_ENCODER "$encoder"
    --setenv E2E_GROUP_RULES "$group_rules"
    --setenv E2E_LIVE_ENTRY "${E2E_LIVE_ENTRY:-/harness/session.py}" --setenv E2E_BENCH "${E2E_BENCH:-}")
# Opt-in hooks for tools/dev/bench-lab (unset: unchanged E2E behaviour): extra read-only mounts as "src=dst;...".
if [[ -n ${E2E_EXTRA_RO:-} ]]; then
    IFS=';' read -r -a extra_ro <<< "$E2E_EXTRA_RO"
    for pair in "${extra_ro[@]}"; do
        [[ $pair == /*=/* ]] || die "invalid E2E_EXTRA_RO entry: $pair"
        foundation+=(--ro-bind "${pair%%=*}" "${pair#*=}")
    done
fi
for file in /etc/fonts /etc/ld.so.cache; do
    foundation+=(--ro-bind-try "$file" "$file")
done
# Leave loopback down. Only Unix-domain sockets are needed in the lab.
sandbox=(unshare --user --map-current-user --net bwrap "${foundation[@]}" "${gpu[@]}")
if (( check )); then
    [[ -z $out ]] || die '--self-check cannot be combined with --out'
    timeout -k 2 15 "${sandbox[@]}" /harness/isolation.sh check </dev/null
    echo 'PASS network, PID, IPC, user, filesystem, environment, device and dependency checks'
    if (( ! ${#gpu[@]} )); then
        printf 'UNVERIFIED live DRM rendering (render node unavailable: %s)\n' "$render"
    fi
    [[ -z $bundle ]] || echo 'PASS bundle layout'
    exit
fi
[[ -n $bundle && -n $out ]] || { usage >&2; exit 2; }
out=$(realpath -m -- "$out")
mkdir -- "$out" || die 'output must be a new directory with an existing parent'
mkdir -- "$out"/{clips,ffprobe,measurements,logs}
(cd -- "$bundle" && timeout 15 sha256sum bin/shadowless-core bin/shadowless-app engine/gpu-screen-recorder)     >"$out/logs/bundle-sha256.txt"
if (( nvidia )); then
    for number in "${scenarios[@]}"; do
        mkdir -- "$out/logs/$number"
        echo "Running scenario $number (portal, encoder $encoder)"
        status=0
        media=()
        (( number == 10 )) && media=(--size 268435456 --tmpfs /media)   # too small to combine audio tracks
        timeout -k 10 "${E2E_TIMEOUT:-300}" "${sandbox[@]}" "${media[@]}" --bind "$out" /out \
            --ro-bind "$bundle/bin/shadowless-core" /bundle/bin/shadowless-core \
            --ro-bind "$bundle/bin/shadowless-app" /bundle/bin/shadowless-app \
            --ro-bind "$bundle/engine/gpu-screen-recorder" /bundle/engine/gpu-screen-recorder \
            /harness/isolation.sh live "$number" </dev/null >"$out/logs/$number/session.log" 2>&1 || status=$?
        printf '%s\n' "$status" >"$out/logs/$number/session.exit"
    done
else
    printf 'Expected an accessible NVIDIA render node: %s\n' "$render" >"$out/logs/preflight.log"
fi
[[ ${E2E_SKIP_REPORT:-0} == 1 ]] && exit 0
exec /usr/bin/python3 -B "$here/report.py" "$out" "$encoder" "${scenarios[@]}"
