// Copyright (C) 2026 Mihawk-99
// SPDX-License-Identifier: GPL-3.0-or-later
#pragma once

struct GraphicsLoad
{
    const char *name;
    uint32_t grid, draws, layers, loops;
};

// Each draw covers an integral number of tiles. A layer covers the full target.
inline constexpr GraphicsLoad loads[] = {
    {"base", 1, 1, 1, 0},          {"calls64", 8, 64, 1, 0},
    {"calls256", 16, 256, 1, 0},   {"mesh8k", 64, 1, 1, 0},
    {"mesh128k", 256, 1, 1, 0},    {"mesh512k", 512, 1, 1, 0},
    {"blend4", 1, 4, 4, 0},        {"blend16", 1, 16, 16, 0},
    {"blend32", 1, 32, 32, 0},     {"math32", 1, 1, 1, 32},
    {"math128", 1, 1, 1, 128},     {"mixed", 64, 128, 8, 32},
};
static_assert([] {
    for (auto l : loads)
        if (!l.draws || (l.grid * l.grid * l.layers) % l.draws)
            return false;
    return sizeof(loads) / sizeof(*loads) == 12;
}());

struct GraphicsRun
{
#ifdef HOST_PRESENT
    static constexpr unsigned passes = 1;
#else
    static constexpr unsigned passes = 4;
#endif
    unsigned pass{};
    uint64_t times[8]{};

    const GraphicsLoad &load(unsigned frame) const
    {
        return loads[pass == 3 ? 11 : frame / 50];
    }

    static uint64_t now()
    {
        timespec ts{};
        if (clock_gettime(CLOCK_MONOTONIC, &ts))
            return 0;
        return uint64_t(ts.tv_sec) * 1000000000ULL + ts.tv_nsec;
    }

    void sample(std::FILE *log, unsigned frame) const
    {
        const auto &l = load(frame);
        record(log, "gfx pass=%u frame=%u profile=%s draws=%u triangles=%u layers=%u loops=%u "
                    "acquire=%llu record=%llu submit=%llu present=%llu wait=%llu verify=%llu",
               pass, frame, l.name, l.draws, 2 * l.grid * l.grid * l.layers, l.layers, l.loops,
               (unsigned long long)times[Acquire], (unsigned long long)times[Record],
               (unsigned long long)times[Submit], (unsigned long long)times[Present],
               (unsigned long long)times[Wait], (unsigned long long)times[Verify]);
    }
};
