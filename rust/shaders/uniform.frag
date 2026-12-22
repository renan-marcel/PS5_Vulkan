#version 450
// Copyright (C) 2026 Mihawk-99
// SPDX-License-Identifier: GPL-3.0-or-later
layout(set=0,binding=0,std140) uniform Tint { vec4 rgba; } tint;
layout(location=0) out vec4 color;
void main() {
    color=tint.rgba;
}
