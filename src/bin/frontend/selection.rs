//! City inspection selection using original pavement bounds and box narrow phase.
#[path = "selection_hover_colour.rs"]
pub mod hover_colour;
use openmt2001::{
    archive::ArchiveIndex,
    board::{Block, Board},
    game_data::presentation::PickingBoxFaces,
    mesh::CachedMesh,
    pe::PeImage,
};

pub use openmt2001::pavement_resource;

/// 483030 aims at the first three category identities of a district record.
/// Only district camera targets need them, so absence is reported at that use.
fn district_camera_categories(image: &PeImage<'_>) -> Result<[[i32; 3]; 12], String> {
    let membership = image
        .game_data()?
        .get(openmt2001::game_data::world::GROUP_MEMBERSHIP)
        .map_err(|e| e.to_string())?;
    Ok(membership.categories.map(|[a, b, c, _]| [a, b, c]))
}

pub struct Assets {
    pub blocks: Vec<Block>,
    center: [f32; 3],
    camera_districts: Result<[[i32; 3]; 12], String>,
    camera_category_centers: [[f32; 2]; 52],
    pavement: pavement_resource::Directory,
    marker: crate::ui::Surface,
    box_faces: PickingBoxFaces,
}
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Hit {
    pub category: usize,
    pub building: Option<usize>,
}

#[derive(Clone, Copy, Debug, Default)]
pub struct PickPolicy {
    pub disabled: bool,
    pub restriction: openmt2001::picking::Restriction,
}

impl PickPolicy {
    pub fn from_projection(source: openmt2001::process_runtime::PickingProjection) -> Self {
        let id = |value: i32| (value != -1).then_some(value as u32);
        Self {
            disabled: source.common == 0,
            restriction: if source.block != 0 {
                openmt2001::picking::Restriction::Block(id(source.block_id))
            } else if source.building != 0 {
                openmt2001::picking::Restriction::Building(id(source.building_id))
            } else {
                openmt2001::picking::Restriction::None
            },
        }
    }

    pub fn hover_mode(self) -> openmt2001::picking::HoverMode {
        use openmt2001::picking::{HoverMode, Restriction};
        if self.disabled {
            HoverMode::Disabled
        } else {
            match self.restriction {
                Restriction::None => HoverMode::Unrestricted(None),
                Restriction::Block(id) => HoverMode::Blocks(id),
                Restriction::Building(id) => HoverMode::SelectedBuildings(id),
            }
        }
    }

    pub fn restricted(self) -> bool {
        self.restriction != openmt2001::picking::Restriction::None
    }

    /// Script restrictions take precedence over the Shift resident pool.
    pub fn person_pool(self, left_shift: bool, strategic: bool) -> bool {
        left_shift && !strategic && !self.disabled && !self.restricted()
    }

    /// The disabled controller leaves primary untouched. Otherwise 4c2ded
    /// reaches the footer without showing primary on a fixed hit;
    /// 4c2e6f clears it on miss. Do not manufacture a business caption.
    pub fn retains_caption(self, strategic: bool, hit: Option<Hit>) -> bool {
        self.disabled
            || strategic
                && matches!(self.restriction, openmt2001::picking::Restriction::Block(_))
                && hit.is_some()
    }
}

/// Cross from the UI canvas to the matching world projection only for picking.
fn world_pointer(point: [i32; 2], size: [f32; 2]) -> [i32; 2] {
    [
        (point[0] as f32 * (size[0] / 1280.)).round() as i32,
        (point[1] as f32 * (size[1] / 960.)).round() as i32,
    ]
}

/// 4c2ba0 switches to pool 6899a0 while left Shift is held in normal city
/// mode. It starts a fresh nearest depth: buildings/vehicles do not occlude
/// this descriptor-only query. Strategic mode continues its property picker.
pub fn person_pick(
    people: Option<&crate::people_scene::Layer>,
    camera: openmt2001::flyby::CameraSample,
    scene: &openmt2001::render_scene::Scene,
    detail: u32,
    point: [i32; 2],
    left_shift: bool,
) -> Result<Option<crate::tooltip::world::Target>, String> {
    people.map_or(Ok(None), |people| {
        people.pick(
            camera,
            detail,
            scene.draw_distance_scale(),
            scene.world_size,
            world_pointer(point, scene.world_size),
            left_shift,
        )
    })
}

/// Geometry is independent of camera frames; only the world pulse phase moves it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct MarkerState {
    selected: Option<Hit>,
    hovered: Option<Hit>,
    /// `picking::pulse_phase` bits, so a held (paused) phase compares equal and
    /// a moving sub-tick phase invalidates the retained geometry.
    pulse_phase: u64,
    residents: bool,
}

pub struct ResidentMarkers<'a> {
    pub people: Option<&'a crate::people_scene::Layer>,
    pub hits: [Option<openmt2001::render_scene::DescriptorId>; 2],
    pub view: crate::people_scene::MarkerView,
    /// Whole logic tick, or its sub-tick value under Smooth Animations.
    pub tick: f64,
}

/// Original 4b880c updates each category's dynamic +0xb8 bit1 from 4e0a10.
/// Picking already uses the matching 4e07d0/4e0910 classifier; share its
/// transformed box rather than substituting a category-center depth test.
pub struct CategoryFrustum {
    view: [f32; 12],
    projection: openmt2001::picking::QueryProjection,
}

impl CategoryFrustum {
    #[cfg(test)]
    pub fn new(camera: openmt2001::flyby::CameraSample) -> Result<Self, String> {
        Self::with_distance_scale(camera, 1., [1280., 960.])
    }

    pub fn with_distance_scale(
        camera: openmt2001::flyby::CameraSample,
        scale: f32,
        world_size: [f32; 2],
    ) -> Result<Self, String> {
        let [near, far] = openmt2001::camera::city_clip_scaled(camera.eye[1], scale)?;
        Ok(Self {
            view: openmt2001::camera::scene_view_with_up(camera.eye, camera.target, camera.up),
            projection: openmt2001::picking::QueryProjection::new(
                world_size[0],
                world_size[1],
                camera.vertical_fov,
                near,
                far,
            )?,
        })
    }

    pub fn category(
        &self,
        id: usize,
        center: [f32; 2],
        model_height: Option<f32>,
    ) -> Result<(openmt2001::picking::QueryBox, bool), String> {
        use openmt2001::{camera, picking};
        let bounds = picking::category_bounds(model_height)?;
        let height = bounds[2][1];
        let radius = ((f64::from(height) * 0.5).powi(2) + 3362.).sqrt() as f32;
        let transform = camera::translated_scene_view(self.view, [center[0], 0., center[1]]);
        let object_center = camera::transform_scene_point(transform, [0., height * 0.5, 0.]);
        let bounds = bounds.map(|point| camera::transform_scene_point(transform, point));
        let visible = self.projection.visible(&bounds, object_center, radius);
        Ok((
            picking::QueryBox {
                id: id as u32,
                bounds,
                center: object_center,
                radius,
            },
            visible,
        ))
    }

    pub fn visible(
        &self,
        id: usize,
        center: [f32; 2],
        model_height: Option<f32>,
    ) -> Result<bool, String> {
        Ok(self.category(id, center, model_height)?.1)
    }
}

/// Synthetic projected bounds for pool-separation tests; not a city picker.
#[cfg(test)]
pub fn pick_objects(
    projection: &openmt2001::picking::QueryProjection,
    faces: &PickingBoxFaces,
    view: [f32; 12],
    objects: &[openmt2001::render_scene::InspectionObject],
    point: [i32; 2],
    nearest: &mut f32,
) -> Result<Option<usize>, String> {
    let mut hit = None;
    for (id, object) in objects.iter().enumerate() {
        let bounds = object
            .bounds
            .map(|p| openmt2001::camera::transform_scene_point(view, p));
        let center = openmt2001::camera::transform_scene_point(view, object.center);
        if projection.visible(&bounds, center, object.radius)
            && projection.query(faces, &bounds, center, object.radius, point, nearest)?
        {
            hit = Some(id);
        }
    }
    Ok(hit)
}

impl Assets {
    pub fn load(
        image: &PeImage<'_>,
        directory: &ArchiveIndex,
        archive: &[u8],
    ) -> Result<Self, String> {
        let board = Board::from_v14(image)?;
        let camera_category_centers = board.category_geometry().centers;
        let blocks = board.blocks;
        let camera_districts = district_camera_categories(image);
        let entry = directory
            .find("gamedata2/New_building stuff/pavement.tm")
            .ok_or("missing pavement selection bounds")?;
        let mesh = CachedMesh::parse(
            &archive[entry.offset as usize..(entry.offset + entry.length) as usize],
        )?;
        let definition = mesh.model_definition()?;
        // Install the SAME computed CPU definition and exact archive source.
        // This finite resource is not the native mesh/material/render manager.
        let pavement = pavement_resource::Directory::install(
            pavement_resource::LoadedPavement::from_loaded(directory, archive, entry, definition)?,
        )?;
        let f = |i: usize| f32::from_le_bytes(definition[i * 4..i * 4 + 4].try_into().unwrap());
        let entry = directory
            .find("gamedata2/bounding_box/bound_tubed.tm")
            .ok_or("missing selection marker mesh")?;
        let marker_mesh = CachedMesh::parse(
            &archive[entry.offset as usize..(entry.offset + entry.length) as usize],
        )?;
        if marker_mesh.parts.len() != 1 {
            return Err("unsupported selection marker parts".into());
        }
        let part = &marker_mesh.parts[0];
        let name = marker_mesh.texture_names[part.texture as usize];
        let entry = directory
            .find(&format!("gamedata2/bounding_box/{name}"))
            .or_else(|| directory.find(name))
            .ok_or("missing selection marker texture")?;
        let textures = openmt2001::texture::TextureSet::parse(
            &archive[entry.offset as usize..(entry.offset + entry.length) as usize],
        )
        .map_err(|e| e.to_string())?;
        let mut marker = crate::ui::Surface::from_cached_texture(&textures.textures[0]);
        let positions = marker_mesh.positions(0)?;
        let uvs = marker_mesh.uvs();
        for i in part.vertex_indices() {
            marker.vertices.push([
                positions[i][0],
                positions[i][1],
                -positions[i][2],
                1.,
                1.,
                1.,
                uvs[i][0],
                uvs[i][1],
            ]);
            marker.alpha.push(255);
        }
        let box_faces = *image
            .game_data()?
            .get(openmt2001::game_data::presentation::PICKING_BOX_FACES)
            .map_err(|e| e.to_string())?;
        Ok(Self {
            box_faces,
            marker,
            blocks,
            center: [f(24), f(25), f(26)],
            camera_districts,
            camera_category_centers,
            pavement,
        })
    }
    /// Sole retained occupied definition owner; callers resolve typed bindings.
    pub fn pavement_resource(&self) -> &pavement_resource::Directory {
        &self.pavement
    }
    pub fn pavement_definition(&self) -> Result<[u8; 116], String> {
        self.pavement.binding()?.definition()
    }
    #[cfg(any(test, feature = "test-support"))]
    pub fn marker_test_mesh(&mut self) {
        self.marker.vertices = vec![
            [0.; 8],
            [1., 0., 0., 0., 0., 0., 0., 0.],
            [0., 1., 0., 0., 0., 0., 0., 0.],
        ];
        self.marker.alpha = vec![255; 3];
    }
    /// Actual asset removal only. Root must retire dependent Pool allocations
    /// BEFORE calling this, replacing Assets, or dropping the process owner.
    pub fn retire_pavement_resource(&mut self) -> Result<(), String> {
        self.pavement.retire()
    }
    #[cfg(any(test, feature = "test-support"))]
    pub fn descriptor_test_assets(blocks: Vec<Block>, definition: [u8; 116]) -> Self {
        // Authored test fixture only; never used as a live/default producer.
        let center = [24, 25, 26].map(|i| {
            f32::from_bits(u32::from_le_bytes(
                definition[i * 4..i * 4 + 4].try_into().unwrap(),
            ))
        });
        let mut camera_category_centers = [[0.; 2]; 52];
        for block in &blocks {
            camera_category_centers[block.id] = block.center;
        }
        Self {
            blocks,
            center,
            camera_districts: Ok([[0, -1, -1]; 12]),
            camera_category_centers,
            marker: crate::ui::Surface::solid(),
            box_faces: PickingBoxFaces::authored(),
            pavement: pavement_resource::Directory::synthetic(definition),
        }
    }
    #[cfg(any(test, feature = "test-support"))]
    pub fn replace_descriptor_test_resource(
        &mut self,
        definition: [u8; 116],
    ) -> Result<(), String> {
        self.pavement.replace_synthetic(definition)?;
        self.center = [24, 25, 26].map(|i| {
            f32::from_bits(u32::from_le_bytes(
                definition[i * 4..i * 4 + 4].try_into().unwrap(),
            ))
        });
        Ok(())
    }
    /// Refresh the retained marker geometry only on identity/scene invalidation
    /// or a new selected pulse phase. A paused world keeps the same tick.
    pub fn refresh_marker_surface(
        &self,
        state: &mut Option<MarkerState>,
        hits: [Option<Hit>; 2],
        scene: &openmt2001::render_scene::Scene,
        world_tick: impl Into<f64>,
        invalidated: bool,
    ) -> Result<Option<crate::ui::Surface>, String> {
        let world_tick = world_tick.into();
        let [selected, hovered] = hits;
        let next = MarkerState {
            residents: false,
            selected,
            hovered,
            pulse_phase: if selected.is_some() {
                openmt2001::picking::pulse_phase(world_tick).to_bits()
            } else {
                0
            },
        };
        if !invalidated && *state == Some(next) {
            return Ok(None);
        }
        let surface = self.marker_surface(selected, hovered, scene, world_tick)?;
        *state = Some(next);
        Ok(Some(surface))
    }

    /// Resident poses and visibility can change while their identities and the
    /// pulse phase stay fixed, so rebuild that part on every live submission.
    pub fn refresh_world_marker_surface(
        &self,
        state: &mut Option<MarkerState>,
        hits: [Option<Hit>; 2],
        scene: &openmt2001::render_scene::Scene,
        frame: ResidentMarkers<'_>,
        invalidated: bool,
    ) -> Result<Option<crate::ui::Surface>, String> {
        let resident_active = frame.hits.iter().any(Option::is_some);
        let invalidated = invalidated || resident_active || state.is_some_and(|s| s.residents);
        let Some(mut surface) =
            self.refresh_marker_surface(state, hits, scene, frame.tick, invalidated)?
        else {
            return Ok(None);
        };
        if let Some(people) = frame.people {
            for (index, descriptor) in frame.hits.into_iter().enumerate() {
                let Some(descriptor) = descriptor else {
                    continue;
                };
                if index == 1 && Some(descriptor) == frame.hits[0] {
                    continue;
                }
                for marker in people.markers(frame.view, descriptor, index == 0, frame.tick)? {
                    // Reuse the resident matrix builder for arbitrary inherited
                    // pitch/yaw/roll. Corner scale is independent of actor scale.
                    let mut pose = [0; 284];
                    for (start, values) in [
                        (4, marker.position),
                        (0x10, marker.rotation),
                        (0x1c, marker.scale),
                    ] {
                        for (axis, value) in values.into_iter().enumerate() {
                            pose[start + axis * 4..start + axis * 4 + 4]
                                .copy_from_slice(&value.to_le_bytes());
                        }
                    }
                    let matrix = crate::people_scene::object_matrix(&pose)?;
                    let matrix = std::array::from_fn(|i| matrix[i / 3][i % 3]);
                    for vertex in &self.marker.vertices {
                        let mut v = *vertex;
                        v[..3].copy_from_slice(&openmt2001::camera::transform_scene_point(
                            matrix,
                            [vertex[0], vertex[1], vertex[2]],
                        ));
                        for (axis, shift) in [16, 8, 0].into_iter().enumerate() {
                            v[3 + axis] = ((marker.color >> shift) & 255) as f32 / 255.;
                        }
                        surface.vertices.push(v);
                        surface.alpha.push((marker.color >> 24) as u8);
                    }
                }
            }
        }
        state.as_mut().unwrap().residents = resident_active;
        Ok(Some(surface))
    }

    /// Submit the selected target, hover property and related hover building.
    pub fn marker_surface(
        &self,
        selected: Option<Hit>,
        hovered: Option<Hit>,
        scene: &openmt2001::render_scene::Scene,
        world_tick: impl Into<f64>,
    ) -> Result<crate::ui::Surface, String> {
        let world_tick = world_tick.into();
        let mut surface = self.marker.clone();
        surface.vertices.clear();
        surface.alpha.clear();
        // 0x4b47e0 compares descriptor and related-building identities separately.
        let hover_property = hovered
            .filter(|hit| selected.is_none_or(|current| current.category != hit.category))
            .map(|hit| Hit {
                building: None,
                ..hit
            });
        let hover_building = hovered.filter(|hit| {
            hit.building.is_some() && hit.building != selected.and_then(|current| current.building)
        });
        for (index, selected) in [
            (selected, true),
            (hover_property, false),
            (hover_building, false),
        ] {
            let Some(index) = index else { continue };
            let block = &self.blocks[index.category];
            let (bounds, translation) = if let Some(building) = index.building {
                let building = &scene.inspection_buildings[building];
                (building.bounds, building.translation)
            } else {
                (
                    openmt2001::picking::category_bounds(
                        scene.category_model_heights.get(&block.id).copied(),
                    )?,
                    [block.center[0], 0., block.center[1]],
                )
            };
            let markers = openmt2001::picking::block_markers_at(
                &bounds,
                translation,
                if selected { 0xff00fe00 } else { 0x9f5f5ffe },
                selected,
                world_tick,
            )?;
            for marker in markers {
                // 004e0b50 -> 004e3380, specialized to the original corner
                // rotations (Z=0). Degree conversion is stored as float first.
                let radians = |v: f32| f64::from((f64::from(v) * f64::from(0.017453292f32)) as f32);
                let (sx, cx) = radians(marker.rotation[0]).sin_cos();
                let (sy, cy) = radians(marker.rotation[1]).sin_cos();
                let sy = f64::from(sy as f32);
                let scale = f64::from(marker.scale[0]);
                let matrix = [
                    cy * scale,
                    0.,
                    sy * scale,
                    sy * sx * scale,
                    cx * scale,
                    -cy * sx * scale,
                    -sy * cx * scale,
                    sx * scale,
                    cy * cx * scale,
                ]
                .map(|v| v as f32);
                for vertex in &self.marker.vertices {
                    let mut v = *vertex;
                    for j in 0..3 {
                        v[j] = (f64::from(vertex[2]) * f64::from(matrix[6 + j])
                            + f64::from(vertex[1]) * f64::from(matrix[3 + j])
                            + f64::from(vertex[0]) * f64::from(matrix[j])
                            + f64::from(marker.position[j])) as f32;
                    }
                    for (j, shift) in [16, 8, 0].into_iter().enumerate() {
                        v[3 + j] = ((marker.color >> shift) & 255) as f32 / 255.;
                    }
                    surface.vertices.push(v);
                    surface.alpha.push((marker.color >> 24) as u8);
                }
            }
        }
        Ok(surface)
    }
    /// The quoted SceneBuilding is assembled alone, so its exact model bounds
    /// can use the same original bound_tubed marker as a selected city building.
    pub fn preview_marker_surface(
        &self,
        scene: &openmt2001::render_scene::Scene,
    ) -> Result<crate::ui::Surface, String> {
        if scene.inspection_buildings.len() != 1 {
            return Err("Planning preview must contain one building".into());
        }
        let category = self
            .blocks
            .iter()
            .position(|block| block.id == scene.inspection_buildings[0].category)
            .ok_or("Planning preview category missing")?;
        self.marker_surface(
            Some(Hit {
                category,
                building: Some(0),
            }),
            None,
            scene,
            0,
        )
    }
    /// 482580 consumes actor translation and model center SEPARATELY, with
    /// retained x87 addition. Do not feed already-rounded center(index).
    /// Original44faf0 creates pavement descriptors at [blockX,0,blockZ].
    pub fn camera_block_initialization(
        &self,
        category_id: u32,
        height_word: u32,
        radius_word: u32,
    ) -> Result<openmt2001::camera::primary::BlockInitialization, String> {
        let block = self
            .blocks
            .iter()
            .find(|block| block.id == category_id as usize)
            .filter(|block| block.flags & 1 == 0)
            .ok_or("Camera category has no active immutable pavement descriptor")?;
        Ok(openmt2001::camera::primary::BlockInitialization {
            actor_translation: [block.center[0].to_bits(), 0, block.center[1].to_bits()],
            model_offsets: self.center.map(f32::to_bits),
            height_word,
            radius_word,
        })
    }
    /// 483030 reads the ordered three property indices, not every block
    /// bearing the district colour. X retains extended precision; Z spills.
    pub fn camera_district_center(&self, district: u32) -> Result<[u32; 3], String> {
        use openmt2001::x87::Sum;
        let row = self
            .camera_districts
            .as_ref()
            .map_err(Clone::clone)?
            .get(district as usize)
            .ok_or("district index outside original table")?;
        let mut x = Sum::from_i32(0);
        let mut z = 0f32;
        let mut count = 0;
        for &category in row {
            if category == -1 {
                continue;
            }
            let center = self
                .camera_category_centers
                .get(category as usize)
                .ok_or("district property index outside original table")?;
            x.add_f32(center[0]).map_err(str::to_owned)?;
            let mut sum = Sum::from_f32(z).map_err(str::to_owned)?;
            sum.add_f32(center[1]).map_err(str::to_owned)?;
            z = sum.to_f32();
            count += 1;
        }
        let divisor = Sum::from_f32(count as f32).map_err(str::to_owned)?;
        x.div(divisor).map_err(str::to_owned)?;
        let mut z = Sum::from_f32(z).map_err(str::to_owned)?;
        z.div(divisor).map_err(str::to_owned)?;
        Ok([x.to_f32().to_bits(), 0, z.to_f32().to_bits()])
    }
    pub fn center(&self, index: usize) -> [f32; 3] {
        let block = &self.blocks[index];
        [
            block.center[0] + self.center[0],
            self.center[1],
            block.center[1] + self.center[2],
        ]
    }
    pub fn pick(
        &self,
        camera: openmt2001::flyby::CameraSample,
        scene: &openmt2001::render_scene::Scene,
        point: [i32; 2],
        previous: Option<Hit>,
    ) -> Option<Hit> {
        self.pick_with_policy(camera, scene, point, previous, PickPolicy::default(), false)
    }

    /// Compatibility entry point for callers applying only a runtime building filter.
    pub fn pick_restricted(
        &self,
        camera: openmt2001::flyby::CameraSample,
        scene: &openmt2001::render_scene::Scene,
        point: [i32; 2],
        previous: Option<Hit>,
        only_building: Option<u32>,
    ) -> Option<Hit> {
        self.pick_mode(
            camera,
            scene,
            point,
            previous,
            openmt2001::picking::HoverMode::Unrestricted(only_building),
            false,
        )
    }

    pub fn pick_tutorial(
        &self,
        camera: openmt2001::flyby::CameraSample,
        scene: &openmt2001::render_scene::Scene,
        point: [i32; 2],
        previous: Option<Hit>,
        picking: openmt2001::tutorial_two_interaction::State,
        strategic: bool,
    ) -> Option<Hit> {
        self.pick_mode(
            camera,
            scene,
            point,
            previous,
            picking.hover_mode(),
            strategic,
        )
    }

    pub fn pick_with_policy(
        &self,
        camera: openmt2001::flyby::CameraSample,
        scene: &openmt2001::render_scene::Scene,
        point: [i32; 2],
        previous: Option<Hit>,
        policy: PickPolicy,
        strategic: bool,
    ) -> Option<Hit> {
        self.pick_mode(
            camera,
            scene,
            point,
            previous,
            policy.hover_mode(),
            strategic,
        )
    }

    /// Live controller queries must distinguish a miss from invalid geometry.
    pub fn try_pick_with_policy(
        &self,
        camera: openmt2001::flyby::CameraSample,
        scene: &openmt2001::render_scene::Scene,
        point: [i32; 2],
        previous: Option<Hit>,
        policy: PickPolicy,
        strategic: bool,
    ) -> Result<Option<Hit>, String> {
        self.try_pick_mode(
            camera,
            scene,
            point,
            previous,
            policy.hover_mode(),
            strategic,
        )
    }

    fn pick_mode(
        &self,
        camera: openmt2001::flyby::CameraSample,
        scene: &openmt2001::render_scene::Scene,
        point: [i32; 2],
        previous: Option<Hit>,
        mode: openmt2001::picking::HoverMode,
        strategic: bool,
    ) -> Option<Hit> {
        self.try_pick_mode(camera, scene, point, previous, mode, strategic)
            .ok()
            .flatten()
    }

    fn try_pick_mode(
        &self,
        camera: openmt2001::flyby::CameraSample,
        scene: &openmt2001::render_scene::Scene,
        point: [i32; 2],
        previous: Option<Hit>,
        mode: openmt2001::picking::HoverMode,
        strategic: bool,
    ) -> Result<Option<Hit>, String> {
        use openmt2001::{camera as cpu, picking};
        if mode == picking::HoverMode::Disabled {
            return Ok(None);
        }
        let frustum = CategoryFrustum::with_distance_scale(
            camera,
            scene.draw_distance_scale(),
            scene.world_size,
        )?;
        let view = frustum.view;
        let projection = &frustum.projection;
        let mut categories = Vec::new();
        let mut category_indices = Vec::new();
        let mut building_indices = Vec::new();
        for (index, block) in self
            .blocks
            .iter()
            .enumerate()
            .filter(|(_, b)| b.flags & 1 == 0)
        {
            let (bounds, visible) = frustum.category(
                block.id,
                block.center,
                scene.category_model_heights.get(&block.id).copied(),
            )?;
            let mut indices = Vec::new();
            let mut buildings = Vec::new();
            for (i, b) in scene
                .inspection_buildings
                .iter()
                .enumerate()
                .filter(|(_, b)| b.category == block.id)
            {
                let transform = cpu::translated_scene_view(view, b.translation);
                buildings.push(picking::QueryBox {
                    // Only 4c3020's optional filter consumes this ID. Returned
                    // hits use building_indices below, never a pool/save slot.
                    id: if matches!(
                        mode,
                        picking::HoverMode::Unrestricted(Some(_))
                            | picking::HoverMode::SelectedBuildings(_)
                    ) {
                        b.runtime_slot.or(b.saved_slot).unwrap_or(i)
                    } else {
                        b.saved_slot.unwrap_or(i)
                    } as u32,
                    bounds: b.bounds.map(|p| cpu::transform_scene_point(transform, p)),
                    center: cpu::transform_scene_point(transform, b.center),
                    radius: b.radius,
                });
                indices.push(i);
            }
            categories.push(picking::QueryCategory {
                bounds,
                visible,
                buildings,
            });
            category_indices.push(index);
            building_indices.push(indices);
        }
        let previous =
            previous.and_then(|hit| category_indices.iter().position(|i| *i == hit.category));
        // Pointer remains in the fixed 1280x960 UI until this world boundary.
        let point = world_pointer(point, scene.world_size);
        let hit = picking::hover_mode(
            projection,
            &self.box_faces,
            &categories,
            previous,
            point,
            mode,
            strategic,
        )?;
        let Some(hit) = hit else { return Ok(None) };
        Ok(Some(Hit {
            category: category_indices[hit.category],
            // 0x4c2ba0/0x4c3020: ordinary business inspection belongs to
            // the committed property. A neighbouring property stays the
            // descriptor target, including when the committed box is culled.
            building: hit
                .building
                .filter(|_| strategic || previous.is_none_or(|current| current == hit.category))
                .map(|i| building_indices[hit.category][i]),
        }))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// See `VERSION_SETS` in the executable text-field tests.
    #[test]
    #[ignore = "requires VERSION_SETS, ARCHIVE_DIR and ARCHIVE_BIN"]
    fn supplied_releases_aim_district_cameras_like_1_4() {
        use openmt2001::{fixtures, packed_language::PackedLanguage};
        let Some(root) = fixtures::optional("VERSION_SETS") else {
            eprintln!("skipped: private release sets not configured");
            return;
        };
        let directory = std::fs::read(fixtures::path("ARCHIVE_DIR")).unwrap();
        let archive = std::fs::read(fixtures::path("ARCHIVE_BIN")).unwrap();
        let index = ArchiveIndex::parse(&directory, archive.len() as u64).unwrap();
        let mut reference = None;
        for version in ["v14", "v10", "v12", "v13"] {
            let release = root.join(version);
            let bytes = std::fs::read(release.join("mc.exe")).unwrap();
            let bank = PackedLanguage::load(&release.join("language/tycoon")).unwrap();
            let source = PeImage::parse(&bytes).unwrap().with_source_language(&bank);
            // As the city loads it: a retained store behind the same file.
            let image = PeImage::with_game_data(&bytes, source.game_data().unwrap()).unwrap();
            let assets = Assets::load(&image, &index, &archive).unwrap();
            let rows = district_camera_categories(&image).unwrap();
            // A district without members has no centre on any release.
            let centers: Vec<_> = (0..12)
                .map(|district| assets.camera_district_center(district).ok())
                .collect();
            for (district, row) in rows.iter().enumerate() {
                let populated = row.iter().any(|&id| id != -1);
                assert_eq!(
                    centers[district].is_some(),
                    populated,
                    "{version}: district {district}"
                );
            }
            let aimed = centers.iter().flatten().count();
            match &reference {
                None => {
                    // On 1.4 these are the very cells read before.
                    for (district, row) in rows.iter().enumerate() {
                        for (slot, &id) in row.iter().enumerate() {
                            let at = 0x5397ac + district as u32 * 60 + slot as u32 * 4;
                            assert_eq!(id.to_le_bytes(), image.at(at, 4).unwrap());
                        }
                    }
                    reference = Some(centers);
                }
                Some(expected) => assert!(&centers == expected, "{version}: district centres"),
            }
            println!("{version}: 12 district results agree ({aimed} centres)");
        }
    }

    #[test]
    fn district_camera_categories_come_from_named_membership() {
        // The image holds nothing where 1.4 keeps its district table.
        let mut bytes = vec![0; 0x200];
        bytes[..2].copy_from_slice(b"MZ");
        bytes[0x3c] = 0x80;
        bytes[0x80..0x84].copy_from_slice(b"PE\0\0");
        bytes[0x84..0x86].copy_from_slice(&0x14cu16.to_le_bytes());
        bytes[0x94] = 32;
        bytes[0x98..0x9a].copy_from_slice(&0x10bu16.to_le_bytes());
        bytes[0xb4..0xb8].copy_from_slice(&0x400000u32.to_le_bytes());
        let membership =
            std::array::from_fn(|i| std::array::from_fn(|j| ((i + j * 12) % 52) as i32));
        let data =
            openmt2001::game_data::testing::authored_membership([0; 52], membership).unwrap();
        let image = PeImage::with_test_game_data(&bytes, data).unwrap();
        let rows = district_camera_categories(&image).unwrap();
        for (district, row) in rows.iter().enumerate() {
            assert_eq!(row[..], membership[district][..3]);
        }
    }

    #[test]
    fn resident_pool_requires_enabled_unrestricted_normal_picking() {
        let mut policy = PickPolicy::default();
        assert!(policy.person_pool(true, false));
        assert!(!policy.person_pool(false, false));
        assert!(!policy.person_pool(true, true));
        policy.disabled = true;
        assert!(!policy.person_pool(true, false));
        policy.disabled = false;
        for restriction in [
            openmt2001::picking::Restriction::Block(Some(8)),
            openmt2001::picking::Restriction::Building(None),
        ] {
            policy.restriction = restriction;
            assert!(!policy.person_pool(true, false));
        }
    }

    #[test]
    fn script_projection_replaces_restrictions_and_world_reset_clears_them() {
        use openmt2001::{picking::Restriction, process_runtime::PickingWrite};
        let process = openmt2001::process_runtime::test_fixture();
        let policy = || PickPolicy::from_projection(process.picking_projection().unwrap());
        process.picking_write(PickingWrite::Block(Some(8))).unwrap();
        assert_eq!(policy().restriction, Restriction::Block(Some(8)));
        assert!(policy().retains_caption(
            true,
            Some(Hit {
                category: 8,
                building: None
            })
        ));
        assert!(!policy().retains_caption(true, None));
        assert!(!policy().retains_caption(
            false,
            Some(Hit {
                category: 8,
                building: None
            })
        ));
        process.picking_write(PickingWrite::DisableAll).unwrap();
        assert!(policy().disabled);
        process.picking_write(PickingWrite::EnableAll).unwrap();
        assert!(!policy().disabled);
        assert_eq!(policy().restriction, Restriction::Block(Some(8)));
        process
            .picking_write(PickingWrite::Block(Some(-1)))
            .unwrap();
        assert_eq!(policy().restriction, Restriction::Block(None));
        process.picking_write(PickingWrite::Building(None)).unwrap();
        assert_eq!(policy().restriction, Restriction::Building(None));
        process
            .picking_write(PickingWrite::Building(Some(42)))
            .unwrap();
        assert_eq!(policy().restriction, Restriction::Building(Some(42)));
        process.world_controller_reset4c2b80().unwrap();
        assert_eq!(policy().restriction, Restriction::None);
        assert!(!policy().disabled);
    }

    #[test]
    fn frame_layout_wide_projection_picks_the_right_edge() {
        use crate::render_settings::FrameLayout::{Aspect, Stretch, Widescreen};
        use glam::{Mat4, Vec3, Vec4};
        use openmt2001::camera;
        let sample = openmt2001::flyby::CameraSample {
            eye: [0., 100., 0.],
            target: [0., 100., 1.],
            up: [0., 1., 0.],
            vertical_fov: openmt2001::gameplay_values::camera::CITY_VERTICAL_FOV,
        };
        for layout in [Stretch, Aspect, Widescreen] {
            let size = crate::frame_target::world_logical_size([1920, 1080], layout);
            let [near, far] = camera::city_clip(sample.eye[1]).unwrap();
            let projection =
                camera::projection_for_size(sample.vertical_fov, near, far, size, [0., 1., 0., 1.])
                    .unwrap();
            let matrix = Mat4::from_cols_array(&projection)
                * Mat4::from_cols_array(&camera::view_with_up(
                    sample.eye,
                    sample.target,
                    sample.up,
                ));
            // At 94% NDC X this category lies outside the old 4:3 frustum.
            let x = 0.94 * 800. / projection[0];
            let center = [x, 800.];
            let frustum = CategoryFrustum::with_distance_scale(sample, 1., size).unwrap();
            let (bounds, visible) = frustum.category(0, center, Some(200.)).unwrap();
            assert!(visible);
            let clip = matrix * Vec3::new(x, 100., 800.).extend(1.);
            let ui = [(clip.x / clip.w + 1.) * 640., (1. - clip.y / clip.w) * 480.];
            assert!((clip.x / clip.w - 0.94).abs() < 0.00001);
            let point = world_pointer(ui.map(|v| v.round() as i32), size);
            let categories = [openmt2001::picking::QueryCategory {
                bounds,
                visible,
                buildings: vec![],
            }];
            let hit = openmt2001::picking::hover(
                &frustum.projection,
                &PickingBoxFaces::authored(),
                &categories,
                None,
                point,
            )
            .unwrap()
            .unwrap();
            assert_eq!(hit.category, 0);
            // Unproject the same edge and depth back to the original world point.
            let restored =
                matrix.inverse() * Vec4::new(clip.x / clip.w, clip.y / clip.w, clip.z / clip.w, 1.);
            assert!((restored.x / restored.w - x).abs() < 0.1);
            assert!((restored.z / restored.w - 800.).abs() < 0.1);
        }
    }

    #[test]
    fn frame_layout_widescreen_picks_left_and_right_wings_across_all_aspect_ratios() {
        use crate::render_settings::FrameLayout::Widescreen;
        use glam::{Mat4, Vec3};
        use openmt2001::camera;
        let sample = openmt2001::flyby::CameraSample {
            eye: [0., 100., 0.],
            target: [0., 100., 1.],
            up: [0., 1., 0.],
            vertical_fov: openmt2001::gameplay_values::camera::CITY_VERTICAL_FOV,
        };
        let [near, far] = camera::city_clip(sample.eye[1]).unwrap();
        let view =
            Mat4::from_cols_array(&camera::view_with_up(sample.eye, sample.target, sample.up));
        for window in [
            [1440, 900],  // 16:10
            [3024, 1964], // 14" MacBook Pro Retina (2x)
            [1920, 1080], // 16:9
            [2560, 1440], // 16:9 QHD
            [3440, 1440], // 21:9 ultrawide
            [1024, 768],  // 4:3
        ] {
            let size = crate::frame_target::world_logical_size(window, Widescreen);
            let projection =
                camera::projection_for_size(sample.vertical_fov, near, far, size, [0., 1., 0., 1.])
                    .unwrap();
            let matrix = Mat4::from_cols_array(&projection) * view;
            let frustum = CategoryFrustum::with_distance_scale(sample, 1., size).unwrap();
            // Test left wing (-0.92 NDC), center (0.0 NDC), and right wing (+0.92 NDC).
            for ndc_x in [-0.92_f32, 0.0, 0.92] {
                let x = ndc_x * 800. / projection[0];
                let (bounds, visible) = frustum.category(0, [x, 800.], Some(200.)).unwrap();
                assert!(visible, "{window:?} ndc_x={ndc_x}");
                let clip = matrix * Vec3::new(x, 100., 800.).extend(1.);
                let ui = [(clip.x / clip.w + 1.) * 640., (1. - clip.y / clip.w) * 480.];
                let point = world_pointer(ui.map(|v| v.round() as i32), size);
                let categories = [openmt2001::picking::QueryCategory {
                    bounds,
                    visible,
                    buildings: vec![],
                }];
                let hit = openmt2001::picking::hover(
                    &frustum.projection,
                    &PickingBoxFaces::authored(),
                    &categories,
                    None,
                    point,
                )
                .unwrap()
                .expect("widescreen mouse pick must hit target in wing");
                assert_eq!(hit.category, 0, "{window:?} ndc_x={ndc_x}");
            }
        }
    }

    #[test]
    fn draw_distance_scale_extends_category_culling() {
        let sample = openmt2001::flyby::CameraSample {
            eye: [0., 10., 0.],
            target: [0., 10., -1.],
            up: [0., 1., 0.],
            vertical_fov: openmt2001::gameplay_values::camera::CITY_VERTICAL_FOV,
        };
        for (scale, far) in [(1., 3000.), (2., 6000.)] {
            let frustum =
                CategoryFrustum::with_distance_scale(sample, scale, [1280., 960.]).unwrap();
            assert!(frustum.visible(0, [0., -2000.], Some(20.)).unwrap());
            assert!(!frustum.visible(0, [0., -6500.], Some(20.)).unwrap());
            assert_eq!(
                frustum.visible(0, [0., -4500.], Some(20.)).unwrap(),
                scale == 2.
            );
            // Tree foliage switches at the same submission depth under either
            // policy: only the far clipping plane changes.
            for (depth, expected) in [(299., 299), (300., 300)] {
                let bounds = [[0., 0., depth]; 8];
                let visible = frustum.projection.visible(&bounds, [0., 0., depth], 1.);
                assert_eq!(
                    openmt2001::trees::submission_depth(visible, depth).unwrap(),
                    expected
                );
            }
            let [near, _] = openmt2001::camera::city_clip(sample.eye[1]).unwrap();
            let original_projection = openmt2001::picking::QueryProjection::new(
                1280.,
                960.,
                sample.vertical_fov,
                near,
                far,
            )
            .unwrap();
            for depth in [0.5, 1., 2999., 3001., 5999., 6001.] {
                let bounds = [[0., 0., depth]; 8];
                assert_eq!(
                    frustum.projection.visible(&bounds, [0., 0., depth], 1.),
                    original_projection.visible(&bounds, [0., 0., depth], 1.)
                );
            }
        }
    }

    fn synthetic_scene() -> openmt2001::render_scene::Scene {
        // A synthetic square model supplies a real Scene without original assets/GPU.
        let mut build = [0u8; 204];
        for (index, word) in [
            (0, 0x4c6d4266u32),
            (1, 9),
            (2, 204),
            (11, 4),
            (12, 100), // points
            (13, 4),
            (14, 132), // point attributes
            (15, 1),
            (16, 136), // polygon
            (17, 1),
            (18, 140), // attribute range
            (19, 1),
            (20, 144), // layer
            (21, 1),
            (22, 176), // model
        ] {
            build[index * 4..index * 4 + 4].copy_from_slice(&word.to_le_bytes());
        }
        for (i, point) in [[-1f32, -1.], [1., -1.], [1., 1.], [-1., 1.]]
            .into_iter()
            .enumerate()
        {
            for (axis, value) in point.into_iter().enumerate() {
                let at = 100 + i * 8 + axis * 4;
                build[at..at + 4].copy_from_slice(&value.to_le_bytes());
            }
        }
        build[136..140].copy_from_slice(&(4u32 << 24).to_le_bytes());
        build[156..160].copy_from_slice(&10f32.to_le_bytes());
        build[160] = 1; // flat roof
        build[180..184].copy_from_slice(&1u32.to_le_bytes()); // one model layer
        openmt2001::render_scene::assemble(openmt2001::render_scene::Request {
            build_file: &build,
            source: openmt2001::render_scene::Source::Model {
                index: 0,
                height: 4,
                variation: 0,
            },
            original: None,
            suncols: None,
            phase: None,
            camera: None,
            width: crate::frame_target::LOGICAL_SIZE[0],
            height: crate::frame_target::LOGICAL_SIZE[1],
            animated: false,
        })
        .unwrap()
    }

    #[test]
    fn live_hover_query_reports_invalid_projection_and_keeps_a_real_miss_empty() {
        let scene = synthetic_scene();
        let assets = Assets::descriptor_test_assets(vec![], [0; 116]);
        let mut camera = openmt2001::flyby::CameraSample {
            eye: [0., 7., -90.],
            target: [0., 7., 0.],
            up: [0., 1., 0.],
            vertical_fov: 47.,
        };
        let pick = |camera, policy| {
            assets.try_pick_with_policy(camera, &scene, [317, 229], None, policy, false)
        };
        assert_eq!(pick(camera, PickPolicy::default()), Ok(None));
        camera.vertical_fov = f32::NAN;
        assert_eq!(
            pick(camera, PickPolicy::default()),
            Err("unsupported picking projection".into())
        );
        // Disabled picking never reaches the malformed query.
        assert_eq!(
            pick(
                camera,
                PickPolicy {
                    disabled: true,
                    ..Default::default()
                }
            ),
            Ok(None)
        );
    }

    #[test]
    fn live_hover_query_propagates_invalid_category_geometry() {
        let mut scene = synthetic_scene();
        let assets = Assets::descriptor_test_assets(
            vec![Block {
                id: 0,
                name: "Quarry Test Lot".into(),
                text_id: 731,
                kind: 0,
                center: [0.; 2],
                size: [76.; 2],
                pavement_color: 0,
                flags: 0,
                street_sides: 0,
            }],
            [0; 116],
        );
        let camera = openmt2001::flyby::CameraSample {
            eye: [0., 7., -90.],
            target: [0., 7., 0.],
            up: [0., 1., 0.],
            vertical_fov: 47.,
        };
        scene.category_model_heights.insert(0, f32::NAN);
        assert_eq!(
            assets.try_pick_with_policy(
                camera,
                &scene,
                [317, 229],
                None,
                PickPolicy::default(),
                false
            ),
            Err("unsupported category model height".into())
        );
    }

    #[test]
    fn building_filter_uses_runtime_identity_but_hits_keep_scene_indices() {
        use openmt2001::{picking::Restriction, render_scene::InspectionBuilding};
        let mut scene = synthetic_scene();
        let assets = Assets::descriptor_test_assets(
            vec![Block {
                id: 0,
                name: "Block".into(),
                text_id: 1,
                kind: 0,
                center: [0.; 2],
                size: [82.; 2],
                pavement_color: 0,
                flags: 0,
                street_sides: 0,
            }],
            [0; 116],
        );
        let camera = openmt2001::flyby::CameraSample {
            eye: [0., 5., -100.],
            target: [0., 5., 0.],
            up: [0., 1., 0.],
            vertical_fov: 45.,
        };
        let bounds = std::array::from_fn(|i| {
            [
                if i & 1 == 0 { -5. } else { 5. },
                if i & 2 == 0 { 0. } else { 10. },
                if i & 4 == 0 { -5. } else { 5. },
            ]
        });
        scene.inspection_buildings = vec![InspectionBuilding {
            category: 0,
            category_position: 0,
            saved_slot: Some(9),
            runtime_slot: Some(42),
            lot: [0; 4],
            height: 10,
            kind: 0,
            quality: 0,
            saved_business: None,
            initialized_business: None,
            initialized_apartment: None,
            saved_owner_character: None,
            camera_entrance: None,
            bounds,
            center: [0., 5., 0.],
            radius: 9.,
            translation: [0.; 3],
        }];
        let expected = Some(Hit {
            category: 0,
            building: Some(0),
        });
        let selected = Some(Hit {
            category: 0,
            building: None,
        });
        let pick = |restriction| {
            assets.pick_with_policy(
                camera,
                &scene,
                [640, 480],
                selected,
                PickPolicy {
                    disabled: false,
                    restriction,
                },
                false,
            )
        };
        assert_eq!(assets.pick(camera, &scene, [640, 480], selected), expected);
        assert_eq!(pick(Restriction::Building(None)), expected);
        assert_eq!(pick(Restriction::Building(Some(42))), expected);
        assert_eq!(pick(Restriction::Building(Some(9))), None);
        // Neither pool slot is a presentation-vector index. Every admitted
        // pick still identifies the same row that panels/captions consume.
        let hit = assets.pick(camera, &scene, [640, 480], selected).unwrap();
        let row = &scene.inspection_buildings[hit.building.unwrap()];
        assert_eq!((row.saved_slot, row.runtime_slot), (Some(9), Some(42)));
    }

    fn non_property_draw_does_not_capture_hover(kind: u16) {
        use openmt2001::{mesh, render::SurfaceMode, render_scene::InspectionBuilding};
        let mut scene = synthetic_scene();
        let assets = Assets::descriptor_test_assets(
            vec![Block {
                id: 0,
                name: "Block".into(),
                text_id: 1,
                kind: 0,
                center: [0.; 2],
                size: [82.; 2],
                pavement_color: 0,
                flags: 0,
                street_sides: 0,
            }],
            [0; 116],
        );
        let sample = openmt2001::flyby::CameraSample {
            eye: [0., 5., -100.],
            target: [0., 5., 0.],
            up: [0., 1., 0.],
            vertical_fov: 45.,
        };
        // A rendered non-property object is in front of a building/block.
        // Kinds 3/5/6 belong to separate pools, not 4c2ba0's 688740 walk.
        let mut draw = openmt2001::render_scene::OwnedDraw::texture_page(
            SurfaceMode::StaticOpaque,
            1,
            1,
            vec![255; 4].into(),
        );
        draw.vertices = vec![
            [-5., 0., -50., 1., 1., 1., 0., 0.],
            [5., 0., -50., 1., 1., 1., 1., 0.],
            [0., 10., -50., 1., 1., 1., 0.5, 1.],
        ];
        // Pin that the pointer actually intersects the foreground volume.
        let definition = mesh::model_definition(
            &draw
                .vertices
                .iter()
                .flat_map(|v| v[..3].iter().flat_map(|f| f.to_le_bytes()))
                .collect::<Vec<_>>(),
        )
        .unwrap();
        let f = |at| f32::from_le_bytes(definition[at..at + 4].try_into().unwrap());
        let bounds = std::array::from_fn(|i| [f(i * 12), f(i * 12 + 4), -f(i * 12 + 8)]);
        let center = [f(96), f(100), -f(104)];
        let frustum = CategoryFrustum::new(sample).unwrap();
        let mut foreground_depth = 1_000_000.;
        assert!(
            frustum
                .projection
                .query(
                    &PickingBoxFaces::authored(),
                    &bounds.map(|p| openmt2001::camera::transform_scene_point(frustum.view, p)),
                    openmt2001::camera::transform_scene_point(frustum.view, center),
                    f(112),
                    [640, 480],
                    &mut foreground_depth,
                )
                .unwrap()
        );
        scene.draws.push(draw);
        scene.inspection_buildings = vec![InspectionBuilding {
            category: 0,
            category_position: 0,
            saved_slot: None,
            runtime_slot: Some(0),
            lot: [0; 4],
            height: 10,
            kind: 0,
            quality: 0,
            saved_business: None,
            initialized_business: None,
            initialized_apartment: None,
            saved_owner_character: None,
            camera_entrance: None,
            bounds,
            center,
            radius: f(112),
            translation: [0., 0., 100.],
        }];
        let building = Some(Hit {
            category: 0,
            building: Some(0),
        });
        assert_eq!(
            assets.pick(sample, &scene, [640, 480], None),
            building,
            "kind {kind}"
        );
        // The nearer forbidden building must not win and then be rejected:
        // the permitted building behind it still participates in the query.
        let mut farther = scene.inspection_buildings[0].clone();
        farther.runtime_slot = Some(8);
        farther.saved_slot = Some(77);
        farther.translation[2] += 20.;
        scene.inspection_buildings.push(farther);
        let mut gate = openmt2001::tutorial_two_interaction::State::default();
        gate.enable_building_picking(Some(8));
        assert_eq!(
            assets.pick_restricted(
                sample,
                &scene,
                [640, 480],
                None,
                gate.building_restriction()
            ),
            Some(Hit {
                category: 0,
                building: Some(1)
            }),
        );
        gate.enable_building_picking(Some(99));
        assert_eq!(
            assets
                .pick_restricted(
                    sample,
                    &scene,
                    [640, 480],
                    None,
                    gate.building_restriction()
                )
                .and_then(|hit| hit.building),
            None,
        );
        gate.enable_building_picking(None);
        assert_eq!(
            assets.pick_restricted(
                sample,
                &scene,
                [640, 480],
                None,
                gate.building_restriction()
            ),
            building,
        );
        scene.inspection_buildings.pop();
        let language = openmt2001::packed_language::PackedLanguage::test_rows(vec![
            (0..224).map(|i| i as u8).collect(),
            b"Block".iter().map(|b| b - 32).collect(),
        ]);
        // An unlinked building suppresses its caption; the foreground object
        // must not replace it with a Vehicle/Subway/Parking literal caption.
        assert_eq!(
            crate::tooltip::world::caption(
                building.map(Into::into),
                &assets.blocks,
                &scene.inspection_buildings,
                &[],
                None,
                &language,
            )
            .unwrap(),
            None
        );
        scene.inspection_buildings.clear();
        let hit = assets.pick(sample, &scene, [640, 480], None);
        assert_eq!(
            hit,
            Some(Hit {
                category: 0,
                building: None
            }),
            "kind {kind}"
        );
        assert_eq!(
            crate::tooltip::world::caption(
                hit.map(Into::into),
                &assets.blocks,
                &[],
                &[],
                None,
                &language,
            )
            .unwrap(),
            Some(b"Block".iter().map(|b| b - 32).collect())
        );
        assert_eq!(assets.pick(sample, &scene, [0, 0], None), None);
    }

    #[test]
    fn tutorial_building_hover_filters_before_depth_competition() {
        non_property_draw_does_not_capture_hover(4);
    }

    #[test]
    fn road_vehicle_hover_keeps_property_behind_it() {
        non_property_draw_does_not_capture_hover(3);
    }
    #[test]
    fn subway_entrance_hover_keeps_property_behind_it() {
        non_property_draw_does_not_capture_hover(5);
    }
    #[test]
    fn parking_entrance_hover_keeps_property_behind_it() {
        non_property_draw_does_not_capture_hover(6);
    }

    #[test]
    fn marker_refresh_tracks_world_phase_without_animating_hover_or_render_frames() {
        let scene = synthetic_scene();
        let blocks = [0., 200.]
            .into_iter()
            .enumerate()
            .map(|(id, x)| Block {
                id,
                name: format!("Block {id}"),
                text_id: 0,
                kind: 0,
                center: [x, 0.],
                size: [82.; 2],
                pavement_color: 0,
                flags: 0,
                street_sides: 0,
            })
            .collect();
        let mut assets = Assets::descriptor_test_assets(blocks, [0; 116]);
        // One synthetic triangle per corner lets us inspect final draw vertices.
        assets.marker.vertices = vec![
            [0., 0., 0., 1., 1., 1., 0., 0.],
            [1., 0., 0., 1., 1., 1., 1., 0.],
            [0., 1., 0., 1., 1., 1., 0., 1.],
        ];
        assets.marker.alpha = vec![255; 3];
        let selected = Some(Hit {
            category: 0,
            building: None,
        });
        let hovered = Some(Hit {
            category: 1,
            building: None,
        });
        let mut state = None;
        let mut refresh = |tick, hits, invalidated| {
            assets
                .refresh_marker_surface(&mut state, hits, &scene, tick, invalidated)
                .unwrap()
        };
        let first = refresh(0, [selected, hovered], false).unwrap();
        for _ in 0..100 {
            assert!(refresh(0, [selected, hovered], false).is_none());
        }
        let second = refresh(15, [selected, hovered], false).unwrap();
        let split = 8 * assets.marker.vertices.len();
        assert_eq!(first.vertices.len(), split * 2);
        assert_eq!(second.vertices.len(), split * 2);
        let bounds = openmt2001::picking::category_bounds(None).unwrap();
        // One bracket per box corner: four upper, four lower. At phase 15
        // the original pulse has unit expansion, so each anchor is exact.
        for (corner, vertices) in second.vertices[..split]
            .as_chunks::<3>()
            .0
            .iter()
            .enumerate()
        {
            assert_eq!(&vertices[0][..3], &bounds[corner]);
        }
        assert_eq!(bounds.iter().filter(|point| point[1] == 0.).count(), 4);
        assert_eq!(bounds.iter().filter(|point| point[1] > 0.).count(), 4);
        assert_ne!(&first.vertices[..split], &second.vertices[..split]);
        for (a, b) in first.vertices[..split]
            .iter()
            .zip(&second.vertices[..split])
        {
            assert_ne!(&a[..3], &b[..3], "selected bounds must expand with phase");
            assert_eq!(&a[3..6], &[0., 246. / 255., 0.]);
            assert_eq!(&b[3..6], &[0., 127. / 255., 0.]);
        }
        assert_eq!(&first.vertices[split..], &second.vertices[split..]);
        assert!(
            second.vertices[split..]
                .iter()
                .all(|v| v[3..6] == [95. / 255., 95. / 255., 254. / 255.])
        );
        assert!(second.alpha[..split].iter().all(|&a| a == 255));
        assert!(second.alpha[split..].iter().all(|&a| a == 159));
        assert!(refresh(15, [selected, hovered], false).is_none());
        assert!(
            refresh(47, [selected, hovered], false).is_none(),
            "same repeating phase"
        );
        assert!(
            refresh(47, [selected, hovered], true).is_some(),
            "scene invalidation still refreshes"
        );

        let duplicate = refresh(15, [selected, selected], false).unwrap();
        assert_eq!(duplicate.vertices, second.vertices[..split]);
        let hover_only = refresh(15, [None, hovered], false).unwrap();
        assert_eq!(hover_only.vertices, second.vertices[split..]);
        assert!(refresh(16, [None, hovered], false).is_none());
    }

    #[test]
    fn smooth_marker_phase_moves_between_ticks_and_holds_when_the_clock_holds() {
        let scene = synthetic_scene();
        let blocks = [0., 200.]
            .into_iter()
            .enumerate()
            .map(|(id, x)| Block {
                id,
                name: format!("Block {id}"),
                text_id: 0,
                kind: 0,
                center: [x, 0.],
                size: [82.; 2],
                pavement_color: 0,
                flags: 0,
                street_sides: 0,
            })
            .collect();
        let mut assets = Assets::descriptor_test_assets(blocks, [0; 116]);
        assets.marker.vertices = vec![
            [0., 0., 0., 1., 1., 1., 0., 0.],
            [1., 0., 0., 1., 1., 1., 1., 0.],
            [0., 1., 0., 1., 1., 1., 0., 1.],
        ];
        assets.marker.alpha = vec![255; 3];
        let selected = Some(Hit {
            category: 0,
            building: None,
        });
        let mut state = None;
        let mut refresh = |tick: f64| {
            assets
                .refresh_marker_surface(&mut state, [selected, None], &scene, tick, false)
                .unwrap()
        };
        let whole = refresh(20.).unwrap();
        // A held (paused) sub-tick phase keeps the retained geometry: no rebuild.
        for _ in 0..50 {
            assert!(refresh(20.).is_none());
        }
        // Each new sub-tick fraction rebuilds, and lands between its neighbours.
        let quarter = refresh(20.25).unwrap();
        let half = refresh(20.5).unwrap();
        assert!(refresh(20.5).is_none());
        let next = refresh(21.).unwrap();
        let x = |surface: &crate::ui::Surface| surface.vertices[1][0];
        let (a, q, h, b) = (x(&whole), x(&quarter), x(&half), x(&next));
        assert!(a != b);
        assert!((q - a).abs() < (h - a).abs() && (h - a).abs() < (b - a).abs());
        assert!(((h - a) - (b - a) / 2.).abs() < 1e-4);
        // Whole ticks keep the original repeating 32-tick phase.
        assert!(refresh(21. + 32.).is_none());
    }

    #[test]
    fn hover_property_and_related_building_markers_compare_separate_identities() {
        use openmt2001::render_scene::InspectionBuilding;
        let mut scene = synthetic_scene();
        let blocks = [0., 200.]
            .into_iter()
            .enumerate()
            .map(|(id, x)| Block {
                id,
                name: format!("Alpha {id}"),
                text_id: 0,
                kind: 0,
                center: [x, 0.],
                size: [80.; 2],
                pavement_color: 0,
                flags: 0,
                street_sides: 0,
            })
            .collect();
        let bounds = std::array::from_fn(|i| {
            [
                if i & 1 == 0 { -6. } else { 6. },
                if i & 2 == 0 { 0. } else { 12. },
                if i & 4 == 0 { -6. } else { 6. },
            ]
        });
        scene.inspection_buildings = [(0, 0.), (0, 20.), (1, 200.)]
            .into_iter()
            .map(|(category, x)| InspectionBuilding {
                category,
                category_position: 0,
                runtime_slot: None,
                saved_slot: None,
                lot: [0; 4],
                height: 8,
                kind: 0,
                quality: 0,
                saved_business: None,
                initialized_business: None,
                initialized_apartment: None,
                saved_owner_character: None,
                camera_entrance: None,
                bounds,
                center: [0., 6., 0.],
                radius: 12.,
                translation: [x, 0., 0.],
            })
            .collect();
        let mut assets = Assets::descriptor_test_assets(blocks, [0; 116]);
        // Each zero-position triangle vertex exposes its corner marker anchor.
        assets.marker.vertices = vec![[0.; 8]; 3];
        assets.marker.alpha = vec![255; 3];
        let property = |category| Hit {
            category,
            building: None,
        };
        let building = |index: usize| Hit {
            category: scene.inspection_buildings[index].category,
            building: Some(index),
        };
        // Raw submission keeps independent descriptor/related identities for
        // strategic and uncommitted views. Ordinary city admission is covered
        // through the live hover producer in intro/draw/hover_tests.rs.
        let cases = [
            (None, building(0), vec![property(0), building(0)]),
            (Some(property(0)), building(0), vec![building(0)]),
            (Some(building(0)), building(0), vec![]),
            (Some(building(0)), property(0), vec![]),
            (Some(building(0)), building(1), vec![building(1)]),
            (
                Some(building(0)),
                building(2),
                vec![property(1), building(2)],
            ),
            (
                Some(property(1)),
                building(0),
                vec![property(0), building(0)],
            ),
            (Some(building(0)), property(1), vec![property(1)]),
        ];
        for (selected, hovered, expected_hover) in cases {
            let surface = assets
                .marker_surface(selected, Some(hovered), &scene, 7)
                .unwrap();
            let expected: Vec<_> = selected
                .into_iter()
                .map(|hit| (hit, true))
                .chain(expected_hover.into_iter().map(|hit| (hit, false)))
                .flat_map(|(hit, committed)| {
                    let (bounds, translation) = hit.building.map_or_else(
                        || {
                            (
                                openmt2001::picking::category_bounds(None).unwrap(),
                                [assets.blocks[hit.category].center[0], 0., 0.],
                            )
                        },
                        |index| {
                            let building = &scene.inspection_buildings[index];
                            (building.bounds, building.translation)
                        },
                    );
                    openmt2001::picking::block_markers(
                        &bounds,
                        translation,
                        if committed { 0xff00fe00 } else { 0x9f5f5ffe },
                        committed,
                        7,
                    )
                    .unwrap()
                })
                .collect();
            assert_eq!(
                surface.vertices.len(),
                expected.len() * 3,
                "{selected:?}, {hovered:?}"
            );
            for (vertices, marker) in surface.vertices.as_chunks::<3>().0.iter().zip(expected) {
                assert_eq!(vertices[0][..3], marker.position);
                let color = [16, 8, 0].map(|shift| ((marker.color >> shift) & 255) as f32 / 255.);
                assert_eq!(vertices[0][3..6], color);
            }
            assert_eq!(surface.alpha.len(), surface.vertices.len());
        }
    }

    #[test]
    fn strategic_categories_pick_at_their_rendered_positions() {
        use glam::{Mat4, Vec3};
        use openmt2001::{camera, picking};
        let sample = crate::navigation::strategic_camera(0.1);
        let frustum = CategoryFrustum::new(sample).unwrap();
        // Separated synthetic categories exercise the edges as well as center.
        let centers = [[-400., -350.], [400., -350.], [-400., 350.], [400., 350.]];
        let categories = centers
            .into_iter()
            .enumerate()
            .map(|(id, center)| {
                let (bounds, visible) = frustum.category(id, center, None).unwrap();
                picking::QueryCategory {
                    bounds,
                    visible,
                    buildings: vec![],
                }
            })
            .collect::<Vec<_>>();
        let [near, far] = camera::city_clip(sample.eye[1]).unwrap();
        for [width, height] in [[800, 600], [1024, 768]] {
            let projection = camera::projection(
                sample.vertical_fov,
                near,
                far,
                width,
                height,
                [0., 1., 0., 1.],
            )
            .unwrap();
            let matrix = Mat4::from_cols_array(&projection)
                * Mat4::from_cols_array(&camera::view_with_up(
                    sample.eye,
                    sample.target,
                    sample.up,
                ));
            for (id, center) in centers.into_iter().enumerate() {
                let clip = matrix * Vec3::new(center[0], 0., center[1]).extend(1.);
                let pixel = [
                    (clip.x / clip.w + 1.) * width as f32 * 0.5,
                    (1. - clip.y / clip.w) * height as f32 * 0.5,
                ];
                let point = [
                    (pixel[0] * crate::frame_target::LOGICAL_SIZE[0] as f32 / width as f32) as i32,
                    (pixel[1] * crate::frame_target::LOGICAL_SIZE[1] as f32 / height as f32) as i32,
                ];
                let hit = picking::hover(
                    &frustum.projection,
                    &PickingBoxFaces::authored(),
                    &categories,
                    None,
                    point,
                )
                .unwrap()
                .unwrap();
                assert_eq!(hit.category, id, "category {id} at {width}x{height}");
            }
        }
    }

    #[test]
    #[ignore = "requires original v1.4 category-visibility oracle"]
    fn category_frustum_matches_native_bit_one() {
        let fixture =
            std::fs::read(openmt2001::fixtures::path("NATIVE_CATEGORY_VISIBILITY")).unwrap();
        assert_eq!(&fixture[..8], b"MTCVIS01");
        let word = |at: usize| u32::from_le_bytes(fixture[at..at + 4].try_into().unwrap());
        let float = |at: usize| f32::from_bits(word(at));
        let count = word(8) as usize;
        assert_eq!(fixture.len(), 12 + 7 * 4 + 0x74 + count * 20);
        let parameters = std::array::from_fn::<_, 7, _>(|i| float(12 + i * 4));
        assert_eq!(&parameters, &[640., 480., 45., 4., 3000., 1., 1.]);
        let frustum = CategoryFrustum {
            view: [1., 0., 0., 0., 1., 0., 0., 0., 1., 0., 0., 0.],
            projection: openmt2001::picking::QueryProjection::new(
                parameters[0],
                parameters[1],
                parameters[2],
                parameters[3],
                parameters[4],
            )
            .unwrap(),
        };
        for i in 0..count {
            let at = 12 + 7 * 4 + 0x74 + i * 20;
            let translation = [float(at), float(at + 4), float(at + 8)];
            assert_eq!(translation[1], 0.);
            let classification = word(at + 12);
            let flags = word(at + 16);
            let visible = frustum
                .visible(i, [translation[0], translation[2]], None)
                .unwrap();
            assert_eq!(
                visible,
                flags & 2 != 0,
                "native class {classification:#x} at {translation:?}"
            );
            assert_eq!(visible, classification != 0x40);
        }
    }
}
