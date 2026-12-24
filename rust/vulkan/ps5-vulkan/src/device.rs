// Copyright (C) 2026 Mihawk-99
// SPDX-License-Identifier: GPL-3.0-or-later
use crate::{
    Error, PhysicalDevice, Result,
    error::Named,
    instance::{InstanceInner, has},
    required,
};
use alloc::rc::Rc;
use ash::{khr, vk};
use core::ops::Deref;

pub(crate) struct DeviceInner {
    pub raw: ash::Device,
    pub swapchain: khr::swapchain::Device,
    pub queue: vk::Queue,
    pub family: u32,
    /// Memory types that are both host visible and coherent.
    pub host_types: u32,
    pub timestamp_bits: u32,
    pub timestamp_period: f32,
    pub physical: PhysicalDevice,
}

impl DeviceInner {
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
        let instance = &physical.instance;
        let api = &instance.raw;
        let families = unsafe { api.get_physical_device_queue_family_properties(physical.raw) };
        let (family, queue) = (0u32..)
            .zip(&families)
            .find(|(_, f)| f.queue_count > 0 && f.queue_flags.contains(vk::QueueFlags::GRAPHICS))
            .ok_or(Error::Unsupported("graphics queue"))?;
        let available = unsafe { api.enumerate_device_extension_properties(physical.raw) }
            .named("vkEnumerateDeviceExtensionProperties")?;
        if !has(&available, khr::swapchain::NAME) {
            return Err(Error::MissingExtension(khr::swapchain::NAME));
        }
        let memory = unsafe { api.get_physical_device_memory_properties(physical.raw) };
        let wanted = vk::MemoryPropertyFlags::HOST_VISIBLE | vk::MemoryPropertyFlags::HOST_COHERENT;
        let host_types = memory
            .memory_types_as_slice()
            .iter()
            .enumerate()
            .filter(|(_, kind)| kind.property_flags.contains(wanted))
            .fold(0, |mask, (i, _)| mask | 1 << i);

        let queues = [vk::DeviceQueueCreateInfo::default()
            .queue_family_index(family)
            .queue_priorities(&[1.0])];
        let extensions = [khr::swapchain::NAME.as_ptr()];
        let info = vk::DeviceCreateInfo::default()
            .queue_create_infos(&queues)
            .enabled_extension_names(&extensions);
        let raw =
            unsafe { api.create_device(physical.raw, &info, None) }.named("vkCreateDevice")?;
        for name in required::DEVICE {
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
            raw,
            family,
            host_types,
            timestamp_bits: queue.timestamp_valid_bits,
            timestamp_period: limits.timestamp_period,
            physical: physical.clone(),
        };
        if inner.queue == vk::Queue::null() {
            return Err(Error::Unsupported("graphics queue"));
        }
        Ok(Self(Rc::new(inner)))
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
