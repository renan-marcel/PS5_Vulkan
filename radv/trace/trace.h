// Copyright (C) 2026 Mihawk-99
// SPDX-License-Identifier: GPL-3.0-or-later

#pragma once

#include <errno.h>
#include <stdio.h>

#ifndef TRACE_PATH
#define TRACE_PATH "/app0/radv-steps.txt"
#endif

/* Only the main thread emits steps. Close each record before proceeding. */
void
radv_step(const char *phase, const char *name, int value)
{
   static unsigned sequence;
   const int saved_errno = errno;
   const unsigned long long us = now_ns() / 1000;
   char line[192];
   snprintf(line, sizeof(line), "%u %llu %s %s %d\n", ++sequence, us, phase, name, value);
   FILE *file = fopen(TRACE_PATH, sequence == 1 ? "w" : "a");
   if (file) {
      fputs(line, file);
      fclose(file);
   }
#if defined(__PROSPERO__)
   char message[224];
   snprintf(message, sizeof(message), "[radv-step] %s", line);
   sceKernelDebugOutText(0, message);
#endif
   errno = saved_errno;
}

#define TRACE_CALL(fn, ...) do { \
   radv_step("begin", #fn, 0); \
   fn(__VA_ARGS__); \
   radv_step("end", #fn, 0); \
} while (0)
