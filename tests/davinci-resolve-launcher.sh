#!/usr/bin/bash
# Tests what opens DaVinci Resolve on the most powerful graphics card: on false computers, with a
# false Resolve that says what it was asked for.
set -euo pipefail
here="$(cd "$(dirname "$0")/.." && pwd)"
work="$(mktemp -d)"
trap 'rm -rf "$work"' EXIT
export LC_ALL=C
unset "${!DRI_PRIME@}" "${!ROCR_VISIBLE_DEVICES@}" "${!GPU_DEVICE_ORDINAL@}" "${!CUDA_VISIBLE_DEVICES@}" \
    "${!OCL_ICD_@}" "${!__NV_@}" "${!__GLX_@}" "${!__VK_LAYER_NV_@}"

is() {
    if [[ $2 == "$3" ]]; then echo "ok   $1"; else echo "FAIL $1: expected '$2', got '$3'"; exit 1; fi
}

# As it is once installed, in a home directory with a space.
app="$work/my home/davinci-resolve"
mkdir -p "$app/resolve/bin"
cp "$here/system/pixodrome-davinci-resolve-launcher" "$app/launcher"
cat > "$app/resolve/bin/resolve" <<'END'
#!/usr/bin/bash
env | grep -E '^(DRI_PRIME|ROCR_|GPU_DEVICE|CUDA_|OCL_ICD|__)' | sort
[[ $# == 0 ]] || printf 'argument: %s\n' "$@"
END
chmod +x "$app/resolve/bin/resolve"

# A new computer without any graphics card, then its cards.
computer() {
    export PIXODROME_ROOT="$work/$1"
    mkdir -p "$PIXODROME_ROOT"/{dev/dri,etc/OpenCL/vendors,usr/lib64,sys/class/{drm,kfd/kfd/topology/nodes/0}}
    printf '%s\n' "simd_count 0" "drm_render_minor 0" > "$PIXODROME_ROOT/sys/class/kfd/kfd/topology/nodes/0/properties"
}
# One of these, by its number.
card() {
    mkdir -p "$PIXODROME_ROOT/sys/class/drm/renderD$1/device"
    : > "$PIXODROME_ROOT/dev/dri/renderD$1"
}
# NODE NUMBER BUS UNITS MHZ IDENTIFIER [GENERATION]: as the driver of AMD describes it to ROCm, with
# two "simd" in each unit.
amd() {
    card "$2"
    mkdir -p "$PIXODROME_ROOT/sys/class/kfd/kfd/topology/nodes/$1"
    printf '%s\n' "simd_count $(($4 * 2))" "simd_per_cu 2" "gfx_target_version ${7:-100300}" \
        "location_id $(($3 << 8))" "domain 0" "drm_render_minor $2" "max_engine_clk_fcompute $5" \
        "unique_id $6" > "$PIXODROME_ROOT/sys/class/kfd/kfd/topology/nodes/$1/properties"
}
dedicated() { echo samsung > "$PIXODROME_ROOT/sys/class/drm/renderD$1/device/mem_info_vram_vendor"; }
amd_opencl() { echo libamdocl64.so.7 > "$PIXODROME_ROOT/etc/OpenCL/vendors/amdocl64.icd"; }

# What Resolve is given on this computer, with these variables of the user.
opened() { env "$@" "$app/launcher" 2>&1; }

computer two-amd
amd 1 128 0x59 2 2200 0
amd 2 129 0x03 96 2500 11240984669916802001
big="DRI_PRIME=pci-0000_03_00_0
ROCR_VISIBLE_DEVICES=GPU-9c0000000000abd1"
is "two chips of AMD: the big one draws and computes" "$big" "$(opened)"
is "what it was asked to open" "$big
argument: a file.drp
argument: *" "$("$app/launcher" "a file.drp" "*" 2>&1)"
is "the cards that DRI_PRIME=1 asks for are not known: nothing changes" "DRI_PRIME=1" "$(opened DRI_PRIME=1)"
is "the user prefers the small one: it computes too, by its rank as it has no identifier" \
    "DRI_PRIME=pci-0000_59_00_0
ROCR_VISIBLE_DEVICES=0" "$(opened DRI_PRIME=pci-0000_59_00_0)"
is "a card that is not there" "DRI_PRIME=pci-0000_77_00_0" "$(opened DRI_PRIME=pci-0000_77_00_0)"
for choice in ROCR_VISIBLE_DEVICES=0 ROCR_VISIBLE_DEVICES= GPU_DEVICE_ORDINAL=1; do
    is "the user has said which one computes: $choice" "$choice" "$(opened "$choice")"
done
# They do not change what the OpenCL of AMD sees.
for other in HIP_VISIBLE_DEVICES=0 HSA_OVERRIDE_GFX_VERSION=10.3.0 CUDA_VISIBLE_DEVICES=0; do
    is "another tool uses $other" "$big" "$(opened "$other" | grep -v ^CUDA)"
done

computer two-amd-the-big-one-first
amd 1 128 0x03 96 2500 11240984669916802001
amd 2 129 0x59 2 2200 0
is "the big one is the first" "$big" "$(opened)"

computer no-identifier
amd 1 128 0x59 2 2200 0
amd 2 129 0x44 16 2000 0
amd 10 130 0x03 36 2500 0
is "none has an identifier: the rank, in the order of ROCm" "DRI_PRIME=pci-0000_03_00_0
ROCR_VISIBLE_DEVICES=2" "$(opened)"
rm "$PIXODROME_ROOT/dev/dri/renderD129"
is "ROCm does not count the one that this user cannot open" "DRI_PRIME=pci-0000_03_00_0
ROCR_VISIBLE_DEVICES=1" "$(opened)"

computer too-old-for-rocm
amd 1 128 0x03 40 1000 0 70001
amd 2 129 0x59 2 2200 0
is "ROCm refuses the big one: the one that can compute, still counted second" "DRI_PRIME=pci-0000_59_00_0
ROCR_VISIBLE_DEVICES=1" "$(opened)"

computer one-amd
amd 1 128 0x03 96 2500 11240984669916802001
is "one card: nothing changes" "" "$(opened)"

computer amd-unknown
card 128
card 129
is "two cards that say nothing: nothing changes" "" "$(opened)"
rm -r "$PIXODROME_ROOT/sys/class/kfd"
is "nor without the driver that computes" "" "$(opened)"
amd 1 128 0x03 96 2500 0
amd 2 129 0x59 2 2200 0
for node in 1 2; do echo "simd_count many" > "$PIXODROME_ROOT/sys/class/kfd/kfd/topology/nodes/$node/properties"; done
is "nor with a description that means nothing" "" "$(opened 2> /dev/null)"

computer intel-and-amd
card 128
amd 1 129 0x03 32 2500 9
amd_opencl
alone="DRI_PRIME=pci-0000_03_00_0
ROCR_VISIBLE_DEVICES=GPU-0000000000000009"
is "Intel, which cannot compute, and AMD" "$alone" "$(opened)"
echo libigdrcl.so > "$PIXODROME_ROOT/etc/OpenCL/vendors/intel.icd"
is "Intel, which can compute, and AMD: only the OpenCL of AMD is seen" "$(sort <<< "$alone
OCL_ICD_FILENAMES=libamdocl64.so.7
OCL_ICD_VENDORS=$app/none")" "$(opened)"
is "the user has chosen another OpenCL" "$(sort <<< "$alone
OCL_ICD_VENDORS=/mine")" "$(opened OCL_ICD_VENDORS=/mine)"
rm "$PIXODROME_ROOT/etc/OpenCL/vendors/amdocl64.icd"
is "the OpenCL of AMD is not there: no other one is hidden" "$alone" "$(opened)"

# As its driver says it is there. With CUDA or not.
nvidia() { mkdir -p "$PIXODROME_ROOT/proc/driver/nvidia/gpus/0000:$1:00.0"; }
cuda() { : > "$PIXODROME_ROOT/usr/lib64/libcuda.so.1"; }
offload="__GLX_VENDOR_LIBRARY_NAME=nvidia
__NV_PRIME_RENDER_OFFLOAD=1
__VK_LAYER_NV_optimus=NVIDIA_only"
on_nvidia="ROCR_VISIBLE_DEVICES=
$offload"

computer laptop-intel-nvidia
card 128
card 129
nvidia 01
is "NVIDIA without what computes: nothing changes" "" "$(opened)"
cuda
is "a laptop with Intel and NVIDIA: NVIDIA draws and computes" "$on_nvidia" "$(opened)"
is "the menu of the desktop has asked for NVIDIA too" "$on_nvidia" \
    "$(opened __NV_PRIME_RENDER_OFFLOAD=1 __GLX_VENDOR_LIBRARY_NAME=nvidia __VK_LAYER_NV_optimus=NVIDIA_only)"
for choice in __NV_PRIME_RENDER_OFFLOAD=0 __GLX_VENDOR_LIBRARY_NAME=mesa __VK_LAYER_NV_optimus=non_NVIDIA_only \
    DRI_PRIME=1 CUDA_VISIBLE_DEVICES=0 ROCR_VISIBLE_DEVICES=0; do
    is "the user has chosen: $choice" "$choice" "$(opened "$choice")"
done
card 130
nvidia 02
is "two cards of NVIDIA: nothing changes" "" "$(opened)"

computer laptop-amd-nvidia
amd 1 128 0xc5 12 2700 0
card 129
nvidia 01
cuda
is "a laptop with AMD and NVIDIA: NVIDIA draws, and AMD does not compute" "$on_nvidia" "$(opened)"
dedicated 128
is "two dedicated cards, AMD and NVIDIA: nothing changes" "" "$(opened)"

computer amd-and-free-nvidia-driver
amd 1 128 0xc5 12 2700 0
card 129
is "NVIDIA without its driver, which cannot compute: AMD does" "DRI_PRIME=pci-0000_c5_00_0
ROCR_VISIBLE_DEVICES=0" "$(opened)"

computer one-nvidia
card 128
nvidia 01
cuda
is "one card of NVIDIA: nothing changes" "" "$(opened)"
