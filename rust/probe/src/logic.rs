// Copyright (C) 2026 Mihawk-99
// SPDX-License-Identifier: GPL-3.0-or-later

pub fn increment(input: u32) -> u32 {
    input.wrapping_add(1)
}

#[test]
fn modular_increment() {
    assert_eq!(increment(41), 42);
    assert_eq!(increment(u32::MAX), 0);
}
