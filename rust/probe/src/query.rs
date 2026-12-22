// Copyright (C) 2026 Mihawk-99
// SPDX-License-Identifier: GPL-3.0-or-later

use ps5_vulkan_sys::{Family, GetFamilies, GetProperties, LAYOUT, PhysicalDevice, Properties};

/// Return one layout entry or a sentinel beyond the last entry.
#[unsafe(no_mangle)]
pub extern "C" fn ps5vk_layout(index: usize) -> usize {
    LAYOUT.get(index).copied().unwrap_or(usize::MAX)
}

/// Return the API version read from the driver, or zero for invalid arguments.
///
/// # Safety
/// The caller checks the layout first and lends a live handle, matching ICD
/// function and exclusive writable output for this synchronous call.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn ps5vk_properties(
    device: PhysicalDevice,
    query: Option<GetProperties>,
    out: *mut Properties,
) -> u32 {
    let Some(query) = query else { return 0 };
    if device.is_null() || out.is_null() {
        return 0;
    }
    unsafe {
        query(device, out);
        (*out).api
    }
}

/// Return the number of families written, or zero on a count mismatch or bad input.
///
/// # Safety
/// The handle and function must belong to the same live ICD. After layout
/// validation the caller lends exclusive space for exactly capacity entries.
/// Neither the handle nor the buffer is retained.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn ps5vk_families(
    device: PhysicalDevice,
    query: Option<GetFamilies>,
    out: *mut Family,
    capacity: u32,
) -> u32 {
    let Some(query) = query else { return 0 };
    if device.is_null() || out.is_null() || capacity == 0 {
        return 0;
    }
    let mut count = 0;
    unsafe { query(device, &mut count, core::ptr::null_mut()) };
    if count != capacity {
        return 0;
    }
    unsafe { query(device, &mut count, out) };
    count
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn layout_end_and_missing_functions() {
        assert_eq!(ps5vk_layout(LAYOUT.len()), usize::MAX);
        assert_eq!(ps5vk_layout(usize::MAX), usize::MAX);
        unsafe {
            assert_eq!(
                ps5vk_properties(core::ptr::null_mut(), None, core::ptr::null_mut()),
                0
            );
            assert_eq!(
                ps5vk_families(core::ptr::null_mut(), None, core::ptr::null_mut(), 0),
                0
            );
        }
    }
}
