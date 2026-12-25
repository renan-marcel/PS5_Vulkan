// Copyright (C) 2026 Mihawk-99
// SPDX-License-Identifier: GPL-3.0-or-later
use crate::{Device, Error, PhysicalDevice, Result, device::DeviceInner, error::Named};
use alloc::{rc::Rc, vec::Vec};
use ash::vk;

/// Bytes of the header that every driver writes first.
const HEADER: usize = 32;

struct CacheInner {
    raw: vk::PipelineCache,
    device: Rc<DeviceInner>,
}

impl Drop for CacheInner {
    fn drop(&mut self) {
        self.device
            .release(|raw| unsafe { raw.destroy_pipeline_cache(self.raw, None) });
    }
}

/// Compiled code that later pipelines can use again.
#[derive(Clone)]
pub struct PipelineCache(Rc<CacheInner>);

impl PipelineCache {
    /// Create an empty cache.
    pub fn new(device: &Device) -> Result<Self> {
        Self::create(device, &[])
    }

    /// Whether `data` says that it comes from this GPU and this build of the
    /// driver. It does not tell whether the rest is intact.
    pub fn fits(gpu: &PhysicalDevice, data: &[u8]) -> bool {
        let found = gpu.properties();
        let word = |at: usize| {
            let bytes = data.get(at..at + 4)?.try_into().ok()?;
            Some(u32::from_le_bytes(bytes))
        };
        word(0).is_some_and(|size| (HEADER..=data.len()).contains(&(size as usize)))
            && word(4) == Some(vk::PipelineCacheHeaderVersion::ONE.as_raw() as u32)
            && word(8) == Some(found.vendor_id)
            && word(12) == Some(found.device_id)
            && data.get(16..HEADER) == Some(&found.pipeline_cache_uuid[..])
    }

    /// Create a cache with what [`PipelineCache::data`] gave. Fails if it does
    /// not [fit](PipelineCache::fits).
    ///
    /// # Safety
    /// `data` must be unchanged since then. Drivers trust what follows the
    /// header, so keep a checksum with data that was stored.
    pub unsafe fn load(device: &Device, data: &[u8]) -> Result<Self> {
        if !Self::fits(&device.0.physical, data) {
            return Err(Error::Unsupported("pipeline cache data"));
        }
        Self::create(device, data)
    }

    fn create(device: &Device, data: &[u8]) -> Result<Self> {
        let info = vk::PipelineCacheCreateInfo::default().initial_data(data);
        let raw = unsafe { device.0.raw.create_pipeline_cache(&info, None) }
            .named("vkCreatePipelineCache")?;
        Ok(Self(Rc::new(CacheInner {
            raw,
            device: device.0.clone(),
        })))
    }

    /// What it holds now, to load it later.
    pub fn data(&self) -> Result<Vec<u8>> {
        unsafe { self.0.device.raw.get_pipeline_cache_data(self.0.raw) }
            .named("vkGetPipelineCacheData")
    }

    pub(crate) fn raw(&self) -> vk::PipelineCache {
        self.0.raw
    }

    pub(crate) fn device(&self) -> &Rc<DeviceInner> {
        &self.0.device
    }
}
