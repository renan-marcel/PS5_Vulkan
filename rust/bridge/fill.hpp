// Copyright (C) 2026 Mihawk-99
// SPDX-License-Identifier: GPL-3.0-or-later
#pragma once
#include "fill.h"

// Included inside radv_init only in the isolated fill build.
struct Transfer
{
    VkDevice device;
    VkQueue queue;
    uint32_t family;
    std::FILE *log;
    VkBuffer buffers[2]{};
    VkDeviceMemory memory[2]{};
    VkCommandPool pool{};
    VkCommandBuffer cmd{};
    VkFence fence{};
    PFN_vkCreateBuffer CreateBuffer{};
    PFN_vkGetBufferMemoryRequirements GetBufferMemoryRequirements{};
    PFN_vkAllocateMemory AllocateMemory{};
    PFN_vkBindBufferMemory BindBufferMemory{};
    PFN_vkCreateCommandPool CreateCommandPool{};
    PFN_vkAllocateCommandBuffers AllocateCommandBuffers{};
    PFN_vkBeginCommandBuffer BeginCommandBuffer{};
    PFN_vkCmdFillBuffer CmdFillBuffer{};
    PFN_vkCmdPipelineBarrier CmdPipelineBarrier{};
    PFN_vkCmdCopyBuffer CmdCopyBuffer{};
    PFN_vkEndCommandBuffer EndCommandBuffer{};
#ifdef VKR_REFERENCE
    PFN_vkResetCommandPool ResetCommandPool{};
    PFN_vkResetFences ResetFences{};
#endif
    PFN_vkCreateFence CreateFence{};
    PFN_vkQueueSubmit QueueSubmit{};
    PFN_vkWaitForFences WaitForFences{};
    PFN_vkMapMemory MapMemory{};
    PFN_vkUnmapMemory UnmapMemory{};
    PFN_vkDestroyFence DestroyFence{};
    PFN_vkDestroyCommandPool DestroyCommandPool{};
    PFN_vkDestroyBuffer DestroyBuffer{};
    PFN_vkFreeMemory FreeMemory{};
#ifdef BATCH_256
    VkBufferUsageFlags extra_usage{};
    bool canCompute{};
    VkDeviceSize uniformAlignment{}, storageAlignment{};
#endif
    bool load(PFN_vkGetDeviceProcAddr get)
    {
#define DEVICE(name)                                                                               \
    name = reinterpret_cast<PFN_vk##name>(get(device, "vk" #name));                                \
    if (!name)                                                                                     \
    {                                                                                              \
        record(log, "missing vk" #name);                                                           \
        return false;                                                                              \
    }
        DEVICE(CreateBuffer)
        DEVICE(GetBufferMemoryRequirements)
        DEVICE(AllocateMemory)
        DEVICE(BindBufferMemory)
        DEVICE(CreateCommandPool)
        DEVICE(AllocateCommandBuffers)
        DEVICE(BeginCommandBuffer)
        DEVICE(CmdFillBuffer)
        DEVICE(CmdPipelineBarrier)
        DEVICE(CmdCopyBuffer)
        DEVICE(EndCommandBuffer)
#ifdef VKR_REFERENCE
        DEVICE(ResetCommandPool)
        DEVICE(ResetFences)
#endif
        DEVICE(CreateFence)
        DEVICE(QueueSubmit)
        DEVICE(WaitForFences)
        DEVICE(MapMemory)
        DEVICE(UnmapMemory)
        DEVICE(DestroyFence)
        DEVICE(DestroyCommandPool)
        DEVICE(DestroyBuffer)
        DEVICE(FreeMemory)
#undef DEVICE
        return true;
    }

    VkResult invoke(uint32_t op, uint64_t a, uint64_t b, uint64_t *io)
    {
        switch (op)
        {
        case BUFFER:
        {
            VkBufferCreateInfo info{};
            info.sType = VK_STRUCTURE_TYPE_BUFFER_CREATE_INFO;
            info.size = b;
            info.usage = VK_BUFFER_USAGE_TRANSFER_DST_BIT;
#ifdef BATCH_256
            info.usage |= extra_usage;
#endif
            if (!a)
                info.usage |= VK_BUFFER_USAGE_TRANSFER_SRC_BIT;
            return CreateBuffer(device, &info, nullptr, &buffers[a]);
        }
        case REQUIREMENTS:
        {
            VkMemoryRequirements req{};
            GetBufferMemoryRequirements(device, buffers[a], &req);
            io[0] = req.size;
            io[1] = req.alignment;
            io[2] = req.memoryTypeBits;
            record(log, "size=%llu alignment=%llu bits=%x", (unsigned long long)req.size,
                   (unsigned long long)req.alignment, req.memoryTypeBits);
            break;
        }
        case ALLOCATE:
        {
            VkMemoryAllocateInfo info{};
            info.sType = VK_STRUCTURE_TYPE_MEMORY_ALLOCATE_INFO;
            info.allocationSize = io[0];
            info.memoryTypeIndex = uint32_t(b);
            return AllocateMemory(device, &info, nullptr, &memory[a]);
        }
        case BIND:
            return BindBufferMemory(device, buffers[a], memory[a], b);
        case POOL:
        {
            VkCommandPoolCreateInfo info{};
            info.sType = VK_STRUCTURE_TYPE_COMMAND_POOL_CREATE_INFO;
            info.queueFamilyIndex = family;
            return CreateCommandPool(device, &info, nullptr, &pool);
        }
        case COMMAND:
        {
            VkCommandBufferAllocateInfo info{};
            info.sType = VK_STRUCTURE_TYPE_COMMAND_BUFFER_ALLOCATE_INFO;
            info.commandPool = pool;
            info.commandBufferCount = 1;
            return AllocateCommandBuffers(device, &info, &cmd);
        }
        case BEGIN:
        {
            VkCommandBufferBeginInfo info{};
            info.sType = VK_STRUCTURE_TYPE_COMMAND_BUFFER_BEGIN_INFO;
            info.flags = VK_COMMAND_BUFFER_USAGE_ONE_TIME_SUBMIT_BIT;
            return BeginCommandBuffer(cmd, &info);
        }
        case FILL:
            CmdFillBuffer(cmd, buffers[0], 0, a, uint32_t(b));
            break;
        case BARRIER:
        case HOST_BARRIER:
        {
            VkMemoryBarrier barrier{};
            barrier.sType = VK_STRUCTURE_TYPE_MEMORY_BARRIER;
            barrier.srcAccessMask = VK_ACCESS_TRANSFER_WRITE_BIT;
            barrier.dstAccessMask =
                op == BARRIER ? VK_ACCESS_TRANSFER_READ_BIT : VK_ACCESS_HOST_READ_BIT;
            CmdPipelineBarrier(cmd, VK_PIPELINE_STAGE_TRANSFER_BIT,
                               op == BARRIER ? VK_PIPELINE_STAGE_TRANSFER_BIT
                                             : VK_PIPELINE_STAGE_HOST_BIT,
                               0, 1, &barrier, 0, nullptr, 0, nullptr);
            break;
        }
        case COPY:
        {
            VkBufferCopy region{0, a, b};
            CmdCopyBuffer(cmd, buffers[0], buffers[1], 1, &region);
            break;
        }
        case END:
            return EndCommandBuffer(cmd);
        case FENCE:
        {
            VkFenceCreateInfo info{};
            info.sType = VK_STRUCTURE_TYPE_FENCE_CREATE_INFO;
            return CreateFence(device, &info, nullptr, &fence);
        }
        case SUBMIT:
        {
            VkSubmitInfo info{};
            info.sType = VK_STRUCTURE_TYPE_SUBMIT_INFO;
            info.commandBufferCount = 1;
            info.pCommandBuffers = &cmd;
            return QueueSubmit(queue, 1, &info, fence);
        }
        case WAIT:
            return WaitForFences(device, 1, &fence, VK_TRUE, a);
        case MAP:
        {
            void *base = nullptr;
            auto rc = MapMemory(device, memory[1], a, b, 0, &base);
            if (rc == VK_SUCCESS)
                io[0] = reinterpret_cast<uintptr_t>(base);
            return rc;
        }
        case UNMAP:
            UnmapMemory(device, memory[1]);
            break;
        case DROP_FENCE:
            DestroyFence(device, fence, nullptr);
            break;
        case DROP_POOL:
            DestroyCommandPool(device, pool, nullptr);
            break;
        case SRC_BUFFER:
        case DST_BUFFER:
            DestroyBuffer(device, buffers[op - SRC_BUFFER], nullptr);
            break;
        case SRC_MEMORY:
        case DST_MEMORY:
            FreeMemory(device, memory[op - SRC_MEMORY], nullptr);
            break;
        default:
            return VK_ERROR_UNKNOWN;
        }
        return VK_SUCCESS;
    }
};

inline int32_t transfer_step(void *ctx, uint32_t op, uint64_t a, uint64_t b, uint64_t *io) noexcept
{
    auto &t = *static_cast<Transfer *>(ctx);
    static constexpr const char *names[] = {
        "BUFFER",    "REQUIREMENTS", "ALLOCATE",   "BIND",       "POOL",         "COMMAND",
        "BEGIN",     "FILL",         "BARRIER",    "COPY",       "HOST_BARRIER", "END",
        "FENCE",     "SUBMIT",       "WAIT",       "MAP",        "UNMAP",        "DROP_FENCE",
        "DROP_POOL", "SRC_BUFFER",   "DST_BUFFER", "SRC_MEMORY", "DST_MEMORY"};
    if (op > DST_MEMORY)
        return -1;
    record(t.log, "begin %s a=%llu b=%llu", names[op], (unsigned long long)a,
           (unsigned long long)b);
    auto rc = t.invoke(op, a, b, io);
    record(t.log, "end %s result=%d", names[op], int(rc));
    return int32_t(rc);
}

#ifdef VKR_REFERENCE
#include "benchmark.hpp"
#endif
#ifdef RUST_PRESENT
#include "present.hpp"
#elif defined(RUST_BATCH)
#include "runner.hpp"
#endif

inline int32_t transfer(PFN_vkGetInstanceProcAddr lookup, VkInstance instance,
                        VkPhysicalDevice physical, Transfer &t)
{
    auto get = reinterpret_cast<PFN_vkGetDeviceProcAddr>(lookup(instance, "vkGetDeviceProcAddr"));
    auto properties = reinterpret_cast<PFN_vkGetPhysicalDeviceMemoryProperties>(
        lookup(instance, "vkGetPhysicalDeviceMemoryProperties"));
    if (!get || !properties || !t.load(get))
        return -1;
    VkPhysicalDeviceMemoryProperties props{};
    properties(physical, &props);
    constexpr auto flags =
        VK_MEMORY_PROPERTY_HOST_VISIBLE_BIT | VK_MEMORY_PROPERTY_HOST_COHERENT_BIT;
    uint32_t types = 0;
    for (uint32_t i = 0; i < props.memoryTypeCount && i < 32; ++i)
        if ((props.memoryTypes[i].propertyFlags & flags) == flags)
            types |= 1u << i;
#ifdef VKR_REFERENCE
    if (auto status = benchmark(t, types))
        return status;
#ifndef RUST_BATCH
    return 0;
#endif
#endif
#ifdef RUST_PRESENT
    return present(lookup,instance,physical,get,t,types);
#elif defined(RUST_BATCH)
    return batch(lookup, instance, physical, get, t, types);
#else
    uint32_t mismatch[3]{UINT32_MAX, 0, 0};
#ifdef COMPARE_FILL
    record(t.log, "PPSA99031 build=%s coherent=%x", FILL_REV, types);
    uint32_t reference[1024]{};
    constexpr uint32_t sizes[]{4, 4096};
    for (auto bytes : sizes)
    {
        // Copy the dispatch table before either path acquires any resources.
        auto cpp = t, rust = t;
        record(t.log, "C++ control bytes=%u", bytes);
        auto rc = control(&cpp, transfer_step, types, bytes, reference, mismatch);
        record(t.log, "C++ result=%d", rc);
        if (!rc)
        {
            record(t.log, "Rust comparison bytes=%u", bytes);
            rc = ps5vk_compare(&rust, transfer_step, types, bytes, reference, mismatch);
            record(t.log, "Rust result=%d", rc);
        }
        if (mismatch[0] != UINT32_MAX)
            record(t.log, "build=%s bytes=%u offset=%u expected=%08x observed=%08x", FILL_REV,
                   bytes, mismatch[0], mismatch[1], mismatch[2]);
        record(t.log, "compare bytes=%u match=%d", bytes, int(rc == 0));
        if (rc)
            return rc;
    }
    return 0;
#else
    record(t.log, "PPSA99030 build=%s coherent=%x", FILL_REV, types);
    auto rc = ps5vk_fill(&t, transfer_step, types, mismatch);
    if (mismatch[0] != UINT32_MAX)
        record(t.log, "build=%s offset=%u expected=%08x observed=%08x", FILL_REV, mismatch[0],
               mismatch[1], mismatch[2]);
    record(t.log, "Rust fill result=%d verified_bytes=%u", rc, rc == 0 ? 4096u : 0u);
    return rc;
#endif
#endif
}
