//! Building profile preparation before facade tessellation.
//! Native references: 00484390 and 00484460 in the verified v1.4 executable.
use crate::{
    build_file::BuildingLayer,
    x87::{Precision, Sum},
};

#[derive(Debug, Clone)]
pub struct FacadePoint {
    pub position: [f32; 2],
    /// -1 suppresses an edge absorbed into a lower layer.
    pub edge: i32,
    pub group: u32,
    pub u: f32,
    pub repetitions: f32,
}

#[derive(Debug)]
pub struct PreparedLayer {
    pub flags: u8,
    pub base: f32,
    pub height: f32,
    pub kind: u8,
    pub repetitions: u8,
    pub parameters: [f32; 2],
    pub surface: u8,
    pub points: Vec<FacadePoint>,
}

/// Original 00485dee..00485f8d auxiliary entrance list, in layer-zero order.
pub fn entrance_positions(layers: &[PreparedLayer]) -> Result<Vec<[f32; 3]>, String> {
    entrance_positions_with_precision(layers, Precision::Pc64)
}

pub fn entrance_positions_with_precision(
    layers: &[PreparedLayer],
    precision: Precision,
) -> Result<Vec<[f32; 3]>, String> {
    let midpoint = |a: f32, b: f32| {
        // 485e38..485e77 retains the sum until the scale and f32 store.
        match (Sum::from_f32(a), Sum::from_f32(b)) {
            (Ok(a), Ok(b)) => precision
                .mul(precision.add(a, b), Sum::from_i32(5))
                .to_f32(),
            _ => ((f64::from(a) + f64::from(b)) * 5.) as f32,
        }
    };
    let points = &layers
        .first()
        .ok_or("entrance profile has no layers")?
        .points;
    let first = points.first().ok_or("entrance profile has no points")?;
    let mut entrances = Vec::new();
    for edge in points.windows(2) {
        if matches!(edge[0].edge, 10 | 11) {
            entrances.push([
                midpoint(edge[0].position[0], edge[1].position[0]),
                6.,
                midpoint(edge[0].position[1], edge[1].position[1]),
            ]);
            if entrances.len() == 8 {
                break;
            }
        }
    }
    if entrances.is_empty() {
        let mut min_x = (f64::from(first.position[0]) * 10.) as f32;
        let mut max_x = min_x;
        // The initial Z maximum remains on x87; later replacements reload the
        // per-point f32 temporary. X extrema and Z minimum are stored floats.
        let mut max_z = f64::from(first.position[1]) * 10.;
        let mut min_z = max_z as f32;
        for point in points.iter().skip(1) {
            let x = f64::from(point.position[0]) * 10.;
            let z = (f64::from(point.position[1]) * 10.) as f32;
            if x < f64::from(min_x) {
                min_x = x as f32;
            }
            if x > f64::from(max_x) {
                max_x = x as f32;
            }
            if z < min_z {
                min_z = z;
            }
            if f64::from(z) > max_z {
                max_z = f64::from(z);
            }
        }
        entrances.push([
            ((f64::from(min_x) + f64::from(max_x)) * 0.5) as f32,
            6.,
            // 485f60..485f84 uses the initial unspilled Z maximum.
            match (Sum::from_f32(min_z), Sum::from_f64(max_z)) {
                (Ok(min_z), Ok(max_z)) => precision
                    .mul(
                        precision.add(min_z, max_z),
                        Sum::from_f32(0.5).expect("finite half"),
                    )
                    .to_f32(),
                _ => ((f64::from(min_z) + max_z) * 0.5) as f32,
            },
        ]);
    }
    Ok(entrances)
}

/// Four positions per visible facade edge in original emission order.
/// Roofs, materials and decorations are not part of this mesh stage.
pub fn facade_positions(layers: &[PreparedLayer]) -> Vec<[f32; 3]> {
    facade_vertices(layers)
        .into_iter()
        .map(|v| v.position)
        .collect()
}

#[derive(Debug)]
pub struct FacadeVertex {
    pub position: [f32; 3],
    pub uv: [f32; 2],
    /// Original secondary coordinates for the day/night facade texture.
    pub secondary_uv: [f32; 2],
    /// Offset from the selected facade material base (native group*16+edge).
    pub material_offset: u32,
}

pub fn facade_vertices(layers: &[PreparedLayer]) -> Vec<FacadeVertex> {
    facade_vertices_with_seed(layers, 0)
}

/// `random_state` is the state after material selection (00488050), before
/// 00485900 advances it once for each eligible layer, even an empty layer.
pub fn facade_vertices_with_seed(
    layers: &[PreparedLayer],
    mut random_state: u32,
) -> Vec<FacadeVertex> {
    let mut vertices = Vec::new();
    for (layer_index, layer) in layers.iter().enumerate() {
        if layer.flags != 0 || layer.kind & 0x60 != 0 {
            continue;
        }
        random_state = random_state.wrapping_mul(0x343fd).wrapping_add(0x269ec3);
        let secondary_offset = (((random_state >> 16) & 0x7fff) % 9) as f32 * 0.125;
        for edge in layer.points.windows(2) {
            if edge[0].edge == -1 {
                continue;
            }
            // 00485a97 stores the per-floor height to f32 before the later
            // x87 multiply/add that emits the final vertex height.
            let floor_height = layer.height / f32::from(layer.repetitions);
            let top = (f64::from(floor_height) * f64::from(edge[0].repetitions)
                + f64::from(layer.base)) as f32;
            for point in edge {
                let x = point.position[0] * 10.;
                let z = point.position[1] * 10.;
                let u = f32::from(layer.surface) * point.u;
                let v = layer_index as f32 + 1.;
                let secondary_u = (f64::from(u) * 0.125 + f64::from(secondary_offset)) as f32;
                let secondary_v = v * 0.125;
                let material_offset = edge[0].group * 16 + edge[0].edge as u32;
                vertices.push(FacadeVertex {
                    position: [x, layer.base, z],
                    uv: [u, v],
                    secondary_uv: [secondary_u, secondary_v],
                    material_offset,
                });
                vertices.push(FacadeVertex {
                    position: [x, top, z],
                    uv: [u, v - edge[0].repetitions],
                    secondary_uv: [
                        secondary_u,
                        (f64::from(edge[0].repetitions) * 0.125 + f64::from(secondary_v)) as f32,
                    ],
                    material_offset,
                });
            }
        }
    }
    vertices
}

/// Fixed lower walls have a separate material channel and both windings.
#[derive(Default)]
pub struct LowerWallMesh {
    pub positions: Vec<[f32; 3]>,
    pub uvs: Vec<[f32; 2]>,
    pub parts: std::collections::BTreeMap<usize, Vec<[u32; 3]>>,
}

pub fn lower_wall_mesh(layers: &[PreparedLayer], material_count: usize) -> LowerWallMesh {
    let mut mesh = LowerWallMesh::default();
    if material_count <= 1 {
        return mesh;
    }
    for (level, layer) in layers.iter().enumerate() {
        if layer.flags != 1 || layer.kind & 0x60 != 0 {
            continue;
        }
        let baseline = level as f32 + 1.;
        let top = (f64::from(layer.base) + f64::from(layer.height)) as f32;
        for edge in layer.points.windows(2) {
            if edge[0].edge <= 0 {
                continue;
            }
            let start = mesh.positions.len() as u32;
            for point in edge {
                let [x, z] = point.position.map(|value| value * 10.);
                let u = f32::from(layer.surface) * point.u;
                mesh.positions.extend([[x, layer.base, z], [x, top, z]]);
                mesh.uvs.extend([[u, baseline], [u, baseline - 1.]]);
            }
            let material = (edge[0].edge as usize).min(material_count - 1);
            mesh.parts.entry(material).or_default().extend(
                [[0, 1, 3], [0, 3, 2], [0, 2, 3], [0, 3, 1]]
                    .map(|triangle| triangle.map(|index| index + start)),
            );
        }
    }
    mesh
}

/// Prepare a resolved building's profile for its category.
pub fn prepare_building(layers: &[BuildingLayer], kind: u8) -> Vec<PreparedLayer> {
    prepare_building_with_precision(layers, kind, Precision::Pc64)
}

pub fn prepare_building_with_precision(
    layers: &[BuildingLayer],
    kind: u8,
    precision: Precision,
) -> Vec<PreparedLayer> {
    if kind == 2 {
        // 00488230 resets landscape bases before 00485900 prepares edges.
        let mut flattened = layers.to_vec();
        for layer in &mut flattened {
            layer.base = 0.;
        }
        prepare_with_precision(&flattened, precision)
    } else {
        prepare_with_precision(layers, precision)
    }
}

pub fn prepare(layers: &[BuildingLayer]) -> Vec<PreparedLayer> {
    prepare_with_precision(layers, Precision::Pc64)
}

pub fn prepare_with_precision(
    layers: &[BuildingLayer],
    precision: Precision,
) -> Vec<PreparedLayer> {
    let mut prepared: Vec<_> = layers
        .iter()
        .map(|layer| {
            let mut points: Vec<_> = layer
                .outline
                .iter()
                .enumerate()
                .map(|(i, p)| FacadePoint {
                    position: p.position,
                    edge: i32::from(p.attributes[0]),
                    group: 0,
                    u: i as f32,
                    repetitions: f32::from(layer.repetitions),
                })
                .collect();
            let mut i = 1;
            while i + 1 < points.len() {
                if redundant(&points[i - 1], &points[i], &points[i + 1], precision) {
                    points.remove(i);
                } else {
                    i += 1;
                }
            }
            PreparedLayer {
                flags: layer.flags & 1,
                base: layer.base,
                height: layer.height,
                kind: layer.kind,
                repetitions: layer.repetitions,
                parameters: layer.parameters.map(f32::from_bits),
                surface: layer.surface,
                points,
            }
        })
        .collect();
    for layer_index in 0..prepared.len() {
        if prepared[layer_index].flags != 0 {
            continue;
        }
        for point_index in 0..prepared[layer_index].points.len().saturating_sub(1) {
            let point = prepared[layer_index].points[point_index].clone();
            let end = prepared[layer_index].points[point_index + 1].position;
            let base = prepared[layer_index].base;
            let height = prepared[layer_index].height;
            let initial_repetitions = prepared[layer_index].repetitions;
            // 484571..48464a retains repetitions and top in caller precision,
            // spills unit_height to f32 once, and compares each later layer's
            // retained height/repetitions against that spilled f32.
            let merged_repetitions = merge_layer_edge(
                &point,
                end,
                (base, height, initial_repetitions),
                &mut prepared[layer_index + 1..],
                precision,
            );
            prepared[layer_index].points[point_index].repetitions = merged_repetitions;
        }
    }
    prepared
}

fn merge_layer_edge(
    point: &FacadePoint,
    end: [f32; 2],
    (base, height, initial_repetitions): (f32, f32, u8),
    later_layers: &mut [PreparedLayer],
    precision: Precision,
) -> f32 {
    let finite_equal = |left: Sum, right: f32| match Sum::from_f32(right) {
        Ok(rhs) => left.compare(rhs).is_eq(),
        Err(_) => right.is_nan(),
    };
    let finite = (|| -> Result<(Sum, Sum, f32), &'static str> {
        let repetitions = Sum::from_i32(i32::from(initial_repetitions));
        let unit = precision.div(Sum::from_f32(height)?, repetitions)?;
        let spilled_unit = unit.to_f32();
        let top = precision.add(precision.mul(unit, repetitions), Sum::from_f32(base)?);
        Ok((repetitions, top, spilled_unit))
    })();
    if let Ok((mut repetitions, mut top, spilled_unit)) = finite {
        let mut fallback: Option<(f64, f64)> = None;
        for later in later_layers.iter_mut() {
            if later.flags != 0 {
                continue;
            }
            let matches = if let Some((_, top_f64)) = fallback {
                let top_ok =
                    top_f64 == f64::from(later.base) || top_f64.is_nan() || later.base.is_nan();
                let later_unit = f64::from(later.height) / f64::from(later.repetitions);
                let unit_ok = later_unit == f64::from(spilled_unit)
                    || later_unit.is_nan()
                    || spilled_unit.is_nan();
                top_ok && unit_ok
            } else {
                if !finite_equal(top, later.base) {
                    continue;
                }
                match Sum::from_f32(later.height)
                    .and_then(|h| precision.div(h, Sum::from_i32(i32::from(later.repetitions))))
                {
                    Ok(later_unit) => finite_equal(later_unit, spilled_unit),
                    Err(_) => {
                        let later_unit = f64::from(later.height) / f64::from(later.repetitions);
                        later_unit == f64::from(spilled_unit)
                            || later_unit.is_nan()
                            || spilled_unit.is_nan()
                    }
                }
            };
            if !matches {
                continue;
            }
            for j in 0..later.points.len().saturating_sub(1) {
                if point.edge != -1
                    && point.position == later.points[j].position
                    && point.edge == later.points[j].edge
                    && end == later.points[j + 1].position
                {
                    later.points[j].edge = -1;
                    if let Some((reps_f64, top_f64)) = &mut fallback {
                        *top_f64 = f64::from(later.height) + f64::from(later.base);
                        *reps_f64 += f64::from(later.repetitions);
                    } else if let (Ok(h), Ok(b)) =
                        (Sum::from_f32(later.height), Sum::from_f32(later.base))
                    {
                        top = precision.add(h, b);
                        repetitions =
                            precision.add(repetitions, Sum::from_i32(i32::from(later.repetitions)));
                    } else {
                        let reps_f64 = repetitions.to_f64() + f64::from(later.repetitions);
                        let top_f64 = f64::from(later.height) + f64::from(later.base);
                        fallback = Some((reps_f64, top_f64));
                    }
                }
            }
        }
        return fallback.map_or_else(|| repetitions.to_f32(), |(r, _)| r as f32);
    }
    let mut repetitions = f64::from(initial_repetitions);
    let unit_height = f64::from(height) / repetitions;
    let spilled_unit = f64::from(unit_height as f32);
    let mut top = unit_height * repetitions + f64::from(base);
    let equal_or_unordered = |a: f64, b: f64| a == b || a.is_nan() || b.is_nan();
    for later in later_layers.iter_mut() {
        let later_unit = f64::from(later.height) / f64::from(later.repetitions);
        if later.flags != 0
            || !equal_or_unordered(top, f64::from(later.base))
            || !equal_or_unordered(later_unit, spilled_unit)
        {
            continue;
        }
        for j in 0..later.points.len().saturating_sub(1) {
            if point.edge != -1
                && point.position == later.points[j].position
                && point.edge == later.points[j].edge
                && end == later.points[j + 1].position
            {
                later.points[j].edge = -1;
                top = f64::from(later.height) + f64::from(later.base);
                repetitions += f64::from(later.repetitions);
            }
        }
    }
    repetitions as f32
}

fn redundant(
    previous: &FacadePoint,
    current: &FacadePoint,
    next: &FacadePoint,
    precision: Precision,
) -> bool {
    if previous.edge != current.edge || previous.group != current.group {
        return false;
    }
    // 4843a8..4843e7 retains both coordinate differences and quotients
    // through the subtraction and comparison. There are no f32 spills.
    let finite_difference = |axis: usize| -> Result<Sum, &'static str> {
        let difference = |a, b| -> Result<Sum, &'static str> {
            Ok(precision.add(Sum::from_f32(a)?, Sum::from_f32(b)?.negated()))
        };
        let a = difference(current.u, previous.u)?;
        let b = difference(next.u, current.u)?;
        let left = precision.div(
            difference(current.position[axis], previous.position[axis])?,
            a,
        )?;
        let right = precision.div(difference(next.position[axis], current.position[axis])?, b)?;
        Ok(precision.add(left, right.negated()))
    };
    (0..2).all(|axis| {
        match finite_difference(axis) {
            Ok(mut difference) => {
                if difference.compare(Sum::default()).is_lt() {
                    difference = difference.negated();
                }
                difference
                    .compare(Sum::from_f32(0.01).expect("finite tolerance"))
                    .is_lt()
            }
            Err(_) => {
                let a = f64::from(current.u) - f64::from(previous.u);
                let b = f64::from(next.u) - f64::from(current.u);
                let difference =
                    ((f64::from(current.position[axis]) - f64::from(previous.position[axis])) / a
                        - (f64::from(next.position[axis]) - f64::from(current.position[axis])) / b)
                        .abs();
                // FCOMP accepts unordered too, including zero denominators.
                difference < f64::from(0.01f32) || difference.is_nan()
            }
        }
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn fixed_lower_walls_keep_height_materials_and_both_windings() {
        let layer = |flags, kind| PreparedLayer {
            flags,
            kind,
            base: 2.,
            height: 6.,
            repetitions: 3,
            parameters: [0.; 2],
            surface: 2,
            points: [[0., 0.], [3., 0.], [3., 2.], [0., 0.]]
                .into_iter()
                .zip([0, 2, 7, 0])
                .enumerate()
                .map(|(i, (position, edge))| FacadePoint {
                    position,
                    edge,
                    group: 4,
                    u: i as f32,
                    repetitions: 3.,
                })
                .collect(),
        };
        let layers = [layer(1, 0), layer(0, 0), layer(1, 0x20)];
        let mesh = lower_wall_mesh(&layers, 4);
        assert_eq!(mesh.positions.len(), 8);
        assert_eq!(mesh.parts.keys().copied().collect::<Vec<_>>(), vec![2, 3]);
        assert_eq!(mesh.uvs[0], [2., 1.]);
        assert_eq!(mesh.uvs[1], [2., 0.]);
        assert!(
            mesh.positions
                .iter()
                .all(|position| matches!(position[1], 2. | 8.))
        );
        for triangles in mesh.parts.values() {
            assert_eq!(triangles.len(), 4);
            let registered = crate::mesh::RegisteredPart::new(&mesh.positions, triangles).unwrap();
            for &[a, b, c] in triangles {
                assert!(triangles.contains(&[a, c, b]));
            }
            assert!(
                registered
                    .normals
                    .iter()
                    .flatten()
                    .all(|component| component.is_finite())
            );
        }
        assert!(lower_wall_mesh(&layers, 1).positions.is_empty());
    }

    #[test]
    fn landscape_layers_share_the_ground_plane_before_edge_merging() {
        use crate::build_file::OutlinePoint;
        let outline = [[0., 0.], [3., 0.], [3., 2.], [0., 2.], [0., 0.]]
            .map(|position| OutlinePoint {
                position,
                attributes: [1, 0],
            })
            .to_vec();
        let layers = [(0., 3.), (3., 2.)].map(|(base, height)| BuildingLayer {
            base,
            height,
            repetitions: 1,
            kind: 1,
            surface: 2,
            repeat_weight: 1,
            flags: 0,
            parameters: [0; 2],
            outline: outline.clone(),
        });
        let ordinary = prepare_building(&layers, 0);
        let landscape = prepare_building(&layers, 2);
        assert_eq!(ordinary[1].base, 3.);
        assert!(landscape.iter().all(|layer| layer.base == 0.));
        assert!(
            landscape
                .iter()
                .flat_map(|layer| &layer.points)
                .all(|point| point.edge != -1)
        );
        let vertices = facade_vertices(&landscape);
        assert!(vertices.iter().all(|vertex| vertex.position[1] <= 3.));
        assert!(vertices.iter().any(|vertex| vertex.position[1] == 2.));
    }

    #[test]
    #[ignore = "requires original BuildFile and native facade UV observations"]
    fn matches_native_facade_uvs() {
        let read = |name| std::fs::read(crate::fixtures::path(name)).unwrap();
        let data = read("OPENMT2001_BUILD_FILE");
        let native = read("OPENMT2001_NATIVE_FACADE_UVS");
        let file = crate::build_file::BuildFile::parse(&data).unwrap();
        assert_eq!(&native[..8], b"MTFUV002");
        let word = |at| u32::from_le_bytes(native[at..at + 4].try_into().unwrap());
        let seed = word(12);
        let mut at = 16;
        for _ in 0..word(8) {
            let index = word(at) as usize;
            let height = word(at + 4) as u8;
            let count = word(at + 8) as usize;
            at += 12;
            let vertices =
                facade_vertices_with_seed(&prepare(&file.profile(index, height).unwrap()), seed);
            assert_eq!(vertices.len(), count);
            for (i, v) in vertices.iter().enumerate() {
                assert_eq!(
                    v.uv.map(f32::to_bits),
                    [word(at + i * 8), word(at + i * 8 + 4)],
                    "model {index}, height {height}, vertex {i}"
                );
                assert_eq!(
                    v.secondary_uv.map(f32::to_bits),
                    [
                        word(at + count * 8 + i * 8),
                        word(at + count * 8 + i * 8 + 4)
                    ],
                    "secondary model {index}, height {height}, vertex {i}"
                );
            }
            at += count * 16;
        }
        assert_eq!(at, native.len());
    }
    #[test]
    #[ignore = "requires private BuildFile and native facade vertex observations"]
    fn matches_native_facade_vertices() {
        let read = |name| std::fs::read(crate::fixtures::path(name)).unwrap();
        let data = read("OPENMT2001_BUILD_FILE");
        let native = read("OPENMT2001_NATIVE_FACADES");
        let file = crate::build_file::BuildFile::parse(&data).unwrap();
        let word = |at| u32::from_le_bytes(native[at..at + 4].try_into().unwrap());
        assert_eq!(&native[..8], b"MTFACADE");
        let mut at = 12;
        for case in 0..word(8) {
            let index = word(at) as usize;
            let height = word(at + 4) as u8;
            let count = word(at + 8) as usize;
            at += 12;
            let vertices = facade_positions(&prepare(&file.profile(index, height).unwrap()));
            assert_eq!(vertices.len(), count, "case {case} vertex count");
            for (v, position) in vertices.iter().enumerate() {
                assert_eq!(
                    position.map(f32::to_bits),
                    [
                        word(at + v * 12),
                        word(at + v * 12 + 4),
                        word(at + v * 12 + 8)
                    ],
                    "case {case} vertex {v}"
                );
            }
            at += count * 12;
        }
        assert_eq!(at, native.len());
    }
    #[test]
    #[ignore = "requires private BuildFile and original-instruction prepared profiles"]
    fn matches_native_preparation() {
        let read = |name| std::fs::read(crate::fixtures::path(name)).unwrap();
        let data = read("OPENMT2001_BUILD_FILE");
        let native = read("OPENMT2001_NATIVE_PREPARED");
        let file = crate::build_file::BuildFile::parse(&data).unwrap();
        let word = |at| u32::from_le_bytes(native[at..at + 4].try_into().unwrap());
        assert_eq!(&native[..8], b"MTPREPAR");
        let mut at = 12;
        for case in 0..word(8) {
            let index = word(at) as usize;
            let height = word(at + 4) as u8;
            at += 8;
            let layers = prepare(&file.profile(index, height).unwrap());
            assert_eq!(layers.len(), word(at + 24) as usize);
            for (i, layer) in layers.iter().enumerate() {
                let start = at + 28 + i * 0x122c;
                assert_eq!(
                    layer.points.len(),
                    word(start + 40) as usize,
                    "case {case} layer {i} point count"
                );
                for (j, point) in layer.points.iter().enumerate() {
                    let p = start + 44 + j * 36;
                    assert_eq!(
                        point.position.map(f32::to_bits),
                        [word(p), word(p + 4)],
                        "case {case} layer {i} point {j}"
                    );
                    assert_eq!(
                        point.edge as u32,
                        word(p + 8),
                        "case {case} layer {i} point {j} edge"
                    );
                    assert_eq!(point.group, word(p + 12));
                    assert_eq!(point.u.to_bits(), word(p + 16));
                    assert_eq!(
                        point.repetitions.to_bits(),
                        word(p + 28),
                        "case {case} layer {i} point {j} repetitions"
                    );
                }
            }
            at += 0x1ca80;
        }
        assert_eq!(at, native.len());
    }
}
