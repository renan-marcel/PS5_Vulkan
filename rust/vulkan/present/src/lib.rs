// Copyright (C) 2026 Mihawk-99
// SPDX-License-Identifier: GPL-3.0-or-later
//! The presentation test with every Vulkan call in Rust.
//!
//! It draws 600 frames, replaces the swapchain halfway, checks three pixels of
//! each frame and shows the frame rate. The report uses the same lines as the
//! C++ test in `rust/bridge/present.hpp`, so the same validators read both.
#![no_std]
#![allow(missing_docs)]

extern crate alloc;
#[cfg(test)]
extern crate std;

mod fps;
mod load;
mod scene;
#[cfg(test)]
mod tests;

use core::fmt::{self, Write};
use ps5_vulkan::{Device, Instance, Output, PhysicalDevice, vk};

/// What the title lends to the test.
pub trait Host {
    /// Write one line of the report and flush it.
    fn line(&self, text: &str);
    /// Monotonic nanoseconds. Zero reports a failure.
    fn now(&self) -> u64;
}

/// SPIR-V of the scene.
#[derive(Clone, Copy, Default)]
pub struct Shaders<'a> {
    pub vertex: &'a [u32],
    pub fragment: &'a [u32],
}

#[derive(Clone, Copy)]
pub struct Settings<'a> {
    pub title: &'a str,
    pub revision: &'a str,
    /// Preferred size. A display may offer the other validated one.
    pub extent: vk::Extent2D,
    pub shaders: Shaders<'a>,
    pub headless: bool,
    pub stress: bool,
    /// Frames per round.
    pub frames: u32,
    /// Frame that starts with a new swapchain.
    pub replace: u32,
}

impl<'a> Settings<'a> {
    pub fn new(title: &'a str, revision: &'a str, width: u32, height: u32) -> Self {
        Self {
            title,
            revision,
            extent: vk::Extent2D { width, height },
            shaders: Shaders::default(),
            headless: false,
            stress: false,
            frames: 600,
            replace: 300,
        }
    }
}

/// One line on the stack. The longest line of the report has about 300 bytes.
struct Line {
    text: [u8; 512],
    len: usize,
}

impl Write for Line {
    fn write_str(&mut self, s: &str) -> fmt::Result {
        let end = self.len + s.len();
        let room = self.text.get_mut(self.len..end).ok_or(fmt::Error)?;
        room.copy_from_slice(s.as_bytes());
        self.len = end;
        Ok(())
    }
}

#[derive(Clone, Copy)]
struct Log<'a>(&'a dyn Host);

impl Log<'_> {
    fn line(&self, text: fmt::Arguments<'_>) {
        let mut line = Line {
            text: [0; 512],
            len: 0,
        };
        let complete = line.write_fmt(text).is_ok();
        self.0
            .line(core::str::from_utf8(&line.text[..line.len]).unwrap_or("?"));
        if !complete {
            self.0.line("failure previous line is too long");
        }
    }
}

macro_rules! log {
    ($log:expr, $($text:tt)*) => { $log.line(format_args!($($text)*)) };
}
use log;

/// The reason is already in the report.
struct Stopped;

impl Log<'_> {
    fn stop(&self, reason: impl fmt::Display) -> Stopped {
        log!(self, "failure {reason}");
        Stopped
    }
}

/// Run the test. Returns 0 on success, -1 on failure and 2 when completion is
/// unknown and the objects had to be kept.
///
/// # Safety
/// `lookup` must belong to a Vulkan implementation that stays loaded, and the
/// shaders must be valid SPIR-V for the scene's push constants.
pub unsafe fn run(
    lookup: vk::PFN_vkGetInstanceProcAddr,
    host: &dyn Host,
    settings: &Settings<'_>,
) -> i32 {
    let log = Log(host);
    log!(log, "engine=rust");
    log!(log, "begin vkCreateInstance");
    let output = if settings.headless {
        Output::Headless
    } else {
        Output::Display
    };
    let instance = match unsafe { Instance::new(lookup, c"PS5 Vulkan Rust", output) } {
        Ok(instance) => instance,
        Err(error) => {
            log.stop(error);
            return -1;
        }
    };
    log!(log, "end vkCreateInstance");
    let mut ok = unsafe { on_instance(&instance, log, settings) }.is_ok();
    if instance.retained() {
        log!(log, "completion unknown, retaining device and instance");
        return 2;
    }
    log!(log, "begin vkDestroyInstance");
    ok &= closed(log, instance.close());
    log!(log, "end vkDestroyInstance");
    if ok { 0 } else { -1 }
}

/// A leaked object would keep its parent open.
fn closed(log: Log<'_>, last: bool) -> bool {
    if !last {
        log.stop("object still in use");
    }
    last
}

unsafe fn on_instance(
    instance: &Instance,
    log: Log<'_>,
    settings: &Settings<'_>,
) -> Result<(), Stopped> {
    let physical = instance.physical_device().map_err(|e| log.stop(e))?;
    describe(&physical, log);
    log!(log, "begin vkCreateDevice");
    let device = Device::new(&physical).map_err(|e| log.stop(e))?;
    log!(log, "end vkCreateDevice family={}", device.queue_family());
    let result = unsafe { scene::present(&device, log, settings) };
    if instance.retained() {
        return Err(Stopped);
    }
    log!(log, "begin vkDestroyDevice");
    let last = closed(log, device.close());
    log!(log, "end vkDestroyDevice");
    if last { result } else { Err(Stopped) }
}

fn describe(physical: &PhysicalDevice, log: Log<'_>) {
    let p = physical.properties();
    let name = p.device_name_as_c_str().ok().and_then(|n| n.to_str().ok());
    log!(
        log,
        "gpu={} api={}.{}.{} vendor={:x} device={:x}",
        name.unwrap_or("?"),
        vk::api_version_major(p.api_version),
        vk::api_version_minor(p.api_version),
        vk::api_version_patch(p.api_version),
        p.vendor_id,
        p.device_id
    );
}
