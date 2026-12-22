// Copyright (C) 2026 Mihawk-99
// SPDX-License-Identifier: GPL-3.0-or-later
#pragma once
#include "offscreen.hpp"

#ifdef HOST_BATCH
#define BATCH_DIR ""
#else
#define BATCH_DIR "/app0/"
#endif

inline unsigned passed{}, failed{}, skipped{};
inline bool save_pixels(unsigned id, const char *who, const uint32_t *data, unsigned kind)
{
    char file[96]{};
    std::snprintf(file, sizeof(file), BATCH_DIR "case-%02u-%s.%s", id, who,
                  kind == 6 ? "words" : "rgba");
    auto *f = std::fopen(file, "wb");
    if (!f)
        return false;
    bool ok = std::fwrite(data, 1, Offscreen::bytes, f) == Offscreen::bytes;
    return std::fclose(f) == 0 && ok;
}

inline int images(Transfer &t, PFN_vkGetDeviceProcAddr get, uint32_t types, unsigned id,
                  unsigned kind, uint32_t color, uint32_t *reference, uint32_t *diff)
{
    Offscreen cpp{t, types, color, kind}, rust{t, types, color, kind};
    if (!cpp.load(get) || !rust.load(get))
        return -1;
    if (kind == 6)
        record(t.log, "compute groups=%u offset=256 passes=2", color);
    else
        record(t.log, "RGBA8 %ux%u row=%u", cpp.width(), cpp.height(), 4 * cpp.width());
    uint32_t *pixels = nullptr;
    for (unsigned op = 1; op <= 6; ++op)
    {
        if (image_step(&cpp, op, &pixels) != VK_SUCCESS)
        {
            if (op == 5)
                return 2;
            cpp.release();
            return -1;
        }
    }
    // Test pixel centres exactly. Neither triangle shape has centres on the diagonal.
    uint32_t hash = 2166136261u;
    for (unsigned i = 0; i < 4096; ++i)
    {
        unsigned w = cpp.width(), h = cpp.height(), x = i % w, y = i / w;
        bool inside = 2 * (2 * x + 1) * h + (2 * y + 1) * w < 2 * w * h;
        uint32_t expected = color;
        if (kind == 3 && inside)
            expected = 0xff0000ffu;
        if (kind == 4 && !inside)
            expected = 0xff000000u;
        if (kind == 5)
        {
            constexpr uint32_t masks[]{0, 255, 65280, 16711680};
            expected ^= masks[2 * (y >= h / 2) + (x >= w / 2)];
        }
        if (kind == 6)
            expected = i < color * 64 ? ((i * 3 + 7) ^ 0x5a39c7e1u) + i : 0xa5a5a5a5u;
        reference[i] = pixels[i];
        if (expected != pixels[i] && diff[0] == UINT32_MAX)
        {
            diff[0] = i;
            diff[1] = expected;
            diff[2] = pixels[i];
        }
        for (unsigned c = 0; c < 4; ++c)
            hash = (hash ^ ((pixels[i] >> (8 * c)) & 255)) * 16777619u;
    }
    cpp.release();
    record(t.log, "C++ fnv1a=%08x", hash);
    if (!save_pixels(id, "cpp", reference, kind) || diff[0] != UINT32_MAX)
        return -1;
    record(t.log, "Rust readback");
    auto rc = ps5vk_image(&rust, image_step, reference, diff);
    if (rc == 2)
        return 2;
    if (rust.pixels && !save_pixels(id, "rust", rust.pixels, kind))
        rc = -1;
    rust.release();
    record(t.log, "Rust fnv1a=%08x", diff[3]);
    return !rc && hash == diff[3] ? 0 : -1;
}

inline int batch(PFN_vkGetInstanceProcAddr lookup, VkInstance instance, VkPhysicalDevice gpu,
                 PFN_vkGetDeviceProcAddr get, Transfer &t, uint32_t types)
{
    passed = failed = skipped = 0;
    if (!t.log)
        return -1;
    auto *events = std::fopen(BATCH_DIR "rust-cases.jsonl", "w");
    if (!events)
        return -1;
    auto *file = std::fopen(BATCH_DIR "rust-queue.txt", "rb");
#ifdef BATCH_256
    constexpr auto title = "PPSA99033";
    auto parse = ps5vk_queue256;
    char data[8193]{};
    uint32_t jobs[512]{};
#else
    constexpr auto title = "PPSA99032";
    auto parse = ps5vk_queue;
    char data[2049]{};
    uint32_t jobs[64]{};
#endif
    unsigned count = 0;
    if (file)
    {
        auto n = std::fread(data, 1, sizeof(data), file);
        if (!std::ferror(file))
            count = parse(data, n, jobs);
        std::fclose(file);
    }
    record(t.log, "%s build=%s jobs=%u coherent=%x", title, FILL_REV, count, types);
    record(events, "{\"build\":\"%s\",\"jobs\":%u}", FILL_REV, count);
    if (!count)
    {
        record(t.log, "missing or invalid queue");
        std::fclose(events);
        return -1;
    }

    auto query = reinterpret_cast<PFN_vkGetPhysicalDeviceImageFormatProperties>(
        lookup(instance, "vkGetPhysicalDeviceImageFormatProperties"));
    VkImageFormatProperties props{};
    auto support = query ? query(gpu, Offscreen::format, VK_IMAGE_TYPE_2D, VK_IMAGE_TILING_OPTIMAL,
                                 Offscreen::usage, 0, &props)
                         : VK_ERROR_INITIALIZATION_FAILED;
    record(t.log, "image format result=%d extent=%ux%u", int(support), props.maxExtent.width,
           props.maxExtent.height);
    bool supported = support == VK_SUCCESS && props.maxExtent.width >= 64 &&
                     props.maxExtent.height >= 64 && (props.sampleCounts & 1);
#ifdef BATCH_256
    VkImageFormatProperties sampled{};
    auto sampleSupport =
        query ? query(gpu, Offscreen::format, VK_IMAGE_TYPE_2D, VK_IMAGE_TILING_OPTIMAL,
                      VK_IMAGE_USAGE_TRANSFER_DST_BIT | VK_IMAGE_USAGE_SAMPLED_BIT, 0, &sampled)
              : VK_ERROR_INITIALIZATION_FAILED;
    record(t.log, "texture format=%d compute=%d UBO=%llu SSBO=%llu", int(sampleSupport),
           int(t.canCompute), (unsigned long long)t.uniformAlignment,
           (unsigned long long)t.storageAlignment);
#endif
    bool pending = false;
    for (unsigned i = 0; i < count; ++i)
    {
        unsigned id = i + 1, kind = jobs[2 * i], arg = jobs[2 * i + 1];
        constexpr const char *names[]{"invalid", "buffer",  "clear",  "triangle",
                                      "indexed", "texture", "compute"};
        const char *name = names[kind];
        record(t.log, "case %u begin %s arg=%u", id, name, arg);
        record(events, "{\"id\":%u,\"case\":\"%s\",\"arg\":%u,\"status\":\"RUN\"}", id, name, arg);
        int rc = -1;
        uint32_t diff[4]{UINT32_MAX, 0, 0, 0};
        auto *ref = static_cast<uint32_t *>(std::malloc(kind == 1 ? arg : Offscreen::bytes));
        if (pending)
            rc = 3;
        else if (ref && kind == 1)
        {
            auto cpp = t, rust = t;
            record(t.log, "C++ buffer");
            rc = control(&cpp, transfer_step, types, arg, ref, diff);
            if (!rc)
            {
                record(t.log, "Rust buffer");
                rc = ps5vk_compare(&rust, transfer_step, types, arg, ref, diff);
            }
        }
#ifdef BATCH_256
        else if (kind == 6 && (!t.canCompute || !t.storageAlignment || 256 % t.storageAlignment))
            rc = 3;
        else if (kind == 4 &&
                 (!t.uniformAlignment || 256 % t.uniformAlignment || props.maxExtent.height < 128))
            rc = 3;
        else if (kind == 5 && (sampleSupport != VK_SUCCESS || sampled.maxExtent.width < 2 ||
                               sampled.maxExtent.height < 2 || !(sampled.sampleCounts & 1) ||
                               props.maxExtent.width < 128))
            rc = (sampleSupport == VK_ERROR_FORMAT_NOT_SUPPORTED || sampleSupport == VK_SUCCESS)
                     ? 3
                     : -1;
#endif
        else if (ref && kind != 6 && !supported)
            rc = (support == VK_ERROR_FORMAT_NOT_SUPPORTED || support == VK_SUCCESS) ? 3 : -1;
        else if (ref)
            rc = images(t, get, types, id, kind, arg, ref, diff);
        std::free(ref);
        if (diff[0] != UINT32_MAX)
            record(t.log, "case=%u %s=%u expected=%08x observed=%08x", id,
                   kind == 1   ? "byte"
                   : kind == 6 ? "word"
                               : "pixel",
                   diff[0], diff[1], diff[2]);
        if (rc == 2)
            pending = true;
        if (rc == 3)
            ++skipped;
        else if (rc)
            ++failed;
        else
            ++passed;
        const char *status = rc == 3 ? "SKIP" : rc == 2 ? "PENDING" : rc ? "FAIL" : "PASS";
        record(t.log, "case %u end %s", id, status);
        record(events, "{\"id\":%u,\"status\":\"%s\"}", id, status);
    }
    record(t.log, "batch pass=%u fail=%u skip=%u", passed, failed, skipped);
    bool ok = !std::ferror(events);
    if (std::fclose(events) != 0)
        ok = false;
    return pending ? 2 : ok && passed == count ? 0 : -1;
}
#undef BATCH_DIR
