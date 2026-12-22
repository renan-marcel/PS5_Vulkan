// Copyright (C) 2026 Mihawk-99
// SPDX-License-Identifier: GPL-3.0-or-later

#include <assert.h>
#include <stdint.h>
#include <stdio.h>
#include <string.h>

static uint64_t now_ns(void)
{
   static uint64_t ticks;
   return (ticks += 1000);
}

#define TRACE_PATH "test-steps.txt"
#include "trace.h"

int main(void)
{
   radv_step("begin", "test", 0);
   TRACE_CALL(puts, "test");
   radv_step("end", "test", -1);
   FILE *file = fopen(TRACE_PATH, "r");
   assert(file);
   char line[256];
   assert(fgets(line, sizeof(line), file) && !strcmp(line, "1 1 begin test 0\n"));
   assert(fgets(line, sizeof(line), file) && strstr(line, "2 2 begin puts "));
   assert(fgets(line, sizeof(line), file) && strstr(line, "3 3 end puts "));
   assert(fgets(line, sizeof(line), file) && !strcmp(line, "4 4 end test -1\n"));
   assert(!fgets(line, sizeof(line), file));
   fclose(file);
}
