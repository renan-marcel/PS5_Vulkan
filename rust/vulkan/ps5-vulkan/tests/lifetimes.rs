// Copyright (C) 2026 Mihawk-99
// SPDX-License-Identifier: GPL-3.0-or-later
//! Lifetimes of the owned objects, against the simulated driver.
use core::ffi::CStr;
use mock_driver::{EXTENT, Plan, lookup, report, reset, resume};
use ps5_vulkan::{
    Contents, Device, DynamicStructure, Error, Frame, Framebuffer, ImageUse, ImageView, Instance,
    Output, Pending, Pipeline, PipelineInfo, Rebuild, Recording, RenderPass, Sheet, Surface,
    Swapchain, SwapchainInfo, Timestamps, ash::khr, vk,
};

struct Setup {
    instance: Instance,
    device: Device,
    surface: Surface,
    chain: Swapchain,
    pass: RenderPass,
    pipeline: Pipeline,
    target: Framebuffer,
}

const INFO: SwapchainInfo = SwapchainInfo {
    format: vk::SurfaceFormatKHR {
        format: vk::Format::B8G8R8A8_UNORM,
        color_space: vk::ColorSpaceKHR::SRGB_NONLINEAR,
    },
    extent: EXTENT,
    usage: vk::ImageUsageFlags::COLOR_ATTACHMENT,
    images: 3,
};

fn setup(plan: Plan) -> Setup {
    setup_with(plan, &[])
}

fn setup_with(plan: Plan, extensions: &[&'static CStr]) -> Setup {
    reset(plan);
    let instance = unsafe { Instance::new(lookup, c"test", Output::Headless) }.unwrap();
    let gpu = instance.physical_device().unwrap();
    let mut features = vk::PhysicalDeviceFeatures2::default();
    let device = Device::with_features(&gpu, extensions, &mut features).unwrap();
    let surface = Surface::headless(&device).unwrap();
    let chain = Swapchain::new(&device, &surface, &INFO).unwrap();
    let pass = RenderPass::new(&chain, Contents::Clear).unwrap();
    let info = PipelineInfo {
        vertex: &[1],
        fragment: &[2],
        extent: EXTENT,
        push_stages: vk::ShaderStageFlags::FRAGMENT,
        push_size: 12,
        blend: false,
    };
    let pipeline = unsafe { Pipeline::new(&device, &pass, &info) }.unwrap();
    let view = ImageView::new(&chain.image(0).unwrap()).unwrap();
    let target = Framebuffer::new(&pass, &view).unwrap();
    Setup {
        instance,
        device,
        surface,
        chain,
        pass,
        pipeline,
        target,
    }
}

fn submit(s: &Setup) -> Pending {
    let frame = Frame::new(&s.device, 4).unwrap();
    let acquired = frame.acquire(&s.chain, 0).map_err(|f| f.error).unwrap();
    let mut recording = acquired.begin().unwrap();
    unsafe {
        recording.begin_render_pass(&s.pass, &s.target);
        recording.bind_pipeline(&s.pipeline, &[1, 2, 3]);
        recording.draw(3, 0);
        recording.end_render_pass();
        recording.transition(ImageUse::Color, ImageUse::Present);
    }
    recording.finish().unwrap().submit().unwrap()
}

fn live(kind: &str) -> usize {
    report().live.iter().filter(|k| **k == kind).count()
}

/// Write a sheet.
fn write(sheet: &mut Sheet) -> Result<(), Error> {
    let pen = sheet.pen()?;
    let one = vk::SampleCountFlags::TYPE_1;
    unsafe {
        pen.begin(&[INFO.format.format], vk::Format::UNDEFINED, one)?;
        let (api, commands) = pen.raw();
        api.cmd_draw(commands, 3, 1, 0, 0);
        pen.finish()
    }
}

/// A frame that plays them.
fn play(s: &Setup, sheets: &[Sheet]) -> Pending {
    let frame = Frame::new(&s.device, 4).unwrap();
    let acquired = frame.acquire(&s.chain, 0).map_err(|f| f.error).unwrap();
    let mut recording = acquired.begin().unwrap();
    unsafe { recording.play(sheets) }.unwrap();
    recording.finish().unwrap().submit().unwrap()
}

#[test]
fn a_sheet_waits_for_its_frame() {
    let s = setup(Plan {
        hang: true,
        ..Default::default()
    });
    let mut sheets = [0, 1].map(|_| Sheet::new(&s.device).unwrap());
    sheets.iter_mut().for_each(|sheet| write(sheet).unwrap());
    let pending = play(&s, &sheets);
    // The GPU may still read it.
    assert!(matches!(write(&mut sheets[1]), Err(Error::Unsupported(_))));
    let failed = pending.wait(0).err().unwrap();
    assert!(write(&mut sheets[0]).is_err());
    resume();
    let frame = failed.frame.wait(0).map_err(|f| f.error).unwrap();
    sheets.iter_mut().for_each(|sheet| write(sheet).unwrap());
    // A frame keeps sheets that nobody else has.
    let pending = play(&s, &sheets);
    drop(sheets);
    assert!(report().problems.is_empty());
    drop(pending.wait(0).map_err(|f| f.error).unwrap());
    drop((frame, s));
    let r = report();
    assert!(
        r.live.is_empty() && r.problems.is_empty(),
        "{:?}",
        r.problems
    );
}

#[test]
fn unfinished_sheets_are_noticed() {
    let s = setup(Plan::default());
    let mut sheet = Sheet::new(&s.device).unwrap();
    let pen = sheet.pen().unwrap();
    let one = vk::SampleCountFlags::TYPE_1;
    unsafe { pen.begin(&[], vk::Format::UNDEFINED, one) }.unwrap();
    drop(play(&s, &[sheet]));
    assert_eq!(report().problems.len(), 1);
}

#[test]
fn a_sheet_can_fail_to_be_made() {
    for call in ["vkCreateCommandPool", "vkAllocateCommandBuffers"] {
        let s = setup(Plan::default());
        drop(Sheet::new(&s.device).unwrap());
        let calls = report().calls;
        let at = calls.iter().rposition(|name| *name == call).unwrap();
        drop(s);
        let result = vk::Result::ERROR_OUT_OF_HOST_MEMORY;
        let s = setup(Plan {
            fail: Some((at, result)),
            ..Default::default()
        });
        let error = Sheet::new(&s.device).err();
        assert_eq!(error, Some(Error::Vulkan { call, result }));
        drop(s);
        assert!(report().live.is_empty());
    }
}

#[test]
fn timeout_gives_the_frame_back() {
    let s = setup(Plan {
        hang: true,
        ..Default::default()
    });
    let failed = submit(&s).wait(0).err().unwrap();
    assert_eq!(failed.error, Error::Timeout("vkWaitForFences"));
    assert!(!s.instance.retained());
    resume();
    let frame = failed.frame.wait(0).map_err(|f| f.error).unwrap();
    assert_eq!(frame.readback().len(), 4);
    drop((frame, s));
    let r = report();
    assert!(
        r.live.is_empty() && r.problems.is_empty(),
        "{:?}",
        r.problems
    );
}

#[test]
fn finished_frame_can_be_dropped_without_waiting() {
    let s = setup(Plan::default());
    drop(submit(&s));
    assert!(!s.instance.retained());
    drop(s);
    let r = report();
    assert!(
        r.live.is_empty() && r.problems.is_empty(),
        "{:?}",
        r.problems
    );
}

#[test]
fn unfinished_frame_keeps_everything() {
    let s = setup(Plan {
        hang: true,
        ..Default::default()
    });
    let pending = submit(&s);
    let before = report().live;
    drop(pending);
    assert!(s.instance.retained());
    drop(s);
    let r = report();
    assert_eq!(r.live, before);
    assert!(r.problems.is_empty(), "{:?}", r.problems);
}

#[test]
fn acquired_image_without_a_submission_keeps_everything() {
    let s = setup(Plan::default());
    let frame = Frame::new(&s.device, 4).unwrap();
    let acquired = frame.acquire(&s.chain, 0).map_err(|f| f.error).unwrap();
    let before = report().live;
    drop(acquired);
    assert!(s.instance.retained());
    drop(s);
    assert_eq!(report().live, before);
}

#[test]
fn commands_keep_their_objects() {
    let s = setup(Plan {
        hang: true,
        ..Default::default()
    });
    let pending = submit(&s);
    let Setup {
        instance,
        device,
        surface,
        chain,
        pass,
        pipeline,
        target,
    } = s;
    drop((pipeline, target, pass, chain, surface));
    let kinds = ["Pipeline", "Framebuffer", "RenderPass", "SwapchainKHR"];
    assert_eq!(kinds.map(live), [1; 4]);
    resume();
    let frame = pending.wait(0).map_err(|f| f.error).unwrap();
    assert_eq!(kinds.map(live), [0; 4]);
    drop(frame);
    assert!(device.close() && instance.close());
    let r = report();
    assert!(
        r.live.is_empty() && r.problems.is_empty(),
        "{:?}",
        r.problems
    );
}

#[test]
fn parents_outlive_their_children() {
    let Setup {
        instance,
        device,
        surface,
        chain,
        pass,
        pipeline,
        target,
    } = setup(Plan::default());
    // The wrong order on purpose. Each parent waits for its last child.
    assert!(!instance.close() && !device.close());
    drop((surface, chain, pass, pipeline));
    assert_eq!(["Instance", "Device", "SwapchainKHR"].map(live), [1; 3]);
    drop(target);
    let r = report();
    assert!(
        r.live.is_empty() && r.problems.is_empty(),
        "{:?}",
        r.problems
    );
}

#[test]
fn second_presentation_is_refused() {
    let s = setup(Plan::default());
    let mut pending = submit(&s);
    assert_eq!(pending.present(), Ok(false));
    let again = Error::Unsupported("second presentation");
    assert_eq!(pending.present(), Err(again));
    assert_eq!(pending.wait(0).map_err(|f| f.error).map(|_| ()), Ok(()));
}

#[test]
fn objects_of_two_devices_do_not_mix() {
    let a = setup(Plan::default());
    let other = Device::new(&a.instance.physical_device().unwrap()).unwrap();
    let mixed = Error::Unsupported("objects of different devices");
    let surface = Surface::headless(&other).unwrap();
    let chain = Swapchain::new(&other, &surface, &INFO).unwrap();
    let pass = RenderPass::new(&chain, Contents::Clear).unwrap();
    let view = ImageView::new(&a.chain.image(0).unwrap()).unwrap();
    assert_eq!(Framebuffer::new(&pass, &view).err(), Some(mixed));
    let frame = Frame::new(&other, 4).unwrap();
    let failed = frame.acquire(&a.chain, 0).err().unwrap();
    assert_eq!(failed.error, mixed);
}

/// Safe functions refuse what the driver would not check.
#[test]
fn invalid_arguments_are_refused() {
    let s = setup(Plan::default());
    let refused = |info: SwapchainInfo| {
        let surface = Surface::headless(&s.device).unwrap();
        Swapchain::new(&s.device, &surface, &info).err()
    };
    let mut info = INFO;
    info.format.format = vk::Format::R32_UINT;
    assert_eq!(refused(info), Some(Error::Unsupported("swapchain format")));
    info = INFO;
    info.usage = vk::ImageUsageFlags::TRANSFER_SRC;
    assert_eq!(refused(info), Some(Error::Unsupported("swapchain usage")));
    info = INFO;
    info.extent.width *= 2;
    assert_eq!(refused(info), Some(Error::Unsupported("swapchain extent")));

    let empty = Error::Unsupported("empty read-back memory");
    assert_eq!(Frame::new(&s.device, 0).err(), Some(empty));

    let clock = Timestamps::new(&s.device).unwrap();
    let frame = submit(&s).wait(0).map_err(|f| f.error).unwrap();
    let unused = Error::Unsupported("frame without this clock");
    assert_eq!(clock.read(&frame), Err(unused));

    let other = Surface::headless(&s.device).unwrap();
    let moved = Error::Unsupported("replacement on another surface");
    let old = Swapchain::new(&s.device, &other, &INFO).unwrap();
    assert_eq!(old.recreate(&s.surface, &INFO).err(), Some(moved));
    drop((clock, frame, other, s));
    let r = report();
    assert!(
        r.live.is_empty() && r.problems.is_empty(),
        "{:?}",
        r.problems
    );
}

/// Record a frame whose clock passes the start and `marks` more points.
fn timed(s: &Setup, clock: &Timestamps, marks: u32) -> (Frame, u32) {
    let frame = Frame::new(&s.device, 4).unwrap();
    let acquired = frame.acquire(&s.chain, 0).map_err(|f| f.error).unwrap();
    let mut recording = acquired.begin().unwrap();
    // Nothing runs yet.
    assert!(!unsafe { recording.mark() });
    let taken = unsafe {
        recording.start_clock(clock);
        (0..marks).filter(|_| recording.mark()).count()
    };
    let pending = recording.finish().unwrap().submit().unwrap();
    let frame = pending.wait(0).map_err(|f| f.error).unwrap();
    (frame, taken as u32)
}

#[test]
fn a_clock_has_many_points() {
    let s = setup(Plan::default());
    let clock = Timestamps::with(&s.device, 4).unwrap();
    let mut points = vec![7];
    // Marks after the last point are left out.
    for (marks, taken) in [(1, 1), (3, 3), (5, 3)] {
        let (frame, noted) = timed(&s, &clock, marks);
        assert_eq!(noted, taken);
        clock.read_points(&frame, &mut points).unwrap();
        let expected: Vec<_> = (1..=u64::from(taken)).map(|n| n * 1_000_000).collect();
        assert_eq!(points, expected);
        assert_eq!(clock.read(&frame), Ok(u64::from(taken) * 1_000_000));
    }
    // A start alone measures nothing.
    let (frame, _) = timed(&s, &clock, 0);
    let unused = Error::Unsupported("frame without this clock");
    assert_eq!(clock.read_points(&frame, &mut points), Err(unused));
    assert!(points.is_empty());
    let few = Error::Unsupported("clock points");
    for points in [1, Timestamps::MOST + 1] {
        assert_eq!(Timestamps::with(&s.device, points).err(), Some(few));
    }
    drop((clock, frame, s));
    let r = report();
    assert!(
        r.live.is_empty() && r.problems.is_empty(),
        "{:?}",
        r.problems
    );
}

#[test]
fn a_queue_without_time_has_no_clock() {
    let s = setup(Plan {
        timeless: true,
        ..Plan::default()
    });
    let none = Error::Unsupported("timestamps");
    assert_eq!(Timestamps::new(&s.device).err(), Some(none));
}

const TRACING: &[&CStr] = &[
    khr::deferred_host_operations::NAME,
    khr::acceleration_structure::NAME,
];
const FAST: vk::BuildAccelerationStructureFlagsKHR =
    vk::BuildAccelerationStructureFlagsKHR::PREFER_FAST_BUILD;

fn recording(s: &Setup) -> Recording {
    let frame = Frame::new(&s.device, 4).unwrap();
    let acquired = frame.acquire(&s.chain, 0).map_err(|f| f.error).unwrap();
    acquired.begin().unwrap()
}

fn triangles(last: u32) -> vk::AccelerationStructureGeometryKHR<'static> {
    let triangles = vk::AccelerationStructureGeometryTrianglesDataKHR::default()
        .vertex_format(vk::Format::R32G32B32_SFLOAT)
        .index_type(vk::IndexType::UINT32)
        .max_vertex(last);
    vk::AccelerationStructureGeometryKHR::default()
        .geometry_type(vk::GeometryTypeKHR::TRIANGLES)
        .geometry(vk::AccelerationStructureGeometryDataKHR { triangles })
}

fn instances() -> vk::AccelerationStructureGeometryKHR<'static> {
    let instances = vk::AccelerationStructureGeometryInstancesDataKHR::default();
    vk::AccelerationStructureGeometryKHR::default()
        .geometry_type(vk::GeometryTypeKHR::INSTANCES)
        .geometry(vk::AccelerationStructureGeometryDataKHR { instances })
}

/// A frame keeps the triangles of a scene until it is done, also when a later one
/// builds the scene with others.
#[test]
fn a_scene_keeps_its_shapes_for_every_frame() {
    let plan = Plan {
        hang: true,
        ..Plan::default()
    };
    let s = setup_with(plan, TRACING);
    let scene = DynamicStructure::new(&s.device, FAST, instances(), 2).unwrap();
    let shape = || DynamicStructure::new(&s.device, FAST, triangles(2), 1).unwrap();
    let frames = [shape(), shape()].map(|shape| {
        let mut frame = recording(&s);
        let whole = Rebuild::Whole;
        unsafe {
            shape
                .record(&mut frame, whole, triangles(2), 1, &[])
                .unwrap();
            let used = [shape.structure()];
            scene
                .record(&mut frame, whole, instances(), 1, &used)
                .unwrap();
        }
        // The program itself has no shape any more.
        frame.finish().unwrap().submit().unwrap()
    });
    let structures = || live("AccelerationStructureKHR");
    assert_eq!(structures(), 3);
    drop(scene);
    // The frames still use everything.
    assert_eq!(structures(), 3);
    assert_eq!(report().problems, [""; 0]);
    resume();
    let [first, second] = frames;
    // The first one is over, but the second keeps the shape that it replaced.
    drop(first.wait(0).map_err(|f| f.error).unwrap());
    assert_eq!(structures(), 3);
    drop(second.wait(0).map_err(|f| f.error).unwrap());
    assert_eq!(structures(), 0);
    drop(s);
    let r = report();
    assert!(
        r.live.is_empty() && r.problems.is_empty(),
        "{:?}",
        r.problems
    );
}

#[test]
fn only_places_change_in_an_update() {
    let s = setup_with(Plan::default(), TRACING);
    let shape = DynamicStructure::new(&s.device, FAST, triangles(7), 12).unwrap();
    let sizes = shape.sizes();
    assert!(sizes.structure > 0 && sizes.build > 0 && sizes.update > 0);
    let mut frame = recording(&s);
    let refused = |what| Err(Error::Unsupported(what));
    let other = refused("update of another geometry");
    let wrong = refused("geometry of a rebuild");
    let mut record =
        |how, geometry, count| unsafe { shape.record(&mut frame, how, geometry, count, &[]) };
    use Rebuild::{Update, Whole};
    // There is nothing to update yet.
    assert!(!shape.allows_update(&triangles(7), 12));
    assert_eq!(record(Update, triangles(7), 12), other);
    assert_eq!(record(Whole, triangles(7), 12), Ok(()));
    assert_eq!(record(Update, triangles(7), 12), Ok(()));
    assert_eq!(record(Update, triangles(7), 12), Ok(()));
    assert!(shape.allows_update(&triangles(7), 12));
    // Another number of triangles or vertices needs a whole build.
    assert_eq!(record(Update, triangles(7), 11), other);
    assert_eq!(record(Update, triangles(6), 12), other);
    assert_eq!(record(Whole, triangles(6), 11), Ok(()));
    assert_eq!(record(Update, triangles(6), 11), Ok(()));
    assert_eq!(record(Update, triangles(7), 12), other);
    // There is no room for these, or they are something else.
    assert_eq!(record(Whole, triangles(7), 13), wrong);
    assert_eq!(record(Whole, triangles(8), 12), wrong);
    assert_eq!(record(Whole, instances(), 1), wrong);
    let mut words = triangles(7);
    words.geometry.triangles.index_type = vk::IndexType::UINT16;
    assert_eq!(record(Whole, words, 12), wrong);
    let mut turned = triangles(7);
    turned.geometry.triangles.transform_data.device_address = 16;
    assert_eq!(record(Whole, turned, 12), wrong);
    assert_eq!(
        record(Whole, triangles(7).flags(vk::GeometryFlagsKHR::OPAQUE), 12),
        wrong
    );
    // What was refused changed nothing.
    assert_eq!(record(Update, triangles(6), 11), Ok(()));
    drop(
        frame
            .finish()
            .unwrap()
            .submit()
            .unwrap()
            .wait(0)
            .map_err(|f| f.error)
            .unwrap(),
    );
    drop((shape, s));
    let r = report();
    assert!(
        r.live.is_empty() && r.problems.is_empty(),
        "{:?}",
        r.problems
    );
}

/// Every call that makes a structure or its scratch memory may fail.
#[test]
fn a_structure_without_memory_leaves_nothing_behind() {
    let make = |fail: Option<usize>| {
        reset(Plan {
            fail: fail.map(|at| (at, vk::Result::ERROR_OUT_OF_DEVICE_MEMORY)),
            ..Plan::default()
        });
        let instance = unsafe { Instance::new(lookup, c"test", Output::Headless) }?;
        let gpu = instance.physical_device()?;
        let mut features = vk::PhysicalDeviceFeatures2::default();
        let device = Device::with_features(&gpu, TRACING, &mut features)?;
        let start = report().calls.len();
        DynamicStructure::new(&device, FAST, triangles(2), 1)?;
        Ok::<_, Error>(start)
    };
    let start = make(None).unwrap();
    let calls = report().calls;
    // The scratch memory and the structure have a buffer each.
    let buffers = calls[start..].iter().filter(|c| **c == "vkCreateBuffer");
    assert_eq!(buffers.count(), 2, "{:?}", &calls[start..]);
    for (at, name) in calls.iter().enumerate().skip(start) {
        assert!(make(Some(at)).is_err(), "{name}");
        let r = report();
        assert!(
            r.live.is_empty() && r.problems.is_empty(),
            "{:?}",
            r.problems
        );
    }
    // Without the extension there is nothing to ask.
    let s = setup(Plan::default());
    let result = DynamicStructure::new(&s.device, FAST, triangles(2), 1);
    let missing = Error::Unsupported("acceleration structures");
    assert_eq!(result.err(), Some(missing));
}
