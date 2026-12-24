// Copyright (C) 2026 Mihawk-99
// SPDX-License-Identifier: GPL-3.0-or-later
//! Buffers, images and descriptors, against the simulated driver.
use mock_driver::{Plan, lookup, report, reset, resume};
use ps5_vulkan::{
    Binding, Buffer, DescriptorLayout, DescriptorSet, Device, Error, Image, ImageInfo, Instance,
    Output, Pipeline, PipelineLayout, Place, Sampler, Slot, Stage, vk,
};

const TEXTURE: ImageInfo = ImageInfo {
    format: vk::Format::R8G8B8A8_UNORM,
    extent: vk::Extent2D {
        width: 8,
        height: 4,
    },
    levels: 4,
    usage: vk::ImageUsageFlags::SAMPLED,
    aspect: vk::ImageAspectFlags::COLOR,
};

const SLOTS: [Slot; 2] = [
    Slot {
        binding: 0,
        kind: vk::DescriptorType::UNIFORM_BUFFER,
        stages: vk::ShaderStageFlags::VERTEX,
    },
    Slot {
        binding: 1,
        kind: vk::DescriptorType::COMBINED_IMAGE_SAMPLER,
        stages: vk::ShaderStageFlags::FRAGMENT,
    },
];

fn device(plan: Plan) -> Result<(Instance, Device), Error> {
    reset(plan);
    let instance = unsafe { Instance::new(lookup, c"test", Output::Headless) }?;
    let device = Device::new(&instance.physical_device()?)?;
    Ok((instance, device))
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

fn clean() {
    let r = report();
    assert!(r.live.is_empty(), "{:?}", r.live);
    assert!(r.problems.is_empty(), "{:?}", r.problems);
}

#[test]
fn sets_and_pipelines_keep_what_they_use() {
    let (instance, device) = device(Plan::default()).unwrap();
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
    let run = |plan| {
        let (instance, device) = device(plan)?;
        let result = scene(&device).map(|_| ());
        drop(device);
        // Waiting for a lost GPU keeps the objects on purpose.
        Ok::<_, Error>((instance.retained(), result))
    };
    assert_eq!(run(Plan::default()), Ok((false, Ok(()))));
    let calls = report().calls;
    assert!(calls.len() > 25);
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
    let twice = [SLOTS[0], SLOTS[0]];
    for slots in [&[][..], &twice] {
        let result = DescriptorLayout::new(&device, slots);
        assert_eq!(result.err(), refused("descriptor slots"));
    }
    let layout = DescriptorLayout::new(&device, &SLOTS[..1]).unwrap();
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
