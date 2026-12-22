// Copyright (C) 2026 Mihawk-99
// SPDX-License-Identifier: GPL-3.0-or-later
use core::ffi::c_void;

type Step = unsafe extern "C" fn(*mut c_void, u32, u32, u64) -> i32;
const SUBOPTIMAL: i32 = 1_000_001_003;
#[repr(u32)]
enum Op {
    Acquire = 1,
    Record,
    Submit,
    Present,
    Wait,
    Verify,
    Replace,
}

/// # Safety
/// The caller lends an exclusive presentation context for synchronous calls.
/// The callback reports raw VkResult values and cannot unwind. Return 2
/// preserves all resources if the acquired semaphore or work may be pending.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn ps5vk_present(ctx: *mut c_void, step: Option<Step>) -> i32 {
    let Some(step) = step else { return -1 };
    if ctx.is_null() {
        return -1;
    }
    for frame in 0..600 {
        let call = |op: Op, timeout| unsafe { step(ctx, op as u32, frame, timeout) };
        if frame == 300 && call(Op::Replace, 0) != 0 {
            return -1;
        }
        let acquired = call(Op::Acquire, 2_000_000_000);
        if !matches!(acquired, 0 | SUBOPTIMAL) {
            return -1;
        }
        if call(Op::Record, 0) != 0 || call(Op::Submit, 0) != 0 {
            return 2;
        }
        let presented = call(Op::Present, 0);
        if call(Op::Wait, 5_000_000_000) != 0 {
            return 2;
        }
        if acquired != 0 || presented != 0 || call(Op::Verify, 0) != 0 {
            return -1;
        }
    }
    0
}
