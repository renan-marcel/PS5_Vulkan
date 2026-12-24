// Copyright (C) 2026 Mihawk-99
// SPDX-License-Identifier: GPL-3.0-or-later
use crate::{
    Log, Settings, Stopped,
    fps::{Counter, Overlay},
    load::{Schedule, Times},
    log,
};
use alloc::vec::Vec;
use ps5_vulkan::{
    Contents, Device, DisplayMode, Error, Frame, Framebuffer, ImageUse, ImageView, Pipeline,
    PipelineInfo, Recording, RenderPass, Surface, Swapchain, SwapchainInfo, Timestamps, vk,
};

const FORMAT: vk::SurfaceFormatKHR = vk::SurfaceFormatKHR {
    format: vk::Format::B8G8R8A8_UNORM,
    color_space: vk::ColorSpaceKHR::SRGB_NONLINEAR,
};
const ACQUIRE_NS: u64 = 2_000_000_000;
const FENCE_NS: u64 = 5_000_000_000;
/// The panel's copy starts after the three probe pixels.
const PANEL_WORDS: usize = 64;

/// The two validated sizes at about 60 Hz. The preferred size wins, and then
/// the rate closest to 60 Hz.
fn choose(modes: &[DisplayMode], preferred: vk::Extent2D) -> Option<&DisplayMode> {
    modes
        .iter()
        .filter(|m| {
            matches!(
                (m.extent.width, m.extent.height),
                (1920, 1080) | (3840, 2160)
            ) && (59_000..=61_000).contains(&m.refresh)
        })
        .min_by_key(|m| (m.extent != preferred, m.refresh.abs_diff(60_000)))
}

fn open_surface(
    device: &Device,
    log: Log<'_>,
    settings: &Settings<'_>,
) -> Result<(Surface, vk::Extent2D), Error> {
    let preferred = settings.extent;
    let (surface, extent) = if settings.headless {
        (Surface::headless(device)?, preferred)
    } else {
        let modes = device.display_modes()?;
        for m in &modes {
            let vk::Extent2D { width, height } = m.extent;
            log!(log, "mode {width}x{height} refresh_mHz={}", m.refresh);
        }
        let mode = choose(&modes, preferred).ok_or(Error::Unsupported("display modes"))?;
        log!(
            log,
            "selected {}x{} refresh_mHz={} preferred={}x{} fallback={}",
            mode.extent.width,
            mode.extent.height,
            mode.refresh,
            preferred.width,
            preferred.height,
            u32::from(mode.extent != preferred)
        );
        (Surface::display(mode)?, mode.extent)
    };
    let bgra = surface
        .formats(device)?
        .iter()
        .any(|f| f.format == FORMAT.format && f.color_space == FORMAT.color_space);
    let fifo = surface
        .present_modes(device)?
        .contains(&vk::PresentModeKHR::FIFO);
    log!(
        log,
        "surface {}x{} BGRA8={} FIFO={}",
        extent.width,
        extent.height,
        u32::from(bgra),
        u32::from(fifo)
    );
    if bgra && fifo {
        Ok((surface, extent))
    } else {
        Err(Error::Unsupported("surface format or mode"))
    }
}

/// Everything that depends on the swapchain.
struct Chain {
    swapchain: Swapchain,
    pass: RenderPass,
    panel: RenderPass,
    pipeline: Pipeline,
    targets: Vec<Framebuffer>,
}

struct Scene<'a> {
    device: &'a Device,
    log: Log<'a>,
    settings: &'a Settings<'a>,
    surface: Surface,
    extent: vk::Extent2D,
    clock: Option<Timestamps>,
    schedule: Schedule,
    counter: Counter,
    overlay: Overlay,
    cells: Vec<vk::ClearRect>,
    /// Image of the last frame.
    index: usize,
    pass: u32,
    start: u64,
    verified: u32,
    replaced: u32,
}

/// Run every round and release everything.
///
/// # Safety
/// The shaders in `settings` must be valid.
pub(crate) unsafe fn present(
    device: &Device,
    log: Log<'_>,
    settings: &Settings<'_>,
) -> Result<(), Stopped> {
    let Settings {
        title,
        revision,
        frames,
        replace,
        ..
    } = settings;
    log!(
        log,
        "{title} build={revision} frames={frames} replace={replace} acquire_ms={} fence_ms={}",
        ACQUIRE_NS / 1_000_000,
        FENCE_NS / 1_000_000
    );
    let result = unsafe { rounds(device, log, settings) };
    // `rounds` dropped its objects, or kept them if completion is unknown.
    if !device.retained() {
        log!(log, "presentation cleanup complete");
    }
    result
}

unsafe fn rounds(device: &Device, log: Log<'_>, settings: &Settings<'_>) -> Result<(), Stopped> {
    let (mut scene, mut chain, mut frame) = match unsafe { Scene::open(device, log, settings) } {
        Ok(opened) => opened,
        Err(error) => {
            let stopped = log.stop(error);
            log!(log, "presentation setup=-1");
            return Err(stopped);
        }
    };
    log!(log, "presentation setup=0");
    let passes = if settings.stress { Schedule::PASSES } else { 1 };
    if settings.stress {
        let vk::Extent2D { width, height } = scene.extent;
        log!(
            log,
            "graphics passes={passes} width={width} height={height} clock=ns"
        );
    }
    for pass in 0..passes {
        scene.pass = pass;
        (chain, frame) = unsafe { scene.round(chain, frame) }?;
    }
    drop(frame);
    drop(chain);
    log!(log, "swapchain released");
    Ok(())
}

impl<'a> Scene<'a> {
    unsafe fn open(
        device: &'a Device,
        log: Log<'a>,
        settings: &'a Settings<'a>,
    ) -> Result<(Self, Chain, Frame), Error> {
        let (surface, extent) = open_surface(device, log, settings)?;
        let clock = if settings.stress {
            let clock = Timestamps::new(device)?;
            let (bits, period) = (clock.bits(), clock.period());
            log!(log, "gpu-clock bits={bits} period_ns={period:.3}");
            Some(clock)
        } else {
            None
        };
        let scene = Self {
            device,
            log,
            settings,
            surface,
            extent,
            clock,
            schedule: Schedule::new(),
            counter: Counter::default(),
            overlay: Overlay::default(),
            cells: Vec::with_capacity(Overlay::MAX_RUNS),
            index: 0,
            pass: 0,
            start: 0,
            verified: 0,
            replaced: 0,
        };
        let swapchain = Swapchain::new(device, &scene.surface, &scene.swapchain_info())?;
        let chain = unsafe { scene.build(swapchain) }?;
        let cell = Overlay::scale(extent.height);
        let panel = Overlay::MAX_COLUMNS * Overlay::MAX_ROWS * cell * cell;
        let frame = Frame::new(device, PANEL_WORDS + panel as usize)?;
        Ok((scene, chain, frame))
    }

    fn swapchain_info(&self) -> SwapchainInfo {
        SwapchainInfo {
            format: FORMAT,
            extent: self.extent,
            usage: vk::ImageUsageFlags::COLOR_ATTACHMENT | vk::ImageUsageFlags::TRANSFER_SRC,
            images: 3,
        }
    }

    unsafe fn build(&self, swapchain: Swapchain) -> Result<Chain, Error> {
        log!(
            self.log,
            "swapchain generation={} images={}",
            self.replaced,
            swapchain.len()
        );
        let pass = RenderPass::new(self.device, FORMAT.format, Contents::Clear)?;
        let panel = RenderPass::new(self.device, FORMAT.format, Contents::Keep)?;
        let shaders = self.settings.shaders;
        let mut push_stages = vk::ShaderStageFlags::FRAGMENT;
        if self.settings.stress {
            push_stages |= vk::ShaderStageFlags::VERTEX;
        }
        let info = PipelineInfo {
            vertex: shaders.vertex,
            fragment: shaders.fragment,
            extent: self.extent,
            push_stages,
            push_size: if self.settings.stress { 24 } else { 12 },
            blend: self.settings.stress,
        };
        // The caller vouches for the shaders.
        let pipeline = unsafe { Pipeline::new(self.device, &pass, &info) }?;
        let targets = (0..swapchain.len())
            .filter_map(|i| swapchain.image(i))
            .map(|image| Framebuffer::new(&pass, &ImageView::new(&image)?))
            .collect::<Result<_, _>>()?;
        Ok(Chain {
            swapchain,
            pass,
            panel,
            pipeline,
            targets,
        })
    }

    /// Replace the swapchain and everything built on it.
    unsafe fn replace(&mut self, old: Chain) -> Result<Chain, Error> {
        let info = self.swapchain_info();
        let swapchain = old.swapchain.recreate(&self.surface, &info)?;
        // Release the old views and framebuffers before creating the new ones.
        drop((old.targets, old.pipeline, old.panel, old.pass));
        self.replaced += 1;
        unsafe { self.build(swapchain) }
    }

    fn now(&self) -> u64 {
        self.log.0.now()
    }

    fn elapsed_ms(&self) -> u64 {
        self.now().saturating_sub(self.start) / 1_000_000
    }

    fn deadline_ms(&self) -> u64 {
        if self.settings.stress {
            120_000
        } else {
            30_000
        }
    }

    unsafe fn round(&mut self, chain: Chain, frame: Frame) -> Result<(Chain, Frame), Stopped> {
        let (log, pass, frames) = (self.log, self.pass, self.settings.frames);
        self.counter.restart();
        self.start = self.now();
        let mut result = if self.start == 0 {
            Err(log.stop("clock"))
        } else {
            unsafe { self.frames(chain, frame) }
        };
        let elapsed = self.elapsed_ms();
        if self.counter.valid() {
            log!(
                log,
                "fps pass={pass} frames={} average={:.3} worst={:.3}",
                self.counter.frames(),
                self.counter.average(),
                self.counter.worst()
            );
        } else {
            log!(log, "fps pass={pass} unavailable");
        }
        // 600 frames at 60 Hz take 10 seconds. Faster means that nothing waited.
        let shortest = if self.settings.headless { 0 } else { 8000 };
        if result.is_ok()
            && (!(shortest..=self.deadline_ms()).contains(&elapsed)
                || !self.counter.valid()
                || self.verified != (pass + 1) * frames
                || self.replaced != pass + 1)
        {
            result = Err(log.stop("round totals"));
        }
        log!(
            log,
            "presentation verified={} samples={} replacements={} elapsed_ms={elapsed} rc={}",
            self.verified,
            self.verified * 3,
            self.replaced,
            if result.is_ok() { 0 } else { -1 }
        );
        let (chain, frame) = result?;
        // Repeat the last frame outside the measured round and read its panel
        // back. ps5vk copies images on the CPU, which would lengthen a
        // measured frame.
        let (frame, _) = unsafe { self.draw(&chain, frame, frames - 1, true) }?;
        self.check_panel(&frame)?;
        Ok((chain, frame))
    }

    unsafe fn frames(
        &mut self,
        mut chain: Chain,
        mut frame: Frame,
    ) -> Result<(Chain, Frame), Stopped> {
        let log = self.log;
        for n in 0..self.settings.frames {
            if n == self.settings.replace {
                let before = self.now();
                chain = unsafe { self.replace(chain) }.map_err(|e| log.stop(e))?;
                if self.settings.stress {
                    let ns = self.now().saturating_sub(before);
                    log!(log, "gfx-replace pass={} ns={ns}", self.pass);
                }
                log!(log, "frame={n} op=7 image={} result=0", self.index);
            }
            let mut times;
            (frame, times) = unsafe { self.draw(&chain, frame, n, false) }?;
            let before = self.now();
            self.check_pixels(&frame, n)?;
            times.verify = self.now().saturating_sub(before);
            if let Some(clock) = &self.clock {
                let gpu = clock.read(&frame).map_err(|e| log.stop(e))?;
                self.sample(n, &times, gpu);
            }
            log!(log, "frame={n} op=6 image={} result=0", self.index);
        }
        Ok((chain, frame))
    }

    /// Draw, show and wait for one frame.
    unsafe fn draw(
        &mut self,
        chain: &Chain,
        frame: Frame,
        n: u32,
        proof: bool,
    ) -> Result<(Frame, Times), Stopped> {
        let log = self.log;
        // Name the steps of the first frame, in case one of them never returns.
        let step = |name: &str| {
            if n == 0 {
                log!(log, "begin frame=0 {name}");
            }
        };
        let mut mark = self.now();
        let mut times = Times::default();
        let mut lap = |time: &mut u64| {
            let now = log.0.now();
            *time = now.saturating_sub(mark);
            let valid = now != 0 && now >= mark;
            mark = now;
            if valid {
                Ok(())
            } else {
                Err(log.stop("clock"))
            }
        };
        if self.elapsed_ms() >= self.deadline_ms() {
            return Err(log.stop("round timeout"));
        }
        step("acquire");
        let acquired = frame
            .acquire(&chain.swapchain, ACQUIRE_NS)
            .map_err(|failed| log.stop(failed.error))?;
        let suboptimal = acquired.suboptimal();
        let index = acquired.index();
        self.index = index;
        lap(&mut times.acquire)?;
        step("record");
        let mut recording = acquired.begin().map_err(|e| log.stop(e))?;
        unsafe { self.record(&mut recording, chain, index, n, proof) };
        let recorded = recording.finish().map_err(|e| log.stop(e))?;
        lap(&mut times.record)?;
        step("submit");
        let mut pending = recorded.submit().map_err(|e| log.stop(e))?;
        lap(&mut times.submit)?;
        step("present");
        let presented = pending.present();
        if presented == Ok(false) && !proof {
            self.counter.present(self.now());
        }
        lap(&mut times.present)?;
        step("wait");
        let frame = pending
            .wait(FENCE_NS)
            .map_err(|failed| log.stop(failed.error))?;
        lap(&mut times.wait)?;
        // The frame is complete, so a presentation problem can stop the test safely.
        match presented {
            Err(error) => Err(log.stop(error)),
            Ok(late) if late || suboptimal => Err(log.stop("suboptimal swapchain")),
            Ok(_) => Ok((frame, times)),
        }
    }

    /// Record the scene, the panel and the copies.
    unsafe fn record(
        &mut self,
        recording: &mut Recording,
        chain: &Chain,
        index: usize,
        n: u32,
        proof: bool,
    ) {
        let vk::Extent2D { width, height } = self.extent;
        let target = &chain.targets[index];
        self.fill_cells();
        let area = self.overlay.area(height);
        // One pass draws the scene and leaves the image ready for the panel's.
        // Rectangles and regions stay inside the image, which is at least 320x180.
        unsafe {
            if let Some(clock) = &self.clock {
                recording.start_clock(clock);
            }
            recording.begin_render_pass(&chain.pass, target);
            if self.settings.stress {
                let l = self.schedule.load(self.pass, n);
                let number = n + self.pass * self.settings.frames;
                let scene = [number, width, height, l.grid, l.loops, l.layers];
                recording.bind_pipeline(&chain.pipeline, &scene);
                let vertices = 6 * l.grid * l.grid * l.layers / l.draws;
                for draw in 0..l.draws {
                    recording.draw(vertices, draw * vertices);
                }
            } else {
                recording.bind_pipeline(&chain.pipeline, &[n, width, height]);
                recording.draw(3, 0);
            }
            recording.end_render_pass();
            if let Some(clock) = &self.clock {
                recording.stop_clock(clock);
            }

            recording.transition(ImageUse::Color, ImageUse::Color);
            recording.begin_render_pass(&chain.panel, target);
            recording.clear([0.0, 0.0, 0.0, 1.0], &[clear_rect(area)]);
            recording.clear([1.0; 4], &self.cells);
            recording.end_render_pass();

            recording.transition(ImageUse::Color, ImageUse::CopySource);
            let pixel = vk::Extent2D {
                width: 1,
                height: 1,
            };
            let regions = [
                region(0, 0, 0, pixel),
                region(1, width / 2, height / 2, pixel),
                region(2, width - 1, height - 1, pixel),
                region(
                    PANEL_WORDS,
                    area.offset.x as u32,
                    area.offset.y as u32,
                    area.extent,
                ),
            ];
            recording.copy_to_readback(&regions[..if proof { 4 } else { 3 }]);
            recording.transition(ImageUse::CopySource, ImageUse::Present);
        }
    }

    /// The lit cells of the panel, as rectangles on the image.
    fn fill_cells(&mut self) {
        self.overlay.update(&self.counter);
        let origin = self.overlay.area(self.extent.height).offset;
        let cell = Overlay::scale(self.extent.height);
        let cells = &mut self.cells;
        cells.clear();
        self.overlay.runs(|x, y, length| {
            cells.push(clear_rect(vk::Rect2D {
                offset: vk::Offset2D {
                    x: origin.x + (x * cell) as i32,
                    y: origin.y + (y * cell) as i32,
                },
                extent: vk::Extent2D {
                    width: length * cell,
                    height: cell,
                },
            }));
        });
    }

    fn check_pixels(&mut self, frame: &Frame, n: u32) -> Result<(), Stopped> {
        let log = self.log;
        let number = if self.settings.stress {
            n + self.pass * self.settings.frames
        } else {
            n
        };
        let center = 0xff00_00ff | (number & 255) << 16 | (number >> 8) << 8;
        let expected = [0xffff_0000, center, 0xff00_00ff];
        for (i, (&observed, expected)) in frame.readback().iter().zip(expected).enumerate() {
            if observed != expected {
                return Err(log.stop(format_args!(
                    "frame={number} pixel={i} expected={expected:08x} observed={observed:08x}"
                )));
            }
        }
        self.verified += 1;
        if self.verified.is_multiple_of(30) || self.verified == 1 {
            log!(
                log,
                "verified={} elapsed_ms={} center={center:08x}",
                self.verified,
                self.elapsed_ms()
            );
        }
        Ok(())
    }

    /// Compare every pixel of the panel with the text of the last frame.
    fn check_panel(&self, frame: &Frame) -> Result<(), Stopped> {
        let (log, pass) = (self.log, self.pass);
        let cell = Overlay::scale(self.extent.height);
        let vk::Extent2D { width, height } = self.overlay.area(self.extent.height).extent;
        let mut pixels = frame.readback()[PANEL_WORDS..].iter();
        for y in 0..height {
            for x in 0..width {
                let lit = self.overlay.lit(x / cell, y / cell);
                let expected = if lit { 0xffff_ffff } else { 0xff00_0000 };
                let observed = pixels.next().copied().unwrap_or(0);
                if observed != expected {
                    return Err(log.stop(format_args!(
                        "overlay pass={pass} x={x} y={y} expected={expected:08x} observed={observed:08x}"
                    )));
                }
            }
        }
        let (first, second) = self.overlay.text();
        log!(
            log,
            "overlay pass={pass} text=\"{first}{}{}\" pixels={} match=1",
            if second.is_some() { "|" } else { "" },
            second.unwrap_or(""),
            width * height
        );
        Ok(())
    }

    fn sample(&mut self, n: u32, times: &Times, gpu: u64) {
        let l = self.schedule.load(self.pass, n);
        log!(
            self.log,
            "gfx pass={} frame={n} profile={} draws={} triangles={} layers={} loops={} \
             acquire={} record={} submit={} present={} wait={} verify={} gpu={gpu}",
            self.pass,
            l.name,
            l.draws,
            2 * l.grid * l.grid * l.layers,
            l.layers,
            l.loops,
            times.acquire,
            times.record,
            times.submit,
            times.present,
            times.wait,
            times.verify
        );
        self.schedule.ramp(self.pass, n, times);
        self.counter.gpu(gpu);
    }
}

fn clear_rect(rect: vk::Rect2D) -> vk::ClearRect {
    vk::ClearRect {
        rect,
        base_array_layer: 0,
        layer_count: 1,
    }
}

fn region(word: usize, x: u32, y: u32, extent: vk::Extent2D) -> vk::BufferImageCopy {
    vk::BufferImageCopy {
        buffer_offset: word as u64 * 4,
        image_subresource: vk::ImageSubresourceLayers {
            aspect_mask: vk::ImageAspectFlags::COLOR,
            layer_count: 1,
            ..Default::default()
        },
        image_offset: vk::Offset3D {
            x: x as i32,
            y: y as i32,
            z: 0,
        },
        image_extent: extent.into(),
        ..Default::default()
    }
}
