// Copyright (C) 2026 Mihawk-99
// SPDX-License-Identifier: GPL-3.0-or-later
#pragma once

extern "C" int32_t vkr_reference(void *, FillStep, uint32_t, const uint32_t *, uint32_t *);

struct Sample
{
    Transfer transfer;
    uint64_t allocated{}, submit{}, wait{};
    bool clock_error{};

    uint64_t now()
    {
        timespec ts{};
        if (clock_gettime(CLOCK_MONOTONIC, &ts) != 0)
            clock_error = true;
        return uint64_t(ts.tv_sec) * 1000000000ULL + ts.tv_nsec;
    }
};

inline int32_t measured(void *ctx, uint32_t op, uint64_t a, uint64_t b, uint64_t *io) noexcept
{
    auto &s = *static_cast<Sample *>(ctx);
    const bool timed = op == SUBMIT || op == WAIT;
    const auto start = timed ? s.now() : 0;
    const auto rc = s.transfer.invoke(op, a, b, io);
    if (timed)
        (op == WAIT ? s.wait : s.submit) = s.now() - start;
    if (op == ALLOCATE && rc == VK_SUCCESS)
        s.allocated += io[0];
    return int32_t(rc);
}

inline int32_t benchmark(const Transfer &base, uint32_t types)
{
    record(base.log, "reference build=%s bytes=4096 pairs=106", FILL_REV);
    uint32_t words[1024]{};
    // Pair 0 is the first use, pairs 1..5 warm up, pairs 6..105 are measured.
    for (unsigned i = 0; i < 106; ++i)
    {
        uint32_t diff[3]{UINT32_MAX, 0, 0};
        for (unsigned rust = 0; rust < 2; ++rust)
        {
            Sample s{base};
            s.transfer.log = nullptr;
            const auto start = s.now();
            const auto rc = rust ? vkr_reference(&s, measured, types, words, diff)
                                 : control(&s, measured, types, 4096, words, diff);
            const auto elapsed = s.now() - start;
            record(base.log, "sample %u %s rc=%d total=%llu submit=%llu wait=%llu allocated=%llu",
                   i, rust ? "rust" : "cpp", rc, (unsigned long long)elapsed,
                   (unsigned long long)s.submit, (unsigned long long)s.wait,
                   (unsigned long long)s.allocated);
            if (rc || s.clock_error)
            {
                record(base.log, "clock_error=%d offset=%u expected=%08x observed=%08x",
                       int(s.clock_error), diff[0], diff[1], diff[2]);
                return rc ? rc : -1;
            }
        }
    }
    return 0;
}
