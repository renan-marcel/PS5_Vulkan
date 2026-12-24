// Copyright (C) 2026 Mihawk-99
// SPDX-License-Identifier: GPL-3.0-or-later
//! Owned Vulkan objects for one thread and one graphics queue.
//!
//! - Every object keeps its parents alive and releases itself.
//! - Swapchain images are borrowed. The swapchain owns them.
//! - Submitting a [`Frame`] gives up the frame until the GPU is done.
//! - If completion is unknown, nothing is released until the process ends.
//!   [`Instance::retained`] reports it.
//!
//! The layer covers object lifetimes. Image layouts, barriers and draw
//! parameters stay with the caller, so recording commands is `unsafe`.
#![no_std]

extern crate alloc;

mod device;
mod error;
mod frame;
mod instance;
mod pipeline;
mod surface;

pub use ash::vk;
pub use device::Device;
pub use error::{Error, Result};
pub use frame::{Acquired, Failed, Frame, ImageUse, Pending, Recorded, Recording};
pub use instance::{DisplayMode, Instance, Output, PhysicalDevice};
pub use pipeline::{
    Contents, Framebuffer, ImageView, Pipeline, PipelineInfo, RenderPass, Timestamps,
};
pub use surface::{Surface, Swapchain, SwapchainImage, SwapchainInfo};

/// Functions looked up before any object is created. A missing one is reported
/// as [`Error::MissingFunction`] instead of a panic at the first call.
pub mod required {
    use core::ffi::CStr;

    /// Core instance functions.
    pub const INSTANCE: &[&CStr] = &[
        c"vkDestroyInstance",
        c"vkEnumeratePhysicalDevices",
        c"vkGetPhysicalDeviceProperties",
        c"vkGetPhysicalDeviceQueueFamilyProperties",
        c"vkGetPhysicalDeviceMemoryProperties",
        c"vkEnumerateDeviceExtensionProperties",
        c"vkCreateDevice",
        c"vkGetDeviceProcAddr",
        c"vkDestroySurfaceKHR",
        c"vkGetPhysicalDeviceSurfaceSupportKHR",
        c"vkGetPhysicalDeviceSurfaceCapabilitiesKHR",
        c"vkGetPhysicalDeviceSurfaceFormatsKHR",
        c"vkGetPhysicalDeviceSurfacePresentModesKHR",
    ];
    /// Added by [`Output::Display`](crate::Output::Display).
    pub const DISPLAY: &[&CStr] = &[
        c"vkGetPhysicalDeviceDisplayPropertiesKHR",
        c"vkGetDisplayModePropertiesKHR",
        c"vkCreateDisplayPlaneSurfaceKHR",
    ];
    /// Added by [`Output::Headless`](crate::Output::Headless).
    pub const HEADLESS: &[&CStr] = &[c"vkCreateHeadlessSurfaceEXT"];
    /// Device functions.
    pub const DEVICE: &[&CStr] = &[
        c"vkDestroyDevice",
        c"vkGetDeviceQueue",
        c"vkDeviceWaitIdle",
        c"vkCreateSwapchainKHR",
        c"vkDestroySwapchainKHR",
        c"vkGetSwapchainImagesKHR",
        c"vkAcquireNextImageKHR",
        c"vkQueuePresentKHR",
        c"vkCreateSemaphore",
        c"vkDestroySemaphore",
        c"vkCreateFence",
        c"vkDestroyFence",
        c"vkResetFences",
        c"vkWaitForFences",
        c"vkGetFenceStatus",
        c"vkCreateCommandPool",
        c"vkDestroyCommandPool",
        c"vkResetCommandPool",
        c"vkAllocateCommandBuffers",
        c"vkBeginCommandBuffer",
        c"vkEndCommandBuffer",
        c"vkQueueSubmit",
        c"vkCreateBuffer",
        c"vkDestroyBuffer",
        c"vkGetBufferMemoryRequirements",
        c"vkAllocateMemory",
        c"vkFreeMemory",
        c"vkBindBufferMemory",
        c"vkMapMemory",
        c"vkUnmapMemory",
        c"vkCreateImageView",
        c"vkDestroyImageView",
        c"vkCreateRenderPass",
        c"vkDestroyRenderPass",
        c"vkCreateFramebuffer",
        c"vkDestroyFramebuffer",
        c"vkCreateShaderModule",
        c"vkDestroyShaderModule",
        c"vkCreatePipelineLayout",
        c"vkDestroyPipelineLayout",
        c"vkCreateGraphicsPipelines",
        c"vkDestroyPipeline",
        c"vkCreateQueryPool",
        c"vkDestroyQueryPool",
        c"vkGetQueryPoolResults",
        c"vkCmdResetQueryPool",
        c"vkCmdWriteTimestamp",
        c"vkCmdBeginRenderPass",
        c"vkCmdEndRenderPass",
        c"vkCmdBindPipeline",
        c"vkCmdPushConstants",
        c"vkCmdDraw",
        c"vkCmdClearAttachments",
        c"vkCmdPipelineBarrier",
        c"vkCmdCopyImageToBuffer",
    ];
}
