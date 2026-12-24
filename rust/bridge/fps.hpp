// Copyright (C) 2026 Mihawk-99
// SPDX-License-Identifier: GPL-3.0-or-later
#pragma once
#include <cstdint>
#include <cstdio>

// Frame rate from the time between presents. No Vulkan here, so the host tests
// cover the arithmetic and the picture without a driver.
struct FpsCounter
{
    static constexpr unsigned window = 30;
    bool ready{}, hasGpu{};
    unsigned fps{}, gpuTenths{};

    // A new round. The screen keeps the last value until the next window ends.
    void restart()
    {
        first = last = mark = slowest = gpuTotal = 0;
        intervals = gpuCount = 0;
        broken = false;
    }

    // Monotonic nanoseconds, taken after a successful present.
    void present(uint64_t now)
    {
        if (!now || now < last)
            broken = true;
        if (broken)
        {
            ready = false;
            return;
        }
        last = now;
        if (!first)
        {
            first = mark = now;
            return;
        }
        if (++intervals % window)
            return;
        const uint64_t span = now - mark;
        if (!span)
        {
            broken = true;
            ready = false;
            return;
        }
        mark = now;
        if (span > slowest)
            slowest = span;
        fps = unsigned((window * 1000000000ULL + span / 2) / span);
        hasGpu = gpuCount != 0;
        if (hasGpu)
            gpuTenths = unsigned((gpuTotal / gpuCount + 50000) / 100000);
        gpuTotal = gpuCount = 0;
        ready = true;
    }

    void gpu(uint64_t ns)
    {
        gpuTotal += ns;
        ++gpuCount;
    }

    bool valid() const
    {
        return !broken && slowest;
    }
    unsigned frames() const
    {
        return first ? intervals + 1 : 0;
    }
    double average() const
    {
        return intervals * 1e9 / double(last - first);
    }
    // The slowest complete window.
    double worst() const
    {
        return window * 1e9 / double(slowest);
    }

  private:
    uint64_t first{}, last{}, mark{}, slowest{}, gpuTotal{};
    unsigned intervals{}, gpuCount{};
    bool broken{};
};

// The panel is a grid of square cells: two empty cells around 5x7 characters.
struct FpsOverlay
{
    static constexpr unsigned maxLines = 2, maxText = 12, margin = 9;
    static constexpr unsigned maxColumns = 6 * maxText + 3, maxRows = 8 * maxLines + 3;
    static constexpr unsigned maxRuns = maxLines * maxText * 7 * 3;
    char line[maxLines][maxText + 1]{};
    unsigned lines{}, width{};

    // 5% margins and the same apparent size at every resolution.
    static constexpr unsigned scale(unsigned height)
    {
        return height < 360 ? 1 : height / 180;
    }

    void update(const FpsCounter &c)
    {
        lines = 1;
        int n = c.ready ? std::snprintf(line[0], sizeof(line[0]), "%u FPS",
                                        c.fps < 9999 ? c.fps : 9999)
                        : std::snprintf(line[0], sizeof(line[0]), "-- FPS");
        width = unsigned(n);
        if (!c.ready || !c.hasGpu)
            return;
        const unsigned t = c.gpuTenths < 9999 ? c.gpuTenths : 9999;
        n = std::snprintf(line[1], sizeof(line[1]), "GPU %u.%u MS", t / 10, t % 10);
        lines = 2;
        if (unsigned(n) > width)
            width = unsigned(n);
    }

    unsigned columns() const
    {
        return 6 * width + 3;
    }
    unsigned rows() const
    {
        return 8 * lines + 3;
    }

    bool lit(unsigned x, unsigned y) const
    {
        if (x < 2 || y < 2 || x >= columns() - 2 || y >= rows() - 2)
            return false;
        x -= 2;
        y -= 2;
        if (x % 6 == 5 || y % 8 == 7)
            return false;
        const char *s = line[y / 8];
        for (unsigned i = 0; i <= x / 6; ++i)
            if (!s[i])
                return false;
        return glyph(s[x / 6])[y % 8] >> (4 - x % 6) & 1;
    }

    // Horizontal runs of lit cells as (column, row, length).
    template <typename F> void runs(F emit) const
    {
        for (unsigned y = 0; y < rows(); ++y)
            for (unsigned x = 0; x < columns(); ++x)
            {
                unsigned n = 0;
                while (lit(x + n, y))
                    ++n;
                if (n)
                    emit(x, y, n);
                x += n;
            }
    }

  private:
    // Same shapes as the starter's bitmap font (src/demo_renderer.cpp).
    static const uint8_t *glyph(char c)
    {
        static constexpr char set[] = "0123456789FPSGUM.-";
        static constexpr uint8_t shape[][7]{
            {14, 17, 19, 21, 25, 17, 14}, {4, 12, 4, 4, 4, 4, 14},      {14, 17, 1, 2, 4, 8, 31},
            {30, 1, 1, 14, 1, 1, 30},     {2, 6, 10, 18, 31, 2, 2},     {31, 16, 16, 30, 1, 1, 30},
            {14, 16, 16, 30, 17, 17, 14}, {31, 1, 2, 4, 8, 8, 8},       {14, 17, 17, 14, 17, 17, 14},
            {14, 17, 17, 15, 1, 1, 14},   {31, 16, 16, 30, 16, 16, 16}, {30, 17, 17, 30, 16, 16, 16},
            {15, 16, 16, 14, 1, 1, 30},   {14, 17, 16, 23, 17, 17, 14}, {17, 17, 17, 17, 17, 17, 14},
            {17, 27, 21, 21, 17, 17, 17}, {0, 0, 0, 0, 0, 4, 4},        {0, 0, 0, 14, 0, 0, 0},
            {0, 0, 0, 0, 0, 0, 0}};
        unsigned i = 0;
        while (set[i] && set[i] != c)
            ++i;
        return shape[i];
    }
};
