// Copyright (C) 2026 Mihawk-99
// SPDX-License-Identifier: GPL-3.0-or-later
use core::fmt::Write;
use ps5_vulkan::vk;

/// Frame rate from the time between presents.
#[derive(Default)]
pub struct Counter {
    pub ready: bool,
    pub fps: u32,
    pub gpu_tenths: Option<u32>,
    first: u64,
    last: u64,
    mark: u64,
    slowest: u64,
    intervals: u32,
    gpu_total: u64,
    gpu_count: u32,
    broken: bool,
}

impl Counter {
    /// Presents between two updates of the numbers.
    pub const WINDOW: u32 = 30;

    /// Start a round. The screen keeps the last value until the next window ends.
    pub fn restart(&mut self) {
        *self = Self {
            ready: self.ready,
            fps: self.fps,
            gpu_tenths: self.gpu_tenths,
            ..Self::default()
        };
    }

    /// Monotonic nanoseconds, taken after a successful present.
    pub fn present(&mut self, now: u64) {
        self.broken |= now == 0 || now < self.last;
        if self.broken {
            self.ready = false;
            return;
        }
        self.last = now;
        if self.first == 0 {
            self.first = now;
            self.mark = now;
            return;
        }
        self.intervals += 1;
        if !self.intervals.is_multiple_of(Self::WINDOW) {
            return;
        }
        let span = now - self.mark;
        if span == 0 {
            self.broken = true;
            self.ready = false;
            return;
        }
        self.mark = now;
        self.slowest = self.slowest.max(span);
        self.fps = ((u64::from(Self::WINDOW) * 1_000_000_000 + span / 2) / span) as u32;
        self.gpu_tenths = (self.gpu_count > 0)
            .then(|| ((self.gpu_total / u64::from(self.gpu_count) + 50_000) / 100_000) as u32);
        self.gpu_total = 0;
        self.gpu_count = 0;
        self.ready = true;
    }

    pub fn gpu(&mut self, ns: u64) {
        self.gpu_total += ns;
        self.gpu_count += 1;
    }

    pub fn valid(&self) -> bool {
        !self.broken && self.slowest > 0
    }

    pub fn frames(&self) -> u32 {
        if self.first == 0 {
            0
        } else {
            self.intervals + 1
        }
    }

    pub fn average(&self) -> f64 {
        f64::from(self.intervals) * 1e9 / (self.last - self.first) as f64
    }

    /// The slowest complete window.
    pub fn worst(&self) -> f64 {
        f64::from(Self::WINDOW) * 1e9 / self.slowest as f64
    }
}

#[derive(Clone, Copy, Default)]
struct Line {
    text: [u8; Overlay::MAX_TEXT],
    len: usize,
}

impl Write for Line {
    fn write_str(&mut self, s: &str) -> core::fmt::Result {
        let end = self.len + s.len();
        let room = self.text.get_mut(self.len..end).ok_or(core::fmt::Error)?;
        room.copy_from_slice(s.as_bytes());
        self.len = end;
        Ok(())
    }
}

impl Line {
    fn as_str(&self) -> &str {
        core::str::from_utf8(&self.text[..self.len]).unwrap_or("?")
    }
}

/// The panel is a grid of square cells: two empty cells around 5x7 characters.
#[derive(Default)]
pub struct Overlay {
    line: [Line; Self::MAX_LINES],
    lines: usize,
}

impl Overlay {
    const MAX_LINES: usize = 2;
    const MAX_TEXT: usize = 12;
    pub const MARGIN: u32 = 9;
    pub const MAX_COLUMNS: u32 = 6 * Self::MAX_TEXT as u32 + 3;
    pub const MAX_ROWS: u32 = 8 * Self::MAX_LINES as u32 + 3;
    pub const MAX_RUNS: usize = Self::MAX_LINES * Self::MAX_TEXT * 7 * 3;

    /// 5% margins and the same apparent size at every resolution.
    pub fn scale(height: u32) -> u32 {
        (height / 180).max(1)
    }

    pub fn update(&mut self, counter: &Counter) {
        *self = Self::default();
        self.lines = 1;
        // The longest texts fit.
        let _ = if counter.ready {
            write!(self.line[0], "{} FPS", counter.fps.min(9999))
        } else {
            write!(self.line[0], "-- FPS")
        };
        if let (true, Some(tenths)) = (counter.ready, counter.gpu_tenths) {
            let t = tenths.min(9999);
            let _ = write!(self.line[1], "GPU {}.{} MS", t / 10, t % 10);
            self.lines = 2;
        }
    }

    /// The text, one entry per line.
    pub fn text(&self) -> (&str, Option<&str>) {
        (
            self.line[0].as_str(),
            (self.lines > 1).then(|| self.line[1].as_str()),
        )
    }

    pub fn columns(&self) -> u32 {
        6 * self.line[0].len.max(self.line[1].len) as u32 + 3
    }

    pub fn rows(&self) -> u32 {
        8 * self.lines as u32 + 3
    }

    pub fn lit(&self, x: u32, y: u32) -> bool {
        if x < 2 || y < 2 || x >= self.columns() - 2 || y >= self.rows() - 2 {
            return false;
        }
        let (x, y) = (x - 2, y - 2);
        if x % 6 == 5 || y % 8 == 7 {
            return false;
        }
        let line = &self.line[(y / 8) as usize];
        let Some(&c) = line.text[..line.len].get((x / 6) as usize) else {
            return false;
        };
        glyph(c)[(y % 8) as usize] >> (4 - x % 6) & 1 != 0
    }

    /// Horizontal runs of lit cells as (column, row, length).
    pub fn runs(&self, mut emit: impl FnMut(u32, u32, u32)) {
        for y in 0..self.rows() {
            let mut x = 0;
            while x < self.columns() {
                let mut n = 0;
                while self.lit(x + n, y) {
                    n += 1;
                }
                if n > 0 {
                    emit(x, y, n);
                }
                x += n + 1;
            }
        }
    }

    /// Where the panel goes on an image of this height, in pixels.
    pub fn area(&self, height: u32) -> vk::Rect2D {
        let cell = Self::scale(height);
        let origin = (Self::MARGIN * cell) as i32;
        vk::Rect2D {
            offset: vk::Offset2D {
                x: origin,
                y: origin,
            },
            extent: vk::Extent2D {
                width: self.columns() * cell,
                height: self.rows() * cell,
            },
        }
    }
}

/// Same shapes as the starter's bitmap font (src/demo_renderer.cpp).
fn glyph(c: u8) -> [u8; 7] {
    match c {
        b'0' => [14, 17, 19, 21, 25, 17, 14],
        b'1' => [4, 12, 4, 4, 4, 4, 14],
        b'2' => [14, 17, 1, 2, 4, 8, 31],
        b'3' => [30, 1, 1, 14, 1, 1, 30],
        b'4' => [2, 6, 10, 18, 31, 2, 2],
        b'5' => [31, 16, 16, 30, 1, 1, 30],
        b'6' => [14, 16, 16, 30, 17, 17, 14],
        b'7' => [31, 1, 2, 4, 8, 8, 8],
        b'8' => [14, 17, 17, 14, 17, 17, 14],
        b'9' => [14, 17, 17, 15, 1, 1, 14],
        b'F' => [31, 16, 16, 30, 16, 16, 16],
        b'P' => [30, 17, 17, 30, 16, 16, 16],
        b'S' => [15, 16, 16, 14, 1, 1, 30],
        b'G' => [14, 17, 16, 23, 17, 17, 14],
        b'U' => [17, 17, 17, 17, 17, 17, 14],
        b'M' => [17, 27, 21, 21, 17, 17, 17],
        b'.' => [0, 0, 0, 0, 0, 4, 4],
        b'-' => [0, 0, 0, 14, 0, 0, 0],
        _ => [0; 7],
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::string::String;

    const MS: u64 = 1_000_000;

    #[test]
    fn windows() {
        let mut c = Counter::default();
        let mut t = 5 * MS;
        let mut step = |c: &mut Counter, n: u32, ms: u64| {
            for _ in 0..n {
                t += ms * MS;
                c.present(t);
            }
        };
        step(&mut c, 30, 20);
        assert!(!c.ready, "29 intervals are not a window");
        step(&mut c, 1, 20);
        assert_eq!((c.ready, c.fps, c.gpu_tenths), (true, 50, None));
        // A slow window becomes the worst one. A partial window never does.
        step(&mut c, 30, 40);
        assert_eq!(c.fps, 25);
        step(&mut c, 29, 1000);
        assert!(c.fps == 25 && c.valid() && c.frames() == 90);
        assert!((c.worst() - 25.0).abs() < 1e-9);
        assert!((c.average() - 89.0 / 30.8).abs() < 1e-9);
        // A new round measures from zero and keeps the text on the screen.
        c.restart();
        assert!(c.ready && c.fps == 25 && !c.valid());
        step(&mut c, 1, 9000);
        step(&mut c, 30, 10);
        assert!(c.fps == 100 && (c.worst() - 100.0).abs() < 1e-9);
    }

    #[test]
    fn rounding_and_gpu() {
        let mut c = Counter::default();
        let mut t = 1;
        c.present(t);
        for i in 0..30 {
            c.gpu(12 * MS + if i % 2 == 0 { 900_000 } else { 0 });
            t += 16_683_350; // 59.94 Hz
            c.present(t);
        }
        assert_eq!((c.fps, c.gpu_tenths), (60, Some(125))); // 12.45 ms rounds up
    }

    #[test]
    fn broken_clock() {
        for bad in [0, 4] {
            let mut c = Counter::default();
            c.present(5);
            c.present(bad);
            (100..140).for_each(|t| c.present(t));
            assert!(!c.valid() && !c.ready);
        }
        let mut still = Counter::default();
        (0..31).for_each(|_| still.present(7));
        assert!(!still.valid() && !still.ready);
    }

    fn picture(o: &Overlay) -> String {
        let row = |y| (0..o.columns()).map(move |x| if o.lit(x, y) { '#' } else { '.' });
        (0..o.rows()).flat_map(|y| row(y).chain(['\n'])).collect()
    }

    // The picture is the one that rust/tests/fps.cpp expects from the C++ panel.
    #[test]
    fn text() {
        let mut o = Overlay::default();
        let mut c = Counter::default();
        o.update(&c);
        assert_eq!(o.text(), ("-- FPS", None));
        (c.ready, c.fps) = (true, 60);
        o.update(&c);
        assert_eq!(o.text(), ("60 FPS", None));
        assert_eq!(
            picture(&o),
            ".......................................\n\
             .......................................\n\
             ...###...###........#####.####...####..\n\
             ..#.....#...#.......#.....#...#.#......\n\
             ..#.....#..##.......#.....#...#.#......\n\
             ..####..#.#.#.......####..####...###...\n\
             ..#...#.##..#.......#.....#.........#..\n\
             ..#...#.#...#.......#.....#.........#..\n\
             ...###...###........#.....#.....####...\n\
             .......................................\n\
             .......................................\n"
        );
        c.gpu_tenths = Some(124);
        o.update(&c);
        assert_eq!(o.text(), ("60 FPS", Some("GPU 12.4 MS")));
        assert_eq!((o.columns(), o.rows()), (6 * 11 + 3, 19));
        (c.fps, c.gpu_tenths) = (1_234_567, Some(1_234_567));
        o.update(&c);
        assert_eq!(o.text(), ("9999 FPS", Some("GPU 999.9 MS")));
        assert_eq!(
            (o.columns(), o.rows()),
            (Overlay::MAX_COLUMNS, Overlay::MAX_ROWS)
        );
    }

    // The rectangles sent to the driver must paint exactly the lit cells.
    #[test]
    fn rectangles() {
        let mut o = Overlay::default();
        for fps in [0, 17, 60, 120, 2345, 6789] {
            o.update(&Counter {
                ready: true,
                fps,
                gpu_tenths: Some(fps * 3),
                ..Default::default()
            });
            let mut painted = std::collections::BTreeSet::new();
            let mut count = 0;
            o.runs(|x, y, n| {
                count += 1;
                for i in 0..n {
                    assert!(painted.insert((x + i, y)));
                }
            });
            assert!((1..=Overlay::MAX_RUNS).contains(&count));
            for y in 0..o.rows() {
                for x in 0..o.columns() {
                    assert_eq!(painted.contains(&(x, y)), o.lit(x, y));
                }
            }
        }
    }

    // The panel must fit and leave the three verified pixels alone.
    #[test]
    fn placement() {
        for (w, h, scale) in [(320, 180, 1), (1920, 1080, 6), (3840, 2160, 12)] {
            assert_eq!(Overlay::scale(h), scale);
            let origin = Overlay::MARGIN * scale;
            assert!(origin > 0 && origin + Overlay::MAX_COLUMNS * scale < w / 2);
            assert!(origin + Overlay::MAX_ROWS * scale < h / 2);
        }
        assert_eq!(Overlay::scale(64), 1);
    }
}
