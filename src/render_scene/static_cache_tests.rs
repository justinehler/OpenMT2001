use super::*;
use crate::board_style::Style;

fn assert_scenes_bit_identical(label: &str, cold: &Scene, warm: &Scene) {
    assert_eq!(cold.draws.len(), warm.draws.len(), "{label}: draw count");
    for (index, (a, b)) in cold.draws.iter().zip(&warm.draws).enumerate() {
        let bits = |draw: &OwnedDraw| -> Vec<u32> {
            draw.vertices
                .iter()
                .flatten()
                .chain(draw.specular.iter().flatten().flatten())
                .map(|value| value.to_bits())
                .collect()
        };
        assert_eq!(
            a.active_vertices, b.active_vertices,
            "{label}: draw {index} active_vertices"
        );
        assert_eq!(
            a.view_projection.map(|m| m.map(f32::to_bits)),
            b.view_projection.map(|m| m.map(f32::to_bits)),
            "{label}: draw {index} view_projection"
        );
        assert_eq!(bits(a), bits(b), "{label}: draw {index} vertices/specular");
        assert_eq!(
            a.diffuse_alpha, b.diffuse_alpha,
            "{label}: draw {index} diffuse_alpha"
        );
        assert!(a.mode == b.mode, "{label}: draw {index} mode");
        assert_eq!(
            [a.width, a.height],
            [b.width, b.height],
            "{label}: draw {index} dims"
        );
        assert_eq!(a.rgba, b.rgba, "{label}: draw {index} texels");
        assert_eq!(a.mipmaps, b.mipmaps, "{label}: draw {index} mipmaps");
        assert_eq!(
            a.secondary.is_some(),
            b.secondary.is_some(),
            "{label}: draw {index} secondary presence"
        );
        if let (Some(x), Some(y)) = (&a.secondary, &b.secondary) {
            let uv_bits = |uv: &[[f32; 2]]| -> Vec<u32> {
                uv.iter().flatten().map(|v| v.to_bits()).collect()
            };
            assert_eq!(
                uv_bits(&x.uv),
                uv_bits(&y.uv),
                "{label}: draw {index} secondary uv"
            );
            assert_eq!(
                [x.width, x.height],
                [y.width, y.height],
                "{label}: draw {index} secondary dims"
            );
            assert_eq!(x.rgba, y.rgba, "{label}: draw {index} secondary texels");
            assert_eq!(
                x.diffuse_alpha, y.diffuse_alpha,
                "{label}: draw {index} secondary alpha"
            );
            assert_eq!(
                x.mipmaps, y.mipmaps,
                "{label}: draw {index} secondary mipmaps"
            );
        }
    }
    assert_eq!(
        cold.camera.map(f32::to_bits),
        warm.camera.map(f32::to_bits),
        "{label}: camera"
    );
    assert_eq!(
        cold.world_size.map(f32::to_bits),
        warm.world_size.map(f32::to_bits),
        "{label}: world_size"
    );
    assert_eq!(
        cold.vertex_count, warm.vertex_count,
        "{label}: vertex_count"
    );
    assert_eq!(
        cold.building_count, warm.building_count,
        "{label}: building_count"
    );
    assert_eq!(cold.diagnostics, warm.diagnostics, "{label}: diagnostics");
    assert_eq!(
        cold.inspection_buildings.len(),
        warm.inspection_buildings.len(),
        "{label}: inspection_buildings"
    );
    assert_eq!(
        cold.descriptor_spans.len(),
        warm.descriptor_spans.len(),
        "{label}: descriptor_spans len"
    );
    for (i, (a, b)) in cold
        .descriptor_spans
        .iter()
        .zip(&warm.descriptor_spans)
        .enumerate()
    {
        assert_eq!(
            (a.descriptor, a.draw, &a.vertices, a.base_colour),
            (b.descriptor, b.draw, &b.vertices, b.base_colour),
            "{label}: descriptor_span {i}"
        );
    }
    assert_eq!(
        cold.street_furniture, warm.street_furniture,
        "{label}: street_furniture"
    );
    assert_eq!(
        cold.station_details, warm.station_details,
        "{label}: station_details"
    );
    assert_eq!(cold.road_pages, warm.road_pages, "{label}: road_pages");
    assert_eq!(cold.halos.is_some(), warm.halos.is_some(), "{label}: halos");
    assert_eq!(cold.fog.is_some(), warm.fog.is_some(), "{label}: fog");
}

#[test]
fn static_cache_digest_detects_single_byte_and_range_changes() {
    use super::static_cache::{ContentDigest, merge_ranges};

    let base: Vec<u8> = (0u32..1024)
        .map(|i| (i.wrapping_mul(37) & 0xff) as u8)
        .collect();
    let d0 = ContentDigest::from_bytes(&base);
    assert_eq!(d0, ContentDigest::from_bytes(&base));
    for at in [0, 7, 31, 32, 511, 1022, 1023] {
        let mut mutated = base.clone();
        mutated[at] ^= 1;
        assert_ne!(
            d0,
            ContentDigest::from_bytes(&mutated),
            "single bit flip at offset {at} must change digest"
        );
    }
    let mut longer = base.clone();
    longer.push(0);
    assert_ne!(d0, ContentDigest::from_bytes(&longer));

    let ranges = merge_ranges(vec![(100, 200), (50, 120), (200, 250), (300, 320)]);
    assert_eq!(ranges, vec![(50, 250), (300, 320)]);
    let r0 = ContentDigest::from_archive_ranges(&base, &ranges).unwrap();
    let mut mutated_in_range = base.clone();
    mutated_in_range[175] ^= 0x80;
    assert_ne!(
        Some(r0),
        ContentDigest::from_archive_ranges(&mutated_in_range, &ranges)
    );
    let mut mutated_outside = base.clone();
    mutated_outside[10] ^= 0x80;
    assert_eq!(
        Some(r0),
        ContentDigest::from_archive_ranges(&mutated_outside, &ranges)
    );
    assert_eq!(
        None,
        ContentDigest::from_archive_ranges(&base[..200], &ranges)
    );
}

#[test]
fn original_sky_tables_match_fresh_sky_bit_for_bit() {
    let fresh = crate::sky::Sky::original();
    let fresh_uvs = fresh.cloud_coordinates();
    let cached = super::static_cache::original_sky_tables();
    assert_eq!(fresh.indices, cached.sky.indices);
    assert_eq!(
        fresh
            .positions
            .iter()
            .map(|p| p.map(f32::to_bits))
            .collect::<Vec<_>>(),
        cached
            .sky
            .positions
            .iter()
            .map(|p| p.map(f32::to_bits))
            .collect::<Vec<_>>()
    );
    assert_eq!(
        fresh_uvs
            .iter()
            .map(|uv| uv.map(f32::to_bits))
            .collect::<Vec<_>>(),
        cached
            .cloud_uvs
            .iter()
            .map(|uv| uv.map(f32::to_bits))
            .collect::<Vec<_>>()
    );
}

#[test]
fn static_cache_clear_preserves_counters() {
    let mut cache = StaticAssemblyCache::default();
    assert_eq!(cache.stats(), StaticAssemblyStats::default());
    cache.clear();
    assert_eq!(cache.stats(), StaticAssemblyStats::default());
}

#[test]
#[ignore = "requires original v1.4 executable, intro map, save and graphics assets"]
fn static_assembly_cache_matches_cold_across_hours_eras_reframes_and_resolutions() {
    let read = |key| std::fs::read(crate::fixtures::path(key)).unwrap();
    let executable = read("OPENMT2001_EXE");
    let directory = read("OPENMT2001_ARCHIVE_DIR");
    let archive = read("OPENMT2001_ARCHIVE_BIN");
    let build_file = read("OPENMT2001_BUILD_FILE");
    let suncols = read("OPENMT2001_SUNCOLS");
    let map = read("OPENMT2001_INTRO_MAP");
    let map_text = std::str::from_utf8(&map).unwrap();
    let store = crate::executable::game_data::extract(
        &PeImage::parse(&executable).unwrap(),
        crate::executable::notice::Report::current(),
    )
    .unwrap();
    let style = Style::from_v14(&PeImage::with_game_data(&executable, &store).unwrap()).unwrap();
    let camera_a = crate::flyby::CameraSample {
        eye: [0., 180., 220.],
        target: [0., 0., 0.],
        up: [0., 1., 0.],
        vertical_fov: 45.,
    };
    let camera_b = crate::flyby::CameraSample {
        eye: [110., 135., -95.],
        target: [-15., 0., 25.],
        up: [0., 1., 0.],
        vertical_fov: 53.,
    };
    let camera_c = crate::flyby::CameraSample {
        eye: [-80., 210., 160.],
        target: [20., 5., -10.],
        up: [0., 1., 0.],
        vertical_fov: 53.,
    };
    let mut cache = StaticAssemblyCache::default();

    for (step, (phase, camera, dims, era)) in [
        (5, camera_a, (1280, 960), 1930),
        (9, camera_b, (1024, 768), 1960),
        (19, camera_a, (1920, 1080), 2000),
        (20, camera_b, (1280, 960), 2000),
    ]
    .into_iter()
    .enumerate()
    {
        let make_request = || Request {
            build_file: &build_file,
            source: Source::Map(map_text),
            original: Some(OriginalAssets {
                executable: &executable,
                directory: &directory,
                archive: &archive,
            }),
            suncols: Some(&suncols),
            phase: Some(phase),
            camera: Some(camera),
            width: dims.0,
            height: dims.1,
            animated: true,
        };
        let mut cold =
            assemble_with_style_data(make_request(), Some(&style), Some(&store)).unwrap();
        let mut warm = assemble_with_static_cache(
            make_request(),
            Some(&style),
            Some(&store),
            Some(&mut cache),
        )
        .unwrap();
        let tag = format!("step {step} h={phase} {}x{} era={era}", dims.0, dims.1);
        assert_scenes_bit_identical(&tag, &cold, &warm);

        // Apply era switch, camera reframe (trap d: sky/cloud/star view_projection),
        // environment tick, and daylight relighting on both cold and cached scenes.
        cold.set_street_furniture_era(era).unwrap();
        warm.set_street_furniture_era(era).unwrap();
        cold.reframe(camera_c).unwrap();
        warm.reframe(camera_c).unwrap();
        cold.advance_environment(42 + step as u32, camera_c.eye)
            .unwrap();
        warm.advance_environment(42 + step as u32, camera_c.eye)
            .unwrap();
        let next_hour = (phase + 3) % 24;
        cold.advance_daylight(next_hour, 137, camera_c).unwrap();
        warm.advance_daylight(next_hour, 137, camera_c).unwrap();
        assert_scenes_bit_identical(&format!("{tag} post-reframe+relight"), &cold, &warm);
    }

    let stats = cache.stats();
    assert_eq!(stats.setup_board_misses, 1);
    assert_eq!(stats.setup_board_hits, 3);
    assert_eq!(stats.font_panels_misses, 1);
    assert_eq!(stats.font_panels_hits, 3);
    assert_eq!(stats.sky_stars_misses, 1);
    assert_eq!(stats.sky_stars_hits, 3);
    assert_eq!(stats.halos_misses, 1);
    assert_eq!(stats.halos_hits, 3);
    assert_eq!(stats.scenery_misses, 1);
    assert_eq!(stats.scenery_hits, 3);
}

#[test]
#[ignore = "requires original v1.4 executable, intro map and graphics assets"]
fn static_assembly_cache_invalidates_on_board_style_resolution_and_content() {
    let read = |key| std::fs::read(crate::fixtures::path(key)).unwrap();
    let executable = read("OPENMT2001_EXE");
    let directory = read("OPENMT2001_ARCHIVE_DIR");
    let archive = read("OPENMT2001_ARCHIVE_BIN");
    let build_file = read("OPENMT2001_BUILD_FILE");
    let suncols = read("OPENMT2001_SUNCOLS");
    let map = read("OPENMT2001_INTRO_MAP");
    let map_text = std::str::from_utf8(&map).unwrap();
    let store = crate::executable::game_data::extract(
        &PeImage::parse(&executable).unwrap(),
        crate::executable::notice::Report::current(),
    )
    .unwrap();
    let style_a = Style::from_v14(&PeImage::with_game_data(&executable, &store).unwrap()).unwrap();
    let mut style_b = style_a.clone();
    style_b.pavement[0] ^= 0x0011_2233;
    assert_ne!(style_a, style_b);

    let camera = crate::flyby::CameraSample {
        eye: [0., 180., 220.],
        target: [0., 0., 0.],
        up: [0., 1., 0.],
        vertical_fov: 45.,
    };
    fn make_req<'a>(
        map_text: &'a str,
        suncols: &'a [u8],
        camera: crate::flyby::CameraSample,
        exe: &'a [u8],
        dir: &'a [u8],
        arc: &'a [u8],
        bf: &'a [u8],
    ) -> Request<'a> {
        Request {
            build_file: bf,
            source: Source::Map(map_text),
            original: Some(OriginalAssets {
                executable: exe,
                directory: dir,
                archive: arc,
            }),
            suncols: Some(suncols),
            phase: Some(9),
            camera: Some(camera),
            width: 1280,
            height: 960,
            animated: true,
        }
    }

    let mut cache = StaticAssemblyCache::default();

    // 1. Cold build warms all five caches; second identical build hits all five.
    let warm1 = assemble_with_static_cache(
        make_req(
            map_text,
            &suncols,
            camera,
            &executable,
            &directory,
            &archive,
            &build_file,
        ),
        Some(&style_a),
        Some(&store),
        Some(&mut cache),
    )
    .unwrap();
    let s1 = cache.stats();
    assert_eq!(
        (
            s1.setup_board_misses,
            s1.font_panels_misses,
            s1.sky_stars_misses,
            s1.halos_misses,
            s1.scenery_misses
        ),
        (1, 1, 1, 1, 1)
    );
    let warm2 = assemble_with_static_cache(
        make_req(
            map_text,
            &suncols,
            camera,
            &executable,
            &directory,
            &archive,
            &build_file,
        ),
        Some(&style_a),
        Some(&store),
        Some(&mut cache),
    )
    .unwrap();
    assert_scenes_bit_identical("repeat warm", &warm1, &warm2);
    let s2 = cache.stats();
    assert_eq!(
        (
            s2.setup_board_hits,
            s2.font_panels_hits,
            s2.sky_stars_hits,
            s2.halos_hits,
            s2.scenery_hits
        ),
        (1, 1, 1, 1, 1)
    );

    // 2. Changing board style invalidates setup/board + scenery, while
    //    font_panels, sky_stars, and halos remain cached hits.
    let cold_b = assemble_with_style_data(
        make_req(
            map_text,
            &suncols,
            camera,
            &executable,
            &directory,
            &archive,
            &build_file,
        ),
        Some(&style_b),
        Some(&store),
    )
    .unwrap();
    let warm_b = assemble_with_static_cache(
        make_req(
            map_text,
            &suncols,
            camera,
            &executable,
            &directory,
            &archive,
            &build_file,
        ),
        Some(&style_b),
        Some(&store),
        Some(&mut cache),
    )
    .unwrap();
    assert_scenes_bit_identical("style change", &cold_b, &warm_b);
    let s3 = cache.stats();
    assert_eq!(
        s3.setup_board_misses, 2,
        "style must invalidate setup/board"
    );
    assert_eq!(
        s3.scenery_misses, 2,
        "style must invalidate scenery pavements"
    );
    assert_eq!(
        s3.font_panels_hits, 2,
        "style must not invalidate font_panels"
    );
    assert_eq!(s3.sky_stars_hits, 2, "style must not invalidate sky_stars");
    assert_eq!(s3.halos_hits, 2, "style must not invalidate halos");

    // 3. Changing FontPanels display_width invalidates font_panels cleanly.
    let atlas_800 = cache
        .font_panels_atlas_for_width(&executable, &directory, &archive, 800, Some(&store))
        .unwrap();
    let s4 = cache.stats();
    assert_eq!(
        s4.font_panels_misses, 2,
        "display_width 1280->800 must miss"
    );
    let atlas_800_again = cache
        .font_panels_atlas_for_width(&executable, &directory, &archive, 800, Some(&store))
        .unwrap();
    assert!(Arc::ptr_eq(&atlas_800, &atlas_800_again));
    assert_eq!(cache.stats().font_panels_hits, 3);

    // 4. Changing archive content (flip one texel byte in halo textures)
    //    invalidates halos and produces bit-identical output to cold build.
    let index = ArchiveIndex::parse(&directory, archive.len() as u64).unwrap();
    let halo_entry = index.find(crate::light_halos::TEXTURES).unwrap();
    let mut mutated_archive = archive.clone();
    let texel_offset = (halo_entry.offset + halo_entry.length - 1) as usize;
    mutated_archive[texel_offset] ^= 0xff;
    let misses_before = cache.stats();
    let cold_arc = assemble_with_style_data(
        make_req(
            map_text,
            &suncols,
            camera,
            &executable,
            &directory,
            &mutated_archive,
            &build_file,
        ),
        Some(&style_b),
        Some(&store),
    )
    .unwrap();
    let warm_arc = assemble_with_static_cache(
        make_req(
            map_text,
            &suncols,
            camera,
            &executable,
            &directory,
            &mutated_archive,
            &build_file,
        ),
        Some(&style_b),
        Some(&store),
        Some(&mut cache),
    )
    .unwrap();
    assert_scenes_bit_identical("mutated archive", &cold_arc, &warm_arc);
    assert_eq!(
        cache.stats().halos_misses,
        misses_before.halos_misses + 1,
        "archive halo texture edit must invalidate halos cache"
    );

    // 5. Changing executable content invalidates executable-keyed caches.
    let mut mutated_exe = executable.clone();
    mutated_exe.push(0);
    let misses_before = cache.stats();
    let warm_exe = assemble_with_static_cache(
        make_req(
            map_text,
            &suncols,
            camera,
            &mutated_exe,
            &directory,
            &archive,
            &build_file,
        ),
        Some(&style_b),
        Some(&store),
        Some(&mut cache),
    )
    .unwrap();
    let cold_exe = assemble_with_style_data(
        make_req(
            map_text,
            &suncols,
            camera,
            &mutated_exe,
            &directory,
            &archive,
            &build_file,
        ),
        Some(&style_b),
        Some(&store),
    )
    .unwrap();
    assert_scenes_bit_identical("mutated executable", &cold_exe, &warm_exe);
    let after_exe = cache.stats();
    assert_eq!(
        after_exe.setup_board_misses,
        misses_before.setup_board_misses + 1
    );
    assert_eq!(
        after_exe.font_panels_misses,
        misses_before.font_panels_misses + 1
    );
    assert_eq!(
        after_exe.sky_stars_misses,
        misses_before.sky_stars_misses + 1
    );
    assert_eq!(after_exe.halos_misses, misses_before.halos_misses + 1);
    assert_eq!(after_exe.scenery_misses, misses_before.scenery_misses + 1);
}

#[test]
#[ignore = "requires original v1.4 executable, save and graphics assets"]
fn static_assembly_cache_wall_time_comparison() {
    let read = |key| std::fs::read(crate::fixtures::path(key)).unwrap();
    let executable = read("OPENMT2001_EXE");
    let directory = read("OPENMT2001_ARCHIVE_DIR");
    let archive = read("OPENMT2001_ARCHIVE_BIN");
    let build_file = read("OPENMT2001_BUILD_FILE");
    let suncols = read("OPENMT2001_SUNCOLS");
    let save = read("OPENMT2001_SAVE_ONE");
    let store = crate::executable::game_data::extract(
        &PeImage::parse(&executable).unwrap(),
        crate::executable::notice::Report::current(),
    )
    .unwrap();
    let style = Style::from_v14(&PeImage::with_game_data(&executable, &store).unwrap()).unwrap();
    let camera = crate::flyby::CameraSample {
        eye: [0., 180., 220.],
        target: [0., 0., 0.],
        up: [0., 1., 0.],
        vertical_fov: 45.,
    };
    let req = || Request {
        build_file: &build_file,
        source: Source::Save(&save),
        original: Some(OriginalAssets {
            executable: &executable,
            directory: &directory,
            archive: &archive,
        }),
        suncols: Some(&suncols),
        phase: Some(12),
        camera: Some(camera),
        width: 1280,
        height: 960,
        animated: true,
    };
    let mut cache = StaticAssemblyCache::default();
    // Warm up caches once.
    let first =
        assemble_with_static_cache(req(), Some(&style), Some(&store), Some(&mut cache)).unwrap();
    let cold_started = std::time::Instant::now();
    let cold = assemble_with_style_data(req(), Some(&style), Some(&store)).unwrap();
    let cold_time = cold_started.elapsed();
    let warm_started = std::time::Instant::now();
    let warm =
        assemble_with_static_cache(req(), Some(&style), Some(&store), Some(&mut cache)).unwrap();
    let warm_time = warm_started.elapsed();
    assert_scenes_bit_identical("save one cold vs warm", &cold, &warm);
    assert_scenes_bit_identical("save one first vs warm", &first, &warm);
    assert!(
        cache.stats().building_mesh_hits > 0,
        "warm rebuild must hit per-building mesh cache: {:?}",
        cache.stats()
    );
    eprintln!(
        "STATIC_CACHE_ASSEMBLY SAVE_ONE: cold={cold_time:?} warm={warm_time:?} stats={:?}",
        cache.stats()
    );
}
