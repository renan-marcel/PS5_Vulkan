// Copyright (C) 2026 Mihawk-99
// SPDX-License-Identifier: GPL-3.0-or-later
use crate::{
    Device, Error, Framebuffer, Held, Object, Pipeline, RenderPass, Result, Sheet, Swapchain,
    Timestamps,
    device::{DeviceInner, same},
    error::Named,
    pipeline::TimestampsInner,
    surface::SwapchainInner,
};
use alloc::{boxed::Box, rc::Rc, vec::Vec};
use ash::vk;

/// Anything the recorded commands use.
pub(crate) trait Keep {}
impl<T> Keep for T {}

#[derive(Clone, Copy, PartialEq, Eq)]
enum State {
    /// The GPU does not use anything of the frame.
    Idle,
    /// The driver will signal the semaphore, and no submission waits for it.
    Acquired,
    /// Submitted, and not known to be finished.
    Pending,
}

struct Inner {
    device: Rc<DeviceInner>,
    pool: vk::CommandPool,
    commands: vk::CommandBuffer,
    fence: vk::Fence,
    acquired: vk::Semaphore,
    buffer: vk::Buffer,
    memory: vk::DeviceMemory,
    /// Size of the memory.
    bytes: u64,
    pixels: *const u32,
    words: usize,
    state: State,
    chain: Option<Rc<SwapchainInner>>,
    index: u32,
    suboptimal: bool,
    presented: bool,
    /// The clock of the current or last run.
    clock: Option<Rc<TimestampsInner>>,
    /// Points of the clock that the run has passed.
    points: u32,
    keep: Vec<Rc<dyn Keep>>,
}

impl Drop for Inner {
    fn drop(&mut self) {
        let raw = &self.device.raw;
        let done = match self.state {
            State::Idle => true,
            State::Acquired => false,
            // Ask once and never block.
            State::Pending => Ok(true) == unsafe { raw.get_fence_status(self.fence) },
        };
        if !done {
            self.device.instance().retain();
        }
        self.device.release(|raw| unsafe {
            if !self.pixels.is_null() {
                raw.unmap_memory(self.memory);
            }
            if self.fence != vk::Fence::null() {
                raw.destroy_fence(self.fence, None);
            }
            if self.pool != vk::CommandPool::null() {
                raw.destroy_command_pool(self.pool, None);
            }
            if self.acquired != vk::Semaphore::null() {
                raw.destroy_semaphore(self.acquired, None);
            }
            if self.buffer != vk::Buffer::null() {
                raw.destroy_buffer(self.buffer, None);
            }
            if self.memory != vk::DeviceMemory::null() {
                self.device.free(self.memory, self.bytes);
            }
        });
        // The kept objects go next. They check the same flag.
    }
}

/// A step that failed and gives the frame back.
pub struct Failed<T> {
    /// The frame, still in its previous state.
    pub frame: T,
    /// What went wrong.
    pub error: Error,
}

impl<T> From<Failed<T>> for Error {
    fn from(failed: Failed<T>) -> Self {
        failed.error
    }
}

/// Commands, synchronization and read-back memory of one frame, at rest.
///
/// ```text
/// Frame -acquire-> Acquired -begin-> Recording -finish-> Recorded -submit-> Pending -wait-> Frame
/// ```
///
/// Dropping an [`Acquired`], [`Recording`] or [`Recorded`] frame, or a
/// [`Pending`] one that the GPU has not finished, retains every object of the
/// instance.
pub struct Frame(Box<Inner>);

/// A frame with an image to draw on.
#[must_use = "dropping an acquired frame retains every object"]
pub struct Acquired(Box<Inner>);

/// A frame that accepts commands.
#[must_use = "dropping an acquired frame retains every object"]
pub struct Recording(Box<Inner>);

/// A frame ready to be submitted.
#[must_use = "dropping an acquired frame retains every object"]
pub struct Recorded(Box<Inner>);

/// A frame owned by the GPU. Its memory cannot be read:
///
/// ```
/// fn read(frame: &ps5_vulkan::Frame) -> &[u32] {
///     frame.readback()
/// }
/// ```
/// ```compile_fail,E0599
/// fn read(frame: &ps5_vulkan::Pending) -> &[u32] {
///     frame.readback()
/// }
/// ```
///
/// A submitted frame cannot be recorded or submitted again:
///
/// ```compile_fail,E0382
/// fn twice(frame: ps5_vulkan::Recorded) {
///     let _first = frame.submit();
///     let _second = frame.submit();
/// }
/// ```
#[must_use = "wait for the frame to get it back"]
pub struct Pending(Box<Inner>);

impl Frame {
    /// Create a frame with room to read back `words` 32-bit words.
    pub fn new(device: &Device, words: usize) -> Result<Self> {
        if words == 0 {
            return Err(Error::Unsupported("empty read-back memory"));
        }
        let api = &device.0.raw;
        // Owned from the start, so an error below releases what exists.
        let mut inner = Box::new(Inner {
            device: device.0.clone(),
            pool: vk::CommandPool::null(),
            commands: vk::CommandBuffer::null(),
            fence: vk::Fence::null(),
            acquired: vk::Semaphore::null(),
            buffer: vk::Buffer::null(),
            memory: vk::DeviceMemory::null(),
            pixels: core::ptr::null(),
            words,
            state: State::Idle,
            chain: None,
            index: 0,
            suboptimal: false,
            presented: false,
            clock: None,
            points: 0,
            bytes: 0,
            keep: Vec::with_capacity(16),
        });
        let size = words as u64 * 4;
        let info = vk::BufferCreateInfo::default()
            .size(size)
            .usage(vk::BufferUsageFlags::TRANSFER_DST);
        inner.buffer = unsafe { api.create_buffer(&info, None) }.named("vkCreateBuffer")?;
        let needs = unsafe { api.get_buffer_memory_requirements(inner.buffer) };
        let types = needs.memory_type_bits & device.0.host_types;
        if types == 0 || needs.size < size {
            return Err(Error::Unsupported("read-back memory"));
        }
        let info = vk::MemoryAllocateInfo::default()
            .allocation_size(needs.size)
            .memory_type_index(types.trailing_zeros());
        inner.memory = unsafe { api.allocate_memory(&info, None) }.named("vkAllocateMemory")?;
        inner.bytes = needs.size;
        inner.device.took(needs.size);
        unsafe { api.bind_buffer_memory(inner.buffer, inner.memory, 0) }
            .named("vkBindBufferMemory")?;
        let flags = vk::MemoryMapFlags::empty();
        let pixels =
            unsafe { api.map_memory(inner.memory, 0, size, flags) }.named("vkMapMemory")?;
        inner.pixels = pixels.cast();
        if inner.pixels.is_null() || !inner.pixels.is_aligned() {
            return Err(Error::Unsupported("read-back mapping"));
        }
        let info = vk::CommandPoolCreateInfo::default().queue_family_index(device.0.family);
        inner.pool =
            unsafe { api.create_command_pool(&info, None) }.named("vkCreateCommandPool")?;
        let info = vk::CommandBufferAllocateInfo::default()
            .command_pool(inner.pool)
            .command_buffer_count(1);
        inner.commands =
            unsafe { api.allocate_command_buffers(&info) }.named("vkAllocateCommandBuffers")?[0];
        let info = vk::FenceCreateInfo::default();
        inner.fence = unsafe { api.create_fence(&info, None) }.named("vkCreateFence")?;
        let info = vk::SemaphoreCreateInfo::default();
        inner.acquired = unsafe { api.create_semaphore(&info, None) }.named("vkCreateSemaphore")?;
        Ok(Self(inner))
    }

    /// Points of this clock that the last run passed.
    pub(crate) fn timed_by(&self, clock: &Rc<TimestampsInner>) -> u32 {
        match &self.0.clock {
            Some(used) if Rc::ptr_eq(used, clock) => self.0.points,
            _ => 0,
        }
    }

    /// What the last completed frame copied.
    pub fn readback(&self) -> &[u32] {
        // Mapped, coherent and aligned for `words`. Only a frame at rest gets
        // here, so the GPU does not write to it during the borrow.
        unsafe { core::slice::from_raw_parts(self.0.pixels, self.0.words) }
    }

    /// Wait up to `timeout` nanoseconds for the next image.
    pub fn acquire(
        mut self,
        chain: &Swapchain,
        timeout: u64,
    ) -> core::result::Result<Acquired, Failed<Self>> {
        let inner = &mut self.0;
        let result = same(&inner.device, &chain.0.device).and_then(|()| {
            unsafe {
                inner.device.swapchain.acquire_next_image(
                    chain.0.raw,
                    timeout,
                    inner.acquired,
                    vk::Fence::null(),
                )
            }
            .named("vkAcquireNextImageKHR")
        });
        match result {
            Ok((index, suboptimal)) => {
                inner.state = State::Acquired;
                inner.chain = Some(chain.0.clone());
                inner.index = index;
                inner.suboptimal = suboptimal;
                inner.presented = false;
                inner.clock = None;
                Ok(Acquired(self.0))
            }
            Err(error) => Err(Failed { frame: self, error }),
        }
    }
}

impl Acquired {
    /// Index of the image in the swapchain.
    pub fn index(&self) -> usize {
        self.0.index as usize
    }

    /// The image can be shown, but the swapchain should be recreated.
    pub fn suboptimal(&self) -> bool {
        self.0.suboptimal
    }

    /// Start recording commands.
    pub fn begin(self) -> Result<Recording> {
        let inner = self.0;
        if inner.index() >= inner.images().len() {
            return Err(Error::Unsupported("swapchain image index"));
        }
        let api = &inner.device.raw;
        let info = vk::CommandBufferBeginInfo::default()
            .flags(vk::CommandBufferUsageFlags::ONE_TIME_SUBMIT);
        unsafe { api.reset_command_pool(inner.pool, vk::CommandPoolResetFlags::empty()) }
            .named("vkResetCommandPool")?;
        unsafe { api.begin_command_buffer(inner.commands, &info) }.named("vkBeginCommandBuffer")?;
        Ok(Recording(inner))
    }
}

impl Inner {
    fn index(&self) -> usize {
        self.index as usize
    }

    fn images(&self) -> &[vk::Image] {
        self.chain.as_ref().map_or(&[], |chain| &chain.images)
    }
}

/// How commands use the frame's image.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ImageUse {
    /// Nothing yet. The contents are lost. Only as a source.
    Discard,
    /// Drawing.
    Color,
    /// Reading with a copy.
    CopySource,
    /// Showing. Only as a destination.
    Present,
}

impl ImageUse {
    fn layout(self) -> vk::ImageLayout {
        match self {
            Self::Discard => vk::ImageLayout::UNDEFINED,
            Self::Color => vk::ImageLayout::COLOR_ATTACHMENT_OPTIMAL,
            Self::CopySource => vk::ImageLayout::TRANSFER_SRC_OPTIMAL,
            Self::Present => vk::ImageLayout::PRESENT_SRC_KHR,
        }
    }

    fn stage(self) -> vk::PipelineStageFlags {
        match self {
            Self::Discard | Self::Color => vk::PipelineStageFlags::COLOR_ATTACHMENT_OUTPUT,
            Self::CopySource => vk::PipelineStageFlags::TRANSFER,
            Self::Present => vk::PipelineStageFlags::BOTTOM_OF_PIPE,
        }
    }

    fn access(self) -> vk::AccessFlags {
        match self {
            Self::Color => {
                vk::AccessFlags::COLOR_ATTACHMENT_READ | vk::AccessFlags::COLOR_ATTACHMENT_WRITE
            }
            Self::CopySource => vk::AccessFlags::TRANSFER_READ,
            Self::Discard | Self::Present => vk::AccessFlags::empty(),
        }
    }
}

/// Every method requires that the commands recorded so far, together with the
/// new one, follow Vulkan's valid usage rules. Objects are kept alive until
/// the GPU finishes the frame.
impl Recording {
    fn api(&self) -> (&ash::Device, vk::CommandBuffer) {
        (&self.0.device.raw, self.0.commands)
    }

    /// Vulkan's own functions and the open command buffer. Every object that
    /// the commands use must be passed to [`keep`](Self::keep) or outlive the
    /// frame.
    pub fn raw(&self) -> (&ash::Device, vk::CommandBuffer) {
        self.api()
    }

    /// Keep an object alive until the GPU finishes the frame.
    pub fn keep(&mut self, object: &impl Object) {
        self.0.keep.push(object.hold().0);
    }

    pub(crate) fn hold(&mut self, held: Held) {
        self.0.keep.push(held.0);
    }

    pub(crate) fn device(&self) -> &Rc<DeviceInner> {
        &self.0.device
    }

    /// Start the measurement and time the point before the next commands.
    ///
    /// # Safety
    /// Outside a render pass, with `timestamps` of the same device, once per frame.
    pub unsafe fn start_clock(&mut self, timestamps: &Timestamps) {
        self.0.clock = Some(timestamps.0.clone());
        self.0.points = 1;
        let (api, commands) = self.api();
        unsafe {
            api.cmd_reset_query_pool(commands, timestamps.0.raw, 0, timestamps.0.points);
            let stage = vk::PipelineStageFlags::TOP_OF_PIPE;
            api.cmd_write_timestamp(commands, stage, timestamps.0.raw, 0);
        }
    }

    /// Time the end of all previous commands, as the next point of the clock
    /// that runs. Returns false without a clock or if it has no more points.
    ///
    /// # Safety
    /// Outside a render pass that repeats its commands for several views.
    pub unsafe fn mark(&mut self) -> bool {
        let point = self.0.points;
        let Some(clock) = self.0.clock.as_ref().filter(|c| point < c.points) else {
            return false;
        };
        let (api, commands) = (&self.0.device.raw, self.0.commands);
        let stage = vk::PipelineStageFlags::BOTTOM_OF_PIPE;
        unsafe { api.cmd_write_timestamp(commands, stage, clock.raw, point) };
        self.0.points += 1;
        true
    }

    /// Time the end of all previous commands, as the last point.
    ///
    /// # Safety
    /// After [`start_clock`](Self::start_clock) with the same object, once per
    /// frame, and as for [`mark`](Self::mark).
    pub unsafe fn stop_clock(&mut self, _: &Timestamps) {
        unsafe { self.mark() };
    }

    /// Begin a render pass over the whole framebuffer. [`Contents::Clear`]
    /// clears to transparent black.
    ///
    /// [`Contents::Clear`]: crate::Contents::Clear
    ///
    /// # Safety
    /// Outside a render pass. `target` must hold this frame's image, in the
    /// layout that `pass` expects, and both must have the same format.
    pub unsafe fn begin_render_pass(&mut self, pass: &RenderPass, target: &Framebuffer) {
        self.0.keep.push(pass.0.clone());
        self.0.keep.push(target.0.clone());
        let clear = [vk::ClearValue::default()];
        let info = vk::RenderPassBeginInfo::default()
            .render_pass(pass.0.raw)
            .framebuffer(target.0.raw)
            .render_area(target.0.extent.into())
            .clear_values(&clear);
        let (api, commands) = self.api();
        unsafe { api.cmd_begin_render_pass(commands, &info, vk::SubpassContents::INLINE) };
    }

    /// End the render pass.
    ///
    /// # Safety
    /// Inside a render pass.
    pub unsafe fn end_render_pass(&mut self) {
        let (api, commands) = self.api();
        unsafe { api.cmd_end_render_pass(commands) };
    }

    /// Select a pipeline and set all of its push constants.
    ///
    /// # Safety
    /// A graphics pipeline needs a compatible render pass around it, and a
    /// compute pipeline is dispatched outside of one. `constants` must have
    /// exactly the size given when the pipeline was created.
    pub unsafe fn bind_pipeline(&mut self, pipeline: &Pipeline, constants: &[u32]) {
        self.0.keep.push(pipeline.0.clone());
        let (api, commands) = self.api();
        unsafe { api.cmd_bind_pipeline(commands, pipeline.0.point, pipeline.0.raw) };
        if !constants.is_empty() {
            // Words without padding are plain bytes.
            let bytes = unsafe {
                core::slice::from_raw_parts(constants.as_ptr().cast(), size_of_val(constants))
            };
            let (layout, stages) = (pipeline.0.layout.raw, pipeline.0.push_stages);
            unsafe { api.cmd_push_constants(commands, layout, stages, 0, bytes) };
        }
    }

    /// Draw one instance.
    ///
    /// # Safety
    /// Inside a render pass, with a pipeline selected.
    pub unsafe fn draw(&mut self, vertices: u32, first: u32) {
        let (api, commands) = self.api();
        unsafe { api.cmd_draw(commands, vertices, 1, first, 0) };
    }

    /// Put the draws of these sheets here, in this order, and keep the sheets.
    ///
    /// # Safety
    /// Inside a pass that was begun for secondary command buffers, with the
    /// attachments that the sheets were written for. All of them must be
    /// finished, each may be there once, and everything that they use must
    /// outlive the frame.
    pub unsafe fn play(&mut self, sheets: &[Sheet]) -> Result<()> {
        if sheets.is_empty() {
            return Ok(());
        }
        let mut list = Vec::with_capacity(sheets.len());
        for sheet in sheets {
            same(&self.0.device, &sheet.0.device)?;
            list.push(sheet.0.commands);
            self.0.keep.push(sheet.0.clone());
        }
        let (api, commands) = self.api();
        unsafe { api.cmd_execute_commands(commands, &list) };
        Ok(())
    }

    /// Fill rectangles with a color.
    ///
    /// # Safety
    /// Inside a render pass. The rectangles must be inside its area and `rects`
    /// must not be empty.
    pub unsafe fn clear(&mut self, color: [f32; 4], rects: &[vk::ClearRect]) {
        let attachment = vk::ClearAttachment::default()
            .aspect_mask(vk::ImageAspectFlags::COLOR)
            .color_attachment(0)
            .clear_value(vk::ClearValue {
                color: vk::ClearColorValue { float32: color },
            });
        let (api, commands) = self.api();
        unsafe { api.cmd_clear_attachments(commands, &[attachment], rects) };
    }

    /// Finish the previous use of the frame's image before the next one.
    ///
    /// # Safety
    /// Outside a render pass. `from` must be the image's current use.
    pub unsafe fn transition(&mut self, from: ImageUse, to: ImageUse) {
        let written = vk::AccessFlags::COLOR_ATTACHMENT_WRITE | vk::AccessFlags::TRANSFER_READ;
        let barrier = vk::ImageMemoryBarrier::default()
            .image(self.0.images()[self.0.index()])
            .old_layout(from.layout())
            .new_layout(to.layout())
            .src_access_mask(from.access() & written)
            .dst_access_mask(to.access())
            .src_queue_family_index(vk::QUEUE_FAMILY_IGNORED)
            .dst_queue_family_index(vk::QUEUE_FAMILY_IGNORED)
            .subresource_range(vk::ImageSubresourceRange {
                aspect_mask: vk::ImageAspectFlags::COLOR,
                level_count: 1,
                layer_count: 1,
                ..Default::default()
            });
        let (api, commands) = self.api();
        unsafe {
            api.cmd_pipeline_barrier(
                commands,
                from.stage(),
                to.stage(),
                vk::DependencyFlags::empty(),
                &[],
                &[],
                &[barrier],
            )
        };
    }

    /// Copy parts of the frame's image to [`Frame::readback`].
    ///
    /// # Safety
    /// Outside a render pass, with the image in [`ImageUse::CopySource`]. The
    /// regions must be inside the image and the read-back memory, must not
    /// overlap there and must not be empty.
    pub unsafe fn copy_to_readback(&mut self, regions: &[vk::BufferImageCopy]) {
        let image = self.0.images()[self.0.index()];
        let visible = vk::MemoryBarrier::default()
            .src_access_mask(vk::AccessFlags::TRANSFER_WRITE)
            .dst_access_mask(vk::AccessFlags::HOST_READ);
        let (api, commands) = self.api();
        unsafe {
            api.cmd_copy_image_to_buffer(
                commands,
                image,
                ImageUse::CopySource.layout(),
                self.0.buffer,
                regions,
            );
            api.cmd_pipeline_barrier(
                commands,
                vk::PipelineStageFlags::TRANSFER,
                vk::PipelineStageFlags::HOST,
                vk::DependencyFlags::empty(),
                &[visible],
                &[],
                &[],
            );
        }
    }

    /// Stop recording.
    pub fn finish(self) -> Result<Recorded> {
        let (api, commands) = self.api();
        unsafe { api.end_command_buffer(commands) }.named("vkEndCommandBuffer")?;
        Ok(Recorded(self.0))
    }
}

impl Recorded {
    /// Hand the frame to the GPU.
    pub fn submit(self) -> Result<Pending> {
        let mut inner = self.0;
        let device = &inner.device;
        let Some(chain) = &inner.chain else {
            return Err(Error::Unsupported("frame without an image"));
        };
        unsafe { device.raw.reset_fences(&[inner.fence]) }.named("vkResetFences")?;
        let (wait, commands) = ([inner.acquired], [inner.commands]);
        let signal = [chain.ready[inner.index()]];
        let info = vk::SubmitInfo::default()
            .wait_semaphores(&wait)
            .wait_dst_stage_mask(&[vk::PipelineStageFlags::ALL_COMMANDS])
            .command_buffers(&commands)
            .signal_semaphores(&signal);
        unsafe { device.raw.queue_submit(device.queue, &[info], inner.fence) }
            .named("vkQueueSubmit")?;
        inner.state = State::Pending;
        Ok(Pending(inner))
    }
}

impl Pending {
    /// Index of the image in the swapchain.
    pub fn index(&self) -> usize {
        self.0.index()
    }

    /// Show the image once the GPU is done. Returns true if the swapchain
    /// should be recreated. Works once per frame.
    pub fn present(&mut self) -> Result<bool> {
        let inner = &mut *self.0;
        let chain = match &inner.chain {
            Some(chain) if !inner.presented => chain,
            _ => return Err(Error::Unsupported("second presentation")),
        };
        inner.presented = true;
        let ready = [chain.ready[inner.index as usize]];
        let (chains, indices) = ([chain.raw], [inner.index]);
        let info = vk::PresentInfoKHR::default()
            .wait_semaphores(&ready)
            .swapchains(&chains)
            .image_indices(&indices);
        let device = &inner.device;
        unsafe { device.swapchain.queue_present(device.queue, &info) }.named("vkQueuePresentKHR")
    }

    /// Wait up to `timeout` nanoseconds for the GPU. After a timeout the frame
    /// is still pending and can be waited for again.
    pub fn wait(mut self, timeout: u64) -> core::result::Result<Frame, Failed<Self>> {
        let inner = &mut *self.0;
        let result = unsafe {
            inner
                .device
                .raw
                .wait_for_fences(&[inner.fence], true, timeout)
        };
        match result.named("vkWaitForFences") {
            Ok(()) => {
                inner.state = State::Idle;
                inner.keep.clear();
                inner.chain = None;
                Ok(Frame(self.0))
            }
            Err(error) => Err(Failed { frame: self, error }),
        }
    }
}
