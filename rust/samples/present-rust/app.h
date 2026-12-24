/* Copyright (C) 2026 Mihawk-99
 * SPDX-License-Identifier: GPL-3.0-or-later */
#ifndef PS5VK_RUST_APP_H
#define PS5VK_RUST_APP_H

#include <stddef.h>
#include <stdint.h>

#ifdef __cplusplus
extern "C" {
#endif

/* The Vulkan entry point as an opaque function. Rust knows its real type. */
typedef void (*Ps5vkEntry)(void);

/* Mirrors `App` in rust/vulkan/title/src/lib.rs. Everything stays valid during
 * the call. The callbacks return normally. */
typedef struct Ps5vkApp {
    Ps5vkEntry lookup; /* vkGetInstanceProcAddr */
    void *context;     /* first argument of both callbacks */
    void (*line)(void *context, const char *text, size_t length);
    uint64_t (*now)(void *context); /* monotonic nanoseconds, 0 on failure */
    const char *title;
    const char *revision;
    const uint32_t *vertex; /* SPIR-V */
    size_t vertex_words;
    const uint32_t *fragment;
    size_t fragment_words;
    uint32_t width;
    uint32_t height;
    uint32_t headless;
    uint32_t stress;
} Ps5vkApp;

/* Returns 0 on success, -1 on failure and 2 if the GPU may still use objects,
 * which then stay alive until the process ends. */
int32_t ps5vk_rust_app(const Ps5vkApp *app);

#ifdef __cplusplus
}
#endif
#endif
