// Copyright (C) 2026 Mihawk-99
// SPDX-License-Identifier: GPL-3.0-or-later

#pragma once

#include <stdlib.h>
#include <vulkan/vulkan.h>

static VkResult
read_display_modes(PFN_vkGetDisplayModePropertiesKHR query, VkPhysicalDevice device,
                   VkDisplayKHR display, uint32_t *count, VkDisplayModePropertiesKHR *first)
{
   for (unsigned attempt = 0; attempt < 3; attempt++) {
      *count = 0;
      VkResult result = query(device, display, count, NULL);
      if (result != VK_SUCCESS || !*count)
         return result;

      VkDisplayModePropertiesKHR *modes = calloc(*count, sizeof(*modes));
      if (!modes)
         return VK_ERROR_OUT_OF_HOST_MEMORY;

      result = query(device, display, count, modes);
      if (result == VK_SUCCESS && *count)
         *first = modes[0];
      free(modes);
      if (result != VK_INCOMPLETE)
         return result;
      // The list grew between queries. Ask for the new count before retrying.
   }
   return VK_INCOMPLETE;
}
