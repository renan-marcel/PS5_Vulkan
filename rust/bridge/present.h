// Copyright (C) 2026 Mihawk-99
// SPDX-License-Identifier: GPL-3.0-or-later
#pragma once
#include <cstdint>
// Keep the two validated extents and the 60 Hz timing contract.
struct PresentationMode
{
    uint32_t preferred, width{}, height{}, refresh{};

    bool consider(uint32_t w, uint32_t h, uint32_t rate)
    {
        if (!((w == 1920 && h == 1080) || (w == 3840 && h == 2160)) ||
            rate < 59000 || rate > 61000)
            return false;
        auto distance = [](uint32_t hz) { return hz > 60000 ? hz - 60000 : 60000 - hz; };
        if (width == preferred && w != preferred)
            return false;
        if (width == w && distance(refresh) <= distance(rate))
            return false;
        width = w;
        height = h;
        refresh = rate;
        return true;
    }
};

enum FrameOp : uint32_t
{
    Acquire = 1,
    Record,
    Submit,
    Present,
    Wait,
    Verify,
    Replace
};
using FrameStep = int32_t (*)(void *, uint32_t, uint32_t, uint64_t);
extern "C" int32_t ps5vk_present(void *, FrameStep);
