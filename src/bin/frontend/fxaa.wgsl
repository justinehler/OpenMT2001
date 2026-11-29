// Fresh WGSL implementation following Timothy Lottes (NVIDIA),
// "FXAA 3.11 in 15 Slides", the public quality-path description:
// https://www.iryoku.com/aacourse/downloads/09-FXAA-3.11-in-15-Slides.pdf
// Quality preset 12: five endpoint-search distances, relative contrast 1/6,
// absolute contrast 1/12, and subpixel strength 0.75. No third-party shader source.
@group(0) @binding(0) var world: texture_2d<f32>;
@group(0) @binding(1) var linear_clamp: sampler;

@vertex fn vertex(@builtin(vertex_index) index: u32) -> @builtin(position) vec4<f32> {
    let positions = array(vec2(-1.0, -1.0), vec2(3.0, -1.0), vec2(-1.0, 3.0));
    return vec4(positions[index], 0.0, 1.0);
}

fn sample_color(uv: vec2<f32>) -> vec4<f32> {
    return textureSampleLevel(world, linear_clamp, uv, 0.0);
}
fn luma(uv: vec2<f32>) -> f32 {
    // Frame colors already carry the original display encoding (Unorm, not sRGB).
    return dot(sample_color(uv).rgb, vec3(0.299, 0.587, 0.114));
}

@fragment fn fragment(@builtin(position) position: vec4<f32>) -> @location(0) vec4<f32> {
    let pixel = 1.0 / vec2<f32>(textureDimensions(world));
    let uv = position.xy * pixel;
    let center = sample_color(uv);
    let m = dot(center.rgb, vec3(0.299, 0.587, 0.114));
    let n = luma(uv + vec2(0.0, -pixel.y));
    let s = luma(uv + vec2(0.0, pixel.y));
    let w = luma(uv + vec2(-pixel.x, 0.0));
    let e = luma(uv + vec2(pixel.x, 0.0));
    let low = min(m, min(min(n, s), min(w, e)));
    let high = max(m, max(max(n, s), max(w, e)));
    let contrast = high - low;
    if contrast < max(1.0 / 12.0, high / 6.0) { return center; }

    let nw = luma(uv + vec2(-pixel.x, -pixel.y));
    let ne = luma(uv + vec2(pixel.x, -pixel.y));
    let sw = luma(uv + vec2(-pixel.x, pixel.y));
    let se = luma(uv + vec2(pixel.x, pixel.y));
    let horizontal = abs(nw + sw - 2.0 * w) + 2.0 * abs(n + s - 2.0 * m)
        + abs(ne + se - 2.0 * e);
    let vertical = abs(nw + ne - 2.0 * n) + 2.0 * abs(w + e - 2.0 * m)
        + abs(sw + se - 2.0 * s);
    let along_x = horizontal >= vertical;
    let negative = select(w, n, along_x);
    let positive = select(e, s, along_x);
    let toward_negative = abs(negative - m) >= abs(positive - m);
    let neighbor = select(positive, negative, toward_negative);
    let normal = select(vec2(pixel.x, 0.0), vec2(0.0, pixel.y), along_x)
        * select(1.0, -1.0, toward_negative);
    let tangent = select(vec2(0.0, pixel.y), vec2(pixel.x, 0.0), along_x);
    let edge_center = uv + normal * 0.5;
    let edge_luma = (m + neighbor) * 0.5;
    let end_threshold = abs(neighbor - m) * 0.25;
    let steps = array(1.0, 1.5, 2.0, 4.0, 12.0);
    var distance_negative = 0.0;
    var distance_positive = 0.0;
    var delta_negative = 0.0;
    var delta_positive = 0.0;
    var found_negative = false;
    var found_positive = false;
    for (var i = 0u; i < 5u; i++) {
        if !found_negative {
            distance_negative += steps[i];
            delta_negative = luma(edge_center - tangent * distance_negative) - edge_luma;
            found_negative = abs(delta_negative) >= end_threshold;
        }
        if !found_positive {
            distance_positive += steps[i];
            delta_positive = luma(edge_center + tangent * distance_positive) - edge_luma;
            found_positive = abs(delta_positive) >= end_threshold;
        }
        if found_negative && found_positive { break; }
    }
    let nearer_negative = distance_negative <= distance_positive;
    let nearest_delta = select(delta_positive, delta_negative, nearer_negative);
    var edge_shift = 0.0;
    // Only shift toward an endpoint on the other side of the local mean.
    if (nearest_delta < 0.0) != (m < edge_luma) {
        edge_shift = 0.5 - min(distance_negative, distance_positive)
            / (distance_negative + distance_positive);
    }
    let neighborhood = (2.0 * (n + s + w + e) + nw + ne + sw + se) / 12.0;
    let subpixel = smoothstep(0.0, 1.0, clamp(abs(neighborhood - m) / contrast, 0.0, 1.0));
    let shift = max(edge_shift, subpixel * subpixel * 0.75);
    return vec4(sample_color(uv + normal * shift).rgb, center.a);
}
