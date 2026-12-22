// Copyright (C) 2026 Mihawk-99
// SPDX-License-Identifier: GPL-3.0-or-later

#include <assert.h>
#include <stdio.h>
#include "enumerate.h"

static unsigned queries, reads, extra;
static VkResult error;
static uint32_t available;

static VKAPI_ATTR VkResult VKAPI_CALL
mock(VkPhysicalDevice device, VkDisplayKHR display, uint32_t *count, VkDisplayModePropertiesKHR *out)
{
   (void)device;
   (void)display;
   if (!out) {
      queries++;
      *count = available;
      return VK_SUCCESS;
   }
   reads++;
   assert(*count == available);
   if (error)
      return error;
   if (extra) {
      extra--;
      available++;
      return VK_INCOMPLETE;
   }
   out[0].parameters.refreshRate = 59940;
   return VK_SUCCESS;
}

int main(void)
{
   VkDisplayModePropertiesKHR first = {0};
   uint32_t count;
#define QUERY() read_display_modes(mock, VK_NULL_HANDLE, VK_NULL_HANDLE, &count, &first)
   assert(QUERY() == VK_SUCCESS && count == 0 && !reads);
   available = 5;
   assert(QUERY() == VK_SUCCESS && count == 5 && first.parameters.refreshRate == 59940);
   extra = 1;
   assert(QUERY() == VK_SUCCESS && count == 6 && reads == 3 && queries == 4);
   extra = 10;
   assert(QUERY() == VK_INCOMPLETE && reads == 6);
   error = VK_ERROR_DEVICE_LOST;
   assert(QUERY() == VK_ERROR_DEVICE_LOST && reads == 7);
   puts("OK: empty, five modes, growth, bounded retries, driver error");
}
