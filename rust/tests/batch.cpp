// Copyright (C) 2026 Mihawk-99
// SPDX-License-Identifier: GPL-3.0-or-later
#include "../bridge/batch.h"
#include <cassert>
#include <cstdio>
#include <cstring>

struct Mock
{
    unsigned count{}, fail{};
    uint32_t pixels[4096]{};
};
int32_t simulate(void *p, uint32_t op, uint32_t **mapped)
{
    auto &m = *static_cast<Mock *>(p);
    assert(op == ++m.count);
    if (op == m.fail)
        return -77;
    if (op == 6)
        *mapped = m.pixels;
    return 0;
}
int main()
{
    uint32_t cases[64]{}, diff[4]{}, reference[4096]{};
    auto parse = [&](const char *s) { return ps5vk_queue(s, std::strlen(s), cases); };
    assert(parse("buffer 4\r\nclear 123456ff\ntriangle 0000ffff") == 3);
    assert(cases[0] == 1 && cases[1] == 4 && cases[2] == 2 && cases[3] == 0xff563412 &&
           cases[4] == 3);
    assert(!parse("buffer 5") && !parse("buffer 0") && !parse("buffer 1048580"));
    assert(!parse("clear ffffff") && !parse("triangle zzzzzzzz") && !parse("all") && !parse(""));
    assert(!parse("buffer 4\nunknown"));
    uint32_t large[512]{};
    const char extra[] = "indexed 123456ff\ntexture 000000ff\ncompute 64";
    assert(ps5vk_queue256(extra, sizeof(extra) - 1, large) == 3);
    assert(large[0] == 4 && large[1] == 0xff563412 && large[2] == 5 && large[4] == 6 &&
           large[5] == 64);
    assert(!parse(extra));
    assert(!ps5vk_queue256(extra, sizeof(extra) - 1, nullptr));
    assert(!ps5vk_queue256("compute 0", 9, large));
    assert(!ps5vk_queue256("compute 65", 10, large));
    assert(!ps5vk_queue256("indexed 000000ff", 16, large));
    assert(ps5vk_image(nullptr, simulate, reference, diff) == -1);
    Mock ok{};
    assert(ps5vk_image(&ok, nullptr, reference, diff) == -1);
    assert(ps5vk_image(&ok, simulate, reference, diff) == 0 && ok.count == 6);
    for (unsigned i = 1; i <= 6; ++i)
    {
        Mock m{};
        m.fail = i;
        assert(ps5vk_image(&m, simulate, reference, diff) == (i == 5 ? 2 : -1) && m.count == i);
    }
    Mock wrong{};
    wrong.pixels[4095] = 7;
    assert(ps5vk_image(&wrong, simulate, reference, diff) == -1);
    assert(diff[0] == 4095 && !diff[1] && diff[2] == 7);
    std::puts("queue, image callbacks, six failures and last pixel OK");
}
