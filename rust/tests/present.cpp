// Copyright (C) 2026 Mihawk-99
// SPDX-License-Identifier: GPL-3.0-or-later
#include "../bridge/present.h"
#include <cassert>
#include <initializer_list>
#include <cstdio>

struct Mock
{
    uint32_t fail{}, frames{}, replaced{}, waits{}, verified{};
    int32_t error{-777};
    bool submitted{};
};

int32_t step(void *ctx, uint32_t op, uint32_t frame, uint64_t timeout)
{
    auto &m = *static_cast<Mock *>(ctx);
    if (op == Acquire)
        assert(timeout == 2000000000 && !m.submitted);
    if (op == Wait)
    {
        assert(m.submitted && timeout == 5000000000);
        ++m.waits;
    }
    if (op == m.fail)
        return m.error;
    if (op == Submit)
        m.submitted = true;
    if (op == Present)
    {
        assert(m.submitted && frame == m.frames);
        ++m.frames;
    }
    if (op == Wait)
        m.submitted = false;
    if (op == Verify)
    {
        assert(!m.submitted);
        ++m.verified;
    }
    if (op == Replace)
    {
        assert(!m.submitted && frame == 300);
        ++m.replaced;
    }
    return 0;
}
int main()
{
    PresentationMode hd{1920};
    assert(!hd.consider(1920, 1080, 30000) && !hd.consider(1280, 720, 60000));
    assert(!hd.width && hd.consider(3840, 2160, 59940));
    assert(hd.width == 3840 && hd.height == 2160);
    assert(hd.consider(1920, 1080, 59940) && hd.consider(1920, 1080, 60000));
    assert(!hd.consider(3840, 2160, 60000) && !hd.consider(1920, 1080, 61000));
    PresentationMode uhd{3840};
    assert(uhd.consider(1920, 1080, 60000) && uhd.consider(3840, 2160, 59940));
    assert(!uhd.consider(3840, 1080, 60000) && !uhd.consider(3840, 2160, 120000));
    Mock ok{};
    assert(ps5vk_present(nullptr, step) == -1 && ps5vk_present(&ok, nullptr) == -1);
    assert(ps5vk_present(&ok, step) == 0 && ok.frames == 600 && ok.waits == 600 &&
           ok.replaced == 1 && ok.verified == 600);
    for (unsigned op = Acquire; op <= Replace; ++op)
    {
        Mock m{op};
        auto rc = ps5vk_present(&m, step);
        assert(rc == ((op == Record || op == Submit || op == Wait) ? 2 : -1));
        if (op == Present)
            assert(m.waits == 1);
        if (op == Wait)
            assert(m.submitted && !m.verified);
    }
    for (int reason : {1, 2, -1000001004})
    {
        Mock m{Acquire};
        m.error = reason;
        assert(ps5vk_present(&m, step) == -1 && !m.frames);
    }
    Mock changed{Acquire};
    changed.error = 1000001003;
    assert(ps5vk_present(&changed, step) == -1 && changed.frames == 1 && changed.waits == 1);
    std::puts("600 frames, recreation, 7 injected errors, unavailable, timeout, out-of-date and "
              "suboptimal OK");
}
