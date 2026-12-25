// Copyright (C) 2026 Mihawk-99
// SPDX-License-Identifier: GPL-3.0-or-later
//! A Vulkan driver for tests. It has no GPU.
//!
//! It records every object and complains about wrong destruction order, double
//! destruction, leaks and objects destroyed while in use. Any call that can
//! fail may be told to fail. The state belongs to the calling thread, so tests
//! run in parallel.

use ash::vk::{self, Handle};
use std::cell::{Cell, RefCell};
use std::collections::BTreeMap;
use std::ffi::{CStr, c_char, c_void};

/// Size of the display and of the headless surface used by the tests.
pub const EXTENT: vk::Extent2D = vk::Extent2D {
    width: 1920,
    height: 1080,
};

/// How the driver behaves. Set it with [`reset`].
#[derive(Clone, Default)]
pub struct Plan {
    /// Fail the call with this index, counted over the calls that can fail.
    pub fail: Option<(usize, vk::Result)>,
    /// Function reported as absent.
    pub missing: Option<&'static CStr>,
    /// Extension reported as absent.
    pub without: Option<&'static CStr>,
    /// The GPU never finishes.
    pub hang: bool,
    /// Every wait and fence query reports a lost device after this many submissions.
    pub lost_after: Option<usize>,
    /// Report a suboptimal swapchain on this acquisition, counted from zero.
    pub suboptimal: Option<usize>,
    /// Corrupt this pixel of the copies, counted from zero over all of them.
    pub corrupt: Option<usize>,
    /// Refresh rate of the only display mode, in millihertz. Zero means 60 Hz.
    pub refresh: u32,
    /// The queues cannot measure time.
    pub timeless: bool,
}

struct Object {
    kind: &'static str,
    parents: Vec<u64>,
    busy: bool,
}

/// The drawing kept for each image: enough to answer copies.
#[derive(Default)]
struct Picture {
    scene: [u32; 3],
    fills: Vec<(vk::Rect2D, u32)>,
}

#[derive(Default)]
struct State {
    plan: Plan,
    next: u64,
    objects: BTreeMap<u64, Object>,
    /// What each binding of each descriptor set uses.
    written: BTreeMap<(u64, u32), Vec<u64>>,
    calls: Vec<&'static str>,
    problems: Vec<String>,
    destroyed: usize,
    destroyed_at_failure: Option<usize>,
    submissions: usize,
    acquisitions: usize,
    copied: usize,
    memory: BTreeMap<u64, Vec<u32>>,
    /// Memory that the CPU cannot map.
    local: Vec<u64>,
    /// Sizes of the buffers.
    sizes: BTreeMap<u64, u64>,
    bound: BTreeMap<u64, u64>,
    /// The memory of each buffer and image, with the first byte and the end.
    ranges: BTreeMap<u64, (u64, u64, u64)>,
    images: BTreeMap<u64, Vec<u64>>,
    views: BTreeMap<u64, u64>,
    targets: BTreeMap<u64, u64>,
    pictures: BTreeMap<u64, Picture>,
    /// Primitives of each built structure, and whether it allows updates.
    built: BTreeMap<u64, (u32, bool)>,
    ticks: u64,
    /// Length of each pool that was reset, and the queries written since.
    queries: BTreeMap<u64, (u32, u32)>,
    /// Pools that count, and whether they are done.
    counts: BTreeMap<u64, bool>,
    // Recording. One command buffer at a time is enough.
    recording: bool,
    /// Secondary command buffers, and whether they are finished.
    sheets: BTreeMap<u64, bool>,
    used: Vec<u64>,
    target: u64,
    push: [u32; 3],
    copies: Vec<(u64, u64, vk::BufferImageCopy)>,
    fences: BTreeMap<u64, Vec<u64>>,
    signaled: BTreeMap<u64, bool>,
}

/// Of every buffer and image.
const ALIGNMENT: u64 = 256;

thread_local! {
    static STATE: RefCell<State> = RefCell::default();
    static DEPTH: Cell<u32> = const { Cell::new(0) };
}

/// What happened since [`reset`].
pub struct Report {
    /// Calls that can fail, in order.
    pub calls: Vec<&'static str>,
    /// Kinds of the objects still alive.
    pub live: Vec<&'static str>,
    /// Broken rules.
    pub problems: Vec<String>,
    /// Objects destroyed after the injected failure.
    pub destroyed_after_failure: usize,
    /// Submissions to the queue.
    pub submissions: usize,
}

/// Forget everything and follow a new plan.
pub fn reset(plan: Plan) {
    STATE.with_borrow_mut(|s| {
        *s = State {
            plan,
            next: 0x1000,
            ..State::default()
        }
    });
}

/// Look at the current state.
pub fn report() -> Report {
    STATE.with_borrow(|s| Report {
        calls: s.calls.clone(),
        live: s.objects.values().map(|o| o.kind).collect(),
        problems: s.problems.clone(),
        destroyed_after_failure: s.destroyed_at_failure.map_or(0, |n| s.destroyed - n),
        submissions: s.submissions,
    })
}

/// Let the GPU finish from now on.
pub fn resume() {
    STATE.with_borrow_mut(|s| s.plan.hang = false);
}

/// Whether the current thread is inside a driver call. Lets an allocator
/// ignore the driver's own allocations.
pub fn inside() -> bool {
    DEPTH.get() > 0
}

struct Guard;
impl Drop for Guard {
    fn drop(&mut self) {
        DEPTH.set(DEPTH.get() - 1);
    }
}

fn with<T>(f: impl FnOnce(&mut State) -> T) -> T {
    DEPTH.set(DEPTH.get() + 1);
    let _guard = Guard;
    STATE.with_borrow_mut(f)
}

impl State {
    /// Count a call that can fail.
    fn call(&mut self, name: &'static str) -> vk::Result {
        let index = self.calls.len();
        self.calls.push(name);
        match self.plan.fail {
            Some((n, result)) if n == index => {
                self.destroyed_at_failure = Some(self.destroyed);
                result
            }
            _ => vk::Result::SUCCESS,
        }
    }

    fn problem(&mut self, text: String) {
        self.problems.push(text);
    }

    fn check(&mut self, what: &str, handle: u64, kind: &str) {
        match self.objects.get(&handle) {
            Some(o) if o.kind == kind => {}
            _ => self.problem(format!("{what}: {handle:#x} is not a live {kind}")),
        }
    }

    fn create(&mut self, kind: &'static str, parents: &[u64]) -> u64 {
        for parent in parents {
            if !self.objects.contains_key(parent) {
                self.problem(format!("{kind} created from a dead parent"));
            }
        }
        self.next += 16;
        let object = Object {
            kind,
            parents: parents.to_vec(),
            busy: false,
        };
        self.objects.insert(self.next, object);
        self.next
    }

    fn destroy(&mut self, kind: &'static str, handle: u64) {
        self.destroyed += 1;
        self.check("destroy", handle, kind);
        if self.objects.get(&handle).is_some_and(|o| o.busy) {
            self.problem(format!("{kind} destroyed while the GPU may use it"));
        }
        if let Some(child) = self.objects.values().find(|o| o.parents.contains(&handle)) {
            let text = format!("{kind} destroyed before its {}", child.kind);
            self.problem(text);
        }
        self.objects.remove(&handle);
        self.ranges.remove(&handle);
    }

    /// Put a buffer or an image into memory, which it must not share.
    fn place(&mut self, object: u64, memory: u64, offset: u64, size: u64) {
        let size = size.next_multiple_of(ALIGNMENT);
        if !offset.is_multiple_of(ALIGNMENT) {
            self.problem(format!("offset {offset} is not aligned"));
        }
        let room = self
            .memory
            .get(&memory)
            .map_or(0, |words| words.len() as u64 * 4);
        if offset + size > room {
            self.problem("bound past the end of the memory".into());
        }
        let own = (memory, offset, offset + size);
        let other = |o: &&(u64, u64, u64)| o.0 == memory && o.1 < own.2 && own.1 < o.2;
        if self.ranges.values().any(|range| other(&range)) {
            self.problem("two objects share memory".into());
        }
        self.ranges.insert(object, own);
    }

    fn mark(&mut self, handles: &[u64], busy: bool) {
        for handle in handles {
            if let Some(object) = self.objects.get_mut(handle) {
                object.busy = busy;
            }
        }
    }

    fn fence(&mut self, fence: u64) -> vk::Result {
        if self.plan.lost_after.is_some_and(|n| self.submissions >= n) {
            return vk::Result::ERROR_DEVICE_LOST;
        }
        if self.plan.hang || !self.signaled.get(&fence).copied().unwrap_or(false) {
            return vk::Result::NOT_READY;
        }
        let used = self.fences.remove(&fence).unwrap_or_default();
        self.mark(&used, false);
        vk::Result::SUCCESS
    }

    /// Part of an image: the scene's three probe pixels, then the fills.
    fn read(picture: &Picture, area: vk::Rect2D) -> Vec<u32> {
        let (left, top) = (area.offset.x as u32, area.offset.y as u32);
        let (width, height) = (area.extent.width, area.extent.height);
        let mut words = vec![0xff000000; (width * height) as usize];
        let mut paint = |x: u32, y: u32, w: u32, h: u32, color: u32| {
            let columns = x.max(left)..(x + w).min(left + width);
            for row in y.max(top)..(y + h).min(top + height) {
                for column in columns.clone() {
                    words[((row - top) * width + column - left) as usize] = color;
                }
            }
        };
        let [frame, w, h] = picture.scene;
        let center = 0xff0000ff | (frame & 255) << 16 | ((frame >> 8) & 255) << 8;
        paint(w / 2, h / 2, 1, 1, center);
        paint(w.max(1) - 1, h.max(1) - 1, 1, 1, 0xff0000ff);
        paint(0, 0, 1, 1, 0xffff0000);
        for (r, color) in &picture.fills {
            let (x, y) = (r.offset.x as u32, r.offset.y as u32);
            paint(x, y, r.extent.width, r.extent.height, *color);
        }
        words
    }

    fn execute(&mut self) {
        for (image, buffer, region) in std::mem::take(&mut self.copies) {
            let (origin, size) = (region.image_offset, region.image_extent);
            let picture = self.pictures.entry(image).or_default();
            let area = vk::Rect2D {
                offset: vk::Offset2D {
                    x: origin.x,
                    y: origin.y,
                },
                extent: vk::Extent2D {
                    width: size.width,
                    height: size.height,
                },
            };
            let mut words = Self::read(picture, area);
            if let Some(n) = self.plan.corrupt
                && (self.copied..self.copied + words.len()).contains(&n)
            {
                words[n - self.copied] ^= 1;
            }
            self.copied += words.len();
            let start = region.buffer_offset as usize / 4;
            let memory = self.bound.get(&buffer).copied().unwrap_or(0);
            match self
                .memory
                .get_mut(&memory)
                .and_then(|m| m.get_mut(start..start + words.len()))
            {
                Some(target) => target.copy_from_slice(&words),
                None => self.problem("copy outside the buffer".into()),
            }
        }
        self.ticks += 100_000;
    }
}

/// Fill the usual count and array pair.
unsafe fn list<T: Copy>(items: &[T], count: *mut u32, out: *mut T) -> vk::Result {
    unsafe {
        if out.is_null() {
            *count = items.len() as u32;
            return vk::Result::SUCCESS;
        }
        let n = items.len().min(*count as usize);
        std::ptr::copy_nonoverlapping(items.as_ptr(), out, n);
        *count = n as u32;
        if n < items.len() {
            vk::Result::INCOMPLETE
        } else {
            vk::Result::SUCCESS
        }
    }
}

macro_rules! attempt {
    ($state:expr, $name:expr) => {
        let result = $state.call($name);
        if result != vk::Result::SUCCESS {
            return result;
        }
    };
}

/// Functions that create one object from the device.
macro_rules! creators {
    ($($function:ident $name:literal $info:ident $handle:ident;)*) => {$(
        unsafe extern "system" fn $function(
            device: vk::Device,
            _: *const vk::$info<'_>,
            _: *const vk::AllocationCallbacks<'_>,
            out: *mut vk::$handle,
        ) -> vk::Result {
            with(|s| {
                attempt!(s, $name);
                let handle = s.create(stringify!($handle), &[device.as_raw()]);
                unsafe { *out = vk::$handle::from_raw(handle) };
                vk::Result::SUCCESS
            })
        }
    )*};
}

macro_rules! destructors {
    ($($function:ident $handle:ident;)*) => {$(
        unsafe extern "system" fn $function(_: vk::Device, handle: vk::$handle, _: *const vk::AllocationCallbacks<'_>) {
            with(|s| s.destroy(stringify!($handle), handle.as_raw()));
        }
    )*};
}

creators! {
    create_semaphore "vkCreateSemaphore" SemaphoreCreateInfo Semaphore;
    create_fence "vkCreateFence" FenceCreateInfo Fence;
    create_command_pool "vkCreateCommandPool" CommandPoolCreateInfo CommandPool;
    create_render_pass "vkCreateRenderPass" RenderPassCreateInfo RenderPass;
    create_shader_module "vkCreateShaderModule" ShaderModuleCreateInfo ShaderModule;
    create_pipeline_layout "vkCreatePipelineLayout" PipelineLayoutCreateInfo PipelineLayout;
    create_image "vkCreateImage" ImageCreateInfo Image;
    create_sampler "vkCreateSampler" SamplerCreateInfo Sampler;
    create_set_layout "vkCreateDescriptorSetLayout" DescriptorSetLayoutCreateInfo DescriptorSetLayout;
    create_descriptor_pool "vkCreateDescriptorPool" DescriptorPoolCreateInfo DescriptorPool;
    create_query_pool "vkCreateQueryPool" QueryPoolCreateInfo QueryPool;
}

/// What this driver writes at the start of its cached code. The rest is one byte.
fn cache_header() -> [u8; 32] {
    let mut header = [7; 32];
    for (to, word) in header.as_chunks_mut().0.iter_mut().zip([32_u32, 1, 0, 0]) {
        *to = word.to_le_bytes();
    }
    header
}

unsafe extern "system" fn create_pipeline_cache(
    device: vk::Device,
    info: *const vk::PipelineCacheCreateInfo<'_>,
    _: *const vk::AllocationCallbacks<'_>,
    out: *mut vk::PipelineCache,
) -> vk::Result {
    with(|s| {
        attempt!(s, "vkCreatePipelineCache");
        let info = unsafe { &*info };
        if info.initial_data_size > 0 {
            let (data, size) = (info.p_initial_data.cast(), info.initial_data_size);
            let data: &[u8] = unsafe { std::slice::from_raw_parts(data, size) };
            if !data.starts_with(&cache_header()) {
                s.problem("a pipeline cache of another driver".into());
            }
        }
        let cache = s.create("PipelineCache", &[device.as_raw()]);
        unsafe { *out = vk::PipelineCache::from_raw(cache) };
        vk::Result::SUCCESS
    })
}

unsafe extern "system" fn pipeline_cache_data(
    _: vk::Device,
    cache: vk::PipelineCache,
    size: *mut usize,
    out: *mut std::ffi::c_void,
) -> vk::Result {
    with(|s| {
        attempt!(s, "vkGetPipelineCacheData");
        s.check("cache data", cache.as_raw(), "PipelineCache");
        let mut data = cache_header().to_vec();
        data.push(1);
        unsafe {
            if out.is_null() {
                *size = data.len();
            } else if *size < data.len() {
                return vk::Result::INCOMPLETE;
            } else {
                *size = data.len();
                out.cast::<u8>().copy_from(data.as_ptr(), data.len());
            }
        }
        vk::Result::SUCCESS
    })
}

destructors! {
    destroy_semaphore Semaphore;
    destroy_fence Fence;
    destroy_command_pool CommandPool;
    destroy_buffer Buffer;
    destroy_render_pass RenderPass;
    destroy_shader_module ShaderModule;
    destroy_pipeline_layout PipelineLayout;
    destroy_image Image;
    destroy_sampler Sampler;
    destroy_structure AccelerationStructureKHR;
    destroy_set_layout DescriptorSetLayout;
    destroy_descriptor_pool DescriptorPool;
    destroy_query_pool QueryPool;
    destroy_pipeline_cache PipelineCache;
    destroy_pipeline Pipeline;
    destroy_framebuffer Framebuffer;
    destroy_image_view ImageView;
}

fn extension(name: &CStr) -> vk::ExtensionProperties {
    let mut item = vk::ExtensionProperties::default();
    for (to, from) in item.extension_name.iter_mut().zip(name.to_bytes_with_nul()) {
        *to = *from as c_char;
    }
    item
}

fn extensions(s: &State, names: &[&'static CStr]) -> Vec<vk::ExtensionProperties> {
    names
        .iter()
        .filter(|name| Some(**name) != s.plan.without)
        .map(|name| extension(name))
        .collect()
}

unsafe extern "system" fn enumerate_instance_extensions(
    _: *const c_char,
    count: *mut u32,
    out: *mut vk::ExtensionProperties,
) -> vk::Result {
    with(|s| {
        attempt!(s, "vkEnumerateInstanceExtensionProperties");
        let names = [
            ash::khr::surface::NAME,
            ash::khr::display::NAME,
            ash::ext::headless_surface::NAME,
        ];
        unsafe { list(&extensions(s, &names), count, out) }
    })
}

unsafe extern "system" fn enumerate_device_extensions(
    _: vk::PhysicalDevice,
    _: *const c_char,
    count: *mut u32,
    out: *mut vk::ExtensionProperties,
) -> vk::Result {
    with(|s| {
        attempt!(s, "vkEnumerateDeviceExtensionProperties");
        unsafe {
            list(
                &extensions(
                    s,
                    &[
                        ash::khr::swapchain::NAME,
                        ash::khr::deferred_host_operations::NAME,
                        ash::khr::acceleration_structure::NAME,
                        ash::khr::ray_query::NAME,
                        ash::khr::ray_tracing_pipeline::NAME,
                        ash::ext::mesh_shader::NAME,
                    ],
                ),
                count,
                out,
            )
        }
    })
}

unsafe extern "system" fn create_instance(
    _: *const vk::InstanceCreateInfo<'_>,
    _: *const vk::AllocationCallbacks<'_>,
    out: *mut vk::Instance,
) -> vk::Result {
    with(|s| {
        attempt!(s, "vkCreateInstance");
        unsafe { *out = vk::Instance::from_raw(s.create("Instance", &[])) };
        vk::Result::SUCCESS
    })
}

unsafe extern "system" fn destroy_instance(
    instance: vk::Instance,
    _: *const vk::AllocationCallbacks<'_>,
) {
    with(|s| s.destroy("Instance", instance.as_raw()));
}

unsafe extern "system" fn enumerate_physical_devices(
    instance: vk::Instance,
    count: *mut u32,
    out: *mut vk::PhysicalDevice,
) -> vk::Result {
    with(|s| {
        attempt!(s, "vkEnumeratePhysicalDevices");
        // One GPU, which remembers its instance.
        let gpu = vk::PhysicalDevice::from_raw(instance.as_raw() + 1);
        unsafe { list(&[gpu], count, out) }
    })
}

unsafe extern "system" fn physical_properties(
    _: vk::PhysicalDevice,
    out: *mut vk::PhysicalDeviceProperties,
) {
    let mut properties = vk::PhysicalDeviceProperties {
        api_version: vk::make_api_version(0, 1, 1, 0),
        ..Default::default()
    };
    for (to, from) in properties.device_name.iter_mut().zip(b"Mock\0") {
        *to = *from as c_char;
    }
    properties.limits.timestamp_period = 10.0;
    properties.limits.max_compute_work_group_count = [65535; 3];
    properties.limits.max_compute_work_group_size = [128; 3];
    properties.limits.min_uniform_buffer_offset_alignment = 64;
    properties.pipeline_cache_uuid = [7; 16];
    let samples = vk::SampleCountFlags::TYPE_1 | vk::SampleCountFlags::TYPE_4;
    properties.limits.framebuffer_color_sample_counts = samples;
    properties.limits.framebuffer_depth_sample_counts = samples;
    unsafe { *out = properties };
}

/// Of the structures that may be chained, it knows the one for ray tracing.
unsafe extern "system" fn physical_properties2(
    gpu: vk::PhysicalDevice,
    out: *mut vk::PhysicalDeviceProperties2<'_>,
) {
    let has = with(|s| s.plan.without) != Some(ash::khr::ray_tracing_pipeline::NAME);
    unsafe {
        physical_properties(gpu, &raw mut (*out).properties);
        let mut next = (*out).p_next.cast::<vk::BaseOutStructure<'_>>();
        while let Some(item) = next.as_mut() {
            let kind = vk::StructureType::PHYSICAL_DEVICE_RAY_TRACING_PIPELINE_PROPERTIES_KHR;
            if item.s_type == kind && has {
                let own = next.cast::<vk::PhysicalDeviceRayTracingPipelinePropertiesKHR<'_>>();
                (*own).shader_group_handle_size = HANDLE as u32;
                (*own).shader_group_handle_alignment = 32;
                (*own).shader_group_base_alignment = TABLE as u32;
                (*own).max_shader_group_stride = 4096;
                (*own).max_ray_recursion_depth = 1;
                (*own).max_ray_dispatch_invocation_count = 1 << 24;
            }
            next = item.p_next;
        }
    }
}

unsafe extern "system" fn queue_families(
    _: vk::PhysicalDevice,
    count: *mut u32,
    out: *mut vk::QueueFamilyProperties,
) {
    let bits = with(|s| if s.plan.timeless { 0 } else { 64 });
    let family = |flags| vk::QueueFamilyProperties {
        queue_flags: flags,
        queue_count: 1,
        timestamp_valid_bits: bits,
        ..Default::default()
    };
    // The first family cannot draw.
    let families = [
        family(vk::QueueFlags::COMPUTE),
        family(vk::QueueFlags::GRAPHICS),
    ];
    let _ = unsafe { list(&families, count, out) };
}

unsafe extern "system" fn memory_properties(
    _: vk::PhysicalDevice,
    out: *mut vk::PhysicalDeviceMemoryProperties,
) {
    let mut memory = vk::PhysicalDeviceMemoryProperties {
        memory_type_count: 2,
        memory_heap_count: 1,
        ..Default::default()
    };
    memory.memory_heaps[0].size = 4 << 30;
    memory.memory_heaps[0].flags = vk::MemoryHeapFlags::DEVICE_LOCAL;
    memory.memory_types[0].property_flags = vk::MemoryPropertyFlags::DEVICE_LOCAL;
    memory.memory_types[1].property_flags =
        vk::MemoryPropertyFlags::HOST_VISIBLE | vk::MemoryPropertyFlags::HOST_COHERENT;
    unsafe { *out = memory };
}

unsafe extern "system" fn display_properties(
    _: vk::PhysicalDevice,
    count: *mut u32,
    out: *mut vk::DisplayPropertiesKHR<'_>,
) -> vk::Result {
    with(|s| {
        attempt!(s, "vkGetPhysicalDeviceDisplayPropertiesKHR");
        let display = vk::DisplayPropertiesKHR::default().display(vk::DisplayKHR::from_raw(7));
        unsafe { list(&[display], count, out.cast()) }
    })
}

unsafe extern "system" fn display_modes(
    _: vk::PhysicalDevice,
    _: vk::DisplayKHR,
    count: *mut u32,
    out: *mut vk::DisplayModePropertiesKHR,
) -> vk::Result {
    with(|s| {
        attempt!(s, "vkGetDisplayModePropertiesKHR");
        let refresh_rate = if s.plan.refresh == 0 {
            60_000
        } else {
            s.plan.refresh
        };
        let mode = vk::DisplayModePropertiesKHR {
            display_mode: vk::DisplayModeKHR::from_raw(9),
            parameters: vk::DisplayModeParametersKHR {
                visible_region: EXTENT,
                refresh_rate,
            },
        };
        unsafe { list(&[mode], count, out) }
    })
}

fn create_surface(
    instance: vk::Instance,
    name: &'static str,
    out: *mut vk::SurfaceKHR,
) -> vk::Result {
    with(|s| {
        attempt!(s, name);
        let surface = s.create("SurfaceKHR", &[instance.as_raw()]);
        unsafe { *out = vk::SurfaceKHR::from_raw(surface) };
        vk::Result::SUCCESS
    })
}

unsafe extern "system" fn create_display_surface(
    instance: vk::Instance,
    _: *const vk::DisplaySurfaceCreateInfoKHR<'_>,
    _: *const vk::AllocationCallbacks<'_>,
    out: *mut vk::SurfaceKHR,
) -> vk::Result {
    create_surface(instance, "vkCreateDisplayPlaneSurfaceKHR", out)
}

unsafe extern "system" fn create_headless_surface(
    instance: vk::Instance,
    _: *const vk::HeadlessSurfaceCreateInfoEXT<'_>,
    _: *const vk::AllocationCallbacks<'_>,
    out: *mut vk::SurfaceKHR,
) -> vk::Result {
    create_surface(instance, "vkCreateHeadlessSurfaceEXT", out)
}

unsafe extern "system" fn destroy_surface(
    _: vk::Instance,
    surface: vk::SurfaceKHR,
    _: *const vk::AllocationCallbacks<'_>,
) {
    with(|s| s.destroy("SurfaceKHR", surface.as_raw()));
}

unsafe extern "system" fn surface_support(
    _: vk::PhysicalDevice,
    family: u32,
    _: vk::SurfaceKHR,
    out: *mut vk::Bool32,
) -> vk::Result {
    with(|s| {
        attempt!(s, "vkGetPhysicalDeviceSurfaceSupportKHR");
        unsafe { *out = u32::from(family == 1) };
        vk::Result::SUCCESS
    })
}

unsafe extern "system" fn surface_capabilities(
    _: vk::PhysicalDevice,
    _: vk::SurfaceKHR,
    out: *mut vk::SurfaceCapabilitiesKHR,
) -> vk::Result {
    with(|s| {
        attempt!(s, "vkGetPhysicalDeviceSurfaceCapabilitiesKHR");
        let caps = vk::SurfaceCapabilitiesKHR {
            min_image_count: 2,
            max_image_count: 4,
            current_extent: EXTENT,
            min_image_extent: EXTENT,
            max_image_extent: EXTENT,
            max_image_array_layers: 1,
            supported_transforms: vk::SurfaceTransformFlagsKHR::IDENTITY,
            current_transform: vk::SurfaceTransformFlagsKHR::IDENTITY,
            supported_composite_alpha: vk::CompositeAlphaFlagsKHR::OPAQUE,
            supported_usage_flags: vk::ImageUsageFlags::COLOR_ATTACHMENT
                | vk::ImageUsageFlags::TRANSFER_SRC,
        };
        unsafe { *out = caps };
        vk::Result::SUCCESS
    })
}

unsafe extern "system" fn surface_formats(
    _: vk::PhysicalDevice,
    _: vk::SurfaceKHR,
    count: *mut u32,
    out: *mut vk::SurfaceFormatKHR,
) -> vk::Result {
    with(|s| {
        attempt!(s, "vkGetPhysicalDeviceSurfaceFormatsKHR");
        let format = vk::SurfaceFormatKHR {
            format: vk::Format::B8G8R8A8_UNORM,
            color_space: vk::ColorSpaceKHR::SRGB_NONLINEAR,
        };
        unsafe { list(&[format], count, out) }
    })
}

unsafe extern "system" fn present_modes(
    _: vk::PhysicalDevice,
    _: vk::SurfaceKHR,
    count: *mut u32,
    out: *mut vk::PresentModeKHR,
) -> vk::Result {
    with(|s| {
        attempt!(s, "vkGetPhysicalDeviceSurfacePresentModesKHR");
        unsafe { list(&[vk::PresentModeKHR::FIFO], count, out) }
    })
}

unsafe extern "system" fn create_device(
    gpu: vk::PhysicalDevice,
    _: *const vk::DeviceCreateInfo<'_>,
    _: *const vk::AllocationCallbacks<'_>,
    out: *mut vk::Device,
) -> vk::Result {
    with(|s| {
        attempt!(s, "vkCreateDevice");
        let device = s.create("Device", &[gpu.as_raw() - 1]);
        unsafe { *out = vk::Device::from_raw(device) };
        vk::Result::SUCCESS
    })
}

unsafe extern "system" fn destroy_device(
    device: vk::Device,
    _: *const vk::AllocationCallbacks<'_>,
) {
    with(|s| s.destroy("Device", device.as_raw()));
}

unsafe extern "system" fn device_queue(device: vk::Device, _: u32, _: u32, out: *mut vk::Queue) {
    unsafe { *out = vk::Queue::from_raw(device.as_raw() + 1) };
}

unsafe extern "system" fn device_wait_idle(_: vk::Device) -> vk::Result {
    with(|s| {
        attempt!(s, "vkDeviceWaitIdle");
        let fences: Vec<u64> = s.fences.keys().copied().collect();
        for fence in fences {
            let result = s.fence(fence);
            if result != vk::Result::SUCCESS {
                // A real driver would block. The tests never get here.
                return vk::Result::ERROR_DEVICE_LOST;
            }
        }
        vk::Result::SUCCESS
    })
}

unsafe extern "system" fn create_swapchain(
    device: vk::Device,
    info: *const vk::SwapchainCreateInfoKHR<'_>,
    _: *const vk::AllocationCallbacks<'_>,
    out: *mut vk::SwapchainKHR,
) -> vk::Result {
    with(|s| {
        attempt!(s, "vkCreateSwapchainKHR");
        let info = unsafe { &*info };
        if info.old_swapchain != vk::SwapchainKHR::null() {
            s.check("old swapchain", info.old_swapchain.as_raw(), "SwapchainKHR");
        }
        let chain = s.create("SwapchainKHR", &[device.as_raw(), info.surface.as_raw()]);
        // The images are not objects of the application.
        let images = (1..=u64::from(info.min_image_count))
            .map(|i| chain + i)
            .collect();
        s.images.insert(chain, images);
        unsafe { *out = vk::SwapchainKHR::from_raw(chain) };
        vk::Result::SUCCESS
    })
}

unsafe extern "system" fn destroy_swapchain(
    _: vk::Device,
    chain: vk::SwapchainKHR,
    _: *const vk::AllocationCallbacks<'_>,
) {
    with(|s| {
        s.destroy("SwapchainKHR", chain.as_raw());
        s.images.remove(&chain.as_raw());
    });
}

unsafe extern "system" fn swapchain_images(
    _: vk::Device,
    chain: vk::SwapchainKHR,
    count: *mut u32,
    out: *mut vk::Image,
) -> vk::Result {
    with(|s| {
        attempt!(s, "vkGetSwapchainImagesKHR");
        let images: Vec<vk::Image> = s.images[&chain.as_raw()]
            .iter()
            .map(|&i| vk::Image::from_raw(i))
            .collect();
        unsafe { list(&images, count, out) }
    })
}

unsafe extern "system" fn acquire_next_image(
    _: vk::Device,
    chain: vk::SwapchainKHR,
    _: u64,
    semaphore: vk::Semaphore,
    _: vk::Fence,
    out: *mut u32,
) -> vk::Result {
    with(|s| {
        attempt!(s, "vkAcquireNextImageKHR");
        s.check("acquire", chain.as_raw(), "SwapchainKHR");
        s.check("acquire", semaphore.as_raw(), "Semaphore");
        let n = s.acquisitions;
        s.acquisitions += 1;
        let count = s.images.get(&chain.as_raw()).map_or(1, Vec::len);
        unsafe { *out = (n % count) as u32 };
        if s.plan.suboptimal == Some(n) {
            vk::Result::SUBOPTIMAL_KHR
        } else {
            vk::Result::SUCCESS
        }
    })
}

unsafe extern "system" fn queue_present(
    _: vk::Queue,
    info: *const vk::PresentInfoKHR<'_>,
) -> vk::Result {
    with(|s| {
        attempt!(s, "vkQueuePresentKHR");
        let info = unsafe { &*info };
        s.check(
            "present",
            unsafe { *info.p_swapchains }.as_raw(),
            "SwapchainKHR",
        );
        s.check(
            "present",
            unsafe { *info.p_wait_semaphores }.as_raw(),
            "Semaphore",
        );
        vk::Result::SUCCESS
    })
}

unsafe extern "system" fn create_image_view(
    device: vk::Device,
    info: *const vk::ImageViewCreateInfo<'_>,
    _: *const vk::AllocationCallbacks<'_>,
    out: *mut vk::ImageView,
) -> vk::Result {
    with(|s| {
        attempt!(s, "vkCreateImageView");
        let image = unsafe { &*info }.image.as_raw();
        let chain = s.images.iter().find(|(_, list)| list.contains(&image));
        // An image of the application is its own parent.
        let chain = chain.map_or(image, |(&chain, _)| chain);
        let view = s.create("ImageView", &[device.as_raw(), chain]);
        s.views.insert(view, image);
        unsafe { *out = vk::ImageView::from_raw(view) };
        vk::Result::SUCCESS
    })
}

unsafe extern "system" fn create_framebuffer(
    device: vk::Device,
    info: *const vk::FramebufferCreateInfo<'_>,
    _: *const vk::AllocationCallbacks<'_>,
    out: *mut vk::Framebuffer,
) -> vk::Result {
    with(|s| {
        attempt!(s, "vkCreateFramebuffer");
        let info = unsafe { &*info };
        let view = unsafe { *info.p_attachments }.as_raw();
        let parents = [device.as_raw(), info.render_pass.as_raw(), view];
        let target = s.create("Framebuffer", &parents);
        let image = s.views.get(&view).copied().unwrap_or(0);
        s.targets.insert(target, image);
        unsafe { *out = vk::Framebuffer::from_raw(target) };
        vk::Result::SUCCESS
    })
}

unsafe extern "system" fn create_graphics_pipelines(
    device: vk::Device,
    cache: vk::PipelineCache,
    _: u32,
    info: *const vk::GraphicsPipelineCreateInfo<'_>,
    _: *const vk::AllocationCallbacks<'_>,
    out: *mut vk::Pipeline,
) -> vk::Result {
    with(|s| {
        attempt!(s, "vkCreateGraphicsPipelines");
        let info = unsafe { &*info };
        if cache != vk::PipelineCache::null() {
            s.check("pipeline", cache.as_raw(), "PipelineCache");
        }
        for i in 0..info.stage_count as usize {
            let stage = unsafe { &*info.p_stages.add(i) };
            s.check("pipeline", stage.module.as_raw(), "ShaderModule");
            let constants = unsafe { stage.p_specialization_info.as_ref() };
            if constants.is_some_and(|c| c.data_size != c.map_entry_count as usize * 4) {
                s.problem("constants do not fill their data".into());
            }
        }
        // Patches need their shaders, and these need to know the patches.
        let patches = unsafe { info.p_input_assembly_state.as_ref() }
            .is_some_and(|state| state.topology == vk::PrimitiveTopology::PATCH_LIST);
        let shaders = (0..info.stage_count as usize)
            .filter(|&i| {
                let stage = unsafe { (*info.p_stages.add(i)).stage };
                stage == vk::ShaderStageFlags::TESSELLATION_CONTROL
                    || stage == vk::ShaderStageFlags::TESSELLATION_EVALUATION
            })
            .count();
        let points = unsafe { info.p_tessellation_state.as_ref() }
            .map_or(0, |state| state.patch_control_points);
        if patches && (shaders != 2 || points == 0) || !patches && shaders > 0 {
            s.problem("patches and tessellation shaders do not match".into());
        }
        if info.render_pass != vk::RenderPass::null() {
            s.check("pipeline", info.render_pass.as_raw(), "RenderPass");
        }
        let pipeline = s.create("Pipeline", &[device.as_raw(), info.layout.as_raw()]);
        unsafe { *out = vk::Pipeline::from_raw(pipeline) };
        vk::Result::SUCCESS
    })
}

unsafe extern "system" fn create_compute_pipelines(
    device: vk::Device,
    _: vk::PipelineCache,
    _: u32,
    info: *const vk::ComputePipelineCreateInfo<'_>,
    _: *const vk::AllocationCallbacks<'_>,
    out: *mut vk::Pipeline,
) -> vk::Result {
    with(|s| {
        attempt!(s, "vkCreateComputePipelines");
        let info = unsafe { &*info };
        s.check("pipeline", info.stage.module.as_raw(), "ShaderModule");
        let pipeline = s.create("Pipeline", &[device.as_raw(), info.layout.as_raw()]);
        unsafe { *out = vk::Pipeline::from_raw(pipeline) };
        vk::Result::SUCCESS
    })
}

/// Bytes that name a group of shaders.
const HANDLE: usize = 32;
/// What the parts of a table are aligned to.
const TABLE: u64 = 64;

unsafe extern "system" fn create_ray_pipelines(
    device: vk::Device,
    _: vk::DeferredOperationKHR,
    cache: vk::PipelineCache,
    _: u32,
    info: *const vk::RayTracingPipelineCreateInfoKHR<'_>,
    _: *const vk::AllocationCallbacks<'_>,
    out: *mut vk::Pipeline,
) -> vk::Result {
    with(|s| {
        attempt!(s, "vkCreateRayTracingPipelinesKHR");
        let info = unsafe { &*info };
        if cache != vk::PipelineCache::null() {
            s.check("pipeline", cache.as_raw(), "PipelineCache");
        }
        for i in 0..info.stage_count as usize {
            let module = unsafe { (*info.p_stages.add(i)).module };
            s.check("pipeline", module.as_raw(), "ShaderModule");
        }
        for i in 0..info.group_count as usize {
            let group = unsafe { &*info.p_groups.add(i) };
            let general = group.general_shader != vk::SHADER_UNUSED_KHR;
            if general != (group.ty == vk::RayTracingShaderGroupTypeKHR::GENERAL) {
                s.problem(format!("shaders of group {i} do not fit its kind"));
            }
        }
        let pipeline = s.create("Pipeline", &[device.as_raw(), info.layout.as_raw()]);
        unsafe { *out = vk::Pipeline::from_raw(pipeline) };
        vk::Result::SUCCESS
    })
}

/// Each handle is full of the number of its group, from one.
unsafe extern "system" fn group_handles(
    _: vk::Device,
    pipeline: vk::Pipeline,
    first: u32,
    count: u32,
    size: usize,
    out: *mut c_void,
) -> vk::Result {
    with(|s| {
        attempt!(s, "vkGetRayTracingShaderGroupHandlesKHR");
        s.check("handles", pipeline.as_raw(), "Pipeline");
        if size != count as usize * HANDLE {
            s.problem(format!("{size} bytes for {count} handles"));
        }
        for i in 0..size {
            let group = first as usize + i / HANDLE + 1;
            unsafe { *out.cast::<u8>().add(i) = group as u8 };
        }
        vk::Result::SUCCESS
    })
}

unsafe extern "system" fn cmd_trace_rays(
    _: vk::CommandBuffer,
    start: *const vk::StridedDeviceAddressRegionKHR,
    miss: *const vk::StridedDeviceAddressRegionKHR,
    hit: *const vk::StridedDeviceAddressRegionKHR,
    call: *const vk::StridedDeviceAddressRegionKHR,
    _: u32,
    _: u32,
    _: u32,
) {
    let parts = [start, miss, hit, call].map(|part| unsafe { *part });
    with(|s| {
        if parts[0].size != parts[0].stride || parts[0].size == 0 {
            s.problem("first part of the ray table".into());
        }
        for part in parts {
            let (address, stride) = (part.device_address, part.stride);
            let empty = part.size == 0;
            if !address.is_multiple_of(TABLE)
                || !stride.is_multiple_of(32)
                || empty != (address == 0)
            {
                s.problem(format!("ray table at {address} with {stride}"));
            }
        }
    });
}

unsafe extern "system" fn buffer_address(
    _: vk::Device,
    info: *const vk::BufferDeviceAddressInfo<'_>,
) -> vk::DeviceAddress {
    let buffer = unsafe { (*info).buffer }.as_raw();
    with(|s| s.check("address", buffer, "Buffer"));
    buffer
}

unsafe extern "system" fn structure_sizes(
    _: vk::Device,
    _: vk::AccelerationStructureBuildTypeKHR,
    _: *const vk::AccelerationStructureBuildGeometryInfoKHR<'_>,
    _: *const u32,
    out: *mut vk::AccelerationStructureBuildSizesInfoKHR<'_>,
) {
    unsafe {
        (*out).acceleration_structure_size = 512;
        (*out).build_scratch_size = 256;
        (*out).update_scratch_size = 128;
    }
}

unsafe extern "system" fn create_structure(
    device: vk::Device,
    info: *const vk::AccelerationStructureCreateInfoKHR<'_>,
    _: *const vk::AllocationCallbacks<'_>,
    out: *mut vk::AccelerationStructureKHR,
) -> vk::Result {
    with(|s| {
        attempt!(s, "vkCreateAccelerationStructureKHR");
        let storage = unsafe { (*info).buffer }.as_raw();
        let structure = s.create("AccelerationStructureKHR", &[device.as_raw(), storage]);
        unsafe { *out = vk::AccelerationStructureKHR::from_raw(structure) };
        vk::Result::SUCCESS
    })
}

unsafe extern "system" fn structure_address(
    _: vk::Device,
    info: *const vk::AccelerationStructureDeviceAddressInfoKHR<'_>,
) -> vk::DeviceAddress {
    let structure = unsafe { (*info).acceleration_structure }.as_raw();
    with(|s| s.check("address", structure, "AccelerationStructureKHR"));
    structure
}

unsafe extern "system" fn cmd_build_structures(
    _: vk::CommandBuffer,
    count: u32,
    infos: *const vk::AccelerationStructureBuildGeometryInfoKHR<'_>,
    ranges: *const *const vk::AccelerationStructureBuildRangeInfoKHR,
) {
    with(|s| {
        for at in 0..count as usize {
            let (info, range) = unsafe { (&*infos.add(at), &**ranges.add(at)) };
            let target = info.dst_acceleration_structure.as_raw();
            s.check("build", target, "AccelerationStructureKHR");
            s.used.push(target);
            let scratch = unsafe { info.scratch_data.device_address };
            if scratch == 0 || !scratch.is_multiple_of(ALIGNMENT) {
                s.problem(format!("scratch memory at {scratch}"));
            }
            if info.mode == vk::BuildAccelerationStructureModeKHR::UPDATE {
                let source = info.src_acceleration_structure.as_raw();
                if s.built.get(&source) != Some(&(range.primitive_count, true)) {
                    s.problem("update of a structure that does not match".into());
                }
            }
            let updates = vk::BuildAccelerationStructureFlagsKHR::ALLOW_UPDATE;
            let built = (range.primitive_count, info.flags.contains(updates));
            s.built.insert(target, built);
        }
    });
}

unsafe extern "system" fn cmd_draw_mesh_tasks(_: vk::CommandBuffer, _: u32, _: u32, _: u32) {}

unsafe extern "system" fn cmd_dispatch(_: vk::CommandBuffer, _: u32, _: u32, _: u32) {}

unsafe extern "system" fn cmd_draw_indexed_indirect(
    _: vk::CommandBuffer,
    buffer: vk::Buffer,
    offset: u64,
    count: u32,
    stride: u32,
) {
    with(|s| {
        s.check("indirect draw", buffer.as_raw(), "Buffer");
        s.used.push(buffer.as_raw());
        let end = offset + u64::from(count) * u64::from(stride);
        if s.sizes.get(&buffer.as_raw()).is_none_or(|size| end > *size) {
            s.problem("indirect draw outside the buffer".into());
        }
    });
}

unsafe extern "system" fn cmd_copy_image(
    _: vk::CommandBuffer,
    from: vk::Image,
    _: vk::ImageLayout,
    to: vk::Image,
    _: vk::ImageLayout,
    _: u32,
    _: *const vk::ImageCopy,
) {
    with(|s| {
        for image in [from.as_raw(), to.as_raw()] {
            s.check("copy", image, "Image");
            s.used.push(image);
        }
    });
}

unsafe extern "system" fn create_buffer(
    device: vk::Device,
    info: *const vk::BufferCreateInfo<'_>,
    _: *const vk::AllocationCallbacks<'_>,
    out: *mut vk::Buffer,
) -> vk::Result {
    with(|s| {
        attempt!(s, "vkCreateBuffer");
        let buffer = s.create("Buffer", &[device.as_raw()]);
        s.sizes.insert(buffer, unsafe { (*info).size });
        unsafe { *out = vk::Buffer::from_raw(buffer) };
        vk::Result::SUCCESS
    })
}

unsafe extern "system" fn buffer_requirements(
    _: vk::Device,
    buffer: vk::Buffer,
    out: *mut vk::MemoryRequirements,
) {
    let size = with(|s| s.sizes.get(&buffer.as_raw()).copied().unwrap_or(1));
    let needs = vk::MemoryRequirements {
        size: size.next_multiple_of(ALIGNMENT),
        alignment: ALIGNMENT,
        memory_type_bits: 3,
    };
    unsafe { *out = needs };
}

unsafe extern "system" fn image_requirements(
    _: vk::Device,
    _: vk::Image,
    out: *mut vk::MemoryRequirements,
) {
    unsafe { buffer_requirements(vk::Device::null(), vk::Buffer::null(), out) };
}

unsafe extern "system" fn buffer_requirements_2(
    device: vk::Device,
    info: *const vk::BufferMemoryRequirementsInfo2<'_>,
    out: *mut vk::MemoryRequirements2<'_>,
) {
    unsafe {
        buffer_requirements(device, (*info).buffer, &mut (*out).memory_requirements);
        shared(out);
    }
}

unsafe extern "system" fn image_requirements_2(
    device: vk::Device,
    info: *const vk::ImageMemoryRequirementsInfo2<'_>,
    out: *mut vk::MemoryRequirements2<'_>,
) {
    unsafe {
        image_requirements(device, (*info).image, &mut (*out).memory_requirements);
        shared(out);
    }
}

/// Nothing needs memory of its own.
unsafe fn shared(out: *mut vk::MemoryRequirements2<'_>) {
    let mut next = unsafe { (*out).p_next.cast::<vk::BaseOutStructure<'_>>() };
    while let Some(item) = unsafe { next.as_mut() } {
        if item.s_type == vk::StructureType::MEMORY_DEDICATED_REQUIREMENTS {
            let own = unsafe { &mut *next.cast::<vk::MemoryDedicatedRequirements<'_>>() };
            own.prefers_dedicated_allocation = vk::FALSE;
            own.requires_dedicated_allocation = vk::FALSE;
        }
        next = item.p_next;
    }
}

unsafe extern "system" fn bind_image_memory(
    _: vk::Device,
    image: vk::Image,
    memory: vk::DeviceMemory,
    offset: u64,
) -> vk::Result {
    with(|s| {
        attempt!(s, "vkBindImageMemory");
        s.place(image.as_raw(), memory.as_raw(), offset, 1);
        if let Some(object) = s.objects.get_mut(&image.as_raw()) {
            object.parents.push(memory.as_raw());
        }
        vk::Result::SUCCESS
    })
}

unsafe extern "system" fn allocate_sets(
    _: vk::Device,
    info: *const vk::DescriptorSetAllocateInfo<'_>,
    out: *mut vk::DescriptorSet,
) -> vk::Result {
    with(|s| {
        attempt!(s, "vkAllocateDescriptorSets");
        let info = unsafe { &*info };
        s.check(
            "set",
            unsafe { *info.p_set_layouts }.as_raw(),
            "DescriptorSetLayout",
        );
        // Freed with the pool, which each of them remembers.
        let pool = info.descriptor_pool.as_raw();
        for at in 0..info.descriptor_set_count as usize {
            let set = pool | (at as u64 + 1) << 32;
            unsafe { *out.add(at) = vk::DescriptorSet::from_raw(set) };
        }
        vk::Result::SUCCESS
    })
}

/// The pool becomes a child of what its sets use now, so the order is checked.
unsafe extern "system" fn update_sets(
    _: vk::Device,
    _: u32,
    write: *const vk::WriteDescriptorSet<'_>,
    _: u32,
    _: *const vk::CopyDescriptorSet<'_>,
) {
    with(|s| {
        let write = unsafe { &*write };
        let mut used = Vec::new();
        if let Some(buffer) = unsafe { write.p_buffer_info.as_ref() } {
            s.check("set", buffer.buffer.as_raw(), "Buffer");
            used.push(buffer.buffer.as_raw());
        }
        let images = match write.p_image_info.is_null() {
            true => &[],
            false => unsafe {
                std::slice::from_raw_parts(write.p_image_info, write.descriptor_count as usize)
            },
        };
        for image in images {
            if write.descriptor_type != vk::DescriptorType::SAMPLER {
                s.check("set", image.image_view.as_raw(), "ImageView");
                used.push(image.image_view.as_raw());
            }
            let storage = write.descriptor_type == vk::DescriptorType::STORAGE_IMAGE;
            if storage != (image.image_layout == vk::ImageLayout::GENERAL) {
                let layout = image.image_layout.as_raw();
                s.problem(format!("set: image in layout {layout}"));
            }
            if !storage && write.descriptor_type != vk::DescriptorType::SAMPLED_IMAGE {
                s.check("set", image.sampler.as_raw(), "Sampler");
                used.push(image.sampler.as_raw());
            }
        }
        if write.descriptor_type == vk::DescriptorType::ACCELERATION_STRUCTURE_KHR {
            let scenes = write
                .p_next
                .cast::<vk::WriteDescriptorSetAccelerationStructureKHR<'_>>();
            let scene = unsafe { *(*scenes).p_acceleration_structures }.as_raw();
            s.check("set", scene, "AccelerationStructureKHR");
            used.push(scene);
        }
        let set = write.dst_set.as_raw();
        let pool = set & 0xffff_ffff;
        let old = s.written.insert((set, write.dst_binding), used.clone());
        if let Some(object) = s.objects.get_mut(&pool) {
            for gone in old.unwrap_or_default() {
                if let Some(at) = object.parents.iter().rposition(|p| *p == gone) {
                    object.parents.remove(at);
                }
            }
            object.parents.extend(used);
        }
    });
}

unsafe extern "system" fn features(
    _: vk::PhysicalDevice,
    out: *mut vk::PhysicalDeviceFeatures2<'_>,
) {
    // A driver leaves the features of extensions that it lacks as they are.
    let without = with(|s| s.plan.without);
    let has = |name| without != Some(name);
    unsafe {
        (*out).features.sampler_anisotropy = vk::TRUE;
        (*out).features.fill_mode_non_solid = vk::TRUE;
        (*out).features.multi_draw_indirect = vk::TRUE;
        (*out).features.draw_indirect_first_instance = vk::TRUE;
        (*out).features.sample_rate_shading = vk::TRUE;
        (*out).features.large_points = vk::TRUE;
        (*out).features.geometry_shader = vk::TRUE;
        (*out).features.pipeline_statistics_query = has(c"pipelineStatisticsQuery").into();
        (*out).features.tessellation_shader = has(c"tessellationShader").into();
        let mut next = (*out).p_next.cast::<vk::BaseOutStructure<'_>>();
        while let Some(item) = next.as_mut() {
            if item.s_type == vk::StructureType::PHYSICAL_DEVICE_VULKAN_1_3_FEATURES {
                let features = next.cast::<vk::PhysicalDeviceVulkan13Features<'_>>();
                (*features).dynamic_rendering = vk::TRUE;
            }
            if item.s_type == vk::StructureType::PHYSICAL_DEVICE_VULKAN_1_2_FEATURES {
                let features = next.cast::<vk::PhysicalDeviceVulkan12Features<'_>>();
                (*features).buffer_device_address = vk::TRUE;
                (*features).runtime_descriptor_array = vk::TRUE;
                (*features).shader_sampled_image_array_non_uniform_indexing = vk::TRUE;
            }
            if item.s_type == vk::StructureType::PHYSICAL_DEVICE_ACCELERATION_STRUCTURE_FEATURES_KHR
                && has(ash::khr::acceleration_structure::NAME)
            {
                let features =
                    next.cast::<vk::PhysicalDeviceAccelerationStructureFeaturesKHR<'_>>();
                (*features).acceleration_structure = vk::TRUE;
            }
            if item.s_type == vk::StructureType::PHYSICAL_DEVICE_RAY_QUERY_FEATURES_KHR
                && has(ash::khr::ray_query::NAME)
            {
                let features = next.cast::<vk::PhysicalDeviceRayQueryFeaturesKHR<'_>>();
                (*features).ray_query = vk::TRUE;
            }
            if item.s_type == vk::StructureType::PHYSICAL_DEVICE_RAY_TRACING_PIPELINE_FEATURES_KHR
                && has(ash::khr::ray_tracing_pipeline::NAME)
            {
                let features = next.cast::<vk::PhysicalDeviceRayTracingPipelineFeaturesKHR<'_>>();
                (*features).ray_tracing_pipeline = vk::TRUE;
            }
            if item.s_type == vk::StructureType::PHYSICAL_DEVICE_MESH_SHADER_FEATURES_EXT
                && has(ash::ext::mesh_shader::NAME)
            {
                let features = next.cast::<vk::PhysicalDeviceMeshShaderFeaturesEXT<'_>>();
                (*features).mesh_shader = vk::TRUE;
                (*features).task_shader = vk::TRUE;
            }
            next = item.p_next;
        }
    }
}

unsafe extern "system" fn format_properties(
    _: vk::PhysicalDevice,
    format: vk::Format,
    out: *mut vk::FormatProperties,
) {
    // As on most GPUs, shaders cannot write sRGB colors.
    let not = match format {
        vk::Format::R8G8B8A8_SRGB => vk::FormatFeatureFlags::STORAGE_IMAGE,
        _ => vk::FormatFeatureFlags::empty(),
    };
    let properties = vk::FormatProperties {
        optimal_tiling_features: vk::FormatFeatureFlags::from_raw(u32::MAX) & !not,
        ..Default::default()
    };
    unsafe { *out = properties };
}

unsafe extern "system" fn cmd_begin_rendering(
    _: vk::CommandBuffer,
    info: *const vk::RenderingInfo<'_>,
) {
    with(|s| {
        let info = unsafe { &*info };
        let views = (0..info.color_attachment_count as usize)
            .map(|i| unsafe { &*info.p_color_attachments.add(i) })
            .chain(unsafe { info.p_depth_attachment.as_ref() })
            .flat_map(|a| [a.image_view.as_raw(), a.resolve_image_view.as_raw()])
            .filter(|view| *view != 0);
        for view in views.collect::<Vec<_>>() {
            s.check("rendering", view, "ImageView");
            s.used.push(view);
        }
    });
}

unsafe extern "system" fn cmd_end_rendering(_: vk::CommandBuffer) {}

unsafe extern "system" fn cmd_set_viewport(
    _: vk::CommandBuffer,
    _: u32,
    _: u32,
    _: *const vk::Viewport,
) {
}

unsafe extern "system" fn cmd_set_scissor(
    _: vk::CommandBuffer,
    _: u32,
    _: u32,
    _: *const vk::Rect2D,
) {
}

unsafe extern "system" fn cmd_bind_vertex_buffers(
    _: vk::CommandBuffer,
    _: u32,
    count: u32,
    buffers: *const vk::Buffer,
    _: *const vk::DeviceSize,
) {
    with(|s| {
        for i in 0..count as usize {
            let buffer = unsafe { *buffers.add(i) }.as_raw();
            s.check("vertices", buffer, "Buffer");
            s.used.push(buffer);
        }
    });
}

unsafe extern "system" fn cmd_bind_index_buffer(
    _: vk::CommandBuffer,
    buffer: vk::Buffer,
    _: vk::DeviceSize,
    _: vk::IndexType,
) {
    with(|s| {
        s.check("indices", buffer.as_raw(), "Buffer");
        s.used.push(buffer.as_raw());
    });
}

unsafe extern "system" fn cmd_bind_descriptor_sets(
    _: vk::CommandBuffer,
    _: vk::PipelineBindPoint,
    layout: vk::PipelineLayout,
    _: u32,
    count: u32,
    sets: *const vk::DescriptorSet,
    _: u32,
    _: *const u32,
) {
    with(|s| {
        s.check("sets", layout.as_raw(), "PipelineLayout");
        for i in 0..count as usize {
            let pool = unsafe { *sets.add(i) }.as_raw() & 0xffff_ffff;
            s.check("sets", pool, "DescriptorPool");
            s.used.push(pool);
        }
    });
}

unsafe extern "system" fn cmd_draw_indexed(
    _: vk::CommandBuffer,
    _: u32,
    _: u32,
    _: u32,
    _: i32,
    _: u32,
) {
}

unsafe extern "system" fn cmd_fill_buffer(
    _: vk::CommandBuffer,
    buffer: vk::Buffer,
    _: u64,
    _: u64,
    _: u32,
) {
    with(|s| {
        s.check("fill", buffer.as_raw(), "Buffer");
        s.used.push(buffer.as_raw());
    });
}

unsafe extern "system" fn cmd_clear_color_image(
    _: vk::CommandBuffer,
    image: vk::Image,
    _: vk::ImageLayout,
    _: *const vk::ClearColorValue,
    _: u32,
    _: *const vk::ImageSubresourceRange,
) {
    with(|s| {
        s.check("clear", image.as_raw(), "Image");
        s.used.push(image.as_raw());
    });
}

unsafe extern "system" fn cmd_copy_buffer(
    _: vk::CommandBuffer,
    from: vk::Buffer,
    to: vk::Buffer,
    _: u32,
    _: *const vk::BufferCopy,
) {
    with(|s| {
        for buffer in [from.as_raw(), to.as_raw()] {
            s.check("copy", buffer, "Buffer");
            s.used.push(buffer);
        }
    });
}

unsafe extern "system" fn cmd_copy_buffer_to_image(
    _: vk::CommandBuffer,
    buffer: vk::Buffer,
    image: vk::Image,
    _: vk::ImageLayout,
    _: u32,
    _: *const vk::BufferImageCopy,
) {
    with(|s| {
        s.check("copy", buffer.as_raw(), "Buffer");
        s.check("copy", image.as_raw(), "Image");
        s.used.extend([buffer.as_raw(), image.as_raw()]);
    });
}

unsafe extern "system" fn cmd_blit_image(
    _: vk::CommandBuffer,
    from: vk::Image,
    _: vk::ImageLayout,
    to: vk::Image,
    _: vk::ImageLayout,
    _: u32,
    _: *const vk::ImageBlit,
    _: vk::Filter,
) {
    with(|s| {
        for image in [from.as_raw(), to.as_raw()] {
            s.check("blit", image, "Image");
            s.used.push(image);
        }
    });
}

unsafe extern "system" fn allocate_memory(
    device: vk::Device,
    info: *const vk::MemoryAllocateInfo<'_>,
    _: *const vk::AllocationCallbacks<'_>,
    out: *mut vk::DeviceMemory,
) -> vk::Result {
    with(|s| {
        attempt!(s, "vkAllocateMemory");
        let info = unsafe { &*info };
        let memory = s.create("DeviceMemory", &[device.as_raw()]);
        if info.memory_type_index != 1 {
            s.local.push(memory);
        }
        s.memory
            .insert(memory, vec![0; info.allocation_size as usize / 4]);
        unsafe { *out = vk::DeviceMemory::from_raw(memory) };
        vk::Result::SUCCESS
    })
}

unsafe extern "system" fn free_memory(
    _: vk::Device,
    memory: vk::DeviceMemory,
    _: *const vk::AllocationCallbacks<'_>,
) {
    with(|s| {
        s.destroy("DeviceMemory", memory.as_raw());
        s.memory.remove(&memory.as_raw());
    });
}

unsafe extern "system" fn bind_buffer_memory(
    _: vk::Device,
    buffer: vk::Buffer,
    memory: vk::DeviceMemory,
    offset: u64,
) -> vk::Result {
    with(|s| {
        attempt!(s, "vkBindBufferMemory");
        let size = s.sizes.get(&buffer.as_raw()).copied().unwrap_or(1);
        s.place(buffer.as_raw(), memory.as_raw(), offset, size);
        s.bound.insert(buffer.as_raw(), memory.as_raw());
        if let Some(object) = s.objects.get_mut(&buffer.as_raw()) {
            object.parents.push(memory.as_raw());
        }
        vk::Result::SUCCESS
    })
}

unsafe extern "system" fn map_memory(
    _: vk::Device,
    memory: vk::DeviceMemory,
    _: u64,
    _: u64,
    _: vk::MemoryMapFlags,
    out: *mut *mut c_void,
) -> vk::Result {
    with(|s| {
        attempt!(s, "vkMapMemory");
        if s.local.contains(&memory.as_raw()) {
            s.problem("memory is not host visible".into());
        }
        match s.memory.get_mut(&memory.as_raw()) {
            Some(words) => unsafe { *out = words.as_mut_ptr().cast() },
            None => s.problem("map of dead memory".into()),
        }
        vk::Result::SUCCESS
    })
}

unsafe extern "system" fn unmap_memory(_: vk::Device, memory: vk::DeviceMemory) {
    with(|s| s.check("unmap", memory.as_raw(), "DeviceMemory"));
}

unsafe extern "system" fn allocate_command_buffers(
    _: vk::Device,
    info: *const vk::CommandBufferAllocateInfo<'_>,
    out: *mut vk::CommandBuffer,
) -> vk::Result {
    with(|s| {
        attempt!(s, "vkAllocateCommandBuffers");
        // Freed with the pool, which it remembers.
        let pool = unsafe { &*info }.command_pool.as_raw();
        unsafe { *out = vk::CommandBuffer::from_raw(pool + 1) };
        vk::Result::SUCCESS
    })
}

unsafe extern "system" fn reset_command_pool(
    _: vk::Device,
    pool: vk::CommandPool,
    _: vk::CommandPoolResetFlags,
) -> vk::Result {
    with(|s| {
        attempt!(s, "vkResetCommandPool");
        s.check("reset", pool.as_raw(), "CommandPool");
        if s.objects.get(&pool.as_raw()).is_some_and(|o| o.busy) {
            s.problem("command pool reset while the GPU may use it".into());
        }
        vk::Result::SUCCESS
    })
}

unsafe extern "system" fn begin_command_buffer(
    commands: vk::CommandBuffer,
    info: *const vk::CommandBufferBeginInfo<'_>,
) -> vk::Result {
    with(|s| {
        attempt!(s, "vkBeginCommandBuffer");
        // Only secondary ones inherit something.
        if !unsafe { (*info).p_inheritance_info }.is_null() {
            s.sheets.insert(commands.as_raw(), false);
            return vk::Result::SUCCESS;
        }
        s.recording = true;
        s.copies.clear();
        s.used.clear();
        s.used.push(commands.as_raw() - 1);
        vk::Result::SUCCESS
    })
}

unsafe extern "system" fn execute_commands(
    _: vk::CommandBuffer,
    count: u32,
    list: *const vk::CommandBuffer,
) {
    with(|s| {
        for i in 0..count as usize {
            let sheet = unsafe { *list.add(i) }.as_raw();
            // It can be played once, and only after its end.
            if s.sheets.remove(&sheet) != Some(true) {
                s.problem("a secondary command buffer that is not ready".into());
            }
            s.used.push(sheet - 1);
        }
    });
}

unsafe extern "system" fn end_command_buffer(commands: vk::CommandBuffer) -> vk::Result {
    with(|s| {
        attempt!(s, "vkEndCommandBuffer");
        if let Some(done) = s.sheets.get_mut(&commands.as_raw()) {
            *done = true;
            return vk::Result::SUCCESS;
        }
        s.recording = false;
        vk::Result::SUCCESS
    })
}

unsafe extern "system" fn reset_fences(
    _: vk::Device,
    _: u32,
    fence: *const vk::Fence,
) -> vk::Result {
    with(|s| {
        attempt!(s, "vkResetFences");
        let fence = unsafe { *fence }.as_raw();
        if s.fences.contains_key(&fence) {
            s.problem("fence reset while the GPU may signal it".into());
        }
        s.signaled.insert(fence, false);
        vk::Result::SUCCESS
    })
}

unsafe extern "system" fn queue_submit(
    _: vk::Queue,
    _: u32,
    info: *const vk::SubmitInfo<'_>,
    fence: vk::Fence,
) -> vk::Result {
    with(|s| {
        attempt!(s, "vkQueueSubmit");
        let info = unsafe { &*info };
        if s.recording {
            s.problem("submission of an open command buffer".into());
        }
        let mut used = s.used.clone();
        for (count, list) in [
            (info.wait_semaphore_count, info.p_wait_semaphores),
            (info.signal_semaphore_count, info.p_signal_semaphores),
        ] {
            used.extend((0..count as usize).map(|i| unsafe { *list.add(i) }.as_raw()));
        }
        used.push(fence.as_raw());
        for handle in &used {
            if !s.objects.contains_key(handle) {
                s.problem("submission of a dead object".into());
            }
        }
        s.mark(&used, true);
        s.fences.insert(fence.as_raw(), used);
        s.signaled.insert(fence.as_raw(), true);
        s.submissions += 1;
        s.execute();
        vk::Result::SUCCESS
    })
}

unsafe extern "system" fn wait_for_fences(
    _: vk::Device,
    _: u32,
    fence: *const vk::Fence,
    _: vk::Bool32,
    _: u64,
) -> vk::Result {
    with(|s| {
        attempt!(s, "vkWaitForFences");
        match s.fence(unsafe { *fence }.as_raw()) {
            vk::Result::NOT_READY => vk::Result::TIMEOUT,
            result => result,
        }
    })
}

unsafe extern "system" fn fence_status(_: vk::Device, fence: vk::Fence) -> vk::Result {
    with(|s| s.fence(fence.as_raw()))
}

unsafe extern "system" fn query_results(
    _: vk::Device,
    pool: vk::QueryPool,
    first: u32,
    count: u32,
    size: usize,
    out: *mut c_void,
    _: u64,
    _: vk::QueryResultFlags,
) -> vk::Result {
    with(|s| {
        attempt!(s, "vkGetQueryPoolResults");
        if let Some(done) = s.counts.get(&pool.as_raw()) {
            if !done {
                return vk::Result::NOT_READY;
            }
            for i in 0..size / 8 {
                unsafe { *out.cast::<u64>().add(i) = 1000 + i as u64 };
            }
            return vk::Result::SUCCESS;
        }
        let (_, written) = s.queries.get(&pool.as_raw()).copied().unwrap_or_default();
        if first + count > written {
            return vk::Result::NOT_READY;
        }
        // 1 ms between two of them, at 10 ns per tick.
        for i in 0..count as usize {
            let ticks = s.ticks + (first as u64 + i as u64) * 100_000;
            unsafe { *out.cast::<u64>().add(i) = ticks };
        }
        vk::Result::SUCCESS
    })
}

unsafe extern "system" fn cmd_reset_query_pool(
    _: vk::CommandBuffer,
    pool: vk::QueryPool,
    _: u32,
    count: u32,
) {
    with(|s| {
        s.used.push(pool.as_raw());
        s.queries.insert(pool.as_raw(), (count, 0));
        s.counts.remove(&pool.as_raw());
    });
}

unsafe extern "system" fn cmd_write_timestamp(
    _: vk::CommandBuffer,
    _: vk::PipelineStageFlags,
    pool: vk::QueryPool,
    query: u32,
) {
    with(|s| {
        s.check("timestamp", pool.as_raw(), "QueryPool");
        // Each query once, in order.
        let state = s.queries.get(&pool.as_raw()).copied().unwrap_or_default();
        if query >= state.0 || query != state.1 {
            s.problem(format!("timestamp {query} after {state:?}"));
        }
        s.queries.insert(pool.as_raw(), (state.0, query + 1));
    });
}

unsafe extern "system" fn cmd_begin_query(
    _: vk::CommandBuffer,
    pool: vk::QueryPool,
    query: u32,
    _: vk::QueryControlFlags,
) {
    with(|s| {
        s.check("query", pool.as_raw(), "QueryPool");
        let reset = s.queries.get(&pool.as_raw()).is_some_and(|q| query < q.0);
        if !reset || s.counts.insert(pool.as_raw(), false).is_some() {
            s.problem(format!("query {query} begins without a reset"));
        }
    });
}

unsafe extern "system" fn cmd_end_query(_: vk::CommandBuffer, pool: vk::QueryPool, query: u32) {
    with(|s| {
        if s.counts.insert(pool.as_raw(), true) != Some(false) {
            s.problem(format!("query {query} ends without a start"));
        }
    });
}

unsafe extern "system" fn cmd_begin_render_pass(
    _: vk::CommandBuffer,
    info: *const vk::RenderPassBeginInfo<'_>,
    _: vk::SubpassContents,
) {
    with(|s| {
        let info = unsafe { &*info };
        let (pass, target) = (info.render_pass.as_raw(), info.framebuffer.as_raw());
        s.check("render pass", target, "Framebuffer");
        s.used.extend([pass, target]);
        s.target = s.targets.get(&target).copied().unwrap_or(0);
    });
}

unsafe extern "system" fn cmd_end_render_pass(_: vk::CommandBuffer) {}

unsafe extern "system" fn cmd_bind_pipeline(
    _: vk::CommandBuffer,
    _: vk::PipelineBindPoint,
    pipeline: vk::Pipeline,
) {
    with(|s| s.used.push(pipeline.as_raw()));
}

unsafe extern "system" fn cmd_push_constants(
    _: vk::CommandBuffer,
    _: vk::PipelineLayout,
    _: vk::ShaderStageFlags,
    _: u32,
    size: u32,
    data: *const c_void,
) {
    with(|s| {
        if size == 0 || !size.is_multiple_of(4) {
            s.problem("push constants are not whole words".into());
            return;
        }
        for at in 0..s.push.len().min(size as usize / 4) {
            s.push[at] = unsafe { data.cast::<u32>().add(at).read_unaligned() };
        }
    });
}

unsafe extern "system" fn cmd_draw(_: vk::CommandBuffer, _: u32, _: u32, _: u32, _: u32) {
    with(|s| {
        let picture = Picture {
            scene: s.push,
            fills: Vec::new(),
        };
        s.pictures.insert(s.target, picture);
    });
}

unsafe extern "system" fn cmd_clear_attachments(
    _: vk::CommandBuffer,
    _: u32,
    attachment: *const vk::ClearAttachment,
    count: u32,
    rects: *const vk::ClearRect,
) {
    with(|s| {
        let color = unsafe { (*attachment).clear_value.color.float32 };
        let byte = |v: f32| (v * 255.0) as u32;
        let color =
            byte(color[3]) << 24 | byte(color[0]) << 16 | byte(color[1]) << 8 | byte(color[2]);
        let rects = unsafe { std::slice::from_raw_parts(rects, count as usize) };
        let picture = s.pictures.entry(s.target).or_default();
        picture.fills.extend(rects.iter().map(|r| (r.rect, color)));
    });
}

unsafe extern "system" fn cmd_pipeline_barrier(
    _: vk::CommandBuffer,
    _: vk::PipelineStageFlags,
    _: vk::PipelineStageFlags,
    _: vk::DependencyFlags,
    _: u32,
    _: *const vk::MemoryBarrier<'_>,
    _: u32,
    _: *const vk::BufferMemoryBarrier<'_>,
    _: u32,
    _: *const vk::ImageMemoryBarrier<'_>,
) {
}

unsafe extern "system" fn cmd_copy_image_to_buffer(
    _: vk::CommandBuffer,
    image: vk::Image,
    _: vk::ImageLayout,
    buffer: vk::Buffer,
    count: u32,
    regions: *const vk::BufferImageCopy,
) {
    with(|s| {
        s.used.push(buffer.as_raw());
        for region in unsafe { std::slice::from_raw_parts(regions, count as usize) } {
            s.copies.push((image.as_raw(), buffer.as_raw(), *region));
        }
    });
}

unsafe extern "system" fn device_lookup(
    _: vk::Device,
    name: *const c_char,
) -> vk::PFN_vkVoidFunction {
    find(name)
}

/// The driver's entry point.
///
/// # Safety
/// `name` must be a valid C string.
pub unsafe extern "system" fn lookup(
    _: vk::Instance,
    name: *const c_char,
) -> vk::PFN_vkVoidFunction {
    find(name)
}

/// Checks every signature against the Vulkan declaration.
macro_rules! table {
    ($name:expr; $($text:literal $kind:ident $function:ident;)*) => {
        match $name {
            $($text => {
                let function: vk::$kind = $function;
                // The caller casts it back to the type that belongs to the name.
                Some(unsafe {
                    std::mem::transmute::<vk::$kind, unsafe extern "system" fn()>(function)
                })
            })*
            _ => None,
        }
    };
}

fn find(name: *const c_char) -> vk::PFN_vkVoidFunction {
    let name = unsafe { CStr::from_ptr(name) };
    if with(|s| s.plan.missing == Some(name)) {
        return None;
    }
    table! { name.to_bytes();
        b"vkEnumerateInstanceExtensionProperties" PFN_vkEnumerateInstanceExtensionProperties enumerate_instance_extensions;
        b"vkCreateInstance" PFN_vkCreateInstance create_instance;
        b"vkDestroyInstance" PFN_vkDestroyInstance destroy_instance;
        b"vkEnumeratePhysicalDevices" PFN_vkEnumeratePhysicalDevices enumerate_physical_devices;
        b"vkGetPhysicalDeviceProperties" PFN_vkGetPhysicalDeviceProperties physical_properties;
        b"vkGetPhysicalDeviceProperties2" PFN_vkGetPhysicalDeviceProperties2 physical_properties2;
        b"vkGetPhysicalDeviceQueueFamilyProperties" PFN_vkGetPhysicalDeviceQueueFamilyProperties queue_families;
        b"vkGetPhysicalDeviceMemoryProperties" PFN_vkGetPhysicalDeviceMemoryProperties memory_properties;
        b"vkEnumerateDeviceExtensionProperties" PFN_vkEnumerateDeviceExtensionProperties enumerate_device_extensions;
        b"vkCreateDevice" PFN_vkCreateDevice create_device;
        b"vkGetDeviceProcAddr" PFN_vkGetDeviceProcAddr device_lookup;
        b"vkGetPhysicalDeviceDisplayPropertiesKHR" PFN_vkGetPhysicalDeviceDisplayPropertiesKHR display_properties;
        b"vkGetDisplayModePropertiesKHR" PFN_vkGetDisplayModePropertiesKHR display_modes;
        b"vkCreateDisplayPlaneSurfaceKHR" PFN_vkCreateDisplayPlaneSurfaceKHR create_display_surface;
        b"vkCreateHeadlessSurfaceEXT" PFN_vkCreateHeadlessSurfaceEXT create_headless_surface;
        b"vkDestroySurfaceKHR" PFN_vkDestroySurfaceKHR destroy_surface;
        b"vkGetPhysicalDeviceSurfaceSupportKHR" PFN_vkGetPhysicalDeviceSurfaceSupportKHR surface_support;
        b"vkGetPhysicalDeviceSurfaceCapabilitiesKHR" PFN_vkGetPhysicalDeviceSurfaceCapabilitiesKHR surface_capabilities;
        b"vkGetPhysicalDeviceSurfaceFormatsKHR" PFN_vkGetPhysicalDeviceSurfaceFormatsKHR surface_formats;
        b"vkGetPhysicalDeviceSurfacePresentModesKHR" PFN_vkGetPhysicalDeviceSurfacePresentModesKHR present_modes;
        b"vkDestroyDevice" PFN_vkDestroyDevice destroy_device;
        b"vkGetDeviceQueue" PFN_vkGetDeviceQueue device_queue;
        b"vkDeviceWaitIdle" PFN_vkDeviceWaitIdle device_wait_idle;
        b"vkCreateSwapchainKHR" PFN_vkCreateSwapchainKHR create_swapchain;
        b"vkDestroySwapchainKHR" PFN_vkDestroySwapchainKHR destroy_swapchain;
        b"vkGetSwapchainImagesKHR" PFN_vkGetSwapchainImagesKHR swapchain_images;
        b"vkAcquireNextImageKHR" PFN_vkAcquireNextImageKHR acquire_next_image;
        b"vkQueuePresentKHR" PFN_vkQueuePresentKHR queue_present;
        b"vkCreateSemaphore" PFN_vkCreateSemaphore create_semaphore;
        b"vkDestroySemaphore" PFN_vkDestroySemaphore destroy_semaphore;
        b"vkCreateFence" PFN_vkCreateFence create_fence;
        b"vkDestroyFence" PFN_vkDestroyFence destroy_fence;
        b"vkResetFences" PFN_vkResetFences reset_fences;
        b"vkWaitForFences" PFN_vkWaitForFences wait_for_fences;
        b"vkGetFenceStatus" PFN_vkGetFenceStatus fence_status;
        b"vkCreateCommandPool" PFN_vkCreateCommandPool create_command_pool;
        b"vkDestroyCommandPool" PFN_vkDestroyCommandPool destroy_command_pool;
        b"vkResetCommandPool" PFN_vkResetCommandPool reset_command_pool;
        b"vkAllocateCommandBuffers" PFN_vkAllocateCommandBuffers allocate_command_buffers;
        b"vkBeginCommandBuffer" PFN_vkBeginCommandBuffer begin_command_buffer;
        b"vkEndCommandBuffer" PFN_vkEndCommandBuffer end_command_buffer;
        b"vkQueueSubmit" PFN_vkQueueSubmit queue_submit;
        b"vkCreateBuffer" PFN_vkCreateBuffer create_buffer;
        b"vkDestroyBuffer" PFN_vkDestroyBuffer destroy_buffer;
        b"vkGetBufferMemoryRequirements" PFN_vkGetBufferMemoryRequirements buffer_requirements;
        b"vkGetBufferMemoryRequirements2" PFN_vkGetBufferMemoryRequirements2 buffer_requirements_2;
        b"vkGetImageMemoryRequirements2" PFN_vkGetImageMemoryRequirements2 image_requirements_2;
        b"vkAllocateMemory" PFN_vkAllocateMemory allocate_memory;
        b"vkFreeMemory" PFN_vkFreeMemory free_memory;
        b"vkBindBufferMemory" PFN_vkBindBufferMemory bind_buffer_memory;
        b"vkMapMemory" PFN_vkMapMemory map_memory;
        b"vkUnmapMemory" PFN_vkUnmapMemory unmap_memory;
        b"vkGetPhysicalDeviceFeatures2" PFN_vkGetPhysicalDeviceFeatures2 features;
        b"vkGetPhysicalDeviceFormatProperties" PFN_vkGetPhysicalDeviceFormatProperties format_properties;
        b"vkCreateImage" PFN_vkCreateImage create_image;
        b"vkDestroyImage" PFN_vkDestroyImage destroy_image;
        b"vkGetImageMemoryRequirements" PFN_vkGetImageMemoryRequirements image_requirements;
        b"vkBindImageMemory" PFN_vkBindImageMemory bind_image_memory;
        b"vkCreateSampler" PFN_vkCreateSampler create_sampler;
        b"vkDestroySampler" PFN_vkDestroySampler destroy_sampler;
        b"vkCreateDescriptorSetLayout" PFN_vkCreateDescriptorSetLayout create_set_layout;
        b"vkDestroyDescriptorSetLayout" PFN_vkDestroyDescriptorSetLayout destroy_set_layout;
        b"vkCreateDescriptorPool" PFN_vkCreateDescriptorPool create_descriptor_pool;
        b"vkDestroyDescriptorPool" PFN_vkDestroyDescriptorPool destroy_descriptor_pool;
        b"vkAllocateDescriptorSets" PFN_vkAllocateDescriptorSets allocate_sets;
        b"vkUpdateDescriptorSets" PFN_vkUpdateDescriptorSets update_sets;
        b"vkCreateImageView" PFN_vkCreateImageView create_image_view;
        b"vkDestroyImageView" PFN_vkDestroyImageView destroy_image_view;
        b"vkCreateRenderPass" PFN_vkCreateRenderPass create_render_pass;
        b"vkDestroyRenderPass" PFN_vkDestroyRenderPass destroy_render_pass;
        b"vkCreateFramebuffer" PFN_vkCreateFramebuffer create_framebuffer;
        b"vkDestroyFramebuffer" PFN_vkDestroyFramebuffer destroy_framebuffer;
        b"vkCreateShaderModule" PFN_vkCreateShaderModule create_shader_module;
        b"vkDestroyShaderModule" PFN_vkDestroyShaderModule destroy_shader_module;
        b"vkCreatePipelineLayout" PFN_vkCreatePipelineLayout create_pipeline_layout;
        b"vkDestroyPipelineLayout" PFN_vkDestroyPipelineLayout destroy_pipeline_layout;
        b"vkCreateGraphicsPipelines" PFN_vkCreateGraphicsPipelines create_graphics_pipelines;
        b"vkCreatePipelineCache" PFN_vkCreatePipelineCache create_pipeline_cache;
        b"vkDestroyPipelineCache" PFN_vkDestroyPipelineCache destroy_pipeline_cache;
        b"vkGetPipelineCacheData" PFN_vkGetPipelineCacheData pipeline_cache_data;
        b"vkCmdExecuteCommands" PFN_vkCmdExecuteCommands execute_commands;
        b"vkCreateComputePipelines" PFN_vkCreateComputePipelines create_compute_pipelines;
        b"vkGetBufferDeviceAddress" PFN_vkGetBufferDeviceAddress buffer_address;
        b"vkCreateRayTracingPipelinesKHR" PFN_vkCreateRayTracingPipelinesKHR create_ray_pipelines;
        b"vkGetRayTracingShaderGroupHandlesKHR" PFN_vkGetRayTracingShaderGroupHandlesKHR group_handles;
        b"vkCmdTraceRaysKHR" PFN_vkCmdTraceRaysKHR cmd_trace_rays;
        b"vkCreateAccelerationStructureKHR" PFN_vkCreateAccelerationStructureKHR create_structure;
        b"vkDestroyAccelerationStructureKHR" PFN_vkDestroyAccelerationStructureKHR destroy_structure;
        b"vkGetAccelerationStructureBuildSizesKHR" PFN_vkGetAccelerationStructureBuildSizesKHR structure_sizes;
        b"vkGetAccelerationStructureDeviceAddressKHR" PFN_vkGetAccelerationStructureDeviceAddressKHR structure_address;
        b"vkCmdBuildAccelerationStructuresKHR" PFN_vkCmdBuildAccelerationStructuresKHR cmd_build_structures;
        b"vkCmdDrawMeshTasksEXT" PFN_vkCmdDrawMeshTasksEXT cmd_draw_mesh_tasks;
        b"vkCmdDispatch" PFN_vkCmdDispatch cmd_dispatch;
        b"vkCmdDrawIndexedIndirect" PFN_vkCmdDrawIndexedIndirect cmd_draw_indexed_indirect;
        b"vkCmdCopyImage" PFN_vkCmdCopyImage cmd_copy_image;
        b"vkDestroyPipeline" PFN_vkDestroyPipeline destroy_pipeline;
        b"vkCreateQueryPool" PFN_vkCreateQueryPool create_query_pool;
        b"vkDestroyQueryPool" PFN_vkDestroyQueryPool destroy_query_pool;
        b"vkGetQueryPoolResults" PFN_vkGetQueryPoolResults query_results;
        b"vkCmdResetQueryPool" PFN_vkCmdResetQueryPool cmd_reset_query_pool;
        b"vkCmdWriteTimestamp" PFN_vkCmdWriteTimestamp cmd_write_timestamp;
        b"vkCmdBeginQuery" PFN_vkCmdBeginQuery cmd_begin_query;
        b"vkCmdEndQuery" PFN_vkCmdEndQuery cmd_end_query;
        b"vkCmdBeginRenderPass" PFN_vkCmdBeginRenderPass cmd_begin_render_pass;
        b"vkCmdEndRenderPass" PFN_vkCmdEndRenderPass cmd_end_render_pass;
        b"vkCmdBindPipeline" PFN_vkCmdBindPipeline cmd_bind_pipeline;
        b"vkCmdPushConstants" PFN_vkCmdPushConstants cmd_push_constants;
        b"vkCmdDraw" PFN_vkCmdDraw cmd_draw;
        b"vkCmdClearAttachments" PFN_vkCmdClearAttachments cmd_clear_attachments;
        b"vkCmdPipelineBarrier" PFN_vkCmdPipelineBarrier cmd_pipeline_barrier;
        b"vkCmdBeginRendering" PFN_vkCmdBeginRendering cmd_begin_rendering;
        b"vkCmdEndRendering" PFN_vkCmdEndRendering cmd_end_rendering;
        b"vkCmdSetViewport" PFN_vkCmdSetViewport cmd_set_viewport;
        b"vkCmdSetScissor" PFN_vkCmdSetScissor cmd_set_scissor;
        b"vkCmdBindVertexBuffers" PFN_vkCmdBindVertexBuffers cmd_bind_vertex_buffers;
        b"vkCmdBindIndexBuffer" PFN_vkCmdBindIndexBuffer cmd_bind_index_buffer;
        b"vkCmdBindDescriptorSets" PFN_vkCmdBindDescriptorSets cmd_bind_descriptor_sets;
        b"vkCmdDrawIndexed" PFN_vkCmdDrawIndexed cmd_draw_indexed;
        b"vkCmdFillBuffer" PFN_vkCmdFillBuffer cmd_fill_buffer;
        b"vkCmdClearColorImage" PFN_vkCmdClearColorImage cmd_clear_color_image;
        b"vkCmdCopyBuffer" PFN_vkCmdCopyBuffer cmd_copy_buffer;
        b"vkCmdCopyBufferToImage" PFN_vkCmdCopyBufferToImage cmd_copy_buffer_to_image;
        b"vkCmdBlitImage" PFN_vkCmdBlitImage cmd_blit_image;
        b"vkCmdCopyImageToBuffer" PFN_vkCmdCopyImageToBuffer cmd_copy_image_to_buffer;
    }
}
