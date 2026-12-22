# Copyright (C) 2026 Mihawk-99
# SPDX-License-Identifier: GPL-3.0-or-later

ARG RUST_VERSION=1.91.1
FROM rust:${RUST_VERSION}-slim-trixie
ARG RADV_PACKAGES
RUN apt-get update && apt-get install -y --no-install-recommends git clang-19 llvm-19 meson ninja-build ${RADV_PACKAGES} \
    && rustup component add clippy rustfmt && rustup target add x86_64-unknown-freebsd
ENV PATH="/usr/lib/llvm-19/bin:${PATH}"
WORKDIR /work/PS5_Vulkan
