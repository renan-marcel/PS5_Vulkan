// Copyright (C) 2026 Mihawk-99
// SPDX-License-Identifier: GPL-3.0-or-later
//! Owned Vulkan objects for one thread and one graphics queue. Only a [`Pen`]
//! can go to another thread.
//!
//! - Every object keeps its parents alive and releases itself.
//! - Swapchain images are borrowed. The swapchain owns them.
//! - Submitting a [`Frame`] gives up the frame until the GPU is done.
//! - If completion is unknown, nothing is released until the process ends.
//!   [`Instance::retained`] reports it.
//!
//! The layer covers object lifetimes. Image layouts, barriers and draw
//! parameters stay with the caller, so recording commands is `unsafe`. Commands
//! that the layer does not wrap go through [`Recording::raw`], and
//! [`Recording::keep`] keeps their objects alive.
#![no_std]

extern crate alloc;

mod acceleration;
mod cache;
mod device;
mod error;
mod frame;
mod instance;
mod pipeline;
mod resource;
mod sheet;
mod surface;
mod tracing;

pub use acceleration::{AccelerationStructure, BuildSizes, DynamicStructure, Rebuild};
pub use ash::{self, vk};
pub use cache::PipelineCache;
pub use device::{Device, Memory};
pub use error::{Error, Result};
pub use frame::{Acquired, Failed, Frame, ImageUse, Pending, Recorded, Recording};
pub use instance::{DisplayMode, Instance, Output, PhysicalDevice};
pub use pipeline::{
    Contents, Counters, Framebuffer, ImageView, Pipeline, PipelineInfo, RenderPass, Stage,
    Timestamps,
};
pub use resource::{
    Binding, Block, Buffer, DescriptorLayout, DescriptorSet, DescriptorSets, Find, Held, Image,
    ImageInfo, ImagePart, Needs, Object, PipelineLayout, Place, Role, Sampler, Slot, level_extent,
    levels,
};
pub use sheet::{Pen, Sheet};
pub use surface::{Surface, Swapchain, SwapchainImage, SwapchainInfo};
pub use tracing::{Hit, RayGroups, RayLimits, RayPipeline, RayTable};

/// Functions looked up before any object is created. A missing one is reported
/// as [`Error::MissingFunction`] instead of a panic at the first call.
pub mod required {
    use core::ffi::CStr;

    /// Core instance functions.
    pub const INSTANCE: &[&CStr] = &[
        c"vkDestroyInstance",
        c"vkEnumeratePhysicalDevices",
        c"vkGetPhysicalDeviceProperties",
        c"vkGetPhysicalDeviceProperties2",
        c"vkGetPhysicalDeviceFeatures2",
        c"vkGetPhysicalDeviceFormatProperties",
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
        c"vkGetBufferMemoryRequirements2",
        c"vkAllocateMemory",
        c"vkFreeMemory",
        c"vkBindBufferMemory",
        c"vkMapMemory",
        c"vkUnmapMemory",
        c"vkCreateImage",
        c"vkDestroyImage",
        c"vkGetImageMemoryRequirements2",
        c"vkBindImageMemory",
        c"vkCreateSampler",
        c"vkDestroySampler",
        c"vkCreateDescriptorSetLayout",
        c"vkDestroyDescriptorSetLayout",
        c"vkCreateDescriptorPool",
        c"vkDestroyDescriptorPool",
        c"vkAllocateDescriptorSets",
        c"vkUpdateDescriptorSets",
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
        c"vkCreatePipelineCache",
        c"vkDestroyPipelineCache",
        c"vkGetPipelineCacheData",
        c"vkCreateGraphicsPipelines",
        c"vkCreateComputePipelines",
        c"vkDestroyPipeline",
        c"vkCreateQueryPool",
        c"vkDestroyQueryPool",
        c"vkGetQueryPoolResults",
        c"vkCmdResetQueryPool",
        c"vkCmdWriteTimestamp",
        c"vkCmdBeginQuery",
        c"vkCmdEndQuery",
        c"vkCmdExecuteCommands",
        c"vkCmdBeginRenderPass",
        c"vkCmdEndRenderPass",
        c"vkCmdBindPipeline",
        c"vkCmdPushConstants",
        c"vkCmdDraw",
        c"vkCmdClearAttachments",
        c"vkCmdPipelineBarrier",
        c"vkCmdCopyImageToBuffer",
    ];
    /// For addresses of buffers.
    pub const ADDRESSES: &[&CStr] = &[c"vkGetBufferDeviceAddress"];
    /// Added by `VK_KHR_ray_tracing_pipeline`.
    pub const TRACING: &[&CStr] = &[
        c"vkCreateRayTracingPipelinesKHR",
        c"vkGetRayTracingShaderGroupHandlesKHR",
        c"vkCmdTraceRaysKHR",
    ];
    /// Added by `VK_KHR_acceleration_structure`.
    pub const ACCELERATION: &[&CStr] = &[
        c"vkCreateAccelerationStructureKHR",
        c"vkDestroyAccelerationStructureKHR",
        c"vkGetAccelerationStructureBuildSizesKHR",
        c"vkGetAccelerationStructureDeviceAddressKHR",
        c"vkCmdBuildAccelerationStructuresKHR",
    ];
}
