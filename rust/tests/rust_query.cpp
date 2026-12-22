// Copyright (C) 2026 Mihawk-99
// SPDX-License-Identifier: GPL-3.0-or-later

#include "../bridge/rust-query.hpp"
#include <cassert>
#include <cstring>

static int token;
static auto gpu = reinterpret_cast<VkPhysicalDevice>(&token);
static unsigned calls;
static uint32_t available = 2;

static void properties(VkPhysicalDevice handle, VkPhysicalDeviceProperties *out)
{
    assert(handle == gpu);
    ++calls;
    std::strcpy(out->deviceName, "Mock GPU");
    out->apiVersion = VK_MAKE_API_VERSION(0, 1, 4, 354);
    out->deviceID = 17;
}

static void families(VkPhysicalDevice handle, uint32_t *count, VkQueueFamilyProperties *out)
{
    assert(handle == gpu);
    ++calls;
    if (out) {
        assert(*count == available && available == 2);
        out[0].queueFlags = VK_QUEUE_GRAPHICS_BIT;
        out[1].queueCount = 4;
    }
    *count = available;
}

int main()
{
    assert(!rust_query::layout(nullptr, [](std::size_t i) {
        return ps5vk_layout(i) + (i == 9 ? 1 : 0);
    }));
    VkPhysicalDeviceProperties reference{};
    VkQueueFamilyProperties expected[2]{};
    uint32_t count = 2;
    properties(gpu, &reference);
    families(gpu, &count, expected);
    calls = 0;
    assert(rust_query::check(stdout, gpu, properties, families, reference, expected, count));
    assert(calls == 3);
    reference.deviceID++;
    assert(!rust_query::check(nullptr, gpu, properties, families, reference, expected, count));
    reference.deviceID--;
    expected[1].queueCount++;
    assert(!rust_query::check(nullptr, gpu, properties, families, reference, expected, count));
    assert(!rust_query::check(nullptr, gpu, nullptr, families, reference, expected, count));
    assert(!rust_query::check(nullptr, gpu, properties, nullptr, reference, expected, count));
    assert(!rust_query::check(nullptr, nullptr, properties, families, reference, expected, count));
    available = 3;
    calls = 0;
    assert(!rust_query::check(nullptr, gpu, properties, families, reference, expected, count));
    assert(calls == 2); // Refuse a changed count before the driver can write the list.
    std::puts("8 Rust/Vulkan host scenarios passed");
}
