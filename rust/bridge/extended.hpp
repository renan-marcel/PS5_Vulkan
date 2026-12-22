// Copyright (C) 2026 Mihawk-99
// SPDX-License-Identifier: GPL-3.0-or-later
#pragma once
// Additional members of Offscreen for the 256-case runner.
static constexpr unsigned offset = 256, guarded = bytes + 2 * offset;
VkDescriptorSetLayout setLayout{};
VkDescriptorPool descriptorPool{};
VkDescriptorSet set{};
VkImage tex{};
VkImageView texView{};
VkDeviceMemory texMemory{};
VkSampler sampler{};
PFN_vkCreateDescriptorSetLayout CreateDescriptorSetLayout{};
PFN_vkDestroyDescriptorSetLayout DestroyDescriptorSetLayout{};
PFN_vkCreateDescriptorPool CreateDescriptorPool{};
PFN_vkDestroyDescriptorPool DestroyDescriptorPool{};
PFN_vkAllocateDescriptorSets AllocateDescriptorSets{};
PFN_vkUpdateDescriptorSets UpdateDescriptorSets{};
PFN_vkCmdBindDescriptorSets CmdBindDescriptorSets{};
PFN_vkCmdBindVertexBuffers CmdBindVertexBuffers{};
PFN_vkCmdBindIndexBuffer CmdBindIndexBuffer{};
PFN_vkCmdDrawIndexed CmdDrawIndexed{};
PFN_vkCreateSampler CreateSampler{};
PFN_vkDestroySampler DestroySampler{};
PFN_vkCmdCopyBufferToImage CmdCopyBufferToImage{};
PFN_vkCreateComputePipelines CreateComputePipelines{};
PFN_vkCmdDispatch CmdDispatch{};
PFN_vkCmdPushConstants CmdPushConstants{};

VkResult texture()
{
    auto d = t.device;
    VkImageCreateInfo ci{};
    ci.sType = VK_STRUCTURE_TYPE_IMAGE_CREATE_INFO;
    ci.imageType = VK_IMAGE_TYPE_2D;
    ci.format = format;
    ci.extent = {2, 2, 1};
    ci.mipLevels = ci.arrayLayers = 1;
    ci.samples = VK_SAMPLE_COUNT_1_BIT;
    ci.usage = VK_IMAGE_USAGE_TRANSFER_DST_BIT | VK_IMAGE_USAGE_SAMPLED_BIT;
    CHECK_VK(CreateImage(d, &ci, nullptr, &tex));
    VkMemoryRequirements req{};
    GetImageMemoryRequirements(d, tex, &req);
    if (!req.size || !req.memoryTypeBits)
        return VK_ERROR_OUT_OF_DEVICE_MEMORY;
    VkMemoryAllocateInfo alloc{};
    alloc.sType = VK_STRUCTURE_TYPE_MEMORY_ALLOCATE_INFO;
    alloc.allocationSize = req.size;
    alloc.memoryTypeIndex = first(req.memoryTypeBits);
    CHECK_VK(t.AllocateMemory(d, &alloc, nullptr, &texMemory));
    CHECK_VK(BindImageMemory(d, tex, texMemory, 0));
    VkImageViewCreateInfo vi{};
    vi.sType = VK_STRUCTURE_TYPE_IMAGE_VIEW_CREATE_INFO;
    vi.image = tex;
    vi.viewType = VK_IMAGE_VIEW_TYPE_2D;
    vi.format = format;
    vi.subresourceRange = {VK_IMAGE_ASPECT_COLOR_BIT, 0, 1, 0, 1};
    CHECK_VK(CreateImageView(d, &vi, nullptr, &texView));
    VkSamplerCreateInfo si{};
    si.sType = VK_STRUCTURE_TYPE_SAMPLER_CREATE_INFO;
    si.magFilter = si.minFilter = VK_FILTER_NEAREST;
    si.addressModeU = si.addressModeV = si.addressModeW = VK_SAMPLER_ADDRESS_MODE_CLAMP_TO_EDGE;
    return CreateSampler(d, &si, nullptr, &sampler);
}

VkResult inputs()
{
    // Vertex data starts at 32, indices at 96, UBO or upload texels at 256.
    uint64_t io[3]{};
    t.extra_usage = VK_BUFFER_USAGE_VERTEX_BUFFER_BIT | VK_BUFFER_USAGE_INDEX_BUFFER_BIT |
                    VK_BUFFER_USAGE_UNIFORM_BUFFER_BIT;
    CHECK_VK(t.invoke(BUFFER, 0, 512, io));
    CHECK_VK(t.invoke(REQUIREMENTS, 0, 0, io));
    auto index = first(types & uint32_t(io[2]));
    if (index == 32 || io[0] < 512)
        return VK_ERROR_OUT_OF_DEVICE_MEMORY;
    CHECK_VK(t.invoke(ALLOCATE, 0, index, io));
    CHECK_VK(t.invoke(BIND, 0, 0, io));
    void *data = nullptr;
    CHECK_VK(t.MapMemory(t.device, t.memory[0], 0, 512, 0, &data));
    auto *b = static_cast<unsigned char *>(data);
    // Non-sequential indices distinguish indexed fetch from sequential vertices.
    const float vertices[]{-1, -1, -1, 1, kind == 4 ? 0.f : 1.f, -1, 1, 1};
    const uint16_t indices[]{0, 2, 1, 1, 2, 3};
    std::memcpy(b + 32, vertices, sizeof(vertices));
    std::memcpy(b + 96, indices, sizeof(indices));
    if (kind == 4)
    {
        float rgba[4]{};
        for (unsigned i = 0; i < 4; ++i)
            rgba[i] = float((color >> (i * 8)) & 255) / 255.f;
        std::memcpy(b + offset, rgba, sizeof(rgba));
    }
    else
    {
        uint32_t texels[]{color, color ^ 0xffu, color ^ 0xff00u, color ^ 0xff0000u};
        std::memcpy(b + offset, texels, sizeof(texels));
    }
    t.UnmapMemory(t.device, t.memory[0]);
    return kind == 5 ? texture() : VK_SUCCESS;
}

VkResult descriptors()
{
    auto d = t.device;
    auto type = kind == 4   ? VK_DESCRIPTOR_TYPE_UNIFORM_BUFFER
                : kind == 5 ? VK_DESCRIPTOR_TYPE_COMBINED_IMAGE_SAMPLER
                            : VK_DESCRIPTOR_TYPE_STORAGE_BUFFER;
    VkDescriptorSetLayoutBinding binding{};
    binding.descriptorType = type;
    binding.descriptorCount = 1;
    binding.stageFlags = kind == 6 ? VK_SHADER_STAGE_COMPUTE_BIT : VK_SHADER_STAGE_FRAGMENT_BIT;
    VkDescriptorSetLayoutCreateInfo info{};
    info.sType = VK_STRUCTURE_TYPE_DESCRIPTOR_SET_LAYOUT_CREATE_INFO;
    info.bindingCount = 1;
    info.pBindings = &binding;
    CHECK_VK(CreateDescriptorSetLayout(d, &info, nullptr, &setLayout));
    VkDescriptorPoolSize size{type, 1};
    VkDescriptorPoolCreateInfo pool{};
    pool.sType = VK_STRUCTURE_TYPE_DESCRIPTOR_POOL_CREATE_INFO;
    pool.poolSizeCount = pool.maxSets = 1;
    pool.pPoolSizes = &size;
    CHECK_VK(CreateDescriptorPool(d, &pool, nullptr, &descriptorPool));
    VkDescriptorSetAllocateInfo ai{};
    ai.sType = VK_STRUCTURE_TYPE_DESCRIPTOR_SET_ALLOCATE_INFO;
    ai.descriptorPool = descriptorPool;
    ai.descriptorSetCount = 1;
    ai.pSetLayouts = &setLayout;
    CHECK_VK(AllocateDescriptorSets(d, &ai, &set));
    VkDescriptorBufferInfo buffer{t.buffers[kind == 6 ? 1 : 0], offset,
                                  kind == 6 ? color * 256u : 16u};
    VkDescriptorImageInfo imageInfo{sampler, texView, VK_IMAGE_LAYOUT_SHADER_READ_ONLY_OPTIMAL};
    VkWriteDescriptorSet write{};
    write.sType = VK_STRUCTURE_TYPE_WRITE_DESCRIPTOR_SET;
    write.dstSet = set;
    write.descriptorType = type;
    write.descriptorCount = 1;
    if (kind == 5)
        write.pImageInfo = &imageInfo;
    else
        write.pBufferInfo = &buffer;
    UpdateDescriptorSets(d, 1, &write, 0, nullptr);
    VkPushConstantRange range{VK_SHADER_STAGE_COMPUTE_BIT, 0, 4};
    VkPipelineLayoutCreateInfo pl{};
    pl.sType = VK_STRUCTURE_TYPE_PIPELINE_LAYOUT_CREATE_INFO;
    pl.setLayoutCount = 1;
    pl.pSetLayouts = &setLayout;
    if (kind == 6)
    {
        pl.pushConstantRangeCount = 1;
        pl.pPushConstantRanges = &range;
    }
    return CreatePipelineLayout(d, &pl, nullptr, &layout);
}

VkResult computeState()
{
    VkShaderModuleCreateInfo module{};
    module.sType = VK_STRUCTURE_TYPE_SHADER_MODULE_CREATE_INFO;
    module.codeSize = sizeof(reuse_comp);
    module.pCode = reuse_comp;
    CHECK_VK(CreateShaderModule(t.device, &module, nullptr, &vs));
    VkComputePipelineCreateInfo info{};
    info.sType = VK_STRUCTURE_TYPE_COMPUTE_PIPELINE_CREATE_INFO;
    info.layout = layout;
    info.stage.sType = VK_STRUCTURE_TYPE_PIPELINE_SHADER_STAGE_CREATE_INFO;
    info.stage.stage = VK_SHADER_STAGE_COMPUTE_BIT;
    info.stage.module = vs;
    info.stage.pName = "main";
    return CreateComputePipelines(t.device, VK_NULL_HANDLE, 1, &info, nullptr, &pipeline);
}

void dispatch()
{
    t.CmdFillBuffer(t.cmd, t.buffers[1], 0, guarded, 0xa5a5a5a5u);
    auto barrier = [&](VkPipelineStageFlags from, VkAccessFlags src, VkPipelineStageFlags to,
                       VkAccessFlags dst)
    {
        VkMemoryBarrier b{};
        b.sType = VK_STRUCTURE_TYPE_MEMORY_BARRIER;
        b.srcAccessMask = src;
        b.dstAccessMask = dst;
        t.CmdPipelineBarrier(t.cmd, from, to, 0, 1, &b, 0, nullptr, 0, nullptr);
    };
    constexpr auto cs = VK_PIPELINE_STAGE_COMPUTE_SHADER_BIT;
    barrier(VK_PIPELINE_STAGE_TRANSFER_BIT, VK_ACCESS_TRANSFER_WRITE_BIT, cs,
            VK_ACCESS_SHADER_WRITE_BIT);
    CmdBindPipeline(t.cmd, VK_PIPELINE_BIND_POINT_COMPUTE, pipeline);
    CmdBindDescriptorSets(t.cmd, VK_PIPELINE_BIND_POINT_COMPUTE, layout, 0, 1, &set, 0, nullptr);
    for (uint32_t passIndex = 0; passIndex < 2; ++passIndex)
    {
        if (passIndex)
            barrier(cs, VK_ACCESS_SHADER_WRITE_BIT, cs,
                    VK_ACCESS_SHADER_READ_BIT | VK_ACCESS_SHADER_WRITE_BIT);
        CmdPushConstants(t.cmd, layout, VK_SHADER_STAGE_COMPUTE_BIT, 0, 4, &passIndex);
        CmdDispatch(t.cmd, color, 1, 1);
    }
    barrier(cs | VK_PIPELINE_STAGE_TRANSFER_BIT,
            VK_ACCESS_SHADER_WRITE_BIT | VK_ACCESS_TRANSFER_WRITE_BIT, VK_PIPELINE_STAGE_HOST_BIT,
            VK_ACCESS_HOST_READ_BIT);
}

void upload()
{
    VkImageMemoryBarrier edge{};
    edge.sType = VK_STRUCTURE_TYPE_IMAGE_MEMORY_BARRIER;
    edge.srcQueueFamilyIndex = edge.dstQueueFamilyIndex = VK_QUEUE_FAMILY_IGNORED;
    edge.image = tex;
    edge.subresourceRange = {VK_IMAGE_ASPECT_COLOR_BIT, 0, 1, 0, 1};
    edge.newLayout = VK_IMAGE_LAYOUT_TRANSFER_DST_OPTIMAL;
    edge.dstAccessMask = VK_ACCESS_TRANSFER_WRITE_BIT;
    t.CmdPipelineBarrier(t.cmd, VK_PIPELINE_STAGE_TOP_OF_PIPE_BIT, VK_PIPELINE_STAGE_TRANSFER_BIT,
                         0, 0, nullptr, 0, nullptr, 1, &edge);
    VkBufferImageCopy copy{};
    copy.bufferOffset = offset;
    copy.imageSubresource = {VK_IMAGE_ASPECT_COLOR_BIT, 0, 0, 1};
    copy.imageExtent = {2, 2, 1};
    CmdCopyBufferToImage(t.cmd, t.buffers[0], tex, edge.newLayout, 1, &copy);
    edge.oldLayout = edge.newLayout;
    edge.newLayout = VK_IMAGE_LAYOUT_SHADER_READ_ONLY_OPTIMAL;
    edge.srcAccessMask = VK_ACCESS_TRANSFER_WRITE_BIT;
    edge.dstAccessMask = VK_ACCESS_SHADER_READ_BIT;
    t.CmdPipelineBarrier(t.cmd, VK_PIPELINE_STAGE_TRANSFER_BIT,
                         VK_PIPELINE_STAGE_FRAGMENT_SHADER_BIT, 0, 0, nullptr, 0, nullptr, 1,
                         &edge);
}

void drawIndexed()
{
    VkDeviceSize start = 32;
    CmdBindDescriptorSets(t.cmd, VK_PIPELINE_BIND_POINT_GRAPHICS, layout, 0, 1, &set, 0, nullptr);
    CmdBindVertexBuffers(t.cmd, 0, 1, &t.buffers[0], &start);
    CmdBindIndexBuffer(t.cmd, t.buffers[0], 96, VK_INDEX_TYPE_UINT16);
    CmdDrawIndexed(t.cmd, kind == 4 ? 3 : 6, 1, 0, 0, 0);
}

void releaseInputs()
{
    auto d = t.device;
    if (descriptorPool)
        DestroyDescriptorPool(d, descriptorPool, nullptr);
    if (setLayout)
        DestroyDescriptorSetLayout(d, setLayout, nullptr);
    if (sampler)
        DestroySampler(d, sampler, nullptr);
    if (texView)
        DestroyImageView(d, texView, nullptr);
    if (tex)
        DestroyImage(d, tex, nullptr);
    if (texMemory)
        t.FreeMemory(d, texMemory, nullptr);
    if (t.buffers[0])
        t.DestroyBuffer(d, t.buffers[0], nullptr);
    if (t.memory[0])
        t.FreeMemory(d, t.memory[0], nullptr);
}
