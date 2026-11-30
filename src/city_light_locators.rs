//! Optional ambient-light art shared by windowed and headless capability probes.
use crate::{
    archive::ArchiveIndex,
    executable::notice::{Report, State},
    mesh::CachedMesh,
};
pub const PATH: &str = "gamedata2/landing_lights/flashing_lights.tm";
/// The airport's steady landing lights, one point per locator record.
pub const LANDING_PATH: &str = "gamedata2/landing_lights/landing_lights.tm";
fn model<'a>(
    index: &ArchiveIndex,
    archive: &'a [u8],
    path: &str,
) -> Result<CachedMesh<'a>, String> {
    let entry = index.find(path).ok_or("light locator model missing")?;
    CachedMesh::parse(
        archive
            .get(entry.offset as usize..(entry.offset + entry.length) as usize)
            .ok_or("light locator range")?,
    )
}
fn read_landing(index: &ArchiveIndex, archive: &[u8]) -> Result<Vec<[f32; 3]>, String> {
    let mesh = model(index, archive, LANDING_PATH)?;
    if mesh.vertex_count != 0 || mesh.frames != 1 {
        return Err("invalid landing-light locator topology".into());
    }
    let positions: Vec<[f32; 3]> = mesh
        .opaque_records_28
        .as_chunks::<28>()
        .0
        .iter()
        .map(|record| {
            std::array::from_fn(|axis| {
                f32::from_le_bytes(record[axis * 4..axis * 4 + 4].try_into().unwrap())
            })
        })
        .collect();
    if positions.iter().flatten().any(|v| !v.is_finite()) {
        return Err("nonfinite landing-light locator".into());
    }
    Ok(positions)
}
/// Like the flashing lights: absent or damaged art only disables the lights.
pub fn landing(index: &ArchiveIndex, archive: &[u8]) -> Option<Vec<[f32; 3]>> {
    let value = read_landing(index, archive);
    let dependency = if value.is_ok() {
        "Landing-light locator art"
    } else {
        "Landing-light art unavailable; airport lights disabled."
    };
    Report::current().optional(
        "Landing lights",
        dependency,
        if index.find(LANDING_PATH).is_some() {
            State::Malformed
        } else {
            State::Missing
        },
        value,
    )
}
pub fn read(index: &ArchiveIndex, archive: &[u8]) -> Result<[[f32; 3]; 2], String> {
    let mesh = model(index, archive, PATH)?;
    if mesh.vertex_count != 0 || mesh.frames != 1 || mesh.opaque_records_28.len() != 4 * 28 {
        return Err("invalid ambient-light locator topology".into());
    }
    let positions = std::array::from_fn(|i| {
        std::array::from_fn(|axis| {
            let at = i * 28 + axis * 4;
            f32::from_le_bytes(mesh.opaque_records_28[at..at + 4].try_into().unwrap())
        })
    });
    if positions.iter().flatten().any(|v| !v.is_finite()) {
        return Err("nonfinite ambient-light locator".into());
    }
    Ok(positions)
}
pub fn optional(index: &ArchiveIndex, archive: &[u8]) -> Option<[[f32; 3]; 2]> {
    let value = read(index, archive);
    let dependency = if value.is_ok() {
        "Flashing-light locator art"
    } else {
        "Flashing-light art unavailable; ambient lights disabled."
    };
    Report::current().optional(
        "Ambient lights",
        dependency,
        if index.find(PATH).is_some() {
            State::Malformed
        } else {
            State::Missing
        },
        value,
    )
}
/// The locator-only models add no texture handles. Their absence must not
/// abort the shared startup texture-registration walk before the optional
/// light renderers have a chance to disable themselves.
pub fn skip_unavailable_startup_mesh(path: &str, index: &ArchiveIndex, archive: &[u8]) -> bool {
    let path = path.replace('\\', "/");
    (path.eq_ignore_ascii_case(PATH) && optional(index, archive).is_none())
        || (path.eq_ignore_ascii_case(LANDING_PATH) && landing(index, archive).is_none())
}
#[cfg(test)]
mod tests {
    use super::*;

    fn locator_model(points: &[[f32; 3]]) -> (ArchiveIndex, Vec<u8>) {
        let mut bytes = vec![0; 164];
        bytes[4..6].copy_from_slice(&1_u16.to_le_bytes());
        bytes[12..16].copy_from_slice(&(points.len() as u32).to_le_bytes());
        for point in points {
            for value in point.iter().chain(&[0.; 3]) {
                bytes.extend_from_slice(&value.to_le_bytes());
            }
            bytes.extend_from_slice(&0_u32.to_le_bytes());
        }
        let index = ArchiveIndex {
            header_words: [0; 8],
            version: 0,
            header_flags: 0,
            entries: vec![crate::archive::ArchiveEntry {
                path: LANDING_PATH.replace('/', "\\"),
                offset: 0,
                length: bytes.len() as u64,
                metadata: [0; 13],
            }],
        };
        (index, bytes)
    }

    #[test]
    fn synthetic_landing_locators_read_every_record_and_stay_optional() {
        let report = Report::default();
        let _scope = report.enter();
        let points = [[1., 2., 3.], [-4., 5., -6.], [7., 8., 9.]];
        let (index, archive) = locator_model(&points);
        assert_eq!(landing(&index, &archive).unwrap(), points);
        assert!(!skip_unavailable_startup_mesh(
            LANDING_PATH,
            &index,
            &archive
        ));
        assert!(report.notices().is_empty());

        let (damaged, archive) = locator_model(&[[f32::NAN, 0., 0.]]);
        assert!(landing(&damaged, &archive).is_none());
        let rows = report.notices();
        assert_eq!(rows.len(), 1);
        assert_eq!(rows[0].state, State::Malformed);

        let report = Report::default();
        let _scope = report.enter();
        let empty = ArchiveIndex {
            entries: vec![],
            ..index
        };
        assert!(landing(&empty, &[]).is_none());
        assert!(skip_unavailable_startup_mesh(LANDING_PATH, &empty, &[]));
        let rows = report.notices();
        assert_eq!(rows.len(), 1);
        assert_eq!(rows[0].feature, "Landing lights");
        assert_eq!(rows[0].state, State::Missing);
    }

    #[test]
    fn absent_ambient_art_is_disabled_once_without_rejecting_the_file_set() {
        let report = Report::default();
        let _scope = report.enter();
        let index = ArchiveIndex {
            header_words: [0; 8],
            version: 0,
            header_flags: 0,
            entries: vec![],
        };
        for _ in 0..3 {
            assert!(optional(&index, &[]).is_none());
        }
        assert!(skip_unavailable_startup_mesh(PATH, &index, &[]));
        assert!(skip_unavailable_startup_mesh(
            &PATH.replace('/', "\\"),
            &index,
            &[]
        ));
        assert!(!skip_unavailable_startup_mesh(
            "required-city-model.tm",
            &index,
            &[]
        ));
        let rows = report.snapshot();
        assert_eq!(rows.len(), 1);
        assert_eq!(rows[0].state, State::Missing);
    }
}
