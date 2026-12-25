// Copyright (C) 2026 Mihawk-99
// SPDX-License-Identifier: GPL-3.0-or-later
//! Buffers, images and descriptors, against the simulated driver.
use mock_driver::{Plan, lookup, report, reset, resume};
use ps5_vulkan::{
    AccelerationStructure, Binding, Block, Buffer, Counters, DescriptorLayout, DescriptorSet,
    DescriptorSets, Device, Error, Hit, Image, ImageInfo, ImagePart, Instance, Object, Output,
    Pipeline, PipelineCache, PipelineLayout, Place, RayGroups, RayLimits, RayPipeline, Role,
    Sampler, Slot, Stage, level_extent, vk,
};

const TEXTURE: ImageInfo = ImageInfo {
    format: vk::Format::R8G8B8A8_UNORM,
    extent: vk::Extent2D {
        width: 8,
        height: 4,
    },
    levels: 4,
    samples: vk::SampleCountFlags::TYPE_1,
    usage: vk::ImageUsageFlags::SAMPLED,
    aspect: vk::ImageAspectFlags::COLOR,
};

const SLOTS: [Slot; 2] = [
    Slot::new(
        0,
        vk::DescriptorType::UNIFORM_BUFFER,
        vk::ShaderStageFlags::VERTEX,
    ),
    Slot::new(
        1,
        vk::DescriptorType::COMBINED_IMAGE_SAMPLER,
        vk::ShaderStageFlags::FRAGMENT,
    ),
];

fn device(plan: Plan) -> Result<(Instance, Device), Error> {
    reset(plan);
    let instance = unsafe { Instance::new(lookup, c"test", Output::Headless) }?;
    let device = Device::new(&instance.physical_device()?)?;
    Ok((instance, device))
}

/// Fill a cache, take its data, and start another one with it.
fn cache(plan: Plan) -> Result<Vec<u8>, Error> {
    let (instance, device) = device(plan)?;
    let first = PipelineCache::new(&device)?;
    let layout = PipelineLayout::new(&device, &[], &[])?;
    let shaders = [Stage::new(vk::ShaderStageFlags::VERTEX, &[0x0723_0203])];
    let info = vk::GraphicsPipelineCreateInfo::default();
    let pipeline = unsafe { Pipeline::cached(&layout, &shaders, info, Some(&first)) }?;
    let data = first.data()?;
    // A pipeline does not need its cache any more.
    drop(first);
    drop(pipeline);
    let gpu = instance.physical_device()?;
    assert!(PipelineCache::fits(&gpu, &data));
    // Another size, version, vendor, device or driver.
    for at in [0, 4, 8, 12, 16, 31] {
        let mut other = data.clone();
        other[at] ^= 0x40;
        assert!(!PipelineCache::fits(&gpu, &other), "byte {at}");
        let refused = unsafe { PipelineCache::load(&device, &other) };
        assert!(matches!(refused, Err(Error::Unsupported(_))));
    }
    for length in [0, 3, 4, 16, 31] {
        assert!(!PipelineCache::fits(&gpu, &data[..length]));
    }
    unsafe { PipelineCache::load(&device, &data) }?;
    Ok(data)
}

#[test]
fn a_cache_moves_to_another_run() {
    assert_eq!(cache(Plan::default()).unwrap().len(), 33);
    clean();
    let done = report();
    for (at, name) in done.calls.iter().enumerate() {
        let plan = Plan {
            fail: Some((at, vk::Result::ERROR_OUT_OF_HOST_MEMORY)),
            ..Plan::default()
        };
        assert!(cache(plan).is_err(), "call {at} {name}");
        clean();
    }
}

#[test]
fn memory_is_counted() {
    let (instance, device) = device(Plan::default()).unwrap();
    let nothing = device.memory();
    assert_eq!((nothing.bytes, nothing.allocations), (0, 0));
    let usage = vk::BufferUsageFlags::UNIFORM_BUFFER;
    let small = Buffer::with(&device, &[1; 64], usage).unwrap();
    let one = device.memory();
    assert!(one.bytes >= 64 && one.allocations == 1);
    let image = Image::new(&device, &TEXTURE).unwrap();
    let both = device.memory();
    assert!(both.bytes > one.bytes && both.allocations == 2);
    assert_eq!(both.peak, both.bytes);
    drop(image);
    let left = device.memory();
    assert_eq!((left.bytes, left.allocations), (one.bytes, 1));
    assert_eq!(left.peak, both.bytes);
    drop(small);
    assert_eq!(device.memory().bytes, 0);
    assert!(device.close() && instance.close());
}

/// Everything that a textured pipeline needs, in the wrong order of release.
fn scene(device: &Device) -> Result<(DescriptorSet, Pipeline), Error> {
    let uniform = Buffer::with(device, &[1; 64], vk::BufferUsageFlags::UNIFORM_BUFFER)?;
    let image = Image::new(device, &TEXTURE)?;
    let sampler = unsafe { Sampler::new(device, &vk::SamplerCreateInfo::default()) }?;
    let layout = DescriptorLayout::new(device, &SLOTS)?;
    let set = [
        Binding::Uniform(&uniform),
        Binding::Texture(&image, &sampler),
    ];
    let set = DescriptorSet::new(&layout, &set)?;
    let layout = PipelineLayout::new(device, &[&layout], &[])?;
    let shaders = [
        Stage::new(vk::ShaderStageFlags::VERTEX, &[1]),
        Stage {
            constants: &[7, 8],
            ..Stage::new(vk::ShaderStageFlags::FRAGMENT, &[2])
        },
    ];
    let info = vk::GraphicsPipelineCreateInfo::default();
    let pipeline = unsafe { Pipeline::graphics(&layout, &shaders, info) }?;
    unsafe { device.run(0, |_, _| ()) }?;
    Ok((set, pipeline))
}

/// A device that traces rays.
fn tracing_device(plan: Plan) -> Result<(Instance, Device), Error> {
    reset(plan);
    let instance = unsafe { Instance::new(lookup, c"test", Output::Headless) }?;
    let mut features = vk::PhysicalDeviceFeatures2::default();
    let names = [
        ps5_vulkan::ash::khr::deferred_host_operations::NAME,
        ps5_vulkan::ash::khr::acceleration_structure::NAME,
    ];
    let gpu = instance.physical_device()?;
    let device = Device::with_features(&gpu, &names, &mut features)?;
    Ok((instance, device))
}

/// A compute pipeline that reads one resource of every other kind.
fn compute(device: &Device) -> Result<(DescriptorSet, Pipeline), Error> {
    let triangles = vk::AccelerationStructureGeometryKHR::default();
    let bottom = unsafe { AccelerationStructure::build(device, 0, triangles, 1, &[]) }?;
    assert!(bottom.address()? != 0 && bottom.size() > 0);
    let instances = triangles.geometry_type(vk::GeometryTypeKHR::INSTANCES);
    let top = unsafe { AccelerationStructure::build(device, 0, instances, 1, &[&bottom]) }?;
    let storage = Buffer::with(device, &[1; 64], vk::BufferUsageFlags::STORAGE_BUFFER)?;
    let image = Image::array(device, &TEXTURE, 3)?;
    let sampler = unsafe { Sampler::new(device, &vk::SamplerCreateInfo::default()) }?;
    let stage = vk::ShaderStageFlags::COMPUTE;
    let several = |binding, kind| Slot {
        count: 2,
        ..Slot::new(binding, kind, stage)
    };
    let layout = DescriptorLayout::new(
        device,
        &[
            Slot::new(0, vk::DescriptorType::STORAGE_BUFFER, stage),
            Slot::new(1, vk::DescriptorType::SAMPLED_IMAGE, stage),
            several(2, vk::DescriptorType::SAMPLER),
            several(3, vk::DescriptorType::COMBINED_IMAGE_SAMPLER),
            Slot::new(4, vk::DescriptorType::ACCELERATION_STRUCTURE_KHR, stage),
        ],
    )?;
    let set = [
        Binding::Storage(&storage),
        Binding::Image(&image),
        Binding::Samplers(&[&sampler, &sampler]),
        Binding::Textures(&[(&image, &sampler), (&image, &sampler)]),
        Binding::Scene(&top),
    ];
    let set = DescriptorSet::new(&layout, &set)?;
    let layout = PipelineLayout::new(device, &[&layout], &[])?;
    let shader = Stage {
        constants: &[7],
        ..Stage::new(stage, &[1])
    };
    let pipeline = unsafe { Pipeline::compute(&layout, &shader) }?;
    let point = vk::PipelineBindPoint::COMPUTE;
    // Work outside of a frame, which ends before `run` returns.
    unsafe {
        device.run(0, |api, commands| {
            api.cmd_bind_pipeline(commands, point, pipeline.raw());
        })
    }?;
    Ok((set, pipeline))
}

/// An image that compute shaders write, then others read as a texture.
const CANVAS: ImageInfo = ImageInfo {
    levels: 1,
    usage: vk::ImageUsageFlags::from_raw(
        vk::ImageUsageFlags::STORAGE.as_raw() | vk::ImageUsageFlags::SAMPLED.as_raw(),
    ),
    ..TEXTURE
};

fn storage_layout(device: &Device) -> Result<DescriptorLayout, Error> {
    let kind = vk::DescriptorType::STORAGE_IMAGE;
    DescriptorLayout::new(device, &[Slot::new(0, kind, vk::ShaderStageFlags::COMPUTE)])
}

fn painting(device: &Device) -> Result<(DescriptorSet, Pipeline), Error> {
    let image = Image::new(device, &CANVAS)?;
    let layout = storage_layout(device)?;
    let set = DescriptorSet::new(&layout, &[Binding::StorageImage(&image)])?;
    let layout = PipelineLayout::new(device, &[&layout], &[])?;
    let shader = Stage::new(vk::ShaderStageFlags::COMPUTE, &[1]);
    let pipeline = unsafe { Pipeline::compute(&layout, &shader) }?;
    unsafe {
        device.run(0, |api, commands| {
            image.change(api, commands, Role::NEW, Role::COMPUTE_STORAGE);
            image.change(api, commands, Role::COMPUTE_STORAGE, Role::FRAGMENT_TEXTURE);
        })
    }?;
    Ok((set, pipeline))
}

fn clean() {
    let r = report();
    assert!(r.live.is_empty(), "{:?}", r.live);
    assert!(r.problems.is_empty(), "{:?}", r.problems);
}

#[test]
fn sets_and_pipelines_keep_what_they_use() {
    let (tracer, tracing) = tracing_device(Plan::default()).unwrap();
    let kept = compute(&tracing).unwrap();
    let live = report().live;
    let count = |kind| live.iter().filter(|k| **k == kind).count();
    assert_eq!(count("AccelerationStructureKHR"), 2);
    drop((tracer, tracing, kept));
    clean();
    let (instance, device) = self::device(Plan::default()).unwrap();
    let (set, pipeline) = scene(&device).unwrap();
    let live = report().live;
    for kind in ["Buffer", "Image", "ImageView", "Sampler", "PipelineLayout"] {
        assert!(live.contains(&kind), "{kind} was released");
    }
    drop((instance, device, pipeline, set));
    clean();
}

/// Fail each call in turn. Nothing may leak or be released twice.
#[test]
fn every_failure_releases_everything() {
    fail_each(device, scene);
    fail_each(tracing_device, compute);
    fail_each(device, painting);
    fail_each(device, parts);
}

fn fail_each(
    open: impl Fn(Plan) -> Result<(Instance, Device), Error>,
    make: impl Fn(&Device) -> Result<(DescriptorSet, Pipeline), Error>,
) {
    let run = |plan| {
        let (instance, device) = open(plan)?;
        let result = make(&device).map(|_| ());
        drop(device);
        // Waiting for a lost GPU keeps the objects on purpose.
        Ok::<_, Error>((instance.retained(), result))
    };
    assert_eq!(run(Plan::default()), Ok((false, Ok(()))));
    let calls = report().calls;
    assert!(calls.len() > 20);
    for (i, name) in calls.iter().enumerate() {
        let result = run(Plan {
            fail: Some((i, vk::Result::ERROR_OUT_OF_DEVICE_MEMORY)),
            ..Default::default()
        });
        match result {
            Ok((retained, result)) => {
                assert!(result.is_err(), "{name} was ignored");
                assert_eq!(retained, *name == "vkWaitForFences", "{name}");
                if retained {
                    assert_eq!(report().destroyed_after_failure, 0);
                    assert!(report().problems.is_empty());
                    continue;
                }
            }
            Err(error) => assert!(matches!(error, Error::Vulkan { .. }), "{error}"),
        }
        clean();
    }
}

/// Three levels of the second layer. The first two are for shaders.
fn parts(device: &Device) -> Result<(DescriptorSet, Pipeline), Error> {
    let info = ImageInfo {
        levels: 3,
        ..CANVAS
    };
    let image = Image::array(device, &info, 4)?;
    let parts = [0, 1, 2].map(|level| ImagePart::new(&image, level, 1));
    let [first, second, third] = parts;
    let (first, second, third) = (first?, second?, third?);
    // The parts keep it.
    drop(image);
    let sampler = unsafe { Sampler::new(device, &vk::SamplerCreateInfo::default()) }?;
    let stage = vk::ShaderStageFlags::COMPUTE;
    let slots = [
        Slot::new(0, vk::DescriptorType::COMBINED_IMAGE_SAMPLER, stage),
        Slot::new(1, vk::DescriptorType::STORAGE_IMAGE, stage),
    ];
    let layout = DescriptorLayout::new(device, &slots)?;
    let set = [
        Binding::TexturePart(&first, &sampler),
        Binding::StoragePart(&second),
    ];
    let set = DescriptorSet::new(&layout, &set)?;
    let layout = PipelineLayout::new(device, &[&layout], &[])?;
    let pipeline = unsafe { Pipeline::compute(&layout, &Stage::new(stage, &[1])) }?;
    unsafe {
        device.run(0, |api, commands| {
            third.change(api, commands, Role::NEW, Role::COMPUTE_STORAGE);
        })
    }?;
    Ok((set, pipeline))
}

#[test]
fn image_parts_are_checked() {
    let (instance, device) = device(Plan::default()).unwrap();
    let info = ImageInfo {
        levels: 3,
        ..CANVAS
    };
    let image = Image::array(&device, &info, 4).unwrap();
    let whole = image.range();
    let refused = |what| Some(Error::Unsupported(what));
    let before = report().calls.len();
    for (levels, layers) in [
        ((3, 1), (0, 1)),
        ((0, 4), (0, 1)),
        ((0, 0), (0, 1)),
        ((u32::MAX, 2), (0, 1)),
        ((0, vk::REMAINING_MIP_LEVELS), (0, 1)),
        ((0, 1), (4, 1)),
        ((0, 1), (1, 4)),
        ((0, 1), (0, 0)),
    ] {
        let range = vk::ImageSubresourceRange {
            base_mip_level: levels.0,
            level_count: levels.1,
            base_array_layer: layers.0,
            layer_count: layers.1,
            ..whole
        };
        let result = ImagePart::with(&image, range).err();
        assert_eq!(result, refused("image range"));
    }
    for aspect_mask in [vk::ImageAspectFlags::empty(), vk::ImageAspectFlags::DEPTH] {
        let range = vk::ImageSubresourceRange {
            aspect_mask,
            ..whole
        };
        let result = ImagePart::with(&image, range).err();
        assert_eq!(result, refused("image aspect"));
    }
    // None of them reached the driver.
    assert_eq!(report().calls.len(), before);
    let all = ImagePart::with(&image, whole).unwrap();
    let last = ImagePart::new(&image, 2, 3).unwrap();
    let size = |e: vk::Extent2D| (e.width, e.height);
    assert_eq!((size(all.extent()), size(last.extent())), ((8, 4), (2, 1)));
    let odd = vk::Extent2D {
        width: 257,
        height: 3,
    };
    let sizes = [0, 1, 2, 40].map(|level| size(level_extent(odd, level)));
    assert_eq!(sizes, [(257, 3), (128, 1), (64, 1), (1, 1)]);
    let layout = storage_layout(&device).unwrap();
    let result = DescriptorSet::new(&layout, &[Binding::StoragePart(&all)]).err();
    assert_eq!(result, refused("storage image levels"));
    let set = DescriptorSet::new(&layout, &[Binding::StoragePart(&last)]).unwrap();
    // The set keeps its part, which keeps the image.
    drop((image, all, last));
    assert!(report().live.contains(&"Image"));
    drop((set, layout, device, instance));
    clean();
}

#[test]
fn storage_images_are_checked() {
    let (instance, device) = device(Plan::default()).unwrap();
    // The set alone keeps the image and its view.
    let kept = painting(&device).unwrap();
    for kind in ["Image", "ImageView"] {
        assert!(report().live.contains(&kind), "{kind} was released");
    }
    let refused = |what| Some(Error::Unsupported(what));
    let srgb = ImageInfo {
        format: vk::Format::R8G8B8A8_SRGB,
        ..CANVAS
    };
    let before = report().calls.len();
    let result = Image::new(&device, &srgb).err();
    assert_eq!(result, refused("storage image format"));
    let several = ImageInfo {
        samples: vk::SampleCountFlags::TYPE_4,
        ..CANVAS
    };
    let result = Image::new(&device, &several).err();
    assert_eq!(result, refused("storage image samples"));
    // Neither reached the driver.
    assert_eq!(report().calls.len(), before);
    // The same format works without storage.
    let usage = vk::ImageUsageFlags::SAMPLED;
    drop(Image::new(&device, &ImageInfo { usage, ..srgb }).unwrap());

    let layout = storage_layout(&device).unwrap();
    let texture = Image::new(&device, &TEXTURE).unwrap();
    let result = DescriptorSet::new(&layout, &[Binding::StorageImage(&texture)]).err();
    assert_eq!(result, refused("image usage"));
    let deep = ImageInfo {
        levels: 2,
        ..CANVAS
    };
    let deep = Image::new(&device, &deep).unwrap();
    let result = DescriptorSet::new(&layout, &[Binding::StorageImage(&deep)]).err();
    assert_eq!(result, refused("storage image levels"));
    let result = DescriptorSet::new(&layout, &[Binding::Image(&deep)]).err();
    assert_eq!(result, refused("descriptor kinds"));
    let other = Device::new(&instance.physical_device().unwrap()).unwrap();
    let foreign = Image::new(&other, &CANVAS).unwrap();
    let result = DescriptorSet::new(&layout, &[Binding::StorageImage(&foreign)]).err();
    assert_eq!(result, refused("objects of different devices"));
    drop((
        kept, layout, texture, deep, foreign, other, device, instance,
    ));
    clean();
}

#[test]
fn unfinished_upload_keeps_everything() {
    let (instance, device) = device(Plan {
        hang: true,
        ..Default::default()
    })
    .unwrap();
    let staging = Buffer::with(&device, &[0; 4], vk::BufferUsageFlags::TRANSFER_SRC).unwrap();
    let result = unsafe { device.run(0, |_, _| ()) };
    assert_eq!(result, Err(Error::Timeout("vkWaitForFences")));
    assert!(instance.retained());
    let before = report().live;
    resume();
    drop((staging, device, instance));
    let r = report();
    assert_eq!(r.live, before);
    assert!(r.problems.is_empty(), "{:?}", r.problems);
}

#[test]
fn invalid_arguments_are_refused() {
    let (instance, device) = device(Plan::default()).unwrap();
    let usage = vk::BufferUsageFlags::UNIFORM_BUFFER;
    let refused = |what| Some(Error::Unsupported(what));
    assert_eq!(
        Buffer::new(&device, 0, usage, Place::Host).err(),
        refused("empty buffer")
    );
    let host = Buffer::new(&device, 8, usage, Place::Host).unwrap();
    let local = Buffer::new(&device, 8, usage, Place::Device).unwrap();
    unsafe {
        assert_eq!(host.write(4, &[0; 4]), Ok(()));
        for result in [
            host.write(5, &[0; 4]),
            host.write(usize::MAX, &[0; 4]),
            local.write(0, &[0; 4]),
        ] {
            assert_eq!(result.err(), refused("buffer write"));
        }
        let mut read = [9; 4];
        assert_eq!(host.write(4, &[1, 2, 3, 4]), Ok(()));
        assert_eq!(host.read(4, &mut read), Ok(()));
        assert_eq!(read, [1, 2, 3, 4]);
        for result in [
            host.read(5, &mut read),
            host.read(usize::MAX, &mut read),
            local.read(0, &mut read),
        ] {
            assert_eq!(result.err(), refused("buffer read"));
        }
        assert_eq!(read, [1, 2, 3, 4]);
    }
    let mut info = TEXTURE;
    info.levels = 5;
    assert_eq!(Image::new(&device, &info).err(), refused("image levels"));
    info.levels = 0;
    assert_eq!(Image::new(&device, &info).err(), refused("empty image"));
    info.levels = 1;
    assert_eq!(Image::cube(&device, &info).err(), refused("cube size"));
    info.extent.height = info.extent.width;
    let cube = Image::cube(&device, &info).unwrap();
    assert_eq!(cube.range().layer_count, 6);
    assert_eq!(
        Image::array(&device, &info, 0).err(),
        refused("empty image")
    );
    let twice = [SLOTS[0], SLOTS[0]];
    let none = [Slot {
        count: 0,
        ..SLOTS[0]
    }];
    for slots in [&[][..], &twice, &none] {
        let result = DescriptorLayout::new(&device, slots);
        assert_eq!(result.err(), refused("descriptor slots"));
    }
    let layout = DescriptorLayout::new(&device, &SLOTS[..1]).unwrap();
    // Only devices that asked for it know the address of a buffer.
    let address = usage | vk::BufferUsageFlags::SHADER_DEVICE_ADDRESS;
    let result = Buffer::new(&device, 8, address, Place::Host);
    assert_eq!(result.err(), refused("buffer address"));
    assert_eq!(host.address(), Err(Error::Unsupported("buffer address")));
    let geometry = vk::AccelerationStructureGeometryKHR::default();
    let result = unsafe { AccelerationStructure::build(&device, 0, geometry, 1, &[]) };
    assert_eq!(result.err(), refused("acceleration structures"));
    for wrong in [&[][..], &[Binding::Storage(&host)]] {
        let result = DescriptorSet::new(&layout, wrong);
        assert_eq!(result.err(), refused("descriptor kinds"));
    }
    let gpu = instance.physical_device().unwrap();
    let other = Device::new(&gpu).unwrap();
    let foreign = Buffer::new(&other, 8, usage, Place::Host).unwrap();
    assert_eq!(
        DescriptorSet::new(&layout, &[Binding::Uniform(&foreign)]).err(),
        refused("objects of different devices")
    );
    let absent = c"VK_EXT_absent";
    let mut none = vk::PhysicalDeviceFeatures2::default();
    assert_eq!(
        Device::with_features(&gpu, &[absent], &mut none).err(),
        Some(Error::MissingExtension(absent))
    );
    drop((
        cube, host, local, layout, foreign, other, device, gpu, instance,
    ));
    clean();
}

/// Buffers may share one memory, but not the same bytes of it.
#[test]
fn shared_memory_is_checked() {
    let (instance, device) = device(Plan::default()).unwrap();
    let api = device.raw();
    let info = vk::BufferCreateInfo::default()
        .size(300)
        .usage(vk::BufferUsageFlags::STORAGE_BUFFER);
    let buffers = [(); 4].map(|_| unsafe { api.create_buffer(&info, None) }.unwrap());
    let mut own = vk::MemoryDedicatedRequirements::default().prefers_dedicated_allocation(true);
    let mut needs = vk::MemoryRequirements2::default().push_next(&mut own);
    let info = vk::BufferMemoryRequirementsInfo2::default().buffer(buffers[0]);
    unsafe { api.get_buffer_memory_requirements2(&info, &mut needs) };
    let (size, alignment) = (
        needs.memory_requirements.size,
        needs.memory_requirements.alignment,
    );
    assert_eq!((size, alignment), (512, 256));
    assert_eq!(own.prefers_dedicated_allocation, vk::FALSE);
    let info = vk::MemoryAllocateInfo::default().allocation_size(size * 2);
    let memory = unsafe { api.allocate_memory(&info, None) }.unwrap();
    let bind = |at: usize, offset| {
        unsafe { api.bind_buffer_memory(buffers[at], memory, offset) }.unwrap();
        report().problems
    };
    assert!(bind(0, 0).is_empty() && bind(1, size).is_empty());
    assert_eq!(bind(2, 256), ["two objects share memory"]);
    // The place is free again after its buffer is gone.
    unsafe { api.destroy_buffer(buffers[1], None) };
    unsafe { api.destroy_buffer(buffers[2], None) };
    let last = bind(3, size + 100);
    assert_eq!(
        last[1..],
        [
            "offset 612 is not aligned",
            "bound past the end of the memory"
        ]
    );
    unsafe {
        api.destroy_buffer(buffers[0], None);
        api.destroy_buffer(buffers[3], None);
        api.free_memory(memory, None);
    }
    drop(device);
    drop(instance);
    assert!(report().live.is_empty());
}

fn blocks(device: &Device) -> Result<(), Error> {
    let usage = vk::BufferUsageFlags::STORAGE_BUFFER;
    let block = Block::new(device, 2048, !0, Place::Device)?;
    let mut seen = 0;
    let first = unsafe {
        Buffer::placed(device, 300, usage, Place::Device, &mut |needs| {
            seen = needs.size;
            Ok(Some((block.clone(), 0)))
        })
    }?;
    assert_eq!(seen, 512);
    let spot = Some((block.clone(), 512));
    let image = unsafe { Image::placed(device, &TEXTURE, &mut |_| Ok(spot.clone())) }?;
    // Its own memory, when nothing else is found.
    let alone = unsafe { Buffer::placed(device, 300, usage, Place::Device, &mut |_| Ok(None)) }?;
    assert_eq!(device.memory().allocations, 2);
    // Outside, not aligned, and in memory that the CPU cannot write.
    for (offset, place) in [
        (2048, Place::Device),
        (u64::MAX, Place::Device),
        (1100, Place::Device),
        (1024, Place::Host),
    ] {
        let mut find = |_: &_| Ok(Some((block.clone(), offset)));
        let wrong = unsafe { Buffer::placed(device, 300, usage, place, &mut find) };
        match wrong.err() {
            Some(Error::Unsupported(_)) => {}
            // The failure that this run is about.
            Some(error) => return Err(error),
            None => panic!("{offset} was accepted"),
        }
    }
    // What is in the block keeps it.
    drop((block, spot, alone));
    assert_eq!(device.memory().bytes, 2048);
    drop(first);
    assert_eq!(device.memory().allocations, 1);
    drop(image);
    assert_eq!(device.memory().allocations, 0);
    // Memory for the CPU is mapped once, for all of it.
    let block = Block::new(device, 1024, !0, Place::Host)?;
    let one = |offset| unsafe {
        let mut find = |_: &_| Ok(Some((block.clone(), offset)));
        Buffer::placed(device, 100, usage, Place::Host, &mut find)
    };
    let (left, right) = (one(0)?, one(256)?);
    unsafe {
        left.write(0, &[1; 100])?;
        right.write(0, &[2; 100])?;
        assert!(left.write(1, &[1; 100]).is_err());
        let mut found = [0; 100];
        left.read(0, &mut found)?;
        assert_eq!(found, [1; 100]);
    }
    Ok(())
}

#[test]
fn objects_share_a_block() {
    let (instance, device) = device(Plan::default()).unwrap();
    let start = report().calls.len();
    blocks(&device).unwrap();
    let calls = report().calls.len();
    assert!(Block::new(&device, 0, !0, Place::Device).is_err());
    assert!(Block::new(&device, 64, 0, Place::Device).is_err());
    drop((device, instance));
    let end = report();
    assert!(end.problems.is_empty(), "{:?}", end.problems);
    assert!(end.live.is_empty(), "{:?}", end.live);
    // Any call may fail, and leaves nothing behind.
    for at in start..calls {
        let plan = Plan {
            fail: Some((at, vk::Result::ERROR_OUT_OF_DEVICE_MEMORY)),
            ..Plan::default()
        };
        let (instance, device) = self::device(plan).unwrap();
        assert!(blocks(&device).is_err());
        assert_eq!(device.memory().allocations, 0);
        drop((device, instance));
        let end = report();
        assert!(end.problems.is_empty() && end.live.is_empty(), "{at}");
    }
}

#[test]
fn many_sets_share_a_pool() {
    let (instance, device) = device(Plan::default()).unwrap();
    let usage = vk::BufferUsageFlags::UNIFORM_BUFFER;
    let one = Buffer::with(&device, &[1; 256], usage).unwrap();
    let two = Buffer::with(&device, &[2; 256], usage).unwrap();
    let stage = vk::ShaderStageFlags::VERTEX;
    let slot = Slot::new(0, vk::DescriptorType::UNIFORM_BUFFER, stage);
    let layout = DescriptorLayout::new(&device, &[slot]).unwrap();
    let part = |at: usize| [Binding::UniformPart(&one, at as u64 * 64, 64)];
    let mut sets = DescriptorSets::new(&layout, 4, part).unwrap();
    let calls = |name| report().calls.iter().filter(|call| **call == name).count();
    assert_eq!(calls("vkCreateDescriptorPool"), 1);
    let mut handles = sets.raw().to_vec();
    handles.dedup();
    assert_eq!(handles.len(), 4);

    // Commands can use each of them.
    let whole = PipelineLayout::new(&device, &[&layout], &[]).unwrap();
    let point = vk::PipelineBindPoint::GRAPHICS;
    unsafe {
        device.run(0, |api, commands| {
            for set in sets.raw() {
                api.cmd_bind_descriptor_sets(commands, point, whole.raw(), 0, &[*set], &[]);
            }
        })
    }
    .unwrap();
    drop(whole);
    assert!(report().problems.is_empty(), "{:?}", report().problems);

    // Whoever holds the sets may be a frame on the GPU.
    let held = sets.hold();
    let refused = |what| Err(Error::Unsupported(what));
    assert_eq!(
        sets.update(0, &[Binding::Uniform(&two)]),
        refused("sets in use")
    );
    drop(held);
    for at in 0..4 {
        sets.update(at, &[Binding::Uniform(&two)]).unwrap();
    }
    assert_eq!(
        sets.update(4, &[Binding::Uniform(&two)]),
        refused("number of the set")
    );
    let buffers = || {
        report()
            .live
            .iter()
            .filter(|kind| **kind == "Buffer")
            .count()
    };
    // Nothing uses the first buffer anymore, and the sets keep the second one.
    let before = buffers();
    drop(one);
    assert_eq!(buffers(), before - 1);
    let before = buffers();
    drop(two);
    assert_eq!(buffers(), before);
    drop((sets, layout, device, instance));
    clean();
}

#[test]
fn parts_of_uniform_buffers_are_checked() {
    let (instance, device) = device(Plan::default()).unwrap();
    let usage = vk::BufferUsageFlags::UNIFORM_BUFFER;
    let buffer = Buffer::with(&device, &[1; 256], usage).unwrap();
    let stage = vk::ShaderStageFlags::VERTEX;
    let layout = |kind| DescriptorLayout::new(&device, &[Slot::new(0, kind, stage)]).unwrap();
    let still = layout(vk::DescriptorType::UNIFORM_BUFFER);
    let moved = layout(vk::DescriptorType::UNIFORM_BUFFER_DYNAMIC);
    let refused = |what| Some(Error::Unsupported(what));
    for (offset, size, why) in [
        (0, 0, "part of a buffer"),
        (0, 257, "part of a buffer"),
        (192, 65, "part of a buffer"),
        (u64::MAX, 2, "part of a buffer"),
        (32, 64, "offset of a uniform buffer"),
    ] {
        let part = Binding::UniformPart(&buffer, offset, size);
        assert_eq!(DescriptorSet::new(&still, &[part]).err(), refused(why));
    }
    let whole = Binding::UniformMoved(&buffer, 64);
    let result = DescriptorSet::new(&still, &[whole]).err();
    assert_eq!(result, refused("descriptor kinds"));
    drop(DescriptorSet::new(&moved, &[whole]).unwrap());
    let result = DescriptorSets::new(&still, 0, |_| [Binding::Uniform(&buffer)]).err();
    assert_eq!(result, refused("no descriptor sets"));
    // Push descriptors have no sets.
    let slot = Slot::new(0, vk::DescriptorType::UNIFORM_BUFFER, stage);
    let flags = vk::DescriptorSetLayoutCreateFlags::PUSH_DESCRIPTOR_KHR;
    let pushed = unsafe { DescriptorLayout::with_flags(&device, &[slot], flags) }.unwrap();
    let result = DescriptorSet::new(&pushed, &[Binding::Uniform(&buffer)]).err();
    assert_eq!(result, refused("sets of a layout with flags"));
    let mut more = vk::PhysicalDevicePushDescriptorPropertiesKHR::default();
    let mut all = vk::PhysicalDeviceProperties2::default().push_next(&mut more);
    device.more_properties(&mut all);
    // The rest of the structure is not touched.
    assert_eq!(
        all.properties.limits.min_uniform_buffer_offset_alignment,
        64
    );
    assert_eq!(more.max_push_descriptors, 0);
    drop((buffer, still, moved, pushed, device, instance));
    clean();
}

#[test]
fn counters_count_once_per_run() {
    let (instance, device) = device(Plan::default()).unwrap();
    type What = vk::QueryPipelineStatisticFlags;
    let what = What::CLIPPING_INVOCATIONS | What::FRAGMENT_SHADER_INVOCATIONS;
    let none = unsafe { Counters::new(&device, What::empty()) };
    assert_eq!(none.err(), Some(Error::Unsupported("counters")));
    let counters = unsafe { Counters::new(&device, what) }.unwrap();
    let early = unsafe { counters.read() };
    assert!(matches!(early, Err(Error::Vulkan { .. })), "{early:?}");
    for _ in 0..2 {
        let run = |api: &_, commands| unsafe {
            counters.begin(api, commands);
            counters.end(api, commands);
        };
        unsafe { device.run(0, run) }.unwrap();
        assert_eq!(unsafe { counters.read() }.unwrap(), [1000, 1001]);
    }
    // Whoever uses them keeps them.
    let held = counters.hold();
    drop(counters);
    assert!(report().live.contains(&"QueryPool"));
    drop((held, device, instance));
    clean();
}

/// A device with ray tracing pipelines.
fn pipeline_device(plan: Plan) -> Result<(Instance, Device), Error> {
    use ps5_vulkan::ash::khr;
    reset(plan);
    let instance = unsafe { Instance::new(lookup, c"test", Output::Headless) }?;
    let mut newer = vk::PhysicalDeviceVulkan12Features::default().buffer_device_address(true);
    let mut features = vk::PhysicalDeviceFeatures2::default().push_next(&mut newer);
    let names = [
        khr::deferred_host_operations::NAME,
        khr::acceleration_structure::NAME,
        khr::ray_tracing_pipeline::NAME,
    ];
    let device = Device::with_features(&instance.physical_device()?, &names, &mut features)?;
    Ok((instance, device))
}

const RAYS: [vk::ShaderStageFlags; 6] = [
    vk::ShaderStageFlags::RAYGEN_KHR,
    vk::ShaderStageFlags::MISS_KHR,
    vk::ShaderStageFlags::CLOSEST_HIT_KHR,
    vk::ShaderStageFlags::ANY_HIT_KHR,
    vk::ShaderStageFlags::INTERSECTION_KHR,
    vk::ShaderStageFlags::CALLABLE_KHR,
];
const ONE_HIT: Hit = Hit {
    closest: Some(2),
    any: None,
    shape: None,
};
const SIMPLE: RayGroups<'_> = RayGroups {
    first: &[0],
    miss: &[1],
    hit: &[ONE_HIT],
    call: &[],
};

fn rays(device: &Device, groups: &RayGroups<'_>, depth: u32) -> Result<RayPipeline, Error> {
    let layout = PipelineLayout::new(device, &[], &[])?;
    let shaders = RAYS.map(|stage| Stage::new(stage, &[0]));
    unsafe { RayPipeline::new(&layout, &shaders, groups, depth, None) }
}

#[test]
fn rays_have_a_pipeline_and_a_table() {
    let (instance, device) = pipeline_device(Plan::default()).unwrap();
    let boxes = Hit {
        closest: Some(2),
        any: Some(3),
        shape: Some(4),
    };
    let every = RayGroups {
        first: &[0, 0],
        miss: &[1, 1, 1],
        hit: &[ONE_HIT, boxes],
        call: &[5],
    };
    for groups in [SIMPLE, every, RayGroups { hit: &[], ..SIMPLE }] {
        let pipeline = rays(&device, &groups, 1).unwrap();
        for first in 0..groups.first.len() as u32 {
            let run = |_: &_, commands| unsafe {
                pipeline.trace(commands, first, [64, 32, 1]).unwrap();
                let none = pipeline.trace(commands, 2, [64, 32, 1]);
                assert_eq!(none, Err(Error::Unsupported("first shader of the rays")));
                let many = pipeline.trace(commands, first, [1 << 23, 4, 1]);
                assert_eq!(many, Err(Error::Unsupported("number of rays")));
            };
            unsafe { device.run(0, run) }.unwrap();
        }
        assert_eq!(report().calls.last(), Some(&"vkWaitForFences"));
        assert!(pipeline.table_size() > 0);
        // Whoever uses it keeps the pipeline and the table.
        let held = pipeline.hold();
        drop(pipeline);
        assert!(report().live.contains(&"Pipeline"));
        drop(held);
        assert!(!report().live.contains(&"Pipeline"));
    }
    drop((device, instance));
    clean();
}

#[test]
fn wrong_ray_groups_are_refused() {
    let (instance, device) = pipeline_device(Plan::default()).unwrap();
    let refused = |what| Some(Error::Unsupported(what));
    let wrong = "shaders of a ray group";
    let hit = |hit| {
        rays(
            &device,
            &RayGroups {
                hit: &[hit],
                ..SIMPLE
            },
            1,
        )
        .err()
    };
    assert_eq!(
        rays(
            &device,
            &RayGroups {
                first: &[],
                ..SIMPLE
            },
            1
        )
        .err(),
        refused(wrong)
    );
    assert_eq!(
        rays(
            &device,
            &RayGroups {
                miss: &[2],
                ..SIMPLE
            },
            1
        )
        .err(),
        refused(wrong)
    );
    assert_eq!(
        rays(
            &device,
            &RayGroups {
                miss: &[6],
                ..SIMPLE
            },
            1
        )
        .err(),
        refused(wrong)
    );
    assert_eq!(
        hit(Hit {
            any: Some(2),
            ..ONE_HIT
        }),
        refused(wrong)
    );
    assert_eq!(
        hit(Hit {
            shape: Some(0),
            ..ONE_HIT
        }),
        refused(wrong)
    );
    for depth in [0, 2] {
        let result = rays(&device, &SIMPLE, depth).err();
        assert_eq!(result, refused("depth of the rays"));
    }
    assert_eq!(RayLimits::of(&device).depth, 1);
    drop((device, instance));
    clean();

    // The rest of the crate works without them.
    let (instance, device) = tracing_device(Plan::default()).unwrap();
    let result = rays(&device, &SIMPLE, 1).err();
    assert_eq!(result, refused("ray tracing pipelines"));
    drop((device, instance));
    clean();
    let without = || Plan {
        without: Some(ps5_vulkan::ash::khr::ray_tracing_pipeline::NAME),
        ..Plan::default()
    };
    let missing = pipeline_device(without()).err();
    assert!(
        matches!(missing, Some(Error::MissingExtension(_))),
        "{missing:?}"
    );
    let (instance, device) = tracing_device(without()).unwrap();
    assert_eq!(RayLimits::of(&device), RayLimits::default());
    drop((device, instance));
}

#[test]
fn every_failure_of_a_ray_pipeline_cleans_up() {
    let all = |plan| -> Result<(), Error> {
        let (_instance, device) = pipeline_device(plan)?;
        rays(&device, &SIMPLE, 1).map(drop)
    };
    all(Plan::default()).unwrap();
    let calls = report().calls;
    assert!(calls.contains(&"vkGetRayTracingShaderGroupHandlesKHR"));
    for (at, call) in calls.into_iter().enumerate() {
        let result = vk::Result::ERROR_OUT_OF_HOST_MEMORY;
        let plan = Plan {
            fail: Some((at, result)),
            ..Plan::default()
        };
        assert_eq!(all(plan), Err(Error::Vulkan { call, result }));
        clean();
    }
}

#[test]
fn addresses_need_no_acceleration_structures() {
    reset(Plan::default());
    let instance = unsafe { Instance::new(lookup, c"test", Output::Headless) }.unwrap();
    let gpu = instance.physical_device().unwrap();
    let mut newer = vk::PhysicalDeviceVulkan12Features::default().buffer_device_address(true);
    let mut other = vk::PhysicalDeviceVulkan13Features::default();
    let mut features = vk::PhysicalDeviceFeatures2::default()
        .push_next(&mut newer)
        .push_next(&mut other);
    let device = Device::with_features(&gpu, &[], &mut features).unwrap();
    let usage = vk::BufferUsageFlags::STORAGE_BUFFER | vk::BufferUsageFlags::SHADER_DEVICE_ADDRESS;
    let buffer = Buffer::new(&device, 8, usage, Place::Host).unwrap();
    assert!(buffer.address().unwrap() != 0);
    drop((buffer, device, gpu, instance));
    clean();
}
