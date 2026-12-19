// SPDX-License-Identifier: GPL-3.0-or-later
// EH3D-COMMON - crates/gpucanvas/src/shader.wgsl
// Copyright (C) 2026 JuanenRac (Electro Hobby 3D) <electrohobby3d@gmail.com>

struct Globals {
    // the middle of the area, in millimetres from the origin of the canvas
    centre: vec2<f32>,
    // half of the area, in physical pixels
    half_size: vec2<f32>,
    // physical pixels per millimetre
    scale: f32,
    // physical pixels per logical point
    pixels_per_point: f32,
    // 1 when the target is sRGB and the colours have to be given linear
    linear_output: u32,
    unused: u32,
}

@group(0) @binding(0) var<uniform> globals: Globals;

struct Instance {
    @location(0) a: vec2<f32>,
    @location(1) b: vec2<f32>,
    @location(2) c: vec2<f32>,
    @location(3) radius: f32,
    @location(4) min_radius: f32,
    @location(5) color: vec4<f32>,
    @location(6) kind: u32,
}

struct Varying {
    @builtin(position) position: vec4<f32>,
    // the place of the fragment, in pixels from the middle of the area, y up
    @location(0) at: vec2<f32>,
    @location(1) @interpolate(flat) a: vec2<f32>,
    @location(2) @interpolate(flat) b: vec2<f32>,
    // the radius and the half width, in pixels
    @location(3) @interpolate(flat) radius: vec2<f32>,
    @location(4) @interpolate(flat) color: vec4<f32>,
    @location(5) @interpolate(flat) kind: u32,
}

fn pixels(p: vec2<f32>) -> vec2<f32> {
    return (p - globals.centre) * globals.scale;
}

@vertex
fn vertex(@builtin(vertex_index) index: u32, instance: Instance) -> Varying {
    var corners = array<vec2<f32>, 6>(
        vec2<f32>(0.0, -1.0), vec2<f32>(1.0, -1.0), vec2<f32>(1.0, 1.0),
        vec2<f32>(0.0, -1.0), vec2<f32>(1.0, 1.0), vec2<f32>(0.0, 1.0),
    );
    let corner = corners[index];
    var out: Varying;
    out.color = instance.color;
    out.kind = instance.kind;
    let a = pixels(instance.a);
    var b = a;
    var radius = vec2<f32>(0.0, 0.0);
    var at = a;
    if instance.kind == 0u {
        b = pixels(instance.b);
        radius.x = max(instance.radius * globals.scale, instance.min_radius * globals.pixels_per_point);
        let reach = radius.x + 1.0;
        var along = b - a;
        let length_of = length(along);
        if length_of > 0.0001 {
            along = along / length_of;
        } else {
            along = vec2<f32>(1.0, 0.0);
        }
        let across = vec2<f32>(-along.y, along.x);
        let end = mix(a - along * reach, b + along * reach, corner.x);
        at = end + across * corner.y * reach;
    } else if instance.kind == 1u {
        radius.x = max(instance.radius * globals.scale, instance.min_radius * globals.pixels_per_point);
        // of a ring, b holds the half width (millimetres) and the smallest half width (points)
        radius.y = max(instance.b.x * globals.scale, instance.b.y * globals.pixels_per_point);
        let reach = radius.x + radius.y + 1.0;
        at = a + vec2<f32>(corner.x * 2.0 - 1.0, corner.y) * reach;
    } else {
        // a triangle uses the first three of the six vertices; the others fall on a point and draw nothing
        if index == 1u {
            at = pixels(instance.b);
        } else if index == 2u {
            at = pixels(instance.c);
        }
    }
    out.at = at;
    out.a = a;
    out.b = b;
    out.radius = radius;
    out.position = vec4<f32>(at / globals.half_size, 0.0, 1.0);
    return out;
}

fn linear_of(c: vec3<f32>) -> vec3<f32> {
    let low = c / 12.92;
    let high = pow((c + vec3<f32>(0.055)) / 1.055, vec3<f32>(2.4));
    return select(high, low, c <= vec3<f32>(0.04045));
}

@fragment
fn fragment(in: Varying) -> @location(0) vec4<f32> {
    var coverage = 1.0;
    if in.kind == 0u {
        let pa = in.at - in.a;
        let ba = in.b - in.a;
        let along = clamp(dot(pa, ba) / max(dot(ba, ba), 0.0001), 0.0, 1.0);
        coverage = clamp(in.radius.x - length(pa - ba * along) + 0.5, 0.0, 1.0);
    } else if in.kind == 1u {
        let distance = abs(length(in.at - in.a) - in.radius.x);
        coverage = clamp(in.radius.y - distance + 0.5, 0.0, 1.0);
    }
    if coverage <= 0.0 {
        discard;
    }
    var rgb = in.color.rgb;
    if globals.linear_output == 1u {
        rgb = linear_of(rgb);
    }
    let alpha = in.color.a * coverage;
    return vec4<f32>(rgb * alpha, alpha);
}
