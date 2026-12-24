// Copyright (C) 2026 Mihawk-99
// SPDX-License-Identifier: GPL-3.0-or-later
use crate::{
    Device, DisplayMode, Error, PhysicalDevice, Result, device::DeviceInner, error::Named,
    instance::InstanceInner,
};
use alloc::{rc::Rc, vec::Vec};
use ash::{ext, khr, vk};

pub(crate) struct SurfaceInner {
    pub raw: vk::SurfaceKHR,
    pub instance: Rc<InstanceInner>,
}

impl Drop for SurfaceInner {
    fn drop(&mut self) {
        if !self.instance.retained() {
            unsafe { self.instance.surface.destroy_surface(self.raw, None) };
        }
    }
}

/// The place where images are shown.
pub struct Surface(pub(crate) Rc<SurfaceInner>);

impl Surface {
    /// Cover the first plane of the display in the given mode.
    pub fn display(mode: &DisplayMode) -> Result<Self> {
        let api = mode
            .instance
            .display
            .as_ref()
            .ok_or(Error::MissingExtension(khr::display::NAME))?;
        let info = vk::DisplaySurfaceCreateInfoKHR::default()
            .display_mode(mode.raw)
            .transform(vk::SurfaceTransformFlagsKHR::IDENTITY)
            .alpha_mode(vk::DisplayPlaneAlphaFlagsKHR::OPAQUE)
            .image_extent(mode.extent);
        let raw = unsafe { api.create_display_plane_surface(&info, None) }
            .named("vkCreateDisplayPlaneSurfaceKHR")?;
        Ok(Self::own(raw, &mode.instance))
    }

    /// Present without a display.
    pub fn headless(physical: &PhysicalDevice) -> Result<Self> {
        let api = physical
            .instance
            .headless
            .as_ref()
            .ok_or(Error::MissingExtension(ext::headless_surface::NAME))?;
        let info = vk::HeadlessSurfaceCreateInfoEXT::default();
        let raw = unsafe { api.create_headless_surface(&info, None) }
            .named("vkCreateHeadlessSurfaceEXT")?;
        Ok(Self::own(raw, &physical.instance))
    }

    fn own(raw: vk::SurfaceKHR, instance: &Rc<InstanceInner>) -> Self {
        Self(Rc::new(SurfaceInner {
            raw,
            instance: instance.clone(),
        }))
    }

    fn check(&self, device: &Device) -> Result<()> {
        if Rc::ptr_eq(&self.0.instance, device.0.instance()) {
            Ok(())
        } else {
            Err(Error::Unsupported("objects of different instances"))
        }
    }

    /// Whether the device's queue can present here.
    pub fn supported(&self, device: &Device) -> Result<bool> {
        self.check(device)?;
        unsafe {
            self.0.instance.surface.get_physical_device_surface_support(
                device.raw,
                device.0.family,
                self.0.raw,
            )
        }
        .named("vkGetPhysicalDeviceSurfaceSupportKHR")
    }

    /// Size, image count and usage limits.
    pub fn capabilities(&self, device: &Device) -> Result<vk::SurfaceCapabilitiesKHR> {
        self.check(device)?;
        let api = &self.0.instance.surface;
        unsafe { api.get_physical_device_surface_capabilities(device.raw, self.0.raw) }
            .named("vkGetPhysicalDeviceSurfaceCapabilitiesKHR")
    }

    /// Supported pixel formats.
    pub fn formats(&self, device: &Device) -> Result<Vec<vk::SurfaceFormatKHR>> {
        self.check(device)?;
        let api = &self.0.instance.surface;
        unsafe { api.get_physical_device_surface_formats(device.raw, self.0.raw) }
            .named("vkGetPhysicalDeviceSurfaceFormatsKHR")
    }

    /// Supported presentation modes.
    pub fn present_modes(&self, device: &Device) -> Result<Vec<vk::PresentModeKHR>> {
        self.check(device)?;
        let api = &self.0.instance.surface;
        unsafe { api.get_physical_device_surface_present_modes(device.raw, self.0.raw) }
            .named("vkGetPhysicalDeviceSurfacePresentModesKHR")
    }
}

/// What a [`Swapchain`] is made of. Presentation is always FIFO.
#[derive(Clone, Copy)]
pub struct SwapchainInfo {
    /// Pixel format and color space, from [`Surface::formats`].
    pub format: vk::SurfaceFormatKHR,
    /// Image size.
    pub extent: vk::Extent2D,
    /// Image usage. Must include drawing.
    pub usage: vk::ImageUsageFlags,
    /// Fewest images wanted. The surface may ask for more.
    pub images: u32,
}

pub(crate) struct SwapchainInner {
    pub raw: vk::SwapchainKHR,
    pub images: Vec<vk::Image>,
    /// One semaphore per image, signaled when it can be shown.
    pub ready: Vec<vk::Semaphore>,
    pub info: SwapchainInfo,
    pub device: Rc<DeviceInner>,
    surface: Rc<SurfaceInner>,
}

impl Drop for SwapchainInner {
    fn drop(&mut self) {
        // Presentation has no fence of its own, so wait for the whole queue.
        if self.device.instance().retained() || self.device.wait_idle().is_err() {
            return;
        }
        for &semaphore in &self.ready {
            unsafe { self.device.raw.destroy_semaphore(semaphore, None) };
        }
        // The images belong to the swapchain and are never destroyed directly.
        unsafe { self.device.swapchain.destroy_swapchain(self.raw, None) };
    }
}

/// The images shown on a [`Surface`].
pub struct Swapchain(pub(crate) Rc<SwapchainInner>);

impl Swapchain {
    /// Create a swapchain for a surface that has none.
    pub fn new(device: &Device, surface: &Surface, info: &SwapchainInfo) -> Result<Self> {
        Self::create(device, surface, info, vk::SwapchainKHR::null())
    }

    /// Wait for the GPU and create a replacement. The old swapchain cannot
    /// present anymore, and goes away with the last object that uses it.
    pub fn recreate(self, surface: &Surface, info: &SwapchainInfo) -> Result<Self> {
        if !Rc::ptr_eq(&self.0.surface, &surface.0) {
            return Err(Error::Unsupported("replacement on another surface"));
        }
        let device = Device(self.0.device.clone());
        device.wait_idle()?;
        Self::create(&device, surface, info, self.0.raw)
    }

    fn create(
        device: &Device,
        surface: &Surface,
        info: &SwapchainInfo,
        old: vk::SwapchainKHR,
    ) -> Result<Self> {
        if !surface.supported(device)? {
            return Err(Error::Unsupported("presentation queue"));
        }
        let format = info.format;
        let offered = surface.formats(device)?;
        if !offered
            .iter()
            .any(|f| f.format == format.format && f.color_space == format.color_space)
        {
            return Err(Error::Unsupported("swapchain format"));
        }
        let caps = surface.capabilities(device)?;
        let vk::Extent2D { width, height } = info.extent;
        let fits = caps.min_image_extent.width <= width
            && caps.min_image_extent.height <= height
            && caps.max_image_extent.width >= width
            && caps.max_image_extent.height >= height
            && (caps.current_extent.width == u32::MAX || caps.current_extent == info.extent);
        if !fits {
            return Err(Error::Unsupported("swapchain extent"));
        }
        if !info.usage.contains(vk::ImageUsageFlags::COLOR_ATTACHMENT)
            || !caps.supported_usage_flags.contains(info.usage)
            || !caps
                .supported_transforms
                .contains(vk::SurfaceTransformFlagsKHR::IDENTITY)
            || !caps
                .supported_composite_alpha
                .contains(vk::CompositeAlphaFlagsKHR::OPAQUE)
        {
            return Err(Error::Unsupported("swapchain usage"));
        }
        let images = info.images.max(caps.min_image_count);
        if caps.max_image_count != 0 && images > caps.max_image_count {
            return Err(Error::Unsupported("swapchain image count"));
        }
        let create = vk::SwapchainCreateInfoKHR::default()
            .surface(surface.0.raw)
            .min_image_count(images)
            .image_format(info.format.format)
            .image_color_space(info.format.color_space)
            .image_extent(info.extent)
            .image_array_layers(1)
            .image_usage(info.usage)
            .pre_transform(vk::SurfaceTransformFlagsKHR::IDENTITY)
            .composite_alpha(vk::CompositeAlphaFlagsKHR::OPAQUE)
            .present_mode(vk::PresentModeKHR::FIFO)
            .clipped(true)
            .old_swapchain(old);
        let api = &device.0;
        let raw = unsafe { api.swapchain.create_swapchain(&create, None) }
            .named("vkCreateSwapchainKHR")?;
        // Owned from here on, so an error below releases what exists.
        let mut inner = SwapchainInner {
            raw,
            images: Vec::new(),
            ready: Vec::new(),
            info: *info,
            device: device.0.clone(),
            surface: surface.0.clone(),
        };
        inner.images =
            unsafe { api.swapchain.get_swapchain_images(raw) }.named("vkGetSwapchainImagesKHR")?;
        if inner.images.len() < images as usize {
            return Err(Error::Unsupported("swapchain image count"));
        }
        for _ in 0..inner.images.len() {
            let info = vk::SemaphoreCreateInfo::default();
            let semaphore =
                unsafe { api.raw.create_semaphore(&info, None) }.named("vkCreateSemaphore")?;
            inner.ready.push(semaphore);
        }
        Ok(Self(Rc::new(inner)))
    }

    /// Number of images.
    pub fn len(&self) -> usize {
        self.0.images.len()
    }

    /// Always false. A swapchain has at least one image.
    pub fn is_empty(&self) -> bool {
        self.0.images.is_empty()
    }

    /// Borrow an image. It cannot outlive the swapchain:
    ///
    /// ```
    /// fn size(chain: ps5_vulkan::Swapchain) -> Option<u32> {
    ///     let width = chain.image(0)?.extent().width;
    ///     drop(chain);
    ///     Some(width)
    /// }
    /// ```
    /// ```compile_fail,E0505
    /// fn size(chain: ps5_vulkan::Swapchain) -> Option<u32> {
    ///     let image = chain.image(0)?;
    ///     drop(chain);
    ///     Some(image.extent().width)
    /// }
    /// ```
    pub fn image(&self, index: usize) -> Option<SwapchainImage<'_>> {
        let raw = *self.0.images.get(index)?;
        Some(SwapchainImage {
            raw,
            chain: &self.0,
        })
    }
}

/// An image owned by a [`Swapchain`].
#[derive(Clone, Copy)]
pub struct SwapchainImage<'a> {
    pub(crate) raw: vk::Image,
    pub(crate) chain: &'a Rc<SwapchainInner>,
}

impl SwapchainImage<'_> {
    /// Image size.
    pub fn extent(&self) -> vk::Extent2D {
        self.chain.info.extent
    }

    /// Pixel format.
    pub fn format(&self) -> vk::Format {
        self.chain.info.format.format
    }
}
