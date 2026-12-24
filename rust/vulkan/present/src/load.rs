// Copyright (C) 2026 Mihawk-99
// SPDX-License-Identifier: GPL-3.0-or-later
/// Work of one frame in the stress test. A layer covers the whole image, and
/// each draw covers a whole number of tiles.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Load {
    pub name: &'static str,
    pub grid: u32,
    pub draws: u32,
    pub layers: u32,
    pub loops: u32,
}

const fn load(name: &'static str, grid: u32, draws: u32, layers: u32, loops: u32) -> Load {
    assert!((grid * grid * layers).is_multiple_of(draws));
    Load {
        name,
        grid,
        draws,
        layers,
        loops,
    }
}

const LOADS: [Load; 12] = [
    load("base", 1, 1, 1, 0),
    load("calls64", 8, 64, 1, 0),
    load("calls256", 16, 256, 1, 0),
    load("mesh8k", 64, 1, 1, 0),
    load("mesh128k", 256, 1, 1, 0),
    load("mesh512k", 512, 1, 1, 0),
    load("blend4", 1, 4, 4, 0),
    load("blend16", 1, 16, 16, 0),
    load("blend32", 1, 32, 32, 0),
    load("math32", 1, 1, 1, 32),
    load("math128", 1, 1, 1, 128),
    load("mixed", 64, 128, 8, 32),
];

/// Nanoseconds that the CPU spent in each step of a frame.
#[derive(Clone, Copy, Default)]
pub struct Times {
    pub acquire: u64,
    pub record: u64,
    pub submit: u64,
    pub present: u64,
    pub wait: u64,
    pub verify: u64,
}

/// Three rounds over every load, one of the combined load, and one that makes
/// the combined load heavier until a window is slow.
pub struct Schedule {
    adaptive: Load,
    window: u64,
    peak: u64,
    hold: bool,
}

impl Schedule {
    pub const PASSES: u32 = 5;

    pub fn new() -> Self {
        Self {
            adaptive: Load {
                name: "adaptive",
                ..LOADS[11]
            },
            window: 0,
            peak: 0,
            hold: false,
        }
    }

    pub fn load(&self, pass: u32, frame: u32) -> Load {
        match pass {
            4 => self.adaptive,
            3 => LOADS[11],
            _ => LOADS[(frame / 50) as usize % LOADS.len()],
        }
    }

    /// Exclude FIFO acquisition and log I/O. Freeze the level after the first
    /// slow window, keeping all subsequent frames at the same workload.
    pub fn ramp(&mut self, pass: u32, frame: u32, times: &Times) {
        if pass != 4 || self.hold {
            return;
        }
        let cost = times.submit + times.present + times.wait;
        self.window += cost;
        self.peak = self.peak.max(cost);
        if !(frame + 1).is_multiple_of(30) {
            return;
        }
        if self.adaptive.loops == 1024 || self.window >= 1_000_000_000 || self.peak >= 80_000_000 {
            self.hold = true;
        } else {
            self.adaptive.loops *= 2;
        }
        self.window = 0;
        self.peak = 0;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn run(cost: impl Fn(u32) -> u64) -> std::vec::Vec<u32> {
        let mut s = Schedule::new();
        (0..600)
            .map(|frame| {
                let loops = s.load(4, frame).loops;
                let times = Times {
                    wait: cost(frame),
                    acquire: u64::MAX / 2,
                    ..Default::default()
                };
                s.ramp(4, frame, &times);
                loops
            })
            .collect()
    }

    #[test]
    fn doubles_until_the_limit() {
        let loops = run(|_| 1);
        assert_eq!((loops[29], loops[30], loops[599]), (32, 64, 1024));
    }

    #[test]
    fn holds_after_a_slow_window() {
        // One slow frame, and a slow window without any slow frame.
        let peak = run(|frame| if frame == 40 { 80_000_000 } else { 1 });
        assert_eq!((peak[59], peak[60], peak[599]), (64, 64, 64));
        let window = run(|_| 34_000_000);
        assert_eq!(window[599], 32);
    }

    #[test]
    fn rounds() {
        let s = Schedule::new();
        assert_eq!(s.load(0, 49).name, "base");
        assert_eq!(s.load(2, 599).name, "mixed");
        assert_eq!(s.load(3, 0).name, "mixed");
        assert_eq!(s.load(4, 0).name, "adaptive");
    }
}
