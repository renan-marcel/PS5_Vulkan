// Copyright (C) 2026 Mihawk-99
// SPDX-License-Identifier: GPL-3.0-or-later

#pragma once

#define VK_NO_PROTOTYPES
#include <vulkan/vulkan_core.h>
#ifdef FILL_REV
#include "fill.h"
#ifdef RUST_PRESENT
#include <cstring>
#include <time.h>
#include "present.h"
#include "scene_vert.h"
#include "scene_frag.h"
#endif
#ifdef COMPARE_FILL
#include "control.hpp"
#ifdef RUST_BATCH
#include "batch.h"
#include "smoke_vert.h"
#include "smoke_frag.h"
#ifdef BATCH_256
#include <cstring>
#include "indexed_vert.h"
#include "uniform_frag.h"
#include "sample_frag.h"
#include "reuse_comp.h"
#endif
#endif
#endif
#endif
#include <cstdarg>
#include <cstdio>
#include <cstdlib>

namespace radv_init
{
struct Summary
{
#ifdef FILL_REV
    bool pending{};
#endif
    char gpu[VK_MAX_PHYSICAL_DEVICE_NAME_SIZE]{};
    uint32_t version{};
    uint32_t family = UINT32_MAX;
#ifdef BATCH_256
    bool canCompute{};
#endif
};

// Flush before each driver call so the last attempted stage survives a crash.
inline void record(std::FILE *log, const char *format, ...)
{
    if (log) {
        std::va_list args;
        va_start(args, format);
        std::vfprintf(log, format, args);
        va_end(args);
        std::fputc('\n', log);
        std::fflush(log);
    }
}

#ifdef FILL_REV
#include "fill.hpp"
#endif

inline bool probe(PFN_vkGetInstanceProcAddr lookup, VkInstance instance, std::FILE *log,
                  Summary &summary)
{
#define LOAD(name) \
    auto name = reinterpret_cast<PFN_##name>(lookup(instance, #name)); \
    if (!name) { record(log, "missing %s", #name); return false; }

    LOAD(vkEnumeratePhysicalDevices)
    LOAD(vkGetPhysicalDeviceProperties)
    LOAD(vkGetPhysicalDeviceQueueFamilyProperties)
    LOAD(vkCreateDevice)
    LOAD(vkDestroyDevice)
    LOAD(vkGetDeviceQueue)
#undef LOAD

    // This target has one GPU. Select the first even if additional devices exist.
    VkPhysicalDevice physical{};
    uint32_t count = 1;
    record(log, "begin vkEnumeratePhysicalDevices");
    VkResult result = vkEnumeratePhysicalDevices(instance, &count, &physical);
    record(log, "end vkEnumeratePhysicalDevices result=%d written=%u", int(result), count);
    if ((result != VK_SUCCESS && result != VK_INCOMPLETE) || count != 1 || !physical)
        return false;

    VkPhysicalDeviceProperties props{};
    record(log, "begin vkGetPhysicalDeviceProperties");
    vkGetPhysicalDeviceProperties(physical, &props);
    summary.version = props.apiVersion;
    std::snprintf(summary.gpu, sizeof(summary.gpu), "%s", props.deviceName);
    record(log, "end vkGetPhysicalDeviceProperties gpu=%s api=%u.%u.%u vendor=%x device=%x",
           summary.gpu, VK_API_VERSION_MAJOR(summary.version), VK_API_VERSION_MINOR(summary.version),
           VK_API_VERSION_PATCH(summary.version), props.vendorID, props.deviceID);
    if (!summary.gpu[0] || !summary.version)
        return false;

    count = 0;
    record(log, "begin vkGetPhysicalDeviceQueueFamilyProperties count");
    vkGetPhysicalDeviceQueueFamilyProperties(physical, &count, nullptr);
    record(log, "end vkGetPhysicalDeviceQueueFamilyProperties count=%u", count);
    if (!count)
        return false;
    auto *families = static_cast<VkQueueFamilyProperties *>(
        std::calloc(count, sizeof(VkQueueFamilyProperties)));
    if (!families) {
        record(log, "queue family allocation failed");
        return false;
    }
    record(log, "begin vkGetPhysicalDeviceQueueFamilyProperties list");
    vkGetPhysicalDeviceQueueFamilyProperties(physical, &count, families);
    for (uint32_t i = 0; i < count; ++i) {
        if (families[i].queueCount && (families[i].queueFlags & VK_QUEUE_GRAPHICS_BIT)) {
            summary.family = i;
#ifdef BATCH_256
            summary.canCompute = (families[i].queueFlags & VK_QUEUE_COMPUTE_BIT) != 0;
#endif
            break;
        }
    }
    std::free(families);
    record(log, "end vkGetPhysicalDeviceQueueFamilyProperties written=%u", count);
    if (summary.family == UINT32_MAX) {
        record(log, "no graphics queue");
        return false;
    }

    const float priority = 1.0f;
    VkDeviceQueueCreateInfo queue_info{};
    queue_info.sType = VK_STRUCTURE_TYPE_DEVICE_QUEUE_CREATE_INFO;
    queue_info.queueFamilyIndex = summary.family;
    queue_info.queueCount = 1;
    queue_info.pQueuePriorities = &priority;
    VkDeviceCreateInfo info{};
    info.sType = VK_STRUCTURE_TYPE_DEVICE_CREATE_INFO;
    info.queueCreateInfoCount = 1;
    info.pQueueCreateInfos = &queue_info;
#ifdef RUST_PRESENT
    const char *extensions[]{VK_KHR_SWAPCHAIN_EXTENSION_NAME};
    if (!supports(lookup,instance,physical,extensions,1,log))
        return false;
    info.enabledExtensionCount=1;
    info.ppEnabledExtensionNames=extensions;
#endif
    VkDevice device{};
    record(log, "begin vkCreateDevice family=%u", summary.family);
    result = vkCreateDevice(physical, &info, nullptr, &device);
    record(log, "end vkCreateDevice result=%d", int(result));
    if (result != VK_SUCCESS || !device)
        return false;

    VkQueue queue{};
    record(log, "begin vkGetDeviceQueue");
    vkGetDeviceQueue(device, summary.family, 0, &queue);
    const bool valid = queue != VK_NULL_HANDLE;
    record(log, "end vkGetDeviceQueue valid=%d", int(valid));
#ifdef FILL_REV
    Transfer t{device, queue, summary.family, log};
#ifdef BATCH_256
    t.canCompute=summary.canCompute;
    t.uniformAlignment=props.limits.minUniformBufferOffsetAlignment;
    t.storageAlignment=props.limits.minStorageBufferOffsetAlignment;
#endif
    const auto rc = valid ? transfer(lookup, instance, physical, t) : -1;
    if (rc == 2) {
        summary.pending = true;
        record(log, "completion unknown, retaining device and instance");
        return false;
    }
#endif
    record(log, "begin vkDestroyDevice");
    vkDestroyDevice(device, nullptr);
    record(log, "end vkDestroyDevice");
#ifdef FILL_REV
    return rc == 0;
#else
    return valid;
#endif
}

inline bool run(PFN_vkGetInstanceProcAddr lookup, std::FILE *log, Summary &summary)
{
    summary = {};
    auto create = reinterpret_cast<PFN_vkCreateInstance>(lookup(nullptr, "vkCreateInstance"));
    if (!create) {
        record(log, "missing vkCreateInstance");
        return false;
    }
    VkApplicationInfo app{};
    app.sType = VK_STRUCTURE_TYPE_APPLICATION_INFO;
    app.pApplicationName = "PS5 Vulkan Rust Init";
    app.apiVersion = VK_API_VERSION_1_4;
    VkInstanceCreateInfo info{};
    info.sType = VK_STRUCTURE_TYPE_INSTANCE_CREATE_INFO;
    info.pApplicationInfo = &app;
#ifdef RUST_PRESENT
    const char *extensions[]{VK_KHR_SURFACE_EXTENSION_NAME,
#ifdef HOST_PRESENT
        VK_EXT_HEADLESS_SURFACE_EXTENSION_NAME
#else
        VK_KHR_DISPLAY_EXTENSION_NAME
#endif
    };
    if (!supports(lookup,nullptr,nullptr,extensions,2,log))
        return false;
    info.enabledExtensionCount=2;
    info.ppEnabledExtensionNames=extensions;
#endif
    VkInstance instance{};
    record(log, "begin vkCreateInstance");
    const VkResult result = create(&info, nullptr, &instance);
    record(log, "end vkCreateInstance result=%d", int(result));
    if (result != VK_SUCCESS || !instance)
        return false;
    auto destroy = reinterpret_cast<PFN_vkDestroyInstance>(lookup(instance, "vkDestroyInstance"));
    if (!destroy) {
        record(log, "missing vkDestroyInstance");
        return false;
    }
    const bool ok = probe(lookup, instance, log, summary);
#ifdef FILL_REV
    if (summary.pending)
        return false;
#endif
    record(log, "begin vkDestroyInstance");
    destroy(instance, nullptr);
    record(log, "end vkDestroyInstance");
    return ok;
}
} // namespace radv_init
