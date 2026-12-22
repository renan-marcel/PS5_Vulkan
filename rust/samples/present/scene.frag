#version 450
// Copyright (C) 2026 Mihawk-99
// SPDX-License-Identifier: GPL-3.0-or-later
layout(push_constant) uniform Scene { uint frame; uint width; uint height; } s;
layout(location=0) out vec4 color;

void main() {
    vec2 uv = gl_FragCoord.xy / vec2(s.width, s.height);
    vec2 p = (uv - 0.5) * vec2(16.0/9.0, 1.0);
    float t = float(s.frame) / 60.0;
    float angle = t * 0.62831853;
    vec2 q = mat2(cos(angle), sin(angle), -sin(angle), cos(angle)) * p;
    float tri = max(q.y, 0.8660254*abs(q.x) - 0.5*q.y);
    float radius = length(p);
    vec3 mint = vec3(0.15,0.96,0.92), sunset = vec3(1.0,0.36,0.15);
    vec3 accent = s.frame < 300 ? mint : sunset;
    vec3 light = mix(accent,vec3(0.54,0.36,1.0),smoothstep(-0.3,0.28,q.x));
    vec3 rgb = vec3(0.016,0.027,0.08) + light * 0.17 * exp(-5.5*radius);
    vec2 cell = abs(fract(p*21.0+0.5)-0.5);
    rgb += 0.09 * light * (1.0-smoothstep(0.01,0.045,length(cell)));
    float band = fract(10.0*tri - 0.6*t);
    rgb += light * (0.2 + 0.7*band) * (1.0-smoothstep(0.178,0.18,tri));
    float rim = abs(tri-0.18);
    rgb += light * (0.55*exp(-65.0*rim)+0.9*exp(-430.0*rim));
    rgb += accent * 0.45 * exp(-700.0*abs(radius-0.395));
    if(abs(uv.y-0.952)<0.002 && abs(p.x)<0.64)
        rgb = (p.x+0.64)/1.28 < float(s.frame+1u)/600.0 ? accent : vec3(0.12);
    // Three exact BGRA8 probes, including a frame-dependent centre.
    uvec2 pixel = uvec2(gl_FragCoord.xy);
    if(all(equal(pixel,uvec2(0)))) rgb=vec3(1,0,0);
    if(all(equal(pixel,uvec2(s.width-1u,s.height-1u)))) rgb=vec3(0,0,1);
    if(all(equal(pixel,uvec2(s.width/2u,s.height/2u))))
        rgb=vec3(float(s.frame & 255u)/255.0, float(s.frame >> 8u)/255.0,1.0);
    color=vec4(rgb,1.0);
}
