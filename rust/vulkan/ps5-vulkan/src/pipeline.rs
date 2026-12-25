// Copyright (C) 2026 Mihawk-99
// SPDX-License-Identifier: GPL-3.0-or-later
use crate::{
    Device, Error, Frame, Held, Object, PipelineCache, PipelineLayout, Result, Swapchain,
    SwapchainImage,
    device::{DeviceInner, same},
    error::Named,
    resource::LayoutInner,
    surface::SwapchainInner,
};
use alloc::{rc::Rc, vec::Vec};
use ash::vk;

const COLOR: vk::ImageSubresourceRange = vk::ImageSubresourceRange {
    aspect_mask: vk::ImageAspectFlags::COLOR,
    base_mip_level: 0,
    level_count: 1,
    base_array_layer: 0,
    layer_count: 1,
};

pub(crate) struct ViewInner {
    raw: vk::ImageView,
    format: vk::Format,
    extent: vk::Extent2D,
    chain: Rc<SwapchainInner>,
}

impl Drop for ViewInner {
    fn drop(&mut self) {
        let device = &self.chain.device;
        device.release(|raw| unsafe { raw.destroy_image_view(self.raw, None) });
    }
}

/// A view of a swapchain image. Keeps the swapchain alive.
pub struct ImageView(Rc<ViewInner>);

impl ImageView {
    /// View the whole image.
    pub fn new(image: &SwapchainImage<'_>) -> Result<Self> {
        let info = vk::ImageViewCreateInfo::default()
            .image(image.raw)
            .view_type(vk::ImageViewType::TYPE_2D)
            .format(image.format())
            .subresource_range(COLOR);
        let raw = unsafe { image.chain.device.raw.create_image_view(&info, None) }
            .named("vkCreateImageView")?;
        Ok(Self(Rc::new(ViewInner {
            raw,
            format: image.format(),
            extent: image.extent(),
            chain: image.chain.clone(),
        })))
    }
}

impl ImageView {
    /// The Vulkan handle. Valid while the view lives.
    pub fn raw(&self) -> vk::ImageView {
        self.0.raw
    }
}

impl Object for ImageView {
    fn hold(&self) -> Held {
        Held(self.0.clone())
    }
}

/// What a render pass does with the image it receives.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Contents {
    /// Clear it. The previous layout does not matter.
    Clear,
    /// Keep it. The image must be in the color attachment layout.
    Keep,
}

pub(crate) struct PassInner {
    pub raw: vk::RenderPass,
    format: vk::Format,
    device: Rc<DeviceInner>,
}

impl Drop for PassInner {
    fn drop(&mut self) {
        self.device
            .release(|raw| unsafe { raw.destroy_render_pass(self.raw, None) });
    }
}

/// A pass over one color image. Leaves it in the color attachment layout.
pub struct RenderPass(pub(crate) Rc<PassInner>);

impl RenderPass {
    /// Create a pass for the images of a swapchain, and of any other with the
    /// same format. It does not keep the swapchain alive.
    pub fn new(chain: &Swapchain, contents: Contents) -> Result<Self> {
        let (device, format) = (&chain.0.device, chain.0.info.format.format);
        let layout = vk::ImageLayout::COLOR_ATTACHMENT_OPTIMAL;
        let (load, initial) = match contents {
            Contents::Clear => (vk::AttachmentLoadOp::CLEAR, vk::ImageLayout::UNDEFINED),
            Contents::Keep => (vk::AttachmentLoadOp::LOAD, layout),
        };
        let attachments = [vk::AttachmentDescription::default()
            .format(format)
            .samples(vk::SampleCountFlags::TYPE_1)
            .load_op(load)
            .store_op(vk::AttachmentStoreOp::STORE)
            .stencil_load_op(vk::AttachmentLoadOp::DONT_CARE)
            .stencil_store_op(vk::AttachmentStoreOp::DONT_CARE)
            .initial_layout(initial)
            .final_layout(layout)];
        let colors = [vk::AttachmentReference::default()
            .attachment(0)
            .layout(layout)];
        let subpasses = [vk::SubpassDescription::default().color_attachments(&colors)];
        let info = vk::RenderPassCreateInfo::default()
            .attachments(&attachments)
            .subpasses(&subpasses);
        let raw =
            unsafe { device.raw.create_render_pass(&info, None) }.named("vkCreateRenderPass")?;
        Ok(Self(Rc::new(PassInner {
            raw,
            format,
            device: device.clone(),
        })))
    }
}

pub(crate) struct FramebufferInner {
    pub raw: vk::Framebuffer,
    pub extent: vk::Extent2D,
    pass: Rc<PassInner>,
    _view: Rc<ViewInner>,
}

impl Drop for FramebufferInner {
    fn drop(&mut self) {
        let device = &self.pass.device;
        device.release(|raw| unsafe { raw.destroy_framebuffer(self.raw, None) });
    }
}

/// The image a render pass draws on.
pub struct Framebuffer(pub(crate) Rc<FramebufferInner>);

impl Framebuffer {
    /// Attach a view. Works with every [`RenderPass`] of the same format.
    pub fn new(pass: &RenderPass, view: &ImageView) -> Result<Self> {
        let device = &pass.0.device;
        same(device, &view.0.chain.device)?;
        if pass.0.format != view.0.format {
            return Err(Error::Unsupported("framebuffer format"));
        }
        let views = [view.0.raw];
        let extent = view.0.extent;
        let info = vk::FramebufferCreateInfo::default()
            .render_pass(pass.0.raw)
            .attachments(&views)
            .width(extent.width)
            .height(extent.height)
            .layers(1);
        let raw =
            unsafe { device.raw.create_framebuffer(&info, None) }.named("vkCreateFramebuffer")?;
        Ok(Self(Rc::new(FramebufferInner {
            raw,
            extent,
            pass: pass.0.clone(),
            _view: view.0.clone(),
        })))
    }
}

/// What a [`Pipeline`] is made of. It draws triangle lists without vertex
/// buffers and covers the whole extent.
pub struct PipelineInfo<'a> {
    /// SPIR-V of the vertex shader. The entry point is `main`.
    pub vertex: &'a [u32],
    /// SPIR-V of the fragment shader. The entry point is `main`.
    pub fragment: &'a [u32],
    /// Viewport size.
    pub extent: vk::Extent2D,
    /// Stages that read the push constants.
    pub push_stages: vk::ShaderStageFlags,
    /// Bytes of push constants.
    pub push_size: u32,
    /// Blend by source alpha instead of replacing.
    pub blend: bool,
}

struct Shader<'a> {
    raw: vk::ShaderModule,
    device: &'a DeviceInner,
}

impl<'a> Shader<'a> {
    unsafe fn new(device: &'a DeviceInner, code: &[u32]) -> Result<Self> {
        let info = vk::ShaderModuleCreateInfo::default().code(code);
        let raw = unsafe { device.raw.create_shader_module(&info, None) }
            .named("vkCreateShaderModule")?;
        Ok(Self { raw, device })
    }
}

impl Drop for Shader<'_> {
    fn drop(&mut self) {
        self.device
            .release(|raw| unsafe { raw.destroy_shader_module(self.raw, None) });
    }
}

pub(crate) struct PipelineInner {
    pub raw: vk::Pipeline,
    pub point: vk::PipelineBindPoint,
    pub layout: Rc<LayoutInner>,
    pub push_stages: vk::ShaderStageFlags,
}

impl Drop for PipelineInner {
    fn drop(&mut self) {
        self.layout
            .device
            .release(|raw| unsafe { raw.destroy_pipeline(self.raw, None) });
    }
}

/// Compiled shaders and fixed drawing state.
pub struct Pipeline(pub(crate) Rc<PipelineInner>);

/// One shader of a [`Pipeline`].
#[derive(Clone, Copy)]
pub struct Stage<'a> {
    /// Where it runs.
    pub stage: vk::ShaderStageFlags,
    /// SPIR-V words.
    pub code: &'a [u32],
    /// Values of the specialization constants 0, 1 and so on.
    pub constants: &'a [u32],
}

impl<'a> Stage<'a> {
    /// A shader with the constants that it was compiled with.
    pub fn new(stage: vk::ShaderStageFlags, code: &'a [u32]) -> Self {
        Self {
            stage,
            code,
            constants: &[],
        }
    }
}

/// Where each constant is in its shader's data.
fn entries(constants: &[u32]) -> Vec<vk::SpecializationMapEntry> {
    (0..constants.len() as u32)
        .map(|id| vk::SpecializationMapEntry {
            constant_id: id,
            offset: id * 4,
            size: 4,
        })
        .collect()
}

fn specialization<'a>(
    constants: &'a [u32],
    entries: &'a [vk::SpecializationMapEntry],
) -> vk::SpecializationInfo<'a> {
    // Any word is four valid bytes.
    let bytes =
        unsafe { core::slice::from_raw_parts(constants.as_ptr().cast(), size_of_val(constants)) };
    vk::SpecializationInfo::default()
        .map_entries(entries)
        .data(bytes)
}

/// Load these shaders while `create` makes a pipeline of them.
///
/// # Safety
/// The code must be valid SPIR-V for this device.
pub(crate) unsafe fn with_stages<T>(
    device: &DeviceInner,
    shaders: &[Stage<'_>],
    create: impl FnOnce(&[vk::PipelineShaderStageCreateInfo<'_>]) -> T,
) -> Result<T> {
    let mut modules = Vec::with_capacity(shaders.len());
    for shader in shaders {
        modules.push(unsafe { Shader::new(device, shader.code) }?);
    }
    let entries: Vec<_> = shaders.iter().map(|s| entries(s.constants)).collect();
    let constants: Vec<_> = (shaders.iter().zip(&entries))
        .map(|(shader, entries)| specialization(shader.constants, entries))
        .collect();
    let stages: Vec<_> = (shaders.iter().zip(&modules).zip(&constants))
        .map(|((shader, module), constants)| {
            vk::PipelineShaderStageCreateInfo::default()
                .stage(shader.stage)
                .module(module.raw)
                .name(c"main")
                .specialization_info(constants)
        })
        .collect();
    Ok(create(&stages))
}

impl PipelineInner {
    pub fn new(raw: vk::Pipeline, point: vk::PipelineBindPoint, layout: &PipelineLayout) -> Self {
        Self {
            raw,
            point,
            layout: layout.0.clone(),
            push_stages: vk::ShaderStageFlags::empty(),
        }
    }
}

impl Object for Pipeline {
    fn hold(&self) -> Held {
        Held(self.0.clone())
    }
}

impl Pipeline {
    /// Compile a pipeline for `pass`.
    ///
    /// # Safety
    /// Both shaders must be valid SPIR-V for this device, with matching
    /// interfaces, and read nothing but push constants within `push_size`.
    pub unsafe fn new(device: &Device, pass: &RenderPass, info: &PipelineInfo<'_>) -> Result<Self> {
        device.same(&pass.0.device)?;
        let ranges = [vk::PushConstantRange::default()
            .stage_flags(info.push_stages)
            .size(info.push_size)];
        let ranges = if info.push_size == 0 {
            &[][..]
        } else {
            &ranges
        };
        let layout = PipelineLayout::new(device, &[], ranges)?;
        let shaders = [
            Stage::new(vk::ShaderStageFlags::VERTEX, info.vertex),
            Stage::new(vk::ShaderStageFlags::FRAGMENT, info.fragment),
        ];
        let input = vk::PipelineVertexInputStateCreateInfo::default();
        let assembly = vk::PipelineInputAssemblyStateCreateInfo::default()
            .topology(vk::PrimitiveTopology::TRIANGLE_LIST);
        let viewports = [vk::Viewport::default()
            .width(info.extent.width as f32)
            .height(info.extent.height as f32)
            .max_depth(1.0)];
        let scissors = [info.extent.into()];
        let viewport = vk::PipelineViewportStateCreateInfo::default()
            .viewports(&viewports)
            .scissors(&scissors);
        let raster = vk::PipelineRasterizationStateCreateInfo::default().line_width(1.0);
        let samples = vk::PipelineMultisampleStateCreateInfo::default()
            .rasterization_samples(vk::SampleCountFlags::TYPE_1);
        let mut blend = vk::PipelineColorBlendAttachmentState::default()
            .color_write_mask(vk::ColorComponentFlags::RGBA);
        if info.blend {
            blend = blend
                .blend_enable(true)
                .src_color_blend_factor(vk::BlendFactor::SRC_ALPHA)
                .dst_color_blend_factor(vk::BlendFactor::ONE_MINUS_SRC_ALPHA)
                .src_alpha_blend_factor(vk::BlendFactor::ONE);
        }
        let blends = [blend];
        let blend = vk::PipelineColorBlendStateCreateInfo::default().attachments(&blends);
        let create = vk::GraphicsPipelineCreateInfo::default()
            .vertex_input_state(&input)
            .input_assembly_state(&assembly)
            .viewport_state(&viewport)
            .rasterization_state(&raster)
            .multisample_state(&samples)
            .color_blend_state(&blend)
            .render_pass(pass.0.raw);
        let mut pipeline = unsafe { Self::graphics(&layout, &shaders, create) }?;
        if let Some(inner) = Rc::get_mut(&mut pipeline.0) {
            inner.push_stages = info.push_stages;
        }
        Ok(pipeline)
    }

    /// Compile a graphics pipeline with any fixed state. The stages and the
    /// layout of `info` are filled in here.
    ///
    /// # Safety
    /// The shaders must be valid SPIR-V for this device with an entry point
    /// named `main`, must match each other, `layout` and their constants, and
    /// `info` must be valid with them.
    pub unsafe fn graphics(
        layout: &PipelineLayout,
        shaders: &[Stage<'_>],
        info: vk::GraphicsPipelineCreateInfo<'_>,
    ) -> Result<Self> {
        unsafe { Self::cached(layout, shaders, info, None) }
    }

    /// The same, looking for the code in a cache first and adding it there.
    ///
    /// # Safety
    /// As for [`Pipeline::graphics`].
    pub unsafe fn cached(
        layout: &PipelineLayout,
        shaders: &[Stage<'_>],
        info: vk::GraphicsPipelineCreateInfo<'_>,
        cache: Option<&PipelineCache>,
    ) -> Result<Self> {
        let device = &layout.0.device;
        if let Some(cache) = cache {
            same(device, cache.device())?;
        }
        let cache = cache.map_or(vk::PipelineCache::null(), PipelineCache::raw);
        let create = |stages: &[vk::PipelineShaderStageCreateInfo<'_>]| {
            let create = info.stages(stages).layout(layout.0.raw);
            // On failure the returned handles are meaningless. Read none of them.
            unsafe { (device.raw).create_graphics_pipelines(cache, &[create], None) }
                .map_err(|(_, result)| result)
                .named("vkCreateGraphicsPipelines")
        };
        let list = unsafe { with_stages(device, shaders, create) }??;
        let point = vk::PipelineBindPoint::GRAPHICS;
        Ok(Self(Rc::new(PipelineInner::new(list[0], point, layout))))
    }

    pub(crate) fn device(&self) -> &DeviceInner {
        &self.0.layout.device
    }

    /// Compile a compute pipeline.
    ///
    /// # Safety
    /// The shader must be valid SPIR-V for this device with a compute entry
    /// point named `main`, and must match `layout` and its constants.
    pub unsafe fn compute(layout: &PipelineLayout, shader: &Stage<'_>) -> Result<Self> {
        let device = &layout.0.device;
        let module = unsafe { Shader::new(device, shader.code) }?;
        let entries = entries(shader.constants);
        let constants = specialization(shader.constants, &entries);
        let stage = vk::PipelineShaderStageCreateInfo::default()
            .stage(vk::ShaderStageFlags::COMPUTE)
            .module(module.raw)
            .name(c"main")
            .specialization_info(&constants);
        let info = vk::ComputePipelineCreateInfo::default()
            .stage(stage)
            .layout(layout.0.raw);
        // On failure the returned handles are meaningless. Read none of them.
        let list = unsafe {
            (device.raw).create_compute_pipelines(vk::PipelineCache::null(), &[info], None)
        }
        .map_err(|(_, result)| result)
        .named("vkCreateComputePipelines")?;
        let point = vk::PipelineBindPoint::COMPUTE;
        Ok(Self(Rc::new(PipelineInner::new(list[0], point, layout))))
    }

    /// The Vulkan handle, for commands of [`Device::run`]. It lives as long as
    /// the pipeline.
    pub fn raw(&self) -> vk::Pipeline {
        self.0.raw
    }
}

pub(crate) struct TimestampsInner {
    pub raw: vk::QueryPool,
    /// How many times a frame can note.
    pub points: u32,
    device: Rc<DeviceInner>,
}

impl Drop for TimestampsInner {
    fn drop(&mut self) {
        self.device
            .release(|raw| unsafe { raw.destroy_query_pool(self.raw, None) });
    }
}

/// GPU time between points of a frame.
pub struct Timestamps(pub(crate) Rc<TimestampsInner>);

impl Timestamps {
    /// The most points of one clock.
    pub const MOST: u32 = 32;

    /// Create the pair of queries. Fails if the queue has no timestamps.
    pub fn new(device: &Device) -> Result<Self> {
        Self::with(device, 2)
    }

    /// Create a clock for `points` points, from two to [`MOST`](Self::MOST). Fails if the queue has
    /// no timestamps.
    pub fn with(device: &Device, points: u32) -> Result<Self> {
        if !(2..=Self::MOST).contains(&points) {
            return Err(Error::Unsupported("clock points"));
        }
        if device.0.timestamp_bits == 0 || device.0.timestamp_period <= 0.0 {
            return Err(Error::Unsupported("timestamps"));
        }
        let info = vk::QueryPoolCreateInfo::default()
            .query_type(vk::QueryType::TIMESTAMP)
            .query_count(points);
        let raw =
            unsafe { device.0.raw.create_query_pool(&info, None) }.named("vkCreateQueryPool")?;
        Ok(Self(Rc::new(TimestampsInner {
            raw,
            points,
            device: device.0.clone(),
        })))
    }

    /// Valid bits of the counter.
    pub fn bits(&self) -> u32 {
        self.0.device.timestamp_bits
    }

    /// Nanoseconds per tick.
    pub fn period(&self) -> f64 {
        f64::from(self.0.device.timestamp_period)
    }

    /// Nanoseconds between the first and the last point of the last run of
    /// `frame`, which must have used this clock. Never waits: a missing
    /// measurement is an error.
    pub fn read(&self, frame: &Frame) -> Result<u64> {
        let mut ticks = [0; Self::MOST as usize];
        let ticks = self.fetch(frame, &mut ticks)?;
        Ok(self.since(ticks[0], ticks[ticks.len() - 1]))
    }

    /// Replace `out` with the nanoseconds from the first point of the last run
    /// of `frame` to each of the others, under the conditions of
    /// [`read`](Self::read).
    pub fn read_points(&self, frame: &Frame, out: &mut Vec<u64>) -> Result<()> {
        out.clear();
        let mut ticks = [0; Self::MOST as usize];
        let ticks = self.fetch(frame, &mut ticks)?;
        out.extend(ticks[1..].iter().map(|&end| self.since(ticks[0], end)));
        Ok(())
    }

    fn since(&self, start: u64, end: u64) -> u64 {
        elapsed(start, end, self.bits(), self.period())
    }

    fn fetch<'a>(&self, frame: &Frame, room: &'a mut [u64]) -> Result<&'a [u64]> {
        let points = frame.timed_by(&self.0) as usize;
        if points < 2 {
            return Err(Error::Unsupported("frame without this clock"));
        }
        let ticks = &mut room[..points];
        unsafe {
            self.0.device.raw.get_query_pool_results(
                self.0.raw,
                0,
                ticks,
                vk::QueryResultFlags::TYPE_64,
            )
        }
        .named("vkGetQueryPoolResults")?;
        Ok(ticks)
    }
}

struct CountersInner {
    raw: vk::QueryPool,
    what: vk::QueryPipelineStatisticFlags,
    device: Rc<DeviceInner>,
}

impl Drop for CountersInner {
    fn drop(&mut self) {
        self.device
            .release(|raw| unsafe { raw.destroy_query_pool(self.raw, None) });
    }
}

/// How much the GPU did for some commands, such as the triangles that it drew.
pub struct Counters(Rc<CountersInner>);

impl Object for Counters {
    fn hold(&self) -> Held {
        Held(self.0.clone())
    }
}

impl Counters {
    /// The most numbers of one object.
    pub const MOST: usize = 16;

    /// Count these things.
    ///
    /// # Safety
    /// The device must have the feature `pipelineStatisticsQuery`, and those of
    /// the shader stages in `what`.
    pub unsafe fn new(device: &Device, what: vk::QueryPipelineStatisticFlags) -> Result<Self> {
        if what.is_empty() || what.as_raw().count_ones() as usize > Self::MOST {
            return Err(Error::Unsupported("counters"));
        }
        let info = vk::QueryPoolCreateInfo::default()
            .query_type(vk::QueryType::PIPELINE_STATISTICS)
            .query_count(1)
            .pipeline_statistics(what);
        let raw =
            unsafe { device.0.raw.create_query_pool(&info, None) }.named("vkCreateQueryPool")?;
        Ok(Self(Rc::new(CountersInner {
            raw,
            what,
            device: device.0.clone(),
        })))
    }

    /// Count from here on.
    ///
    /// # Safety
    /// `commands` must be recording outside a render pass, once per submission,
    /// and [`end`](Self::end) must follow, also outside. This must live until the
    /// GPU finished. The commands between them must have no stage that these
    /// counters forbid.
    pub unsafe fn begin(&self, api: &ash::Device, commands: vk::CommandBuffer) {
        let none = vk::QueryControlFlags::empty();
        unsafe {
            api.cmd_reset_query_pool(commands, self.0.raw, 0, 1);
            api.cmd_begin_query(commands, self.0.raw, 0, none);
        }
    }

    /// Stop counting.
    ///
    /// # Safety
    /// After [`begin`](Self::begin) in the same commands.
    pub unsafe fn end(&self, api: &ash::Device, commands: vk::CommandBuffer) {
        unsafe { api.cmd_end_query(commands, self.0.raw, 0) };
    }

    /// The numbers, from the lowest flag to the highest. Never waits: a missing
    /// count is an error.
    ///
    /// # Safety
    /// The commands must have been submitted, and nothing may write the counters now.
    pub unsafe fn read(&self) -> Result<Vec<u64>> {
        let mut all = [[0u64; Self::MOST]; 1];
        let count = self.0.what.as_raw().count_ones() as usize;
        unsafe {
            self.0.device.raw.get_query_pool_results(
                self.0.raw,
                0,
                &mut all,
                vk::QueryResultFlags::TYPE_64,
            )
        }
        .named("vkGetQueryPoolResults")?;
        Ok(all[0][..count].to_vec())
    }
}

/// The counter may wrap at its advertised width.
fn elapsed(begin: u64, end: u64, bits: u32, period: f64) -> u64 {
    let mask = if bits >= 64 {
        u64::MAX
    } else {
        (1 << bits) - 1
    };
    ((end.wrapping_sub(begin) & mask) as f64 * period) as u64
}

#[cfg(test)]
mod tests {
    use super::elapsed;

    #[test]
    fn timestamps_wrap() {
        assert_eq!(elapsed(5, 9, 64, 10.0), 40);
        assert_eq!(elapsed((1 << 36) - 1, 2, 36, 10.0), 30);
    }
}
