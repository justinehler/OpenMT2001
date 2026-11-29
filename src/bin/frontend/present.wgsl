@group(0) @binding(0) var image: texture_2d<f32>;
@group(0) @binding(1) var image_sampler: sampler;
struct Output { @builtin(position) position: vec4f, @location(0) uv: vec2f }
@vertex fn vertex(@builtin(vertex_index) index: u32) -> Output {
    let uv = vec2f(f32((index << 1u) & 2u), f32(index & 2u));
    var out: Output;
    out.position = vec4f(uv * vec2f(2., -2.) + vec2f(-1., 1.), 0., 1.);
    out.uv = uv; return out;
}
@fragment fn fragment(in: Output) -> @location(0) vec4f { return vec4f(textureSample(image, image_sampler, in.uv).rgb, 1.); }

// Integer prescale followed by bilinear interpolation. The transition between
// source texels is one prescaled texel wide; integer enlargement is pixel sharp.
struct SharpTarget { size: vec2f, padding: vec2f }
@group(1) @binding(0) var<uniform> sharp_target: SharpTarget;
@fragment fn fragment_sharp_bilinear(in: Output) -> @location(0) vec4f {
    let source_size = vec2f(textureDimensions(image));
    let prescale = max(floor(sharp_target.size / source_size), vec2f(1.));
    let texel = in.uv * source_size;
    let distance = fract(texel) - vec2f(0.5);
    let plateau = vec2f(0.5) - vec2f(0.5) / prescale;
    let blend = (distance - clamp(distance, -plateau, plateau)) * prescale;
    let uv = (floor(texel) + vec2f(0.5) + blend) / source_size;
    return vec4f(textureSample(image, image_sampler, uv).rgb, 1.);
}
