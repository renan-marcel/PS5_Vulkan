// Copyright (C) 2026 Mihawk-99
// SPDX-License-Identifier: GPL-3.0-or-later
use crate::{Device, Error, Result, device::DeviceInner, error::Named};
use alloc::rc::Rc;
use ash::vk;

pub(crate) struct SheetInner {
    pool: vk::CommandPool,
    pub commands: vk::CommandBuffer,
    pub device: Rc<DeviceInner>,
}

impl Drop for SheetInner {
    fn drop(&mut self) {
        self.device
            .release(|raw| unsafe { raw.destroy_command_pool(self.pool, None) });
    }
}

/// Draw commands that another thread can record, in a pool of their own.
/// [`Recording::play`](crate::Recording::play) puts them in a frame.
pub struct Sheet(pub(crate) Rc<SheetInner>);

impl Sheet {
    /// Create an empty sheet.
    pub fn new(device: &Device) -> Result<Self> {
        let api = &device.0.raw;
        let info = vk::CommandPoolCreateInfo::default().queue_family_index(device.0.family);
        let pool = unsafe { api.create_command_pool(&info, None) }.named("vkCreateCommandPool")?;
        // From here on the pool is released with it.
        let mut inner = SheetInner {
            pool,
            commands: vk::CommandBuffer::null(),
            device: device.0.clone(),
        };
        let info = vk::CommandBufferAllocateInfo::default()
            .command_pool(pool)
            .level(vk::CommandBufferLevel::SECONDARY)
            .command_buffer_count(1);
        inner.commands =
            unsafe { api.allocate_command_buffers(&info) }.named("vkAllocateCommandBuffers")?[0];
        Ok(Self(Rc::new(inner)))
    }

    /// The Vulkan handle, for commands of [`Device::run`]. It lives as long as
    /// the sheet.
    pub fn raw(&self) -> vk::CommandBuffer {
        self.0.commands
    }

    /// Take the pen to write the sheet again. Fails while a frame that plays it
    /// is not known to be finished.
    pub fn pen(&mut self) -> Result<Pen> {
        let Some(inner) = Rc::get_mut(&mut self.0) else {
            return Err(Error::Unsupported("writing a sheet that a frame uses"));
        };
        Ok(Pen {
            api: inner.device.raw.clone(),
            pool: inner.pool,
            commands: inner.commands,
        })
    }
}

/// Writes a [`Sheet`]. It can move to another thread, and does not keep the
/// sheet alive.
pub struct Pen {
    api: ash::Device,
    pool: vk::CommandPool,
    commands: vk::CommandBuffer,
}

impl Pen {
    /// Empty the sheet and start to write draws for a pass with these
    /// attachments.
    ///
    /// # Safety
    /// The sheet must be alive and be played by no frame, and nothing else may
    /// use it until [`Pen::finish`] returns.
    pub unsafe fn begin(
        &self,
        colors: &[vk::Format],
        depth: vk::Format,
        samples: vk::SampleCountFlags,
    ) -> Result<()> {
        let mut pass = vk::CommandBufferInheritanceRenderingInfo::default()
            .color_attachment_formats(colors)
            .depth_attachment_format(depth)
            .rasterization_samples(samples);
        let inherited = vk::CommandBufferInheritanceInfo::default().push_next(&mut pass);
        let info = vk::CommandBufferBeginInfo::default()
            .flags(
                vk::CommandBufferUsageFlags::ONE_TIME_SUBMIT
                    | vk::CommandBufferUsageFlags::RENDER_PASS_CONTINUE,
            )
            .inheritance_info(&inherited);
        let flags = vk::CommandPoolResetFlags::empty();
        unsafe { self.api.reset_command_pool(self.pool, flags) }.named("vkResetCommandPool")?;
        unsafe { self.api.begin_command_buffer(self.commands, &info) }.named("vkBeginCommandBuffer")
    }

    /// Vulkan's own functions and the open command buffer. What the commands
    /// use must outlive the frame that plays them.
    pub fn raw(&self) -> (&ash::Device, vk::CommandBuffer) {
        (&self.api, self.commands)
    }

    /// Stop writing.
    ///
    /// # Safety
    /// After [`Pen::begin`], with the sheet still alive.
    pub unsafe fn finish(&self) -> Result<()> {
        unsafe { self.api.end_command_buffer(self.commands) }.named("vkEndCommandBuffer")
    }
}
