// Copyright (C) 2026 Mihawk-99
// SPDX-License-Identifier: GPL-3.0-or-later

#include "../bridge/probe.h"

#ifndef MISSING
uint32_t ps5vk_rust_probe(uint32_t input) {
#ifdef WRONG
    return input;
#else
    return input + 1;
#endif
}
#endif

uint32_t ps5vk_rust_callback(uint32_t input, uint32_t (*callback)(uint32_t)) {
#ifdef DUPLICATE
    callback(input);
#endif
    return callback(input);
}
