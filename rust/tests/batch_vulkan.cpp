// Copyright (C) 2026 Mihawk-99
// SPDX-License-Identifier: GPL-3.0-or-later
#include "../bridge/radv-init.hpp"
extern "C" VKAPI_ATTR PFN_vkVoidFunction VKAPI_CALL vkGetInstanceProcAddr(VkInstance, const char *);
int main()
{
    radv_init::Summary summary{};
    bool ok = radv_init::run(vkGetInstanceProcAddr, stdout, summary);
    radv_init::record(stdout, "result=%s", ok ? "OK" : "FAIL");
    return ok ? 0 : 1;
}
