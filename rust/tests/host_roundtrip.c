// Copyright (C) 2026 Mihawk-99
// SPDX-License-Identifier: GPL-3.0-or-later

#include "../bridge/probe.h"
#include <stdio.h>

static unsigned calls;
static uint32_t received;

static uint32_t callback(uint32_t value) {
    ++calls;
    received = value;
    return value ^ UINT32_C(0xa55a0000);
}

int main(void) {
    if (ps5vk_rust_probe(41) != 42 || ps5vk_rust_probe(UINT32_MAX) != 0) {
        puts("probe-return");
        return 1;
    }
    uint32_t result = ps5vk_rust_callback(17, callback);
    if (calls != 1) {
        puts("callback-count");
        return 2;
    }
    if (received != 17 || result != UINT32_C(0xa55a0011)) {
        puts("callback-value");
        return 3;
    }
    puts("41 -> 42, UINT32_MAX -> 0, callback(17) once -> 0xa55a0011");
    return 0;
}
