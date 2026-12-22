// Copyright (C) 2026 Mihawk-99
// SPDX-License-Identifier: GPL-3.0-or-later

#pragma once

#define VK_NO_PROTOTYPES
#include <vulkan/vulkan_core.h>
#include <cstddef>
#include <cstdio>
#include <cstdlib>
#include <cstring>

extern "C" {
std::size_t ps5vk_layout(std::size_t index);
uint32_t ps5vk_properties(VkPhysicalDevice, PFN_vkGetPhysicalDeviceProperties,
                          VkPhysicalDeviceProperties *);
uint32_t ps5vk_families(VkPhysicalDevice, PFN_vkGetPhysicalDeviceQueueFamilyProperties,
                        VkQueueFamilyProperties *, uint32_t);
}

namespace rust_query
{
using Props = VkPhysicalDeviceProperties;
using Family = VkQueueFamilyProperties;
static_assert(sizeof(Props) == 824 && alignof(Props) == 8);
static_assert(sizeof(Family) == 24 && alignof(Family) == 4);
static_assert(sizeof(VkPhysicalDeviceLimits) == 504 && sizeof(VkPhysicalDeviceSparseProperties) == 20);

inline bool layout(std::FILE *log, decltype(&ps5vk_layout) entry = ps5vk_layout)
{
    constexpr std::size_t expected[] = {
        sizeof(VkPhysicalDevice), alignof(VkPhysicalDevice), sizeof(Props), alignof(Props),
        offsetof(Props, apiVersion), offsetof(Props, driverVersion), offsetof(Props, vendorID),
        offsetof(Props, deviceID), offsetof(Props, deviceType), offsetof(Props, deviceName),
        offsetof(Props, pipelineCacheUUID), offsetof(Props, limits), offsetof(Props, sparseProperties),
        sizeof(Family), alignof(Family), offsetof(Family, queueFlags), offsetof(Family, queueCount),
        offsetof(Family, timestampValidBits), offsetof(Family, minImageTransferGranularity), SIZE_MAX
    };
    for (std::size_t i = 0; i < sizeof(expected) / sizeof(expected[0]); ++i) {
        const auto actual = entry(i);
        if (actual != expected[i]) {
            if (log)
                std::fprintf(log, "ABI mismatch index=%zu C++=%zu Rust=%zu\n", i, expected[i], actual);
            return false;
        }
    }
    return true;
}

inline bool equal(const Family &a, const Family &b)
{
    const auto &x = a.minImageTransferGranularity;
    const auto &y = b.minImageTransferGranularity;
    return a.queueFlags == b.queueFlags && a.queueCount == b.queueCount &&
           a.timestampValidBits == b.timestampValidBits &&
           x.width == y.width && x.height == y.height && x.depth == y.depth;
}

inline bool check(std::FILE *log, VkPhysicalDevice gpu, PFN_vkGetPhysicalDeviceProperties properties,
                  PFN_vkGetPhysicalDeviceQueueFamilyProperties families, const Props &reference,
                  const Family *expected, uint32_t count)
{
    if (!layout(log) || !expected || !count)
        return false;

    if (log) {
        std::fprintf(log, "ABI OK properties=%zu/%zu family=%zu/%zu\n", sizeof(Props), alignof(Props),
                     sizeof(Family), alignof(Family));
        std::fputs("begin Rust vkGetPhysicalDeviceProperties\n", log);
        std::fflush(log);
    }
    Props actual{};
    const auto version = ps5vk_properties(gpu, properties, &actual);
    const bool match = version && version == actual.apiVersion && version == reference.apiVersion &&
        actual.driverVersion == reference.driverVersion && actual.vendorID == reference.vendorID &&
        actual.deviceID == reference.deviceID && actual.deviceType == reference.deviceType &&
        !std::strncmp(actual.deviceName, reference.deviceName, sizeof(actual.deviceName)) &&
        !std::memcmp(actual.pipelineCacheUUID, reference.pipelineCacheUUID, sizeof(actual.pipelineCacheUUID));
    if (log) {
        std::fprintf(log, "Rust GPU=%.255s API=%u.%u.%u vendor=%x device=%x properties_match=%d\n",
                     actual.deviceName, VK_API_VERSION_MAJOR(version), VK_API_VERSION_MINOR(version),
                     VK_API_VERSION_PATCH(version), actual.vendorID, actual.deviceID, int(match));
        std::fflush(log);
    }
    if (!match)
        return false;

    auto *out = static_cast<Family *>(std::calloc(count, sizeof(Family)));
    if (!out)
        return false;
    if (log) {
        std::fputs("begin Rust vkGetPhysicalDeviceQueueFamilyProperties\n", log);
        std::fflush(log);
    }
    const auto written = ps5vk_families(gpu, families, out, count);
    bool same = written == count;
    for (uint32_t i = 0; same && i < count; ++i) {
        same = equal(expected[i], out[i]);
        if (log)
            std::fprintf(log, "family=%u flags=%x queues=%u match=%d\n", i, out[i].queueFlags,
                         out[i].queueCount, int(same));
    }
    std::free(out);
    if (log) {
        std::fprintf(log, "families C++=%u Rust=%u match=%d\n", count, written, int(same));
        std::fflush(log);
    }
    return same;
}
} // namespace rust_query
