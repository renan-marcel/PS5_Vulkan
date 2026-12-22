// Copyright (C) 2026 Mihawk-99
// SPDX-License-Identifier: GPL-3.0-or-later
use core::{ffi::c_void, ptr, slice};

fn number(bytes: &[u8], base: u32) -> Option<u32> {
    bytes.iter().try_fold(0u32, |v, &b| {
        v.checked_mul(base)?
            .checked_add(char::from(b).to_digit(base)?)
    })
}

fn parse(text: &[u8], out: &mut [u32]) -> Option<u32> {
    let mut n = 0;
    for line in text
        .split(|&b| b == b'\n')
        .map(<[u8]>::trim_ascii)
        .filter(|s| !s.is_empty())
    {
        let mut fields = line.split(|&b| b == b' ');
        let kind = fields.next()?;
        let value = fields.next()?;
        if fields.next().is_some() {
            return None;
        }
        let pair = match kind {
            b"buffer" => {
                let size = number(value, 10)?;
                if !(4..=1048576).contains(&size) || size % 4 != 0 {
                    return None;
                }
                [1, size]
            }
            b"clear" | b"triangle" if value.len() == 8 => {
                let rgba = number(value, 16)?.swap_bytes();
                if kind == b"triangle" && rgba == 0xff0000ff {
                    return None;
                }
                [if kind == b"clear" { 2 } else { 3 }, rgba]
            }
            b"indexed" | b"texture" if out.len() == 512 && value.len() == 8 => {
                let rgba = number(value, 16)?.swap_bytes();
                if kind == b"indexed" && rgba == 0xff000000 {
                    return None;
                }
                [if kind == b"indexed" { 4 } else { 5 }, rgba]
            }
            b"compute" if out.len() == 512 => {
                let groups = number(value, 10)?;
                if !(1..=64).contains(&groups) {
                    return None;
                }
                [6, groups]
            }
            _ => return None,
        };
        out.get_mut(n..n + 2)?.copy_from_slice(&pair);
        n += 2;
    }
    Some((n / 2) as u32)
}

/// # Safety
/// The input lends len bytes, out lends 64 disjoint writable u32s.
/// Count zero rejects the entire queue, including a malformed suffix.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn ps5vk_queue(data: *const u8, len: usize, out: *mut [u32; 64]) -> u32 {
    if data.is_null() || out.is_null() || len > 2048 {
        return 0;
    }
    let text = unsafe { slice::from_raw_parts(data, len) };
    parse(text, unsafe { &mut *out }).unwrap_or(0)
}

/// # Safety
/// The input lends len bytes, out lends 512 disjoint writable u32s.
/// Keep the original 64-word ABI separate for the installed runner.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn ps5vk_queue256(data: *const u8, len: usize, out: *mut [u32; 512]) -> u32 {
    if data.is_null() || out.is_null() || len > 8192 {
        return 0;
    }
    let text = unsafe { slice::from_raw_parts(data, len) };
    parse(text, unsafe { &mut *out }).unwrap_or(0)
}

type ImageStep = unsafe extern "C" fn(*mut c_void, u32, *mut *mut u32) -> i32;

/// # Safety
/// ctx owns a fresh adapter. MAP lends 4096 coherent pixels until caller
/// cleanup. reference is a disjoint completed control and diff has four words.
/// A failed WAIT returns 2, requiring retention of all parent resources.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn ps5vk_image(
    ctx: *mut c_void,
    step: Option<ImageStep>,
    reference: *const [u32; 4096],
    diff: *mut [u32; 4],
) -> i32 {
    let Some(step) = step else { return -1 };
    if ctx.is_null() || reference.is_null() || diff.is_null() {
        return -1;
    }
    let mut mapped = ptr::null_mut();
    // Resources, render state, record, submit, wait, map.
    for op in 1..=6 {
        if unsafe { step(ctx, op, &mut mapped) } != 0 {
            return if op == 5 { 2 } else { -1 };
        }
    }
    if mapped.is_null() || !mapped.is_aligned() {
        return -1;
    }
    let mut hash = 2166136261u32;
    for (index, &expected) in unsafe { &*reference }.iter().enumerate() {
        let pixel = unsafe { mapped.add(index).read_volatile() };
        if pixel != expected {
            unsafe { *diff = [index as u32, expected, pixel, 0] };
            return -1;
        }
        for b in pixel.to_le_bytes() {
            hash = (hash ^ u32::from(b)).wrapping_mul(16777619)
        }
    }
    unsafe { *diff = [u32::MAX, 0, 0, hash] };
    0
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn bounded_queue() {
        let mut out = [0; 64];
        assert_eq!(parse(&b"buffer 4\n".repeat(32), &mut out), Some(32));
        assert_eq!(parse(&b"buffer 4\n".repeat(33), &mut out), None);
        let mut extended = [0; 512];
        assert_eq!(parse(&b"compute 1\n".repeat(256), &mut extended), Some(256));
        assert_eq!(parse(&b"compute 1\n".repeat(257), &mut extended), None);
        assert_eq!(parse(b"triangle ff0000ff", &mut out), None);
    }
}
