#!/usr/bin/env bash
# Installs everything BTF needs to build and run on Ubuntu (22.04 and later)
# and Debian-based systems: a C toolchain, the audio/input/window libraries
# Bevy links against, Vulkan drivers (Mesa: Intel, AMD; plus the loader for
# NVIDIA's own driver), and Rust itself (via rustup) if it isn't there yet.
#
#   ./install_deps.sh            # then: cargo run --release
#
# Re-running it is harmless.
set -euo pipefail

if ! command -v apt-get >/dev/null 2>&1; then
    echo "This script is for Ubuntu/Debian (apt). On other systems install:" >&2
    echo "  a C compiler, pkg-config, ALSA, libudev, Wayland, xkbcommon, X11 dev headers and Vulkan drivers." >&2
    exit 1
fi

SUDO=""
if [ "$(id -u)" -ne 0 ]; then
    SUDO="sudo"
fi

echo "== System packages"
$SUDO apt-get update
$SUDO apt-get install -y \
    build-essential pkg-config curl ca-certificates git \
    libasound2-dev libudev-dev \
    libwayland-dev libxkbcommon-dev libxkbcommon-x11-0 \
    libx11-dev libxcursor-dev libxi-dev libxrandr-dev \
    libvulkan1 mesa-vulkan-drivers vulkan-tools

# Intel graphics (Arc and built-in): the Mesa Vulkan driver above covers
# them. Arc cards want a recent kernel and Mesa (Ubuntu 24.04 or later, or
# the kisak-mesa PPA on older releases); on older Mesa the game may start
# slowly or fail to find a GPU.
if command -v lspci >/dev/null 2>&1 && lspci | grep -iE "vga|3d|display" | grep -qi intel; then
    echo "== Intel graphics found: Mesa's Vulkan driver (ANV) is installed."
    echo "   The game picks lighter settings on Intel the first time it runs (ESC > settings to change)."
fi

echo "== Rust"
if ! command -v cargo >/dev/null 2>&1; then
    if [ -x "$HOME/.cargo/bin/cargo" ]; then
        echo "Rust is installed in ~/.cargo but not on PATH: run  source \"\$HOME/.cargo/env\""
    else
        curl --proto '=https' --tlsv1.2 -sSf https://sh.rustup.rs | sh -s -- -y --profile minimal
        echo "Rust installed. Open a new terminal, or run:  source \"\$HOME/.cargo/env\""
    fi
else
    rustup update stable 2>/dev/null || true
    cargo --version
fi

echo "== Vulkan check"
if command -v vulkaninfo >/dev/null 2>&1; then
    vulkaninfo --summary 2>/dev/null | grep -E "deviceName|driverName" || echo "vulkaninfo found no GPU: check your graphics driver."
fi

echo
echo "Done. Build and run with:  cargo run --release"
echo "If the picture is wrong or it won't start, try another graphics API:  BTF_BACKEND=gl cargo run --release"
