// Copyright (C) 2026 Mihawk-99
// SPDX-License-Identifier: GPL-3.0-or-later
//! Geometry arranged for tracing rays.
use crate::{
    Buffer, Device, Error, Held, Object, Place, Result,
    device::{DeviceInner, same},
    error::Named,
};
use alloc::{rc::Rc, vec::Vec};
use ash::vk;

/// No device asks for more, by the Vulkan specification.
const SCRATCH_ALIGNMENT: u64 = 256;

struct Inner {
    raw: vk::AccelerationStructureKHR,
    storage: Buffer,
    /// What the structure points to.
    _used: Vec<Held>,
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
        let kind = match geometry.geometry_type {
            vk::GeometryTypeKHR::INSTANCES => vk::AccelerationStructureTypeKHR::TOP_LEVEL,
            _ => vk::AccelerationStructureTypeKHR::BOTTOM_LEVEL,
        };
        let geometries = [geometry];
        let info = vk::AccelerationStructureBuildGeometryInfoKHR::default()
            .ty(kind)
            .flags(vk::BuildAccelerationStructureFlagsKHR::PREFER_FAST_TRACE)
            .mode(vk::BuildAccelerationStructureModeKHR::BUILD)
            .geometries(&geometries);
        let mut sizes = vk::AccelerationStructureBuildSizesInfoKHR::default();
        unsafe {
            let place = vk::AccelerationStructureBuildTypeKHR::DEVICE;
            api.get_acceleration_structure_build_sizes(place, &info, &[count], &mut sizes);
        }
        let address = vk::BufferUsageFlags::SHADER_DEVICE_ADDRESS;
        let storage = Buffer::new(
            device,
            sizes.acceleration_structure_size as usize,
            vk::BufferUsageFlags::ACCELERATION_STRUCTURE_STORAGE_KHR | address,
            Place::Device,
        )?;
        let scratch = Buffer::new(
            device,
            (sizes.build_scratch_size + SCRATCH_ALIGNMENT) as usize,
            vk::BufferUsageFlags::STORAGE_BUFFER | address,
            Place::Device,
        )?;
        let create = vk::AccelerationStructureCreateInfoKHR::default()
            .buffer(storage.raw())
            .size(sizes.acceleration_structure_size)
            .ty(kind);
        let raw = unsafe { api.create_acceleration_structure(&create, None) }
            .named("vkCreateAccelerationStructureKHR")?;
        let built = Self(Rc::new(Inner {
            raw,
            storage,
            _used: used.iter().map(|other| other.hold()).collect(),
            device: device.0.clone(),
        }));
        let info = info
            .dst_acceleration_structure(raw)
            .scratch_data(vk::DeviceOrHostAddressKHR {
                device_address: scratch.address()?.next_multiple_of(SCRATCH_ALIGNMENT),
            });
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
