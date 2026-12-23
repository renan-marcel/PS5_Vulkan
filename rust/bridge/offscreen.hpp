// Copyright (C) 2026 Mihawk-99
// SPDX-License-Identifier: GPL-3.0-or-later
#pragma once
// Included inside radv_init. One fresh set of handles per submission.
struct Offscreen
{
    Transfer t;
    uint32_t types, color;
    uint32_t kind;
#ifdef RUST_PRESENT
    uint32_t extentWidth{}, extentHeight{};
    uint32_t width() const { return extentWidth; }
    uint32_t height() const { return extentHeight; }
    static constexpr VkFormat format = VK_FORMAT_B8G8R8A8_UNORM;
    static constexpr uint32_t bytes = 12;
#else
    uint32_t width() const
    {
        return kind == 4 ? 32 : kind == 5 ? 128 : 64;
    }
    uint32_t height() const
    {
        return 4096 / width();
    }
    static constexpr uint32_t side = 64, bytes = side * side * 4;
    static constexpr VkFormat format = VK_FORMAT_R8G8B8A8_UNORM;
#endif
    static constexpr VkImageUsageFlags usage =
        VK_IMAGE_USAGE_TRANSFER_SRC_BIT | VK_IMAGE_USAGE_COLOR_ATTACHMENT_BIT;
    VkImage image{};
    VkDeviceMemory storage{};
    VkImageView view{};
    VkRenderPass pass{};
    VkFramebuffer frame{};
    VkShaderModule vs{}, fs{};
    VkPipelineLayout layout{};
    VkPipeline pipeline{};
    bool mapped{};
    uint32_t *pixels{};
    PFN_vkCreateImage CreateImage{};
    PFN_vkDestroyImage DestroyImage{};
    PFN_vkGetImageMemoryRequirements GetImageMemoryRequirements{};
    PFN_vkBindImageMemory BindImageMemory{};
    PFN_vkCreateImageView CreateImageView{};
    PFN_vkDestroyImageView DestroyImageView{};
    PFN_vkCreateRenderPass CreateRenderPass{};
    PFN_vkDestroyRenderPass DestroyRenderPass{};
    PFN_vkCreateFramebuffer CreateFramebuffer{};
    PFN_vkDestroyFramebuffer DestroyFramebuffer{};
    PFN_vkCreateShaderModule CreateShaderModule{};
    PFN_vkDestroyShaderModule DestroyShaderModule{};
    PFN_vkCreatePipelineLayout CreatePipelineLayout{};
    PFN_vkDestroyPipelineLayout DestroyPipelineLayout{};
    PFN_vkCreateGraphicsPipelines CreateGraphicsPipelines{};
    PFN_vkDestroyPipeline DestroyPipeline{};
    PFN_vkCmdBeginRenderPass CmdBeginRenderPass{};
    PFN_vkCmdEndRenderPass CmdEndRenderPass{};
    PFN_vkCmdBindPipeline CmdBindPipeline{};
    PFN_vkCmdDraw CmdDraw{};
    PFN_vkCmdCopyImageToBuffer CmdCopyImageToBuffer{};
    bool load(PFN_vkGetDeviceProcAddr get)
    {
#define RESOLVE(n)                                                                                 \
    n = reinterpret_cast<PFN_vk##n>(get(t.device, "vk" #n));                                       \
    if (!n)                                                                                        \
        return false;
        RESOLVE(CreateImage)
        RESOLVE(DestroyImage)
        RESOLVE(GetImageMemoryRequirements)
        RESOLVE(BindImageMemory)
        RESOLVE(CreateImageView)
        RESOLVE(DestroyImageView)
        RESOLVE(CreateRenderPass)
        RESOLVE(DestroyRenderPass)
        RESOLVE(CreateFramebuffer)
        RESOLVE(DestroyFramebuffer)
        RESOLVE(CreateShaderModule)
        RESOLVE(DestroyShaderModule)
        RESOLVE(CreatePipelineLayout)
        RESOLVE(DestroyPipelineLayout)
        RESOLVE(CreateGraphicsPipelines)
        RESOLVE(DestroyPipeline)
        RESOLVE(CmdBeginRenderPass)
        RESOLVE(CmdEndRenderPass)
        RESOLVE(CmdBindPipeline)
        RESOLVE(CmdDraw)
        RESOLVE(CmdCopyImageToBuffer)
#ifdef BATCH_256
        RESOLVE(CreateDescriptorSetLayout)
        RESOLVE(DestroyDescriptorSetLayout)
        RESOLVE(CreateDescriptorPool)
        RESOLVE(DestroyDescriptorPool)
        RESOLVE(AllocateDescriptorSets)
        RESOLVE(UpdateDescriptorSets)
        RESOLVE(CmdBindDescriptorSets)
        RESOLVE(CmdBindVertexBuffers)
        RESOLVE(CmdBindIndexBuffer)
        RESOLVE(CmdDrawIndexed)
        RESOLVE(CreateSampler)
        RESOLVE(DestroySampler)
        RESOLVE(CmdCopyBufferToImage)
        RESOLVE(CreateComputePipelines)
        RESOLVE(CmdDispatch)
        RESOLVE(CmdPushConstants)
#endif
#undef RESOLVE
        return true;
    }

    static uint32_t first(uint32_t mask)
    {
        uint32_t i = 0;
        while (i < 32 && !(mask & (1u << i)))
            ++i;
        return i;
    }
#define CHECK_VK(expr)                                                                             \
    do                                                                                             \
    {                                                                                              \
        VkResult result = (expr);                                                                  \
        if (result != VK_SUCCESS)                                                                  \
        {                                                                                          \
            record(t.log, "error line=%d result=%d", __LINE__, int(result));                       \
            return result;                                                                         \
        }                                                                                          \
    } while (0)
#ifdef BATCH_256
#include "extended.hpp"
#endif
    VkResult resources()
    {
        const auto d = t.device;
#ifdef BATCH_256
        if (kind == 6)
        {
            t.extra_usage = VK_BUFFER_USAGE_STORAGE_BUFFER_BIT;
            return readback(guarded);
        }
        if (kind >= 4)
            CHECK_VK(inputs());
        t.extra_usage = 0;
#endif
        VkImageCreateInfo ci{};
        ci.sType = VK_STRUCTURE_TYPE_IMAGE_CREATE_INFO;
        ci.imageType = VK_IMAGE_TYPE_2D;
        ci.format = format;
        ci.extent = {width(), height(), 1};
        ci.mipLevels = ci.arrayLayers = 1;
        ci.samples = VK_SAMPLE_COUNT_1_BIT;
        ci.usage = usage;
        CHECK_VK(CreateImage(d, &ci, nullptr, &image));
        VkMemoryRequirements req{};
        GetImageMemoryRequirements(d, image, &req);
        if (!req.memoryTypeBits || !req.size)
            return VK_ERROR_OUT_OF_DEVICE_MEMORY;
        VkMemoryAllocateInfo alloc{};
        alloc.sType = VK_STRUCTURE_TYPE_MEMORY_ALLOCATE_INFO;
        alloc.allocationSize = req.size;
        alloc.memoryTypeIndex = first(req.memoryTypeBits);
        CHECK_VK(t.AllocateMemory(d, &alloc, nullptr, &storage));
        CHECK_VK(BindImageMemory(d, image, storage, 0));
        VkImageViewCreateInfo vi{};
        vi.sType = VK_STRUCTURE_TYPE_IMAGE_VIEW_CREATE_INFO;
        vi.image = image;
        vi.viewType = VK_IMAGE_VIEW_TYPE_2D;
        vi.format = format;
        vi.subresourceRange = {VK_IMAGE_ASPECT_COLOR_BIT, 0, 1, 0, 1};
        CHECK_VK(CreateImageView(d, &vi, nullptr, &view));
        return readback(bytes);
    }

    VkResult readback(unsigned length)
    {
        uint64_t io[3]{};
        CHECK_VK(t.invoke(BUFFER, 1, length, io));
        CHECK_VK(t.invoke(REQUIREMENTS, 1, 0, io));
        auto index = first(types & uint32_t(io[2]));
        if (index == 32 || io[0] < length)
            return VK_ERROR_OUT_OF_DEVICE_MEMORY;
        CHECK_VK(t.invoke(ALLOCATE, 1, index, io));
        CHECK_VK(t.invoke(BIND, 1, 0, io));
        CHECK_VK(t.invoke(POOL, 0, 0, io));
        CHECK_VK(t.invoke(COMMAND, 0, 0, io));
        return t.invoke(FENCE, 0, 0, io);
    }

    VkResult state()
    {
        const auto d = t.device;
#ifdef BATCH_256
        if (kind >= 4)
            CHECK_VK(descriptors());
        if (kind == 6)
            return computeState();
#endif
        VkAttachmentDescription attachment{};
        attachment.format = format;
        attachment.samples = VK_SAMPLE_COUNT_1_BIT;
        attachment.loadOp = VK_ATTACHMENT_LOAD_OP_CLEAR;
        attachment.storeOp = VK_ATTACHMENT_STORE_OP_STORE;
        attachment.stencilLoadOp = VK_ATTACHMENT_LOAD_OP_DONT_CARE;
        attachment.stencilStoreOp = VK_ATTACHMENT_STORE_OP_DONT_CARE;
        attachment.finalLayout = VK_IMAGE_LAYOUT_COLOR_ATTACHMENT_OPTIMAL;
        VkAttachmentReference ref{0, VK_IMAGE_LAYOUT_COLOR_ATTACHMENT_OPTIMAL};
        VkSubpassDescription sub{};
        sub.colorAttachmentCount = 1;
        sub.pColorAttachments = &ref;
        VkRenderPassCreateInfo rp{};
        rp.sType = VK_STRUCTURE_TYPE_RENDER_PASS_CREATE_INFO;
        rp.attachmentCount = rp.subpassCount = 1;
        rp.pAttachments = &attachment;
        rp.pSubpasses = &sub;
        CHECK_VK(CreateRenderPass(d, &rp, nullptr, &pass));
        VkFramebufferCreateInfo fb{};
        fb.sType = VK_STRUCTURE_TYPE_FRAMEBUFFER_CREATE_INFO;
        fb.renderPass = pass;
        fb.attachmentCount = 1;
        fb.pAttachments = &view;
        fb.width = width();
        fb.height = height();
        fb.layers = 1;
        CHECK_VK(CreateFramebuffer(d, &fb, nullptr, &frame));
        if (kind == 2)
            return VK_SUCCESS;
        VkShaderModuleCreateInfo sm{};
        sm.sType = VK_STRUCTURE_TYPE_SHADER_MODULE_CREATE_INFO;
#ifdef RUST_PRESENT
        sm.codeSize = sizeof(scene_vert);
        sm.pCode = scene_vert;
#else
        sm.codeSize = sizeof(radv_smoke_vert);
        sm.pCode = radv_smoke_vert;
#ifdef BATCH_256
        if (kind >= 4)
        {
            sm.codeSize = sizeof(indexed_vert);
            sm.pCode = indexed_vert;
        }
#endif
#endif
        CHECK_VK(CreateShaderModule(d, &sm, nullptr, &vs));
#ifdef RUST_PRESENT
        sm.codeSize = sizeof(scene_frag);
        sm.pCode = scene_frag;
#else
        sm.codeSize = sizeof(radv_smoke_frag);
        sm.pCode = radv_smoke_frag;
#ifdef BATCH_256
        if (kind == 4)
        {
            sm.codeSize = sizeof(uniform_frag);
            sm.pCode = uniform_frag;
        }
        if (kind == 5)
        {
            sm.codeSize = sizeof(sample_frag);
            sm.pCode = sample_frag;
        }
#endif
#endif
        CHECK_VK(CreateShaderModule(d, &sm, nullptr, &fs));
        VkPipelineLayoutCreateInfo pl{};
        pl.sType = VK_STRUCTURE_TYPE_PIPELINE_LAYOUT_CREATE_INFO;
#ifdef RUST_PRESENT
#ifdef GRAPHICS_STRESS
        VkPushConstantRange scene{VK_SHADER_STAGE_VERTEX_BIT | VK_SHADER_STAGE_FRAGMENT_BIT, 0, 24};
#else
        VkPushConstantRange scene{VK_SHADER_STAGE_FRAGMENT_BIT, 0, 12};
#endif
        pl.pushConstantRangeCount = 1;
        pl.pPushConstantRanges = &scene;
#endif
        if (!layout)
            CHECK_VK(CreatePipelineLayout(d, &pl, nullptr, &layout));
        VkPipelineShaderStageCreateInfo stages[2]{};
        for (auto &stage : stages)
        {
            stage.sType = VK_STRUCTURE_TYPE_PIPELINE_SHADER_STAGE_CREATE_INFO;
            stage.pName = "main";
        }
        stages[0].stage = VK_SHADER_STAGE_VERTEX_BIT;
        stages[0].module = vs;
        stages[1].stage = VK_SHADER_STAGE_FRAGMENT_BIT;
        stages[1].module = fs;
        VkPipelineVertexInputStateCreateInfo vertex{};
        vertex.sType = VK_STRUCTURE_TYPE_PIPELINE_VERTEX_INPUT_STATE_CREATE_INFO;
        VkVertexInputBindingDescription binding{0, 8, VK_VERTEX_INPUT_RATE_VERTEX};
        VkVertexInputAttributeDescription attribute{0, 0, VK_FORMAT_R32G32_SFLOAT, 0};
        if (kind >= 4)
        {
            vertex.vertexBindingDescriptionCount = vertex.vertexAttributeDescriptionCount = 1;
            vertex.pVertexBindingDescriptions = &binding;
            vertex.pVertexAttributeDescriptions = &attribute;
        }
        VkPipelineInputAssemblyStateCreateInfo assembly{};
        assembly.sType = VK_STRUCTURE_TYPE_PIPELINE_INPUT_ASSEMBLY_STATE_CREATE_INFO;
        assembly.topology = VK_PRIMITIVE_TOPOLOGY_TRIANGLE_LIST;
        VkViewport viewport{0, 0, float(width()), float(height()), 0, 1};
        VkRect2D scissor{{0, 0}, {width(), height()}};
        VkPipelineViewportStateCreateInfo vp{};
        vp.sType = VK_STRUCTURE_TYPE_PIPELINE_VIEWPORT_STATE_CREATE_INFO;
        vp.viewportCount = vp.scissorCount = 1;
        vp.pViewports = &viewport;
        vp.pScissors = &scissor;
        VkPipelineRasterizationStateCreateInfo raster{};
        raster.sType = VK_STRUCTURE_TYPE_PIPELINE_RASTERIZATION_STATE_CREATE_INFO;
        raster.lineWidth = 1;
        VkPipelineMultisampleStateCreateInfo ms{};
        ms.sType = VK_STRUCTURE_TYPE_PIPELINE_MULTISAMPLE_STATE_CREATE_INFO;
        ms.rasterizationSamples = VK_SAMPLE_COUNT_1_BIT;
        VkPipelineColorBlendAttachmentState blend{};
        blend.colorWriteMask = 15;
#ifdef GRAPHICS_STRESS
        blend.blendEnable = VK_TRUE;
        blend.srcColorBlendFactor = VK_BLEND_FACTOR_SRC_ALPHA;
        blend.dstColorBlendFactor = VK_BLEND_FACTOR_ONE_MINUS_SRC_ALPHA;
        blend.srcAlphaBlendFactor = VK_BLEND_FACTOR_ONE;
#endif
        VkPipelineColorBlendStateCreateInfo cb{};
        cb.sType = VK_STRUCTURE_TYPE_PIPELINE_COLOR_BLEND_STATE_CREATE_INFO;
        cb.attachmentCount = 1;
        cb.pAttachments = &blend;
        VkGraphicsPipelineCreateInfo gp{};
        gp.sType = VK_STRUCTURE_TYPE_GRAPHICS_PIPELINE_CREATE_INFO;
        gp.stageCount = 2;
        gp.pStages = stages;
        gp.pVertexInputState = &vertex;
        gp.pInputAssemblyState = &assembly;
        gp.pViewportState = &vp;
        gp.pRasterizationState = &raster;
        gp.pMultisampleState = &ms;
        gp.pColorBlendState = &cb;
        gp.layout = layout;
        gp.renderPass = pass;
        return CreateGraphicsPipelines(d, VK_NULL_HANDLE, 1, &gp, nullptr, &pipeline);
    }

    VkResult commands()
    {
        uint64_t io[3]{};
        CHECK_VK(t.invoke(BEGIN, 0, 0, io));
#ifdef BATCH_256
        if (kind == 6)
        {
            dispatch();
            return t.invoke(END, 0, 0, io);
        }
        if (kind == 5)
            upload();
#endif
        const uint32_t background = kind >= 4 ? 0xff000000u : color;
        VkClearValue clear{};
        for (unsigned i = 0; i < 4; ++i)
            clear.color.float32[i] = float((background >> (8 * i)) & 255) / 255.f;
        VkRenderPassBeginInfo begin{};
        begin.sType = VK_STRUCTURE_TYPE_RENDER_PASS_BEGIN_INFO;
        begin.renderPass = pass;
        begin.framebuffer = frame;
        begin.renderArea.extent = {width(), height()};
        begin.clearValueCount = 1;
        begin.pClearValues = &clear;
        CmdBeginRenderPass(t.cmd, &begin, VK_SUBPASS_CONTENTS_INLINE);
        if (kind != 2)
        {
            CmdBindPipeline(t.cmd, VK_PIPELINE_BIND_POINT_GRAPHICS, pipeline);
#ifdef BATCH_256
            if (kind >= 4)
                drawIndexed();
            else
#endif
                CmdDraw(t.cmd, 3, 1, 0, 0);
        }
        CmdEndRenderPass(t.cmd);
        VkImageMemoryBarrier barrier{};
        barrier.sType = VK_STRUCTURE_TYPE_IMAGE_MEMORY_BARRIER;
        barrier.srcAccessMask = VK_ACCESS_COLOR_ATTACHMENT_WRITE_BIT;
        barrier.dstAccessMask = VK_ACCESS_TRANSFER_READ_BIT;
        barrier.oldLayout = VK_IMAGE_LAYOUT_COLOR_ATTACHMENT_OPTIMAL;
        barrier.newLayout = VK_IMAGE_LAYOUT_TRANSFER_SRC_OPTIMAL;
        barrier.srcQueueFamilyIndex = barrier.dstQueueFamilyIndex = VK_QUEUE_FAMILY_IGNORED;
        barrier.image = image;
        barrier.subresourceRange = {VK_IMAGE_ASPECT_COLOR_BIT, 0, 1, 0, 1};
        t.CmdPipelineBarrier(t.cmd, VK_PIPELINE_STAGE_COLOR_ATTACHMENT_OUTPUT_BIT,
                             VK_PIPELINE_STAGE_TRANSFER_BIT, 0, 0, nullptr, 0, nullptr, 1,
                             &barrier);
        VkBufferImageCopy region{};
        region.imageExtent = {width(), height(), 1};
        region.imageSubresource = {VK_IMAGE_ASPECT_COLOR_BIT, 0, 0, 1};
        CmdCopyImageToBuffer(t.cmd, image, barrier.newLayout, t.buffers[1], 1, &region);
        CHECK_VK(t.invoke(HOST_BARRIER, 0, 0, io));
        return t.invoke(END, 0, 0, io);
    }
#undef CHECK_VK
    VkResult invoke(unsigned op, uint32_t **out)
    {
        uint64_t io[3]{};
        switch (op)
        {
        case 1:
            return resources();
        case 2:
            return state();
        case 3:
            return commands();
        case 4:
            return t.invoke(SUBMIT, 0, 0, io);
        case 5:
            return t.invoke(WAIT, 5000000000ULL, 0, io);
        case 6:
        {
            auto length = bytes;
#ifdef BATCH_256
            if (kind == 6)
                length = guarded;
#endif
            auto rc = t.invoke(MAP, 0, length, io);
            mapped = rc == VK_SUCCESS;
            if (mapped)
            {
                pixels = reinterpret_cast<uint32_t *>(io[0]);
#ifdef BATCH_256
                if (kind == 6)
                {
                    for (unsigned i = 0; i < offset / 4; ++i)
                        if (pixels[i] != 0xa5a5a5a5u ||
                            pixels[i + (bytes + offset) / 4] != 0xa5a5a5a5u)
                        {
                            pixels = nullptr;
                            record(t.log, "compute guard mismatch word=%u", i);
                            return VK_ERROR_UNKNOWN;
                        }
                    pixels += offset / 4;
                }
#endif
                *out = pixels;
            }
            return rc;
        }
        default:
            return VK_ERROR_UNKNOWN;
        }
    }
    void release()
    {
        auto d = t.device;
        if (mapped)
            t.UnmapMemory(d, t.memory[1]);
        if (t.fence)
            t.DestroyFence(d, t.fence, nullptr);
        if (t.pool)
            t.DestroyCommandPool(d, t.pool, nullptr);
        if (pipeline)
            DestroyPipeline(d, pipeline, nullptr);
        if (layout)
            DestroyPipelineLayout(d, layout, nullptr);
#ifdef BATCH_256
        releaseInputs();
#endif
        if (fs)
            DestroyShaderModule(d, fs, nullptr);
        if (vs)
            DestroyShaderModule(d, vs, nullptr);
        if (frame)
            DestroyFramebuffer(d, frame, nullptr);
        if (pass)
            DestroyRenderPass(d, pass, nullptr);
        if (view)
            DestroyImageView(d, view, nullptr);
        if (image)
            DestroyImage(d, image, nullptr);
        if (storage)
            t.FreeMemory(d, storage, nullptr);
        if (t.buffers[1])
            t.DestroyBuffer(d, t.buffers[1], nullptr);
        if (t.memory[1])
            t.FreeMemory(d, t.memory[1], nullptr);
        record(t.log, "offscreen resources released");
    }
};

inline int32_t image_step(void *ctx, uint32_t op, uint32_t **out) noexcept
{
    auto &s = *static_cast<Offscreen *>(ctx);
    record(s.t.log, "begin image op=%u", op);
    auto rc = s.invoke(op, out);
    record(s.t.log, "end image op=%u result=%d", op, int(rc));
    return int32_t(rc);
}
