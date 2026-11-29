//! Read 4ad380's resource names from the supplied executable, never embed them.
use openmt2001::pe::PeImage;
use std::path::Path;

const ADDRESSES: [u32; 28] = [
    0x541cc8, 0x541cb4, 0x533a88, 0x534c50, 0x535870, 0x5451b0, 0x5451a0, 0x545190, 0x545180,
    0x545170, 0x545160, 0x54513c, 0x54511c, 0x545114, 0x5450f8, 0x5450ec, 0x5450d0, 0x53a1b0,
    0x53a1a0, 0x53a190, 0x53a184, 0x53a1bc, 0x5450ac, 0x544ff8, 0x54508c, 0x545070, 0x545050,
    0x545030,
];

pub fn names(image: &PeImage<'_>, installer: &Path) -> Result<Vec<String>, String> {
    let mut names = Vec::new();
    // One name operand per preload call in 4ad380..4ad5ad. Failed loads
    // occupy no group. Spelling stays exact for the case-sensitive cache.
    for address in ADDRESSES {
        let mut bytes = Vec::new();
        for offset in 0..256 {
            let byte = image.at(address + offset, 1)?[0];
            if byte == 0 {
                break;
            }
            bytes.push(byte);
        }
        let name = String::from_utf8(bytes).map_err(|_| "non-ASCII effect resource name")?;
        if valid_sample(installer, &name) {
            names.push(name);
        }
    }
    Ok(names)
}

fn valid_sample(installer: &Path, name: &str) -> bool {
    let mut path = installer.join("Standard/sound/high");
    for part in name.split(['/', '\\']).filter(|s| !s.is_empty()) {
        if matches!(part, "." | "..") || part.contains(':') {
            return false;
        }
        let Ok(resolved) = crate::transport_audio::original_case_path(&path.join(part)) else {
            return false;
        };
        path = resolved;
    }
    std::fs::read(path)
        .ok()
        .is_some_and(|bytes| valid_pcm(&bytes))
}

// The existing city/effect players read these fixed PCM WAVs themselves;
// rodio is built without file decoders. Validate that same input contract.
fn valid_pcm(bytes: &[u8]) -> bool {
    if bytes.len() < 44
        || &bytes[..4] != b"RIFF"
        || &bytes[8..12] != b"WAVE"
        || &bytes[12..16] != b"fmt "
        || bytes[16..20] != 16u32.to_le_bytes()
        || bytes[20..22] != 1u16.to_le_bytes()
        || bytes[22..24] != 1u16.to_le_bytes()
        || bytes[24..28] != 22050u32.to_le_bytes()
        || bytes[34..36] != 16u16.to_le_bytes()
        || &bytes[36..40] != b"data"
    {
        return false;
    }
    let Some(length) = bytes
        .get(40..44)
        .and_then(|b| b.try_into().ok())
        .map(u32::from_le_bytes)
    else {
        return false;
    };
    length > 0 && length.is_multiple_of(2) && length as usize <= bytes.len() - 44
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn preload_occupancy_includes_only_successfully_loaded_samples() {
        let mut bytes = vec![0; 0x150000];
        let put = |bytes: &mut [u8], at, value: u32| {
            bytes[at..at + 4].copy_from_slice(&value.to_le_bytes());
        };
        bytes[..2].copy_from_slice(b"MZ");
        put(&mut bytes, 0x3c, 0x80);
        bytes[0x80..0x84].copy_from_slice(b"PE\0\0");
        bytes[0x84..0x86].copy_from_slice(&0x14cu16.to_le_bytes());
        bytes[0x86..0x88].copy_from_slice(&1u16.to_le_bytes());
        bytes[0x94..0x96].copy_from_slice(&32u16.to_le_bytes());
        bytes[0x98..0x9a].copy_from_slice(&0x10bu16.to_le_bytes());
        put(&mut bytes, 0xb4, 0x400000);
        put(&mut bytes, 0xc4, 0x1000);
        put(&mut bytes, 0xc8, 0x14f000);
        put(&mut bytes, 0xcc, 0x1000);
        for address in ADDRESSES {
            let at = (address - 0x400000) as usize;
            bytes[at..at + 6].copy_from_slice(b"x.wav\0");
        }
        let image = PeImage::parse(&bytes).unwrap();
        let root = openmt2001::fixtures::scratch("TEST_SCRATCH").join(format!(
            "effect-preload-{}-{}",
            std::process::id(),
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .unwrap()
                .as_nanos()
        ));
        assert!(names(&image, &root).unwrap().is_empty());
        let directory = root.join("Standard/sound/high");
        std::fs::create_dir_all(&directory).unwrap();
        let path = directory.join("x.wav");
        std::fs::write(&path, b"invalid WAV").unwrap();
        assert!(names(&image, &root).unwrap().is_empty());
        let mut wav = b"RIFF".to_vec();
        wav.extend_from_slice(&44u32.to_le_bytes());
        wav.extend_from_slice(b"WAVEfmt ");
        wav.extend_from_slice(&16u32.to_le_bytes());
        wav.extend_from_slice(&1u16.to_le_bytes());
        wav.extend_from_slice(&1u16.to_le_bytes());
        wav.extend_from_slice(&22050u32.to_le_bytes());
        wav.extend_from_slice(&44100u32.to_le_bytes());
        wav.extend_from_slice(&2u16.to_le_bytes());
        wav.extend_from_slice(&16u16.to_le_bytes());
        wav.extend_from_slice(b"data");
        wav.extend_from_slice(&8u32.to_le_bytes());
        wav.extend_from_slice(&[0; 8]);
        std::fs::write(&path, wav).unwrap();
        assert_eq!(names(&image, &root).unwrap(), vec!["x.wav"; 28]);
        std::fs::remove_dir_all(root).unwrap();
    }
}
