// Copyright (C) 2026 Mihawk-99
// SPDX-License-Identifier: GPL-3.0-or-later

#![no_std]

// Vulkan core header from PS5_Mesa 1ba9874f, x86-64. Only the fields used
// by the query probe are interpreted. Validate against the actual C++ ABI
// before invoking any function pointer.
use core::ffi::{c_char, c_void};
use core::mem::{align_of, offset_of, size_of};

pub type PhysicalDevice = *mut c_void;
pub type GetProperties = unsafe extern "system" fn(PhysicalDevice, *mut Properties);
pub type GetFamilies = unsafe extern "system" fn(PhysicalDevice, *mut u32, *mut Family);

#[repr(C)]
pub struct Properties {
    pub api: u32,
    pub driver: u32,
    pub vendor: u32,
    pub device: u32,
    pub kind: i32,
    pub name: [c_char; 256],
    pub uuid: [u8; 16],
    limits: [u64; 63],
    sparse: [u32; 5],
}

#[repr(C)]
pub struct Family {
    pub flags: u32,
    pub count: u32,
    pub timestamp_bits: u32,
    pub granularity: [u32; 3],
}

pub const LAYOUT: &[usize] = &[
    size_of::<PhysicalDevice>(),
    align_of::<PhysicalDevice>(),
    size_of::<Properties>(),
    align_of::<Properties>(),
    offset_of!(Properties, api),
    offset_of!(Properties, driver),
    offset_of!(Properties, vendor),
    offset_of!(Properties, device),
    offset_of!(Properties, kind),
    offset_of!(Properties, name),
    offset_of!(Properties, uuid),
    offset_of!(Properties, limits),
    offset_of!(Properties, sparse),
    size_of::<Family>(),
    align_of::<Family>(),
    offset_of!(Family, flags),
    offset_of!(Family, count),
    offset_of!(Family, timestamp_bits),
    offset_of!(Family, granularity),
];

const _: () = assert!(size_of::<Properties>() == 824 && size_of::<Family>() == 24);
