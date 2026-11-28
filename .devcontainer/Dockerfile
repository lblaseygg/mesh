# Linux image for headless Mesh builds. Build context is the repository root
# (see .devcontainer/devcontainer.json). The Rust channel is read from
# rust-toolchain.toml; it is not hardcoded here.
#
# This image can compile the workspace, including GPUI's Linux wayland and
# x11 features once that crate is linked. It does not run the desktop UI:
# there is no display server, and the Wayland, X11, and Vulkan packages are
# compile-time dependencies only. See docs/adr/0005-docker.md.

FROM ubuntu:24.04

ENV DEBIAN_FRONTEND=noninteractive \
    LANG=C.UTF-8 \
    LC_ALL=C.UTF-8 \
    RUSTUP_HOME=/usr/local/rustup \
    CARGO_HOME=/usr/local/cargo \
    PATH=/usr/local/cargo/bin:/usr/local/sbin:/usr/local/bin:/usr/sbin:/usr/bin:/sbin:/bin \
    CARGO_TERM_COLOR=always

SHELL ["/bin/bash", "-o", "pipefail", "-c"]

# GPUI's wayland and x11 features (gpui_linux) need these at compile time:
# libxkbcommon and fontconfig are probed with pkg-config, and font-kit is
# turned on by those features. SQLite headers are here for mesh-store.
# libvulkan is what gpui_wgpu loads. None of this starts a compositor.
RUN apt-get update && apt-get install -y --no-install-recommends \
        build-essential \
        ca-certificates \
        clang \
        cmake \
        curl \
        git \
        libclang-dev \
        libfontconfig-dev \
        libglib2.0-dev \
        libsqlite3-dev \
        libssl-dev \
        libvulkan-dev \
        libvulkan1 \
        libwayland-dev \
        libx11-dev \
        libx11-xcb-dev \
        libxcb-render0-dev \
        libxcb-shape0-dev \
        libxcb-xfixes0-dev \
        libxcb1-dev \
        libxkbcommon-dev \
        libxkbcommon-x11-dev \
        libzstd-dev \
        pkg-config \
        python3 \
        sqlite3 \
    && rm -rf /var/lib/apt/lists/* \
    && git config --system --add safe.directory /workspace \
    && git config --system --add safe.directory '*'

RUN curl --proto '=https' --tlsv1.2 -fsSL https://sh.rustup.rs \
        | sh -s -- -y --default-toolchain none --profile minimal --no-modify-path

# Channel, components, and targets come from the repo pin. These layers
# invalidate only when that pin or the installer changes.
COPY rust-toolchain.toml /tmp/mesh-toolchain/rust-toolchain.toml
COPY .devcontainer/install-toolchain.py /tmp/mesh-toolchain/install-toolchain.py
RUN python3 /tmp/mesh-toolchain/install-toolchain.py

# Prebuilt cargo-nextest. CI runs `cargo nextest` from this image.
ARG NEXTEST_VERSION=0.9.152
RUN curl -fsSL "https://get.nexte.st/${NEXTEST_VERSION}/linux" \
        | tar zxf - -C "${CARGO_HOME}/bin" \
    && cargo nextest --version \
    && chmod -R a+rX "${RUSTUP_HOME}" "${CARGO_HOME}" \
    && rm -rf /tmp/mesh-toolchain

WORKDIR /workspace
CMD ["bash"]
