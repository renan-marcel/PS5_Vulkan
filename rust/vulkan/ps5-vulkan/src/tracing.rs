// Copyright (C) 2026 Mihawk-99
// SPDX-License-Identifier: GPL-3.0-or-later
//! Pipelines that trace rays, and the table that says which shader runs when.
use crate::{
    Buffer, Device, Error, Held, Object, PhysicalDevice, Pipeline, PipelineCache, PipelineLayout,
    Place, Result, Stage,
    device::same,
    error::Named,
    pipeline::{PipelineInner, with_stages},
};
use alloc::{rc::Rc, vec, vec::Vec};
use ash::vk;

/// What a GPU allows for tracing rays.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct RayLimits {
    /// Bytes that name a group of shaders.
    pub handle: u32,
    /// What the distance between two records is a multiple of.
    pub handle_alignment: u32,
    /// What the address of each part of the table is a multiple of.
    pub base_alignment: u32,
    /// The most bytes from one record to the next.
    pub stride: u32,
    /// How deep a ray may start other rays. The first one counts.
    pub depth: u32,
    /// The most rays of one trace.
    pub rays: u32,
    /// The most rays along each side of a trace.
    pub sides: [u64; 3],
}

impl RayLimits {
    /// Ask the GPU. All zero without `VK_KHR_ray_tracing_pipeline`.
    pub fn of(gpu: &PhysicalDevice) -> Self {
        let mut own = vk::PhysicalDeviceRayTracingPipelinePropertiesKHR::default();
        let mut all = vk::PhysicalDeviceProperties2::default().push_next(&mut own);
        gpu.more_properties(&mut all);
        let general = all.properties.limits;
        let side = |at: usize| {
            u64::from(general.max_compute_work_group_count[at])
                * u64::from(general.max_compute_work_group_size[at])
        };
        if own.shader_group_handle_size == 0 {
            return Self::default();
        }
        Self {
            handle: own.shader_group_handle_size,
            handle_alignment: own.shader_group_handle_alignment,
            base_alignment: own.shader_group_base_alignment,
            stride: own.max_shader_group_stride,
            depth: own.max_ray_recursion_depth,
            rays: own.max_ray_dispatch_invocation_count,
            sides: [side(0), side(1), side(2)],
        }
    }

    /// Whether one trace may have this many rays along each side.
    pub fn allows(&self, [x, y, z]: [u32; 3]) -> bool {
        let sides = [x, y, z].into_iter().zip(self.sides);
        let all = u64::from(x)
            .checked_mul(u64::from(y))
            .and_then(|all| all.checked_mul(u64::from(z)));
        sides.into_iter().all(|(n, most)| u64::from(n) <= most)
            && all.is_some_and(|all| all <= u64::from(self.rays))
    }
}

/// Where the records of a table are, from an aligned start.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct RayTable {
    /// Bytes from one record to the next.
    pub stride: u64,
    /// Bytes from one ray generation record to the next. Each is a part of its own.
    pub first_stride: u64,
    /// Starts of the parts: ray generation, miss, hit and callable.
    pub starts: [u64; 4],
    /// Records of each part.
    pub counts: [u32; 4],
    /// Bytes of the whole table.
    pub size: u64,
}

impl RayTable {
    /// Arrange this many records of each part.
    pub fn new(limits: &RayLimits, counts: [u32; 4]) -> Result<Self> {
        let refused = Error::Unsupported("limits of the ray table");
        let up = |value: u64, to: u32| value.checked_next_multiple_of(u64::from(to)).ok_or(refused);
        let aligned = |to: u32| to.is_power_of_two();
        if limits.handle == 0
            || !aligned(limits.handle_alignment)
            || !aligned(limits.base_alignment)
            || limits.base_alignment < limits.handle_alignment
        {
            return Err(refused);
        }
        let stride = up(u64::from(limits.handle), limits.handle_alignment)?;
        if stride > u64::from(limits.stride) {
            return Err(refused);
        }
        let first_stride = up(stride, limits.base_alignment)?;
        let mut starts = [0; 4];
        let mut size = 0u64;
        for (part, count) in counts.into_iter().enumerate() {
            starts[part] = up(size, limits.base_alignment)?;
            let step = if part == 0 { first_stride } else { stride };
            size = (u64::from(count).checked_mul(step))
                .and_then(|bytes| bytes.checked_add(starts[part]))
                .ok_or(refused)?;
        }
        Ok(Self {
            stride,
            first_stride,
            starts,
            counts,
            size,
        })
    }

    /// Where a record of a part starts.
    pub fn record(&self, part: usize, at: u32) -> u64 {
        let step = if part == 0 {
            self.first_stride
        } else {
            self.stride
        };
        self.starts[part] + u64::from(at) * step
    }

    /// The parts for one trace, with one of the ray generation shaders. Parts
    /// without records are zero.
    pub fn regions(&self, start: u64, first: u32) -> [vk::StridedDeviceAddressRegionKHR; 4] {
        core::array::from_fn(|part| match (part, self.counts[part]) {
            (_, 0) => vk::StridedDeviceAddressRegionKHR::default(),
            // Its size and its stride must be the same.
            (0, _) => vk::StridedDeviceAddressRegionKHR {
                device_address: start + self.record(0, first),
                stride: self.stride,
                size: self.stride,
            },
            (_, count) => vk::StridedDeviceAddressRegionKHR {
                device_address: start + self.starts[part],
                stride: self.stride,
                size: self.stride * u64::from(count),
            },
        })
    }
}

/// Shaders for what a ray hits, as numbers in the list of shaders.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Hit {
    /// Runs for the closest hit.
    pub closest: Option<usize>,
    /// Runs for every hit, and can refuse it.
    pub any: Option<usize>,
    /// Finds the hits in a box. Without it, the geometry must be triangles.
    pub shape: Option<usize>,
}

/// Which shaders run, as numbers in the list of shaders. The order of each list
/// is the order in the table.
#[derive(Clone, Copy, Debug, Default)]
pub struct RayGroups<'a> {
    /// Shaders that start rays. Each trace runs one of them.
    pub first: &'a [usize],
    /// Shaders for rays that hit nothing.
    pub miss: &'a [usize],
    /// Shaders for rays that hit something.
    pub hit: &'a [Hit],
    /// Shaders that others call.
    pub call: &'a [usize],
}

impl RayGroups<'_> {
    fn counts(&self) -> [u32; 4] {
        [
            self.first.len(),
            self.miss.len(),
            self.hit.len(),
            self.call.len(),
        ]
        .map(|count| count as u32)
    }

    /// The groups in the order of the table.
    fn list(
        &self,
        shaders: &[Stage<'_>],
    ) -> Result<Vec<vk::RayTracingShaderGroupCreateInfoKHR<'static>>> {
        type On = vk::ShaderStageFlags;
        type Kind = vk::RayTracingShaderGroupTypeKHR;
        let find = |at: usize, stage: On| match shaders.get(at) {
            Some(shader) if shader.stage == stage => Ok(at as u32),
            _ => Err(Error::Unsupported("shaders of a ray group")),
        };
        let maybe =
            |at: Option<usize>, stage| at.map_or(Ok(vk::SHADER_UNUSED_KHR), |at| find(at, stage));
        let empty = vk::RayTracingShaderGroupCreateInfoKHR::default()
            .general_shader(vk::SHADER_UNUSED_KHR)
            .closest_hit_shader(vk::SHADER_UNUSED_KHR)
            .any_hit_shader(vk::SHADER_UNUSED_KHR)
            .intersection_shader(vk::SHADER_UNUSED_KHR);
        let mut out = Vec::new();
        let general = |list: &[usize], stage, out: &mut Vec<_>| -> Result<()> {
            for &at in list {
                let group = empty.ty(Kind::GENERAL).general_shader(find(at, stage)?);
                out.push(group);
            }
            Ok(())
        };
        general(self.first, On::RAYGEN_KHR, &mut out)?;
        general(self.miss, On::MISS_KHR, &mut out)?;
        for hit in self.hit {
            let kind = match hit.shape {
                Some(_) => Kind::PROCEDURAL_HIT_GROUP,
                None => Kind::TRIANGLES_HIT_GROUP,
            };
            out.push(
                empty
                    .ty(kind)
                    .closest_hit_shader(maybe(hit.closest, On::CLOSEST_HIT_KHR)?)
                    .any_hit_shader(maybe(hit.any, On::ANY_HIT_KHR)?)
                    .intersection_shader(maybe(hit.shape, On::INTERSECTION_KHR)?),
            );
        }
        general(self.call, On::CALLABLE_KHR, &mut out)?;
        Ok(out)
    }
}

struct Inner {
    pipeline: Pipeline,
    buffer: Buffer,
    /// Address of the table, after the bytes that align it.
    start: u64,
    table: RayTable,
    limits: RayLimits,
}

/// Compiled shaders that trace rays, with their table. Needs a device with
/// `VK_KHR_ray_tracing_pipeline`.
pub struct RayPipeline(Rc<Inner>);

impl Object for RayPipeline {
    fn hold(&self) -> Held {
        Held(self.0.clone())
    }
}

impl RayPipeline {
    /// Compile the shaders and write their table. Rays may start others down to
    /// `depth`, where one means that only the first shader starts rays.
    ///
    /// # Safety
    /// The shaders must be valid SPIR-V for this device with an entry point
    /// named `main`, and must match each other, `layout` and their constants.
    /// They must not trace deeper than `depth`.
    pub unsafe fn new(
        layout: &PipelineLayout,
        shaders: &[Stage<'_>],
        groups: &RayGroups<'_>,
        depth: u32,
        cache: Option<&PipelineCache>,
    ) -> Result<Self> {
        let device = Device(layout.0.device.clone());
        let api = device.0.tracing.as_ref();
        let api = api.ok_or(Error::Unsupported("ray tracing pipelines"))?;
        if let Some(cache) = cache {
            same(&device.0, cache.device())?;
        }
        let limits = RayLimits::of(&device);
        if depth == 0 || depth > limits.depth {
            return Err(Error::Unsupported("depth of the rays"));
        }
        if groups.first.is_empty() {
            return Err(Error::Unsupported("shaders of a ray group"));
        }
        let list = groups.list(shaders)?;
        let table = RayTable::new(&limits, groups.counts())?;

        let cache = cache.map_or(vk::PipelineCache::null(), PipelineCache::raw);
        let create = |stages: &[vk::PipelineShaderStageCreateInfo<'_>]| {
            let info = vk::RayTracingPipelineCreateInfoKHR::default()
                .stages(stages)
                .groups(&list)
                .max_pipeline_ray_recursion_depth(depth)
                .layout(layout.0.raw);
            // On failure the returned handles are meaningless. Read none of them.
            let none = vk::DeferredOperationKHR::null();
            unsafe { api.create_ray_tracing_pipelines(none, cache, &[info], None) }
                .map_err(|(_, result)| result)
                .named("vkCreateRayTracingPipelinesKHR")
        };
        let raw = unsafe { with_stages(&device.0, shaders, create) }??[0];
        let point = vk::PipelineBindPoint::RAY_TRACING_KHR;
        let pipeline = Pipeline(Rc::new(PipelineInner::new(raw, point, layout)));

        let handle = limits.handle as usize;
        let handles = unsafe {
            let count = list.len() as u32;
            api.get_ray_tracing_shader_group_handles(raw, 0, count, list.len() * handle)
        }
        .named("vkGetRayTracingShaderGroupHandlesKHR")?;
        let align = u64::from(limits.base_alignment);
        let size = (table.size.checked_add(align - 1))
            .and_then(|size| usize::try_from(size).ok())
            .ok_or(Error::Unsupported("limits of the ray table"))?;
        let usage = vk::BufferUsageFlags::SHADER_BINDING_TABLE_KHR
            | vk::BufferUsageFlags::SHADER_DEVICE_ADDRESS;
        // This memory is coherent, so nothing has to be flushed.
        let buffer = Buffer::new(&device, size, usage, Place::Host)?;
        let address = buffer.address()?;
        let start = address.next_multiple_of(align);
        let mut bytes = vec![0; table.size as usize];
        let places = (0..4).flat_map(|part| (0..table.counts[part]).map(move |at| (part, at)));
        for ((part, at), own) in places.zip(handles.chunks_exact(handle)) {
            let to = table.record(part, at) as usize;
            bytes[to..to + handle].copy_from_slice(own);
        }
        // Nothing uses it yet.
        unsafe { buffer.write((start - address) as usize, &bytes) }?;
        Ok(Self(Rc::new(Inner {
            pipeline,
            buffer,
            start,
            table,
            limits,
        })))
    }

    /// For binding it.
    pub fn pipeline(&self) -> &Pipeline {
        &self.0.pipeline
    }

    /// Bytes of the table in memory.
    pub fn table_size(&self) -> usize {
        self.0.buffer.size()
    }

    /// Start `size` rays along each side, with one of the ray generation shaders.
    ///
    /// # Safety
    /// `commands` must be recording outside a render pass on the same device,
    /// with this pipeline and everything that its shaders read bound. This must
    /// live until the GPU finished. The table must have a record for every group
    /// that the rays can reach.
    pub unsafe fn trace(
        &self,
        commands: vk::CommandBuffer,
        first: u32,
        size: [u32; 3],
    ) -> Result<()> {
        let own = &self.0;
        let device = own.pipeline.device();
        let api = device.tracing.as_ref();
        let api = api.ok_or(Error::Unsupported("ray tracing pipelines"))?;
        if first >= own.table.counts[0] {
            return Err(Error::Unsupported("first shader of the rays"));
        }
        if !own.limits.allows(size) {
            return Err(Error::Unsupported("number of rays"));
        }
        let [start, miss, hit, call] = own.table.regions(own.start, first);
        let [x, y, z] = size;
        unsafe { api.cmd_trace_rays(commands, &start, &miss, &hit, &call, x, y, z) };
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const LIMITS: RayLimits = RayLimits {
        handle: 32,
        handle_alignment: 32,
        base_alignment: 64,
        stride: 4096,
        depth: 31,
        rays: 1 << 30,
        sides: [1 << 24, 1 << 24, 1 << 24],
    };

    #[test]
    fn records_follow_the_alignments() {
        for handle_alignment in [16, 32, 64] {
            for base_alignment in [64, 128, 256] {
                for counts in [[1, 1, 1, 0], [2, 3, 5, 1], [1, 0, 0, 0], [3, 0, 7, 2]] {
                    let limits = RayLimits {
                        handle_alignment,
                        base_alignment,
                        ..LIMITS
                    };
                    let table = RayTable::new(&limits, counts).unwrap();
                    assert_eq!(table.stride % u64::from(handle_alignment), 0);
                    assert!(table.stride >= 32);
                    // Any aligned start will do.
                    for start in [0, 7 * u64::from(base_alignment)] {
                        for first in 0..counts[0] {
                            let regions = table.regions(start, first);
                            assert_eq!(regions[0].size, regions[0].stride);
                            for (region, count) in regions.iter().zip(counts) {
                                let base = u64::from(base_alignment);
                                assert_eq!(region.device_address % base, 0);
                                let end = region.device_address + region.size;
                                assert!(end <= start + table.size);
                                assert_eq!(count == 0, region.size == 0);
                                if count == 0 {
                                    assert_eq!((region.stride, region.device_address), (0, 0));
                                }
                            }
                        }
                    }
                    // No two records share a byte.
                    let mut all: Vec<_> = (0..4)
                        .flat_map(|part| (0..counts[part]).map(move |at| (part, at)))
                        .map(|(part, at)| table.record(part, at))
                        .collect();
                    assert!(all.is_sorted());
                    all.push(table.size);
                    assert!(all.windows(2).all(|pair| pair[1] - pair[0] >= 32));
                }
            }
        }
    }

    #[test]
    fn impossible_tables_are_refused() {
        let refused = Err(Error::Unsupported("limits of the ray table"));
        let wrong = [
            RayLimits::default(),
            RayLimits {
                handle_alignment: 0,
                ..LIMITS
            },
            RayLimits {
                handle_alignment: 24,
                ..LIMITS
            },
            RayLimits {
                base_alignment: 16,
                ..LIMITS
            },
            RayLimits {
                stride: 16,
                ..LIMITS
            },
            RayLimits {
                handle: u32::MAX,
                stride: u32::MAX,
                ..LIMITS
            },
        ];
        for limits in wrong {
            assert_eq!(RayTable::new(&limits, [1, 1, 1, 0]), refused, "{limits:?}");
        }
        // The largest counts still fit in 64 bits.
        let table = RayTable::new(&LIMITS, [u32::MAX; 4]).unwrap();
        assert_eq!(table.size, u64::from(u32::MAX) * (64 + 3 * 32) + 64);
    }

    #[test]
    fn traces_have_limits() {
        assert!(LIMITS.allows([3840, 2160, 1]));
        assert!(LIMITS.allows([0, 1, 1]));
        assert!(!LIMITS.allows([(1 << 24) + 1, 1, 1]));
        assert!(!LIMITS.allows([1 << 16, 1 << 15, 1]));
        assert!(!LIMITS.allows([u32::MAX; 3]));
        assert!(!RayLimits::default().allows([1, 1, 1]));
    }
}
