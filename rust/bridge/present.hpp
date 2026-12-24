// Copyright (C) 2026 Mihawk-99
// SPDX-License-Identifier: GPL-3.0-or-later
#pragma once
#include "offscreen.hpp"
#include "fps.hpp"
#ifdef GRAPHICS_STRESS
#include "graphics.hpp"
#endif

inline bool supports(PFN_vkGetInstanceProcAddr lookup, VkInstance instance, VkPhysicalDevice gpu,
                     const char *const *required, uint32_t n, std::FILE *log)
{
    uint32_t count = 0;
    auto enumerate = [&](VkExtensionProperties *out) -> VkResult
    {
        if (gpu)
        {
            auto fn = reinterpret_cast<PFN_vkEnumerateDeviceExtensionProperties>(
                lookup(instance, "vkEnumerateDeviceExtensionProperties"));
            return fn ? fn(gpu, nullptr, &count, out) : VK_ERROR_INITIALIZATION_FAILED;
        }
        auto fn = reinterpret_cast<PFN_vkEnumerateInstanceExtensionProperties>(
            lookup(nullptr, "vkEnumerateInstanceExtensionProperties"));
        return fn ? fn(nullptr, &count, out) : VK_ERROR_INITIALIZATION_FAILED;
    };
    if (enumerate(nullptr) != VK_SUCCESS || !count)
        return false;
    auto *props =
        static_cast<VkExtensionProperties *>(std::calloc(count, sizeof(VkExtensionProperties)));
    if (!props)
        return false;
    bool ok = enumerate(props) == VK_SUCCESS;
    for (unsigned i = 0; ok && i < n; ++i)
    {
        ok = false;
        for (unsigned j = 0; j < count; ++j)
            if (!std::strcmp(required[i], props[j].extensionName))
                ok = true;
        record(log, "extension %s available=%d", required[i], int(ok));
    }
    std::free(props);
    return ok;
}

inline uint64_t monotonic_ns()
{
    timespec ts{};
    if (clock_gettime(CLOCK_MONOTONIC, &ts) != 0)
        return 0;
    return uint64_t(ts.tv_sec) * 1000000000 + ts.tv_nsec;
}

inline uint64_t monotonic_ms()
{
    return monotonic_ns() / 1000000;
}

#define WSI_CHECK(expr)                                                                            \
    do                                                                                             \
    {                                                                                              \
        auto result = (expr);                                                                      \
        if (result != VK_SUCCESS)                                                                  \
        {                                                                                          \
            record(base.log, "failure %s result=%d", #expr, int(result));                          \
            return result;                                                                         \
        }                                                                                          \
    } while (0)
struct Presentation
{
    Transfer base;
    uint32_t types;
    VkInstance instance;
    VkPhysicalDevice gpu;
    PFN_vkGetDeviceProcAddr get;
    VkSurfaceKHR surface{};
    VkSwapchainKHR chain{};
    VkSemaphore acquired{};
    static constexpr unsigned limit = 8;
    VkImage images[limit]{};
    VkSemaphore ready[limit]{};
    VkImageView views[limit]{};
    VkFramebuffer frames[limit]{};
    uint32_t count{}, index{}, verified{}, replaced{};
    uint64_t start{};
    bool keep{};
    FpsCounter fps{};
    FpsOverlay overlay{};
    VkRenderPass panel{};
    // Copy of the panel in the unmeasured proof frame, past the three pixels.
    static constexpr uint32_t panelOffset = 256;
    bool proving{};
#ifdef GRAPHICS_STRESS
    GraphicsRun graphics{};
    GpuClock clock{};
    static constexpr uint64_t deadline = 120000;
#else
    static constexpr uint64_t deadline = 30000;
#endif
    Offscreen render{base, types, 0, 3};
#ifdef HOST_PRESENT
    uint32_t w = 320, h = 180;
#elif defined(PS5VK_PRESENT_4K)
    uint32_t w = 3840, h = 2160;
#else
    uint32_t w = 1920, h = 1080;
#endif
    PFN_vkDestroySurfaceKHR DestroySurfaceKHR{};
    PFN_vkGetPhysicalDeviceSurfaceCapabilitiesKHR GetPhysicalDeviceSurfaceCapabilitiesKHR{};
    PFN_vkGetPhysicalDeviceSurfaceSupportKHR GetPhysicalDeviceSurfaceSupportKHR{};
    PFN_vkGetPhysicalDeviceSurfaceFormatsKHR GetPhysicalDeviceSurfaceFormatsKHR{};
    PFN_vkGetPhysicalDeviceSurfacePresentModesKHR GetPhysicalDeviceSurfacePresentModesKHR{};
    PFN_vkCreateSwapchainKHR CreateSwapchainKHR{};
    PFN_vkDestroySwapchainKHR DestroySwapchainKHR{};
    PFN_vkGetSwapchainImagesKHR GetSwapchainImagesKHR{};
    PFN_vkAcquireNextImageKHR AcquireNextImageKHR{};
    PFN_vkQueuePresentKHR QueuePresentKHR{};
    PFN_vkCreateSemaphore CreateSemaphore{};
    PFN_vkDestroySemaphore DestroySemaphore{};
    PFN_vkResetCommandPool ResetCommandPool{};
    PFN_vkResetFences ResetFences{};
    PFN_vkDeviceWaitIdle DeviceWaitIdle{};
    PFN_vkCmdPushConstants CmdPushConstants{};
    PFN_vkCmdClearAttachments CmdClearAttachments{};

    VkResult discover(PFN_vkGetInstanceProcAddr lookup)
    {
#define INSTANCE(n)                                                                                \
    auto n = reinterpret_cast<PFN_vk##n>(lookup(instance, "vk" #n));                               \
    if (!n)                                                                                        \
    return VK_ERROR_EXTENSION_NOT_PRESENT
#define BIND_I(n)                                                                                  \
    n = reinterpret_cast<PFN_vk##n>(lookup(instance, "vk" #n));                                    \
    if (!n)                                                                                        \
    return VK_ERROR_EXTENSION_NOT_PRESENT
#define BIND_D(n)                                                                                  \
    n = reinterpret_cast<PFN_vk##n>(get(base.device, "vk" #n));                                    \
    if (!n)                                                                                        \
    return VK_ERROR_EXTENSION_NOT_PRESENT
        BIND_I(DestroySurfaceKHR);
        BIND_I(GetPhysicalDeviceSurfaceCapabilitiesKHR);
        BIND_I(GetPhysicalDeviceSurfaceSupportKHR);
        BIND_I(GetPhysicalDeviceSurfaceFormatsKHR);
        BIND_I(GetPhysicalDeviceSurfacePresentModesKHR);
        BIND_D(CreateSwapchainKHR);
        BIND_D(DestroySwapchainKHR);
        BIND_D(GetSwapchainImagesKHR);
        BIND_D(AcquireNextImageKHR);
        BIND_D(QueuePresentKHR);
        BIND_D(CreateSemaphore);
        BIND_D(DestroySemaphore);
        BIND_D(ResetCommandPool);
        BIND_D(ResetFences);
        BIND_D(DeviceWaitIdle);
        BIND_D(CmdPushConstants);
        BIND_D(CmdClearAttachments);
#ifdef HOST_PRESENT
        INSTANCE(CreateHeadlessSurfaceEXT);
        VkHeadlessSurfaceCreateInfoEXT ci{};
        ci.sType = VK_STRUCTURE_TYPE_HEADLESS_SURFACE_CREATE_INFO_EXT;
        WSI_CHECK(CreateHeadlessSurfaceEXT(instance, &ci, nullptr, &surface));
#else
        INSTANCE(GetPhysicalDeviceDisplayPropertiesKHR);
        INSTANCE(GetDisplayModePropertiesKHR);
        INSTANCE(CreateDisplayPlaneSurfaceKHR);
        VkDisplayPropertiesKHR display{};
        uint32_t n = 1;
        WSI_CHECK(GetPhysicalDeviceDisplayPropertiesKHR(gpu, &n, &display));
        if (n != 1)
            return VK_ERROR_INITIALIZATION_FAILED;
        WSI_CHECK(GetDisplayModePropertiesKHR(gpu, display.display, &n, nullptr));
        if (!n)
            return VK_ERROR_FORMAT_NOT_SUPPORTED;
        auto *modes = static_cast<VkDisplayModePropertiesKHR *>(
            std::calloc(n, sizeof(VkDisplayModePropertiesKHR)));
        if (!modes)
            return VK_ERROR_OUT_OF_HOST_MEMORY;
        auto result = GetDisplayModePropertiesKHR(gpu, display.display, &n, modes);
        if (result != VK_SUCCESS)
        {
            std::free(modes);
            return result;
        }
        PresentationMode choice{w};
        VkDisplaySurfaceCreateInfoKHR ci{};
        ci.sType = VK_STRUCTURE_TYPE_DISPLAY_SURFACE_CREATE_INFO_KHR;
        for (unsigned i = 0; i < n; ++i)
        {
            auto params = modes[i].parameters;
            record(base.log, "mode %ux%u refresh_mHz=%u", params.visibleRegion.width,
                   params.visibleRegion.height, params.refreshRate);
            if (modes[i].displayMode && choice.consider(params.visibleRegion.width,
                                                       params.visibleRegion.height, params.refreshRate))
                ci.displayMode = modes[i].displayMode;
        }
        std::free(modes);
        if (!ci.displayMode)
            return VK_ERROR_FORMAT_NOT_SUPPORTED;
        record(base.log, "selected %ux%u refresh_mHz=%u preferred=%ux%u fallback=%d",
               choice.width, choice.height, choice.refresh, w, h, int(w != choice.width));
        w = choice.width;
        h = choice.height;
        ci.transform = VK_SURFACE_TRANSFORM_IDENTITY_BIT_KHR;
        ci.alphaMode = VK_DISPLAY_PLANE_ALPHA_OPAQUE_BIT_KHR;
        ci.imageExtent = {w, h};
        WSI_CHECK(CreateDisplayPlaneSurfaceKHR(instance, &ci, nullptr, &surface));
#endif
#undef INSTANCE
#undef BIND_I
#undef BIND_D
        VkBool32 supported{};
        WSI_CHECK(GetPhysicalDeviceSurfaceSupportKHR(gpu, base.family, surface, &supported));
        if (!supported)
            return VK_ERROR_FEATURE_NOT_PRESENT;
        VkSurfaceFormatKHR formats[128]{};
        uint32_t nf = 128;
        WSI_CHECK(GetPhysicalDeviceSurfaceFormatsKHR(gpu, surface, &nf, formats));
        bool bgra = false, fifo = false;
        for (unsigned i = 0; i < nf; ++i)
            bgra |= formats[i].format == Offscreen::format &&
                    formats[i].colorSpace == VK_COLOR_SPACE_SRGB_NONLINEAR_KHR;
        VkPresentModeKHR choices[16]{};
        uint32_t nm = 16;
        WSI_CHECK(GetPhysicalDeviceSurfacePresentModesKHR(gpu, surface, &nm, choices));
        for (unsigned i = 0; i < nm; ++i)
            fifo |= choices[i] == VK_PRESENT_MODE_FIFO_KHR;
        record(base.log, "surface %ux%u BGRA8=%d FIFO=%d", w, h, int(bgra), int(fifo));
        return bgra && fifo ? VK_SUCCESS : VK_ERROR_FORMAT_NOT_SUPPORTED;
    }

    // The chain owns its images. Keep the framebuffers and views separate
    // from the ordinary offscreen image and never free a borrowed VkImage.
    void releaseChain()
    {
        if (!chain)
            return;
        auto d = base.device;
        for (unsigned i = 0; i < limit; ++i)
        {
            if (frames[i])
                render.DestroyFramebuffer(d, frames[i], nullptr);
            if (views[i])
                render.DestroyImageView(d, views[i], nullptr);
            if (ready[i])
                DestroySemaphore(d, ready[i], nullptr);
            frames[i] = {};
            views[i] = {};
            ready[i] = {};
        }
        if (acquired)
            DestroySemaphore(d, acquired, nullptr);
        acquired = {};
        if (panel)
            render.DestroyRenderPass(d, panel, nullptr);
        panel = {};
        render.release();
        DestroySwapchainKHR(d, chain, nullptr);
        chain = {};
        record(base.log, "swapchain released");
    }

    VkResult create()
    {
        auto d = base.device;
        VkSurfaceCapabilitiesKHR caps{};
        WSI_CHECK(GetPhysicalDeviceSurfaceCapabilitiesKHR(gpu, surface, &caps));
        record(base.log, "caps min=%u max=%u usage=%x", caps.minImageCount, caps.maxImageCount,
               caps.supportedUsageFlags);
        if ((caps.supportedUsageFlags & Offscreen::usage) != Offscreen::usage ||
            !(caps.supportedTransforms & VK_SURFACE_TRANSFORM_IDENTITY_BIT_KHR) ||
            !(caps.supportedCompositeAlpha & VK_COMPOSITE_ALPHA_OPAQUE_BIT_KHR) ||
            caps.minImageExtent.width > w || caps.minImageExtent.height > h ||
            caps.maxImageExtent.width < w || caps.maxImageExtent.height < h ||
            (caps.currentExtent.width != UINT32_MAX &&
             (caps.currentExtent.width != w || caps.currentExtent.height != h)))
            return VK_ERROR_FORMAT_NOT_SUPPORTED;
        VkSwapchainCreateInfoKHR ci{};
        ci.sType = VK_STRUCTURE_TYPE_SWAPCHAIN_CREATE_INFO_KHR;
        ci.surface = surface;
        ci.minImageCount = caps.minImageCount > 3 ? caps.minImageCount : 3;
        if (ci.minImageCount > limit ||
            (caps.maxImageCount && ci.minImageCount > caps.maxImageCount))
            return VK_ERROR_INITIALIZATION_FAILED;
        ci.imageFormat = Offscreen::format;
        ci.imageColorSpace = VK_COLOR_SPACE_SRGB_NONLINEAR_KHR;
        ci.imageExtent = {w, h};
        ci.imageArrayLayers = 1;
        ci.imageUsage = Offscreen::usage;
        ci.preTransform = VK_SURFACE_TRANSFORM_IDENTITY_BIT_KHR;
        ci.compositeAlpha = VK_COMPOSITE_ALPHA_OPAQUE_BIT_KHR;
        ci.presentMode = VK_PRESENT_MODE_FIFO_KHR;
        ci.clipped = VK_TRUE;
        ci.oldSwapchain = chain;
        if (chain && DeviceWaitIdle(d) != VK_SUCCESS)
        {
            keep = true;
            return VK_ERROR_DEVICE_LOST;
        }
        VkSwapchainKHR next{};
        WSI_CHECK(CreateSwapchainKHR(d, &ci, nullptr, &next));
        if (chain)
        {
            releaseChain();
            ++replaced;
        }
        chain = next;
        const uint32_t cell = FpsOverlay::scale(h);
        const uint32_t proof = FpsOverlay::maxColumns * FpsOverlay::maxRows * cell * cell * 4;
        render = Offscreen{base, types, 0, 3, w, h, panelOffset + proof};
        if (!render.load(get))
            return VK_ERROR_INITIALIZATION_FAILED;
        count = limit;
        WSI_CHECK(GetSwapchainImagesKHR(d, chain, &count, images));
        record(base.log, "swapchain generation=%u images=%u", replaced, count);
        if (count < ci.minImageCount || count > limit)
            return VK_ERROR_INITIALIZATION_FAILED;
        VkSemaphoreCreateInfo sem{};
        sem.sType = VK_STRUCTURE_TYPE_SEMAPHORE_CREATE_INFO;
        WSI_CHECK(CreateSemaphore(d, &sem, nullptr, &acquired));
        WSI_CHECK(render.readback(render.bytes));
        WSI_CHECK(createPanel());
        for (unsigned i = 0; i < count; ++i)
        {
            WSI_CHECK(CreateSemaphore(d, &sem, nullptr, &ready[i]));
            VkImageViewCreateInfo vi{};
            vi.sType = VK_STRUCTURE_TYPE_IMAGE_VIEW_CREATE_INFO;
            vi.image = images[i];
            vi.viewType = VK_IMAGE_VIEW_TYPE_2D;
            vi.format = Offscreen::format;
            vi.subresourceRange = {VK_IMAGE_ASPECT_COLOR_BIT, 0, 1, 0, 1};
            WSI_CHECK(render.CreateImageView(d, &vi, nullptr, &views[i]));
            if (!i)
            {
                render.view = views[i];
                auto rc = render.state();
                render.view = {};
                if (rc != VK_SUCCESS)
                    return rc;
                frames[0] = render.frame;
                render.frame = {};
            }
            else
            {
                VkFramebufferCreateInfo fb{};
                fb.sType = VK_STRUCTURE_TYPE_FRAMEBUFFER_CREATE_INFO;
                fb.renderPass = render.pass;
                fb.attachmentCount = 1;
                fb.pAttachments = &views[i];
                fb.width = w;
                fb.height = h;
                fb.layers = 1;
                WSI_CHECK(render.CreateFramebuffer(d, &fb, nullptr, &frames[i]));
            }
        }
        uint32_t *pixels = nullptr;
        return render.invoke(6, &pixels);
    }

    // Compatible with the scene's framebuffers. Keeps what the scene drew.
    VkResult createPanel()
    {
        VkAttachmentDescription attachment{};
        attachment.format = Offscreen::format;
        attachment.samples = VK_SAMPLE_COUNT_1_BIT;
        attachment.loadOp = VK_ATTACHMENT_LOAD_OP_LOAD;
        attachment.storeOp = VK_ATTACHMENT_STORE_OP_STORE;
        attachment.stencilLoadOp = VK_ATTACHMENT_LOAD_OP_DONT_CARE;
        attachment.stencilStoreOp = VK_ATTACHMENT_STORE_OP_DONT_CARE;
        attachment.initialLayout = VK_IMAGE_LAYOUT_COLOR_ATTACHMENT_OPTIMAL;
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
        return render.CreateRenderPass(base.device, &rp, nullptr, &panel);
    }

    VkRect2D panelArea() const
    {
        const uint32_t cell = FpsOverlay::scale(h);
        const int32_t origin = int32_t(FpsOverlay::margin * cell);
        return {{origin, origin}, {overlay.columns() * cell, overlay.rows() * cell}};
    }

    // White cells on black, drawn after the scene's last timestamp.
    void drawPanel(VkCommandBuffer cmd)
    {
        overlay.update(fps);
        VkImageMemoryBarrier barrier{};
        barrier.sType = VK_STRUCTURE_TYPE_IMAGE_MEMORY_BARRIER;
        barrier.image = images[index];
        barrier.srcQueueFamilyIndex = barrier.dstQueueFamilyIndex = VK_QUEUE_FAMILY_IGNORED;
        barrier.subresourceRange = {VK_IMAGE_ASPECT_COLOR_BIT, 0, 1, 0, 1};
        barrier.oldLayout = barrier.newLayout = VK_IMAGE_LAYOUT_COLOR_ATTACHMENT_OPTIMAL;
        barrier.srcAccessMask = VK_ACCESS_COLOR_ATTACHMENT_WRITE_BIT;
        barrier.dstAccessMask =
            VK_ACCESS_COLOR_ATTACHMENT_READ_BIT | VK_ACCESS_COLOR_ATTACHMENT_WRITE_BIT;
        render.t.CmdPipelineBarrier(cmd, VK_PIPELINE_STAGE_COLOR_ATTACHMENT_OUTPUT_BIT,
                                    VK_PIPELINE_STAGE_COLOR_ATTACHMENT_OUTPUT_BIT, 0, 0, nullptr,
                                    0, nullptr, 1, &barrier);
        VkRenderPassBeginInfo begin{};
        begin.sType = VK_STRUCTURE_TYPE_RENDER_PASS_BEGIN_INFO;
        begin.renderPass = panel;
        begin.framebuffer = frames[index];
        begin.renderArea.extent = {w, h};
        render.CmdBeginRenderPass(cmd, &begin, VK_SUBPASS_CONTENTS_INLINE);
        const VkRect2D area = panelArea();
        VkClearAttachment color{};
        color.aspectMask = VK_IMAGE_ASPECT_COLOR_BIT;
        color.clearValue.color.float32[3] = 1.f;
        const VkClearRect back{area, 0, 1};
        CmdClearAttachments(cmd, 1, &color, 1, &back);
        VkClearRect cells[FpsOverlay::maxRuns];
        uint32_t n = 0;
        const uint32_t cell = FpsOverlay::scale(h);
        overlay.runs([&](unsigned x, unsigned y, unsigned length) {
            cells[n++] = {{{area.offset.x + int32_t(x * cell), area.offset.y + int32_t(y * cell)},
                           {length * cell, cell}},
                          0,
                          1};
        });
        for (float &channel : color.clearValue.color.float32)
            channel = 1.f;
        CmdClearAttachments(cmd, 1, &color, n, cells);
        render.CmdEndRenderPass(cmd);
    }

    // Repeat the last frame outside the measured round and read its panel back.
    // ps5vk copies images on the CPU, which would lengthen a measured frame.
    // Follows ps5vk_present: 2 means that work or a semaphore may be pending.
    int provePanel(unsigned pass)
    {
        const auto acquired = invoke(Acquire, 599, 2000000000);
        if (acquired != VK_SUCCESS && acquired != VK_SUBOPTIMAL_KHR)
        {
            record(base.log, "overlay pass=%u acquire=%d", pass, int(acquired));
            return -1;
        }
        proving = true;
        auto rc = invoke(Record, 599, 0);
        proving = false;
        if (rc == VK_SUCCESS)
            rc = invoke(Submit, 599, 0);
        if (rc != VK_SUCCESS)
        {
            record(base.log, "overlay pass=%u submit=%d", pass, int(rc));
            return 2;
        }
        const auto presented = invoke(Present, 599, 0);
        rc = invoke(Wait, 599, 5000000000);
        if (rc != VK_SUCCESS || acquired != VK_SUCCESS || presented != VK_SUCCESS)
        {
            record(base.log, "overlay pass=%u acquire=%d present=%d wait=%d", pass, int(acquired),
                   int(presented), int(rc));
            return rc != VK_SUCCESS ? 2 : -1;
        }
        return checkPanel(pass) ? 0 : -1;
    }

    // Compare every pixel of the panel with the text of the last frame.
    bool checkPanel(unsigned pass) const
    {
        const uint32_t cell = FpsOverlay::scale(h);
        const VkRect2D area = panelArea();
        auto *p = static_cast<volatile uint32_t *>(render.pixels) + panelOffset / 4;
        for (uint32_t y = 0; y < area.extent.height; ++y)
            for (uint32_t x = 0; x < area.extent.width; ++x)
            {
                const uint32_t expected = overlay.lit(x / cell, y / cell) ? 0xffffffffu : 0xff000000u;
                const uint32_t observed = *p++;
                if (observed != expected)
                {
                    record(base.log, "overlay pass=%u x=%u y=%u expected=%08x observed=%08x match=0",
                           pass, x, y, expected, observed);
                    return false;
                }
            }
        record(base.log, "overlay pass=%u text=\"%s%s%s\" pixels=%u match=1", pass, overlay.line[0],
               overlay.lines > 1 ? "|" : "", overlay.lines > 1 ? overlay.line[1] : "",
               area.extent.width * area.extent.height);
        return true;
    }

    VkResult commands(uint32_t frame)
    {
        if (index >= count)
            return VK_ERROR_UNKNOWN;
        auto &t = render.t;
        WSI_CHECK(ResetCommandPool(t.device, t.pool, 0));
        uint64_t io[3]{};
        WSI_CHECK(t.invoke(BEGIN, 0, 0, io));
        VkClearValue clear{};
        VkRenderPassBeginInfo begin{};
        begin.sType = VK_STRUCTURE_TYPE_RENDER_PASS_BEGIN_INFO;
        begin.renderPass = render.pass;
        begin.framebuffer = frames[index];
        begin.renderArea.extent = {w, h};
        begin.clearValueCount = 1;
        begin.pClearValues = &clear;
#ifdef GRAPHICS_STRESS
        clock.begin(t.cmd);
#endif
        render.CmdBeginRenderPass(t.cmd, &begin, VK_SUBPASS_CONTENTS_INLINE);
        render.CmdBindPipeline(t.cmd, VK_PIPELINE_BIND_POINT_GRAPHICS, render.pipeline);
#ifdef GRAPHICS_STRESS
        const auto &l = graphics.load(frame);
        const uint32_t scene[]{frame + graphics.pass * 600, w, h, l.grid, l.loops, l.layers};
        CmdPushConstants(t.cmd, render.layout, VK_SHADER_STAGE_VERTEX_BIT | VK_SHADER_STAGE_FRAGMENT_BIT,
                         0, sizeof(scene), scene);
        const uint32_t vertices = 6 * l.grid * l.grid * l.layers / l.draws;
        for (unsigned draw = 0; draw < l.draws; ++draw)
            render.CmdDraw(t.cmd, vertices, 1, draw * vertices, 0);
#else
        const uint32_t scene[]{frame, w, h};
        CmdPushConstants(t.cmd, render.layout, VK_SHADER_STAGE_FRAGMENT_BIT, 0, sizeof(scene),
                         scene);
        render.CmdDraw(t.cmd, 3, 1, 0, 0);
#endif
        render.CmdEndRenderPass(t.cmd);
#ifdef GRAPHICS_STRESS
        clock.end(t.cmd);
#endif
        drawPanel(t.cmd);
        VkImageMemoryBarrier barrier{};
        barrier.sType = VK_STRUCTURE_TYPE_IMAGE_MEMORY_BARRIER;
        barrier.image = images[index];
        barrier.srcQueueFamilyIndex = barrier.dstQueueFamilyIndex = VK_QUEUE_FAMILY_IGNORED;
        barrier.subresourceRange = {VK_IMAGE_ASPECT_COLOR_BIT, 0, 1, 0, 1};
        barrier.oldLayout = VK_IMAGE_LAYOUT_COLOR_ATTACHMENT_OPTIMAL;
        barrier.newLayout = VK_IMAGE_LAYOUT_TRANSFER_SRC_OPTIMAL;
        barrier.srcAccessMask = VK_ACCESS_COLOR_ATTACHMENT_WRITE_BIT;
        barrier.dstAccessMask = VK_ACCESS_TRANSFER_READ_BIT;
        t.CmdPipelineBarrier(t.cmd, VK_PIPELINE_STAGE_COLOR_ATTACHMENT_OUTPUT_BIT,
                             VK_PIPELINE_STAGE_TRANSFER_BIT, 0, 0, nullptr, 0, nullptr, 1,
                             &barrier);
        VkBufferImageCopy regions[4]{};
        for (unsigned i = 0; i < 3; ++i)
        {
            regions[i].bufferOffset = i * 4;
            regions[i].imageSubresource = {VK_IMAGE_ASPECT_COLOR_BIT, 0, 0, 1};
            regions[i].imageExtent = {1, 1, 1};
        }
        regions[1].imageOffset = {int32_t(w / 2), int32_t(h / 2), 0};
        regions[2].imageOffset = {int32_t(w - 1), int32_t(h - 1), 0};
        const VkRect2D area = panelArea();
        regions[3].bufferOffset = panelOffset;
        regions[3].imageSubresource = {VK_IMAGE_ASPECT_COLOR_BIT, 0, 0, 1};
        regions[3].imageOffset = {area.offset.x, area.offset.y, 0};
        regions[3].imageExtent = {area.extent.width, area.extent.height, 1};
        render.CmdCopyImageToBuffer(t.cmd, barrier.image, barrier.newLayout, t.buffers[1],
                                    proving ? 4 : 3, regions);
        WSI_CHECK(t.invoke(HOST_BARRIER, 0, 0, io));
        barrier.oldLayout = barrier.newLayout;
        barrier.newLayout = VK_IMAGE_LAYOUT_PRESENT_SRC_KHR;
        barrier.srcAccessMask = VK_ACCESS_TRANSFER_READ_BIT;
        barrier.dstAccessMask = 0;
        t.CmdPipelineBarrier(t.cmd, VK_PIPELINE_STAGE_TRANSFER_BIT,
                             VK_PIPELINE_STAGE_BOTTOM_OF_PIPE_BIT, 0, 0, nullptr, 0, nullptr, 1,
                             &barrier);
        return t.invoke(END, 0, 0, io);
    }

    VkResult invoke(uint32_t op, uint32_t frame, uint64_t timeout)
    {
        auto &t = render.t;
        switch (op)
        {
        case Acquire:
            if (monotonic_ms() - start >= deadline)
                return VK_TIMEOUT;
            return AcquireNextImageKHR(t.device, chain, timeout, acquired, VK_NULL_HANDLE, &index);
        case Record:
            return commands(frame);
        case Submit:
        {
            const VkPipelineStageFlags stage = VK_PIPELINE_STAGE_ALL_COMMANDS_BIT;
            VkSubmitInfo info{};
            info.sType = VK_STRUCTURE_TYPE_SUBMIT_INFO;
            info.pWaitDstStageMask = &stage;
            info.waitSemaphoreCount = info.signalSemaphoreCount = info.commandBufferCount = 1;
            info.pWaitSemaphores = &acquired;
            info.pCommandBuffers = &t.cmd;
            info.pSignalSemaphores = &ready[index];
            WSI_CHECK(ResetFences(t.device, 1, &t.fence));
            return t.QueueSubmit(t.queue, 1, &info, t.fence);
        }
        case Present:
        {
            VkPresentInfoKHR info{};
            info.sType = VK_STRUCTURE_TYPE_PRESENT_INFO_KHR;
            info.waitSemaphoreCount = 1;
            info.pWaitSemaphores = &ready[index];
            info.swapchainCount = 1;
            info.pSwapchains = &chain;
            info.pImageIndices = &index;
            return QueuePresentKHR(t.queue, &info);
        }
        case Wait:
            return t.WaitForFences(t.device, 1, &t.fence, VK_TRUE, timeout);
        case Verify:
        {
#ifdef GRAPHICS_STRESS
            frame += graphics.pass * 600;
#endif
            const uint32_t expected[]{0xffff0000u,
                                      0xff0000ffu | ((frame & 255) << 16) | ((frame >> 8) << 8),
                                      0xff0000ffu};
            auto *p = static_cast<volatile uint32_t *>(render.pixels);
            for (unsigned i = 0; i < 3; ++i)
            {
                if (p[i] != expected[i])
                {
                    record(base.log, "frame=%u pixel=%u expected=%08x observed=%08x", frame, i,
                           expected[i], p[i]);
                    return VK_ERROR_UNKNOWN;
                }
            }
            ++verified;
            if (verified % 30 == 0 || verified == 1)
                record(base.log, "verified=%u elapsed_ms=%llu center=%08x", verified,
                       (unsigned long long)(monotonic_ms() - start), p[1]);
            return VK_SUCCESS;
        }
        case Replace:
            return create();
        default:
            return VK_ERROR_UNKNOWN;
        }
    }
};
#undef WSI_CHECK

inline int32_t frameStep(void *ctx, uint32_t op, uint32_t frame, uint64_t timeout) noexcept
{
    auto &p = *static_cast<Presentation *>(ctx);
#ifdef GRAPHICS_STRESS
    // Start before the log write. The GPU may already be running this frame.
    const auto before = GraphicsRun::now();
#endif
    if (frame == 0 || op == Replace)
        record(p.base.log, "begin frame=%u op=%u", frame, op);
    auto rc = p.invoke(op, frame, timeout);
    if (op == Present && rc == VK_SUCCESS)
        p.fps.present(monotonic_ns());
#ifdef GRAPHICS_STRESS
    const auto after = GraphicsRun::now();
    if (op >= Acquire && op <= Verify)
        p.graphics.times[op] = after - before;
    if (op == Verify && rc == VK_SUCCESS)
    {
        uint64_t gpu = 0;
        rc = p.clock.read(p.base.device, gpu);
        if (rc == VK_SUCCESS)
        {
            p.graphics.sample(p.base.log, frame, gpu);
            p.fps.gpu(gpu);
        }
        if (!before || after < before)
            return -1;
    }
    if (op == Replace)
        record(p.base.log, "gfx-replace pass=%u ns=%llu", p.graphics.pass,
               (unsigned long long)(after - before));
#endif
    if (rc != VK_SUCCESS || op == Verify || op == Replace)
        record(p.base.log, "frame=%u op=%u image=%u result=%d", frame, op, p.index, int(rc));
    return int32_t(rc);
}

inline int32_t present(PFN_vkGetInstanceProcAddr lookup, VkInstance instance, VkPhysicalDevice gpu,
                       PFN_vkGetDeviceProcAddr get, Transfer &base, uint32_t types)
{
    Presentation p{base, types, instance, gpu, get};
    record(base.log, "%s build=%s frames=600 replace=300 acquire_ms=2000 fence_ms=5000",
           PRESENT_TITLE, FILL_REV);
    auto result = p.discover(lookup);
#ifdef GRAPHICS_STRESS
    if (result == VK_SUCCESS)
        result = p.clock.create(lookup, instance, gpu, get, base.device, base.family, base.log);
#endif
    if (result == VK_SUCCESS)
        result = p.create();
    record(base.log, "presentation setup=%d", int(result));
    unsigned passes = 1;
#ifdef GRAPHICS_STRESS
    passes = GraphicsRun::passes;
    record(base.log, "graphics passes=%u width=%u height=%u clock=ns", passes, p.w, p.h);
#endif
    int rc = result == VK_SUCCESS ? 0 : -1;
    for (unsigned pass = 0; !rc && pass < passes; ++pass)
    {
#ifdef GRAPHICS_STRESS
        p.graphics.pass = pass;
#endif
        p.fps.restart();
        p.start = monotonic_ms();
        rc = p.start ? ps5vk_present(&p, frameStep) : -1;
        const auto elapsed = monotonic_ms() - p.start;
        if (p.fps.valid())
            record(base.log, "fps pass=%u frames=%u average=%.3f worst=%.3f", pass, p.fps.frames(),
                   p.fps.average(), p.fps.worst());
        else
            record(base.log, "fps pass=%u unavailable", pass);
        record(base.log, "presentation verified=%u samples=%u replacements=%u elapsed_ms=%llu rc=%d",
               p.verified, p.verified * 3, p.replaced, (unsigned long long)elapsed, rc);
        if (!rc && (elapsed > Presentation::deadline || p.verified != (pass + 1) * 600 ||
                    p.replaced != pass + 1))
            rc = -1;
#ifndef HOST_PRESENT
        if (!rc && elapsed < 8000)
            rc = -1;
#endif
        if (!rc)
            rc = p.fps.valid() ? p.provePanel(pass) : -1;
    }
    if (rc == 2 || p.keep || (p.chain && p.DeviceWaitIdle(base.device) != VK_SUCCESS))
        return 2;
    p.releaseChain();
#ifdef GRAPHICS_STRESS
    p.clock.release(base.device);
#endif
    if (p.surface)
        p.DestroySurfaceKHR(instance, p.surface, nullptr);
    record(base.log, "presentation cleanup complete");
    return rc;
}
