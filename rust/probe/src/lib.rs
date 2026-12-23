// Copyright (C) 2026 Mihawk-99
// SPDX-License-Identifier: GPL-3.0-or-later

#![no_std]

mod batch;
mod fill;
mod logic;
mod present;
mod query;

pub use fill::ps5vk_compare;

/// Increment modulo 2^32.
#[unsafe(no_mangle)]
pub extern "C" fn ps5vk_rust_probe(input: u32) -> u32 {
    logic::increment(input)
}

/// Forward the input once to a non-null C callback that returns normally.
#[unsafe(no_mangle)]
pub extern "C" fn ps5vk_rust_callback(input: u32, callback: extern "C" fn(u32) -> u32) -> u32 {
    callback(input)
}

#[cfg(not(test))]
#[panic_handler]
fn panic(_: &core::panic::PanicInfo<'_>) -> ! {
    // No CRT or allocator dependency. Terminate with an invalid instruction.
    #[cfg(target_arch = "x86_64")]
    unsafe {
        core::arch::asm!("ud2", options(noreturn, nostack));
    }
    #[cfg(not(target_arch = "x86_64"))]
    loop {
        core::hint::spin_loop();
    }
}
