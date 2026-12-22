// Copyright (C) 2026 Mihawk-99
// SPDX-License-Identifier: GPL-3.0-or-later
#include "../rust/bridge/title.hpp"
#include "../rust/bridge/radv-init.hpp"

extern "C" VKAPI_ATTR PFN_vkVoidFunction VKAPI_CALL vk_icdGetInstanceProcAddr(VkInstance,
                                                                              const char *);
extern "C" int sceSystemServiceHideSplashScreen();
extern "C" int sceKernelUsleep(uint32_t);

int main()
{
    auto *log = std::fopen("/app0/vulkan-init.txt", "w");
    radv_init::Summary info{};
    const bool rust = run_rust_probe("/app0/rust-probe.txt");
    radv_init::record(log, "splash result=%d", sceSystemServiceHideSplashScreen());
    const bool ok = log && rust && radv_init::run(vk_icdGetInstanceProcAddr, log, info);
    radv_init::record(log, "result=%s", ok ? "OK" : "FAIL");
    if (log)
        std::fclose(log);
    // VideoOut retains the last frame. Never open a second CPU renderer.
    for (;;)
        sceKernelUsleep(1000000);
}
