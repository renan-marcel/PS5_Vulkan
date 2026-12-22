// Copyright (C) 2026 Mihawk-99
// SPDX-License-Identifier: GPL-3.0-or-later
#pragma once
#include "fill.h"

// Separate C++ submission. Share the typed driver adapter only.
// The caller provides bytes/4 writable words and a three-word diagnostic.
inline int32_t control(void *ctx, FillStep step, uint32_t types, uint32_t bytes,
                       uint32_t *reference, uint32_t *diff) noexcept
{
    if (!ctx || !step || !reference || !diff || (!bytes || bytes > 1048576 || bytes % 4))
        return -1;
    uint64_t io[3]{};
    uint32_t live = 0;
    auto call = [&](uint32_t op, uint64_t a = 0, uint64_t b = 0)
    { return step(ctx, op, a, b, io) == 0; };
    auto execute = [&]() -> int32_t
    {
        for (unsigned i = 0; i < 2; ++i)
        {
            const auto capacity = bytes + i * 4;
            if (!call(BUFFER, i, capacity))
                return -1;
            live |= 1u << (SRC_BUFFER + i);
            if (!call(REQUIREMENTS, i) || io[0] < capacity || !io[1] || (io[1] & (io[1] - 1)))
                return -1;
            unsigned type = 0;
            while (type < 32 && !(types & io[2] & (1u << type)))
                ++type;
            if (type == 32 || !call(ALLOCATE, i, type))
                return -1;
            live |= 1u << (SRC_MEMORY + i);
            if (!call(BIND, i))
                return -1;
        }
        if (!call(POOL))
            return -1;
        live |= 1u << DROP_POOL;
        constexpr uint32_t expected = 0xa55ac33c;
        if (!call(COMMAND) || !call(BEGIN) || !call(FILL, bytes, expected) || !call(BARRIER) ||
            !call(COPY, 4, bytes) || !call(HOST_BARRIER) || !call(END) || !call(FENCE))
            return -1;
        live |= 1u << DROP_FENCE;
        if (!call(SUBMIT))
            return -1;
        if (!call(WAIT, 5000000000ULL))
            return 2;
        if (!call(MAP, 0, bytes + 4))
            return -1;
        live |= 1u << UNMAP;
        if (!io[0] || io[0] % alignof(uint32_t))
            return -1;
        const auto *mapped = reinterpret_cast<const volatile uint32_t *>(io[0]);
        for (unsigned i = 0; i < bytes / 4; ++i)
        {
            reference[i] = mapped[i + 1];
            if (reference[i] != expected)
            {
                diff[0] = 4 * (i + 1);
                diff[1] = expected;
                diff[2] = reference[i];
                return -1;
            }
        }
        return 0;
    };
    auto rc = execute();
    if (rc == 2)
        return rc;
    for (unsigned op = UNMAP; op <= DST_MEMORY; ++op)
        if ((live & (1u << op)) && !call(op))
            rc = -1;
    return rc;
}
