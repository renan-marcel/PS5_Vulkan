// Copyright (C) 2026 Mihawk-99
// SPDX-License-Identifier: GPL-3.0-or-later
//! Memory, images, samplers and descriptors for textured, lit scenes.
use crate::{
    Device, Error, Result,
    device::{DeviceInner, same},
    error::Named,
    frame::Keep,
};
use alloc::{rc::Rc, vec::Vec};
use ash::vk;

/// A share of an object, held by a frame until the GPU is done.
pub struct Held(pub(crate) Rc<dyn Keep>);

/// Anything that recorded commands may use.
pub trait Object {
    /// Share the object, so it outlives the commands.
    fn hold(&self) -> Held;
}

macro_rules! objects {
    ($($name:ident)*) => {$(
        impl Object for $name {
            fn hold(&self) -> Held {
                Held(self.0.clone())
            }
        }
    )*};
}
objects! { Buffer Image Sampler DescriptorLayout DescriptorSet PipelineLayout }

/// Who writes and reads the memory.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Place {
    /// Written by the CPU with [`Buffer::write`].
    Host,
    /// Used by the GPU only.
    Device,
}

unsafe fn allocate(
    device: &DeviceInner,
    needs: vk::MemoryRequirements,
    place: Place,
) -> Result<vk::DeviceMemory> {
    let types = match place {
        Place::Host => needs.memory_type_bits & device.host_types,
        // Device memory is a preference. Any allowed type works.
        Place::Device => match needs.memory_type_bits & device.local_types {
            0 => needs.memory_type_bits,
            local => local,
        },
    };
    if types == 0 {
        return Err(Error::Unsupported("memory type"));
    }
    let info = vk::MemoryAllocateInfo::default()
        .allocation_size(needs.size)
        .memory_type_index(types.trailing_zeros());
    unsafe { device.raw.allocate_memory(&info, None) }.named("vkAllocateMemory")
}

struct BufferInner {
    raw: vk::Buffer,
    memory: vk::DeviceMemory,
    mapped: *mut u8,
    size: usize,
    device: Rc<DeviceInner>,
}

impl Drop for BufferInner {
    fn drop(&mut self) {
        self.device.release(|raw| unsafe {
            if !self.mapped.is_null() {
                raw.unmap_memory(self.memory);
            }
            raw.destroy_buffer(self.raw, None);
            if self.memory != vk::DeviceMemory::null() {
                raw.free_memory(self.memory, None);
            }
        });
    }
}

/// A buffer with its own memory.
pub struct Buffer(Rc<BufferInner>);

impl Buffer {
    /// Create a buffer of `size` bytes.
    pub fn new(
        device: &Device,
        size: usize,
        usage: vk::BufferUsageFlags,
        place: Place,
    ) -> Result<Self> {
        if size == 0 || usage.is_empty() {
            return Err(Error::Unsupported("empty buffer"));
        }
        let api = &device.0.raw;
        let info = vk::BufferCreateInfo::default()
            .size(size as u64)
            .usage(usage);
        let raw = unsafe { api.create_buffer(&info, None) }.named("vkCreateBuffer")?;
        // Owned from here on, so an error below releases what exists.
        let mut inner = BufferInner {
            raw,
            memory: vk::DeviceMemory::null(),
            mapped: core::ptr::null_mut(),
            size,
            device: device.0.clone(),
        };
        let needs = unsafe { api.get_buffer_memory_requirements(raw) };
        inner.memory = unsafe { allocate(&device.0, needs, place) }?;
        unsafe { api.bind_buffer_memory(raw, inner.memory, 0) }.named("vkBindBufferMemory")?;
        if place == Place::Host {
            let flags = vk::MemoryMapFlags::empty();
            let mapped = unsafe { api.map_memory(inner.memory, 0, size as u64, flags) }
                .named("vkMapMemory")?;
            if mapped.is_null() {
                return Err(Error::Unsupported("buffer mapping"));
            }
            inner.mapped = mapped.cast();
        }
        Ok(Self(Rc::new(inner)))
    }

    /// Create a buffer that holds `bytes`.
    pub fn with(device: &Device, bytes: &[u8], usage: vk::BufferUsageFlags) -> Result<Self> {
        let buffer = Self::new(device, bytes.len(), usage, Place::Host)?;
        // Nothing uses a new buffer yet.
        unsafe { buffer.write(0, bytes) }?;
        Ok(buffer)
    }

    /// Copy `bytes` to the buffer. Fails outside its memory, or if the CPU
    /// cannot write to it.
    ///
    /// # Safety
    /// No submitted commands may still use this part of the buffer.
    pub unsafe fn write(&self, offset: usize, bytes: &[u8]) -> Result<()> {
        let inner = &self.0;
        let end = offset.checked_add(bytes.len());
        if inner.mapped.is_null() || end.is_none_or(|end| end > inner.size) {
            return Err(Error::Unsupported("buffer write"));
        }
        // Coherent memory, mapped for the whole life of the buffer.
        unsafe {
            core::ptr::copy_nonoverlapping(bytes.as_ptr(), inner.mapped.add(offset), bytes.len());
        }
        Ok(())
    }

    /// The Vulkan handle. Valid while the buffer lives.
    pub fn raw(&self) -> vk::Buffer {
        self.0.raw
    }

    /// Size in bytes.
    pub fn size(&self) -> usize {
        self.0.size
    }
}

/// What an [`Image`] is made of. It has one sample.
#[derive(Clone, Copy)]
pub struct ImageInfo {
    /// Pixel format.
    pub format: vk::Format,
    /// Size of the first level.
    pub extent: vk::Extent2D,
    /// Levels of detail.
    pub levels: u32,
    /// How commands use it.
    pub usage: vk::ImageUsageFlags,
    /// What its view shows.
    pub aspect: vk::ImageAspectFlags,
}

struct ImageInner {
    raw: vk::Image,
    memory: vk::DeviceMemory,
    view: vk::ImageView,
    info: ImageInfo,
    layers: u32,
    device: Rc<DeviceInner>,
}

impl Drop for ImageInner {
    fn drop(&mut self) {
        self.device.release(|raw| unsafe {
            if self.view != vk::ImageView::null() {
                raw.destroy_image_view(self.view, None);
            }
            raw.destroy_image(self.raw, None);
            if self.memory != vk::DeviceMemory::null() {
                raw.free_memory(self.memory, None);
            }
        });
    }
}

/// A 2D image or a cube, with its own memory and a view of all of it.
pub struct Image(Rc<ImageInner>);

impl Image {
    /// Create a 2D image. Its contents and layout are undefined.
    pub fn new(device: &Device, info: &ImageInfo) -> Result<Self> {
        Self::create(device, info, 1)
    }

    /// Create a cube of six square layers, in the order +X, -X, +Y, -Y, +Z, -Z.
    pub fn cube(device: &Device, info: &ImageInfo) -> Result<Self> {
        if info.extent.width != info.extent.height {
            return Err(Error::Unsupported("cube size"));
        }
        Self::create(device, info, 6)
    }

    fn create(device: &Device, info: &ImageInfo, layers: u32) -> Result<Self> {
        let vk::Extent2D { width, height } = info.extent;
        if width == 0 || height == 0 || info.levels == 0 {
            return Err(Error::Unsupported("empty image"));
        }
        if info.levels > levels(info.extent) {
            return Err(Error::Unsupported("image levels"));
        }
        let api = &device.0.raw;
        let (flags, kind) = match layers {
            6 => (
                vk::ImageCreateFlags::CUBE_COMPATIBLE,
                vk::ImageViewType::CUBE,
            ),
            _ => (vk::ImageCreateFlags::empty(), vk::ImageViewType::TYPE_2D),
        };
        let create = vk::ImageCreateInfo::default()
            .flags(flags)
            .image_type(vk::ImageType::TYPE_2D)
            .format(info.format)
            .extent(info.extent.into())
            .mip_levels(info.levels)
            .array_layers(layers)
            .samples(vk::SampleCountFlags::TYPE_1)
            .tiling(vk::ImageTiling::OPTIMAL)
            .usage(info.usage);
        let raw = unsafe { api.create_image(&create, None) }.named("vkCreateImage")?;
        // Owned from here on, so an error below releases what exists.
        let mut inner = ImageInner {
            raw,
            memory: vk::DeviceMemory::null(),
            view: vk::ImageView::null(),
            info: *info,
            layers,
            device: device.0.clone(),
        };
        let needs = unsafe { api.get_image_memory_requirements(raw) };
        inner.memory = unsafe { allocate(&device.0, needs, Place::Device) }?;
        unsafe { api.bind_image_memory(raw, inner.memory, 0) }.named("vkBindImageMemory")?;
        let view = vk::ImageViewCreateInfo::default()
            .image(raw)
            .view_type(kind)
            .format(info.format)
            .subresource_range(range(info, layers));
        inner.view = unsafe { api.create_image_view(&view, None) }.named("vkCreateImageView")?;
        Ok(Self(Rc::new(inner)))
    }

    /// The Vulkan handle. Valid while the image lives.
    pub fn raw(&self) -> vk::Image {
        self.0.raw
    }

    /// The view of the whole image. Valid while the image lives.
    pub fn view(&self) -> vk::ImageView {
        self.0.view
    }

    /// What the image is made of.
    pub fn info(&self) -> &ImageInfo {
        &self.0.info
    }

    /// All of the image, for barriers.
    pub fn range(&self) -> vk::ImageSubresourceRange {
        range(&self.0.info, self.0.layers)
    }
}

fn range(info: &ImageInfo, layers: u32) -> vk::ImageSubresourceRange {
    vk::ImageSubresourceRange {
        aspect_mask: info.aspect,
        base_mip_level: 0,
        level_count: info.levels,
        base_array_layer: 0,
        layer_count: layers,
    }
}

/// Levels of detail down to one pixel.
pub fn levels(extent: vk::Extent2D) -> u32 {
    u32::BITS - extent.width.max(extent.height).leading_zeros()
}

struct SamplerInner {
    raw: vk::Sampler,
    device: Rc<DeviceInner>,
}

impl Drop for SamplerInner {
    fn drop(&mut self) {
        self.device
            .release(|raw| unsafe { raw.destroy_sampler(self.raw, None) });
    }
}

/// How shaders read an [`Image`].
pub struct Sampler(Rc<SamplerInner>);

impl Sampler {
    /// Create a sampler.
    ///
    /// # Safety
    /// `info` must be valid for this device and its enabled features.
    pub unsafe fn new(device: &Device, info: &vk::SamplerCreateInfo<'_>) -> Result<Self> {
        let raw = unsafe { device.0.raw.create_sampler(info, None) }.named("vkCreateSampler")?;
        Ok(Self(Rc::new(SamplerInner {
            raw,
            device: device.0.clone(),
        })))
    }
}

/// One binding of a [`DescriptorLayout`].
#[derive(Clone, Copy, PartialEq, Eq)]
pub struct Slot {
    /// Number in the shader.
    pub binding: u32,
    /// Kind of resource.
    pub kind: vk::DescriptorType,
    /// Stages that read it.
    pub stages: vk::ShaderStageFlags,
}

struct SetLayoutInner {
    raw: vk::DescriptorSetLayout,
    slots: Vec<Slot>,
    device: Rc<DeviceInner>,
}

impl Drop for SetLayoutInner {
    fn drop(&mut self) {
        self.device
            .release(|raw| unsafe { raw.destroy_descriptor_set_layout(self.raw, None) });
    }
}

/// The resources that a descriptor set gives to the shaders.
pub struct DescriptorLayout(Rc<SetLayoutInner>);

impl DescriptorLayout {
    /// Create a layout with one resource per slot.
    pub fn new(device: &Device, slots: &[Slot]) -> Result<Self> {
        let repeated = |(i, slot): (usize, &Slot)| {
            let before = &slots[..i];
            before.iter().any(|other| other.binding == slot.binding)
        };
        if slots.is_empty() || slots.iter().enumerate().any(repeated) {
            return Err(Error::Unsupported("descriptor slots"));
        }
        let bindings: Vec<_> = slots
            .iter()
            .map(|slot| {
                vk::DescriptorSetLayoutBinding::default()
                    .binding(slot.binding)
                    .descriptor_type(slot.kind)
                    .descriptor_count(1)
                    .stage_flags(slot.stages)
            })
            .collect();
        let info = vk::DescriptorSetLayoutCreateInfo::default().bindings(&bindings);
        let raw = unsafe { device.0.raw.create_descriptor_set_layout(&info, None) }
            .named("vkCreateDescriptorSetLayout")?;
        Ok(Self(Rc::new(SetLayoutInner {
            raw,
            slots: slots.to_vec(),
            device: device.0.clone(),
        })))
    }
}

/// A resource for one slot.
#[derive(Clone, Copy)]
pub enum Binding<'a> {
    /// A whole uniform buffer.
    Uniform(&'a Buffer),
    /// A whole storage buffer.
    Storage(&'a Buffer),
    /// An image in `SHADER_READ_ONLY_OPTIMAL`, with its sampler.
    Texture(&'a Image, &'a Sampler),
}

impl Binding<'_> {
    fn kind(&self) -> vk::DescriptorType {
        match self {
            Self::Uniform(_) => vk::DescriptorType::UNIFORM_BUFFER,
            Self::Storage(_) => vk::DescriptorType::STORAGE_BUFFER,
            Self::Texture(..) => vk::DescriptorType::COMBINED_IMAGE_SAMPLER,
        }
    }
}

struct SetInner {
    raw: vk::DescriptorSet,
    pool: vk::DescriptorPool,
    _used: Vec<Held>,
    layout: Rc<SetLayoutInner>,
}

impl Drop for SetInner {
    fn drop(&mut self) {
        // The set goes with its pool.
        self.layout
            .device
            .release(|raw| unsafe { raw.destroy_descriptor_pool(self.pool, None) });
    }
}

/// Resources for the shaders. Keeps all of them alive and never changes.
pub struct DescriptorSet(Rc<SetInner>);

impl DescriptorSet {
    /// Create a set with one resource per slot, in the order of the slots.
    pub fn new(layout: &DescriptorLayout, bindings: &[Binding<'_>]) -> Result<Self> {
        let slots = &layout.0.slots;
        let device = &layout.0.device;
        if slots.len() != bindings.len()
            || slots.iter().zip(bindings).any(|(s, b)| s.kind != b.kind())
        {
            return Err(Error::Unsupported("descriptor kinds"));
        }
        let mut used = Vec::with_capacity(bindings.len() * 2);
        for binding in bindings {
            match binding {
                Binding::Uniform(buffer) | Binding::Storage(buffer) => {
                    same(device, &buffer.0.device)?;
                    used.push(buffer.hold());
                }
                Binding::Texture(image, sampler) => {
                    same(device, &image.0.device)?;
                    same(device, &sampler.0.device)?;
                    used.extend([image.hold(), sampler.hold()]);
                }
            }
        }
        let api = &device.raw;
        let sizes: Vec<_> = slots
            .iter()
            .map(|slot| {
                vk::DescriptorPoolSize::default()
                    .ty(slot.kind)
                    .descriptor_count(1)
            })
            .collect();
        let info = vk::DescriptorPoolCreateInfo::default()
            .max_sets(1)
            .pool_sizes(&sizes);
        let pool =
            unsafe { api.create_descriptor_pool(&info, None) }.named("vkCreateDescriptorPool")?;
        // Owned from here on, so an error below releases what exists.
        let mut inner = SetInner {
            raw: vk::DescriptorSet::null(),
            pool,
            _used: used,
            layout: layout.0.clone(),
        };
        let layouts = [layout.0.raw];
        let info = vk::DescriptorSetAllocateInfo::default()
            .descriptor_pool(pool)
            .set_layouts(&layouts);
        inner.raw =
            unsafe { api.allocate_descriptor_sets(&info) }.named("vkAllocateDescriptorSets")?[0];
        for (slot, binding) in slots.iter().zip(bindings) {
            let write = vk::WriteDescriptorSet::default()
                .dst_set(inner.raw)
                .dst_binding(slot.binding)
                .descriptor_type(slot.kind);
            match binding {
                Binding::Uniform(buffer) | Binding::Storage(buffer) => {
                    let info = [vk::DescriptorBufferInfo::default()
                        .buffer(buffer.raw())
                        .range(vk::WHOLE_SIZE)];
                    unsafe { api.update_descriptor_sets(&[write.buffer_info(&info)], &[]) };
                }
                Binding::Texture(image, sampler) => {
                    let info = [vk::DescriptorImageInfo::default()
                        .image_view(image.view())
                        .sampler(sampler.0.raw)
                        .image_layout(vk::ImageLayout::SHADER_READ_ONLY_OPTIMAL)];
                    unsafe { api.update_descriptor_sets(&[write.image_info(&info)], &[]) };
                }
            }
        }
        Ok(Self(Rc::new(inner)))
    }

    /// The Vulkan handle. Valid while the set lives.
    pub fn raw(&self) -> vk::DescriptorSet {
        self.0.raw
    }
}

pub(crate) struct LayoutInner {
    pub raw: vk::PipelineLayout,
    pub device: Rc<DeviceInner>,
    _sets: Vec<Rc<SetLayoutInner>>,
}

impl Drop for LayoutInner {
    fn drop(&mut self) {
        self.device
            .release(|raw| unsafe { raw.destroy_pipeline_layout(self.raw, None) });
    }
}

/// Everything that the shaders of a pipeline read.
pub struct PipelineLayout(pub(crate) Rc<LayoutInner>);

impl PipelineLayout {
    /// Create a layout. The position of each set is its number in the shader.
    pub fn new(
        device: &Device,
        sets: &[&DescriptorLayout],
        constants: &[vk::PushConstantRange],
    ) -> Result<Self> {
        let mut raw = Vec::with_capacity(sets.len());
        for set in sets {
            device.same(&set.0.device)?;
            raw.push(set.0.raw);
        }
        let info = vk::PipelineLayoutCreateInfo::default()
            .set_layouts(&raw)
            .push_constant_ranges(constants);
        let raw = unsafe { device.0.raw.create_pipeline_layout(&info, None) }
            .named("vkCreatePipelineLayout")?;
        Ok(Self(Rc::new(LayoutInner {
            raw,
            device: device.0.clone(),
            _sets: sets.iter().map(|set| set.0.clone()).collect(),
        })))
    }

    /// The Vulkan handle. Valid while the layout lives.
    pub fn raw(&self) -> vk::PipelineLayout {
        self.0.raw
    }
}

struct Once<'a> {
    pool: vk::CommandPool,
    fence: vk::Fence,
    device: &'a DeviceInner,
}

impl Drop for Once<'_> {
    fn drop(&mut self) {
        self.device.release(|raw| unsafe {
            if self.fence != vk::Fence::null() {
                raw.destroy_fence(self.fence, None);
            }
            raw.destroy_command_pool(self.pool, None);
        });
    }
}

impl Device {
    /// Record commands, submit them and wait up to `timeout` nanoseconds.
    /// Meant for uploads. If completion is unknown, nothing is released anymore.
    ///
    /// # Safety
    /// The recorded commands must be valid and complete, and must not use
    /// anything that another submission may be writing.
    pub unsafe fn run(
        &self,
        timeout: u64,
        record: impl FnOnce(&ash::Device, vk::CommandBuffer),
    ) -> Result<()> {
        let api = &self.0.raw;
        let info = vk::CommandPoolCreateInfo::default()
            .flags(vk::CommandPoolCreateFlags::TRANSIENT)
            .queue_family_index(self.0.family);
        let mut once = Once {
            pool: unsafe { api.create_command_pool(&info, None) }.named("vkCreateCommandPool")?,
            fence: vk::Fence::null(),
            device: &self.0,
        };
        let info = vk::CommandBufferAllocateInfo::default()
            .command_pool(once.pool)
            .command_buffer_count(1);
        let commands =
            unsafe { api.allocate_command_buffers(&info) }.named("vkAllocateCommandBuffers")?;
        let info = vk::FenceCreateInfo::default();
        once.fence = unsafe { api.create_fence(&info, None) }.named("vkCreateFence")?;
        let info = vk::CommandBufferBeginInfo::default()
            .flags(vk::CommandBufferUsageFlags::ONE_TIME_SUBMIT);
        unsafe { api.begin_command_buffer(commands[0], &info) }.named("vkBeginCommandBuffer")?;
        record(api, commands[0]);
        unsafe { api.end_command_buffer(commands[0]) }.named("vkEndCommandBuffer")?;
        let info = vk::SubmitInfo::default().command_buffers(&commands);
        unsafe { api.queue_submit(self.0.queue, &[info], once.fence) }.named("vkQueueSubmit")?;
        unsafe { api.wait_for_fences(&[once.fence], true, timeout) }
            .named("vkWaitForFences")
            .inspect_err(|_| self.0.instance().retain())
    }
}

#[cfg(test)]
mod tests {
    use super::levels;
    use ash::vk::Extent2D;

    #[test]
    fn levels_reach_one_pixel() {
        let count = |width, height| levels(Extent2D { width, height });
        assert_eq!([count(1, 1), count(2, 1), count(3, 5)], [1, 2, 3]);
        assert_eq!([count(1024, 1024), count(1023, 7)], [11, 10]);
    }
}
