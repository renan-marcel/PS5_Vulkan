#version 450
// Copyright (C) 2026 Mihawk-99
// SPDX-License-Identifier: GPL-3.0-or-later
layout(push_constant) uniform Work { uint frame, width, height, grid, loops, layers; } s;
layout(location=0) flat in uint layer;
layout(location=0) out vec4 color;
void main() {
    vec2 uv = gl_FragCoord.xy / vec2(s.width, s.height);
    vec2 p = (uv - 0.5) * vec2(1.77778, 1.0);
    float phase = float(s.frame) * 0.013 + float(layer) * 0.22;
    vec3 q = vec3(p, 0.2 * sin(phase));
    for (uint i = 0u; i < s.loops; ++i) {
        q = 0.68 * sin(q.zxy * 2.1 + q.yzx + vec3(p, phase)) + 0.32 * q;
    }
    float wave = 0.5 + 0.5 * cos(30.0 * length(p) + q.z * 5.0 - phase);
    vec3 rgb = mix(vec3(0.025,0.07,0.19), vec3(0.11,0.92,0.81), wave);
    rgb = mix(rgb, vec3(1.0,0.35,0.12), smoothstep(0.0,0.95,q.x));
    float a = layer == 0u ? 1.0 : 0.16;
    color = vec4(rgb, a);
    uvec2 pixel = uvec2(gl_FragCoord.xy);
    if (layer + 1u == s.layers) {
        if (all(equal(pixel, uvec2(0)))) color = vec4(1,0,0,1);
        if (all(equal(pixel, uvec2(s.width-1u,s.height-1u)))) color = vec4(0,0,1,1);
        if (all(equal(pixel, uvec2(s.width/2u,s.height/2u))))
            color = vec4(float(s.frame & 255u)/255.0,float(s.frame >> 8u)/255.0,1,1);
    }
}
