@group(0) @binding(0) var<uniform> state: vec4<f32>;
@vertex fn vertex(@builtin(vertex_index) index: u32) -> @builtin(position) vec4<f32> {
    let p = array<vec2<f32>, 3>(vec2(-1., -1.), vec2(3., -1.), vec2(-1., 3.));
    return vec4(p[index], 0., 1.);
}
@fragment fn fragment(@builtin(position) pos: vec4<f32>) -> @location(0) vec4<f32> {
    let uv = pos.xy / state.yz;
    if uv.x > 0.08 && uv.x < 0.92 && uv.y > 0.35 && uv.y < 0.65 {
        if (uv.x - 0.08) / 0.84 < state.x { return vec4(0.03, 0.45, 0.36, 1.); }
        return vec4(0.77, 0.82, 0.80, 1.);
    }
    return vec4(0.94, 0.96, 0.95, 1.);
}
