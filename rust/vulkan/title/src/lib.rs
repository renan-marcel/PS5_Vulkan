// Copyright (C) 2026 Mihawk-99
// SPDX-License-Identifier: GPL-3.0-or-later
//! C entry point and memory of the presentation title.
#![no_std]

use core::alloc::{GlobalAlloc, Layout};
use core::ffi::{CStr, c_char, c_int, c_void};
use present::{Host, Settings, Shaders};
use ps5_vulkan::vk;

pub use ps5vk_probe::{ps5vk_rust_callback, ps5vk_rust_probe};

unsafe extern "C" {
    fn posix_memalign(out: *mut *mut c_void, alignment: usize, size: usize) -> c_int;
    fn free(address: *mut c_void);
}

/// The title's own allocator, the same one that the drivers use.
struct TitleHeap;

unsafe impl GlobalAlloc for TitleHeap {
    unsafe fn alloc(&self, layout: Layout) -> *mut u8 {
        let mut address = core::ptr::null_mut();
        // A layout's alignment is a power of two. The function wants a multiple
        // of the pointer size as well.
        let status = unsafe { posix_memalign(&mut address, layout.align().max(16), layout.size()) };
        if status == 0 {
            address.cast()
        } else {
            core::ptr::null_mut()
        }
    }

    unsafe fn dealloc(&self, address: *mut u8, _: Layout) {
        unsafe { free(address.cast()) };
    }
}

#[global_allocator]
static HEAP: TitleHeap = TitleHeap;

/// The prebuilt `alloc` crate names this function in its unwind tables. Nothing
/// unwinds here, because a panic stops the process.
#[unsafe(no_mangle)]
extern "C" fn rust_eh_personality() {
    panic!("unwinding is not supported");
}

/// Mirrors `Ps5vkApp` in `app.h`.
#[repr(C)]
pub struct App {
    lookup: Option<vk::PFN_vkGetInstanceProcAddr>,
    context: *mut c_void,
    line: Option<unsafe extern "C" fn(*mut c_void, *const c_char, usize)>,
    now: Option<unsafe extern "C" fn(*mut c_void) -> u64>,
    title: *const c_char,
    revision: *const c_char,
    vertex: *const u32,
    vertex_words: usize,
    fragment: *const u32,
    fragment_words: usize,
    width: u32,
    height: u32,
    headless: u32,
    stress: u32,
}

struct Callbacks<'a> {
    app: &'a App,
    line: unsafe extern "C" fn(*mut c_void, *const c_char, usize),
    now: unsafe extern "C" fn(*mut c_void) -> u64,
}

impl Host for Callbacks<'_> {
    fn line(&self, text: &str) {
        unsafe { (self.line)(self.app.context, text.as_ptr().cast(), text.len()) };
    }

    fn now(&self) -> u64 {
        unsafe { (self.now)(self.app.context) }
    }
}

/// Run the whole test. Returns 0 on success, -1 on failure and 2 if the GPU
/// may still use objects, which then stay alive until the process ends.
///
/// # Safety
/// `app` must follow `app.h`: valid C strings, valid SPIR-V, callbacks that
/// return normally, and a Vulkan implementation that stays loaded. Everything
/// must stay valid until the function returns.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn ps5vk_rust_app(app: *const App) -> i32 {
    let Some(app) = (unsafe { app.as_ref() }) else {
        return -1;
    };
    let (Some(lookup), Some(line), Some(now)) = (app.lookup, app.line, app.now) else {
        return -1;
    };
    if app.title.is_null()
        || app.revision.is_null()
        || app.vertex.is_null()
        || app.fragment.is_null()
    {
        return -1;
    }
    let text = |raw| unsafe { CStr::from_ptr(raw) }.to_str().unwrap_or("?");
    let settings = Settings {
        shaders: Shaders {
            vertex: unsafe { core::slice::from_raw_parts(app.vertex, app.vertex_words) },
            fragment: unsafe { core::slice::from_raw_parts(app.fragment, app.fragment_words) },
        },
        headless: app.headless != 0,
        stress: app.stress != 0,
        ..Settings::new(text(app.title), text(app.revision), app.width, app.height)
    };
    let host = Callbacks { app, line, now };
    unsafe { present::run(lookup, &host, &settings) }
}
