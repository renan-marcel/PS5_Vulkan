// Copyright (C) 2026 Mihawk-99
// SPDX-License-Identifier: GPL-3.0-or-later

#pragma once

#include "probe.h"
#include <cstdio>

// One synchronous call during startup, before diagnostics start any workers.
namespace
{
unsigned callback_calls;
uint32_t callback_input;

extern "C" uint32_t probe_increment(uint32_t value) noexcept
{
    ++callback_calls;
    callback_input = value;
    return value + 1u;
}

bool run_rust_probe(const char *path) noexcept
{
    callback_calls = 0;
    callback_input = 0;
    std::FILE *file = std::fopen(path, "w");
    if (file) {
        std::fprintf(file, "begin C++ -> Rust -> C++\n");
        std::fflush(file);
    }
    const uint32_t value = ps5vk_rust_probe(41);
    if (file) {
        std::fprintf(file, "probe input=41 output=%u\n", static_cast<unsigned>(value));
        std::fflush(file);
    }
    const uint32_t result = ps5vk_rust_callback(value, probe_increment);
    const bool ok = value == 42 && callback_calls == 1 && callback_input == 42 && result == 43;
    if (!file)
        return false;
    std::fprintf(file, "callback input=%u calls=%u output=%u\nresult=%s\n",
                 static_cast<unsigned>(callback_input), callback_calls,
                 static_cast<unsigned>(result), ok ? "OK" : "Falha");
    const bool written = !std::ferror(file);
    return std::fclose(file) == 0 && written && ok;
}
} // namespace
