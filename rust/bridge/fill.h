// Copyright (C) 2026 Mihawk-99
// SPDX-License-Identifier: GPL-3.0-or-later
#pragma once
#include <cstdint>

// Synchronous callback. a,b are scalar arguments, io has three u64 slots.
// REQUIREMENTS returns size/alignment/type bits, ALLOCATE consumes size,
// MAP returns the base address. The callback never throws.
enum FillOp : uint32_t
{
    BUFFER,
    REQUIREMENTS,
    ALLOCATE,
    BIND,
    POOL,
    COMMAND,
    BEGIN,
    FILL,
    BARRIER,
    COPY,
    HOST_BARRIER,
    END,
    FENCE,
    SUBMIT,
    WAIT,
    MAP,
    UNMAP,
    DROP_FENCE,
    DROP_POOL,
    SRC_BUFFER,
    DST_BUFFER,
    SRC_MEMORY,
    DST_MEMORY
};
using FillStep = int32_t (*)(void *, uint32_t, uint64_t, uint64_t, uint64_t *);
extern "C" int32_t ps5vk_fill(void *, FillStep, uint32_t coherent_types, uint32_t *mismatch);
extern "C" int32_t ps5vk_compare(void *, FillStep, uint32_t types, uint32_t bytes,
                                 const uint32_t *reference, uint32_t *mismatch);
