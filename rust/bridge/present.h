// Copyright (C) 2026 Mihawk-99
// SPDX-License-Identifier: GPL-3.0-or-later
#pragma once
#include <cstdint>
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
