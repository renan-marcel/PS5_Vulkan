// Copyright (C) 2026 Mihawk-99
// SPDX-License-Identifier: GPL-3.0-or-later
// The title around the Rust test: log, clock and shaders. No Vulkan calls.
#include "../rust/bridge/title.hpp"
#include "../rust/samples/present-rust/app.h"
#include <ctime>
#include <iterator>
// The generated headers use uint32_t without including it.
#include "../rust/bridge/scene_frag.h"
#include "../rust/bridge/scene_vert.h"

extern "C" void vk_icdGetInstanceProcAddr();
extern "C" int sceSystemServiceHideSplashScreen();
extern "C" int sceKernelUsleep(uint32_t);

namespace
{
void line(void *log, const char *text, size_t length)
{
    auto *file = static_cast<std::FILE *>(log);
    std::fwrite(text, 1, length, file);
    std::fputc('\n', file);
    std::fflush(file);
}

uint64_t now(void *)
{
    timespec ts{};
    if (clock_gettime(CLOCK_MONOTONIC, &ts) != 0)
        return 0;
    return static_cast<uint64_t>(ts.tv_sec) * 1000000000u + static_cast<uint64_t>(ts.tv_nsec);
}

bool present(std::FILE *log)
{
    Ps5vkApp app{};
    app.lookup = vk_icdGetInstanceProcAddr;
    app.context = log;
    app.line = line;
    app.now = now;
    app.title = PRESENT_TITLE;
    app.revision = FILL_REV;
    app.vertex = scene_vert;
    app.vertex_words = std::size(scene_vert);
    app.fragment = scene_frag;
    app.fragment_words = std::size(scene_frag);
#ifdef HOST_PRESENT
    app.width = 320;
    app.height = 180;
    app.headless = 1;
#elif defined(PS5VK_PRESENT_4K)
    app.width = 3840;
    app.height = 2160;
#else
    app.width = 1920;
    app.height = 1080;
#endif
#ifdef GRAPHICS_STRESS
    app.stress = 1;
#endif
    const bool ok = ps5vk_rust_app(&app) == 0;
    std::fprintf(log, "result=%s\n", ok ? "OK" : "FAIL");
    return ok;
}
} // namespace

#ifdef HOST_PRESENT
int main()
{
    return run_rust_probe("rust-probe.txt") && present(stdout) ? 0 : 1;
}
#else
int main()
{
    auto *log = std::fopen("/app0/vulkan-init.txt", "w");
    const bool rust = run_rust_probe("/app0/rust-probe.txt");
    const int splash = sceSystemServiceHideSplashScreen();
    if (log) {
        std::fprintf(log, "splash result=%d\n", splash);
        if (rust)
            present(log);
        else
            std::fprintf(log, "failure C ABI probe\nresult=FAIL\n");
        std::fclose(log);
    }
    // VideoOut retains the last frame. Never open a second CPU renderer.
    for (;;)
        sceKernelUsleep(1000000);
}
#endif
