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

// GPU time of the render pass. Both drivers sleep in 1 ms steps after a short
// spin on the completion marker, so CPU intervals cannot resolve GPU cost.
struct GpuClock
{
    VkQueryPool pool{};
    uint32_t bits{};
    double period{};
    PFN_vkDestroyQueryPool DestroyQueryPool{};
    PFN_vkCmdResetQueryPool CmdResetQueryPool{};
    PFN_vkCmdWriteTimestamp CmdWriteTimestamp{};
    PFN_vkGetQueryPoolResults GetQueryPoolResults{};

    // The counter may wrap at the advertised width.
    static constexpr uint64_t ns(uint64_t begin, uint64_t end, uint32_t bits, double period)
    {
        const uint64_t mask = bits >= 64 ? UINT64_MAX : (uint64_t(1) << bits) - 1;
        return uint64_t(double((end - begin) & mask) * period);
    }

    VkResult create(PFN_vkGetInstanceProcAddr lookup, VkInstance instance, VkPhysicalDevice gpu,
                    PFN_vkGetDeviceProcAddr get, VkDevice device, uint32_t family, std::FILE *log)
    {
        auto properties = reinterpret_cast<PFN_vkGetPhysicalDeviceProperties>(
            lookup(instance, "vkGetPhysicalDeviceProperties"));
        auto families = reinterpret_cast<PFN_vkGetPhysicalDeviceQueueFamilyProperties>(
            lookup(instance, "vkGetPhysicalDeviceQueueFamilyProperties"));
        auto CreateQueryPool =
            reinterpret_cast<PFN_vkCreateQueryPool>(get(device, "vkCreateQueryPool"));
        DestroyQueryPool =
            reinterpret_cast<PFN_vkDestroyQueryPool>(get(device, "vkDestroyQueryPool"));
        CmdResetQueryPool =
            reinterpret_cast<PFN_vkCmdResetQueryPool>(get(device, "vkCmdResetQueryPool"));
        CmdWriteTimestamp =
            reinterpret_cast<PFN_vkCmdWriteTimestamp>(get(device, "vkCmdWriteTimestamp"));
        GetQueryPoolResults =
            reinterpret_cast<PFN_vkGetQueryPoolResults>(get(device, "vkGetQueryPoolResults"));
        if (!properties || !families || !CreateQueryPool || !DestroyQueryPool ||
            !CmdResetQueryPool || !CmdWriteTimestamp || !GetQueryPoolResults)
            return VK_ERROR_INITIALIZATION_FAILED;
        VkPhysicalDeviceProperties props{};
        properties(gpu, &props);
        VkQueueFamilyProperties list[16]{};
        uint32_t count = 16;
        families(gpu, &count, list);
        if (family < count)
            bits = list[family].timestampValidBits;
        period = double(props.limits.timestampPeriod);
        record(log, "gpu-clock bits=%u period_ns=%.3f", bits, period);
        if (!bits || !(period > 0))
            return VK_ERROR_FEATURE_NOT_PRESENT;
        VkQueryPoolCreateInfo ci{};
        ci.sType = VK_STRUCTURE_TYPE_QUERY_POOL_CREATE_INFO;
        ci.queryType = VK_QUERY_TYPE_TIMESTAMP;
        ci.queryCount = 2;
        return CreateQueryPool(device, &ci, nullptr, &pool);
    }

    void begin(VkCommandBuffer cmd) const
    {
        CmdResetQueryPool(cmd, pool, 0, 2);
        CmdWriteTimestamp(cmd, VK_PIPELINE_STAGE_TOP_OF_PIPE_BIT, pool, 0);
    }

    void end(VkCommandBuffer cmd) const
    {
        CmdWriteTimestamp(cmd, VK_PIPELINE_STAGE_BOTTOM_OF_PIPE_BIT, pool, 1);
    }

    // Call after the frame's fence. A missing result is an error, never a wait.
    VkResult read(VkDevice device, uint64_t &out) const
    {
        uint64_t value[2]{};
        const auto rc = GetQueryPoolResults(device, pool, 0, 2, sizeof(value), value,
                                            sizeof(value[0]), VK_QUERY_RESULT_64_BIT);
        if (rc == VK_SUCCESS)
            out = ns(value[0], value[1], bits, period);
        return rc;
    }

    void release(VkDevice device)
    {
        if (pool)
            DestroyQueryPool(device, pool, nullptr);
        pool = {};
    }
};
static_assert(GpuClock::ns(5, 9, 64, 10.0) == 40);
static_assert(GpuClock::ns((uint64_t(1) << 36) - 1, 2, 36, 10.0) == 30);

struct GraphicsRun
{
    static constexpr unsigned passes = 5;
    GraphicsLoad adaptive{"adaptive", 64, 128, 8, 32};
    uint64_t window{}, peak{};
    bool hold{};
    unsigned pass{};
    uint64_t times[8]{};

    const GraphicsLoad &load(unsigned frame) const
    {
        if (pass == 4)
            return adaptive;
        return loads[pass == 3 ? 11 : frame / 50];
    }

    static uint64_t now()
    {
        timespec ts{};
        if (clock_gettime(CLOCK_MONOTONIC, &ts))
            return 0;
        return uint64_t(ts.tv_sec) * 1000000000ULL + ts.tv_nsec;
    }

    // Exclude FIFO acquisition and log I/O. Freeze the level after the first
    // slow window, keeping all subsequent frames at the same workload.
    void ramp(unsigned frame)
    {
        if (pass != 4 || hold)
            return;
        const auto cost = times[Submit] + times[Present] + times[Wait];
        window += cost;
        if (cost > peak)
            peak = cost;
        if ((frame + 1) % 30)
            return;
        if (adaptive.loops == 1024 || window >= 1000000000ULL || peak >= 80000000ULL)
            hold = true;
        else
            adaptive.loops *= 2;
        peak = window = 0;
    }

    void sample(std::FILE *log, unsigned frame, uint64_t gpu)
    {
        const auto &l = load(frame);
        record(log, "gfx pass=%u frame=%u profile=%s draws=%u triangles=%u layers=%u loops=%u "
                    "acquire=%llu record=%llu submit=%llu present=%llu wait=%llu verify=%llu gpu=%llu",
               pass, frame, l.name, l.draws, 2 * l.grid * l.grid * l.layers, l.layers, l.loops,
               (unsigned long long)times[Acquire], (unsigned long long)times[Record],
               (unsigned long long)times[Submit], (unsigned long long)times[Present],
               (unsigned long long)times[Wait], (unsigned long long)times[Verify],
               (unsigned long long)gpu);
        ramp(frame);
    }
};
