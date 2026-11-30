use super::*;
use openmt2001::{
    executable::{
        text::{NativeTextRow, TextKey, TextNamespace},
        text_fields::TextEntry,
    },
    packed_language::PackedLanguage,
    pe::PeImage,
};

#[test]
fn named_catalog_label_draws_the_intended_native_glyph() {
    let put = |b: &mut [u8], at: usize, v: u32| b[at..at + 4].copy_from_slice(&v.to_le_bytes());
    // A complete invented catalogue, moved away from the reference layout.
    // Discovery validates the whole family before publishing any label.
    let table_len = 45 * 116;
    let mut bytes = vec![0; 0x200 + table_len];
    bytes[..2].copy_from_slice(b"MZ");
    put(&mut bytes, 0x3c, 0x80);
    bytes[0x80..0x84].copy_from_slice(b"PE\0\0");
    for (at, value) in [(0x84, 0x14cu16), (0x86, 1), (0x94, 224), (0x98, 0x10b)] {
        bytes[at..at + 2].copy_from_slice(&value.to_le_bytes());
    }
    for (at, value) in [
        (0xb4, 0x400000),
        (0x180, table_len as u32),
        (0x184, 0x250000),
        (0x188, table_len as u32),
        (0x18c, 0x200),
    ] {
        put(&mut bytes, at, value);
    }
    for index in 0..45 {
        let row = 0x200 + index * 116;
        put(&mut bytes, row, index as u32);
        put(&mut bytes, row + 4, 3);
        put(&mut bytes, row + 8, 3);
    }
    let rows: &[&[u8]] = &[b"ABC", &[0], &[1], &[2]];
    let off: Vec<_> = rows
        .iter()
        .flat_map(|r| (r.len() as u16).to_le_bytes())
        .collect();
    let bin = rows.concat();
    let mut namespace = TextNamespace::unresolved(3, &off, &bin);
    namespace.bind(TextKey(0), NativeTextRow(0)).unwrap();
    namespace.bind(TextKey(1), NativeTextRow(3)).unwrap();
    namespace.bind(TextKey(2), NativeTextRow(1)).unwrap();
    let image = PeImage::parse(&bytes)
        .unwrap()
        .with_text_namespace(namespace.clone());
    let bank = PackedLanguage::parse_with_namespace(&off, bin, namespace).unwrap();
    let label = bank
        .row(image.text_id(TextEntry::BusinessName(0)).unwrap())
        .unwrap();
    let mut tab = vec![0; 4 + 3 * 44];
    put(&mut tab, 0, 3);
    for glyph in 0..3 {
        let at = 4 + glyph * 44;
        for uv in 0..8 {
            put(&mut tab, at + uv * 4, (glyph as f32 / 4.).to_bits());
        }
        put(&mut tab, at + 32, 4);
        put(&mut tab, at + 36, 5);
    }
    let blank = Surface {
        vertices: vec![],
        alpha: vec![],
        width: 1,
        height: 1,
        pixels: vec![255; 4],
    };
    let mut actual = vec![blank.clone(), blank.clone()];
    let mut native = actual.clone();
    let mut wrong = actual.clone();
    text_widget_style0(&mut actual, &tab, label, [0., 0., 100., 20.], 0xffffffff).unwrap();
    text_widget_style0(&mut native, &tab, &[2], [0., 0., 100., 20.], 0xffffffff).unwrap();
    text_widget_style0(&mut wrong, &tab, &[0], [0., 0., 100., 20.], 0xffffffff).unwrap();
    assert_eq!(actual[0].vertices, native[0].vertices);
    assert_eq!(actual[0].vertices.len(), 6);
    assert_ne!(actual[0].vertices, wrong[0].vertices);
    assert!(actual[0].vertices.iter().all(|v| v[6] == 0.5));
}
