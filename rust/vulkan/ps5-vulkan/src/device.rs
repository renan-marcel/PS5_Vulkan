// Copyright (C) 2026 Mihawk-99
// SPDX-License-Identifier: GPL-3.0-or-later
use crate::{
    Error, PhysicalDevice, Result,
    error::Named,
    instance::{InstanceInner, has},
    required,
};
use alloc::{rc::Rc, vec::Vec};
use ash::{khr, vk};
use core::{cell::Cell, ffi::CStr, ops::Deref};

/// Vulkan memory that this crate's objects hold. The driver's own memory and
/// that of swapchain images are not in it.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Memory {
    /// Bytes in use.
    pub bytes: u64,
    /// The most bytes in use so far.
    pub peak: u64,
    /// Number of allocations in use.
    pub allocations: u32,
}

pub(crate) struct DeviceInner {
    pub raw: ash::Device,
    pub swapchain: khr::swapchain::Device,
    /// Present if its extension is enabled.
    pub acceleration: Option<khr::acceleration_structure::Device>,
    pub tracing: Option<khr::ray_tracing_pipeline::Device>,
    /// Whether buffers have addresses.
    pub addresses: bool,
    pub queue: vk::Queue,
    pub family: u32,
    /// Memory types that are both host visible and coherent.
    pub host_types: u32,
    /// Memory types close to the GPU.
    pub local_types: u32,
    pub timestamp_bits: u32,
    pub timestamp_period: f32,
    pub memory: Cell<Memory>,
    pub physical: PhysicalDevice,
}

impl DeviceInner {
    /// Count an allocation that succeeded.
    pub fn took(&self, bytes: u64) {
        let mut memory = self.memory.get();
        memory.bytes += bytes;
        memory.allocations += 1;
        memory.peak = memory.peak.max(memory.bytes);
        self.memory.set(memory);
    }

    /// Free memory that [`took`](Self::took) counted.
    ///
    /// # Safety
    /// Nothing may use the memory anymore.
    pub unsafe fn free(&self, memory: vk::DeviceMemory, bytes: u64) {
        unsafe { self.raw.free_memory(memory, None) };
        let mut now = self.memory.get();
        now.bytes -= bytes;
        now.allocations -= 1;
        self.memory.set(now);
    }

    pub fn instance(&self) -> &Rc<InstanceInner> {
        &self.physical.instance
    }

    /// Wait for the queue. On failure, nothing is released from here on.
    pub fn wait_idle(&self) -> Result<()> {
        unsafe { self.raw.device_wait_idle() }
            .named("vkDeviceWaitIdle")
            .inspect_err(|_| self.instance().retain())
    }

    /// Release child objects unless some work may still be running.
    pub fn release(&self, destroy: impl FnOnce(&ash::Device)) {
        if !self.instance().retained() {
            destroy(&self.raw);
        }
    }
}

impl Drop for DeviceInner {
    fn drop(&mut self) {
        // Each frame proved its own completion before letting go of the device.
        self.release(|raw| unsafe { raw.destroy_device(None) });
    }
}

/// Whether the features ask for addresses of buffers.
fn wants_addresses(features: &vk::PhysicalDeviceFeatures2<'_>) -> bool {
    let mut next = features
        .p_next
        .cast_const()
        .cast::<vk::BaseInStructure<'_>>();
    // Each structure in the chain is alive and starts with its type.
    while let Some(item) = unsafe { next.as_ref() } {
        let on = match item.s_type {
            vk::StructureType::PHYSICAL_DEVICE_VULKAN_1_2_FEATURES => unsafe {
                (*next.cast::<vk::PhysicalDeviceVulkan12Features<'_>>()).buffer_device_address
            },
            vk::StructureType::PHYSICAL_DEVICE_BUFFER_DEVICE_ADDRESS_FEATURES => unsafe {
                (*next.cast::<vk::PhysicalDeviceBufferDeviceAddressFeatures<'_>>())
                    .buffer_device_address
            },
            _ => vk::FALSE,
        };
        if on == vk::TRUE {
            return true;
        }
        next = item.p_next;
    }
    false
}

/// A logical device with one graphics queue.
///
/// Objects are neither `Send` nor `Sync`, which satisfies Vulkan's external
/// synchronization rules.
///
/// ```compile_fail,E0277
/// fn send<T: Send>() {}
/// send::<ps5_vulkan::Device>();
/// ```
#[derive(Clone)]
pub struct Device(pub(crate) Rc<DeviceInner>);

impl Deref for Device {
    type Target = PhysicalDevice;
    fn deref(&self) -> &PhysicalDevice {
        &self.0.physical
    }
}

impl Device {
    /// Create a device with `VK_KHR_swapchain` and the first graphics queue.
    pub fn new(physical: &PhysicalDevice) -> Result<Self> {
        Self::with_features(physical, &[], &mut vk::PhysicalDeviceFeatures2::default())
    }

    /// Like [`new`](Self::new), with more extensions and features. Ask
    /// [`PhysicalDevice::features`] first: the driver refuses what it lacks.
    pub fn with_features(
        physical: &PhysicalDevice,
        extensions: &[&'static CStr],
        features: &mut vk::PhysicalDeviceFeatures2<'_>,
    ) -> Result<Self> {
        let instance = &physical.instance;
        let api = &instance.raw;
        let families = unsafe { api.get_physical_device_queue_family_properties(physical.raw) };
        let (family, queue) = (0u32..)
            .zip(&families)
            .find(|(_, f)| f.queue_count > 0 && f.queue_flags.contains(vk::QueueFlags::GRAPHICS))
            .ok_or(Error::Unsupported("graphics queue"))?;
        let available = unsafe { api.enumerate_device_extension_properties(physical.raw) }
            .named("vkEnumerateDeviceExtensionProperties")?;
        let names = || {
            [khr::swapchain::NAME]
                .into_iter()
                .chain(extensions.iter().copied())
        };
        if let Some(name) = names().find(|name| !has(&available, name)) {
            return Err(Error::MissingExtension(name));
        }
        let memory = physical.memory_kinds();
        let types = |wanted| {
            (memory.memory_types_as_slice().iter().enumerate())
                .filter(|(_, kind)| kind.property_flags.contains(wanted))
                .fold(0, |mask, (i, _)| mask | 1 << i)
        };

        let queues = [vk::DeviceQueueCreateInfo::default()
            .queue_family_index(family)
            .queue_priorities(&[1.0])];
        let enabled: Vec<_> = names().map(CStr::as_ptr).collect();
        let acceleration = extensions.contains(&khr::acceleration_structure::NAME);
        // Acceleration structures need them, and other uses ask for them.
        let addresses = acceleration || wants_addresses(features);
        let info = vk::DeviceCreateInfo::default()
            .queue_create_infos(&queues)
            .enabled_extension_names(&enabled)
            .push_next(features);
        let raw =
            unsafe { api.create_device(physical.raw, &info, None) }.named("vkCreateDevice")?;
        let tracing = extensions.contains(&khr::ray_tracing_pipeline::NAME);
        let more = |wanted: bool, names: &'static [&'static CStr]| match wanted {
            true => names,
            false => &[],
        };
        let more = [
            more(addresses, required::ADDRESSES),
            more(acceleration, required::ACCELERATION),
            more(tracing, required::TRACING),
        ];
        for name in required::DEVICE.iter().chain(more.into_iter().flatten()) {
            if unsafe { api.get_device_proc_addr(raw.handle(), name.as_ptr()) }.is_none() {
                if *name == required::DEVICE[0] {
                    // The device cannot be destroyed, so the instance has to stay.
                    instance.retain();
                } else {
                    unsafe { raw.destroy_device(None) };
                }
                return Err(Error::MissingFunction(name));
            }
        }
        let limits = physical.properties().limits;
        let inner = DeviceInner {
            queue: unsafe { raw.get_device_queue(family, 0) },
            swapchain: khr::swapchain::Device::new(api, &raw),
            acceleration: acceleration.then(|| khr::acceleration_structure::Device::new(api, &raw)),
            tracing: tracing.then(|| khr::ray_tracing_pipeline::Device::new(api, &raw)),
            addresses,
            raw,
            family,
            host_types: types(
                vk::MemoryPropertyFlags::HOST_VISIBLE | vk::MemoryPropertyFlags::HOST_COHERENT,
            ),
            local_types: types(vk::MemoryPropertyFlags::DEVICE_LOCAL),
            timestamp_bits: queue.timestamp_valid_bits,
            timestamp_period: limits.timestamp_period,
            memory: Cell::default(),
            physical: physical.clone(),
        };
        if inner.queue == vk::Queue::null() {
            return Err(Error::Unsupported("graphics queue"));
        }
        Ok(Self(Rc::new(inner)))
    }

    /// Vulkan's own functions, for commands that this crate does not wrap.
    pub fn raw(&self) -> &ash::Device {
        &self.0.raw
    }

    /// Load the functions of an extension, such as `ash::ext::mesh_shader`.
    /// They work while the device lives and only if the extension is enabled.
    pub fn load<T>(&self, functions: impl FnOnce(&ash::Instance, &ash::Device) -> T) -> T {
        functions(&self.0.instance().raw, &self.0.raw)
    }

    /// The memory of the objects that live now.
    pub fn memory(&self) -> Memory {
        self.0.memory.get()
    }

    /// Index of the queue family in use.
    pub fn queue_family(&self) -> u32 {
        self.0.family
    }

    /// Wait until the GPU is idle. If that fails, nothing is released anymore.
    pub fn wait_idle(&self) -> Result<()> {
        self.0.wait_idle()
    }

    /// Release the device. Returns false if another object still holds it.
    pub fn close(self) -> bool {
        Rc::into_inner(self.0).is_some()
    }

    pub(crate) fn same(&self, other: &Rc<DeviceInner>) -> Result<()> {
        same(&self.0, other)
    }
}

pub(crate) fn same(a: &Rc<DeviceInner>, b: &Rc<DeviceInner>) -> Result<()> {
    if Rc::ptr_eq(a, b) {
        Ok(())
    } else {
        Err(Error::Unsupported("objects of different devices"))
    }
}
