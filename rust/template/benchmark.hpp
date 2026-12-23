// Copyright (C) 2026 Mihawk-99
// SPDX-License-Identifier: GPL-3.0-or-later
#pragma once

extern "C" int32_t vkr_reference(void *, FillStep, uint32_t, const uint32_t *, uint32_t *);

struct Sample
{
    Transfer transfer;
    uint64_t allocated{}, submit{}, wait{};
    uint64_t start{}, pool_start{}, submit_start{}, wait_end{}, mapped{}, checked{};
    bool clock_error{}, ready{}, pending{};
    uint32_t owned{}, buffers{}, allocations{}, pools{}, commands{}, fences{};

    ~Sample()
    {
        if (!pending)
            for (unsigned op = DROP_FENCE; op <= DST_MEMORY; ++op)
                if (owned & (1u << op))
                    transfer.invoke(op, 0, 0, nullptr);
    }

    // Both allocations are host coherent. Erase old results outside the timed
    // region so a missing fill or copy cannot pass by replaying a prior page.
    bool clear()
    {
        for (unsigned i = 0; i < 2; ++i)
        {
            void *ptr{};
            if (transfer.MapMemory(transfer.device, transfer.memory[i], 0, 4096 + i * 4, 0, &ptr))
                return false;
            auto *words = static_cast<volatile uint32_t *>(ptr);
            for (unsigned j = 0; j < 1024 + i; ++j)
                words[j] = 0;
            transfer.UnmapMemory(transfer.device, transfer.memory[i]);
        }
        return true;
    }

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
    if (op == POOL)
        s.pool_start = s.now();
    if (op == UNMAP)
        s.checked = s.now();
    if (op >= DROP_FENCE && op <= DST_MEMORY)
        return 0;
    if (s.ready)
    {
        auto &t = s.transfer;
        if (op == BUFFER || op == ALLOCATE || op == BIND || op == COMMAND)
            return 0;
        if (op == POOL)
            return t.ResetCommandPool(t.device, t.pool, 0);
        if (op == FENCE)
            return t.ResetFences(t.device, 1, &t.fence);
    }
    const bool timed = op == SUBMIT || op == WAIT;
    const auto start = timed ? s.now() : 0;
    const auto rc = s.transfer.invoke(op, a, b, io);
    if (timed)
    {
        const auto end = s.now();
        if (op == WAIT)
        {
            s.wait = end - start;
            s.wait_end = end;
        }
        else
        {
            s.submit = end - start;
            s.submit_start = start;
        }
    }
    if (op == MAP)
        s.mapped = s.now();
    if (rc == VK_SUCCESS)
    {
        s.buffers += op == BUFFER;
        s.allocations += op == ALLOCATE;
        s.pools += op == POOL;
        s.commands += op == COMMAND;
        s.fences += op == FENCE;
        if (op == POOL || op == FENCE)
            s.owned |= 1u << (op == POOL ? DROP_POOL : DROP_FENCE);
        if (op == BUFFER)
            s.owned |= 1u << (SRC_BUFFER + a);
        if (op == ALLOCATE)
        {
            s.owned |= 1u << (SRC_MEMORY + a);
            s.allocated += io[0];
        }
        if (op == SUBMIT || op == WAIT)
            s.pending = op == SUBMIT;
    }
    return int32_t(rc);
}

inline int32_t benchmark(const Transfer &base, uint32_t types)
{
    record(base.log, "reference build=%s bytes=4096 pairs=106 phases=1 order=alternating", FILL_REV);
    uint32_t words[1024]{};
    Sample arms[2]{{base}, {base}};
    // Pair 0 is the first use, pairs 1..5 warm up, pairs 6..105 are measured.
    for (unsigned i = 0; i < 106; ++i)
    {
        uint32_t diff[3]{UINT32_MAX, 0, 0};
        // Pair zero establishes the checked reference. On odd pairs Rust reads
        // the last successful C++ page, whose expected pattern is constant.
        for (unsigned slot = 0; slot < 2; ++slot)
        {
            const auto rust = slot ^ (i & 1u);
            auto &s = arms[rust];
            if (s.ready && !s.clear())
                return -1;
            s.transfer.log = nullptr;
            s.start = s.now();
            const auto rc = rust ? vkr_reference(&s, measured, types, words, diff)
                                 : control(&s, measured, types, 4096, words, diff);
            s.ready = rc == 0;
            const auto end = s.now();
            const auto elapsed = end - s.start;
            record(base.log, "sample %u %s rc=%d total=%llu submit=%llu wait=%llu allocated=%llu",
                   i, rust ? "rust" : "cpp", rc, (unsigned long long)elapsed,
                   (unsigned long long)s.submit, (unsigned long long)s.wait,
                   (unsigned long long)s.allocated);
            if (!rc)
                record(base.log, "phase %u %s setup=%llu commands=%llu map=%llu verify=%llu cleanup=%llu",
                       i, rust ? "rust" : "cpp", (unsigned long long)(s.pool_start - s.start),
                       (unsigned long long)(s.submit_start - s.pool_start),
                       (unsigned long long)(s.mapped - s.wait_end),
                       (unsigned long long)(s.checked - s.mapped),
                       (unsigned long long)(end - s.checked));
            if (rc || s.clock_error)
            {
                record(base.log, "clock_error=%d offset=%u expected=%08x observed=%08x",
                       int(s.clock_error), diff[0], diff[1], diff[2]);
                return rc ? rc : -1;
            }
        }
    }
    for (const auto &s : arms)
        if (s.buffers != 2 || s.allocations != 2 || s.pools != 1 || s.commands != 1 || s.fences != 1)
            return -1;
    record(base.log, "reuse buffers=4 allocations=4 pools=2 commands=2 fences=2 samples=212");
    return 0;
}
