// Copyright (C) 2026 Mihawk-99
// SPDX-License-Identifier: GPL-3.0-or-later

#pragma once
#include <stdint.h>

#ifdef __cplusplus
extern "C" {
#endif

uint32_t ps5vk_rust_probe(uint32_t input);
uint32_t ps5vk_rust_callback(uint32_t input, uint32_t (*callback)(uint32_t));

#ifdef __cplusplus
}
#endif
