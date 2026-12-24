// Copyright (C) 2026 Mihawk-99
// SPDX-License-Identifier: GPL-3.0-or-later
//! The whole test against the simulated driver.
use crate::{Host, Settings, Shaders, run};
use mock_driver::{Plan, Report, lookup, report, reset};
use ps5_vulkan::{required, vk};
use std::alloc::{GlobalAlloc, Layout, System};
use std::cell::{Cell, RefCell};
use std::ffi::CStr;
use std::string::{String, ToString};
use std::vec::Vec;

std::thread_local! {
    static ALLOCATIONS: Cell<usize> = const { Cell::new(0) };
    static PAUSED: Cell<bool> = const { Cell::new(false) };
}

/// Counts the test's allocations, without the driver's and the host's.
struct Counting;

unsafe impl GlobalAlloc for Counting {
    unsafe fn alloc(&self, layout: Layout) -> *mut u8 {
        if !PAUSED.get() && !mock_driver::inside() {
            ALLOCATIONS.set(ALLOCATIONS.get() + 1);
        }
        unsafe { System.alloc(layout) }
    }
    unsafe fn dealloc(&self, address: *mut u8, layout: Layout) {
        unsafe { System.dealloc(address, layout) }
    }
}

#[global_allocator]
static HEAP: Counting = Counting;

/// A clock that advances on every reading and a report in memory.
struct Recorder {
    now: Cell<u64>,
    step: u64,
    lines: RefCell<Vec<(String, usize)>>,
}

impl Host for Recorder {
    fn line(&self, text: &str) {
        PAUSED.set(true);
        let line = (text.to_string(), ALLOCATIONS.get());
        self.lines.borrow_mut().push(line);
        PAUSED.set(false);
    }
    fn now(&self) -> u64 {
        self.now.set(self.now.get() + self.step);
        self.now.get()
    }
}

struct Outcome {
    code: i32,
    lines: Vec<(String, usize)>,
    driver: Report,
}

impl Outcome {
    fn has(&self, text: &str) -> bool {
        self.lines.iter().any(|(line, _)| line == text)
    }

    fn failures(&self) -> Vec<&str> {
        let lines = self.lines.iter().map(|(line, _)| line.as_str());
        lines.filter(|line| line.starts_with("failure")).collect()
    }

    /// Nothing leaked and no rule was broken.
    fn clean(&self) -> bool {
        self.driver.live.is_empty() && self.driver.problems.is_empty()
    }
}

#[derive(Clone, Copy, Debug)]
struct Case {
    headless: bool,
    stress: bool,
    frames: u32,
}

const SHORT: Case = Case {
    headless: false,
    stress: false,
    frames: 40,
};

fn test(case: Case, plan: Plan) -> Outcome {
    reset(plan);
    // About ten readings per frame, so a round takes ten seconds.
    let host = Recorder {
        now: Cell::new(1),
        step: 1_000_000_000 / u64::from(case.frames),
        lines: RefCell::default(),
    };
    let (width, height) = (mock_driver::EXTENT.width, mock_driver::EXTENT.height);
    let settings = Settings {
        headless: case.headless,
        stress: case.stress,
        frames: case.frames,
        replace: case.frames / 2,
        shaders: Shaders {
            vertex: &[1],
            fragment: &[2],
        },
        ..Settings::new("PPSA99044", "abc", width, height)
    };
    let code = unsafe { run(lookup, &host, &settings) };
    Outcome {
        code,
        lines: host.lines.into_inner(),
        driver: report(),
    }
}

#[test]
fn complete_run() {
    let o = test(
        Case {
            frames: 600,
            ..SHORT
        },
        Plan::default(),
    );
    assert_eq!((o.code, o.failures().len()), (0, 0), "{:?}", o.failures());
    assert!(o.clean(), "{:?} {:?}", o.driver.live, o.driver.problems);
    assert_eq!(o.driver.submissions, 601);
    for line in [
        "engine=rust",
        "PPSA99044 build=abc frames=600 replace=300 acquire_ms=2000 fence_ms=5000",
        "selected 1920x1080 refresh_mHz=60000 preferred=1920x1080 fallback=0",
        "surface 1920x1080 BGRA8=1 FIFO=1",
        "frame=300 op=7 image=2 result=0",
        "frame=599 op=6 image=2 result=0",
    ] {
        assert!(o.has(line), "{line}");
    }
    let tail: Vec<&str> = o.lines.iter().rev().take(5).map(|l| l.0.as_str()).collect();
    assert_eq!(
        tail,
        [
            "end vkDestroyInstance",
            "begin vkDestroyInstance",
            "end vkDestroyDevice",
            "begin vkDestroyDevice",
            "presentation cleanup complete"
        ]
    );
}

#[test]
fn complete_stress_run() {
    let case = Case {
        headless: true,
        stress: true,
        frames: 600,
    };
    let o = test(case, Plan::default());
    assert_eq!((o.code, o.failures().len()), (0, 0), "{:?}", o.failures());
    assert!(o.clean(), "{:?} {:?}", o.driver.live, o.driver.problems);
    assert_eq!(o.driver.submissions, 5 * 601);
    let count = |prefix| o.lines.iter().filter(|l| l.0.starts_with(prefix)).count();
    assert_eq!((count("gfx pass="), count("gfx-replace pass=")), (3000, 5));
    assert_eq!((count("fps pass="), count("overlay pass=")), (5, 5));
}

/// Fail every call that can fail, one per run.
#[test]
fn every_call_can_fail() {
    for (headless, stress) in [(false, false), (true, true)] {
        let case = Case {
            headless,
            stress,
            ..SHORT
        };
        let calls = test(case, Plan::default()).driver.calls;
        assert!(calls.len() > 300);
        // The driver's state belongs to the thread, so the runs are independent.
        let threads = std::thread::available_parallelism().map_or(1, |n| n.get());
        std::thread::scope(|scope| {
            for first in 0..threads {
                let calls = &calls;
                scope.spawn(move || {
                    for index in (first..calls.len()).step_by(threads) {
                        fail_one_call(case, index, calls[index]);
                    }
                });
            }
        });
    }
}

fn fail_one_call(case: Case, index: usize, name: &str) {
    // Between acquiring an image and submitting, and when the queue itself
    // fails, nobody knows whether the driver still uses something.
    let unknown = [
        "vkResetCommandPool",
        "vkBeginCommandBuffer",
        "vkEndCommandBuffer",
        "vkResetFences",
        "vkQueueSubmit",
        "vkDeviceWaitIdle",
    ];
    for result in [
        vk::Result::ERROR_OUT_OF_HOST_MEMORY,
        vk::Result::from_raw(-77),
    ] {
        let plan = Plan {
            fail: Some((index, result)),
            ..Default::default()
        };
        let o = test(case, plan);
        let at = std::format!("{case:?} call {index} {name}: {:?}", o.failures());
        assert_eq!(o.driver.calls[index], name, "{at}");
        assert!(o.driver.problems.is_empty(), "{at} {:?}", o.driver.problems);
        if unknown.contains(&name) {
            assert_eq!(o.code, 2, "{at}");
            for kind in ["Instance", "Device", "SurfaceKHR", "SwapchainKHR"] {
                assert!(o.driver.live.contains(&kind), "{at} {kind}");
            }
            assert!(o.has("completion unknown, retaining device and instance"));
            assert_eq!(o.driver.destroyed_after_failure, 0, "{at}");
        } else {
            assert_eq!(o.code, -1, "{at}");
            assert!(o.driver.live.is_empty(), "{at} {:?}", o.driver.live);
            let code = std::format!("failure {name} result={}", result.as_raw());
            assert!(o.has(&code), "{at}");
        }
    }
}

#[test]
fn missing_functions_are_named() {
    let global = [
        c"vkEnumerateInstanceExtensionProperties",
        c"vkCreateInstance",
    ];
    for (headless, output) in [(false, required::DISPLAY), (true, required::HEADLESS)] {
        let lists = [&global[..], required::INSTANCE, output, required::DEVICE];
        for &name in lists.into_iter().flatten() {
            let plan = Plan {
                missing: Some(name),
                ..Default::default()
            };
            let o = test(Case { headless, ..SHORT }, plan);
            let text = name.to_str().unwrap();
            assert_ne!(o.code, 0, "{text}");
            assert_eq!(
                o.failures(),
                [std::format!("failure missing function {text}")]
            );
            assert!(o.driver.problems.is_empty(), "{:?}", o.driver.problems);
            // Without its destructor, an object has to stay.
            let stays: &[&str] = match text {
                "vkDestroyInstance" => &["Instance"],
                "vkDestroyDevice" => &["Instance", "Device"],
                _ => &[],
            };
            assert_eq!(o.driver.live, stays, "{text}");
        }
    }
}

/// The lists above must cover every function that the test calls.
#[test]
fn required_lists_are_complete() {
    let listed: Vec<&CStr> = [
        required::INSTANCE,
        required::DISPLAY,
        required::HEADLESS,
        required::DEVICE,
    ]
    .concat();
    let calls = test(SHORT, Plan::default()).driver.calls;
    for name in calls {
        let global = ["vkEnumerateInstanceExtensionProperties", "vkCreateInstance"];
        let known = listed.iter().any(|item| item.to_str() == Ok(name));
        assert!(known || global.contains(&name), "{name}");
    }
}

#[test]
fn missing_extensions_are_named() {
    for name in [c"VK_KHR_surface", c"VK_KHR_display", c"VK_KHR_swapchain"] {
        let plan = Plan {
            without: Some(name),
            ..Default::default()
        };
        let o = test(SHORT, plan);
        assert!(o.code == -1 && o.clean());
        let text = name.to_str().unwrap();
        assert_eq!(
            o.failures(),
            [std::format!("failure missing extension {text}")]
        );
    }
}

#[test]
fn unfinished_work_is_kept() {
    let hang = Plan {
        hang: true,
        ..Default::default()
    };
    let lost = |n| Plan {
        lost_after: Some(n),
        ..Default::default()
    };
    // Frame 21 uses the second swapchain.
    for (plan, reason) in [
        (hang, "failure vkWaitForFences timeout"),
        (lost(1), "failure vkWaitForFences result=-4"),
        (lost(21), "failure vkWaitForFences result=-4"),
    ] {
        let o = test(SHORT, plan);
        assert_eq!((o.code, o.failures()), (2, std::vec![reason]));
        assert!(o.driver.problems.is_empty(), "{:?}", o.driver.problems);
        let count = |kind| o.driver.live.iter().filter(|k| **k == kind).count();
        for (kind, n) in [
            ("Instance", 1),
            ("Device", 1),
            ("SurfaceKHR", 1),
            ("SwapchainKHR", 1),
            ("Framebuffer", 3),
            ("ImageView", 3),
            ("RenderPass", 2),
            ("Pipeline", 1),
            ("Fence", 1),
            ("CommandPool", 1),
            ("Buffer", 1),
            ("DeviceMemory", 1),
            ("Semaphore", 4),
        ] {
            assert_eq!(count(kind), n, "{kind}");
        }
    }
}

#[test]
fn suboptimal_swapchain_stops_cleanly() {
    let plan = Plan {
        suboptimal: Some(5),
        ..Default::default()
    };
    let o = test(SHORT, plan);
    assert!(o.code == -1 && o.clean());
    assert_eq!(o.driver.submissions, 6);
}

#[test]
fn wrong_pixels_are_found() {
    // The second probe of the fourth frame, and one pixel of the panel.
    for (corrupt, text) in [
        (
            3 * 3 + 1,
            "failure frame=3 pixel=1 expected=ff0300ff observed=ff0300fe",
        ),
        (40 * 3 + 3 + 1000, "failure overlay pass=0 x="),
    ] {
        let plan = Plan {
            corrupt: Some(corrupt),
            ..Default::default()
        };
        let o = test(SHORT, plan);
        assert!(o.code == -1 && o.clean());
        assert!(o.failures()[0].starts_with(text), "{:?}", o.failures());
    }
}

#[test]
fn unvalidated_display_modes_are_refused() {
    let plan = Plan {
        refresh: 120_000,
        ..Default::default()
    };
    let o = test(SHORT, plan);
    assert!(o.code == -1 && o.clean());
    assert_eq!(o.failures(), ["failure unsupported display modes"]);
}

#[test]
fn frames_do_not_allocate() {
    for stress in [false, true] {
        let o = test(Case { stress, ..SHORT }, Plan::default());
        let at = |text: &str| o.lines.iter().find(|l| l.0.starts_with(text)).unwrap().1;
        assert!(at("begin vkCreateDevice") < at("presentation setup=0"));
        // Before the replacement, and up to the end after it.
        assert_eq!(at("frame=0 op=6"), at("frame=19 op=6"));
        assert_eq!(at("frame=20 op=6"), at("frame=39 op=6"));
    }
}
