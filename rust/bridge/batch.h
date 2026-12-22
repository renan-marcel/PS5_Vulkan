// Copyright (C) 2026 Mihawk-99
// SPDX-License-Identifier: GPL-3.0-or-later
#pragma once
#include <cstddef>
#include <cstdint>
using ImageStep = int32_t (*)(void *, uint32_t, uint32_t **);
extern "C" uint32_t ps5vk_queue(const char *, size_t, uint32_t *);
extern "C" int32_t ps5vk_image(void *, ImageStep, const uint32_t *, uint32_t *);
extern "C" uint32_t ps5vk_queue256(const char *, size_t, uint32_t *);
