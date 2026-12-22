#version 450
// Copyright (C) 2026 Mihawk-99
// SPDX-License-Identifier: GPL-3.0-or-later
layout(set=0,binding=0) uniform sampler2D source;
layout(location=0) out vec4 color;
void main() {
    color=texture(source,gl_FragCoord.xy/vec2(128.0,32.0));
}
