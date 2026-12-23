#version 450
// Copyright (C) 2026 Mihawk-99
// SPDX-License-Identifier: GPL-3.0-or-later
layout(push_constant) uniform Work { uint frame, width, height, grid, loops, layers; } s;
layout(location=0) flat out uint layer;
void main() {
    uint v = uint(gl_VertexIndex);
    uint tile = v / 6u;
    layer = tile / (s.grid * s.grid);
    vec2 corner = vec2((0x32u >> (v % 6u)) & 1u, (0x2cu >> (v % 6u)) & 1u);
    vec2 cell = vec2(tile % s.grid, (tile / s.grid) % s.grid);
    gl_Position = vec4(2.0 * (cell + corner) / float(s.grid) - 1.0, 0.0, 1.0);
}
