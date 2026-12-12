//! City lamp glows from 00449360/004b69f0 and the road and airport landing
//! lights from 004b5930.
use crate::{board::Block, game_data::presentation::LandingLights, mesh::CachedMesh};

pub const TEXTURES: &str = "gamedata2/billboardrepeattextures/textures.gtd";
pub const ROAD_LIGHTS: &str = "gamedata2/road_lights/road_lights.tm";
pub const WATERFRONT_LIGHTS: &str =
    "gamedata2/New_building stuff/surrounds/river_bank/conelight_locators.tm";

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Halo {
    /// City world coordinates, after the collector's input Z conversion.
    pub position: [f32; 3],
    pub threshold: i16,
    pub radius: f32,
    pub depth_offset: f32,
    pub argb: u32,
}
impl Halo {
    pub fn visible(self, night_threshold: u8, enabled: bool) -> bool {
        enabled && night_threshold != 255 && i16::from(night_threshold) <= self.threshold
    }
}

/// 00449360 initializes this local RNG independently of the simulation streams.
pub fn lamps(blocks: &[Block]) -> Vec<Halo> {
    use crate::gameplay_values::street;
    let mut random = street::STREET_LAMP_RNG_SEED;
    crate::street_furniture::lamps(blocks)
        .into_iter()
        .map(|pose| {
            random = random.wrapping_mul(0x343fd).wrapping_add(0x269ec3);
            let mut position = pose.position;
            let inward = street::STREET_LAMP_GLOW_INWARD_OFFSET;
            // Glow centers are at +/-38; the model bases are at +/-41.
            match pose.yaw as u32 {
                270 => position[2] -= inward,
                180 => position[0] -= inward,
                90 => position[2] += inward,
                _ => position[0] += inward,
            }
            position[1] = street::STREET_LAMP_GLOW_HEIGHT;
            Halo {
                position,
                threshold: (((random >> 16) & 0x7fff) % 257) as i16,
                radius: street::STREET_LAMP_GLOW_RADIUS,
                depth_offset: street::STREET_LAMP_GLOW_DEPTH_OFFSET,
                argb: street::STREET_LAMP_GLOW_ARGB,
            }
        })
        .collect()
}

/// 004b5860 admits locator i only below executable table545568[i&15].
/// The comparison is strict here, unlike the street lamps' inclusive threshold.
pub fn road_lights(mesh: &CachedMesh<'_>, thresholds: &[u8; 16]) -> Result<Vec<Halo>, String> {
    use crate::gameplay_values::street;
    mesh.opaque_records_28
        .as_chunks::<28>()
        .0
        .iter()
        .enumerate()
        .map(|(i, record)| {
            let mut position = std::array::from_fn(|axis| {
                f32::from_le_bytes(record[axis * 4..axis * 4 + 4].try_into().unwrap())
            });
            if !position.into_iter().all(f32::is_finite) {
                return Err("non-finite light locator".into());
            }
            // 004b5860 sends model-local Z straight to 004ec0b0, which
            // negates it. 004b69f0's lamp caller cancels that negation first.
            position[2] = -position[2];
            Ok(Halo {
                position,
                threshold: i16::from(thresholds[i & 15]) - 1,
                radius: street::ROAD_LIGHT_RADIUS,
                depth_offset: street::ROAD_LIGHT_DEPTH_OFFSET,
                argb: street::ROAD_LIGHT_ARGB,
            })
        })
        .collect()
}

/// 004b56c0 draws every landing-light point, raised by the pass's offset.
pub fn landing_lights(positions: &[[f32; 3]], draw: &LandingLights) -> Vec<Halo> {
    positions
        .iter()
        .map(|&[x, y, z]| Halo {
            // The point collector 004ec0b0 negates the locator's Z.
            position: [x, y + draw.y_offset, -z],
            threshold: 0,
            radius: draw.size,
            depth_offset: draw.depth_offset,
            argb: draw.color,
        })
        .collect()
}

#[cfg(feature = "graphics")]
#[derive(Clone)]
pub(crate) struct Layer {
    pub groups: Vec<(usize, Vec<Halo>)>,
    pub threshold: u8,
    pub enabled: bool,
    pub detail: u8,
    road_draw: Option<usize>,
    /// Airport landing lights: lit at any hour and regardless of the Halos
    /// option, hidden only at low detail.
    landing: Option<(usize, Vec<Halo>)>,
    pools: Option<crate::light_pools::Layer>,
    pub camera: crate::flyby::CameraSample,
    pub viewport: [f32; 2],
    signals: Option<SignalGlows>,
    pub signal_meshes: Vec<SignalMesh>,
    pub signal_era: u32,
    pub signal_distance: u8,
    pub furniture_meshes: Vec<FurnitureMesh>,
    pub furniture_era: u32,
    pub furniture_detail: u8,
    pub furniture_distance: u8,
    pub draw_distance_scale: f32,
}

/// One material of one era's post. Retaining separate draws keeps per-post
/// visibility independent of the original material and daylight inputs.
#[cfg(feature = "graphics")]
#[derive(Clone)]
pub(crate) struct SignalMesh {
    pub draw: usize,
    pub post: usize,
    pub late: bool,
    pub bounds: crate::render_scene::InspectionObject,
}

/// One material of a bench or street-lamp post, using its placed origin.
#[cfg(feature = "graphics")]
#[derive(Clone)]
pub(crate) struct FurnitureMesh {
    pub draw: usize,
    pub kind: crate::street_furniture::Kind,
    pub origin: [f32; 3],
    pub bounds: crate::render_scene::InspectionObject,
}

#[cfg(feature = "graphics")]
fn mesh_visible(
    bounds: &crate::render_scene::InspectionObject,
    origin: [f32; 3],
    view: &[f32; 12],
    far: f32,
    projection: Option<&crate::picking::QueryProjection>,
) -> bool {
    crate::camera::object_within_distance(origin, view, far)
        && projection.is_some_and(|projection| {
            projection.visible(
                &bounds
                    .bounds
                    .map(|p| crate::camera::transform_scene_point(*view, p)),
                crate::camera::transform_scene_point(*view, bounds.center),
                bounds.radius,
            )
        })
}

/// 0x44dbe0's junction traffic-light glow points. Unlike the lamps they have
/// no night threshold and no Halos option: they follow the live crossing
/// masks and the camera every city frame.
#[cfg(feature = "graphics")]
#[derive(Clone)]
struct SignalGlows {
    draw: usize,
    posts: Vec<crate::traffic_lights::Post>,
    lanes: Vec<[u8; 32]>,
}

#[cfg(feature = "graphics")]
#[derive(Clone)]
pub(crate) struct StaticHaloTexture {
    pub width: u32,
    pub height: u32,
    pub rgba: std::sync::Arc<[u8]>,
}

/// Camera- and hour-independent halo assets (lamp/road/landing locators,
/// junction signal posts and decoded halo/pool textures) retained across city
/// rebuilds.
#[cfg(feature = "graphics")]
pub(crate) struct StaticHaloAssets {
    pub lamps: Vec<Halo>,
    pub roads: Vec<Halo>,
    pub landing: Option<Vec<Halo>>,
    pub signal_posts: Vec<crate::traffic_lights::Post>,
    pub fresh_crossing_lanes: Vec<[u8; 32]>,
    pub road_texture: StaticHaloTexture,
    pub lamp_texture: StaticHaloTexture,
    pub pool_texture: crate::light_pools::StaticPoolTexture,
}

#[cfg(feature = "graphics")]
impl StaticHaloAssets {
    pub fn load(
        image: &crate::pe::PeImage<'_>,
        index: &crate::archive::ArchiveIndex,
        archive: &[u8],
        board: &crate::board::Board,
        ranges: &mut Vec<(usize, usize)>,
    ) -> Result<Self, String> {
        use crate::texture::TextureSet;
        let mut payload = |path: &str| -> Result<&[u8], String> {
            let e = index
                .find(path)
                .ok_or_else(|| format!("missing halo asset {path}"))?;
            let start = e.offset as usize;
            let end = (e.offset + e.length) as usize;
            let slice = archive
                .get(start..end)
                .ok_or_else(|| "halo asset outside archive".to_string())?;
            ranges.push((start, end));
            Ok(slice)
        };
        let data = image.game_data()?;
        let mut roads = Vec::new();
        if let Ok(halos) = data.get(crate::game_data::presentation::LIGHT_HALOS) {
            for path in [WATERFRONT_LIGHTS, ROAD_LIGHTS] {
                roads.extend(road_lights(
                    &CachedMesh::parse(payload(path)?)?,
                    &halos.thresholds,
                )?);
            }
        }
        let textures = TextureSet::parse(payload(TEXTURES)?).map_err(|e| e.to_string())?;
        let pool_texture =
            crate::light_pools::StaticPoolTexture::parse(payload(crate::light_pools::TEXTURES)?)?;
        let record = |record: usize| -> Result<StaticHaloTexture, String> {
            let texture = textures
                .textures
                .get(record)
                .ok_or("halo texture record missing")?;
            Ok(StaticHaloTexture {
                width: texture.width,
                height: texture.height,
                rgba: std::sync::Arc::from(texture.texels),
            })
        };
        let road_texture = record(1)?;
        let lamp_texture = record(2)?;
        if let Some(entry) = index.find(crate::city_light_locators::LANDING_PATH) {
            let start = entry.offset as usize;
            let end = (entry.offset + entry.length) as usize;
            if end <= archive.len() {
                ranges.push((start, end));
            }
        }
        let positions = crate::city_light_locators::landing(index, archive);
        let landing = match (
            positions,
            data.get(crate::game_data::presentation::LANDING_LIGHTS),
        ) {
            (Some(positions), Ok(draw)) => Some(landing_lights(&positions, draw)),
            _ => None,
        };
        Ok(Self {
            lamps: lamps(&board.blocks),
            roads,
            landing,
            signal_posts: crate::traffic_lights::posts(board)?,
            fresh_crossing_lanes: board.fresh_crossing_lanes(),
            road_texture,
            lamp_texture,
            pool_texture,
        })
    }
}

#[cfg(feature = "graphics")]
impl Layer {
    pub fn draw_passes(&self) -> crate::render::CityLightPasses {
        let mut points = self
            .groups
            .first()
            .map(|group| group.0)
            .into_iter()
            .chain(self.signals.as_ref().map(|signals| signals.draw))
            .chain(self.landing.as_ref().map(|landing| landing.0))
            .collect::<Vec<_>>();
        points.sort_unstable();
        points.dedup();
        let mut pools = self
            .pools
            .as_ref()
            .map_or_else(Vec::new, |pools| pools.draw_indices().to_vec());
        // 004b69f0 emits lamp points after both volume and inner-glow passes.
        pools.extend(self.groups.get(1).map(|group| group.0));
        crate::render::CityLightPasses { points, pools }
    }

    pub fn from_cached(
        assets: &StaticHaloAssets,
        draws: &mut Vec<crate::render_scene::OwnedDraw>,
        threshold: u8,
        camera: crate::flyby::CameraSample,
        viewport: [u32; 2],
    ) -> Self {
        use crate::{render::SurfaceMode, render_scene::OwnedDraw};
        let pools = Some(crate::light_pools::Layer::from_cached(
            &assets.pool_texture,
            assets.lamps.clone(),
            draws,
        ));
        let mut page = |texture: &StaticHaloTexture| -> usize {
            let mut draw = OwnedDraw::texture_page(
                SurfaceMode::LightHalos,
                texture.width,
                texture.height,
                texture.rgba.clone(),
            );
            draw.diffuse_alpha = Some(Vec::new());
            draws.push(draw);
            draws.len() - 1
        };
        let road_draw_index = page(&assets.road_texture);
        let lamp_draw_index = page(&assets.lamp_texture);
        let groups = vec![
            (road_draw_index, assets.roads.clone()),
            (lamp_draw_index, assets.lamps.clone()),
        ];
        // 0x44dbe0 selects texture 0x687c80, the lamps' record.
        let signals = Some(SignalGlows {
            draw: page(&assets.lamp_texture),
            posts: assets.signal_posts.clone(),
            lanes: assets.fresh_crossing_lanes.clone(),
        });
        let landing = assets
            .landing
            .as_ref()
            .map(|halos| (page(&assets.road_texture), halos.clone()));
        Self {
            groups,
            threshold,
            enabled: true,
            detail: 2,
            road_draw: Some(road_draw_index),
            landing,
            pools,
            camera,
            viewport: viewport.map(|v| v as f32),
            signals,
            signal_meshes: Vec::new(),
            signal_era: 0,
            signal_distance: 35,
            furniture_meshes: Vec::new(),
            furniture_era: 0,
            furniture_detail: 2,
            furniture_distance: 35,
            draw_distance_scale: 1.,
        }
    }

    #[allow(clippy::too_many_arguments)]
    pub fn load(
        original: crate::render_scene::OriginalAssets<'_>,
        lamps: Vec<Halo>,
        signals: (Vec<crate::traffic_lights::Post>, Vec<[u8; 32]>),
        draws: &mut Vec<crate::render_scene::OwnedDraw>,
        threshold: u8,
        camera: crate::flyby::CameraSample,
        viewport: [u32; 2],
        game_data: Option<&crate::game_data::GameDataStore>,
    ) -> Result<Self, String> {
        use crate::{
            archive::ArchiveIndex, pe::PeImage, render::SurfaceMode, render_scene::OwnedDraw,
            texture::TextureSet,
        };
        let index = ArchiveIndex::parse(original.directory, original.archive.len() as u64)
            .map_err(|e| e.to_string())?;
        let payload = |path: &str| {
            let e = index
                .find(path)
                .ok_or_else(|| format!("missing halo asset {path}"))?;
            original
                .archive
                .get(e.offset as usize..(e.offset + e.length) as usize)
                .ok_or("halo asset outside archive".to_string())
        };
        let image = match game_data {
            Some(data) => PeImage::with_game_data(original.executable, data)?,
            None => PeImage::parse(original.executable)?,
        };
        let data = image.game_data()?;
        let mut roads = Vec::new();
        if let Ok(halos) = data.get(crate::game_data::presentation::LIGHT_HALOS) {
            for path in [WATERFRONT_LIGHTS, ROAD_LIGHTS] {
                roads.extend(road_lights(
                    &CachedMesh::parse(payload(path)?)?,
                    &halos.thresholds,
                )?);
            }
        }
        let textures = TextureSet::parse(payload(TEXTURES)?).map_err(|e| e.to_string())?;
        let pools = Some(crate::light_pools::Layer::load(
            payload(crate::light_pools::TEXTURES)?,
            lamps.clone(),
            draws,
        )?);
        let mut page = |record: usize| -> Result<usize, String> {
            let texture = textures
                .textures
                .get(record)
                .ok_or("halo texture record missing")?;
            let mut draw = OwnedDraw::texture_page(
                SurfaceMode::LightHalos,
                texture.width,
                texture.height,
                texture.texels.into(),
            );
            draw.diffuse_alpha = Some(Vec::new());
            draws.push(draw);
            Ok(draws.len() - 1)
        };
        let mut groups = Vec::new();
        for (record, instances) in [(1, roads), (2, lamps)] {
            groups.push((page(record)?, instances));
        }
        // 0x44dbe0 selects texture 0x687c80, the lamps' record.
        let (posts, lanes) = signals;
        let signals = Some(SignalGlows {
            draw: page(2)?,
            posts,
            lanes,
        });
        let positions = crate::city_light_locators::landing(&index, original.archive);
        let landing = match (
            positions,
            data.get(crate::game_data::presentation::LANDING_LIGHTS),
        ) {
            // 004b5930 gives 004b56c0 the same texture as the road lights.
            (Some(positions), Ok(draw)) => Some((page(1)?, landing_lights(&positions, draw))),
            _ => None,
        };
        let road_draw = groups.first().map(|(draw, _)| *draw);
        Ok(Self {
            groups,
            threshold,
            enabled: true,
            detail: 2,
            road_draw,
            landing,
            pools,
            camera,
            viewport: viewport.map(|v| v as f32),
            signals,
            signal_meshes: Vec::new(),
            signal_era: 0,
            signal_distance: 35,
            furniture_meshes: Vec::new(),
            furniture_era: 0,
            furniture_detail: 2,
            furniture_distance: 35,
            draw_distance_scale: 1.,
        })
    }

    #[cfg(test)]
    pub fn landing_draw(&self) -> Option<(usize, &[Halo])> {
        self.landing
            .as_ref()
            .map(|(draw, halos)| (*draw, halos.as_slice()))
    }

    /// The draw holding the junction traffic-light glow points.
    #[cfg(test)]
    pub fn signal_draw(&self) -> Option<usize> {
        self.signals.as_ref().map(|signals| signals.draw)
    }

    /// Replace the crossing masks the signal glows follow. Returns the
    /// refilled draw when they changed.
    pub fn set_signal_lanes(
        &mut self,
        lanes: &[[u8; 32]],
        draws: &mut [crate::render_scene::OwnedDraw],
    ) -> Result<Vec<usize>, String> {
        let Some(signals) = &mut self.signals else {
            return Ok(Vec::new());
        };
        if signals.lanes == lanes {
            return Ok(Vec::new());
        }
        signals.lanes = lanes.to_vec();
        let view = self.view();
        let [near, far] = crate::camera::city_clip(self.camera.eye[1])?;
        let projection = self.projection(near, far)?;
        self.fill_signals(draws, view, projection, near, far)
    }

    fn view(&self) -> glam::Mat4 {
        glam::Mat4::from_cols_array(&crate::camera::view_with_up(
            self.camera.eye,
            self.camera.target,
            self.camera.up,
        ))
    }

    fn projection(&self, near: f32, far: f32) -> Result<[f32; 16], String> {
        crate::camera::projection_for_size(
            self.camera.vertical_fov,
            near,
            far,
            self.viewport,
            [0., 1., 0., 1.],
        )
    }

    fn distance_projection(
        &self,
        near: f32,
        far: f32,
    ) -> Result<Option<crate::picking::QueryProjection>, String> {
        (near < far)
            .then(|| {
                crate::picking::QueryProjection::new(
                    self.viewport[0],
                    self.viewport[1],
                    self.camera.vertical_fov,
                    near,
                    far,
                )
            })
            .transpose()
    }

    fn fill_furniture(
        &self,
        draws: &mut [crate::render_scene::OwnedDraw],
        near: f32,
    ) -> Result<Vec<usize>, String> {
        use crate::street_furniture::Kind;
        let view =
            crate::camera::scene_view_with_up(self.camera.eye, self.camera.target, self.camera.up);
        let mut changed = Vec::new();
        for kind in [Kind::EarlyLamp, Kind::LateLamp, Kind::Bench] {
            let far = kind.far_distance(self.furniture_distance, self.draw_distance_scale)?;
            let projection = self.distance_projection(near, far)?;
            for mesh in self
                .furniture_meshes
                .iter()
                .filter(|mesh| mesh.kind == kind)
            {
                let visible = kind.visible(self.furniture_era, self.furniture_detail)
                    && mesh_visible(&mesh.bounds, mesh.origin, &view, far, projection.as_ref());
                let draw = draws
                    .get_mut(mesh.draw)
                    .ok_or("furniture mesh surface missing")?;
                if draw.set_visible(visible) {
                    changed.push(mesh.draw);
                }
            }
        }
        Ok(changed)
    }

    fn fill_signals(
        &self,
        draws: &mut [crate::render_scene::OwnedDraw],
        view: glam::Mat4,
        projection: [f32; 16],
        near: f32,
        far: f32,
    ) -> Result<Vec<usize>, String> {
        let Some(signals) = &self.signals else {
            return Ok(Vec::new());
        };
        let scene_view =
            crate::camera::scene_view_with_up(self.camera.eye, self.camera.target, self.camera.up);
        let signal_far =
            crate::traffic_lights::far_distance(self.signal_distance, self.draw_distance_scale)?;
        let visibility = (near < signal_far)
            .then(|| {
                crate::picking::QueryProjection::new(
                    self.viewport[0],
                    self.viewport[1],
                    self.camera.vertical_fov,
                    near,
                    signal_far,
                )
            })
            .transpose()?;
        let mut visible_posts = vec![false; signals.posts.len()];
        let mut changed = Vec::new();
        for mesh in &self.signal_meshes {
            let post = signals
                .posts
                .get(mesh.post)
                .ok_or("signal mesh post missing")?;
            let visible = mesh.late == ((self.signal_era as i32) >= 2)
                && post.within_distance(&scene_view, signal_far)
                && visibility.as_ref().is_some_and(|visibility| {
                    visibility.visible(
                        &mesh
                            .bounds
                            .bounds
                            .map(|p| crate::camera::transform_scene_point(scene_view, p)),
                        crate::camera::transform_scene_point(scene_view, mesh.bounds.center),
                        mesh.bounds.radius,
                    )
                });
            visible_posts[mesh.post] |= visible;
            let draw = draws
                .get_mut(mesh.draw)
                .ok_or("signal mesh surface missing")?;
            if draw.set_visible(visible) {
                changed.push(mesh.draw);
            }
        }
        let draw = draws
            .get_mut(signals.draw)
            .ok_or("signal glow surface missing")?;
        draw.view_projection = Some(projection);
        draw.vertices.clear();
        draw.diffuse_alpha
            .as_mut()
            .ok_or("signal glow alpha missing")?
            .clear();
        for (post, visible) in signals.posts.iter().zip(visible_posts) {
            // 0x44dbe0 tests the descriptor's visible bit before adding points.
            if !visible {
                continue;
            }
            let Some(glow) = post.glow(&signals.lanes)? else {
                continue;
            };
            let alpha = post.glow_alpha(&scene_view);
            if alpha <= 0 {
                continue;
            }
            let argb = ((alpha as u32) << 24).wrapping_add(glow.rgb());
            for position in post.glow_points(glow) {
                push_billboard(
                    draw,
                    view,
                    near,
                    far,
                    Halo {
                        position,
                        threshold: 0,
                        radius: crate::traffic_lights::GLOW_RADIUS,
                        depth_offset: crate::traffic_lights::GLOW_DEPTH_OFFSET,
                        argb,
                    },
                )?;
            }
        }
        draw.specular
            .as_mut()
            .ok_or("signal glow specular missing")?
            .resize(draw.vertices.len(), [0.; 3]);
        changed.push(signals.draw);
        Ok(changed)
    }
    pub fn fill(&self, draws: &mut [crate::render_scene::OwnedDraw]) -> Result<Vec<usize>, String> {
        let [near, far] = crate::camera::city_clip(self.camera.eye[1])?;
        let projection = self.projection(near, far)?;
        let view = self.view();
        let mut changed = if let Some(pools) = &self.pools {
            pools.fill(draws, view, projection, near, self.threshold, self.enabled)?
        } else {
            Vec::new()
        };
        let mut submit = |index: usize, halos: &mut dyn Iterator<Item = &Halo>| {
            let draw = draws.get_mut(index).ok_or("halo surface missing")?;
            draw.view_projection = Some(projection);
            draw.vertices.clear();
            draw.diffuse_alpha
                .as_mut()
                .ok_or("halo alpha missing")?
                .clear();
            for halo in halos {
                push_billboard(draw, view, near, far, *halo)?;
            }
            draw.specular
                .as_mut()
                .ok_or("halo specular missing")?
                .resize(draw.vertices.len(), [0.; 3]);
            changed.push(index);
            Ok::<_, String>(())
        };
        for (index, halos) in &self.groups {
            let enabled = self.enabled && (self.road_draw != Some(*index) || self.detail != 0);
            submit(
                *index,
                &mut halos.iter().filter(|h| h.visible(self.threshold, enabled)),
            )?;
        }
        if let Some((index, halos)) = &self.landing {
            // 452770 hides locator lights at low detail; 004b56c0 has no night
            // threshold and does not consult the Halos option.
            submit(*index, &mut halos.iter().filter(|_| self.detail != 0))?;
        }
        changed.extend(self.fill_furniture(draws, near)?);
        changed.extend(self.fill_signals(draws, view, projection, near, far)?);
        Ok(changed)
    }
}

/// 004f4230 expands each point in eye space and adds depth before projection.
#[cfg(feature = "graphics")]
pub fn push_billboard(
    draw: &mut crate::render_scene::OwnedDraw,
    view: glam::Mat4,
    near: f32,
    far: f32,
    halo: Halo,
) -> Result<(), String> {
    let [x, y, z] = halo.position;
    let center = view.transform_point3(glam::Vec3::new(x, y, z));
    if center.z + halo.radius < near || center.z - halo.radius > far {
        return Ok(());
    }
    let rgb = [16, 8, 0].map(|shift| ((halo.argb >> shift) & 255) as f32 / 255.);
    let alpha = draw.diffuse_alpha.as_mut().ok_or("halo alpha missing")?;
    for [u, v] in [[0., 1.], [1., 1.], [1., 0.], [0., 1.], [1., 0.], [0., 0.]] {
        alpha.push((halo.argb >> 24) as u8);
        draw.vertices.push([
            center.x + (u * 2. - 1.) * halo.radius,
            center.y + (1. - v * 2.) * halo.radius,
            center.z + halo.depth_offset,
            rgb[0],
            rgb[1],
            rgb[2],
            u,
            v,
        ]);
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn synthetic_lamp_instances_and_threshold_gate() {
        let block = Block {
            id: 0,
            name: String::new(),
            text_id: 0,
            kind: 0,
            center: [100., -200.],
            size: [80.; 2],
            pavement_color: 0,
            flags: 0,
            street_sides: 1 | 4,
        };
        use crate::gameplay_values::street;
        let halos = lamps(&[block]);
        let y = street::STREET_LAMP_GLOW_HEIGHT;
        assert_eq!(
            halos.iter().map(|h| h.position).collect::<Vec<_>>(),
            [
                [84., y, -162.],
                [116., y, -162.],
                [116., y, -238.],
                [84., y, -238.]
            ]
        );
        assert!(halos.iter().all(|h| {
            h.radius == street::STREET_LAMP_GLOW_RADIUS
                && h.argb == street::STREET_LAMP_GLOW_ARGB
                && h.depth_offset == street::STREET_LAMP_GLOW_DEPTH_OFFSET
        }));
        for halo in halos {
            assert!(halo.visible(0, true));
            assert!(halo.visible(halo.threshold.min(254) as u8, true));
            assert!(!halo.visible(255, true));
            assert!(!halo.visible(0, false));
            if halo.threshold < 254 {
                assert!(!halo.visible(halo.threshold as u8 + 1, true));
            }
        }
    }
    #[test]
    fn synthetic_sun_gate_is_discrete_and_drives_lamp_list() {
        let mut tga = vec![0; 18 + 384 * 177 * 4];
        tga[2] = 2;
        tga[16] = 32;
        tga[17] = 8;
        tga[12..14].copy_from_slice(&384_u16.to_le_bytes());
        tga[14..16].copy_from_slice(&177_u16.to_le_bytes());
        let markers = 18 + (177 - 97) * 384 * 4;
        tga[markers + 112 * 4] = 64;
        tga[markers + 352 * 4] = 192;
        // Contrasting adjacent samples prove that the gate is not interpolated.
        tga[18 + 96 * 4] = 100;
        tga[18 + 97 * 4] = 255;
        let colors = crate::lighting::SunColors::parse(&tga).unwrap();
        let halo = Halo {
            position: [0., 17., 0.],
            threshold: 100,
            radius: 5.,
            depth_offset: -1.,
            argb: 0xffffffff,
        };
        assert!(halo.visible(colors.sample(6, 0).unwrap().night_threshold, true));
        assert!(halo.visible(colors.sample(6, 38).unwrap().night_threshold, true));
        assert!(!halo.visible(colors.sample(6, 40).unwrap().night_threshold, true));
    }

    #[test]
    fn synthetic_locator_lights_keep_strict_threshold_and_collector_coordinates() {
        let mut bytes = vec![0; 164];
        bytes[4..6].copy_from_slice(&1_u16.to_le_bytes());
        bytes[12..16].copy_from_slice(&1_u32.to_le_bytes());
        for value in [12_f32, 10., 30., 0., 0., 0.] {
            bytes.extend_from_slice(&value.to_le_bytes());
        }
        bytes.extend_from_slice(&0_u32.to_le_bytes());
        let mesh = CachedMesh::parse(&bytes).unwrap();
        let halo = road_lights(&mesh, &[100; 16]).unwrap()[0];
        assert_eq!(halo.position, [12., 10., -30.]);
        assert_eq!(
            (halo.radius, halo.depth_offset, halo.argb),
            (
                crate::gameplay_values::street::ROAD_LIGHT_RADIUS,
                crate::gameplay_values::street::ROAD_LIGHT_DEPTH_OFFSET,
                crate::gameplay_values::street::ROAD_LIGHT_ARGB,
            )
        );
        assert!(halo.visible(99, true));
        assert!(!halo.visible(100, true));
        assert!(!road_lights(&mesh, &[0; 16]).unwrap()[0].visible(0, true));
    }

    #[cfg(feature = "graphics")]
    #[test]
    fn synthetic_production_billboards_follow_option_and_night_gate() {
        use crate::{render::SurfaceMode, render_scene::OwnedDraw};
        let mut draw = OwnedDraw::texture_page(SurfaceMode::LightHalos, 1, 1, vec![255; 4].into());
        draw.diffuse_alpha = Some(Vec::new());
        let mut draws = vec![draw];
        let mut layer = Layer {
            groups: vec![(
                0,
                vec![Halo {
                    position: [0., 17., -100.],
                    threshold: 100,
                    radius: 5.,
                    depth_offset: -1.,
                    argb: 0xffffffff,
                }],
            )],
            threshold: 100,
            enabled: true,
            detail: 2,
            road_draw: None,
            landing: None,
            pools: None,
            signals: None,
            signal_meshes: Vec::new(),
            signal_era: 0,
            signal_distance: 35,
            furniture_meshes: Vec::new(),
            furniture_era: 0,
            furniture_detail: 2,
            furniture_distance: 35,
            draw_distance_scale: 1.,
            camera: crate::flyby::CameraSample {
                eye: [0., 17., 0.],
                target: [0., 17., -100.],
                up: [0., 1., 0.],
                vertical_fov: crate::gameplay_values::camera::CITY_VERTICAL_FOV,
            },
            viewport: [640., 480.],
        };
        layer.fill(&mut draws).unwrap();
        assert_eq!(draws[0].vertices.len(), 6);
        assert_eq!(draws[0].vertices[0], [-5., -5., 99., 1., 1., 1., 0., 1.]);
        assert_eq!(draws[0].diffuse_alpha.as_ref().unwrap(), &[255; 6]);
        layer.detail = 0;
        layer.fill(&mut draws).unwrap();
        assert_eq!(draws[0].vertices.len(), 6, "lamp halos survive low detail");
        layer.road_draw = Some(0);
        layer.fill(&mut draws).unwrap();
        assert!(
            draws[0].vertices.is_empty(),
            "452770 hides locator lights at low detail"
        );
        layer.detail = 2;
        for (enabled, threshold, count) in
            [(false, 0, 0), (true, 255, 0), (true, 101, 0), (true, 0, 6)]
        {
            layer.enabled = enabled;
            layer.threshold = threshold;
            layer.fill(&mut draws).unwrap();
            assert_eq!(draws[0].borrowed().vertices.len(), count);
        }
    }

    #[test]
    fn synthetic_landing_points_keep_every_record_in_collector_coordinates() {
        let draw = LandingLights {
            color: 0x80402010,
            size: 3.5,
            y_offset: 1.25,
            depth_offset: -0.75,
        };
        let halos = landing_lights(&[[12., 10., 30.], [-1., 2., -3.]], &draw);
        assert_eq!(
            halos.iter().map(|h| h.position).collect::<Vec<_>>(),
            [[12., 11.25, -30.], [-1., 3.25, 3.]]
        );
        assert!(
            halos
                .iter()
                .all(|h| (h.radius, h.depth_offset, h.argb) == (3.5, -0.75, 0x80402010))
        );
    }

    #[cfg(feature = "graphics")]
    #[test]
    fn synthetic_landing_lights_follow_only_the_detail_option() {
        use crate::{render::SurfaceMode, render_scene::OwnedDraw};
        let mut draw = OwnedDraw::texture_page(SurfaceMode::LightHalos, 1, 1, vec![255; 4].into());
        draw.diffuse_alpha = Some(Vec::new());
        let mut draws = vec![draw];
        let halo = Halo {
            position: [0., 17., -100.],
            threshold: 0,
            radius: 3.,
            depth_offset: 0.,
            argb: 0x80402010,
        };
        let mut layer = Layer {
            groups: Vec::new(),
            threshold: 100,
            enabled: true,
            detail: 2,
            road_draw: None,
            landing: Some((0, vec![halo; 2])),
            pools: None,
            signals: None,
            signal_meshes: Vec::new(),
            signal_era: 0,
            signal_distance: 35,
            furniture_meshes: Vec::new(),
            furniture_era: 0,
            furniture_detail: 2,
            furniture_distance: 35,
            draw_distance_scale: 1.,
            camera: crate::flyby::CameraSample {
                eye: [0., 17., 0.],
                target: [0., 17., -100.],
                up: [0., 1., 0.],
                vertical_fov: crate::gameplay_values::camera::CITY_VERTICAL_FOV,
            },
            viewport: [640., 480.],
        };
        // By day (255), by night and with Halos off they stay lit.
        for (enabled, threshold) in [(true, 255), (true, 0), (false, 255), (false, 0)] {
            layer.enabled = enabled;
            layer.threshold = threshold;
            for (detail, quads) in [(0, 0), (1, 2), (2, 2)] {
                layer.detail = detail;
                assert_eq!(layer.fill(&mut draws).unwrap(), [0]);
                assert_eq!(draws[0].borrowed().vertices.len(), quads * 6);
            }
        }
        let first = draws[0].vertices[0];
        assert_eq!(first[..3], [-3., -3., 100.]);
        assert_eq!(first[3..6], [64. / 255., 32. / 255., 16. / 255.]);
        assert_eq!(draws[0].diffuse_alpha.as_ref().unwrap(), &[128; 12]);
    }

    #[cfg(feature = "graphics")]
    #[test]
    fn synthetic_furniture_instances_follow_origin_distance_detail_and_era() {
        use crate::{
            render::SurfaceMode,
            render_scene::{InspectionObject, OwnedDraw},
            street_furniture::Kind,
        };
        let mut post =
            OwnedDraw::texture_page(SurfaceMode::StaticOpaque, 1, 1, vec![255; 4].into());
        post.vertices = vec![[0.; 8]; 3];
        post.specular = Some(vec![[0.; 3]; 3]);
        let mut halo = OwnedDraw::texture_page(SurfaceMode::LightHalos, 1, 1, vec![255; 4].into());
        halo.diffuse_alpha = Some(Vec::new());
        let mut draws = vec![post.clone(), post.clone(), post.clone(), post, halo];
        let mut layer = Layer {
            groups: vec![(
                4,
                vec![Halo {
                    position: [0., 10., 30.],
                    threshold: 100,
                    radius: 5.,
                    depth_offset: -1.,
                    argb: 0xffffffff,
                }],
            )],
            threshold: 0,
            enabled: true,
            detail: 2,
            road_draw: None,
            landing: None,
            pools: None,
            signals: None,
            signal_meshes: Vec::new(),
            signal_era: 0,
            signal_distance: 35,
            furniture_meshes: Vec::new(),
            furniture_era: 0,
            furniture_detail: 2,
            furniture_distance: 0,
            draw_distance_scale: 1.,
            camera: crate::flyby::CameraSample {
                eye: [0., 10., 0.],
                target: [0., 10., 1.],
                up: [0., 1., 0.],
                vertical_fov: crate::gameplay_values::camera::CITY_VERTICAL_FOV,
            },
            viewport: [640., 480.],
        };
        layer.fill(&mut draws).unwrap();
        let lamp_halo = draws[4].vertices.clone();
        for distance in [0, 100] {
            layer.furniture_distance = distance;
            for scale in [1., 2.] {
                layer.draw_distance_scale = scale;
                for kind in [Kind::Bench, Kind::EarlyLamp, Kind::LateLamp] {
                    let far = kind.far_distance(distance, scale).unwrap();
                    layer.furniture_meshes = [far - 1., far, far + 1., -1.]
                        .into_iter()
                        .enumerate()
                        .map(|(draw, depth)| FurnitureMesh {
                            draw,
                            kind,
                            origin: [0., 0., depth],
                            // The center remains inside even for the outside origin.
                            bounds: InspectionObject {
                                kind: 0,
                                bounds: [[0., 10., depth - 2.]; 8],
                                center: [0., 10., depth - 2.],
                                radius: 3.,
                            },
                        })
                        .collect();
                    for era in [1, 2] {
                        layer.furniture_era = era;
                        for detail in [0, 1, 2] {
                            layer.furniture_detail = detail;
                            layer.fill(&mut draws).unwrap();
                            for (i, draw) in draws[..4].iter().enumerate() {
                                let enabled = match kind {
                                    Kind::Bench => detail > 0,
                                    Kind::EarlyLamp => era < 2,
                                    Kind::LateLamp => era >= 2,
                                    _ => unreachable!(),
                                };
                                assert_eq!(
                                    !draw.borrowed().vertices.is_empty(),
                                    i == 0 && enabled,
                                    "{kind:?}, distance {distance}, detail {detail}, era {era}, scale {scale}, instance {i}"
                                );
                                assert_eq!(draw.vertices.len(), 3, "culling retains geometry");
                            }
                            assert_eq!(
                                draws[4].vertices, lamp_halo,
                                "post gates leave lamp halos unchanged"
                            );
                        }
                    }
                    // Moving the camera changes admission without rebuilding.
                    layer.camera.eye[2] = 2.;
                    layer.camera.target[2] = 3.;
                    layer.fill(&mut draws).unwrap();
                    let enabled = kind != Kind::EarlyLamp;
                    assert_eq!(!draws[2].borrowed().vertices.is_empty(), enabled);
                    layer.camera.eye[2] = 0.;
                    layer.camera.target[2] = 1.;
                }
            }
        }
    }

    #[cfg(feature = "graphics")]
    #[test]
    fn synthetic_signal_meshes_and_glows_share_the_post_cutoff() {
        use crate::{
            render::SurfaceMode,
            render_scene::{InspectionObject, OwnedDraw},
        };
        let camera = crate::flyby::CameraSample {
            eye: [0., 10., 0.],
            target: [0., 10., 1.],
            up: [0., 1., 0.],
            vertical_fov: crate::gameplay_values::camera::CITY_VERTICAL_FOV,
        };
        let mut draws = (0..3)
            .map(|i| {
                let mut draw = OwnedDraw::texture_page(
                    if i == 2 {
                        SurfaceMode::LightHalos
                    } else {
                        SurfaceMode::StaticOpaque
                    },
                    1,
                    1,
                    vec![255; 4].into(),
                );
                if i == 2 {
                    draw.diffuse_alpha = Some(Vec::new());
                } else {
                    draw.vertices = vec![[0.; 8]; 3];
                    draw.specular = Some(vec![[0.; 3]; 3]);
                }
                draw
            })
            .collect::<Vec<_>>();
        let mut layer = Layer {
            groups: Vec::new(),
            threshold: 255,
            enabled: false,
            detail: 0,
            road_draw: None,
            landing: None,
            pools: None,
            camera,
            viewport: [640., 480.],
            signal_meshes: Vec::new(),
            furniture_meshes: Vec::new(),
            furniture_era: 0,
            furniture_detail: 2,
            furniture_distance: 35,
            signal_era: 0,
            signal_distance: 0,
            draw_distance_scale: 1.,
            signals: Some(SignalGlows {
                draw: 2,
                posts: vec![crate::traffic_lights::Post {
                    position: [0.; 3],
                    yaw: 0.,
                    mask: 1,
                    crossing: 0,
                    lights: [[0.; 3]; 4],
                }],
                lanes: vec![[0; 32]],
            }),
        };
        for detail in [0, 100] {
            for scale in [1., 2.] {
                layer.signal_distance = detail;
                layer.draw_distance_scale = scale;
                let far = crate::traffic_lights::far_distance(detail, scale).unwrap();
                for era in [1, 2] {
                    layer.signal_era = era;
                    for (depth, expected) in [
                        (far.next_down(), true),
                        (far, false),
                        (far.next_up(), false),
                        (-1., false),
                    ] {
                        let post = &mut layer.signals.as_mut().unwrap().posts[0];
                        post.position = [0., 0., depth];
                        // Both points remain inside the city and signal far
                        // planes, even when the post origin is just outside.
                        post.lights = [[0., 10., far - 20.]; 4];
                        let bounds = InspectionObject {
                            kind: 0,
                            center: [0., 10., depth],
                            radius: 2.,
                            bounds: std::array::from_fn(|i| {
                                [
                                    if i & 1 == 0 { -1. } else { 1. },
                                    if i & 2 == 0 { 9. } else { 11. },
                                    depth + if i & 4 == 0 { -1. } else { 1. },
                                ]
                            }),
                        };
                        layer.signal_meshes = [false, true]
                            .into_iter()
                            .enumerate()
                            .map(|(draw, late)| SignalMesh {
                                draw,
                                post: 0,
                                late,
                                bounds: bounds.clone(),
                            })
                            .collect();
                        for green in [false, true] {
                            layer.signals.as_mut().unwrap().lanes[0][0] = u8::from(green);
                            layer.fill(&mut draws).unwrap();
                            for (draw, late) in draws[..2].iter().zip([false, true]) {
                                assert_eq!(
                                    draw.borrowed().vertices.len(),
                                    if expected && late == (era >= 2) { 3 } else { 0 },
                                    "detail {detail}, scale {scale}, depth {depth}, era {era}"
                                );
                            }
                            assert_eq!(draws[2].vertices.len(), if expected { 12 } else { 0 });
                            if expected {
                                assert_eq!(
                                    &draws[2].vertices[0][3..6],
                                    if green { &[0., 1., 0.] } else { &[1., 0., 0.] }
                                );
                            }
                        }
                    }
                }
            }
        }
        // A post outside the model frustum cannot emit an otherwise visible
        // glow, even with a passing origin depth.
        layer.signals.as_mut().unwrap().posts[0].position = [0., 0., 100.];
        for mesh in &mut layer.signal_meshes {
            mesh.bounds.center = [10_000., 10., 100.];
        }
        layer.fill(&mut draws).unwrap();
        assert!(draws[2].vertices.is_empty());
        // Neighboring posts sharing a material are admitted independently.
        layer.signal_distance = 0;
        layer.draw_distance_scale = 1.;
        layer.signals.as_mut().unwrap().posts[0].position[2] = 120.;
        let mut neighbor = layer.signals.as_ref().unwrap().posts[0];
        neighbor.position[2] = 119.;
        neighbor.lights = [[0., 10., 100.]; 4];
        layer.signals.as_mut().unwrap().posts.push(neighbor);
        draws.push(draws[0].clone());
        draws.push(draws[1].clone());
        for (draw, late) in [(3, false), (4, true)] {
            layer.signal_meshes.push(SignalMesh {
                draw,
                post: 1,
                late,
                bounds: InspectionObject {
                    kind: 0,
                    bounds: [[0., 10., 119.]; 8],
                    center: [0., 10., 119.],
                    radius: 1.,
                },
            });
        }
        layer.fill(&mut draws).unwrap();
        assert!(draws[0].borrowed().vertices.is_empty());
        assert!(draws[1].borrowed().vertices.is_empty());
        assert!(draws[3].borrowed().vertices.is_empty());
        assert_eq!(draws[4].borrowed().vertices.len(), 3);
        assert_eq!(draws[2].vertices.len(), 12);
        // Extreme diagnostic heights can put the near plane beyond the
        // signal cutoff; that hides posts instead of rejecting the frame.
        layer.camera.eye[1] = 2000.;
        layer.camera.target[1] = 2000.;
        layer.fill(&mut draws).unwrap();
        assert!(draws[4].borrowed().vertices.is_empty());
        assert!(draws[2].vertices.is_empty());
    }

    #[test]
    #[ignore = "requires original SUNCOLS image"]
    fn original_requested_hours_use_discrete_night_samples() {
        let colors = crate::lighting::SunColors::parse(
            &std::fs::read(crate::fixtures::path("SUNCOLS")).unwrap(),
        )
        .unwrap();
        for (hour, minute, expected) in [
            (21, 50, 122),
            (2, 35, 0),
            (6, 0, 100),
            (12, 0, 255),
            (18, 14, 255),
            (8, 10, 255),
        ] {
            let sample = colors.sample(hour, minute * 625 / 60).unwrap();
            assert_eq!(sample.night_threshold, expected);
        }
    }
}
