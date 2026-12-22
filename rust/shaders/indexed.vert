#version 450
// Copyright (C) 2026 Mihawk-99
// SPDX-License-Identifier: GPL-3.0-or-later
layout(location=0) in vec2 position;
void main() {
    gl_Position=vec4(position,0.0,1.0);
}
