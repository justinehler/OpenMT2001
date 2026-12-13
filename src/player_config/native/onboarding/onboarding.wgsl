// The setup window's one shader: every shape is an instanced quad.
//   mode 0: rounded box with an optional border, from a distance field
//   mode 1: a letter, from the coverage atlas
//   mode 2: a check mark
//   mode 3: a turning arc

struct Globals {
    size: vec2<f32>,
    unused: vec2<f32>,
};
@group(0) @binding(0) var<uniform> globals: Globals;
@group(0) @binding(1) var letters: texture_2d<f32>;
@group(0) @binding(2) var letters_sampler: sampler;

struct Instance {
    @location(0) rect: vec4<f32>,
    @location(1) fill: vec4<f32>,
    @location(2) border: vec4<f32>,
    @location(3) params: vec4<f32>,
    @location(4) uv: vec4<f32>,
};
struct Varying {
    @builtin(position) position: vec4<f32>,
    @location(0) local: vec2<f32>,
    @location(1) uv: vec2<f32>,
    @location(2) @interpolate(flat) fill: vec4<f32>,
    @location(3) @interpolate(flat) border: vec4<f32>,
    @location(4) @interpolate(flat) params: vec4<f32>,
    @location(5) @interpolate(flat) half_size: vec2<f32>,
};

@vertex fn vertex(@builtin(vertex_index) index: u32, instance: Instance) -> Varying {
    let corner = vec2<f32>(f32(index & 1u), f32(index >> 1u));
    // A pixel of room around a drawn shape lets its smooth edge fade out.
    var room = 1.0;
    if instance.params.z == 1.0 {
        room = 0.0;
    }
    let size = instance.rect.zw + vec2<f32>(2.0 * room);
    let at = instance.rect.xy - vec2<f32>(room) + corner * size;
    var out: Varying;
    out.position = vec4<f32>(
        at.x / globals.size.x * 2.0 - 1.0,
        1.0 - at.y / globals.size.y * 2.0,
        0.0,
        1.0,
    );
    out.local = (corner - vec2<f32>(0.5)) * size;
    out.uv = mix(instance.uv.xy, instance.uv.zw, corner);
    out.fill = instance.fill;
    out.border = instance.border;
    out.params = instance.params;
    out.half_size = instance.rect.zw * 0.5;
    return out;
}

fn rounded_box(point: vec2<f32>, half_size: vec2<f32>, radius: f32) -> f32 {
    let r = min(radius, min(half_size.x, half_size.y));
    let q = abs(point) - half_size + vec2<f32>(r);
    return length(max(q, vec2<f32>(0.0))) + min(max(q.x, q.y), 0.0) - r;
}
fn distance_to_segment(point: vec2<f32>, a: vec2<f32>, b: vec2<f32>) -> f32 {
    let pa = point - a;
    let ba = b - a;
    let along = clamp(dot(pa, ba) / dot(ba, ba), 0.0, 1.0);
    return length(pa - ba * along);
}

@fragment fn fragment(v: Varying) -> @location(0) vec4<f32> {
    let mode = v.params.z;
    if mode == 1.0 {
        let coverage = textureSample(letters, letters_sampler, v.uv).r;
        return vec4<f32>(v.fill.rgb, v.fill.a * coverage);
    }
    if mode == 2.0 {
        // The box is the mark's own square; y grows downward.
        let scale = v.half_size.x;
        let p = v.local / scale;
        let d = min(
            distance_to_segment(p, vec2<f32>(-0.58, 0.04), vec2<f32>(-0.18, 0.46)),
            distance_to_segment(p, vec2<f32>(-0.18, 0.46), vec2<f32>(0.62, -0.42)),
        ) - 0.15;
        let coverage = clamp(0.5 - d * scale, 0.0, 1.0);
        return vec4<f32>(v.fill.rgb, v.fill.a * coverage);
    }
    if mode == 3.0 {
        let thickness = v.params.y;
        let radius = length(v.local);
        let d = abs(radius - (v.half_size.x - thickness * 0.5)) - thickness * 0.5;
        let ring = clamp(0.5 - d, 0.0, 1.0);
        let turns = atan2(v.local.y, v.local.x) / 6.2831853;
        let behind = fract(v.params.w - turns);
        let arc = clamp(1.0 - behind / 0.75, 0.0, 1.0);
        return vec4<f32>(v.fill.rgb, v.fill.a * ring * max(arc, 0.14));
    }
    let d = rounded_box(v.local, v.half_size, v.params.x);
    let outer = clamp(0.5 - d, 0.0, 1.0);
    var color = v.fill;
    if v.params.y > 0.0 {
        let inner = clamp(0.5 - (d + v.params.y), 0.0, 1.0);
        let mixed = mix(v.border, v.fill, inner);
        color = mixed;
    }
    return vec4<f32>(color.rgb, color.a * outer);
}
