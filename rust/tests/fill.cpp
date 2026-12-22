// Copyright (C) 2026 Mihawk-99
// SPDX-License-Identifier: GPL-3.0-or-later
#include "../bridge/fill.h"
#include "../bridge/control.hpp"
#include <cassert>
#include <cstdio>
#include <initializer_list>

struct Fake
{
    unsigned size{4096}, calls{}, fail{}, live{}, reads{};
    uint32_t words[1025]{};
    bool corrupt{}, pending{}, cleanup_error{};
};

static int32_t step(void *p, uint32_t op, uint64_t a, uint64_t b, uint64_t *out)
{
    auto &f = *static_cast<Fake *>(p);
    if (op >= UNMAP)
    {
        assert(!f.pending);
        unsigned bit = 1u << (op - UNMAP);
        assert(f.live & bit);
        f.live ^= bit;
        if (f.cleanup_error && op == DROP_FENCE)
            return -777;
        return 0;
    }
    if (++f.calls == f.fail)
        return op == WAIT ? 2 : -777;
    switch (op)
    {
    case BUFFER:
        f.live |= 1u << (SRC_BUFFER - UNMAP + a);
        break;
    case REQUIREMENTS:
        out[0] = 4100;
        out[1] = 4;
        out[2] = 6;
        break;
    case ALLOCATE:
        assert(b == 2 && out[0] == 4100);
        f.live |= 1u << (SRC_MEMORY - UNMAP + a);
        break;
    case POOL:
        f.live |= 1u << (DROP_POOL - UNMAP);
        break;
    case FENCE:
        f.live |= 1u << (DROP_FENCE - UNMAP);
        break;
    case FILL:
        assert(a == f.size && b == 0xa55ac33c);
        break;
    case COPY:
        assert(a == 4 && b == f.size);
        break;
    case SUBMIT:
        f.pending = true;
        break;
    case WAIT:
        assert(f.pending && a == 5000000000);
        f.pending = false;
        break;
    case MAP:
        assert(!f.pending);
        ++f.reads;
        f.live |= 1;
        for (int i = 1; i <= 1024; ++i)
            f.words[i] = 0xa55ac33c;
        if (f.corrupt)
            f.words[1024] = 1;
        out[0] = reinterpret_cast<uintptr_t>(f.words);
        break;
    }
    return 0;
}

int main()
{
    uint32_t reference[1024]{}, diff[3]{};
    Fake minimum{4};
    assert(control(&minimum, step, 4, 4, reference, diff) == 0 && !minimum.live);
    assert(reference[0] == 0xa55ac33c && !reference[1]);
    Fake rust_min{4};
    for (unsigned size : {0u, 3u, 1048580u, UINT32_MAX})
        assert(ps5vk_compare(&rust_min, step, 4, size, reference, diff) == -1 && !rust_min.calls);
    assert(ps5vk_compare(&rust_min, step, 4, 4, nullptr, diff) == -1 && !rust_min.calls);
    assert(ps5vk_compare(&rust_min, step, 4, 4, reference, diff) == 0 && !rust_min.live);
    reference[0] = 9;
    assert(ps5vk_compare(&rust_min, step, 4, 4, reference, diff) == -1 && !rust_min.live);
    assert(diff[0] == 4 && diff[1] == 9 && diff[2] == 0xa55ac33c);
    for (unsigned i = 1; i <= minimum.calls; ++i)
    {
        Fake c{4};
        c.fail = i;
        auto rc = control(&c, step, 4, 4, reference, diff);
        if (c.pending)
            assert(rc == 2 && c.live && !c.reads);
        else
            assert(rc == -1 && !c.live);
    }
    Fake full{};
    assert(control(&full, step, 4, 4096, reference, diff) == 0 && !full.live);
    assert(ps5vk_compare(&full, step, 4, 4096, reference, diff) == 0 && !full.live);
    Fake wrong{};
    wrong.corrupt = true;
    assert(control(&wrong, step, 4, 4096, reference, diff) == -1 && !wrong.live);
    std::printf("4/4096 byte comparisons and %u C++ failures OK\n", minimum.calls);
    Fake ok{};
    uint32_t mismatch[3]{};
    assert(ps5vk_fill(&ok, nullptr, 4, mismatch) == -1);
    assert(ps5vk_fill(nullptr, step, 4, mismatch) == -1);
    assert(ps5vk_fill(&ok, step, 0, mismatch) == -1 && !ok.calls);
    assert(ps5vk_fill(&ok, step, 4, mismatch) == 0 && !ok.live && ok.reads == 1);
    for (unsigned i = 1; i <= ok.calls; ++i)
    {
        Fake f{};
        f.fail = i;
        auto rc = ps5vk_fill(&f, step, 4, mismatch);
        if (f.pending)
            assert(rc == 2 && f.live && !f.reads);
        else
            assert(rc == -1 && !f.live);
    }
    Fake clean{};
    clean.cleanup_error = true;
    assert(ps5vk_fill(&clean, step, 4, mismatch) == -1 && !clean.live);
    Fake bad{};
    bad.corrupt = true;
    assert(ps5vk_fill(&bad, step, 4, mismatch) == -1 && !bad.live);
    assert(mismatch[0] == 4096 && mismatch[1] == 0xa55ac33c && mismatch[2] == 1);
    std::printf("FFI, mismatch and %u injected failures OK\n", ok.calls);
}
