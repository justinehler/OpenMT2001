struct Message {
    // columns, rows, dot size in pixels, margin in pixels
    info: vec4<u32>,
    // one entry per character cell: 0 for blank, otherwise the shape number + 1
    text: array<vec4<u32>, 400>,
    // the shape of each character: dot bits 0..31 in x, 32..44 in y
    glyphs: array<vec4<u32>, 95>,
};
@group(0) @binding(0) var<uniform> message: Message;
@vertex fn vertex(@builtin(vertex_index) index: u32) -> @builtin(position) vec4<f32> {
    let p = array<vec2<f32>, 3>(vec2(-1., -1.), vec2(3., -1.), vec2(-1., 3.));
    return vec4(p[index], 0., 1.);
}
@fragment fn fragment(@builtin(position) pos: vec4<f32>) -> @location(0) vec4<f32> {
    let background = vec4(0.94, 0.96, 0.95, 1.);
    let ink = vec4(0.10, 0.12, 0.11, 1.);
    let columns = message.info.x;
    let rows = message.info.y;
    let scale = message.info.z;
    let margin = message.info.w;
    if pos.x < f32(margin) || pos.y < f32(margin) { return background; }
    let at = vec2<u32>(pos.xy) - vec2<u32>(margin, margin);
    let cell = vec2<u32>(6u * scale, 10u * scale);
    let column = at.x / cell.x;
    let row = at.y / cell.y;
    if column >= columns || row >= rows { return background; }
    let index = row * columns + column;
    let code = message.text[index / 4u][index % 4u];
    if code == 0u { return background; }
    let dot = (at % cell) / scale;
    if dot.x >= 5u || dot.y >= 9u { return background; }
    let bit = dot.y * 5u + dot.x;
    let glyph = message.glyphs[code - 1u];
    var word = glyph.x;
    var shift = bit;
    if bit >= 32u {
        word = glyph.y;
        shift = bit - 32u;
    }
    if ((word >> shift) & 1u) == 1u { return ink; }
    return background;
}
