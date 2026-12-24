// Copyright (C) 2026 Mihawk-99
// SPDX-License-Identifier: GPL-3.0-or-later
#include "../bridge/fps.hpp"
#include <cassert>
#include <cmath>
#include <string>

constexpr uint64_t ms = 1000000;

static std::string picture(const FpsOverlay &o)
{
    std::string out;
    for (unsigned y = 0; y < o.rows(); ++y, out += '\n')
        for (unsigned x = 0; x < o.columns(); ++x)
            out += o.lit(x, y) ? '#' : '.';
    return out;
}

static void counts()
{
    FpsCounter c{};
    uint64_t t = 5 * ms;
    c.present(t);
    for (unsigned i = 1; i < 30; ++i)
        c.present(t += 20 * ms);
    assert(!c.ready); // 29 intervals are not a window
    c.present(t += 20 * ms);
    assert(c.ready && c.fps == 50 && !c.gpuTenths);
    // A slow window becomes the worst one. A partial window never does.
    for (unsigned i = 0; i < 30; ++i)
        c.present(t += 40 * ms);
    assert(c.fps == 25);
    for (unsigned i = 0; i < 29; ++i)
        c.present(t += 1000 * ms);
    assert(c.fps == 25 && c.valid());
    assert(std::fabs(c.worst() - 25.0) < 1e-9);
    assert(std::fabs(c.average() - 89.0 / 30.8) < 1e-9);
    // A new round measures from zero and keeps the text on the screen.
    c.restart();
    assert(c.ready && c.fps == 25 && !c.valid());
    c.present(t += 9000 * ms);
    for (unsigned i = 0; i < 30; ++i)
        c.present(t += 10 * ms);
    assert(c.fps == 100 && std::fabs(c.worst() - 100.0) < 1e-9);
}

static void rounding_and_gpu()
{
    FpsCounter c{};
    uint64_t t = 1;
    c.present(t);
    for (unsigned i = 0; i < 30; ++i)
    {
        c.gpu(i % 2 ? 12 * ms : 12 * ms + 900000);
        c.present(t += 16683350); // 59.94 Hz
    }
    assert(c.fps == 60 && c.gpuTenths == 125); // 12.45 ms rounds up
    for (unsigned i = 0; i < 30; ++i)
    {
        c.gpu(1);
        c.present(t += 16683350);
    }
    assert(c.gpuTenths == 0 && c.hasGpu);
}

static void bad_clock()
{
    for (uint64_t bad : {uint64_t(0), uint64_t(4)})
    {
        FpsCounter c{};
        c.present(5);
        c.present(bad);
        for (unsigned i = 0; i < 40; ++i)
            c.present(100 + i);
        assert(!c.valid() && !c.ready);
    }
    FpsCounter still{};
    for (unsigned i = 0; i < 31; ++i)
        still.present(7);
    assert(!still.valid() && !still.ready); // never divide by zero
}

static void text()
{
    FpsOverlay o{};
    FpsCounter c{};
    o.update(c);
    assert(std::string(o.line[0]) == "-- FPS" && o.lines == 1);
    c.ready = true;
    c.fps = 60;
    o.update(c);
    assert(std::string(o.line[0]) == "60 FPS" && o.lines == 1);
    assert(picture(o) == ".......................................\n"
                         ".......................................\n"
                         "...###...###........#####.####...####..\n"
                         "..#.....#...#.......#.....#...#.#......\n"
                         "..#.....#..##.......#.....#...#.#......\n"
                         "..####..#.#.#.......####..####...###...\n"
                         "..#...#.##..#.......#.....#.........#..\n"
                         "..#...#.#...#.......#.....#.........#..\n"
                         "...###...###........#.....#.....####...\n"
                         ".......................................\n"
                         ".......................................\n");
    c.hasGpu = true;
    c.gpuTenths = 124;
    o.update(c);
    assert(std::string(o.line[1]) == "GPU 12.4 MS" && o.lines == 2);
    assert(o.columns() == 6 * 11 + 3 && o.rows() == 19);
    c.fps = 1234567;
    c.gpuTenths = 1234567;
    o.update(c);
    assert(std::string(o.line[0]) == "9999 FPS" && std::string(o.line[1]) == "GPU 999.9 MS");
    assert(o.columns() == FpsOverlay::maxColumns && o.rows() == FpsOverlay::maxRows);
}

// The rectangles sent to the driver must paint exactly the lit cells.
static void rectangles()
{
    FpsCounter c{};
    c.ready = c.hasGpu = true;
    FpsOverlay o{};
    for (unsigned fps : {0u, 17u, 60u, 120u, 2345u, 6789u})
    {
        c.fps = fps;
        c.gpuTenths = fps * 3;
        o.update(c);
        unsigned count = 0;
        bool painted[FpsOverlay::maxRows][FpsOverlay::maxColumns]{};
        o.runs([&](unsigned x, unsigned y, unsigned w) {
            ++count;
            assert(w && x + w <= o.columns() && y < o.rows());
            for (unsigned i = 0; i < w; ++i)
            {
                assert(!painted[y][x + i]);
                painted[y][x + i] = true;
            }
        });
        assert(count && count <= FpsOverlay::maxRuns);
        for (unsigned y = 0; y < o.rows(); ++y)
            for (unsigned x = 0; x < o.columns(); ++x)
                assert(painted[y][x] == o.lit(x, y));
    }
}

// The panel must fit and leave the three verified pixels alone.
static void placement()
{
    const unsigned sizes[][3]{{320, 180, 1}, {1920, 1080, 6}, {3840, 2160, 12}, {64, 64, 1}};
    for (auto &s : sizes)
    {
        const unsigned scale = FpsOverlay::scale(s[1]), origin = FpsOverlay::margin * scale;
        assert(scale == s[2]);
        if (s[1] < 180)
            continue;
        assert(origin > 0 && origin + FpsOverlay::maxColumns * scale < s[0] / 2);
        assert(origin + FpsOverlay::maxRows * scale < s[1] / 2);
    }
}

int main()
{
    counts();
    rounding_and_gpu();
    bad_clock();
    text();
    rectangles();
    placement();
    std::puts("FPS windows, worst window, GPU average, clock errors, text and placement OK");
}
