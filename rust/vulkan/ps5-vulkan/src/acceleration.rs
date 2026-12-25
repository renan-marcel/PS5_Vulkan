// Copyright (C) 2026 Mihawk-99
// SPDX-License-Identifier: GPL-3.0-or-later
//! Geometry arranged for tracing rays.
use crate::{
    Buffer, Device, Error, Held, Object, Place, Recording, Result,
    device::{DeviceInner, same},
    error::Named,
};
use alloc::{rc::Rc, vec::Vec};
use ash::{khr, vk};
use core::cell::{Cell, RefCell};

/// No device asks for more, by the Vulkan specification.
const SCRATCH_ALIGNMENT: u64 = 256;

struct Inner {
    raw: vk::AccelerationStructureKHR,
    storage: Buffer,
    /// What the structure points to.
    used: RefCell<Vec<Held>>,
    device: Rc<DeviceInner>,
}

impl Drop for Inner {
    fn drop(&mut self) {
        self.device.release(|_| {
            if let Some(api) = &self.device.acceleration {
                unsafe { api.destroy_acceleration_structure(self.raw, None) };
            }
        });
    }
}

/// Bytes that a structure and its builds need.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct BuildSizes {
    /// For itself.
    pub structure: u64,
    /// While it is built from nothing.
    pub build: u64,
    /// While it is updated. Zero if it was not asked for.
    pub update: u64,
}

fn asked<'a>(
    flags: vk::BuildAccelerationStructureFlagsKHR,
    geometries: &'a [vk::AccelerationStructureGeometryKHR<'a>; 1],
) -> vk::AccelerationStructureBuildGeometryInfoKHR<'a> {
    let kind = match geometries[0].geometry_type {
        vk::GeometryTypeKHR::INSTANCES => vk::AccelerationStructureTypeKHR::TOP_LEVEL,
        _ => vk::AccelerationStructureTypeKHR::BOTTOM_LEVEL,
    };
    vk::AccelerationStructureBuildGeometryInfoKHR::default()
        .ty(kind)
        .flags(flags)
        .mode(vk::BuildAccelerationStructureModeKHR::BUILD)
        .geometries(geometries)
}

fn needs(
    api: &khr::acceleration_structure::Device,
    info: &vk::AccelerationStructureBuildGeometryInfoKHR<'_>,
    count: u32,
) -> BuildSizes {
    let mut sizes = vk::AccelerationStructureBuildSizesInfoKHR::default();
    let place = vk::AccelerationStructureBuildTypeKHR::DEVICE;
    unsafe { api.get_acceleration_structure_build_sizes(place, info, &[count], &mut sizes) };
    BuildSizes {
        structure: sizes.acceleration_structure_size,
        build: sizes.build_scratch_size,
        update: sizes.update_scratch_size,
    }
}

/// Room for a build at any place that is aligned.
fn scratch(device: &Device, size: u64) -> Result<Buffer> {
    let usage = vk::BufferUsageFlags::STORAGE_BUFFER | vk::BufferUsageFlags::SHADER_DEVICE_ADDRESS;
    let size = (size + SCRATCH_ALIGNMENT) as usize;
    Buffer::new(device, size, usage, Place::Device)
}

fn aligned(scratch: &Buffer) -> Result<vk::DeviceOrHostAddressKHR> {
    Ok(vk::DeviceOrHostAddressKHR {
        device_address: scratch.address()?.next_multiple_of(SCRATCH_ALIGNMENT),
    })
}

/// Triangles, or instances of other structures, that shaders trace rays
/// against. Needs a device with `VK_KHR_acceleration_structure`.
pub struct AccelerationStructure(Rc<Inner>);

impl Object for AccelerationStructure {
    fn hold(&self) -> Held {
        Held(self.0.clone())
    }
}

impl AccelerationStructure {
    /// Build a structure of `count` triangles or instances on the GPU, and wait
    /// up to `timeout` nanoseconds. It is bottom level for triangles and top
    /// level for instances, and it keeps `used`: the structures of its
    /// instances. Buffers are needed only while building.
    ///
    /// # Safety
    /// `geometry` must hold device addresses of `count` valid primitives, and
    /// everything they refer to must be in `used` or outlive the structure.
    pub unsafe fn build(
        device: &Device,
        timeout: u64,
        geometry: vk::AccelerationStructureGeometryKHR<'_>,
        count: u32,
        used: &[&Self],
    ) -> Result<Self> {
        let api = device.0.acceleration.as_ref();
        let api = api.ok_or(Error::Unsupported("acceleration structures"))?;
        for other in used {
            same(&device.0, &other.0.device)?;
        }
        let flags = vk::BuildAccelerationStructureFlagsKHR::PREFER_FAST_TRACE;
        let geometries = [geometry];
        let info = asked(flags, &geometries);
        let sizes = needs(api, &info, count);
        let scratch = scratch(device, sizes.build)?;
        let built = Self::create(device, api, info.ty, sizes.structure)?;
        *built.0.used.borrow_mut() = used.iter().map(|other| other.hold()).collect();
        let info = info
            .dst_acceleration_structure(built.0.raw)
            .scratch_data(aligned(&scratch)?);
        let range = [vk::AccelerationStructureBuildRangeInfoKHR::default().primitive_count(count)];
        let done = vk::MemoryBarrier::default()
            .src_access_mask(vk::AccessFlags::ACCELERATION_STRUCTURE_WRITE_KHR)
            .dst_access_mask(vk::AccessFlags::ACCELERATION_STRUCTURE_READ_KHR);
        unsafe {
            device.run(timeout, |raw, commands| {
                api.cmd_build_acceleration_structures(commands, &[info], &[&range]);
                raw.cmd_pipeline_barrier(
                    commands,
                    vk::PipelineStageFlags::ACCELERATION_STRUCTURE_BUILD_KHR,
                    vk::PipelineStageFlags::ALL_COMMANDS,
                    vk::DependencyFlags::empty(),
                    &[done],
                    &[],
                    &[],
                );
            })
        }?;
        Ok(built)
    }

    /// Memory for a structure that nothing has built yet.
    fn create(
        device: &Device,
        api: &khr::acceleration_structure::Device,
        kind: vk::AccelerationStructureTypeKHR,
        size: u64,
    ) -> Result<Self> {
        let usage = vk::BufferUsageFlags::ACCELERATION_STRUCTURE_STORAGE_KHR
            | vk::BufferUsageFlags::SHADER_DEVICE_ADDRESS;
        let storage = Buffer::new(device, size as usize, usage, Place::Device)?;
        let create = vk::AccelerationStructureCreateInfoKHR::default()
            .buffer(storage.raw())
            .size(size)
            .ty(kind);
        let raw = unsafe { api.create_acceleration_structure(&create, None) }
            .named("vkCreateAccelerationStructureKHR")?;
        Ok(Self(Rc::new(Inner {
            raw,
            storage,
            used: RefCell::default(),
            device: device.0.clone(),
        })))
    }

    /// Where an instance of a top level structure points to.
    pub fn address(&self) -> Result<vk::DeviceAddress> {
        let api = self.0.device.acceleration.as_ref();
        let api = api.ok_or(Error::Unsupported("acceleration structures"))?;
        let info = vk::AccelerationStructureDeviceAddressInfoKHR::default()
            .acceleration_structure(self.0.raw);
        Ok(unsafe { api.get_acceleration_structure_device_address(&info) })
    }

    pub(crate) fn raw(&self) -> vk::AccelerationStructureKHR {
        self.0.raw
    }

    pub(crate) fn device(&self) -> &Rc<DeviceInner> {
        &self.0.device
    }

    /// Bytes in the GPU's memory.
    pub fn size(&self) -> usize {
        self.0.storage.size()
    }
}

/// What must stay the same between the builds of one structure.
#[derive(Clone, Copy, PartialEq, Eq)]
struct Shape {
    kind: vk::GeometryTypeKHR,
    flags: vk::GeometryFlagsKHR,
    format: vk::Format,
    index: vk::IndexType,
    /// Whether the triangles have a matrix of their own.
    turned: bool,
    /// Highest number of a vertex.
    last: u32,
}

impl Shape {
    fn of(geometry: &vk::AccelerationStructureGeometryKHR<'_>) -> Self {
        let mut shape = Self {
            kind: geometry.geometry_type,
            flags: geometry.flags,
            format: vk::Format::UNDEFINED,
            index: vk::IndexType::NONE_KHR,
            turned: false,
            last: 0,
        };
        if geometry.geometry_type == vk::GeometryTypeKHR::TRIANGLES {
            // The type says which one it is.
            let triangles = unsafe { geometry.geometry.triangles };
            shape.format = triangles.vertex_format;
            shape.index = triangles.index_type;
            shape.turned = unsafe { triangles.transform_data.device_address } != 0;
            shape.last = triangles.max_vertex;
        }
        shape
    }
}

/// How a [`DynamicStructure`] gets its new content.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Rebuild {
    /// From nothing. The number of primitives and the indices may change.
    Whole,
    /// From what it has. Only places may change. This costs less, but the more
    /// things move from where they were in the last whole build, the slower rays
    /// get.
    Update,
}

/// A structure that frames build again as things move. While a frame builds it,
/// every earlier use on the same queue has ended, so one is enough for all frames.
/// Buffers that the CPU writes still need one for each frame in flight.
pub struct DynamicStructure {
    structure: AccelerationStructure,
    scratch: Buffer,
    sizes: BuildSizes,
    flags: vk::BuildAccelerationStructureFlagsKHR,
    shape: Shape,
    most: u32,
    /// Shape and number of primitives of the last build.
    built: Cell<Option<(Shape, u32)>>,
}

impl DynamicStructure {
    /// Room for up to `most` primitives like those of `geometry`. The addresses in
    /// it are not read, but whether triangles have a matrix must be right.
    /// `prefer` says whether builds or rays should be fast.
    pub fn new(
        device: &Device,
        prefer: vk::BuildAccelerationStructureFlagsKHR,
        geometry: vk::AccelerationStructureGeometryKHR<'_>,
        most: u32,
    ) -> Result<Self> {
        let api = device.0.acceleration.as_ref();
        let api = api.ok_or(Error::Unsupported("acceleration structures"))?;
        let flags = prefer | vk::BuildAccelerationStructureFlagsKHR::ALLOW_UPDATE;
        let geometries = [geometry];
        let info = asked(flags, &geometries);
        let sizes = needs(api, &info, most);
        Ok(Self {
            scratch: scratch(device, sizes.build.max(sizes.update))?,
            structure: AccelerationStructure::create(device, api, info.ty, sizes.structure)?,
            sizes,
            flags,
            shape: Shape::of(&geometry),
            most,
            built: Cell::new(None),
        })
    }

    /// For sets, and for the instances of other structures. Rays may only reach it
    /// after the first [`Self::record`].
    pub fn structure(&self) -> &AccelerationStructure {
        &self.structure
    }

    /// What the driver asked for, for the most primitives.
    pub fn sizes(&self) -> BuildSizes {
        self.sizes
    }

    /// Whether the next build may be a [`Rebuild::Update`].
    pub fn allows_update(
        &self,
        geometry: &vk::AccelerationStructureGeometryKHR<'_>,
        count: u32,
    ) -> bool {
        self.built.get() == Some((Shape::of(geometry), count))
    }

    /// Build it in a frame, after everything that the frame wrote so far. What
    /// follows sees the new content. It keeps `used`, the structures of its
    /// instances, until the next time, and frames keep those that they need.
    ///
    /// An error leaves the frame as it was. That happens for more primitives than
    /// there is room for, for a geometry of another kind, and for an update that
    /// has more to change than places.
    ///
    /// # Safety
    /// Outside of a render pass. `geometry` must hold device addresses of `count`
    /// valid primitives, which stay as they are until the frame ends, and `used`
    /// must have all structures that they refer to. The frame must run before any
    /// that is recorded later. For an update the indices must be those of the
    /// build before, and no primitive may turn on or off.
    pub unsafe fn record(
        &self,
        frame: &mut Recording,
        how: Rebuild,
        geometry: vk::AccelerationStructureGeometryKHR<'_>,
        count: u32,
        used: &[&AccelerationStructure],
    ) -> Result<()> {
        let inner = &self.structure.0;
        same(&inner.device, frame.device())?;
        for other in used {
            same(&inner.device, &other.0.device)?;
        }
        let shape = Shape::of(&geometry);
        let room = Shape {
            last: self.shape.last,
            ..shape
        };
        if room != self.shape || shape.last > self.shape.last || count > self.most {
            return Err(Error::Unsupported("geometry of a rebuild"));
        }
        if how == Rebuild::Update && !self.allows_update(&geometry, count) {
            return Err(Error::Unsupported("update of another geometry"));
        }
        let api = inner.device.acceleration.as_ref();
        let api = api.ok_or(Error::Unsupported("acceleration structures"))?;
        let geometries = [geometry];
        let mut info = asked(self.flags, &geometries)
            .dst_acceleration_structure(inner.raw)
            .scratch_data(aligned(&self.scratch)?);
        if how == Rebuild::Update {
            info = info
                .mode(vk::BuildAccelerationStructureModeKHR::UPDATE)
                .src_acceleration_structure(inner.raw);
        }
        // Frames that are still running may use what this forgets.
        let new = used.iter().map(|other| other.hold()).collect();
        for held in inner.used.replace(new) {
            frame.hold(held);
        }
        frame.keep(&self.structure);
        frame.keep(&self.scratch);
        type On = vk::PipelineStageFlags;
        type Does = vk::AccessFlags;
        let build = On::ACCELERATION_STRUCTURE_BUILD_KHR;
        // Geometry counts as something that a shader reads. The structure and its
        // scratch may still be in use by an earlier frame.
        let ready = [vk::MemoryBarrier::default()
            .src_access_mask(Does::MEMORY_WRITE)
            .dst_access_mask(
                Does::SHADER_READ
                    | Does::ACCELERATION_STRUCTURE_READ_KHR
                    | Does::ACCELERATION_STRUCTURE_WRITE_KHR,
            )];
        let done = [vk::MemoryBarrier::default()
            .src_access_mask(Does::ACCELERATION_STRUCTURE_WRITE_KHR)
            .dst_access_mask(Does::ACCELERATION_STRUCTURE_READ_KHR)];
        let range = [vk::AccelerationStructureBuildRangeInfoKHR::default().primitive_count(count)];
        let (raw, commands) = frame.raw();
        let none = vk::DependencyFlags::empty();
        unsafe {
            raw.cmd_pipeline_barrier(commands, On::ALL_COMMANDS, build, none, &ready, &[], &[]);
            api.cmd_build_acceleration_structures(commands, &[info], &[&range]);
            raw.cmd_pipeline_barrier(commands, build, On::ALL_COMMANDS, none, &done, &[], &[]);
        }
        self.built.set(Some((shape, count)));
        Ok(())
    }
}
