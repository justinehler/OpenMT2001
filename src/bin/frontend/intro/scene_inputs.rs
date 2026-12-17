//! `impl SceneInputs`, split out of `intro.rs` (#99). Behaviour lives here unchanged.
use super::*;
#[path = "end_requests.rs"]
mod end_requests;
use openmt2001::stall::{ReceiverExt, SenderExt};

fn fast_bytes_hash(bytes: &[u8]) -> [u64; 2] {
    const M1: u64 = 0x9e37_79b9_7f4a_7c15;
    const M2: u64 = 0xbf58_476d_1ce4_e5b9;
    const M3: u64 = 0x94d0_49bb_1331_11eb;
    const M4: u64 = 0xd6e8_feb8_6659_fd93;
    let seed = bytes.len() as u64;
    let mut a = seed.wrapping_add(M1);
    let mut b = seed.rotate_left(17) ^ M2;
    let mut c = seed.rotate_right(23).wrapping_add(M3);
    let mut d = seed ^ M4;
    let (blocks, tail) = bytes.as_chunks::<32>();
    for block in blocks {
        let w0 = u64::from_le_bytes(block[0..8].try_into().unwrap());
        let w1 = u64::from_le_bytes(block[8..16].try_into().unwrap());
        let w2 = u64::from_le_bytes(block[16..24].try_into().unwrap());
        let w3 = u64::from_le_bytes(block[24..32].try_into().unwrap());
        a = (a ^ w0).wrapping_mul(M1);
        b = (b ^ w1).wrapping_mul(M2);
        c = (c ^ w2).wrapping_mul(M3);
        d = (d ^ w3).wrapping_mul(M4);
    }
    let (words, rem) = tail.as_chunks::<8>();
    for word in words {
        let w = u64::from_le_bytes(*word);
        a = (a ^ w).wrapping_mul(M1);
        c = c.wrapping_add(w).wrapping_mul(M3);
    }
    if !rem.is_empty() {
        let mut last = [0u8; 8];
        last[..rem.len()].copy_from_slice(rem);
        let w = u64::from_le_bytes(last);
        b = (b ^ w).wrapping_mul(M2);
        d = (d ^ (rem.len() as u64)).wrapping_mul(M4);
    }
    let mix = |mut x: u64| {
        x ^= x >> 30;
        x = x.wrapping_mul(M2);
        x ^= x >> 27;
        x = x.wrapping_mul(M3);
        x ^ (x >> 31)
    };
    let lo = mix(a ^ c.rotate_left(31) ^ seed);
    let hi = mix(b ^ d.rotate_right(29) ^ lo);
    [lo, hi]
}

/// True when two runtime building records produce the exact same base-city
/// geometry, pose, and entrance inside `Source::RuntimeBuildings`. Owner
/// (`0x2d`) and business linkage (`0x1c..0x20`) only affect appearance/reports,
/// so changes to them can truncate and reuse the base city without rebuilding
/// building or scenery meshes.
fn base_city_building_unchanged(old: &[u8; 0x394], new: &[u8; 0x394]) -> bool {
    if old[0x3f] == 0 && new[0x3f] == 0 {
        return true;
    }
    old[0x3f] == new[0x3f]
        && old[0..0x18] == new[0..0x18]
        && old[0x20..0x28] == new[0x20..0x28]
        && old[0x2c] == new[0x2c]
        && old[0x40..0x44] == new[0x40..0x44]
        && old[0x58..0x7c] == new[0x58..0x7c]
        && (old[0x170..0x174] != [0; 4]) == (new[0x170..0x174] != [0; 4])
        && old[0x220..0x230] == new[0x220..0x230]
}

impl SharedCityAssets {
    #[allow(clippy::too_many_arguments)]
    pub(super) fn seeded(
        executable: &[u8],
        directory: &[u8],
        archive_len: usize,
        suncols: &[u8],
        installer: &std::path::Path,
        language: &std::path::Path,
        static_assembly: openmt2001::render_scene::StaticAssemblyCache,
        archive_index: Arc<openmt2001::archive::ArchiveIndex>,
    ) -> Self {
        Self {
            key: Some(SharedAssetsKey {
                executable_len: executable.len(),
                executable_hash: fast_bytes_hash(executable),
                directory_len: directory.len(),
                directory_hash: fast_bytes_hash(directory),
                archive_len,
                suncols_len: suncols.len(),
                suncols_hash: fast_bytes_hash(suncols),
                installer: installer.to_path_buf(),
                language: language.to_path_buf(),
            }),
            static_assembly: Some(static_assembly),
            archive_index: Some(archive_index),
            ..Self::default()
        }
    }

    fn reset_if_key_changed(&mut self, key: &SharedAssetsKey) {
        if self.key.as_ref() != Some(key) {
            // Keep `static_assembly`: it validates its own per-range byte digests.
            self.key = Some(key.clone());
            self.archive_index = None;
            self.styled_board = None;
            self.road_textures = None;
            self.appearance_assets = None;
            self.static_details = None;
            self.trees = None;
            self.people = None;
            self.vehicles = None;
            self.transport = None;
            self.scaffolds = None;
            self.landlord_medallions = None;
        }
    }
}

pub(super) struct SnapshotCacheGuard<'a> {
    inputs: &'a SceneInputs,
    cache: SnapshotCache,
}

impl core::ops::Deref for SnapshotCacheGuard<'_> {
    type Target = SnapshotCache;
    fn deref(&self) -> &Self::Target {
        &self.cache
    }
}

impl core::ops::DerefMut for SnapshotCacheGuard<'_> {
    fn deref_mut(&mut self) -> &mut Self::Target {
        &mut self.cache
    }
}

impl Drop for SnapshotCacheGuard<'_> {
    fn drop(&mut self) {
        self.inputs.return_snapshot_cache(&mut self.cache);
    }
}

impl SceneInputs {
    fn shared_assets_key(&self) -> SharedAssetsKey {
        SharedAssetsKey {
            executable_len: self.executable.len(),
            executable_hash: fast_bytes_hash(&self.executable),
            directory_len: self.directory.len(),
            directory_hash: fast_bytes_hash(&self.directory),
            archive_len: self.archive.len(),
            suncols_len: self.suncols.len(),
            suncols_hash: fast_bytes_hash(&self.suncols),
            installer: self.installer.clone(),
            language: self.language.clone(),
        }
    }

    pub(super) fn archive_index(&self) -> Result<Arc<openmt2001::archive::ArchiveIndex>, String> {
        let key = self.shared_assets_key();
        if let Ok(mut shared) = self.shared_assets.lock() {
            shared.reset_if_key_changed(&key);
            if let Some(index) = &shared.archive_index {
                return Ok(Arc::clone(index));
            }
        }
        let parsed = Arc::new(
            openmt2001::archive::ArchiveIndex::parse(&self.directory, self.archive.len() as u64)
                .map_err(|error| error.to_string())?,
        );
        if let Ok(mut shared) = self.shared_assets.lock() {
            shared.reset_if_key_changed(&key);
            shared.archive_index = Some(Arc::clone(&parsed));
        }
        Ok(parsed)
    }

    pub(super) fn seeded_snapshot_cache(&self) -> SnapshotCacheGuard<'_> {
        let key = self.shared_assets_key();
        let mut cache = SnapshotCache::default();
        if let Ok(mut shared) = self.shared_assets.lock() {
            shared.reset_if_key_changed(&key);
            if let Some(static_assembly) = shared.static_assembly.take() {
                cache.static_assembly = static_assembly;
            }
            if let Some(road_textures) = shared.road_textures.take() {
                cache.road_textures = road_textures;
            }
            if let Some((style, board)) = &shared.styled_board
                && *style == self.style
            {
                cache.styled_board = Some(Arc::clone(board));
            }
            cache.appearance_assets = shared.appearance_assets.clone();
            cache.static_details = shared.static_details.clone();
            cache.trees = shared.trees.clone();
            cache.people = shared.people.clone();
            cache.vehicles = shared.vehicles.clone();
            cache.transport = shared.transport.clone();
            cache.scaffolds = shared.scaffolds.clone();
            cache.landlord_medallions = shared.landlord_medallions.clone();
        }
        SnapshotCacheGuard {
            inputs: self,
            cache,
        }
    }

    pub(super) fn publish_shared_assets(&self, cache: &SnapshotCache) {
        let key = self.shared_assets_key();
        if let Ok(mut shared) = self.shared_assets.lock() {
            shared.reset_if_key_changed(&key);
            if let Some(board) = &cache.styled_board {
                shared.styled_board = Some((self.style.clone(), Arc::clone(board)));
            }
            if let Some(value) = &cache.appearance_assets {
                shared.appearance_assets = Some(Arc::clone(value));
            }
            if let Some(value) = &cache.static_details {
                shared.static_details = Some(Arc::clone(value));
            }
            if let Some(value) = &cache.trees {
                shared.trees = Some(Arc::clone(value));
            }
            if let Some(value) = &cache.people {
                shared.people = Some(Arc::clone(value));
            }
            if let Some(value) = &cache.vehicles {
                shared.vehicles = Some(Arc::clone(value));
            }
            if let Some(value) = &cache.transport {
                shared.transport = Some(Arc::clone(value));
            }
            if let Some(value) = &cache.scaffolds {
                shared.scaffolds = Some(Arc::clone(value));
            }
            if let Some(value) = &cache.landlord_medallions {
                shared.landlord_medallions = Some(Arc::clone(value));
            }
        }
    }

    fn return_snapshot_cache(&self, cache: &mut SnapshotCache) {
        self.publish_shared_assets(cache);
        let key = self.shared_assets_key();
        if let Ok(mut shared) = self.shared_assets.lock() {
            shared.reset_if_key_changed(&key);
            shared.static_assembly = Some(std::mem::take(&mut cache.static_assembly));
            shared.road_textures = Some(std::mem::take(&mut cache.road_textures));
        }
    }

    pub(super) fn image(&self) -> Result<openmt2001::pe::PeImage<'_>, String> {
        openmt2001::pe::PeImage::with_game_data(&self.executable, &self.game_data)
    }
    /// Whether a quick-save can be restored by this game, read and checked
    /// where the live city can still be kept: the file reads as a save, was
    /// made by this game version, its engine records are whole, and it is not
    /// one the loader refuses. It builds no city; the loader checks again.
    pub(super) fn preflight_quicksave(
        &self,
        path: &std::path::Path,
    ) -> Result<(), crate::load::Failure> {
        let bytes =
            openmt2001::stall::read(path, openmt2001::stall_site!("scenario/audio file read"))
                .map_err(|e| {
                    crate::load::Failure::Unreadable(format!("{}: {e}", path.display()))
                })?;
        let image = self.image()?;
        super::quicksave::check_restorable(
            &bytes,
            &image.session_save_compatibility()?,
            image.release(),
        )
    }
    pub(super) fn styled_board(
        &self,
        image: &openmt2001::pe::PeImage<'_>,
    ) -> Result<openmt2001::board::Board, String> {
        let mut board = openmt2001::board::Board::from_v14(image)?;
        self.style.apply_board(&mut board)?;
        Ok(board)
    }

    #[cfg(test)]
    pub(super) fn preview_worker(
        &self,
        setup: crate::singleplayer::Setup,
        camera: CameraSample,
        tx: mpsc::Sender<Result<LoadedInspection, crate::load::Failure>>,
    ) {
        self.session_worker(WorkerStart::Fresh(setup), camera, tx, None);
    }
    #[cfg(test)]
    pub(super) fn session_worker(
        &self,
        start: WorkerStart,
        camera: CameraSample,
        tx: mpsc::Sender<Result<LoadedInspection, crate::load::Failure>>,
        pavement: Option<crate::selection::pavement_resource::LocalPavementHandle>,
    ) {
        self.session_worker_with_focus(start, camera, tx, pavement, false);
    }
    #[cfg(test)]
    pub(super) fn session_worker_with_focus(
        &self,
        start: WorkerStart,
        camera: CameraSample,
        tx: mpsc::Sender<Result<LoadedInspection, crate::load::Failure>>,
        pavement: Option<crate::selection::pavement_resource::LocalPavementHandle>,
        require_focus_attachment: bool,
    ) {
        self.session_worker_with_sources(
            start,
            camera,
            tx,
            pavement,
            require_focus_attachment,
            false,
        );
    }
    #[cfg(test)]
    pub(super) fn session_worker_with_sources(
        &self,
        start: WorkerStart,
        camera: CameraSample,
        tx: mpsc::Sender<Result<LoadedInspection, crate::load::Failure>>,
        pavement: Option<crate::selection::pavement_resource::LocalPavementHandle>,
        require_focus_attachment: bool,
        produce_camera: bool,
    ) {
        self.session_worker_with_terminal(
            start,
            camera,
            tx,
            pavement,
            require_focus_attachment,
            produce_camera,
            camera_producer::ExitFailures::default(),
        );
    }
    #[cfg(test)]
    #[allow(clippy::too_many_arguments)]
    pub(super) fn session_worker_with_terminal(
        &self,
        start: WorkerStart,
        camera: CameraSample,
        tx: mpsc::Sender<Result<LoadedInspection, crate::load::Failure>>,
        pavement: Option<crate::selection::pavement_resource::LocalPavementHandle>,
        require_focus_attachment: bool,
        produce_camera: bool,
        exit_failures: camera_producer::ExitFailures,
    ) {
        let _ = self.session_worker_joined(
            start,
            camera,
            tx,
            pavement,
            require_focus_attachment,
            produce_camera,
            exit_failures,
            None,
        );
    }
    #[allow(clippy::too_many_arguments)]
    pub(super) fn session_worker_joined(
        &self,
        start: WorkerStart,
        camera: CameraSample,
        tx: mpsc::Sender<Result<LoadedInspection, crate::load::Failure>>,
        pavement: Option<crate::selection::pavement_resource::LocalPavementHandle>,
        require_focus_attachment: bool,
        produce_camera: bool,
        exit_failures: camera_producer::ExitFailures,
        custody: Option<crate::process_dispatch::DispatchCustody>,
    ) -> Option<crate::process_dispatch::DispatchCustody> {
        let _scope = self.capabilities.enter();
        let frame_profile = crate::frame_profile::Profile::from_env();
        let joined = custody.is_some();
        let fresh_completion = matches!(
            &start,
            WorkerStart::Fresh(_) | WorkerStart::Skirmish(_) | WorkerStart::Connected(_)
        );
        let (mut dispatch, mut timing) = if let Some(custody) = custody {
            match custody.prepare_start(matches!(
                &start,
                WorkerStart::Fresh(_) | WorkerStart::Skirmish(_) | WorkerStart::Connected(_)
            )) {
                Ok((seed, timing)) => (Some(seed), timing),
                Err(error) => {
                    let _ =
                        tx.stall_send(Err(error.into()), openmt2001::stall_site!("channel send"));
                    return None;
                }
            }
        } else {
            // Explicit isolated caller path. Ordinary App ALWAYS supplies custody.
            let mut frame = openmt2001::timers::Frame::default();
            frame.initialize(0);
            (
                None,
                crate::process_dispatch::Timing {
                    frame,
                    epoch: Instant::now(),
                },
            )
        };

        if let Some(process) = &self.process_runtime
            && let Err(error) = process.world_controller_reset4c2b80()
        {
            let _ = tx.stall_send(
                Err(error.to_string().into()),
                openmt2001::stall_site!("channel send"),
            );
            return None;
        }
        let _offline_lease = camera_producer::OfflineLease {
            process: self.process_runtime.clone(),
            failures: Arc::clone(&exit_failures),
        };
        if matches!(
            &start,
            WorkerStart::Fresh(_) | WorkerStart::Skirmish(_) | WorkerStart::Connected(_)
        ) && let Some(process) = &self.process_runtime
            && let Err(error) = process.source_fresh_world()
        {
            let _ = tx.stall_send(
                Err(error.to_string().into()),
                openmt2001::stall_site!("channel send"),
            );
            return None;
        }
        let mut cache = self.seeded_snapshot_cache();
        let selected_save_root = match &start {
            WorkerStart::Connected(_) => None,
            WorkerStart::Saved(_, root) => root.clone(),
            WorkerStart::Skirmish(request) => Some(request.save_root.clone()),
            WorkerStart::Fresh(setup) => {
                crate::save_menu::profile_root_for_campaign(&self.profile_root, &setup.profile_path)
            }
        };
        // Private native-review activation. It admits only imported ordinary
        // routes with separately inspected first-Level effects. Fresh/menu and
        // generic tutorial producer ordering remain outside this experiment.
        let review_camera = matches!(&start, WorkerStart::Saved(..))
            && std::env::var_os("OPENMT2001_CAMERA_OWNER_NATIVE_REVIEW").is_some();
        // The loader consumes the dispatch controllers. A refused save must
        // still return them, or the menu cannot start another city.
        let menu_custody = matches!(&start, WorkerStart::Saved(..))
            .then(|| dispatch.clone())
            .flatten()
            .map(|seed| {
                seed.unused(crate::process_dispatch::Timing {
                    frame: timing.frame.clone(),
                    epoch: timing.epoch,
                })
            });
        let result = match start {
            WorkerStart::Connected(request) => self
                .fresh_connected_joined(*request, camera, &mut cache, dispatch.take())
                .map_err(Into::into),
            WorkerStart::Skirmish(request) => self
                .fresh_skirmish_joined(request, camera, &mut cache, dispatch.take())
                .map_err(Into::into),
            WorkerStart::Fresh(setup) => {
                let retained = match setup.preview {
                    crate::singleplayer::Preview::Scenario(id) => {
                        crate::scenarios::live_tutorial(id)
                            || matches!(id, 200001..=200016 | 400001)
                            || setup.catalog.find(id).is_some_and(|index| {
                                crate::fresh_city::custom::valid_level(&setup.catalog.levels[index])
                            })
                    }
                    crate::singleplayer::Preview::Sandbox => true,
                };
                if retained {
                    self.fresh_preview_joined(setup, camera, &mut cache, dispatch.take())
                        .map_err(Into::into)
                } else {
                    let _ = tx.stall_send(
                        self.preview_scene(setup, camera).map_err(Into::into),
                        openmt2001::stall_site!("channel send"),
                    );
                    return None;
                }
            }
            WorkerStart::Saved(path, _) => self.saved_preview_with_selection_joined(
                &path,
                camera,
                &mut cache,
                Some(selected_save_root.as_deref()),
                dispatch.take(),
            ),
        };
        match result {
            Ok((mut loaded, mut session)) => {
                self.publish_shared_assets(&cache);
                let binding = (|| -> Result<(), String> {
                    let index = self.archive_index()?;
                    let entry = index
                        .find("gamedata2/BuildingTextures/textures.gtd")
                        .ok_or("window texture collection missing")?;
                    let set = openmt2001::texture::TextureSet::parse(
                        &self.archive
                            [entry.offset as usize..(entry.offset + entry.length) as usize],
                    )
                    .map_err(|error| error.to_string())?;
                    let image = set.textures.get(26).ok_or("window texture missing")?;
                    session
                        .window_texture
                        .bind(image.width, image.height, image.texels.into());
                    Ok(())
                })();
                if let Err(error) = binding {
                    let _ =
                        tx.stall_send(Err(error.into()), openmt2001::stall_site!("channel send"));
                    return None;
                }

                // Ordinary saves belong to the selected profile independently
                // of whether this session may persist campaign progression.
                let save_profile_root = selected_save_root;
                loaded.save_profile_root = save_profile_root.clone();
                let saved_auction = loaded.saved_auction.take();
                let restored_presentation = std::mem::take(&mut loaded.restored_presentation);
                let host_eye = loaded
                    .saved_viewpoint
                    .map_or(camera.eye, |(sample, _)| sample.eye);
                let (lease, released) = mpsc::channel();
                loaded.fresh_session = Some(lease);
                let (auction_renderer, auction_requests) = mpsc::channel();
                loaded.auction_requests = Some(auction_requests);
                let (auction_audio, auction_audio_requests) = mpsc::channel();
                loaded.auction_audio_requests = Some(auction_audio_requests);
                let (transport_audio, transport_audio_requests) = mpsc::channel();
                loaded.transport_audio_requests = Some(transport_audio_requests);
                let (era_audio, era_audio_requests) = mpsc::channel();
                loaded.era_audio_requests = Some(era_audio_requests);
                let (gameplay_sound, gameplay_sound_requests) = mpsc::channel();
                loaded.gameplay_sound_requests = Some(gameplay_sound_requests);
                let camera_connection = if review_camera {
                    let id = session.catalog.selected_level().map(|level| level.id());
                    if !matches!(id, Some(200003 | 400002)) {
                        let _ = tx.stall_send(
                            Err(
                                "Private camera review has no first-Level contract for this route"
                                    .into(),
                            ),
                            openmt2001::stall_site!("channel send"),
                        );
                        return None;
                    }
                    let Some(capture) = loaded.imported_cameras else {
                        let _ = tx.stall_send(
                            Err("Private camera review requires both imported raw records".into()),
                            openmt2001::stall_site!("channel send"),
                        );
                        return None;
                    };
                    let generation = session.world.topology.epoch().serial();
                    let (worker, inbox) = crate::live_host::camera_bridge::channel(generation);
                    loaded.camera_inbox = Some(inbox);
                    let Some(pavement) = pavement else {
                        let _=tx.stall_send(Err("Private camera review requires originating selection pavement registration".into()), openmt2001::stall_site!("channel send"));
                        return None;
                    };
                    Some((worker, capture, pavement))
                } else {
                    None
                };
                let navigator_worker = if produce_camera && !review_camera {
                    let (worker, ui) = crate::live_host::navigator_input::channel();
                    loaded.navigator_input = Some(ui);
                    Some(worker)
                } else {
                    None
                };
                let ui_camera_reader = if produce_camera && !review_camera {
                    let (publisher, reader) =
                        crate::save_menu::camera_source::channel(session.world.topology.epoch());
                    loaded.camera_epoch = Some(session.world.topology.epoch());
                    loaded.camera_publisher = Some(publisher);
                    Some(reader)
                } else {
                    None
                };
                if produce_camera && !review_camera {
                    let state = match session.hooks.take_script_camera_state() {
                        Ok(state) => state,
                        Err(error) => {
                            let _ = tx.send(Err(error.into()));
                            return None;
                        }
                    };
                    let (handler, inbox) = crate::live_host::camera_bridge::script_channel(
                        session.world.topology.epoch().serial(),
                        state,
                    );
                    session.hooks.script_camera = Some(handler);
                    loaded.camera_script_inbox = Some(inbox);
                }
                if fresh_completion {
                    for task in &mut session.hooks.timers {
                        task[12..16].copy_from_slice(&0f32.to_le_bytes());
                    }
                }
                if tx
                    .stall_send(Ok(loaded), openmt2001::stall_site!("channel send"))
                    .is_ok()
                {
                    let mut host = crate::live_host::Host::new(host_eye);
                    // Both real Intro launchers enable presentation production.
                    // Isolated CPU preview callers have no UI receipt consumer.
                    if produce_camera {
                        host.enable_direct_end_presentation();
                    }
                    host.navigator_input = navigator_worker;
                    macro_rules! cancelled_session {
                        () => {{
                            host.retire_direct_end_presentation();
                            camera_producer::record_host_exit(&exit_failures, &host);
                            if joined {
                                match crate::process_dispatch::custody_from_session(
                                    &mut session,
                                    timing,
                                ) {
                                    Ok(custody) => return Some(custody),
                                    Err(error) => {
                                        camera_producer::record_exit(&exit_failures, error)
                                    }
                                }
                            }
                            return None;
                        }};
                    }
                    if let Some(reader) = &ui_camera_reader
                        && let Err(error) = host.install_ui_camera_source(&session, reader.clone())
                    {
                        host.fail(error);
                        return None;
                    }
                    if session.connected.is_some() {
                        host.policy.scheduler.network_enabled = true;
                        host.policy.scheduler.deadline = 25;
                    }
                    host.autosave_profile_root = save_profile_root.clone();
                    host.process_runtime = self.process_runtime.clone();
                    // Keep the process Frame/epoch through city replacement.
                    // Rebase its clock below, after the cold attachment waits.
                    if let Some((worker, capture, pavement)) = camera_connection {
                        // Host already classifies the typed install result;
                        // explicit retirement is not an incomplete simulation.
                        match self
                            .image()
                            .map_err(crate::live_host::camera_bridge::RequestError::from)
                            .and_then(|image| {
                                host.install_camera_bridge(
                                    &mut session,
                                    &image,
                                    crate::live_host::CameraSupplierPolicy::CameraOnly,
                                    worker,
                                    capture,
                                    pavement,
                                )
                            }) {
                            Ok(()) => {}
                            Err(crate::live_host::camera_bridge::RequestError::Retired) => {
                                cancelled_session!()
                            }
                            Err(
                                crate::live_host::camera_bridge::RequestError::Failed(error)
                                | crate::live_host::camera_bridge::RequestError::Rejected(error),
                            ) => host.fail(error),
                        }
                        if host.camera_retired() {
                            cancelled_session!();
                        }
                    }
                    host.time_runtime = Arc::clone(&self.time_runtime);
                    host.auction_renderer = Some(auction_renderer);
                    host.auction_audio = Some(auction_audio);
                    host.transport_audio = Some(transport_audio);
                    host.era_audio = Some(era_audio);
                    host.gameplay_sound = Some(gameplay_sound);
                    if let Err(error) = host.begin_presentation(&session) {
                        host.fail(error);
                    }
                    if host.camera_retired() {
                        cancelled_session!();
                    }
                    //4ba167 enables gameplay after the startup pause counter
                    //has drained; retained script/modal pause reasons still
                    //gate each logic dispatch independently.
                    host.set_running(true);
                    if host.camera_retired() {
                        cancelled_session!();
                    }
                    if let Err(error) = host.apply_restored_presentation(restored_presentation) {
                        host.fail(error);
                    }
                    if host.camera_retired() {
                        cancelled_session!();
                    }
                    if let Err(error) = host.activate_saved_auction(&mut session) {
                        host.fail(error);
                    }
                    if host.camera_retired() {
                        cancelled_session!();
                    }
                    if let Some(continuation) = saved_auction
                        && let Err(error) = continuation
                            .apply(&mut session)
                            .and_then(|state| host.restore_auction_widgets(state, &session))
                    {
                        host.fail(error);
                    }
                    let image = match self.image() {
                        Ok(value) => value,
                        Err(error) => {
                            eprintln!("{error}");
                            return None;
                        }
                    };
                    let board = match self.styled_board(&image) {
                        Ok(value) => value,
                        Err(error) => {
                            eprintln!("{error}");
                            return None;
                        }
                    };
                    let file = match openmt2001::build_file::BuildFile::parse(&self.build_file) {
                        Ok(value) => value,
                        Err(error) => {
                            eprintln!("{error}");
                            return None;
                        }
                    };
                    let assets = crate::fresh_city::CommandAssets {
                        image: &image,
                        board: &board,
                        file: &file,
                    };
                    if host.camera_retired() {
                        cancelled_session!();
                    }
                    openmt2001::stall::simulation(
                        session.world.clock.timing[0],
                        host.policy.scheduler.iterations,
                        host.running,
                        session.world.pause.has_reason(),
                    );
                    if let Some(reader) = &ui_camera_reader {
                        // The UI publishes its complete cold transaction before
                        // this barrier. No frame/save observes a partial owner.
                        match released.stall_recv(openmt2001::stall_site!("UI camera ready recv")) {
                            Ok(FreshRequest::UiCameraReady { reply }) => {
                                let result =
                                    reader.read(session.world.topology.epoch()).map(|_| ());
                                let failed = result.is_err();
                                let _ = reply
                                    .stall_send(result, openmt2001::stall_site!("channel send"));
                                if failed {
                                    return None;
                                }
                            }
                            Err(_) => cancelled_session!(),
                            Ok(_) => {
                                camera_producer::record_exit(
                                    &exit_failures,
                                    "Expected real camera Ready barrier".into(),
                                );
                                return None;
                            }
                        }
                    }
                    if require_focus_attachment {
                        // Explicit modern cold policy: all restore/startup and
                        // presentation effects above precede ONE live OS-focus
                        // snapshot. No frame or queued save may pass this barrier.
                        match released.stall_recv(openmt2001::stall_site!("focus attachment recv"))
                        {
                            Ok(FreshRequest::Focus(event)) if event.is_attachment() => {
                                if event
                                    .apply(
                                        &mut host,
                                        &mut session.world.pause,
                                        &mut session.hooks.timers,
                                    )
                                    .is_err()
                                {
                                    return None;
                                }
                            }
                            Ok(_) => {
                                host.fail(
                                    "First focus-enabled request must attach current OS focus"
                                        .into(),
                                );
                                return None;
                            }
                            Err(_) => cancelled_session!(),
                        }
                    }
                    timing.start_city();
                    let mut last_tick = Instant::now();
                    let mut end_requests = end_requests::EndRequests::default();
                    loop {
                        cache.construction_source.publish(
                            session.world.clock.timing[0],
                            &session.world.pending_world,
                            &session.world.buildings,
                            &session.demolition_points,
                        );
                        openmt2001::stall::simulation(
                            session.world.clock.timing[0],
                            host.policy.scheduler.iterations,
                            host.running,
                            session.world.pause.has_reason(),
                        );
                        let _stage = openmt2001::stall_stage!("city simulation dispatch");
                        if host.camera_retired()
                            || ui_camera_reader.as_ref().is_some_and(|reader| {
                                reader.read(session.world.topology.epoch()).is_err()
                            })
                        {
                            break;
                        }
                        // Poll original interface/logic timers from monotonic host
                        // milliseconds. Rendering and worker requests are separate.
                        let period = std::time::Duration::from_millis(16);
                        let request = match released.stall_recv_timeout(
                            period.saturating_sub(last_tick.elapsed()),
                            openmt2001::stall_site!("FreshRequest recv_timeout"),
                        ) {
                            Ok(request) => Some(request),
                            Err(mpsc::RecvTimeoutError::Timeout) => None,
                            Err(mpsc::RecvTimeoutError::Disconnected) => break,
                        };
                        if host.camera_retired()
                            || ui_camera_reader.as_ref().is_some_and(|reader| {
                                reader.read(session.world.topology.epoch()).is_err()
                            })
                        {
                            break;
                        }
                        // The native End transaction admits no intervening
                        // edits or saves. Retire stale requests while the UI
                        // applies pending effects.
                        // Observations and OS focus remain live and nonblocking.
                        let received = request.is_some();
                        let request = end_requests.admit(request, host.direct_end_pending());
                        if received && request.is_none() {
                            continue;
                        }
                        // The original pick catch is a synchronous prelude to the
                        // camera/UI suffix. Keep both in one worker turn: no
                        // simulation callback or save may run between them.
                        let request = match request {
                            Some(FreshRequest::PickedCameraTurn { picks, turn, reply }) => {
                                if let Err(error) = camera_producer::admit(&session, turn) {
                                    let _ = reply.send(Err(error));
                                    continue;
                                }
                                let mut suppressed = false;
                                for pick in picks {
                                    match host.tutorial_pick(&mut session, &assets, pick) {
                                        Ok(admitted) => {
                                            suppressed |= !admitted;
                                            // End can be raised by this catch. Its UI
                                            // transaction replaces the pick suffix.
                                            if host.direct_end_started() {
                                                suppressed = true;
                                                break;
                                            }
                                        }
                                        Err(error) => {
                                            host.fail(error.clone());
                                            let _ = reply.send(Err(error));
                                            return None;
                                        }
                                    }
                                }
                                if suppressed {
                                    let _ = camera_producer::deliver(
                                        turn,
                                        Ok(camera_producer::Resolved::Suppressed),
                                        reply,
                                    );
                                    continue;
                                }
                                Some(FreshRequest::CameraTurn { turn, reply })
                            }
                            other => other,
                        };
                        // Camera selection is an admitted FIFO prefix too. All
                        // Session borrows end before its by-value reply wait.
                        let request = match request {
                            Some(FreshRequest::CameraTurn { turn, reply }) => {
                                let admitted = camera_producer::admit(&session, turn);
                                if let Ok(posts) = camera_producer::deliver(turn, admitted, reply) {
                                    // Consumed once, on this SAME validated Session, after
                                    // camera/UI publication and before next frame/request.
                                    if camera_producer::run_posts(
                                        &mut host,
                                        &mut session,
                                        &assets,
                                        posts,
                                        &exit_failures,
                                    )
                                    .is_err()
                                    {
                                        return None;
                                    }
                                }
                                if ui_camera_reader.as_ref().is_some_and(|reader| {
                                    reader.read(session.world.topology.epoch()).is_err()
                                }) {
                                    break;
                                }
                                continue;
                            }
                            other => other,
                        };
                        // Received focus takes effect before any next due frame.
                        // No Options-style preflush and no completed-frame replay.
                        let request = match focus::before_frame(
                            request,
                            &mut host,
                            &mut session.world.pause,
                            &mut session.hooks.timers,
                        ) {
                            Ok(focus::BeforeFrame::FocusApplied) => continue,
                            Ok(focus::BeforeFrame::Request(other)) => other.map(|request| *request),
                            Err(_) => break,
                        };
                        // A planner quote is read before the due frame, not after
                        // it: 0x424170 prices the edited form in the edit call, so
                        // the cost line should wait for this one read only. The
                        // frame is still due on the next turn (`last_tick` is not
                        // advanced), so the simulation loses nothing.
                        let quote_only =
                            matches!(request, Some(FreshRequest::Build { submit: false, .. }));
                        if !quote_only && last_tick.elapsed() >= period {
                            let elapsed = timing.elapsed_now();
                            last_tick = Instant::now();
                            {
                                let _host_profile =
                                    frame_profile.as_ref().map(|profile| profile.host());
                                let _stage = openmt2001::stall_stage!("Host frame");
                                host.frame(&mut session, &assets, elapsed);
                            }
                            if std::mem::take(&mut host.synchronize_time) {
                                timing.synchronize_now();
                            }
                        }
                        if host.camera_retired() {
                            break;
                        }
                        let Some(request) = request else {
                            continue;
                        };
                        match request {
                            FreshRequest::Focus(_) => unreachable!("focus handled before frame"),
                            FreshRequest::CameraTurn { .. }
                            | FreshRequest::PickedCameraTurn { .. } => {
                                unreachable!("camera turn handled before frame")
                            }
                            FreshRequest::UiCameraReady { reply } => {
                                let _ = reply.stall_send(
                                    Err("Camera attachment already completed".into()),
                                    openmt2001::stall_site!("channel send"),
                                );
                            }
                            FreshRequest::PropertyRights {
                                category,
                                panel_mode,
                                activate,
                                reply,
                            } => {
                                let spectating = session
                                    .connected
                                    .as_ref()
                                    .is_some_and(|c| c.commands.is_spectator());
                                let activate = activate
                                    && !crate::spectator_overlay::blocks_gameplay_mutation(
                                        spectating,
                                    );
                                let _ = reply.stall_send(
                                    host.property_rights(
                                        &mut session,
                                        &assets,
                                        category,
                                        panel_mode,
                                        activate,
                                    ),
                                    openmt2001::stall_site!("channel send"),
                                );
                            }
                            FreshRequest::PropertyOffer { request, reply } => {
                                let spectating = session
                                    .connected
                                    .as_ref()
                                    .is_some_and(|c| c.commands.is_spectator());
                                let result = if request.submit {
                                    if crate::spectator_overlay::blocks_gameplay_mutation(
                                        spectating,
                                    ) {
                                        Err("Spectators cannot submit property offers".into())
                                    } else {
                                        host.property_offer(
                                            &mut session,
                                            &assets,
                                            request.category,
                                            request.panel,
                                        )
                                    }
                                } else {
                                    host.inspect_property_offer(
                                        &mut session,
                                        &assets,
                                        request.category,
                                        request.panel,
                                        request.initialize_amount,
                                    )
                                };
                                let _ = reply
                                    .stall_send(result, openmt2001::stall_site!("channel send"));
                            }
                            FreshRequest::SaveSelected {
                                target,
                                camera,
                                capture,
                                game_mode,
                                interface_mode,
                                reply,
                            } => {
                                let result = (|| {
                                    let root = save_profile_root
                                        .as_deref()
                                        .ok_or("Save Game requires a selected V2 profile")?;
                                    if host.has_ui_camera_source() {
                                        return host.save_selected_from_ui_snapshot(
                                            &mut session,
                                            &image,
                                            root,
                                            &target,
                                            game_mode,
                                        );
                                    }
                                    if capture.is_some()
                                        && !host.options_save_allowed(
                                            &session.world.pause,
                                            &session.hooks.timers,
                                        )
                                    {
                                        return Err(
                                            "Save requires the active Options hold".to_owned()
                                        );
                                    }
                                    //The by-value pair retains Owner's raw bytes. Do not
                                    //recompute a sample or overlay either record here.
                                    let cameras = match capture {
                                        Some(capture) => {
                                            if review_camera {
                                                eprintln!("[camera] serializing captured raw pair");
                                            }
                                            (*capture).into_records()
                                        }
                                        None => crate::save_menu::cameras(
                                            session.saved_cameras,
                                            camera,
                                        )?,
                                    };
                                    let view = host.save_view(&session)?;
                                    let bytes = session.save_v2_with_options_view(
                                        &image,
                                        cameras,
                                        game_mode,
                                        view,
                                        interface_mode,
                                    )?;
                                    crate::save_menu::write_target(root, &target, &bytes)
                                })();
                                let _ = reply
                                    .stall_send(result, openmt2001::stall_site!("channel send"));
                            }
                            FreshRequest::EmergencySave {
                                camera,
                                game_mode,
                                interface_mode,
                                reply,
                            } => {
                                let result = save_profile_root
                                    .as_deref()
                                    .ok_or("Save Game requires a selected V2 profile".to_owned())
                                    .and_then(|root| {
                                        host.emergency_save(
                                            &mut session,
                                            &image,
                                            root,
                                            camera,
                                            game_mode,
                                            interface_mode,
                                        )
                                    });
                                let _ = reply
                                    .stall_send(result, openmt2001::stall_site!("channel send"));
                            }
                            FreshRequest::QuickSave {
                                camera,
                                game_mode,
                                interface_mode,
                                reply,
                            } => {
                                let result = save_profile_root
                                    .as_deref()
                                    .ok_or("Quick-save requires a selected V2 profile".to_owned())
                                    .and_then(|root| {
                                        host.quicksave(
                                            &mut session,
                                            &image,
                                            root,
                                            camera,
                                            game_mode,
                                            interface_mode,
                                        )
                                    });
                                let _ = reply
                                    .stall_send(result, openmt2001::stall_site!("channel send"));
                            }
                            FreshRequest::DeleteSave { id, reply } => {
                                let result = save_profile_root
                                    .as_deref()
                                    .ok_or("Save Game requires a selected V2 profile".to_owned())
                                    .and_then(|root| crate::save_menu::delete_slot(root, &id));
                                let _ = reply
                                    .stall_send(result, openmt2001::stall_site!("channel send"));
                            }
                            FreshRequest::ResultState { reply } => {
                                let _ = reply.stall_send(
                                    session
                                        .result_presentation()
                                        .cloned()
                                        .map(|presentation| ResultSnapshot {
                                            presentation,
                                            tick: session.world.clock.timing[0],
                                            hour: session.world.clock.hour(),
                                            counter: session.world.clock.timing[2],
                                        })
                                        .ok_or(
                                            "Result request has no retained script state".into(),
                                        ),
                                    openmt2001::stall_site!("channel send"),
                                );
                            }
                            FreshRequest::ResultCredits { reply } => {
                                let result =
                                    session.construct_result_credits(&image).and_then(|_| {
                                        session.result_presentation().cloned().ok_or(
                                            "Result credits lost retained script state".into(),
                                        )
                                    });
                                let _ = reply
                                    .stall_send(result, openmt2001::stall_site!("channel send"));
                            }
                            FreshRequest::ResultEvent { name, reply } => {
                                let result =
                                    host.dispatch_result_event(&mut session, &assets, name)
                                        .and_then(|_| {
                                            session.result_presentation().cloned().ok_or(
                                                "Result event lost retained script state".into(),
                                            )
                                        });
                                let _ = reply
                                    .stall_send(result, openmt2001::stall_site!("channel send"));
                            }
                            FreshRequest::ResultComplete { reply } => {
                                let completed = host
                                    .complete_result_sequence(&mut session)
                                    .map(|_| host.status(&session));
                                let _ = reply
                                    .stall_send(completed, openmt2001::stall_site!("channel send"));
                            }
                            FreshRequest::InspectOperations {
                                building,
                                bounds,
                                reply,
                            } => {
                                let _ = reply.stall_send(
                                    session.inspect_business_operations(building, bounds, &image),
                                    openmt2001::stall_site!("channel send"),
                                );
                            }
                            FreshRequest::BusinessOperation {
                                building,
                                action,
                                reply,
                            } => {
                                let spectating = session
                                    .connected
                                    .as_ref()
                                    .is_some_and(|c| c.commands.is_spectator());
                                let result = if crate::spectator_overlay::blocks_gameplay_mutation(
                                    spectating,
                                ) {
                                    Ok(false)
                                } else {
                                    host.business_operation(&mut session, &assets, building, action)
                                };
                                let _ = reply
                                    .stall_send(result, openmt2001::stall_site!("channel send"));
                            }
                            FreshRequest::Card(action) => {
                                let spectating = session
                                    .connected
                                    .as_ref()
                                    .is_some_and(|c| c.commands.is_spectator());
                                if !crate::spectator_overlay::blocks_gameplay_mutation(spectating)
                                    && let Err(error) =
                                        host.human_card(&mut session, &assets, action)
                                {
                                    host.fail(error);
                                }
                            }
                            FreshRequest::HumanDialog(response, reply) => {
                                if let Err(error) =
                                    host.human_dialog_reply(&mut session, &assets, response)
                                {
                                    host.fail(error);
                                }
                                let _ = reply.stall_send(
                                    host.take_prompts(&session),
                                    openmt2001::stall_site!("channel send"),
                                );
                            }
                            FreshRequest::AuctionButton(button) => {
                                let spectating = session
                                    .connected
                                    .as_ref()
                                    .is_some_and(|c| c.commands.is_spectator());
                                if !crate::spectator_overlay::blocks_gameplay_mutation(spectating)
                                    && let Err(error) =
                                        host.auction_button(&mut session, &assets, button)
                                {
                                    host.fail(error);
                                }
                            }
                            FreshRequest::Citizen { query, reply } => {
                                let _ = reply
                                    .send(citizen::Snapshot::capture(&session, query).map(Some));
                            }
                            FreshRequest::ResidentReport { query, reply } => {
                                let _ = reply.send(query.sample(&session));
                            }
                            FreshRequest::CitizenShortcutGate { reply } => {
                                let _ = reply.send(citizen::selected_level_busy(&session.catalog));
                            }
                            FreshRequest::NextCitizen { after, reply } => {
                                let _ = reply.send(citizen::Snapshot::next(&session, after));
                            }
                            FreshRequest::ResidentMarkers { reply } => {
                                let _ = reply.send(openmt2001::people_markers::from_world(
                                    &session.world,
                                    assets.image,
                                    &session.roster.manager,
                                ));
                            }
                            FreshRequest::Residents { reply } => {
                                let result = crate::people_scene::Layer::from_resources(
                                    &session,
                                    &self.suncols,
                                    cache.people.as_ref().unwrap(),
                                );
                                let _ = reply
                                    .stall_send(result, openmt2001::stall_site!("channel send"));
                            }
                            FreshRequest::Vehicles { reply } => {
                                // The frontend asks once per rendered frame. As in
                                // the original main loop 4b9480, dispatch the timers
                                // first, then draw road poses at the logic timer's
                                // progress, so cars glide between 25 Hz ticks.
                                let elapsed = timing.elapsed_now();
                                {
                                    let _host_profile =
                                        frame_profile.as_ref().map(|profile| profile.host());
                                    let _stage = openmt2001::stall_stage!("Host frame");
                                    host.frame(&mut session, &assets, elapsed);
                                }
                                if std::mem::take(&mut host.synchronize_time) {
                                    timing.synchronize_now();
                                }
                                if host.camera_retired() {
                                    break;
                                }
                                last_tick = Instant::now();
                                let result = session.project_road_traffic().and_then(|()| {
                                    crate::vehicle_scene::Layer::from_resources(
                                        &session,
                                        &self.suncols,
                                        cache.vehicles.as_ref().unwrap(),
                                    )
                                });
                                let _ = reply
                                    .stall_send(result, openmt2001::stall_site!("channel send"));
                            }
                            FreshRequest::Transport { reply } => {
                                let mut auxiliaries = Vec::new();
                                let result = session
                                    .advance_transport_frame(|auxiliary| {
                                        auxiliaries.push(*auxiliary);
                                        Ok(())
                                    })
                                    .and_then(|()| {
                                        crate::transport_scene::Layer::from_resources(
                                            &session,
                                            &self.suncols,
                                            cache.transport.as_ref().unwrap(),
                                            auxiliaries,
                                        )
                                    });
                                let _ = reply
                                    .stall_send(result, openmt2001::stall_site!("channel send"));
                            }
                            FreshRequest::ReportActivity(subscription) => {
                                host.report_activity = Some(subscription);
                            }
                            FreshRequest::WatchOperations(watch) => host.watch_operations(watch),
                            FreshRequest::WatchResidentReport(watch) => {
                                host.watch_resident_report(watch)
                            }
                            FreshRequest::WatchAuctionMap(activity) => {
                                host.watch_auction_map(activity);
                            }
                            FreshRequest::EditBusiness {
                                target,
                                action,
                                steps,
                                reply,
                            } => {
                                let spectating = session
                                    .connected
                                    .as_ref()
                                    .is_some_and(|c| c.commands.is_spectator());
                                let result = if crate::spectator_overlay::blocks_gameplay_mutation(
                                    spectating,
                                ) {
                                    Err("Spectators cannot edit businesses".into())
                                } else if host.failure.is_some() {
                                    Err("Stopped session cannot edit businesses".into())
                                } else {
                                    crate::business_edit::edit_steps(
                                        &mut session,
                                        &assets,
                                        target,
                                        action,
                                        steps,
                                    )
                                };
                                let _ = reply
                                    .stall_send(result, openmt2001::stall_site!("channel send"));
                            }
                            #[cfg(test)]
                            FreshRequest::Run(running) => {
                                let elapsed = timing.elapsed_now();
                                {
                                    let _host_profile =
                                        frame_profile.as_ref().map(|profile| profile.host());
                                    let _stage = openmt2001::stall_stage!("Host frame");
                                    host.frame(&mut session, &assets, elapsed);
                                }
                                if std::mem::take(&mut host.synchronize_time) {
                                    timing.synchronize_now();
                                }
                                if host.camera_retired() {
                                    break;
                                }
                                host.set_running(running);
                                last_tick = Instant::now();
                            }
                            FreshRequest::Options { open, reply } => {
                                let elapsed = timing.elapsed_now();
                                {
                                    let _host_profile =
                                        frame_profile.as_ref().map(|profile| profile.host());
                                    let _stage = openmt2001::stall_stage!("Host frame");
                                    host.frame(&mut session, &assets, elapsed);
                                }
                                if std::mem::take(&mut host.synchronize_time) {
                                    timing.synchronize_now();
                                }
                                if host.camera_retired() {
                                    break;
                                }
                                let result = host.options(
                                    &mut session.world.pause,
                                    &mut session.hooks.timers,
                                    open,
                                );
                                if let Err(error) = &result {
                                    host.fail(error.clone());
                                }
                                let _ = reply
                                    .stall_send(result, openmt2001::stall_site!("channel send"));
                                last_tick = Instant::now();
                            }
                            FreshRequest::DismissMarketShare => host.dismiss_market_share(),
                            FreshRequest::ToggleSpeed => {
                                let spectating = session
                                    .connected
                                    .as_ref()
                                    .is_some_and(|c| c.commands.is_spectator());
                                if !crate::spectator_overlay::blocks_gameplay_mutation(spectating) {
                                    host.toggle_speed_control(&session.world.pause);
                                }
                            }
                            FreshRequest::StepSpeed {
                                action,
                                turbo_enabled,
                            } => {
                                host.step_speed_control(
                                    &session.world.pause,
                                    action,
                                    turbo_enabled,
                                );
                            }
                            FreshRequest::Chat(text, recipients) => {
                                if let Some(connection) = &session.connected
                                    && !crate::spectator_overlay::blocks_gameplay_mutation(
                                        connection.commands.is_spectator(),
                                    )
                                    && let Err(error) =
                                        connection.worker.submit_chat(text, Some(recipients))
                                {
                                    host.fail(error);
                                }
                            }
                            FreshRequest::PropertyReportCompletion { category, today } => {
                                if let Err(error) =
                                    session.publish_property_report_completion(category, today)
                                {
                                    host.fail(error);
                                }
                            }
                            FreshRequest::ComparisonMode(mode) => {
                                if let Err(error) = host.select_comparison(&session, &assets, mode)
                                {
                                    host.fail(error);
                                }
                            }
                            FreshRequest::ScenarioReminder => {
                                if let Some(level) = session.catalog.selected_level() {
                                    host.scenario_reminder(level, session.world.objective.kind);
                                }
                            }
                            FreshRequest::Stats(action) => {
                                if let Err(error) = host.stats_action(&mut session, action) {
                                    host.fail(error);
                                }
                            }
                            FreshRequest::DismissPrompt(id, reply) => {
                                let elapsed = timing.elapsed_now();
                                {
                                    let _host_profile =
                                        frame_profile.as_ref().map(|profile| profile.host());
                                    let _stage = openmt2001::stall_stage!("Host frame");
                                    host.frame(&mut session, &assets, elapsed);
                                }
                                if std::mem::take(&mut host.synchronize_time) {
                                    timing.synchronize_now();
                                }
                                if host.camera_retired() {
                                    break;
                                }
                                if host.failure.is_none()
                                    && let Err(error) = session.dispatch_session_event(
                                        "InterfacePromptDismiss",
                                        id as i32,
                                        &assets,
                                        true,
                                    )
                                {
                                    host.fail(error);
                                }
                                host.finish_prompt_callback(&session);
                                last_tick = Instant::now();
                                if let Some(reply) = reply {
                                    let _ = reply.stall_send(
                                        host.take_prompts(&session),
                                        openmt2001::stall_site!("channel send"),
                                    );
                                }
                            }
                            FreshRequest::TutorialLink => {
                                if let Err(error) = host.tutorial_link_event(&mut session, &assets)
                                {
                                    host.fail(error);
                                }
                            }
                            FreshRequest::TutorialControl(id) => {
                                if let Err(error) = host.tutorial_event(&mut session, &assets, id) {
                                    host.fail(error);
                                }
                            }
                            FreshRequest::TutorialProducer { control, event } => {
                                if let Err(error) = host.tutorial_producer_event(
                                    &mut session,
                                    &assets,
                                    control,
                                    event,
                                ) {
                                    host.fail(error);
                                }
                            }
                            FreshRequest::TutorialPick(pick) => {
                                if let Err(error) = host.tutorial_pick(&mut session, &assets, pick)
                                {
                                    host.fail(error);
                                }
                            }
                            FreshRequest::WindowTexturePublished(revision) => {
                                session.window_texture.published(revision);
                            }
                            FreshRequest::Status { camera, reply } => {
                                host.observe_presentation_camera(camera);
                                let _ = reply.stall_send(
                                    host.status(&session),
                                    openmt2001::stall_site!("channel send"),
                                );
                            }
                            #[cfg(test)]
                            FreshRequest::DispatchProbe(reply) => {
                                let _ = reply.stall_send(
                                    DispatchProbe {
                                        pause: session.world.pause.bytes,
                                        tasks: session.hooks.timers.clone(),
                                        frequency: (
                                            session.hooks.frequency.frequency,
                                            session.hooks.frequency.calendar_timer,
                                            session.hooks.frequency.logic_timer,
                                        ),
                                    },
                                    openmt2001::stall_site!("channel send"),
                                );
                            }
                            FreshRequest::LogicTick(reply) => {
                                let clock = &session.world.clock;
                                let _ = reply.stall_send(
                                    crate::time_panel::ClockSample {
                                        ticks: clock.timing[0],
                                        interface_ticks: host.interface_ticks(),
                                        prompt_updates: host.prompt_updates(),
                                        year: 1930 + clock.calendar[2] * 10 + clock.calendar[1],
                                        hour: clock.hour(),
                                        fraction: clock.timing[2],
                                        speed: host.policy.scheduler.iterations,
                                    },
                                    openmt2001::stall_site!("channel send"),
                                );
                            }
                            FreshRequest::Planning { category, reply } => {
                                let _ = reply.stall_send(
                                    crate::build_panel::Context::from_session(&session, category),
                                    openmt2001::stall_site!("channel send"),
                                );
                            }
                            FreshRequest::WatchStrategic(activity) => {
                                host.watch_strategic(activity);
                            }
                            FreshRequest::WatchPlanning(activity) => {
                                host.watch_planner(activity);
                            }
                            FreshRequest::BuildDrag { category, reply } => {
                                let spectating = session
                                    .connected
                                    .as_ref()
                                    .is_some_and(|c| c.commands.is_spectator());
                                let result = if crate::spectator_overlay::blocks_gameplay_mutation(
                                    spectating,
                                ) {
                                    Ok(None)
                                } else {
                                    (|| {
                                        session.clear_build_preview(assets.image)?;
                                        if session.planning_exits(category)? {
                                            return Ok(None);
                                        }
                                        host.complete_build_drag(&mut session, &assets).map(Some)
                                    })()
                                };
                                if let Err(error) = &result {
                                    host.fail(error.clone());
                                }
                                let _ = reply
                                    .stall_send(result, openmt2001::stall_site!("channel send"));
                            }
                            FreshRequest::ClearBuildPreview => {
                                if let Err(error) = session.clear_build_preview(assets.image) {
                                    host.fail(error);
                                }
                            }
                            FreshRequest::Build {
                                form,
                                submit,
                                reply,
                            } => {
                                let spectating = session
                                    .connected
                                    .as_ref()
                                    .is_some_and(|c| c.commands.is_spectator());
                                let result = (|| {
                                    if submit
                                        && crate::spectator_overlay::blocks_gameplay_mutation(
                                            spectating,
                                        )
                                    {
                                        return Ok(None);
                                    }
                                    if submit && host.failure.is_some() {
                                        return Err(
                                            "Stopped session cannot submit construction".into()
                                        );
                                    }
                                    // The loop's own assets are the same image, board
                                    // and build file: rebuilding them per quote only
                                    // added to the wait.
                                    let reply = session.plan_build(&form, &assets, submit, |event|
                                        Err(format!("paused worker received immediate command effect {event:?}")))?;
                                    // 424600's Accept asks 48a6d0, which shows the
                                    // refusal modal and leaves the planner open.
                                    if submit
                                        && reply.as_ref().is_some_and(|q| q.refused_for_cash())
                                    {
                                        host.refuse_insufficient_cash()?;
                                    }
                                    Ok(reply)
                                })();
                                let _ = reply
                                    .stall_send(result, openmt2001::stall_site!("channel send"));
                            }
                            FreshRequest::Inspect { camera, reply } => {
                                let _ = reply.stall_send(
                                    self.inspect_fresh(&mut session, camera, &mut cache)
                                        .map_err(Into::into),
                                    openmt2001::stall_site!("channel send"),
                                );
                            }
                        }
                    }
                    host.retire_direct_end_presentation();
                    camera_producer::record_host_exit(&exit_failures, &host);
                }
                if joined {
                    match crate::process_dispatch::custody_from_session(&mut session, timing) {
                        Ok(custody) => {
                            drop(session);
                            return Some(custody);
                        }
                        Err(error) => camera_producer::record_exit(&exit_failures, error),
                    }
                }
                drop(session);
            }
            Err(error) => {
                // A refused save ends only this attempt. Any other failed
                // start leaves no controllers to return and is terminal.
                if menu_custody.is_none() {
                    camera_producer::record_exit(&exit_failures, error.to_string());
                }
                let _ = tx.stall_send(Err(error), openmt2001::stall_site!("channel send"));
                return menu_custody;
            }
        }
        None
    }
    #[cfg(test)]
    pub(super) fn fresh_skirmish(
        &self,
        request: crate::menu::skirmish_route::Request,
        camera: CameraSample,
        cache: &mut SnapshotCache,
    ) -> Result<(LoadedInspection, crate::fresh_city::Session<'_>), String> {
        self.fresh_skirmish_joined(request, camera, cache, None)
    }
    pub(super) fn fresh_skirmish_joined(
        &self,
        request: crate::menu::skirmish_route::Request,
        camera: CameraSample,
        cache: &mut SnapshotCache,
        dispatch: Option<crate::process_dispatch::Seed>,
    ) -> Result<(LoadedInspection, crate::fresh_city::Session<'_>), String> {
        // Original 0x4ba3af writes Skirmish progression too. Recover the
        // selected profile from its save destination, never the editable name.
        let profile_path =
            crate::save_menu::progress_for_profile_root(&self.profile_root, &request.save_root);
        let directory = request.launch.directory.clone();
        let profile_name = request.launch.participants[0].name.clone();
        let difficulty = request.launch.difficulty;
        let image = self.image()?;
        let board = self.styled_board(&image)?;
        let file = openmt2001::build_file::BuildFile::parse(&self.build_file)?;
        let index = self.archive_index()?;
        let people = openmt2001::people::PeopleModels::load(&image, &index, &self.archive)?;
        let parameters = openmt2001::stall::read_to_string(
            self.installer.content_join("parameters/parameter.prm"),
            openmt2001::stall_site!("scenario file read"),
        )
        .map_err(|e| e.to_string())?;
        let timetable = openmt2001::stall::read_to_string(
            self.installer.content_join("parameters/timetable.prm"),
            openmt2001::stall_site!("scenario file read"),
        )
        .map_err(|e| e.to_string())?;
        let scripts = self.maps.parent().ok_or("script directory missing")?;
        // Catalog directory spelling is logical Windows data. Resolve its
        // actual supplied filesystem spelling before the Session's direct reads.
        let hub_path =
            crate::campaign_store::original_path(scripts, &format!("{directory}/hub.lua"))?
                .ok_or("selected Skirmish hub missing")?;
        let directory = hub_path
            .parent()
            .and_then(|p| p.file_name())
            .and_then(|s| s.to_str())
            .ok_or("selected Skirmish directory is not text")?
            .to_owned();
        // One seed per offline start; an explicit override supports replay.
        let seed = offline_launch_seed(self.offline_seed, launch_epoch_seed)?;
        let custom_maps = openmt2001::skirmish_maps::custom_maps_dir(&self.profile_root);
        let mut session = crate::fresh_city::Session::initialize_joined_with_custom_maps(
            crate::fresh_city::Inputs {
                tree_locators: Some(openmt2001::trees::ambient_locators(
                    &image,
                    &index,
                    &self.archive,
                )?),
                image: &image,
                board: &board,
                file: &file,
                people,
                vehicle_models: openmt2001::traffic::road::models::Models::from_original(
                    &image,
                    &index,
                    &self.archive,
                )?,
                road_routes: openmt2001::stall::read(
                    self.installer.content_join("Standard/route_smalltable.bin"),
                    openmt2001::stall_site!("scenario/audio file read"),
                )
                .map_err(|e| format!("road route table: {e}"))?,
                transport_models: openmt2001::traffic::models::Models::from_original(
                    &image,
                    &index,
                    &self.archive,
                )?,
                scripts,
                parameters: &parameters,
                era_styles: crate::fresh_city::load_era_styles(
                    &self.installer.content_join("parameters"),
                )?,
                timetable: &timetable,
                scenario: &directory,
                difficulty,
                selected_character: request.launch.participants[0]
                    .token
                    .ok_or("human token missing")?,
                profile_name: &profile_name,
                character_names: &self.character_names,
            },
            crate::fresh_city::Policy {
                seed,
                auxiliary_prior_bytes: [0; 0x11c],
            },
            Some(request.catalog),
            profile_path,
            false,
            Some(&self.style),
            crate::compatibility::Mode::StrictV14,
            Some(request.launch),
            self.process_runtime.clone(),
            dispatch,
            Some(custom_maps.as_path()),
        )?;
        session.chimney_smoke.bind_archive(&index, &self.archive)?;
        let loaded = self.inspect_fresh(&mut session, camera, cache)?;
        Ok((loaded, session))
    }

    #[cfg(test)]
    pub(super) fn fresh_preview(
        &self,
        setup: crate::singleplayer::Setup,
        camera: CameraSample,
        cache: &mut SnapshotCache,
    ) -> Result<(LoadedInspection, crate::fresh_city::Session<'_>), String> {
        self.fresh_preview_joined(setup, camera, cache, None)
    }
    pub(super) fn fresh_preview_joined(
        &self,
        setup: crate::singleplayer::Setup,
        camera: CameraSample,
        cache: &mut SnapshotCache,
        dispatch: Option<crate::process_dispatch::Seed>,
    ) -> Result<(LoadedInspection, crate::fresh_city::Session<'_>), String> {
        let (scenario_id, scenario_token) = match setup.preview {
            crate::singleplayer::Preview::Scenario(id) => {
                if let Some(level) = setup.catalog.find(id).map(|i| &setup.catalog.levels[i])
                    && crate::fresh_city::custom::valid_level(level)
                {
                    (
                        id,
                        std::str::from_utf8(level.directory())
                            .map_err(|_| "custom scenario directory is not UTF-8")?
                            .to_owned(),
                    )
                } else {
                    let scenario = crate::scenarios::find(id)?;
                    (id, scenario.token.to_owned())
                }
            }
            // Supplied v1.4 GAMESTART registers ID 400002 as "sandbox";
            // its hub creates the resident city and must run through Session.
            crate::singleplayer::Preview::Sandbox => (400002, "sandbox".to_owned()),
        };
        if setup.catalog.find(scenario_id).is_none() {
            return Err(format!(
                "level {scenario_id} is absent from the selected profile catalog"
            ));
        }
        let image = self.image()?;
        let board = self.styled_board(&image)?;
        let file = openmt2001::build_file::BuildFile::parse(&self.build_file)?;
        let index = self.archive_index()?;
        let people = openmt2001::people::PeopleModels::load(&image, &index, &self.archive)?;
        let parameters = openmt2001::stall::read_to_string(
            self.installer.content_join("parameters/parameter.prm"),
            openmt2001::stall_site!("scenario file read"),
        )
        .map_err(|e| e.to_string())?;
        let timetable = openmt2001::stall::read_to_string(
            self.installer.content_join("parameters/timetable.prm"),
            openmt2001::stall_site!("scenario file read"),
        )
        .map_err(|e| e.to_string())?;
        let scripts = self.maps.parent().ok_or("script directory missing")?;
        let difficulty = match setup.difficulty {
            crate::singleplayer::Difficulty::Easy => 0,
            crate::singleplayer::Difficulty::Medium => 1,
            crate::singleplayer::Difficulty::Hard => 2,
        };
        let is_custom = setup.catalog.find(scenario_id).is_some_and(|index| {
            crate::fresh_city::custom::valid_level(&setup.catalog.levels[index])
        });
        // Auxiliary prior bytes are an explicit host policy, not captured stack data.
        let input = crate::fresh_city::Inputs {
            tree_locators: Some(openmt2001::trees::ambient_locators(
                &image,
                &index,
                &self.archive,
            )?),
            image: &image,
            board: &board,
            file: &file,
            people,
            vehicle_models: openmt2001::traffic::road::models::Models::from_original(
                &image,
                &index,
                &self.archive,
            )?,
            road_routes: openmt2001::stall::read(
                self.installer.content_join("Standard/route_smalltable.bin"),
                openmt2001::stall_site!("scenario/audio file read"),
            )
            .map_err(|e| format!("road route table: {e}"))?,
            transport_models: openmt2001::traffic::models::Models::from_original(
                &image,
                &index,
                &self.archive,
            )?,
            scripts,
            parameters: &parameters,
            era_styles: crate::fresh_city::load_era_styles(
                &self.installer.content_join("parameters"),
            )?,
            timetable: &timetable,
            scenario: &scenario_token,
            difficulty,
            selected_character: setup.character_index,
            profile_name: &setup.profile_name,
            character_names: &self.character_names,
        };
        let seed = offline_launch_seed(self.offline_seed, launch_epoch_seed)?;
        let policy = crate::fresh_city::Policy {
            seed,
            auxiliary_prior_bytes: [0; 0x11c],
        };
        let mut session = crate::fresh_city::Session::initialize_joined(
            input,
            policy,
            Some(setup.catalog.clone()),
            Some(setup.profile_path.clone()),
            false,
            Some(&self.style),
            self.compatibility,
            None,
            self.process_runtime.clone(),
            dispatch,
        )?;
        session.chimney_smoke.bind_archive(&index, &self.archive)?;
        eprintln!(
            "Fresh city preview: {}, difficulty {difficulty}, {} residents, {} buildings; host seed{seed} / auxiliary prior bytes zero; player roster initialized; live worker enabled",
            scenario_token,
            session.world.ledgers.residents.active_count,
            session.models.bindings.len()
        );
        if is_custom {
            eprintln!(
                "Authored custom offline launch used host seed{seed}; named profile progress retained"
            );
        }
        session.setup = Some(setup);
        let loaded = self.inspect_fresh(&mut session, camera, cache)?;
        Ok((loaded, session))
    }

    #[cfg(test)]
    pub(super) fn saved_preview(
        &self,
        path: &std::path::Path,
        camera: CameraSample,
        cache: &mut SnapshotCache,
    ) -> Result<(LoadedInspection, crate::fresh_city::Session<'_>), String> {
        self.saved_preview_with_selection(path, camera, cache, None)
    }
    /// `Some(None)` represents a menu with no active profile. Tests invoking
    /// saved_preview directly use the unrestricted read-only preview path.
    #[cfg(test)]
    pub(super) fn saved_preview_with_selection(
        &self,
        path: &std::path::Path,
        camera: CameraSample,
        cache: &mut SnapshotCache,
        selected_root: Option<Option<&std::path::Path>>,
    ) -> Result<(LoadedInspection, crate::fresh_city::Session<'_>), String> {
        self.saved_preview_with_selection_joined(path, camera, cache, selected_root, None)
            .map_err(|error| error.to_string())
    }
    pub(super) fn saved_preview_with_selection_joined(
        &self,
        path: &std::path::Path,
        camera: CameraSample,
        cache: &mut SnapshotCache,
        selected_root: Option<Option<&std::path::Path>>,
        dispatch: Option<crate::process_dispatch::Seed>,
    ) -> Result<(LoadedInspection, crate::fresh_city::Session<'_>), crate::load::Failure> {
        self.prepare_saved_preview(path, camera, cache, selected_root, dispatch)
            .map_err(|error| {
                error
                    .context(&format!("Load Game {}: prepare saved city", path.display()))
                    // Game files read from the game folder are named from it.
                    .relative_to(&[
                        &self.installer,
                        // `scripts/...` is how the game folder names them.
                        self.maps
                            .parent()
                            .and_then(|scripts| scripts.parent())
                            .unwrap_or(&self.installer),
                    ])
            })
    }

    fn prepare_saved_preview(
        &self,
        path: &std::path::Path,
        camera: CameraSample,
        cache: &mut SnapshotCache,
        selected_root: Option<Option<&std::path::Path>>,
        dispatch: Option<crate::process_dispatch::Seed>,
    ) -> Result<(LoadedInspection, crate::fresh_city::Session<'_>), crate::load::Failure> {
        let bytes =
            openmt2001::stall::read(path, openmt2001::stall_site!("scenario/audio file read"))
                .map_err(|e| {
                    crate::load::Failure::Unreadable(format!("{}: {e}", path.display()))
                })?;
        let image = self.image()?;
        let scripts = self.maps.parent().ok_or("script directory missing")?;
        let catalog = crate::campaign_store::load_catalog(&image, scripts)?;
        let (save, index, [id, _, _, difficulty]) =
            crate::load::refusal::validate(&bytes, &image.session_save_compatibility()?, &catalog)?;
        crate::load::refusal::check_session_options(&save, image.release())?;
        interim_load_mode::validate_save(&save)?;
        if let Some(process) = &self.process_runtime {
            process.source_load_unjoined().map_err(|e| e.to_string())?;
        }
        let level = &catalog.levels[index];
        let scenario = std::str::from_utf8(level.directory())
            .map_err(|_| "saved scenario directory is not UTF-8")?;
        // Catalog names retain Windows casing; use the supplied directory's
        // spelling for the session's hub, player and AI reads on Linux.
        let scenario_path = crate::campaign_store::original_relative(scripts, scenario)?
            .ok_or("saved scenario script directory is missing")?;
        let scenario = scenario_path
            .to_str()
            .ok_or("saved scenario directory is not UTF-8")?;
        let difficulty =
            i32::try_from(difficulty).map_err(|_| "saved difficulty exceeds signed range")?;
        let board = self.styled_board(&image)?;
        let file = openmt2001::build_file::BuildFile::parse(&self.build_file)?;
        let index = self.archive_index()?;
        let parameters = openmt2001::stall::read_to_string(
            self.installer.content_join("parameters/parameter.prm"),
            openmt2001::stall_site!("scenario file read"),
        )
        .map_err(|e| e.to_string())?;
        let timetable = openmt2001::stall::read_to_string(
            self.installer.content_join("parameters/timetable.prm"),
            openmt2001::stall_site!("scenario file read"),
        )
        .map_err(|e| e.to_string())?;
        // An arbitrary original save has no authenticated V2 profile selection.
        let mut restored_presentation = Vec::new();
        let mut session = crate::fresh_city::Session::load_original_joined(
            crate::fresh_city::Inputs {
                tree_locators: Some(openmt2001::trees::ambient_locators(
                    &image,
                    &index,
                    &self.archive,
                )?),
                image: &image,
                board: &board,
                file: &file,
                people: openmt2001::people::PeopleModels::load(&image, &index, &self.archive)?,
                vehicle_models: openmt2001::traffic::road::models::Models::from_original(
                    &image,
                    &index,
                    &self.archive,
                )?,
                transport_models: openmt2001::traffic::models::Models::from_original(
                    &image,
                    &index,
                    &self.archive,
                )?,
                road_routes: openmt2001::stall::read(
                    self.installer.content_join("Standard/route_smalltable.bin"),
                    openmt2001::stall_site!("scenario/audio file read"),
                )
                .map_err(|e| format!("road route table: {e}"))?,
                scripts,
                parameters: &parameters,
                era_styles: crate::fresh_city::load_era_styles(
                    &self.installer.content_join("parameters"),
                )?,
                timetable: &timetable,
                scenario,
                difficulty,
                selected_character: 0,
                profile_name: b"Loaded original game",
                character_names: &self.character_names,
            },
            crate::fresh_city::Policy {
                seed: 0,
                auxiliary_prior_bytes: [0; 0x11c],
            },
            &bytes,
            None,
            None,
            Some(&mut restored_presentation),
            Some(&self.style),
            self.process_runtime.clone(),
            dispatch,
        )?;
        session.chimney_smoke.bind_archive(&index, &self.archive)?;
        // Native restore success4bcd74/7b precedes the explicit modern extension.
        // Input/wrapper transition is published only by the later real focus
        // prefix; no reset or synthesized acquisition occurs on this worker.
        crate::process_dispatch::native_load_completed(&mut session)?;
        let metadata =
            session.restore_v2_extension_with_image(&save, &image, self.compatibility)?;
        if let Some(cameras) = &mut session.saved_cameras
            && crate::save_menu::camera_records::prepare_engine(cameras, metadata.is_some())?
        {
            eprintln!(
                "Load Game {}: repaired camera records written by an older engine build",
                path.display()
            );
        }
        if let (Some(cameras), Some(metadata)) = (&mut session.saved_cameras, &metadata) {
            // A save made inside the auction room holds the room camera.
            let prior = metadata
                .auction
                .as_ref()
                .map(|auction| auction.prior_mode)
                .or(metadata.interface_mode)
                .unwrap_or(0);
            if crate::save_menu::camera_records::room_return(
                cameras,
                prior,
                metadata
                    .auction
                    .as_ref()
                    .and_then(|auction| auction.retained_camera()),
            )? {
                eprintln!(
                    "Load Game {}: the saved auction room camera returns to a city view",
                    path.display()
                );
            }
        }
        session.repair_imported_resident_models(self.compatibility, metadata.is_some())?;
        let saved_auction = metadata
            .as_ref()
            .and_then(|metadata| metadata.auction.clone());
        let saved_interface_mode = metadata
            .as_ref()
            .and_then(|metadata| metadata.interface_mode);
        let is_custom = session
            .catalog
            .selected_level()
            .is_some_and(crate::fresh_city::custom::valid_level);
        let filename = metadata.and_then(|metadata| metadata.profile_filename);
        let progress = if is_custom {
            // Custom progress belongs to the actively selected named profile.
            // An imported save's filename cannot choose another profile's writer.
            match selected_root {
                Some(Some(root)) => {
                    crate::save_menu::progress_for_profile_root(&self.profile_root, root)
                }
                Some(None) => None,
                None => filename
                    .as_ref()
                    .map(|name| self.profile_root.join("campaign").join(name)),
            }
        } else {
            filename.and_then(|filename| {
                let profile = self.profile_root.join("campaign").join(filename);
                let owner =
                    crate::save_menu::profile_root_for_campaign(&self.profile_root, &profile);
                selected_root
                    .is_none_or(|selected| selected == owner.as_deref())
                    .then_some(profile)
            })
        };
        if let Some(profile) = progress {
            crate::campaign_store::load_progress(&mut session.catalog, &profile)?;
            if !session.catalog.select_saved(id) {
                return Err(crate::load::Failure::UnavailableLevel(id));
            }
            session.campaign_profile = Some(profile);
        }
        let saved_viewpoint = session
            .saved_cameras
            .as_ref()
            .map(normal_saved_city_viewpoint)
            .transpose()?;
        let saved_prior_mode = saved_interface_mode
            .or_else(|| saved_auction.as_ref().map(|auction| auction.prior_mode))
            .or_else(|| {
                (session.saved_logic_mode == Some(2)
                    && session.world.city.auction.controller.reference != 0)
                    .then(|| {
                        u32::from_le_bytes(
                            session.world.city.auction.controller.record[0x150..0x154]
                                .try_into()
                                .unwrap(),
                        )
                    })
            });
        let camera = saved_viewpoint.map_or(camera, |(sample, _)| sample);
        let mut loaded = self.inspect_fresh(&mut session, camera, cache)?;
        loaded.interim_load_mode =
            interim_load_mode::Pending::from_save(&save, session.roster.status.current_player)?;
        loaded.saved_viewpoint = saved_viewpoint;
        loaded.saved_prior_mode = saved_prior_mode;
        loaded.saved_auction = saved_auction;
        loaded.restored_presentation = restored_presentation;
        Ok((loaded, session))
    }

    pub(super) fn ensure_appearance_assets(&self, cache: &mut SnapshotCache) -> Result<(), String> {
        if cache.appearance_assets.is_none() {
            let tab = openmt2001::stall::read(
                self.installer
                    .content_join("Standard/fonts/coppgoth23p.tab"),
                openmt2001::stall_site!("scenario/audio file read"),
            )
            .map_err(|e| format!("saved appearance font4: {e}"))?;
            let offsets = openmt2001::stall::read(
                self.language.content_join("tycoon.off"),
                openmt2001::stall_site!("scenario/audio file read"),
            )
            .map_err(|e| format!("saved appearance language offsets: {e}"))?;
            let glyphs = openmt2001::stall::read(
                self.language.content_join("tycoon.bin"),
                openmt2001::stall_site!("scenario/audio file read"),
            )
            .map_err(|e| format!("saved appearance language glyphs: {e}"))?;
            cache.appearance_assets = Some(Arc::new(
                crate::save_appearance::Assets::from_original(&self.directory, &self.archive)?
                    .with_language(&tab, &offsets, &glyphs)?,
            ));
        }
        Ok(())
    }

    pub(super) fn append_static_appearance(
        &self,
        prepared: &std::collections::BTreeMap<
            usize,
            (
                openmt2001::scene::SceneBuilding,
                openmt2001::save::appearance::ModelIdentity,
                u32,
            ),
        >,
        scene: &mut Scene,
        detail_visibility: &mut DetailVisibility,
        cache: &mut SnapshotCache,
        context: StaticAppearanceContext<'_, '_>,
    ) -> Result<(), String> {
        let started = Instant::now();
        let fixed: &[openmt2001::scene::SceneBuilding] = if context.fixed_structures {
            &scene.city_structures
        } else {
            &[]
        };
        #[cfg(test)]
        let use_cache = !cache.cold_static_assembly;
        #[cfg(not(test))]
        let use_cache = true;
        let fixed_templates_owned;
        let fixed_templates: &[Vec<openmt2001::save::appearance::RendererTemplate>] = if fixed
            .is_empty()
        {
            &[]
        } else if use_cache {
            if cache.fixed_detail_templates.is_none() {
                let file = openmt2001::build_file::BuildFile::parse(&self.build_file)?;
                cache.fixed_detail_templates = Some(
                    fixed
                        .iter()
                        .map(|building| {
                            openmt2001::save::appearance::renderer_templates(
                                &file,
                                building.selected,
                                1,
                            )
                        })
                        .collect::<Result<Vec<_>, _>>()?,
                );
            }
            cache.fixed_detail_templates.as_deref().unwrap()
        } else {
            let file = openmt2001::build_file::BuildFile::parse(&self.build_file)?;
            fixed_templates_owned = fixed
                .iter()
                .map(|building| {
                    openmt2001::save::appearance::renderer_templates(&file, building.selected, 1)
                })
                .collect::<Result<Vec<_>, _>>()?;
            &fixed_templates_owned
        };
        let instances = prepared
            .values()
            .flat_map(|(building, identity, _)| {
                identity
                    .renderer_templates
                    .iter()
                    .filter(|row| crate::static_detail::supports(row.descriptor))
                    .map(move |row| (building, row))
            })
            .chain(
                fixed
                    .iter()
                    .zip(fixed_templates)
                    .flat_map(|(building, rows)| {
                        rows.iter()
                            .filter(|row| crate::static_detail::supports(row.descriptor))
                            .map(move |row| (building, row))
                    }),
            )
            .collect::<Vec<_>>();
        let instance_count = instances.len();
        if instance_count == 0 {
            return Ok(());
        }
        if cache.static_details.is_none() {
            let index = self.archive_index()?;
            cache.static_details = Some(Arc::new(crate::static_detail::Resources::load(
                context.image,
                &index,
                &self.archive,
            )?));
        }
        let load_elapsed = started.elapsed();
        let static_details = Arc::clone(cache.static_details.as_ref().unwrap());
        let (draws, spans, mut lighting) = if use_cache {
            static_details.draws_with_lighting_cached(
                &instances,
                &self.suncols,
                context.hour,
                &mut cache.static_detail_cache,
            )?
        } else {
            static_details.draws_with_lighting(&instances, &self.suncols, context.hour)?
        };
        if std::env::var_os("OPENMT2001_PROFILE_SNAPSHOTS").is_some() {
            eprintln!(
                "Live static details: instances={} load={load_elapsed:?} draws={:?} total={:?}",
                instance_count,
                started.elapsed() - load_elapsed,
                started.elapsed()
            );
        }
        scene.vertex_count += draws.iter().map(|draw| draw.vertices.len()).sum::<usize>();
        let first = scene.draws.len();
        scene.draws.extend(draws);
        for inputs in &mut lighting {
            inputs.draw += first;
        }
        scene.retain_model_detail_lighting(lighting)?;
        for span in spans {
            if scene
                .city_structures
                .iter()
                .any(|building| building.block_id == span.category)
            {
                #[cfg(test)]
                cache
                    .fixed_detail_spans
                    .push((first + span.draw, span.vertices));
                continue;
            }
            let center = context
                .board
                .blocks
                .iter()
                .find(|block| block.id == span.category)
                .ok_or("static detail category missing from board")?
                .center;
            detail_visibility.add(
                scene,
                span.category,
                center,
                first + span.draw,
                span.vertices,
                span.pivot_y,
            )?;
        }
        #[cfg(test)]
        cache.static_detail_ranges.push(first..scene.draws.len());
        scene.diagnostics.push(format!(
            "Static appearance: {} original TM detail instances",
            instance_count,
        ));
        Ok(())
    }

    pub(super) fn appearance_payload(
        session: &crate::fresh_city::Session<'_>,
        record: &[u8; openmt2001::building_pool::RECORD_SIZE],
        assets: &crate::save_appearance::Assets,
    ) -> Result<(u32, crate::save_appearance::RefreshLabels), String> {
        //485520 reads metadata character/name, independently of roster slot.
        let owner = usize::from(record[0x2d]);
        if owner > 6 {
            return Err("appearance owner leaves roster".into());
        }
        let (class, name) = if owner == 0 {
            (10, None)
        } else {
            let metadata = &session.saved_player_metadata[owner - 1];
            let name = &metadata[8..];
            let len = name
                .iter()
                .position(|&byte| byte == 0)
                .ok_or("appearance owner metadata name unterminated")?;
            (
                u32::from_le_bytes(metadata[..4].try_into().unwrap()),
                Some(&name[..len]),
            )
        };
        let business = u32::from_le_bytes(record[0x1c..0x20].try_into().unwrap());
        let kind = if business == u32::MAX {
            -1
        } else {
            let row = session
                .world
                .ledgers
                .businesses
                .get(business as usize)
                .ok_or("appearance building business index outside pool")?;
            i32::from_le_bytes(row[4..8].try_into().unwrap())
        };
        let name_id = if kind == -1 {
            0x35e
        } else {
            let info = session
                .world
                .catalog
                .info
                .rows()
                .get(usize::try_from(kind).map_err(|_| "appearance business subtype is negative")?)
                .ok_or("appearance business subtype outside catalog")?;
            u32::from_le_bytes(info[4..8].try_into().unwrap())
        };
        let mut payload = assets.refresh_labels(name, name_id)?;
        payload.banner = Some(crate::save_appearance::BannerSelection::refreshed(
            class, kind,
        )?);
        Ok((class, payload))
    }

    fn appearance_business_states(
        session: &crate::fresh_city::Session<'_>,
    ) -> Result<std::collections::BTreeMap<usize, u32>, String> {
        let mut states = std::collections::BTreeMap::new();
        for (slot, building) in session.world.buildings.iter().enumerate() {
            if building[0x3f] == 0 {
                continue;
            }
            let index = u32::from_le_bytes(building[0x1c..0x20].try_into().unwrap());
            if index == u32::MAX {
                continue;
            }
            let business = session
                .world
                .ledgers
                .businesses
                .get(index as usize)
                .ok_or("appearance business leaves live pool")?;
            if usize::from(u16::from_le_bytes(business[8..10].try_into().unwrap())) != slot {
                return Err("appearance business/building linkage disagrees".into());
            }
            states.insert(
                slot,
                u32::from_le_bytes(business[0x6c..0x70].try_into().unwrap()),
            );
        }
        Ok(states)
    }

    pub(super) fn append_saved_appearance(
        &self,
        session: &crate::fresh_city::Session<'_>,
        scene: &mut Scene,
        detail_visibility: &mut DetailVisibility,
        cache: &mut SnapshotCache,
    ) -> Result<(), String> {
        use openmt2001::{
            save::{SavedBuilding, appearance, restore},
            scene::SceneBuilding,
        };
        self.ensure_appearance_assets(cache)?;
        let image = self.image()?;
        #[cfg(test)]
        let use_cache = !cache.cold_static_assembly;
        #[cfg(not(test))]
        let use_cache = true;
        let board = if use_cache {
            if cache.styled_board.is_none() {
                cache.styled_board = Some(Arc::new(self.styled_board(&image)?));
            }
            Arc::clone(cache.styled_board.as_ref().unwrap())
        } else {
            Arc::new(self.styled_board(&image)?)
        };
        let mut parsed_file: Option<openmt2001::build_file::BuildFile<'_>> = None;
        let mut prepared = std::collections::BTreeMap::new();
        let mut labels = std::collections::BTreeMap::new();
        for inspection in &scene.inspection_buildings {
            let Some(slot) = inspection.runtime_slot else {
                continue;
            };
            let Some(identity) = session.models.appearance_candidates.get(&slot) else {
                continue;
            };
            let record = &session.world.buildings[slot];
            if record[0x3f] == 0 || !detail_model_at_unit_scale(record) {
                continue;
            }
            let prefix: [u8; 0x40] = record[..0x40].try_into().unwrap();
            let (building, current_res) = if use_cache {
                if let Some((b, id_res)) = cache
                    .resolved_appearance_buildings
                    .get(&(inspection.category, prefix))
                {
                    (b.clone(), id_res.clone())
                } else {
                    let file = match parsed_file.as_ref() {
                        Some(f) => f,
                        None => {
                            parsed_file =
                                Some(openmt2001::build_file::BuildFile::parse(&self.build_file)?);
                            parsed_file.as_ref().unwrap()
                        }
                    };
                    let source = SavedBuilding {
                        slot,
                        category: inspection.category,
                        bytes: &prefix,
                    };
                    let b = SceneBuilding::from_saved(&source, &board, file)?;
                    let id_res = appearance::model_identity(file, b.selected, source.height());
                    cache
                        .resolved_appearance_buildings
                        .insert((inspection.category, prefix), (b.clone(), id_res.clone()));
                    (b, id_res)
                }
            } else {
                let file = match parsed_file.as_ref() {
                    Some(f) => f,
                    None => {
                        parsed_file =
                            Some(openmt2001::build_file::BuildFile::parse(&self.build_file)?);
                        parsed_file.as_ref().unwrap()
                    }
                };
                let source = SavedBuilding {
                    slot,
                    category: inspection.category,
                    bytes: &prefix,
                };
                let b = SceneBuilding::from_saved(&source, &board, file)?;
                let id_res = appearance::model_identity(file, b.selected, source.height());
                (b, id_res)
            };
            let current = match current_res {
                Ok(identity) => identity,
                Err(error) if error.contains("has no native 4846f0 class") => continue,
                Err(error) => return Err(error),
            };
            if current != *identity {
                // A later in-game remodel needs a new 485200 binding. The
                // initial saved registry must not be drawn at its stale pose.
                continue;
            }
            let (class, text) = Self::appearance_payload(
                session,
                record,
                cache.appearance_assets.as_ref().unwrap(),
            )?;
            labels.insert(slot, text);
            prepared.insert(slot, (building, identity.clone(), class));
        }
        let mut categories = session.world.categories;
        let mut buildings = session.world.buildings.clone();
        let mut callbacks = Vec::new();
        restore::post_load_appearance_walk(
            &mut categories,
            &mut buildings,
            0x591318,
            |slot, _, _, _| {
                if prepared.contains_key(&slot) {
                    callbacks.push(slot);
                }
                Ok(())
            },
        )?;
        let business_states = Self::appearance_business_states(session)?;
        let appearance_assets = Arc::clone(cache.appearance_assets.as_ref().unwrap());
        let (details, replacements, spans, mut lighting) = if use_cache {
            crate::save_appearance::restored_draws_with_lighting_cached(
                &prepared,
                &callbacks,
                &image,
                &appearance_assets,
                &labels,
                &business_states,
                &mut cache.appearance_cache,
            )?
        } else {
            crate::save_appearance::restored_draws_with_lighting(
                &prepared,
                &callbacks,
                &image,
                &appearance_assets,
                &labels,
                &business_states,
            )?
        };
        scene.vertex_count += details
            .iter()
            .map(|draw| draw.vertices.len())
            .sum::<usize>();
        let first = scene.draws.len();
        scene.draws.extend(details);
        for inputs in &mut lighting {
            inputs.draw += first;
        }
        scene.retain_detail_lighting(lighting)?;
        for (slot, range, pivot_y) in spans {
            let building = &prepared.get(&slot).ok_or("appearance span slot missing")?.0;
            let center = board
                .blocks
                .iter()
                .find(|block| block.id == building.block_id)
                .ok_or("appearance category missing from board")?
                .center;
            for draw in range {
                let index = first + draw;
                detail_visibility.add(
                    scene,
                    building.block_id,
                    center,
                    index,
                    0..scene.draws[index].vertices.len(),
                    pivot_y,
                )?;
            }
        }
        self.append_static_appearance(
            &prepared,
            scene,
            detail_visibility,
            cache,
            StaticAppearanceContext {
                board: &board,
                image: &image,
                hour: session.world.clock.hour(),
                fixed_structures: true,
            },
        )?;
        scene.diagnostics.push(format!(
            "Saved appearance: {} prepared buildings, {replacements} native-order detail replacements",
            prepared.len(),
        ));
        Ok(())
    }

    /// Fresh map and newly built models also pass through native 485200 when
    /// the building binds. Draw the already checked constructor classes from
    /// each current model identity; keep unknown classes visible in diagnostics
    /// until their original renderer path is recovered. Saved models that still
    /// match their load-time identity already used the ordered 485520 walk.
    pub(super) fn append_current_appearance(
        &self,
        session: &crate::fresh_city::Session<'_>,
        scene: &mut Scene,
        detail_visibility: &mut DetailVisibility,
        cache: &mut SnapshotCache,
        after_saved_refresh: bool,
    ) -> Result<(), String> {
        use openmt2001::{
            save::{SavedBuilding, appearance},
            scene::SceneBuilding,
        };
        if !scene.inspection_buildings.iter().any(|inspection| {
            inspection.runtime_slot.is_some_and(|slot| {
                session.world.buildings[slot][0x3f] != 0
                    && session.models.bindings.contains_key(&slot)
            })
        }) {
            return Ok(());
        }
        let image = self.image()?;
        #[cfg(test)]
        let use_cache = !cache.cold_static_assembly;
        #[cfg(not(test))]
        let use_cache = true;
        let board = if use_cache {
            if cache.styled_board.is_none() {
                cache.styled_board = Some(Arc::new(self.styled_board(&image)?));
            }
            Arc::clone(cache.styled_board.as_ref().unwrap())
        } else {
            Arc::new(self.styled_board(&image)?)
        };
        let mut parsed_file: Option<openmt2001::build_file::BuildFile<'_>> = None;
        let mut prepared = std::collections::BTreeMap::new();
        let mut callbacks = Vec::new();
        let mut labels = std::collections::BTreeMap::new();
        let mut unsupported = std::collections::BTreeMap::<String, usize>::new();
        for inspection in &scene.inspection_buildings {
            let Some(slot) = inspection.runtime_slot else {
                continue;
            };
            let record = &session.world.buildings[slot];
            if record[0x3f] == 0 || !session.models.bindings.contains_key(&slot) {
                continue;
            }
            // The detail pose is for the completed model. Native 444ff0
            // gives status-4 buildings a unit model matrix even when their
            // auxiliary scale bytes are zero. For pending-world growth wait
            // until the auxiliary scale reaches one, so signs do not float
            // over a small construction model.
            if !detail_model_at_unit_scale(record) {
                continue;
            }
            let prefix: [u8; 0x40] = record[..0x40].try_into().unwrap();
            let (building, identity_res) = if use_cache {
                if let Some((b, id_res)) = cache
                    .resolved_appearance_buildings
                    .get(&(inspection.category, prefix))
                {
                    (b.clone(), id_res.clone())
                } else {
                    let file = match parsed_file.as_ref() {
                        Some(f) => f,
                        None => {
                            parsed_file =
                                Some(openmt2001::build_file::BuildFile::parse(&self.build_file)?);
                            parsed_file.as_ref().unwrap()
                        }
                    };
                    let source = SavedBuilding {
                        slot,
                        category: inspection.category,
                        bytes: &prefix,
                    };
                    let b = SceneBuilding::from_saved(&source, &board, file)?;
                    let id_res = appearance::model_identity(file, b.selected, source.height());
                    cache
                        .resolved_appearance_buildings
                        .insert((inspection.category, prefix), (b.clone(), id_res.clone()));
                    (b, id_res)
                }
            } else {
                let file = match parsed_file.as_ref() {
                    Some(f) => f,
                    None => {
                        parsed_file =
                            Some(openmt2001::build_file::BuildFile::parse(&self.build_file)?);
                        parsed_file.as_ref().unwrap()
                    }
                };
                let source = SavedBuilding {
                    slot,
                    category: inspection.category,
                    bytes: &prefix,
                };
                let b = SceneBuilding::from_saved(&source, &board, file)?;
                let id_res = appearance::model_identity(file, b.selected, source.height());
                (b, id_res)
            };
            let identity = match identity_res {
                Ok(identity) => identity,
                Err(error) if error.contains("has no native 4846f0 class") => {
                    *unsupported.entry(error).or_default() += 1;
                    continue;
                }
                Err(error) => return Err(error),
            };
            if after_saved_refresh
                && session.models.appearance_candidates.get(&slot) == Some(&identity)
            {
                continue;
            }
            let class = if openmt2001::building_geometry::refresh_appearance_on_bind(record) {
                self.ensure_appearance_assets(cache)?;
                let (class, text) = Self::appearance_payload(
                    session,
                    record,
                    cache.appearance_assets.as_ref().unwrap(),
                )?;
                callbacks.push(slot);
                labels.insert(slot, text);
                class
            } else {
                10
            };
            prepared.insert(slot, (building, identity, class));
        }
        let (details, spans, mut lighting) = if prepared.is_empty() {
            (Vec::new(), Vec::new(), Vec::new())
        } else {
            self.ensure_appearance_assets(cache)?;
            let business_states = Self::appearance_business_states(session)?;
            let appearance_assets = Arc::clone(cache.appearance_assets.as_ref().unwrap());
            let (details, _, spans, lighting) = if use_cache {
                crate::save_appearance::restored_draws_with_lighting_cached(
                    &prepared,
                    &callbacks,
                    &image,
                    &appearance_assets,
                    &labels,
                    &business_states,
                    &mut cache.appearance_cache,
                )?
            } else {
                crate::save_appearance::restored_draws_with_lighting(
                    &prepared,
                    &callbacks,
                    &image,
                    &appearance_assets,
                    &labels,
                    &business_states,
                )?
            };
            (details, spans, lighting)
        };
        scene.vertex_count += details
            .iter()
            .map(|draw| draw.vertices.len())
            .sum::<usize>();
        let first = scene.draws.len();
        scene.draws.extend(details);
        for inputs in &mut lighting {
            inputs.draw += first;
        }
        scene.retain_detail_lighting(lighting)?;
        for (slot, range, pivot_y) in spans {
            let building = &prepared.get(&slot).ok_or("appearance span slot missing")?.0;
            let center = board
                .blocks
                .iter()
                .find(|block| block.id == building.block_id)
                .ok_or("appearance category missing from board")?
                .center;
            for draw in range {
                let index = first + draw;
                detail_visibility.add(
                    scene,
                    building.block_id,
                    center,
                    index,
                    0..scene.draws[index].vertices.len(),
                    pivot_y,
                )?;
            }
        }
        self.append_static_appearance(
            &prepared,
            scene,
            detail_visibility,
            cache,
            StaticAppearanceContext {
                board: &board,
                image: &image,
                hour: session.world.clock.hour(),
                // After a saved refresh the saved pass has already submitted them.
                fixed_structures: !after_saved_refresh,
            },
        )?;
        scene.diagnostics.push(format!(
            "Current appearance: {} checked models, {} unsupported model classes",
            prepared.len(),
            unsupported.values().sum::<usize>(),
        ));
        for (class, count) in unsupported {
            scene
                .diagnostics
                .push(format!("{count} current models: {class}"));
        }
        Ok(())
    }

    /// Draws the era's road markings (004b8d20) from the installed
    /// `roadtextures` folder; returns the road draws whose pages changed.
    fn set_road_era(
        &self,
        scene: &mut Scene,
        era: u32,
        loader: &mut openmt2001::road_textures::Loader,
    ) -> Result<Vec<usize>, String> {
        let directory = self.installer.content_join("Standard/roadtextures");
        scene.set_road_era(era, |era, widths| loader.pages(&directory, era, widths))
    }

    pub(super) fn inspect_fresh(
        &self,
        session: &mut crate::fresh_city::Session<'_>,
        camera: CameraSample,
        cache: &mut SnapshotCache,
    ) -> Result<LoadedInspection, String> {
        let started = Instant::now();
        let image = self.image()?;
        let mut archive_index: Option<Arc<openmt2001::archive::ArchiveIndex>> = None;
        let input_elapsed = started.elapsed();
        let hour = session.world.clock.hour();
        let era = session.world.clock.calendar[2];
        let business_states = Self::appearance_business_states(session)?;
        let medallion_characters = session.landlord_medallion_characters()?;
        let current_window = session.window_texture.current();
        let window_texture_revision = current_window.as_ref().map(|image| image.revision);
        let has_tree_data = image
            .game_data()?
            .get(openmt2001::game_data::presentation::TREES)
            .is_ok();
        let trees_unchanged = if has_tree_data {
            cache.has_trees
                && cache.trees.is_some()
                && match &session.models.tree_state {
                    Some(state) => {
                        let pool = state.borrow();
                        cache
                            .tree_instances
                            .as_ref()
                            .is_some_and(|(revision, instances)| {
                                *revision == pool.revision() && instances.matches(pool.pool())
                            })
                    }
                    None => cache.tree_instances.is_none(),
                }
        } else {
            !cache.has_trees
        };
        let can_deliver_retained = cache.layout_version != 0
            && cache
                .committed_layout
                .load(std::sync::atomic::Ordering::Acquire)
                == cache.layout_version
            && cache.era == Some(era)
            && cache.landlord_medallion_characters == Some(medallion_characters)
            && trees_unchanged
            && cache.scaffolds.is_some()
            && cache.people.is_some()
            && cache.vehicles.is_some()
            && cache.transport.is_some();
        let profile_snapshot = std::env::var_os("OPENMT2001_PROFILE_SNAPSHOTS").is_some();
        let indexed_buildings = openmt2001::building_pool::indexed(&session.world.buildings);
        let cache_observation = profile_snapshot.then(|| {
            (
                cache.hour,
                cache.city.is_some(),
                cache.buildings.as_slice() == indexed_buildings,
                cache.scaffolds_active,
            )
        });
        let mut reuse_city = false;
        let mut updated_city_draws = Vec::new();
        let mut assembly_elapsed = std::time::Duration::ZERO;
        let mut appearance_elapsed = std::time::Duration::ZERO;
        let mut retained_city_update: Option<RetainedCityUpdate> = None;
        let mut full_scene: Option<Scene> = None;
        let mut detail_visibility = DetailVisibility::default();
        let mut scaffold_range = 0..0;
        let mut landlord_medallion_draws = 0..0;
        // A new game hour no longer forces a rebuild: on retained refreshes the
        // draw thread runs `Scene::relight_for_hour` in place, and on full-scene
        // reuse the worker brings `cache.city` to the hour lazily before cloning.
        // Building and business changes still rebuild structurally.
        if cache.appearance_business_states == business_states
            && let Some(mut city) = cache.city.take()
        {
            if cache.buildings.as_slice() == indexed_buildings {
                reuse_city = true;
            } else if let Some(draws) =
                city.patch_runtime_poses(&cache.buildings, indexed_buildings)?
            {
                reuse_city = true;
                updated_city_draws = draws;
                cache.buildings = indexed_buildings.to_vec();
            }
            if reuse_city {
                cache.hour = hour;
                // Move the base out while patching: a pose/metadata error can
                // leave partial writes, and must discard that base.
                session.refresh_scene_records(&mut city)?;
                if can_deliver_retained {
                    let has_scaffolds =
                        construction_scaffold::has_active(&session.world.pending_world);
                    let scaffold_draws = if has_scaffolds || cache.scaffolds_active {
                        let draws = cache.scaffolds.as_ref().unwrap().draws(
                            &session.world.pending_world,
                            &session.world.buildings,
                            &self.suncols,
                            hour,
                        )?;
                        if has_scaffolds {
                            updated_city_draws.extend(cache.scaffold_range.clone());
                        }
                        Some(draws)
                    } else {
                        None
                    };
                    cache.scaffolds_active = has_scaffolds;
                    scaffold_range = cache.scaffold_range.clone();
                    landlord_medallion_draws = cache.landlord_medallion_draws.clone();
                    retained_city_update = Some(RetainedCityUpdate {
                        saved_business_catalog: city.saved_business_catalog.clone(),
                        saved_commodity_rows: city.saved_commodity_rows,
                        inspection_buildings: city.inspection_buildings.clone(),
                        hour,
                        window_texture: current_window
                            .as_ref()
                            .map(|image| (image.revision, image.pixels.clone())),
                        scaffold_draws,
                        scaffold_range: scaffold_range.clone(),
                        #[cfg(test)]
                        building_count: city.building_count,
                        draw_count: cache.snapshot_draw_count,
                    });
                    cache.city = Some(city);
                } else {
                    if cache.city_hour != hour {
                        updated_city_draws.extend(city.relight_for_hour(hour, camera)?);
                        cache.city_hour = hour;
                    }
                    updated_city_draws.extend(city.set_street_furniture_era(era)?);
                    updated_city_draws.extend(self.set_road_era(
                        &mut city,
                        era,
                        &mut cache.road_textures,
                    )?);
                    if let Some(image) = &current_window {
                        updated_city_draws.extend(city.set_window_pixels(image.pixels.clone())?);
                    }
                    #[cfg(test)]
                    {
                        cache.city_clone_count += 1;
                    }
                    full_scene = Some(city.clone());
                    detail_visibility = cache.detail_visibility.clone();
                    cache.city = Some(city);
                }
            } else {
                // Keep `city` in cache so an owner/business-only rebuild below
                // can truncate back to its base watermark without reassembling
                // unchanged buildings and scenery.
                cache.city = Some(city);
            }
        }
        if retained_city_update.is_none() && full_scene.is_none() {
            #[cfg(test)]
            cache.static_detail_ranges.clear();
            #[cfg(test)]
            cache.fixed_detail_spans.clear();
            let assembly_started = Instant::now();
            // The retained game-data store spares every PE image the assembler
            // opens its own extraction of the executable's data (~0.23 s each).
            #[cfg(test)]
            let retained_data = (!cache.cold_extraction).then(|| &*self.game_data);
            #[cfg(not(test))]
            let retained_data = Some(&*self.game_data);
            #[cfg(test)]
            let use_warm_cache = !cache.cold_extraction && !cache.cold_static_assembly;
            #[cfg(not(test))]
            let use_warm_cache = true;
            let base_reusable = use_warm_cache
                && cache.base_watermark.is_some()
                && cache.city.is_some()
                && cache.buildings.len() == indexed_buildings.len()
                && cache
                    .buildings
                    .iter()
                    .zip(indexed_buildings.iter())
                    .all(|(old, new)| base_city_building_unchanged(old, new));
            let mut scene = if base_reusable {
                let mut city = cache.city.take().unwrap();
                let watermark = cache.base_watermark.unwrap();
                city.truncate_to_base(watermark);
                if cache.city_hour != hour {
                    city.relight_for_hour(hour, camera)?;
                    cache.city_hour = hour;
                }
                city.set_street_furniture_era(era)?;
                self.set_road_era(&mut city, era, &mut cache.road_textures)?;
                if let Some(image) = &current_window {
                    city.set_window_pixels(image.pixels.clone())?;
                }
                if cache.base_camera != Some(camera) {
                    city.reframe(camera)?;
                    cache.base_camera = Some(camera);
                }
                session.refresh_scene_records(&mut city)?;
                city
            } else {
                #[cfg(test)]
                let static_cache =
                    (!cache.cold_static_assembly).then_some(&mut cache.static_assembly);
                #[cfg(not(test))]
                let static_cache = Some(&mut cache.static_assembly);
                let mut scene = session.scene_with_style_cached(
                    &self.build_file,
                    OriginalAssets {
                        executable: &self.executable,
                        directory: &self.directory,
                        archive: &self.archive,
                    },
                    &self.suncols,
                    Some(camera),
                    true,
                    Some(&self.style),
                    retained_data,
                    static_cache,
                )?;
                // A new scene holds roads.tm's built-in pages until its first draw.
                self.set_road_era(&mut scene, era, &mut cache.road_textures)?;
                cache.base_watermark = Some(scene.base_watermark());
                cache.base_camera = Some(camera);
                scene
            };
            assembly_elapsed = assembly_started.elapsed();
            let appearance_started = Instant::now();
            if session.saved_logic_mode.is_some() {
                self.append_saved_appearance(session, &mut scene, &mut detail_visibility, cache)?;
                self.append_current_appearance(
                    session,
                    &mut scene,
                    &mut detail_visibility,
                    cache,
                    true,
                )?;
            } else {
                self.append_current_appearance(
                    session,
                    &mut scene,
                    &mut detail_visibility,
                    cache,
                    false,
                )?;
            }
            appearance_elapsed = appearance_started.elapsed();
            cache.hour = hour;
            cache.city_hour = hour;
            cache.appearance_business_states = business_states;
            cache.buildings = indexed_buildings.to_vec();
            cache.detail_visibility = detail_visibility.clone();
            cache.city = Some(scene.clone());
            full_scene = Some(scene);
        }
        if cache.styled_board.is_none() {
            cache.styled_board = Some(Arc::new(self.styled_board(&image)?));
        }
        let scaffold_started = Instant::now();
        let has_scaffolds = construction_scaffold::has_active(&session.world.pending_world);
        let retained_delta = retained_city_update.is_some();
        let (
            loaded_scene,
            trees,
            people,
            vehicles,
            transport,
            draw_count,
            scaffold_elapsed,
            city_elapsed,
        ) = if let Some(update) = retained_city_update {
            let scaffold_elapsed = scaffold_started.elapsed();
            let city_elapsed = started.elapsed();
            let people = crate::people_scene::Layer::from_resources(
                session,
                &self.suncols,
                cache.people.as_ref().unwrap(),
            )?;
            session.project_road_traffic()?;
            let vehicles = crate::vehicle_scene::Layer::from_resources(
                session,
                &self.suncols,
                cache.vehicles.as_ref().unwrap(),
            )?;
            let mut transport_auxiliaries = Vec::new();
            session.advance_transport_frame(|auxiliary| {
                transport_auxiliaries.push(*auxiliary);
                Ok(())
            })?;
            let transport = crate::transport_scene::Layer::from_resources(
                session,
                &self.suncols,
                cache.transport.as_ref().unwrap(),
                transport_auxiliaries,
            )?;
            let draw_count = update.draw_count;
            (
                LoadedScene::Retained(Box::new(update)),
                None,
                people,
                vehicles,
                transport,
                draw_count,
                scaffold_elapsed,
                city_elapsed,
            )
        } else {
            let mut scene = full_scene.expect("full scene prepared");
            cache.scaffolds_active = has_scaffolds;
            // 0x4bdc2e registers scaffold assets before normal city rendering.
            // Reserve their pages even while idle: planning may suppress full
            // snapshots when another building begins transitioning.
            if cache.scaffolds.is_none() {
                let index = load_archive_index(&mut archive_index, self)?;
                cache.scaffolds = Some(Arc::new(construction_scaffold::Resources::new(
                    &image,
                    index,
                    &self.archive,
                )?));
            }
            scaffold_range = scene.draws.len()..scene.draws.len();
            if let Some(scaffolds) = &cache.scaffolds {
                let range = scaffolds.append(
                    &mut scene,
                    &session.world.pending_world,
                    &session.world.buildings,
                    &self.suncols,
                    hour,
                )?;
                scaffold_range = range.clone();
                if has_scaffolds {
                    updated_city_draws.extend(range);
                }
            }
            // Normal city pass 4b3870 calls 4b3230 every frame right after the
            // city hardware surfaces, so the medallions follow the current
            // landlords: auctions, buy-outs and blocks returned to the city.
            if cache.landlord_medallions.is_none() {
                let index = load_archive_index(&mut archive_index, self)?;
                cache.landlord_medallions = Some(Arc::new(
                    crate::landlord_medallions::Assets::load(&image, index, &self.archive)?,
                ));
            }
            let medallions_start = scene.draws.len();
            scene.draws.extend(
                cache
                    .landlord_medallions
                    .as_ref()
                    .ok_or("landlord medallion assets missing")?
                    .draws(
                        &cache.styled_board.as_ref().unwrap().blocks,
                        &medallion_characters,
                    )?,
            );
            landlord_medallion_draws = medallions_start..scene.draws.len();
            let scaffold_elapsed = scaffold_started.elapsed();
            let city_elapsed = started.elapsed();
            let trees = if has_tree_data {
                if cache.trees.is_none() {
                    let index = load_archive_index(&mut archive_index, self)?;
                    cache.trees = Some(std::sync::Arc::new(crate::tree_scene::Resources::load(
                        &image,
                        index,
                        &self.archive,
                        &self.suncols,
                    )?));
                }
                let resources = cache.trees.as_ref().unwrap().clone();
                let mut trees = if let Some(state) = &session.models.tree_state {
                    let pool = state.borrow();
                    if !cache
                        .tree_instances
                        .as_ref()
                        .is_some_and(|(revision, instances)| {
                            *revision == pool.revision() && instances.matches(pool.pool())
                        })
                    {
                        cache.tree_instances =
                            Some((pool.revision(), resources.instances(pool.pool().clone())?));
                    }
                    crate::tree_scene::Layer::with_instances(
                        resources,
                        cache.tree_instances.as_ref().unwrap().1.clone(),
                        self.compatibility,
                    )
                } else {
                    crate::tree_scene::Layer::new(resources, self.compatibility)
                };
                trees.attach(&mut scene);
                Some(trees)
            } else {
                None
            };
            if cache.people.is_none() {
                let index = load_archive_index(&mut archive_index, self)?;
                cache.people = Some(Arc::new(crate::people_scene::Resources::new(
                    session,
                    &image,
                    index,
                    &self.archive,
                )?));
            }
            let mut people = crate::people_scene::Layer::from_resources(
                session,
                &self.suncols,
                cache.people.as_ref().unwrap(),
            )?;
            people.attach(&mut scene);
            if cache.vehicles.is_none() {
                let index = load_archive_index(&mut archive_index, self)?;
                cache.vehicles = Some(Arc::new(crate::vehicle_scene::Resources::new(
                    session,
                    &image,
                    index,
                    &self.archive,
                )?));
            }
            session.project_road_traffic()?;
            let mut vehicles = crate::vehicle_scene::Layer::from_resources(
                session,
                &self.suncols,
                cache.vehicles.as_ref().unwrap(),
            )?;
            vehicles.attach(&mut scene);
            if cache.transport.is_none() {
                let index = load_archive_index(&mut archive_index, self)?;
                cache.transport = Some(Arc::new(crate::transport_scene::Resources::new(
                    &session.transport_models,
                    &image,
                    index,
                    &self.archive,
                )?));
            }
            let mut transport_auxiliaries = Vec::new();
            session.advance_transport_frame(|auxiliary| {
                transport_auxiliaries.push(*auxiliary);
                Ok(())
            })?;
            let mut transport = crate::transport_scene::Layer::from_resources(
                session,
                &self.suncols,
                cache.transport.as_ref().unwrap(),
                transport_auxiliaries,
            )?;
            transport.attach(&mut scene);
            let draw_count = scene.draws.len();
            cache.era = Some(era);
            cache.landlord_medallion_characters = Some(medallion_characters);
            cache.scaffold_range = scaffold_range.clone();
            cache.landlord_medallion_draws = landlord_medallion_draws.clone();
            cache.snapshot_draw_count = draw_count;
            cache.has_trees = trees.is_some();
            cache.layout_version += 1;
            (
                LoadedScene::Full(Box::new(scene)),
                trees,
                people,
                vehicles,
                transport,
                draw_count,
                scaffold_elapsed,
                city_elapsed,
            )
        };
        let render_elapsed = started.elapsed();
        let board = cache.styled_board.as_ref().unwrap();
        let city_people = Some(crate::city_people::Report::from_world(
            &session.world,
            &image,
            &session.roster.manager,
        )?);
        let player_info = Some(crate::player_info::State::from_runtime(
            &session.roster.manager,
            &session.world.ledgers.players,
            session.roster.status.current_player,
        )?);
        let comparison = Some(crate::comparison::Data::from_runtime(
            &session.world,
            &player_info.as_ref().unwrap().records,
            &image,
            0x591318,
        )?);
        let mut block_information = crate::block_information::Report::from_runtime(
            &session.world,
            player_info.as_ref().unwrap(),
            &image,
        )?;
        if let Some(report) = &mut block_information {
            report.attach_railroads(
                &session.population.properties,
                session.world.settings.selected_income().daily_freight,
            )?;
        }
        let runtime_locator = (session.saved_logic_mode.is_none())
            .then(|| crate::locator::RuntimeInputs::from_world(&session.world));
        let consumer_polls = Some(crate::consumer_polls::Poll::from_runtime(&session.world)?);
        let city_ownership = Some(crate::city_ownership::Ownership::from_runtime(
            &session.world,
            player_info.as_ref().unwrap(),
        )?);
        let city_rights = crate::city_rights::Rights::from_runtime(
            &session.world,
            player_info.as_ref().unwrap(),
        )?;
        let city_prestige = Some(crate::city_prestige::Prestige::from_runtime(
            &session.world,
            board,
        )?);
        if let Some((previous_hour, had_city, buildings_equal, previous_scaffolds)) =
            cache_observation
        {
            eprintln!(
                "Live snapshot: inputs {input_elapsed:?}, assembly {assembly_elapsed:?}, appearance {appearance_elapsed:?}, scaffold {scaffold_elapsed:?}, city cumulative {:?}, actors/resources host elapsed {:?}, reports host elapsed {:?}, total host elapsed {:?}",
                city_elapsed,
                render_elapsed.saturating_sub(city_elapsed),
                started.elapsed().saturating_sub(render_elapsed),
                started.elapsed()
            );
            eprintln!(
                "Snapshot cache tick{} previous_hour{previous_hour} hour{hour} had_city{had_city} buildings_equal{buildings_equal} previous_scaffolds{previous_scaffolds} scaffolds{has_scaffolds} reuse_city{reuse_city} retained_delta{retained_delta} draws{draw_count}; host elapsed durations include waits; not thread CPU time or GPU execution",
                session.world.clock.timing[0],
            );
        }
        cache.construction_source.publish(
            session.world.clock.timing[0],
            &session.world.pending_world,
            &session.world.buildings,
            &session.demolition_points,
        );
        Ok(LoadedInspection {
            construction: Some(construction_scaffold::Layer::new(
                cache.construction_source.clone(),
                cache.scaffolds.clone(),
                scaffold_range,
                &session.world.buildings,
                &session.world.pending_world,
                session.world.clock.timing[0],
            )),
            navigator_input: None,
            tutorial_session: session.tutorial_state == 1,
            camera_epoch: None,
            camera_publisher: None,
            camera_inbox: None,
            camera_script_inbox: None,
            save_profile_root: None,
            logic_tick: Some(session.world.clock.timing[0]),
            construction_active: session
                .world
                .pending_world
                .records
                .iter()
                .any(|row| matches!(row[2], 1 | 2)),
            music_era: Some(era),
            environment_time: Some((hour, session.world.clock.timing[2])),
            snapshot_hour: Some(hour),
            window_texture_revision,
            layout_version: cache.layout_version,
            committed_layout: Some(Arc::clone(&cache.committed_layout)),
            imported_cameras: session
                .saved_cameras
                .map(openmt2001::camera::bank::Capture::from_records),
            saved_viewpoint: None,
            saved_prior_mode: None,
            interim_load_mode: Default::default(),
            saved_auction: None,
            restored_presentation: Vec::new(),
            reuse_city,
            updated_city_draws,
            landlord_medallion_draws,
            auction_requests: None,
            auction_audio_requests: None,
            transport_audio_requests: None,
            era_audio_requests: None,
            gameplay_sound_requests: None,
            player_info,
            comparison,
            city_people,
            runtime_locator,
            consumer_polls,
            city_ownership,
            city_rights,
            navigator_owners: crate::navigator::runtime_owners(
                &session.world.categories,
                &session.roster.manager,
                session.roster.status.current_player,
                &image,
            )?,
            block_information,
            city_prestige,
            scene: loaded_scene,
            detail_visibility,
            status: None,
            fresh_session: None,
            trees,
            people: Some(people),
            vehicles: Some(vehicles),
            transport: Some(transport),
        })
    }
    pub(super) fn preview_scene(
        &self,
        setup: crate::singleplayer::Setup,
        camera: CameraSample,
    ) -> Result<LoadedInspection, String> {
        eprintln!(
            "Preview setup: {:?}, character {}, profile {}",
            setup.difficulty,
            setup.character_index,
            String::from_utf8_lossy(&setup.profile_name)
        );
        let map = match setup.preview {
            crate::singleplayer::Preview::Scenario(id) => {
                let scenario = crate::scenarios::find(id)?;
                let map = scenario
                    .map
                    .ok_or("Preview unavailable: scenario initialization required")?;
                let path = self.maps.content_join(map);
                eprintln!(
                    "Static preview source: level {id}, {}, scripts/maps/{map}; hub not executed",
                    scenario.token
                );
                openmt2001::stall::read_to_string(
                    &path,
                    openmt2001::stall_site!("scenario file read"),
                )
                .map_err(|e| e.to_string())?
            }
            crate::singleplayer::Preview::Sandbox => String::new(),
        };
        // Diagnostic phase12 only: this is not a recovered initialization clock.
        render_scene::assemble_with_style(
            Request {
                build_file: &self.build_file,
                source: Source::Map(&map),
                original: Some(OriginalAssets {
                    executable: &self.executable,
                    directory: &self.directory,
                    archive: &self.archive,
                }),
                suncols: Some(&self.suncols),
                phase: Some(12),
                camera: Some(camera),
                width: crate::frame_target::LOGICAL_SIZE[0],
                height: crate::frame_target::LOGICAL_SIZE[1],
                animated: true,
            },
            Some(&self.style),
        )
        .map(|scene| LoadedInspection {
            navigator_input: None,
            tutorial_session: false,
            camera_epoch: None,
            camera_publisher: None,
            camera_inbox: None,
            camera_script_inbox: None,
            save_profile_root: None,
            logic_tick: None,
            construction_active: false,
            construction: None,
            music_era: None,
            environment_time: None,
            snapshot_hour: None,
            window_texture_revision: None,
            layout_version: 0,
            committed_layout: None,
            imported_cameras: None,
            saved_viewpoint: None,
            saved_prior_mode: None,
            interim_load_mode: Default::default(),
            saved_auction: None,
            restored_presentation: Vec::new(),
            reuse_city: false,
            updated_city_draws: Vec::new(),
            landlord_medallion_draws: 0..0,
            auction_requests: None,
            auction_audio_requests: None,
            transport_audio_requests: None,
            era_audio_requests: None,
            gameplay_sound_requests: None,
            comparison: None,
            city_people: None,
            runtime_locator: None,
            consumer_polls: None,
            city_ownership: None,
            city_rights: None,
            navigator_owners: Vec::new(),
            player_info: None,
            block_information: None,
            city_prestige: None,
            fresh_session: None,
            trees: None,
            people: None,
            vehicles: None,
            transport: None,
            scene: LoadedScene::Full(Box::new(scene)),
            detail_visibility: DetailVisibility::default(),
            status: None,
        })
    }
}

fn load_archive_index<'a>(
    slot: &'a mut Option<Arc<openmt2001::archive::ArchiveIndex>>,
    inputs: &SceneInputs,
) -> Result<&'a openmt2001::archive::ArchiveIndex, String> {
    if slot.is_none() {
        *slot = Some(inputs.archive_index()?);
    }
    Ok(slot.as_deref().unwrap())
}

fn launch_epoch_seed() -> Result<u32, String> {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|duration| duration.as_secs() as u32)
        .map_err(|_| "offline launch clock predates Unix epoch".into())
}

fn offline_launch_seed(
    explicit: Option<u32>,
    clock: impl FnOnce() -> Result<u32, String>,
) -> Result<u32, String> {
    if let Some(seed) = explicit {
        Ok(seed)
    } else {
        // Original 0x4b9fa0 uses epoch seconds for every offline fresh level.
        clock()
    }
}

#[cfg(test)]
mod seed_tests {
    use super::*;

    #[test]
    fn ordinary_level_launches_sample_clock_and_change_startup_streams() {
        let first = offline_launch_seed(None, || Ok(1543)).unwrap();
        let second = offline_launch_seed(None, || Ok(1549)).unwrap();
        assert_eq!((first, second), (1543, 1549));
        let first = openmt2001::startup_rng::Snapshot::from_seed(first);
        let second = openmt2001::startup_rng::Snapshot::from_seed(second);
        assert_ne!(first.states, second.states);
    }

    #[test]
    fn explicit_seed_repeats_without_sampling_the_clock() {
        for explicit in [0, 73] {
            let launch =
                || offline_launch_seed(Some(explicit), || panic!("clock sampled")).unwrap();
            let first = openmt2001::startup_rng::Snapshot::from_seed(launch());
            let second = openmt2001::startup_rng::Snapshot::from_seed(launch());
            assert_eq!(first.states, second.states);
        }
    }
}
