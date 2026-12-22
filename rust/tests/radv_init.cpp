// Copyright (C) 2026 Mihawk-99
// SPDX-License-Identifier: GPL-3.0-or-later

#include "../bridge/radv-init.hpp"
#include <cassert>
#include <initializer_list>
#include <cstring>

enum class Case { ok, instance_error, no_gpu, missing_function, no_family, device_error, null_queue };
static Case scenario;
static unsigned instances, devices;
static int token;

static VkResult create(const VkInstanceCreateInfo *, const VkAllocationCallbacks *, VkInstance *out)
{
    if (scenario == Case::instance_error)
        return VK_ERROR_INITIALIZATION_FAILED;
    *out = reinterpret_cast<VkInstance>(&token);
    return VK_SUCCESS;
}

static VkResult enumerate(VkInstance, uint32_t *count, VkPhysicalDevice *out)
{
    *count = scenario == Case::no_gpu ? 0 : 1;
    if (out && *count)
        *out = reinterpret_cast<VkPhysicalDevice>(&token);
    return VK_SUCCESS;
}

static void properties(VkPhysicalDevice, VkPhysicalDeviceProperties *out)
{
    std::strcpy(out->deviceName, "Mock GPU");
    out->apiVersion = VK_MAKE_API_VERSION(0, 1, 4, 354);
}

static void families(VkPhysicalDevice, uint32_t *count, VkQueueFamilyProperties *out)
{
    *count = 2;
    if (out) {
        out[0].queueCount = 0;
        out[0].queueFlags = VK_QUEUE_GRAPHICS_BIT;
        out[1].queueCount = 1;
        out[1].queueFlags = scenario == Case::no_family ? 0 : VK_QUEUE_GRAPHICS_BIT;
    }
}

static VkResult device(VkPhysicalDevice, const VkDeviceCreateInfo *info,
                       const VkAllocationCallbacks *, VkDevice *out)
{
    assert(info->queueCreateInfoCount == 1 && info->pQueueCreateInfos->queueFamilyIndex == 1);
    if (scenario == Case::device_error)
        return VK_ERROR_DEVICE_LOST;
    *out = reinterpret_cast<VkDevice>(&token);
    return VK_SUCCESS;
}

static void queue(VkDevice, uint32_t family, uint32_t index, VkQueue *out)
{
    assert(family == 1 && index == 0);
    if (scenario != Case::null_queue)
        *out = reinterpret_cast<VkQueue>(&token);
}

static void drop_device(VkDevice, const VkAllocationCallbacks *) { ++devices; }
static void drop_instance(VkInstance, const VkAllocationCallbacks *) { ++instances; }

static PFN_vkVoidFunction lookup(VkInstance, const char *name)
{
#define BIND(command, impl) if (!std::strcmp(name, #command)) return reinterpret_cast<PFN_vkVoidFunction>(impl)
    BIND(vkCreateInstance, create);
    BIND(vkDestroyInstance, drop_instance);
    BIND(vkEnumeratePhysicalDevices, enumerate);
    BIND(vkGetPhysicalDeviceProperties, properties);
    BIND(vkGetPhysicalDeviceQueueFamilyProperties, families);
    BIND(vkCreateDevice, device);
    BIND(vkDestroyDevice, drop_device);
    if (scenario != Case::missing_function) {
        BIND(vkGetDeviceQueue, queue);
    }
#undef BIND
    return nullptr;
}

int main()
{
    for (auto c : {Case::instance_error, Case::no_gpu, Case::missing_function, Case::no_family,
                   Case::device_error, Case::null_queue, Case::ok}) {
        scenario = c;
        instances = devices = 0;
        radv_init::Summary summary{};
        assert(radv_init::run(lookup, stdout, summary) == (c == Case::ok));
        assert(instances == (c != Case::instance_error));
        assert(devices == (c == Case::ok || c == Case::null_queue));
        if (c == Case::ok)
            assert(summary.family == 1 && !std::strcmp(summary.gpu, "Mock GPU"));
    }
    std::puts("7 host scenarios passed");
}
