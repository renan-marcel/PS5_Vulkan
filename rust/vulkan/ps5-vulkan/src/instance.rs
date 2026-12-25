// Copyright (C) 2026 Mihawk-99
// SPDX-License-Identifier: GPL-3.0-or-later
use crate::{Error, Result, error::Named, required};
use alloc::{rc::Rc, vec::Vec};
use ash::{ext, khr, vk};
use core::{cell::Cell, ffi::CStr};

/// Where the images go.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Output {
    /// A display through `VK_KHR_display`.
    Display,
    /// Nowhere, through `VK_EXT_headless_surface`. For tests on a PC.
    Headless,
}

pub(crate) struct InstanceInner {
    pub raw: ash::Instance,
    pub surface: khr::surface::Instance,
    pub display: Option<khr::display::Instance>,
    pub headless: Option<ext::headless_surface::Instance>,
    retained: Cell<bool>,
}

impl InstanceInner {
    pub fn retained(&self) -> bool {
        self.retained.get()
    }

    /// Stop releasing objects. The GPU may still use some of them, and their
    /// parents must outlive them.
    pub fn retain(&self) {
        self.retained.set(true);
    }
}

impl Drop for InstanceInner {
    fn drop(&mut self) {
        if !self.retained() {
            // Every child holds a reference, so none is left.
            unsafe { self.raw.destroy_instance(None) };
        }
    }
}

pub(crate) fn has(list: &[vk::ExtensionProperties], name: &CStr) -> bool {
    list.iter()
        .any(|item| item.extension_name_as_c_str() == Ok(name))
}

/// The connection to the driver.
pub struct Instance(Rc<InstanceInner>);

impl Instance {
    /// Connect to the driver behind `lookup`.
    ///
    /// # Safety
    /// `lookup` must be the `vkGetInstanceProcAddr` of a Vulkan implementation
    /// that stays loaded until the process ends.
    pub unsafe fn new(
        lookup: vk::PFN_vkGetInstanceProcAddr,
        application: &CStr,
        output: Output,
    ) -> Result<Self> {
        let global = [
            c"vkEnumerateInstanceExtensionProperties",
            c"vkCreateInstance",
        ];
        for name in global {
            if unsafe { lookup(vk::Instance::null(), name.as_ptr()) }.is_none() {
                return Err(Error::MissingFunction(name));
            }
        }
        let entry = unsafe {
            ash::Entry::from_static_fn(ash::StaticFn {
                get_instance_proc_addr: lookup,
            })
        };
        let available = unsafe { entry.enumerate_instance_extension_properties(None) }
            .named("vkEnumerateInstanceExtensionProperties")?;
        let (extension, functions) = match output {
            Output::Display => (khr::display::NAME, required::DISPLAY),
            Output::Headless => (ext::headless_surface::NAME, required::HEADLESS),
        };
        for name in [khr::surface::NAME, extension] {
            if !has(&available, name) {
                return Err(Error::MissingExtension(name));
            }
        }
        let app = vk::ApplicationInfo::default()
            .application_name(application)
            .api_version(vk::make_api_version(0, 1, 4, 0));
        let extensions = [khr::surface::NAME.as_ptr(), extension.as_ptr()];
        let info = vk::InstanceCreateInfo::default()
            .application_info(&app)
            .enabled_extension_names(&extensions);
        let raw = unsafe { entry.create_instance(&info, None) }.named("vkCreateInstance")?;
        for name in required::INSTANCE.iter().chain(functions) {
            if unsafe { lookup(raw.handle(), name.as_ptr()) }.is_none() {
                // The list starts with the destructor. Without it, leave the instance.
                if *name != required::INSTANCE[0] {
                    unsafe { raw.destroy_instance(None) };
                }
                return Err(Error::MissingFunction(name));
            }
        }
        Ok(Self(Rc::new(InstanceInner {
            surface: khr::surface::Instance::new(&entry, &raw),
            display: (output == Output::Display).then(|| khr::display::Instance::new(&entry, &raw)),
            headless: (output == Output::Headless)
                .then(|| ext::headless_surface::Instance::new(&entry, &raw)),
            raw,
            retained: Cell::new(false),
        })))
    }

    /// The first physical device. The console has one.
    pub fn physical_device(&self) -> Result<PhysicalDevice> {
        let list = unsafe { self.0.raw.enumerate_physical_devices() }
            .named("vkEnumeratePhysicalDevices")?;
        let raw = *list.first().ok_or(Error::Unsupported("physical device"))?;
        Ok(PhysicalDevice {
            raw,
            instance: self.0.clone(),
        })
    }

    /// True once completion of some work is unknown. From then on no object of
    /// this instance is released, and the process should end.
    pub fn retained(&self) -> bool {
        self.0.retained()
    }

    /// Release the instance. Returns false if another object still holds it.
    pub fn close(self) -> bool {
        Rc::into_inner(self.0).is_some()
    }
}

/// A GPU.
#[derive(Clone)]
pub struct PhysicalDevice {
    pub(crate) raw: vk::PhysicalDevice,
    pub(crate) instance: Rc<InstanceInner>,
}

/// A resolution and refresh rate offered by the display.
pub struct DisplayMode {
    pub(crate) raw: vk::DisplayModeKHR,
    pub(crate) instance: Rc<InstanceInner>,
    /// Visible area.
    pub extent: vk::Extent2D,
    /// Refresh rate in millihertz.
    pub refresh: u32,
}

impl PhysicalDevice {
    /// See [`Instance::retained`].
    pub fn retained(&self) -> bool {
        self.instance.retained()
    }

    /// Name, version, vendor and limits.
    pub fn properties(&self) -> vk::PhysicalDeviceProperties {
        unsafe { self.instance.raw.get_physical_device_properties(self.raw) }
    }

    /// Fill in the structures chained to `out`. Those of extensions that the driver
    /// lacks stay as they are.
    pub fn more_properties(&self, out: &mut vk::PhysicalDeviceProperties2<'_>) {
        let api = &self.instance.raw;
        unsafe { api.get_physical_device_properties2(self.raw, out) };
    }

    /// Its heaps and types of memory.
    pub fn memory_kinds(&self) -> vk::PhysicalDeviceMemoryProperties {
        let api = &self.instance.raw;
        unsafe { api.get_physical_device_memory_properties(self.raw) }
    }

    /// Fill in the supported features, including the structures chained to `out`.
    pub fn features(&self, out: &mut vk::PhysicalDeviceFeatures2<'_>) {
        let api = &self.instance.raw;
        unsafe { api.get_physical_device_features2(self.raw, out) };
    }

    /// What images of this format can do with the optimal layout.
    pub fn format_features(&self, format: vk::Format) -> vk::FormatFeatureFlags {
        let api = &self.instance.raw;
        unsafe { api.get_physical_device_format_properties(self.raw, format) }
            .optimal_tiling_features
    }

    /// Modes of the first display.
    pub fn display_modes(&self) -> Result<Vec<DisplayMode>> {
        let api = self
            .instance
            .display
            .as_ref()
            .ok_or(Error::MissingExtension(khr::display::NAME))?;
        let displays = unsafe { api.get_physical_device_display_properties(self.raw) }
            .named("vkGetPhysicalDeviceDisplayPropertiesKHR")?;
        let display = displays.first().ok_or(Error::Unsupported("display"))?;
        let modes = unsafe { api.get_display_mode_properties(self.raw, display.display) }
            .named("vkGetDisplayModePropertiesKHR")?;
        Ok(modes
            .iter()
            .filter(|mode| mode.display_mode != vk::DisplayModeKHR::null())
            .map(|mode| DisplayMode {
                raw: mode.display_mode,
                instance: self.instance.clone(),
                extent: mode.parameters.visible_region,
                refresh: mode.parameters.refresh_rate,
            })
            .collect())
    }
}
