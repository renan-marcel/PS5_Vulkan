// Copyright (C) 2026 Mihawk-99
// SPDX-License-Identifier: GPL-3.0-or-later
//! Memory, images, samplers and descriptors for textured, lit scenes.
use crate::{
    AccelerationStructure, Device, Error, Result,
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
objects! { Block Buffer Image ImagePart Sampler DescriptorLayout DescriptorSets PipelineLayout }

/// Who writes and reads the memory.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Place {
    /// Written by the CPU with [`Buffer::write`].
    Host,
    /// Used by the GPU only.
    Device,
}

/// The first memory type of `allowed` that fits.
fn choose(device: &DeviceInner, allowed: u32, place: Place) -> Result<u32> {
    let types = match place {
        Place::Host => allowed & device.host_types,
        // Device memory is a preference. Any allowed type works.
        Place::Device => match allowed & device.local_types {
            0 => allowed,
            local => local,
        },
    };
    match types {
        0 => Err(Error::Unsupported("memory type")),
        _ => Ok(types.trailing_zeros()),
    }
}

/// What the memory of a buffer or an image must be like.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Needs {
    /// Bytes.
    pub size: u64,
    /// The first byte is a multiple of this.
    pub alignment: u64,
    /// One bit for each memory type that works.
    pub types: u32,
    /// The driver wants memory for this object alone.
    pub alone: bool,
    /// It also refuses any other.
    pub must: bool,
}

impl Needs {
    fn new(needs: vk::MemoryRequirements, own: vk::MemoryDedicatedRequirements<'_>) -> Self {
        let must = own.requires_dedicated_allocation == vk::TRUE;
        Self {
            size: needs.size,
            alignment: needs.alignment,
            types: needs.memory_type_bits,
            alone: must || own.prefers_dedicated_allocation == vk::TRUE,
            must,
        }
    }
}

struct BlockInner {
    raw: vk::DeviceMemory,
    bytes: u64,
    /// Number of its memory type.
    kind: u32,
    mapped: *mut u8,
    device: Rc<DeviceInner>,
}

impl Drop for BlockInner {
    fn drop(&mut self) {
        self.device.release(|raw| unsafe {
            if !self.mapped.is_null() {
                raw.unmap_memory(self.raw);
            }
            self.device.free(self.raw, self.bytes);
        });
    }
}

/// Memory for several buffers and images. Each of them keeps it alive.
#[derive(Clone)]
pub struct Block(Rc<BlockInner>);

impl Block {
    /// Take `size` bytes of a memory type that `types` allows, as in [`Needs`].
    pub fn new(device: &Device, size: u64, types: u32, place: Place) -> Result<Self> {
        if size == 0 {
            return Err(Error::Unsupported("empty memory"));
        }
        let kind = choose(&device.0, types, place)?;
        let info = vk::MemoryAllocateInfo::default()
            .allocation_size(size)
            .memory_type_index(kind);
        let api = &device.0.raw;
        let raw = unsafe { api.allocate_memory(&info, None) }.named("vkAllocateMemory")?;
        device.0.took(size);
        // Owned from here on, so an error below releases it.
        let mut inner = BlockInner {
            raw,
            bytes: size,
            kind,
            mapped: core::ptr::null_mut(),
            device: device.0.clone(),
        };
        if place == Place::Host {
            // Memory is mapped once, for everything in it.
            let flags = vk::MemoryMapFlags::empty();
            inner.mapped = unsafe { api.map_memory(raw, 0, size, flags) }
                .named("vkMapMemory")?
                .cast();
            if inner.mapped.is_null() {
                return Err(Error::Unsupported("memory mapping"));
            }
        }
        Ok(Self(Rc::new(inner)))
    }

    /// Size in bytes.
    pub fn size(&self) -> u64 {
        self.0.bytes
    }

    /// Whether an object with these needs may use its memory type.
    pub fn suits(&self, needs: &Needs) -> bool {
        !needs.must && needs.types & (1 << self.0.kind) != 0
    }

    fn holds(&self, device: &Device, needs: &Needs, offset: u64) -> Result<()> {
        let end = offset.checked_add(needs.size);
        let fits = end.is_some_and(|end| end <= self.0.bytes);
        let own = Rc::ptr_eq(&self.0.device, &device.0);
        match own && fits && self.suits(needs) && offset.is_multiple_of(needs.alignment) {
            true => Ok(()),
            false => Err(Error::Unsupported("place in memory")),
        }
    }
}

/// Finds the place of a new object: a block and the first byte in it, or `None`
/// for memory of its own.
pub type Find<'a> = &'a mut dyn FnMut(&Needs) -> Result<Option<(Block, u64)>>;

/// A buffer or an image that gets memory of its own.
#[derive(Clone, Copy)]
enum Owner {
    Buffer(vk::Buffer),
    Image(vk::Image),
}

unsafe fn allocate(
    device: &DeviceInner,
    owner: Owner,
    needs: &Needs,
    place: Place,
    address: bool,
) -> Result<vk::DeviceMemory> {
    let mut own = match owner {
        Owner::Buffer(buffer) => vk::MemoryDedicatedAllocateInfo::default().buffer(buffer),
        Owner::Image(image) => vk::MemoryDedicatedAllocateInfo::default().image(image),
    };
    let info = vk::MemoryAllocateInfo::default()
        .allocation_size(needs.size)
        .memory_type_index(choose(device, needs.types, place)?);
    let info = if needs.alone {
        info.push_next(&mut own)
    } else {
        info
    };
    let mut flags =
        vk::MemoryAllocateFlagsInfo::default().flags(vk::MemoryAllocateFlags::DEVICE_ADDRESS);
    let info = if address {
        info.push_next(&mut flags)
    } else {
        info
    };
    let memory = unsafe { device.raw.allocate_memory(&info, None) }.named("vkAllocateMemory")?;
    device.took(needs.size);
    Ok(memory)
}

struct BufferInner {
    raw: vk::Buffer,
    /// Its own memory, unless it is in a block.
    memory: vk::DeviceMemory,
    /// Size of its own memory.
    bytes: u64,
    block: Option<Block>,
    mapped: *mut u8,
    size: usize,
    usage: vk::BufferUsageFlags,
    device: Rc<DeviceInner>,
}

impl Drop for BufferInner {
    fn drop(&mut self) {
        self.device.release(|raw| unsafe {
            if !self.mapped.is_null() && self.block.is_none() {
                raw.unmap_memory(self.memory);
            }
            raw.destroy_buffer(self.raw, None);
            if self.memory != vk::DeviceMemory::null() {
                self.device.free(self.memory, self.bytes);
            }
        });
    }
}

/// A buffer, with its own memory unless it was [`placed`](Buffer::placed).
pub struct Buffer(Rc<BufferInner>);

impl Buffer {
    /// Create a buffer of `size` bytes.
    pub fn new(
        device: &Device,
        size: usize,
        usage: vk::BufferUsageFlags,
        place: Place,
    ) -> Result<Self> {
        // Nothing shares its memory.
        unsafe { Self::placed(device, size, usage, place, &mut |_| Ok(None)) }
    }

    /// Create a buffer in the memory that `find` chooses.
    ///
    /// # Safety
    /// While the buffer lives, no other object may use the bytes that `find`
    /// gave it. If commands use it, it lives until they are done.
    pub unsafe fn placed(
        device: &Device,
        size: usize,
        usage: vk::BufferUsageFlags,
        place: Place,
        find: Find<'_>,
    ) -> Result<Self> {
        if size == 0 || usage.is_empty() {
            return Err(Error::Unsupported("empty buffer"));
        }
        let address = usage.contains(vk::BufferUsageFlags::SHADER_DEVICE_ADDRESS);
        if address && device.0.acceleration.is_none() {
            return Err(Error::Unsupported("buffer address"));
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
            bytes: 0,
            block: None,
            mapped: core::ptr::null_mut(),
            size,
            usage,
            device: device.0.clone(),
        };
        let mut own = vk::MemoryDedicatedRequirements::default();
        let mut needs = vk::MemoryRequirements2::default().push_next(&mut own);
        let info = vk::BufferMemoryRequirementsInfo2::default().buffer(raw);
        unsafe { api.get_buffer_memory_requirements2(&info, &mut needs) };
        let needs = Needs::new(needs.memory_requirements, own);
        if let Some((block, offset)) = find(&needs)? {
            block.holds(device, &needs, offset)?;
            if address || (place == Place::Host) == block.0.mapped.is_null() {
                return Err(Error::Unsupported("buffer in this block"));
            }
            unsafe { api.bind_buffer_memory(raw, block.0.raw, offset) }
                .named("vkBindBufferMemory")?;
            if !block.0.mapped.is_null() {
                // Inside the block, which is mapped as a whole.
                inner.mapped = unsafe { block.0.mapped.add(offset as usize) };
            }
            inner.block = Some(block);
            return Ok(Self(Rc::new(inner)));
        }
        let owner = Owner::Buffer(raw);
        inner.memory = unsafe { allocate(&device.0, owner, &needs, place, address) }?;
        inner.bytes = needs.size;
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

    /// Copy a part of the buffer to `bytes`. Fails outside its memory, or if the
    /// CPU cannot use it. Meant for results, not for every frame: this memory
    /// may be slow to read.
    ///
    /// # Safety
    /// The GPU must have finished writing this part, with a barrier for
    /// `HOST_READ`.
    pub unsafe fn read(&self, offset: usize, bytes: &mut [u8]) -> Result<()> {
        let inner = &self.0;
        let end = offset.checked_add(bytes.len());
        if inner.mapped.is_null() || end.is_none_or(|end| end > inner.size) {
            return Err(Error::Unsupported("buffer read"));
        }
        // Coherent memory, mapped for the whole life of the buffer.
        unsafe {
            let from = inner.mapped.add(offset);
            core::ptr::copy_nonoverlapping(from, bytes.as_mut_ptr(), bytes.len());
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

    /// Where the GPU finds the buffer. It must have been created with
    /// `SHADER_DEVICE_ADDRESS`, on a device for acceleration structures.
    pub fn address(&self) -> Result<vk::DeviceAddress> {
        let wanted = vk::BufferUsageFlags::SHADER_DEVICE_ADDRESS;
        if !self.0.usage.contains(wanted) {
            return Err(Error::Unsupported("buffer address"));
        }
        let info = vk::BufferDeviceAddressInfo::default().buffer(self.0.raw);
        Ok(unsafe { self.0.device.raw.get_buffer_device_address(&info) })
    }
}

/// What an [`Image`] is made of.
#[derive(Clone, Copy)]
pub struct ImageInfo {
    /// Pixel format.
    pub format: vk::Format,
    /// Size of the first level.
    pub extent: vk::Extent2D,
    /// Levels of detail.
    pub levels: u32,
    /// Samples per pixel.
    pub samples: vk::SampleCountFlags,
    /// How commands use it.
    pub usage: vk::ImageUsageFlags,
    /// What its view shows.
    pub aspect: vk::ImageAspectFlags,
}

struct ImageInner {
    raw: vk::Image,
    /// Its own memory, unless it is in a block.
    memory: vk::DeviceMemory,
    /// Size of its own memory.
    bytes: u64,
    block: Option<Block>,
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
                self.device.free(self.memory, self.bytes);
            }
        });
    }
}

/// A 2D image, an array of them or a cube, with a view of all of it. It has its
/// own memory unless it was [`placed`](Image::placed).
pub struct Image(Rc<ImageInner>);

impl Image {
    /// Create a 2D image. Its contents and layout are undefined.
    pub fn new(device: &Device, info: &ImageInfo) -> Result<Self> {
        Self::create(device, info, 1, vk::ImageViewType::TYPE_2D, &mut |_| {
            Ok(None)
        })
    }

    /// Create a 2D image in the memory that `find` chooses.
    ///
    /// # Safety
    /// As for [`Buffer::placed`]. A block with both buffers and images needs
    /// `bufferImageGranularity` between them.
    pub unsafe fn placed(device: &Device, info: &ImageInfo, find: Find<'_>) -> Result<Self> {
        Self::create(device, info, 1, vk::ImageViewType::TYPE_2D, find)
    }

    /// Create an array of 2D images.
    pub fn array(device: &Device, info: &ImageInfo, layers: u32) -> Result<Self> {
        Self::create(
            device,
            info,
            layers,
            vk::ImageViewType::TYPE_2D_ARRAY,
            &mut |_| Ok(None),
        )
    }

    /// Create a cube of six square layers, in the order +X, -X, +Y, -Y, +Z, -Z.
    pub fn cube(device: &Device, info: &ImageInfo) -> Result<Self> {
        if info.extent.width != info.extent.height {
            return Err(Error::Unsupported("cube size"));
        }
        Self::create(device, info, 6, vk::ImageViewType::CUBE, &mut |_| Ok(None))
    }

    fn create(
        device: &Device,
        info: &ImageInfo,
        layers: u32,
        kind: vk::ImageViewType,
        find: Find<'_>,
    ) -> Result<Self> {
        let vk::Extent2D { width, height } = info.extent;
        if width == 0 || height == 0 || info.levels == 0 || layers == 0 {
            return Err(Error::Unsupported("empty image"));
        }
        if info.levels > levels(info.extent) {
            return Err(Error::Unsupported("image levels"));
        }
        if info.usage.contains(vk::ImageUsageFlags::STORAGE) {
            let can = device.format_features(info.format);
            if !can.contains(vk::FormatFeatureFlags::STORAGE_IMAGE) {
                return Err(Error::Unsupported("storage image format"));
            }
            if info.samples != vk::SampleCountFlags::TYPE_1 {
                return Err(Error::Unsupported("storage image samples"));
            }
        }
        let api = &device.0.raw;
        let flags = match kind {
            vk::ImageViewType::CUBE => vk::ImageCreateFlags::CUBE_COMPATIBLE,
            _ => vk::ImageCreateFlags::empty(),
        };
        let create = vk::ImageCreateInfo::default()
            .flags(flags)
            .image_type(vk::ImageType::TYPE_2D)
            .format(info.format)
            .extent(info.extent.into())
            .mip_levels(info.levels)
            .array_layers(layers)
            .samples(info.samples)
            .tiling(vk::ImageTiling::OPTIMAL)
            .usage(info.usage);
        let raw = unsafe { api.create_image(&create, None) }.named("vkCreateImage")?;
        // Owned from here on, so an error below releases what exists.
        let mut inner = ImageInner {
            raw,
            memory: vk::DeviceMemory::null(),
            bytes: 0,
            block: None,
            view: vk::ImageView::null(),
            info: *info,
            layers,
            device: device.0.clone(),
        };
        let mut own = vk::MemoryDedicatedRequirements::default();
        let mut needs = vk::MemoryRequirements2::default().push_next(&mut own);
        let which = vk::ImageMemoryRequirementsInfo2::default().image(raw);
        unsafe { api.get_image_memory_requirements2(&which, &mut needs) };
        let needs = Needs::new(needs.memory_requirements, own);
        let (memory, offset) = match find(&needs)? {
            Some((block, offset)) => {
                block.holds(device, &needs, offset)?;
                let memory = block.0.raw;
                inner.block = Some(block);
                (memory, offset)
            }
            None => {
                let owner = Owner::Image(raw);
                inner.memory = unsafe { allocate(&device.0, owner, &needs, Place::Device, false) }?;
                inner.bytes = needs.size;
                (inner.memory, 0)
            }
        };
        unsafe { api.bind_image_memory(raw, memory, offset) }.named("vkBindImageMemory")?;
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

    /// Finish one use of the whole image before the next one, and change its
    /// layout.
    ///
    /// # Safety
    /// As for any command in `commands`, outside a render pass. `from` must be
    /// the image's current use, and its usage flags must allow both.
    pub unsafe fn change(
        &self,
        api: &ash::Device,
        commands: vk::CommandBuffer,
        from: Role,
        to: Role,
    ) {
        unsafe { self.change_range(api, commands, self.range(), from, to) };
    }

    /// The same for a part of the image. The others keep their layouts.
    ///
    /// # Safety
    /// As for [`change`](Self::change), with a range inside the image.
    pub unsafe fn change_range(
        &self,
        api: &ash::Device,
        commands: vk::CommandBuffer,
        range: vk::ImageSubresourceRange,
        from: Role,
        to: Role,
    ) {
        let barrier = vk::ImageMemoryBarrier::default()
            .image(self.raw())
            .old_layout(from.layout)
            .new_layout(to.layout)
            // Only writes have to become visible.
            .src_access_mask(from.access & WRITES)
            .dst_access_mask(to.access)
            .src_queue_family_index(vk::QUEUE_FAMILY_IGNORED)
            .dst_queue_family_index(vk::QUEUE_FAMILY_IGNORED)
            .subresource_range(range);
        let none = vk::DependencyFlags::empty();
        unsafe {
            api.cmd_pipeline_barrier(commands, from.stages, to.stages, none, &[], &[], &[barrier])
        };
    }
}

struct PartInner {
    raw: vk::ImageView,
    range: vk::ImageSubresourceRange,
    /// Keeps the image, which must outlive its view.
    image: Rc<ImageInner>,
}

impl Drop for PartInner {
    fn drop(&mut self) {
        self.image
            .device
            .release(|raw| unsafe { raw.destroy_image_view(self.raw, None) });
    }
}

/// A view of some levels and layers of an [`Image`]. Keeps the image alive.
pub struct ImagePart(Rc<PartInner>);

impl ImagePart {
    /// View one level of one layer.
    pub fn new(image: &Image, level: u32, layer: u32) -> Result<Self> {
        Self::with(
            image,
            vk::ImageSubresourceRange {
                base_mip_level: level,
                level_count: 1,
                base_array_layer: layer,
                layer_count: 1,
                ..image.range()
            },
        )
    }

    /// View a range. More than one layer makes an array for the shaders. Every
    /// count is exact: `REMAINING` is refused.
    pub fn with(image: &Image, range: vk::ImageSubresourceRange) -> Result<Self> {
        let inside = |base: u32, count: u32, all: u32| {
            count > 0 && base.checked_add(count).is_some_and(|end| end <= all)
        };
        let ImageInfo {
            levels,
            aspect,
            format,
            ..
        } = image.0.info;
        if !inside(range.base_mip_level, range.level_count, levels)
            || !inside(range.base_array_layer, range.layer_count, image.0.layers)
        {
            return Err(Error::Unsupported("image range"));
        }
        if range.aspect_mask.is_empty() || !aspect.contains(range.aspect_mask) {
            return Err(Error::Unsupported("image aspect"));
        }
        let kind = match range.layer_count {
            1 => vk::ImageViewType::TYPE_2D,
            _ => vk::ImageViewType::TYPE_2D_ARRAY,
        };
        let info = vk::ImageViewCreateInfo::default()
            .image(image.raw())
            .view_type(kind)
            .format(format)
            .subresource_range(range);
        let raw = unsafe { image.0.device.raw.create_image_view(&info, None) }
            .named("vkCreateImageView")?;
        Ok(Self(Rc::new(PartInner {
            raw,
            range,
            image: image.0.clone(),
        })))
    }

    /// The Vulkan handle. Valid while the part lives.
    pub fn view(&self) -> vk::ImageView {
        self.0.raw
    }

    /// Its levels and layers, for barriers and copies.
    pub fn range(&self) -> vk::ImageSubresourceRange {
        self.0.range
    }

    /// Size of its first level.
    pub fn extent(&self) -> vk::Extent2D {
        level_extent(self.0.image.info.extent, self.0.range.base_mip_level)
    }

    /// The same as [`Image::change`] for this part. The rest of the image keeps
    /// its layouts.
    ///
    /// # Safety
    /// As for [`Image::change`].
    pub unsafe fn change(
        &self,
        api: &ash::Device,
        commands: vk::CommandBuffer,
        from: Role,
        to: Role,
    ) {
        let image = Image(self.0.image.clone());
        unsafe { image.change_range(api, commands, self.0.range, from, to) };
    }
}

/// Size of a level of detail. Odd sizes lose their half.
pub fn level_extent(extent: vk::Extent2D, level: u32) -> vk::Extent2D {
    let half = |size: u32| size.checked_shr(level).unwrap_or(0).max(1);
    vk::Extent2D {
        width: half(extent.width),
        height: half(extent.height),
    }
}

/// Every access that writes an image.
const WRITES: vk::AccessFlags = vk::AccessFlags::from_raw(
    vk::AccessFlags::SHADER_WRITE.as_raw()
        | vk::AccessFlags::COLOR_ATTACHMENT_WRITE.as_raw()
        | vk::AccessFlags::DEPTH_STENCIL_ATTACHMENT_WRITE.as_raw()
        | vk::AccessFlags::TRANSFER_WRITE.as_raw(),
);

/// What commands do with an [`Image`] between two barriers: the stages that touch
/// it, how, and the layout that this needs. See [`Image::change`].
#[derive(Clone, Copy, PartialEq, Eq)]
pub struct Role {
    /// Layout while in use.
    pub layout: vk::ImageLayout,
    /// Who uses it.
    pub stages: vk::PipelineStageFlags,
    /// Reads and writes.
    pub access: vk::AccessFlags,
}

impl Role {
    /// Nothing yet, or nothing worth keeping. Only as a source, and only if no
    /// earlier commands use the image.
    pub const NEW: Self = Self {
        layout: vk::ImageLayout::UNDEFINED,
        stages: vk::PipelineStageFlags::TOP_OF_PIPE,
        access: vk::AccessFlags::empty(),
    };
    /// Compute shaders read and write it as a storage image.
    pub const COMPUTE_STORAGE: Self = Self::storage(vk::PipelineStageFlags::COMPUTE_SHADER);
    /// Shaders of a ray tracing pipeline do. Needs its extension.
    pub const RAY_STORAGE: Self = Self::storage(vk::PipelineStageFlags::RAY_TRACING_SHADER_KHR);
    /// Compute shaders read it as a texture.
    pub const COMPUTE_TEXTURE: Self = Self::texture(vk::PipelineStageFlags::COMPUTE_SHADER);
    /// Fragment shaders do.
    pub const FRAGMENT_TEXTURE: Self = Self::texture(vk::PipelineStageFlags::FRAGMENT_SHADER);
    /// Copies read it.
    pub const COPY_SOURCE: Self = Self {
        layout: vk::ImageLayout::TRANSFER_SRC_OPTIMAL,
        stages: vk::PipelineStageFlags::TRANSFER,
        access: vk::AccessFlags::TRANSFER_READ,
    };

    /// A storage image for these shader stages.
    pub const fn storage(stages: vk::PipelineStageFlags) -> Self {
        Self {
            layout: vk::ImageLayout::GENERAL,
            stages,
            access: vk::AccessFlags::from_raw(
                vk::AccessFlags::SHADER_READ.as_raw() | vk::AccessFlags::SHADER_WRITE.as_raw(),
            ),
        }
    }

    /// A texture for these shader stages.
    pub const fn texture(stages: vk::PipelineStageFlags) -> Self {
        Self {
            layout: vk::ImageLayout::SHADER_READ_ONLY_OPTIMAL,
            stages,
            access: vk::AccessFlags::SHADER_READ,
        }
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

    /// The Vulkan handle. Valid while the sampler lives.
    pub fn raw(&self) -> vk::Sampler {
        self.0.raw
    }
}

/// One binding of a [`DescriptorLayout`].
#[derive(Clone, Copy, PartialEq, Eq)]
pub struct Slot {
    /// Number in the shader.
    pub binding: u32,
    /// Kind of resource.
    pub kind: vk::DescriptorType,
    /// Length of the shader's array, or 1.
    pub count: u32,
    /// Stages that read it.
    pub stages: vk::ShaderStageFlags,
}

impl Slot {
    /// A binding with one resource.
    pub const fn new(binding: u32, kind: vk::DescriptorType, stages: vk::ShaderStageFlags) -> Self {
        Self {
            binding,
            kind,
            count: 1,
            stages,
        }
    }
}

struct SetLayoutInner {
    raw: vk::DescriptorSetLayout,
    flags: vk::DescriptorSetLayoutCreateFlags,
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
    /// Create a layout for descriptor sets.
    pub fn new(device: &Device, slots: &[Slot]) -> Result<Self> {
        unsafe { Self::with_flags(device, slots, vk::DescriptorSetLayoutCreateFlags::empty()) }
    }

    /// Create a layout for something else, such as push descriptors or descriptor
    /// buffers. [`DescriptorSets`] refuse layouts with flags.
    ///
    /// # Safety
    /// The extension and the feature of the flags must be enabled, and the slots
    /// within their limits.
    pub unsafe fn with_flags(
        device: &Device,
        slots: &[Slot],
        flags: vk::DescriptorSetLayoutCreateFlags,
    ) -> Result<Self> {
        let repeated = |(i, slot): (usize, &Slot)| {
            let before = &slots[..i];
            before.iter().any(|other| other.binding == slot.binding)
        };
        if slots.is_empty()
            || slots.iter().any(|slot| slot.count == 0)
            || slots.iter().enumerate().any(repeated)
        {
            return Err(Error::Unsupported("descriptor slots"));
        }
        let bindings: Vec<_> = slots
            .iter()
            .map(|slot| {
                vk::DescriptorSetLayoutBinding::default()
                    .binding(slot.binding)
                    .descriptor_type(slot.kind)
                    .descriptor_count(slot.count)
                    .stage_flags(slot.stages)
            })
            .collect();
        let info = vk::DescriptorSetLayoutCreateInfo::default()
            .flags(flags)
            .bindings(&bindings);
        let raw = unsafe { device.0.raw.create_descriptor_set_layout(&info, None) }
            .named("vkCreateDescriptorSetLayout")?;
        Ok(Self(Rc::new(SetLayoutInner {
            raw,
            flags,
            slots: slots.to_vec(),
            device: device.0.clone(),
        })))
    }

    /// The Vulkan handle. Valid while the layout lives.
    pub fn raw(&self) -> vk::DescriptorSetLayout {
        self.0.raw
    }
}

/// The resources for one slot.
#[derive(Clone, Copy)]
pub enum Binding<'a> {
    /// A whole uniform buffer.
    Uniform(&'a Buffer),
    /// A part of a uniform buffer: its first byte and its size.
    UniformPart(&'a Buffer, u64, u64),
    /// The first bytes of a uniform buffer. Whoever binds the set moves them by an
    /// offset, and has to stay in the buffer.
    UniformMoved(&'a Buffer, u64),
    /// A whole storage buffer.
    Storage(&'a Buffer),
    /// An image in `SHADER_READ_ONLY_OPTIMAL`, with its sampler.
    Texture(&'a Image, &'a Sampler),
    /// An array of images in `SHADER_READ_ONLY_OPTIMAL`, with their samplers.
    Textures(&'a [(&'a Image, &'a Sampler)]),
    /// An image in `SHADER_READ_ONLY_OPTIMAL` that shaders read with any sampler.
    Image(&'a Image),
    /// An image in `GENERAL` that shaders read and write. It has one level: see
    /// [`StoragePart`](Self::StoragePart) for others.
    StorageImage(&'a Image),
    /// A part of an image in `SHADER_READ_ONLY_OPTIMAL`, with its sampler. If the
    /// image has a stencil, the part must have only one aspect.
    TexturePart(&'a ImagePart, &'a Sampler),
    /// One level of an image, in `GENERAL`, that shaders read and write.
    StoragePart(&'a ImagePart),
    /// An array of samplers.
    Samplers(&'a [&'a Sampler]),
    /// Geometry for tracing rays.
    Scene(&'a AccelerationStructure),
}

/// A view for a descriptor, and what it belongs to.
struct Shown<'a> {
    view: vk::ImageView,
    levels: u32,
    image: &'a ImageInner,
    held: Held,
}

impl<'a> From<&'a Image> for Shown<'a> {
    fn from(image: &'a Image) -> Self {
        Self {
            view: image.view(),
            levels: image.info().levels,
            image: &image.0,
            held: image.hold(),
        }
    }
}

impl<'a> From<&'a ImagePart> for Shown<'a> {
    fn from(part: &'a ImagePart) -> Self {
        Self {
            view: part.view(),
            levels: part.range().level_count,
            image: &part.0.image,
            held: part.hold(),
        }
    }
}

impl<'a> Binding<'a> {
    fn kind(&self) -> vk::DescriptorType {
        match self {
            Self::Uniform(_) | Self::UniformPart(..) => vk::DescriptorType::UNIFORM_BUFFER,
            Self::UniformMoved(..) => vk::DescriptorType::UNIFORM_BUFFER_DYNAMIC,
            Self::Storage(_) => vk::DescriptorType::STORAGE_BUFFER,
            Self::Texture(..) | Self::Textures(_) | Self::TexturePart(..) => {
                vk::DescriptorType::COMBINED_IMAGE_SAMPLER
            }
            Self::Image(_) => vk::DescriptorType::SAMPLED_IMAGE,
            Self::StorageImage(_) | Self::StoragePart(_) => vk::DescriptorType::STORAGE_IMAGE,
            Self::Samplers(_) => vk::DescriptorType::SAMPLER,
            Self::Scene(_) => vk::DescriptorType::ACCELERATION_STRUCTURE_KHR,
        }
    }

    fn fits(&self, slot: &Slot) -> bool {
        let count = match self {
            Self::Textures(list) => list.len(),
            Self::Samplers(list) => list.len(),
            _ => 1,
        };
        slot.kind == self.kind() && slot.count as usize == count
    }

    /// How shaders find its images, and the usage that they need.
    fn role(&self) -> (vk::ImageLayout, vk::ImageUsageFlags) {
        match self {
            Self::StorageImage(_) | Self::StoragePart(_) => {
                (vk::ImageLayout::GENERAL, vk::ImageUsageFlags::STORAGE)
            }
            _ => (
                vk::ImageLayout::SHADER_READ_ONLY_OPTIMAL,
                vk::ImageUsageFlags::SAMPLED,
            ),
        }
    }

    /// Its buffer, with the first byte and the size.
    fn buffer(&self) -> Option<(&'a Buffer, u64, u64)> {
        match *self {
            Self::Uniform(buffer) | Self::Storage(buffer) => {
                Some((buffer, 0, buffer.size() as u64))
            }
            Self::UniformPart(buffer, offset, size) => Some((buffer, offset, size)),
            Self::UniformMoved(buffer, size) => Some((buffer, 0, size)),
            _ => None,
        }
    }

    /// The images and samplers in it.
    fn images(&self) -> Vec<(Option<Shown<'a>>, Option<&'a Sampler>)> {
        match *self {
            Self::Texture(image, sampler) => Vec::from([(Some(image.into()), Some(sampler))]),
            Self::Textures(list) => {
                let both = |&(i, s): &(&'a Image, &'a Sampler)| (Some(i.into()), Some(s));
                list.iter().map(both).collect()
            }
            Self::Image(image) | Self::StorageImage(image) => {
                Vec::from([(Some(image.into()), None)])
            }
            Self::TexturePart(part, sampler) => Vec::from([(Some(part.into()), Some(sampler))]),
            Self::StoragePart(part) => Vec::from([(Some(part.into()), None)]),
            Self::Samplers(list) => list.iter().map(|&s| (None, Some(s))).collect(),
            _ => Vec::new(),
        }
    }
}

/// The number of descriptors that `count` sets need.
fn pool(layout: &SetLayoutInner, count: u32) -> Result<vk::DescriptorPool> {
    let mut sizes = Vec::with_capacity(layout.slots.len());
    for slot in &layout.slots {
        let all = slot.count.checked_mul(count);
        let all = all.ok_or(Error::Unsupported("number of descriptors"))?;
        sizes.push(vk::DescriptorPoolSize {
            ty: slot.kind,
            descriptor_count: all,
        });
    }
    let info = vk::DescriptorPoolCreateInfo::default()
        .max_sets(count)
        .pool_sizes(&sizes);
    unsafe { layout.device.raw.create_descriptor_pool(&info, None) }.named("vkCreateDescriptorPool")
}

struct SetsInner {
    raw: Vec<vk::DescriptorSet>,
    pool: vk::DescriptorPool,
    /// What each set uses.
    used: Vec<Vec<Held>>,
    layout: Rc<SetLayoutInner>,
}

impl Drop for SetsInner {
    fn drop(&mut self) {
        // The sets go with their pool.
        self.layout
            .device
            .release(|raw| unsafe { raw.destroy_descriptor_pool(self.pool, None) });
    }
}

impl SetLayoutInner {
    /// Check the resources of one set, and hold them.
    fn hold(&self, bindings: &[Binding<'_>]) -> Result<Vec<Held>> {
        let slots = &self.slots;
        if slots.len() != bindings.len() || slots.iter().zip(bindings).any(|(s, b)| !b.fits(s)) {
            return Err(Error::Unsupported("descriptor kinds"));
        }
        let device = &self.device;
        let mut used = Vec::with_capacity(bindings.len() * 2);
        for binding in bindings {
            if let Some((buffer, offset, size)) = binding.buffer() {
                same(device, &buffer.0.device)?;
                let end = offset.checked_add(size);
                if size == 0 || end.is_none_or(|end| end > buffer.size() as u64) {
                    return Err(Error::Unsupported("part of a buffer"));
                }
                if offset > 0 {
                    let limits = device.physical.properties().limits;
                    let step = limits.min_uniform_buffer_offset_alignment.max(1);
                    if !offset.is_multiple_of(step) {
                        return Err(Error::Unsupported("offset of a uniform buffer"));
                    }
                }
                used.push(buffer.hold());
                continue;
            }
            if let Binding::Scene(scene) = binding {
                same(device, scene.device())?;
                used.push(scene.hold());
                continue;
            }
            for (image, sampler) in binding.images() {
                if let Some(image) = image {
                    same(device, &image.image.device)?;
                    if !image.image.info.usage.contains(binding.role().1) {
                        return Err(Error::Unsupported("image usage"));
                    }
                    let storage = binding.kind() == vk::DescriptorType::STORAGE_IMAGE;
                    if storage && image.levels != 1 {
                        return Err(Error::Unsupported("storage image levels"));
                    }
                    used.push(image.held);
                }
                if let Some(sampler) = sampler {
                    same(device, &sampler.0.device)?;
                    used.push(sampler.hold());
                }
            }
        }
        Ok(used)
    }

    /// Point a set to these resources, which [`hold`](Self::hold) checked.
    fn write(&self, set: vk::DescriptorSet, bindings: &[Binding<'_>]) {
        let api = &self.device.raw;
        for (slot, binding) in self.slots.iter().zip(bindings) {
            let write = vk::WriteDescriptorSet::default()
                .dst_set(set)
                .dst_binding(slot.binding)
                .descriptor_type(slot.kind);
            if let Some((buffer, offset, size)) = binding.buffer() {
                let info = [vk::DescriptorBufferInfo {
                    buffer: buffer.raw(),
                    offset,
                    range: size,
                }];
                unsafe { api.update_descriptor_sets(&[write.buffer_info(&info)], &[]) };
            } else if let Binding::Scene(scene) = binding {
                let scenes = [scene.raw()];
                let mut info = vk::WriteDescriptorSetAccelerationStructureKHR::default()
                    .acceleration_structures(&scenes);
                let write = write.descriptor_count(1).push_next(&mut info);
                unsafe { api.update_descriptor_sets(&[write], &[]) };
            } else {
                let (layout, _) = binding.role();
                let info: Vec<_> = (binding.images().into_iter())
                    .map(|(image, sampler)| vk::DescriptorImageInfo {
                        sampler: sampler.map_or(vk::Sampler::null(), |s| s.0.raw),
                        image_view: image.map_or(vk::ImageView::null(), |i| i.view),
                        image_layout: layout,
                    })
                    .collect();
                unsafe { api.update_descriptor_sets(&[write.image_info(&info)], &[]) };
            }
        }
    }
}

/// Many sets of one layout, from one pool. They keep all their resources alive.
pub struct DescriptorSets(Rc<SetsInner>);

impl DescriptorSets {
    /// Create `count` sets. `of` returns what a set has: one [`Binding`] per slot,
    /// in the order of the slots.
    pub fn new<'a, B: AsRef<[Binding<'a>]>>(
        layout: &DescriptorLayout,
        count: u32,
        mut of: impl FnMut(usize) -> B,
    ) -> Result<Self> {
        let layout = &layout.0;
        if count == 0 {
            return Err(Error::Unsupported("no descriptor sets"));
        }
        if !layout.flags.is_empty() {
            return Err(Error::Unsupported("sets of a layout with flags"));
        }
        let contents: Vec<_> = (0..count as usize).map(&mut of).collect();
        let used = contents.iter().map(|list| layout.hold(list.as_ref()));
        let used = used.collect::<Result<Vec<_>>>()?;
        // Owned from here on, so an error below releases what exists.
        let mut inner = SetsInner {
            raw: Vec::new(),
            pool: pool(layout, count)?,
            used,
            layout: layout.clone(),
        };
        let layouts = alloc::vec![layout.raw; count as usize];
        let info = vk::DescriptorSetAllocateInfo::default()
            .descriptor_pool(inner.pool)
            .set_layouts(&layouts);
        inner.raw = unsafe { layout.device.raw.allocate_descriptor_sets(&info) }
            .named("vkAllocateDescriptorSets")?;
        for (set, list) in inner.raw.iter().zip(&contents) {
            layout.write(*set, list.as_ref());
        }
        Ok(Self(Rc::new(inner)))
    }

    /// Give other resources to one set. Refused while a frame keeps the sets.
    pub fn update(&mut self, at: usize, bindings: &[Binding<'_>]) -> Result<()> {
        let inner = Rc::get_mut(&mut self.0).ok_or(Error::Unsupported("sets in use"))?;
        let set = *(inner.raw.get(at)).ok_or(Error::Unsupported("number of the set"))?;
        let used = inner.layout.hold(bindings)?;
        inner.layout.write(set, bindings);
        // The old resources may go now, because the set has forgotten them.
        inner.used[at] = used;
        Ok(())
    }

    /// The Vulkan handles, in order. Valid while the sets live.
    pub fn raw(&self) -> &[vk::DescriptorSet] {
        &self.0.raw
    }
}

impl Object for DescriptorSet {
    fn hold(&self) -> Held {
        self.0.hold()
    }
}

/// Resources for the shaders. Keeps all of them alive and never changes.
pub struct DescriptorSet(DescriptorSets);

impl DescriptorSet {
    /// Create a set with one [`Binding`] per slot, in the order of the slots.
    pub fn new(layout: &DescriptorLayout, bindings: &[Binding<'_>]) -> Result<Self> {
        Ok(Self(DescriptorSets::new(layout, 1, |_| bindings)?))
    }

    /// The Vulkan handle. Valid while the set lives.
    pub fn raw(&self) -> vk::DescriptorSet {
        self.0.raw()[0]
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
