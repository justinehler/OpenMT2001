//! Authored file-format headers and tiny payloads for setup fixtures: no game
//! data and no executable instructions. Shared by in-crate and process tests.

/// Authored file-format headers and tiny payloads, containing no game data or
/// executable instructions. Shared by setup/extraction transaction fixtures.
pub fn bytes(name: &str) -> Vec<u8> {
    let name = name.replace('\\', "/").to_ascii_lowercase();
    if name.ends_with(".exe") {
        let mut bytes = vec![17; 70000];
        bytes[..160].fill(0);
        bytes[..2].copy_from_slice(b"MZ");
        bytes[60..64].copy_from_slice(&64u32.to_le_bytes());
        bytes[64..68].copy_from_slice(b"PE\0\0");
        bytes[68..70].copy_from_slice(&0x14cu16.to_le_bytes());
        bytes[84..86].copy_from_slice(&32u16.to_le_bytes());
        bytes[88..90].copy_from_slice(&0x10bu16.to_le_bytes());
        return bytes;
    }
    if name.ends_with("tycoon.off") {
        return vec![14, 0];
    }
    if name.ends_with("tycoon.bin") {
        return b"synthetic text".to_vec();
    }
    if name.ends_with("archive.dir") {
        return invented_archive().0;
    }
    if name.ends_with("archive.bin") {
        return invented_archive().1;
    }
    if name.ends_with("buildfile.dat") {
        let mut bytes = vec![0; 100];
        bytes[..4].copy_from_slice(b"fBmL");
        bytes[4..8].copy_from_slice(&9u32.to_le_bytes());
        bytes[8..12].copy_from_slice(&100u32.to_le_bytes());
        return bytes;
    }
    if name.ends_with(".tab") {
        let mut bytes = vec![0; 48];
        bytes[..4].copy_from_slice(&1u32.to_le_bytes());
        return bytes;
    }
    if name.ends_with(".wav") {
        let mut bytes = vec![0; 46];
        bytes[..4].copy_from_slice(b"RIFF");
        bytes[4..8].copy_from_slice(&38u32.to_le_bytes());
        bytes[8..16].copy_from_slice(b"WAVEfmt ");
        bytes[16..20].copy_from_slice(&16u32.to_le_bytes());
        bytes[20..22].copy_from_slice(&1u16.to_le_bytes());
        bytes[22..24].copy_from_slice(&1u16.to_le_bytes());
        bytes[24..28].copy_from_slice(&22050u32.to_le_bytes());
        bytes[28..32].copy_from_slice(&44100u32.to_le_bytes());
        bytes[32..34].copy_from_slice(&2u16.to_le_bytes());
        bytes[34..36].copy_from_slice(&16u16.to_le_bytes());
        bytes[36..40].copy_from_slice(b"data");
        bytes[40..44].copy_from_slice(&2u32.to_le_bytes());
        return bytes;
    }
    if name.ends_with(".tga") {
        let mut bytes = vec![0; 18];
        bytes[2] = 2;
        bytes[12] = 1;
        bytes[14] = 1;
        bytes[16] = 24;
        bytes.extend([37, 83, 149]);
        return bytes;
    }
    b"synthetic".to_vec()
}

fn invented_textures() -> Vec<u8> {
    let mut bytes = 300u32.to_le_bytes().to_vec();
    for _ in 0..300 {
        let mut header = [0u32; 14];
        header[1] = 1;
        header[2] = 1;
        header[3] = 1f32.to_bits();
        header[4] = 1f32.to_bits();
        for word in header {
            bytes.extend(word.to_le_bytes());
        }
        bytes.extend([37, 83, 149, 255]);
    }
    bytes
}
fn invented_panel() -> Vec<u8> {
    let parts = 12usize;
    let texture = b"qz8-fixture/elm72.gtd\0";
    let mut bytes = vec![0; 164];
    bytes[..2].copy_from_slice(&3u16.to_le_bytes());
    bytes[2..4].copy_from_slice(&(parts as u16).to_le_bytes());
    bytes[4..6].copy_from_slice(&1u16.to_le_bytes());
    bytes[6..8].copy_from_slice(&(texture.len() as u16).to_le_bytes());
    bytes[8..12].copy_from_slice(&(parts as u32).to_le_bytes());
    for point in [[0f32, 0., 0.], [1., 0., 0.], [0., 1., 0.]] {
        for value in point {
            bytes.extend(value.to_le_bytes());
        }
    }
    bytes.extend([0; 3 * 8 + 3 * 12]);
    for part in 0..parts {
        let mut region = [0u8; 35];
        let name = format!("invented_control_{part}");
        region[..name.len()].copy_from_slice(name.as_bytes());
        region[33] = part as u8;
        bytes.extend(region);
    }
    for _ in 0..parts {
        let mut header = [0u8; 20];
        header[6..8].copy_from_slice(&3u16.to_le_bytes());
        header[16..20].copy_from_slice(&2u32.to_le_bytes());
        bytes.extend(header);
    }
    bytes.extend((parts as u32 * 3).to_le_bytes());
    for _ in 0..parts {
        for index in 0..3u16 {
            bytes.extend(index.to_le_bytes());
        }
    }
    bytes.extend(texture);
    bytes
}
fn invented_archive() -> (Vec<u8>, Vec<u8>) {
    let mut directory = vec![0; 32];
    directory[..4].copy_from_slice(&3u32.to_le_bytes());
    let files = [
        (
            "gamedata2/GenericTextures640/textures.gtd",
            invented_textures(),
        ),
        ("gamedata2/font640/textures.gtd", invented_textures()),
        ("qz8-fixture/elm72.gtd", invented_textures()),
        (
            "gamedata2/brand_new_panels/login_select.tm",
            invented_panel(),
        ),
        (
            "gamedata2/brand_new_panels/confirm_panel.tm",
            invented_panel(),
        ),
    ];
    directory[4..8].copy_from_slice(&(files.len() as u32).to_le_bytes());
    let mut archive = Vec::new();
    for (name, bytes) in files {
        let mut record = [0u8; 308];
        record[..name.len()].copy_from_slice(name.as_bytes());
        record[260..264].copy_from_slice(&(archive.len() as u32).to_le_bytes());
        record[264..268].copy_from_slice(&(bytes.len() as u32).to_le_bytes());
        directory.extend(record);
        archive.extend(bytes);
    }
    (directory, archive)
}
