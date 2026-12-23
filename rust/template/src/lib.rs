// Copyright (C) 2026 Mihawk-99
// SPDX-License-Identifier: GPL-3.0-or-later
#![no_std]

use core::ffi::c_void;
use ps5vk_probe::ps5vk_compare;

type Step = unsafe extern "C" fn(*mut c_void, u32, u64, u64, *mut u64) -> i32;

/// Compare one coherent page against the preceding C++ transfer.
///
/// # Safety
/// The adapter lends a live context and a synchronous callback implementing
/// fill.h. The reference and diagnostic arrays are valid and disjoint until
/// return. On status 2 retain all submitted resources until process exit.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn vkr_reference(
    ctx: *mut c_void,
    step: Option<Step>,
    types: u32,
    reference: *const [u32; 1024],
    mismatch: *mut [u32; 3],
) -> i32 {
    unsafe { ps5vk_compare(ctx, step, types, 4096, reference.cast(), mismatch) }
}
