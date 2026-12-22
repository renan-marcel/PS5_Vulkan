// Copyright (C) 2026 Mihawk-99
// SPDX-License-Identifier: GPL-3.0-or-later

#include "../bridge/title.hpp"

#include <cassert>
#include <cstdio>
#include <cstring>

int main(int argc, char **argv)
{
    assert(argc == 2);
    assert(run_rust_probe(argv[1]));
    std::FILE *file = std::fopen(argv[1], "r");
    assert(file);
    char report[512]{};
    const auto size = std::fread(report, 1, sizeof(report) - 1, file);
    assert(size && !std::ferror(file));
    std::fclose(file);
    assert(std::strstr(report, "probe input=41 output=42"));
    assert(std::strstr(report, "callback input=42 calls=1 output=43"));
    assert(std::strstr(report, "result=OK"));
    assert(!run_rust_probe("/dev/null/invalid"));
    std::puts(report);
}
