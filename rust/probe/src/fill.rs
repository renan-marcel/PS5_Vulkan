// Copyright (C) 2026 Mihawk-99
// SPDX-License-Identifier: GPL-3.0-or-later
use core::ffi::c_void;

type Step = unsafe extern "C" fn(*mut c_void, u32, u64, u64, *mut u64) -> i32;
// Keep in sync with bridge/fill.h. The C++ fault test exercises both sides.
const BUFFER: u32 = 0;
const REQUIREMENTS: u32 = 1;
const ALLOCATE: u32 = 2;
const BIND: u32 = 3;
const POOL: u32 = 4;
const COMMAND: u32 = 5;
const BEGIN: u32 = 6;
const FILL: u32 = 7;
const BARRIER: u32 = 8;
const COPY: u32 = 9;
const HOST_BARRIER: u32 = 10;
const END: u32 = 11;
const FENCE: u32 = 12;
const SUBMIT: u32 = 13;
const WAIT: u32 = 14;
const MAP: u32 = 15;
const UNMAP: u32 = 16;
const DROP_FENCE: u32 = 17;
const DROP_POOL: u32 = 18;
const SRC_BUFFER: u32 = 19;
const DST_BUFFER: u32 = 20;
const SRC_MEMORY: u32 = 21;
const DST_MEMORY: u32 = 22;
const SIZE: u64 = 4096;
const OFFSET: u64 = 4;
const PATTERN: u32 = 0xa55ac33c;

fn range(offset: u64, size: u64, capacity: u64) -> bool {
    offset.is_multiple_of(4)
        && size != 0
        && size.is_multiple_of(4)
        && offset.checked_add(size).is_some_and(|end| end <= capacity)
}

struct Probe {
    ctx: *mut c_void,
    step: Step,
    live: u32,
    pending: bool,
    io: [u64; 3],
}
impl Probe {
    fn call(&mut self, op: u32, a: u64, b: u64) -> Result<(), ()> {
        let rc = unsafe { (self.step)(self.ctx, op, a, b, self.io.as_mut_ptr()) };
        if rc != 0 {
            return Err(());
        }
        Ok(())
    }
    fn acquire(&mut self, op: u32, a: u64, b: u64, release: u32) -> Result<(), ()> {
        self.call(op, a, b)?;
        self.live |= 1 << release;
        Ok(())
    }
    fn run(
        &mut self,
        types: u32,
        size: u64,
        reference: Option<&[u32]>,
        mismatch: &mut [u32; 3],
    ) -> Result<(), ()> {
        if !range(OFFSET, size, 1048576 + OFFSET) {
            return Err(());
        }
        for i in 0..2u32 {
            let capacity = size + u64::from(i) * OFFSET;
            self.acquire(
                BUFFER,
                i.into(),
                capacity,
                if i == 0 { SRC_BUFFER } else { DST_BUFFER },
            )?;
            self.call(REQUIREMENTS, i.into(), 0)?;
            let [bytes, alignment, bits] = self.io;
            let allowed = types & bits as u32;
            // Dedicated allocation bound at zero, always aligned.
            if bytes < capacity || !alignment.is_power_of_two() || allowed == 0 {
                return Err(());
            }
            self.acquire(
                ALLOCATE,
                i.into(),
                allowed.trailing_zeros().into(),
                if i == 0 { SRC_MEMORY } else { DST_MEMORY },
            )?;
            self.call(BIND, i.into(), 0)?;
        }
        self.acquire(POOL, 0, 0, DROP_POOL)?;
        self.call(COMMAND, 0, 0)?;
        self.call(BEGIN, 0, 0)?;
        self.call(FILL, size, PATTERN.into())?;
        self.call(BARRIER, 0, 0)?;
        self.call(COPY, OFFSET, size)?;
        self.call(HOST_BARRIER, 0, 0)?;
        self.call(END, 0, 0)?;
        self.acquire(FENCE, 0, 0, DROP_FENCE)?;
        self.call(SUBMIT, 0, 0)?;
        self.pending = true;
        self.call(WAIT, 5_000_000_000, 0)?;
        self.pending = false;
        self.acquire(MAP, 0, size + OFFSET, UNMAP)?;
        let base = self.io[0] as *const u32;
        if base.is_null() || !base.is_aligned() {
            return Err(());
        }
        for (index, byte) in (OFFSET..OFFSET + size).step_by(4).enumerate() {
            let word = unsafe { base.add((byte / 4) as usize).read_volatile() };
            let expected = reference
                .and_then(|r| r.get(index))
                .copied()
                .unwrap_or(PATTERN);
            if word != expected {
                *mismatch = [byte as u32, expected, word];
                return Err(());
            }
        }
        Ok(())
    }
}

/// # Safety
/// The caller lends a live, exclusive context and three writable u32s.
/// A successful MAP guarantees readable coherent storage until UNMAP.
/// Return 2 retains the entire device and instance after an inconclusive wait.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn ps5vk_fill(
    ctx: *mut c_void,
    step: Option<Step>,
    types: u32,
    mismatch: *mut [u32; 3],
) -> i32 {
    unsafe { execute(ctx, step, types, SIZE, None, mismatch) }
}

/// Compare against a separate completed C++ readback.
/// # Safety
/// Same contract as ps5vk_fill. The reference must remain readable for
/// bytes/4 words and must not alias the context or diagnostic output.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn ps5vk_compare(
    ctx: *mut c_void,
    step: Option<Step>,
    types: u32,
    bytes: u32,
    reference: *const u32,
    mismatch: *mut [u32; 3],
) -> i32 {
    if reference.is_null() || !(4..=1048576).contains(&bytes) || !bytes.is_multiple_of(4) {
        return -1;
    }
    let words = unsafe { core::slice::from_raw_parts(reference, (bytes / 4) as usize) };
    unsafe { execute(ctx, step, types, bytes.into(), Some(words), mismatch) }
}

unsafe fn execute(
    ctx: *mut c_void,
    step: Option<Step>,
    types: u32,
    size: u64,
    reference: Option<&[u32]>,
    mismatch: *mut [u32; 3],
) -> i32 {
    let Some(step) = step else { return -1 };
    if ctx.is_null() || mismatch.is_null() || types == 0 {
        return -1;
    }
    let mut p = Probe {
        ctx,
        step,
        live: 0,
        pending: false,
        io: [0; 3],
    };
    let mut ok = p
        .run(types, size, reference, unsafe { &mut *mismatch })
        .is_ok();
    if p.pending {
        return 2;
    }
    for op in UNMAP..=DST_MEMORY {
        if p.live & (1 << op) != 0 && p.call(op, 0, 0).is_err() {
            ok = false
        }
    }
    if ok { 0 } else { -1 }
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn transfer_bounds() {
        assert!(range(0, 4, 4));
        assert!(range(4, 4, 8));
        assert!(!range(1, 4, 8));
        assert!(!range(4, 4, 7));
        assert!(!range(0, 0, 4));
        assert!(!range(u64::MAX - 3, 4, u64::MAX));
    }
}
