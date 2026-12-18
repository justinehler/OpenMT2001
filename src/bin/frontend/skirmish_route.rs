//! Private offline adapter. No campaign request or network command is produced.
use crate::{skirmish_roster as roster, skirmish_setup as setup};
use openmt2001::{
    level_catalog::{Catalog, Labels, Level},
    pe::PeImage,
    render::{PreparedScene, Renderer},
};
use std::{
    fs,
    path::{Path, PathBuf},
};
pub struct Request {
    pub catalog: Catalog,
    pub launch: crate::fresh_city::SkirmishLaunch,
    pub save_root: PathBuf,
}
pub struct Route {
    press: Option<PointerTarget>,
    keyboard: Option<PointerTarget>,
    setup_panel: setup::SetupPanel,
    roster_panel: roster::RosterPanel,
    setup: Option<setup::State>,
    setup_input: setup::Input,
    roster: Option<roster::State>,
    executable: Vec<u8>,
    scripts: PathBuf,
    /// Optional user data root; its read-only `maps/` subfolder is scanned for
    /// player-supplied `.lua` skirmish maps when present.
    user_data: Option<PathBuf>,
    strings: Vec<Vec<u8>>,
    map: Vec<u8>,
    profile: Vec<u8>,
    token: usize,
    save_root: PathBuf,
    metadata: [Vec<u8>; 2],
    pub request: Option<Request>,
    pub busy: bool,
    /// A plain-words notice over the setup screen, dismissed by the next
    /// click or key. Set when Start finds the chosen map gone from the game
    /// folder.
    pub notice: Option<String>,
    /// Notices about the player's files, for the window to show.
    pub(crate) user_notices: Vec<String>,
}
// Original language row0 maps code-page byte32 onward to glyph indices.
pub(super) fn encode(map: &[u8], bytes: &[u8]) -> Result<Vec<u8>, String> {
    openmt2001::prompt_format::map_text(bytes, map).ok_or("unmapped player byte".into())
}
pub(super) fn decode(map: &[u8], glyphs: &[u8]) -> Result<Vec<u8>, String> {
    glyphs
        .iter()
        .map(|b| {
            map.iter()
                .position(|v| v == b)
                .and_then(|i| u8::try_from(i + 32).ok())
                .ok_or("unmapped token glyph".into())
        })
        .collect()
}
pub(super) fn objective(exe: &[u8], scripts: &Path, level: &Level) -> Result<i32, String> {
    let directory = std::str::from_utf8(level.directory()).map_err(|e| e.to_string())?;
    if !directory.bytes().all(|b| b.is_ascii_alphanumeric()) {
        return Err("invalid catalog directory".into());
    }
    let path = crate::campaign_store::original_path(scripts, &format!("{directory}/hub.lua"))?
        .ok_or("selected original hub missing")?;
    Ok(
        openmt2001::level_script::objective_selection::evaluate_setup(
            &PeImage::parse(exe)?,
            level,
            &fs::read(path).map_err(|e| e.to_string())?,
        )?
        .kind,
    )
}
impl Route {
    pub fn observe_ui_tick(&mut self, counter: u32) {
        self.setup_panel.ui_tick = counter;
        self.roster_panel.ui_tick = counter;
    }

    pub(crate) fn apply_board(
        &mut self,
        board: &openmt2001::packed_language::PackedLanguage,
        strings: &[Vec<u8>],
    ) -> Result<(), String> {
        crate::board_selection::overlay(&mut self.strings, board)?;
        self.setup_panel.apply_board_language(strings)?;
        self.roster_panel.apply_board(board)
    }

    #[allow(dead_code)]
    pub fn new(
        index: &openmt2001::archive::ArchiveIndex,
        archive: &[u8],
        installer: &Path,
        scripts: &Path,
        strings: &[&[u8]],
        exe: &[u8],
    ) -> Result<Self, String> {
        let image = PeImage::parse(exe)?;
        Self::new_with_image(index, archive, installer, scripts, strings, exe, &image)
    }

    pub fn new_with_image(
        index: &openmt2001::archive::ArchiveIndex,
        archive: &[u8],
        installer: &Path,
        scripts: &Path,
        strings: &[&[u8]],
        exe: &[u8],
        image: &PeImage<'_>,
    ) -> Result<Self, String> {
        Ok(Self {
            press: None,
            keyboard: None,
            setup_panel: setup::SetupPanel::new_with_image(
                index, archive, installer, strings, image, 0xbb000a28,
            )?,
            roster_panel: roster::RosterPanel::new_with_image(
                index, archive, installer, strings, image, 0xbb000a28,
            )?,
            executable: exe.to_vec(),
            scripts: scripts.to_owned(),
            strings: strings.iter().map(|s| s.to_vec()).collect(),
            map: strings.first().ok_or("language mapping missing")?.to_vec(),
            setup: None,
            setup_input: setup::Input::default(),
            roster: None,
            profile: vec![],
            token: 0,
            save_root: PathBuf::new(),
            metadata: [vec![], vec![]],
            request: None,
            busy: false,
            notice: None,
            user_data: None,
            user_notices: Vec::new(),
        })
    }
    pub fn set_user_data(&mut self, root: PathBuf) {
        self.user_data = (!root.as_os_str().is_empty()).then_some(root);
    }

    fn custom_maps_dir(&self) -> Option<PathBuf> {
        self.user_data
            .as_deref()
            .map(openmt2001::skirmish_maps::custom_maps_dir)
    }

    pub fn open(
        &mut self,
        catalog: Catalog,
        name: &[u8],
        token: usize,
        save_root: PathBuf,
    ) -> Result<(), String> {
        let custom_dir = self.custom_maps_dir();
        let maps = offered_maps_with_custom(
            &self.scripts,
            openmt2001::executable::release::Release::identify(&self.executable),
            custom_dir.as_deref(),
        )?;
        // 4a3c10 fills from the profile session buffer, which 4a4630
        // updates on input commit/confirmation and 4c2250 persists.
        let session_name = if save_root.as_os_str().is_empty() {
            name.to_vec()
        } else {
            let (session_name, notice) = crate::profile_settings::load_session_name_or_keep(
                &crate::profile_settings::session_name_path(&save_root),
                name,
            );
            if let Some(text) = notice {
                self.user_notices.push(text);
            }
            session_name
        };
        let exe = &self.executable;
        let scripts = &self.scripts;
        let mut setup = setup::State::open(
            catalog,
            &session_name,
            None,
            self.setup_panel.options(),
            |l| objective(exe, scripts, l),
        )?;
        setup.offer_maps(&maps)?;
        self.setup_input.cancel();
        self.setup = Some(setup);
        self.profile = name.to_vec();
        self.token = token;
        self.save_root = save_root;
        self.roster = None;
        self.keyboard = None;
        self.press = None;
        Ok(())
    }
    pub fn advance_highlight(&mut self) {
        if self.roster.as_ref().is_some_and(|state| state.visible) {
            self.roster_panel.advance_highlight();
        }
    }
    pub fn visible(&self) -> bool {
        self.setup.as_ref().is_some_and(|s| s.visible)
            || self.roster.as_ref().is_some_and(|s| s.visible)
    }
    pub fn hit(&self, p: [f32; 2]) -> Option<usize> {
        if let Some(r) = self.roster.as_ref().filter(|r| r.visible) {
            return self.roster_panel.hit(r, p).ok().flatten();
        }
        // Setup hit/action is resolved directly from pointer on release.
        self.setup
            .as_ref()
            .filter(|s| s.visible)
            .and_then(|s| self.setup_panel.hit(s, p).ok().flatten())
            .map(setup_action_id)
    }
    fn target(&self, p: [f32; 2]) -> Option<PointerTarget> {
        if let Some(r) = self.roster.as_ref().filter(|r| r.visible) {
            let [l, t, right, bottom] = self.roster_panel.chat_bounds().ok()?;
            if p[0] >= l && p[0] <= right && p[1] >= t && p[1] <= bottom {
                return Some(PointerTarget::Chat);
            }
            if self.roster_panel.hit_name(r, p).ok()? {
                return Some(PointerTarget::Name);
            }
            return self.roster_panel.hit(r, p).ok()?.map(PointerTarget::Roster);
        }
        self.setup
            .as_ref()
            .filter(|s| s.visible)
            .and_then(|s| self.setup_panel.hit(s, p).ok().flatten())
            .map(PointerTarget::Setup)
    }
    /// Mode-3 children created by 4a24a0 and 49f5a0/49f730.
    pub(crate) fn click_captures(&self, p: [f32; 2]) -> bool {
        !matches!(
            self.target(p),
            Some(PointerTarget::Setup(setup::Action::Difficulty(_)))
        )
    }
    pub(crate) fn click_target(&self, p: [f32; 2]) -> Option<usize> {
        if self.busy || self.setup_input.captured_track() {
            return None;
        }
        match self.target(p)? {
            PointerTarget::Setup(a) => a.cue_id().map(|i| 100 + i),
            PointerTarget::Roster(i) => Some(32 + i),
            _ => None,
        }
    }
    pub fn cancel_input(&mut self) {
        self.press = None;
        self.setup_input.cancel();
    }
    fn sample_setup(&mut self, p: Option<[f32; 2]>, down: bool, service: bool) {
        if self.busy || self.roster.as_ref().is_some_and(|s| s.visible) {
            self.setup_input.cancel();
            return;
        }
        if let Some(state) = self.setup.as_mut().filter(|s| s.visible)
            && let Err(e) =
                self.setup_input
                    .sample(&self.setup_panel, state, p, down, service, &mut |l| {
                        objective(&self.executable, &self.scripts, l)
                    })
        {
            fail(e);
        }
    }
    pub fn service_held(&mut self) {
        self.sample_setup(self.setup_input.point, self.setup_input.down, true);
    }
    pub fn pointer(&mut self, p: [f32; 2]) {
        self.sample_setup(Some(p), self.setup_input.down, false);
    }
    pub fn mouse(&mut self, p: Option<[f32; 2]>, down: bool) {
        if self.busy {
            self.press = None;
            return;
        }
        let target = p.and_then(|p| self.target(p));
        self.sample_setup(p, down, false);
        if down {
            self.keyboard = target;
            self.press = target;
            if target == Some(PointerTarget::Name)
                && let Some(roster) = self.roster.as_mut()
            {
                roster.focus_name();
            }
            if target == Some(PointerTarget::Chat)
                && let Some(roster) = self.roster.as_mut()
            {
                roster.focus_chat();
            }
            if let Some(p) = p {
                self.pointer(p);
            }
        } else {
            let origin = self.press.take();
            if matching_release(origin, target)
                && !matches!(target, Some(PointerTarget::Setup(a)) if !a.release_button())
            {
                self.click(p);
            }
        }
    }
    pub fn click(&mut self, p: Option<[f32; 2]>) {
        if let Err(e) = self.click_inner(p) {
            fail(e);
        }
    }
    fn click_inner(&mut self, p: Option<[f32; 2]>) -> Result<(), String> {
        let target = p.and_then(|point| self.target(point));
        self.activate_target(target, p)
    }
    fn activate_target(
        &mut self,
        target: Option<PointerTarget>,
        p: Option<[f32; 2]>,
    ) -> Result<(), String> {
        if self.busy {
            return Ok(());
        }
        // The notice stands until the player answers it; that answer does
        // nothing else.
        if self.notice.take().is_some() {
            return Ok(());
        }
        if let Some(r) = self.roster.as_mut().filter(|r| r.visible) {
            if target == Some(PointerTarget::Chat) {
                r.focus_chat();
                return Ok(());
            }
            if target == Some(PointerTarget::Name) {
                r.focus_name();
                return Ok(());
            }
            if let Some(PointerTarget::Roster(id)) = target {
                //49edc0 changes the local roster token, not profile9206d4.
                // Keep the profile preference supplied on entry unchanged.
                let outcome = r.activate(id)?;
                match outcome {
                    roster::Outcome::Back(_) => {
                        // 4a1b40 presents setup through 4a3c10, rebuilding
                        // its rows, default map and Easy difficulty.
                        let catalog = self.setup.as_ref().ok_or("setup missing")?.catalog.clone();
                        let profile = self.profile.clone();
                        self.open(catalog, &profile, self.token, self.save_root.clone())?;
                    }
                    roster::Outcome::Start {
                        setup,
                        participants,
                    } => {
                        // The map list was read when the setup opened. A map
                        // removed since then would fail the city start,
                        // which cannot be retried: check it still launches
                        // before committing to a start.
                        let map =
                            String::from_utf8(setup.map.clone()).map_err(|e| e.to_string())?;
                        let release =
                            openmt2001::executable::release::Release::identify(&self.executable);
                        let custom_dir = self
                            .user_data
                            .as_deref()
                            .map(openmt2001::skirmish_maps::custom_maps_dir);
                        if let Err(detail) = map_still_launches_with_custom(
                            &self.scripts,
                            release,
                            custom_dir.as_deref(),
                            &map,
                        ) {
                            return self.refuse_missing_map(&map, &detail);
                        }
                        self.busy = true;
                        r.busy = true;
                        r.visible = true;
                        self.press = None;
                        r.visible = true;
                        let directory =
                            String::from_utf8(setup.directory).map_err(|e| e.to_string())?;
                        self.request = Some(Request {
                            catalog: self.setup.as_ref().ok_or("setup missing")?.catalog.clone(),
                            launch: crate::fresh_city::SkirmishLaunch {
                                level_id: setup.level_id,
                                directory,
                                map: String::from_utf8(setup.map).map_err(|e| e.to_string())?,
                                objective_kind: setup.objective_kind,
                                target: setup.objective_target,
                                difficulty: setup.difficulty as i32,
                                participants,
                            },
                            save_root: self.save_root.clone(),
                        });
                    }
                    _ => (),
                }
            }
            return Ok(());
        }
        if let Some(s) = self.setup.as_mut().filter(|s| s.visible)
            && let Some(PointerTarget::Setup(action)) = target
        {
            let exe = &self.executable;
            let scripts = &self.scripts;
            let outcome = match p {
                Some(point) => self
                    .setup_panel
                    .activate(s, action, point, &mut |l| objective(exe, scripts, l))?,
                None => self
                    .setup_panel
                    .keyboard_activate(s, action, &mut |l| objective(exe, scripts, l))?,
            };
            if let setup::Outcome::Roster(h) = outcome {
                if !self.save_root.as_os_str().is_empty() {
                    crate::profile_settings::save_session_name(
                        &crate::profile_settings::session_name_path(&self.save_root),
                        &h.session_name,
                    )?;
                }
                let level = s.catalog.selected_level().ok_or("selected level missing")?;
                self.metadata[0] = match level.labels() {
                    Labels::Localized { title, .. } => self
                        .strings
                        .get(title as usize)
                        .ok_or("title missing")?
                        .clone(),
                    Labels::Literal { title, .. } => encode(&self.map, &title)?,
                };
                self.metadata[1] = roster::difficulty_caption(
                    &self.strings,
                    h.difficulty,
                    h.objective_kind,
                    h.objective_target,
                )?;
                let roster =
                    self.roster_panel
                        .initial_roster(&self.profile, self.token, [0; 6], |g| {
                            decode(&self.map, g)
                        })?;
                self.roster = Some(roster::State::open(h, roster)?);
                s.visible = false;
                self.keyboard = None;
            }
        }
        Ok(())
    }
    pub fn is_editing(&self) -> bool {
        !self.busy
            && (self
                .roster
                .as_ref()
                .is_some_and(|r| r.visible && (r.name_focused || r.chat_focused))
                || (self.roster.as_ref().is_none_or(|r| !r.visible)
                    && self
                        .setup
                        .as_ref()
                        .is_some_and(|s| s.visible && s.name_focused)))
    }
    /// Return on a focused name field: the common editor commits it and
    /// clears its focus (443aa0).
    pub fn commit_text(&mut self) {
        if let Some(r) = self.roster.as_mut().filter(|r| r.visible) {
            if r.chat_focused {
                if let Err(error) = r.submit_chat() {
                    fail(error);
                }
            } else {
                r.name_focused = false;
            }
        } else if let Some(s) = self.setup.as_mut() {
            if s.visible
                && s.name_focused
                && !self.save_root.as_os_str().is_empty()
                && let Err(error) = crate::profile_settings::save_session_name(
                    &crate::profile_settings::session_name_path(&self.save_root),
                    s.session_name(),
                )
            {
                fail(error);
            }
            s.name_focused = false;
        }
    }
    pub fn text(&mut self, text: &str) {
        if self.busy {
            return;
        }
        let result = if let Some(r) = self.roster.as_mut().filter(|r| r.visible) {
            let chat = r.chat_focused;
            r.text(text, |candidate| {
                let encoded = encode(&self.map, candidate)?;
                if chat {
                    self.roster_panel.chat_text_width(&encoded)
                } else {
                    self.roster_panel.name_text_width(&encoded)
                }
            })
        } else {
            if let Some(s) = self.setup.as_mut() {
                s.text(text)
            }
            Ok(())
        };
        if let Err(e) = result {
            fail(e)
        }
    }
    pub fn erase(&mut self) {
        if self.busy {
            return;
        }
        if let Some(r) = self.roster.as_mut().filter(|r| r.visible) {
            if let Err(e) = r.backspace() {
                fail(e)
            }
        } else if let Some(s) = self.setup.as_mut() {
            s.backspace()
        }
    }
    /// Start found the chosen map unusable. Stay in the front end: go back
    /// to the setup screen with the map list read again from the folder as
    /// it is now (the missing map drops out and the choice falls back to the
    /// default) and say which map is gone.
    fn refuse_missing_map(&mut self, map: &str, detail: &str) -> Result<(), String> {
        eprintln!("Skirmish: map {map} cannot be launched: {detail}");
        let message = openmt2001::engine_wording::skirmish_map_gone_notice(map);
        let custom_dir = self.custom_maps_dir();
        match offered_maps_with_custom(
            &self.scripts,
            openmt2001::executable::release::Release::identify(&self.executable),
            custom_dir.as_deref(),
        ) {
            Ok(maps) => {
                if let Some(setup) = self.setup.as_mut() {
                    setup.offer_maps(&maps)?;
                    setup.visible = true;
                    self.roster = None;
                }
            }
            // The folder cannot be listed at all: keep the lobby up.
            Err(error) => {
                eprintln!("Skirmish: map list not refreshed: {error}");
                if let Some(roster) = self.roster.as_mut() {
                    roster.visible = true;
                }
            }
        }
        self.notice = Some(message);
        Ok(())
    }
    /// A failed start returns to the roster; a successful one hides it.
    pub fn back(&mut self) {
        if self.notice.take().is_some() {
            return;
        }
        if self.roster.as_ref().is_some_and(|r| r.visible) {
            if let Some(setup) = &self.setup {
                let catalog = setup.catalog.clone();
                let profile = self.profile.clone();
                if let Err(error) = self.open(catalog, &profile, self.token, self.save_root.clone())
                {
                    fail(error);
                }
            }
            return;
        }
        if let Some(setup) = self.setup.as_mut().filter(|s| s.visible) {
            setup.visible = false;
        }
    }
    pub fn finish(&mut self, error: Option<String>) {
        self.busy = false;
        self.press = None;
        if let Some(r) = self.roster.as_mut() {
            r.busy = false;
            r.visible = error.is_some();
        }
        if let Some(error) = error {
            fail(error);
        }
    }
    pub fn scroll(&mut self, p: Option<[f32; 2]>, delta: i32) {
        if self.busy {
            return;
        }
        if let (Some(s), Some(p)) = (self.setup.as_mut().filter(|s| s.visible), p)
            && let Err(e) = self.setup_panel.scroll(s, p, delta)
        {
            fail(e)
        }
    }
    pub fn draw(
        &self,
        renderer: &Renderer,
        p: Option<[f32; 2]>,
        pressed: bool,
        panel_alpha: u8,
    ) -> Result<PreparedScene, String> {
        if let Some(r) = self.roster.as_ref().filter(|r| r.visible) {
            return self.roster_panel.draw(
                r,
                renderer,
                match self.keyboard {
                    Some(PointerTarget::Roster(id)) => Some(id),
                    Some(_) => None,
                    None => p
                        .map(|p| self.roster_panel.hit(r, p))
                        .transpose()?
                        .flatten(),
                },
                pressed,
                [&self.metadata[0], &self.metadata[1]],
                |b| encode(&self.map, b),
                panel_alpha,
            );
        }
        self.setup_panel.draw(
            self.setup.as_ref().ok_or("setup missing")?,
            renderer,
            p,
            pressed,
            match self.keyboard {
                Some(PointerTarget::Setup(a)) => Some(a),
                _ => None,
            },
            panel_alpha,
        )
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn language_mapping_is_used_both_directions() {
        let map = [2, 0, 1];
        assert_eq!(encode(&map, b" !\"").unwrap(), [2, 0, 1]);
        assert_eq!(decode(&map, &[1, 2]).unwrap(), b"\" ");
        assert!(encode(&map, b"x").is_err());
    }
}
#[cfg(test)]
mod route_contract_tests {
    use super::*;
    #[test]
    fn offline_lobby_back_returns_to_setup_and_skirmish_can_reopen() {
        // A zeroed option table in a minimal PE; no original assets are needed.
        let mut exe = vec![0; 0x200 + 7 * 24];
        exe[..2].copy_from_slice(b"MZ");
        exe[0x3c..0x40].copy_from_slice(&0x40u32.to_le_bytes());
        exe[0x40..0x44].copy_from_slice(b"PE\0\0");
        exe[0x44..0x46].copy_from_slice(&0x14cu16.to_le_bytes());
        exe[0x46..0x48].copy_from_slice(&1u16.to_le_bytes());
        exe[0x54..0x56].copy_from_slice(&32u16.to_le_bytes());
        exe[0x58..0x5a].copy_from_slice(&0x10bu16.to_le_bytes());
        exe[0x74..0x78].copy_from_slice(&0x0040_0000u32.to_le_bytes());
        exe[0x88..0x8c].copy_from_slice(&(7u32 * 24).to_le_bytes());
        exe[0x8c..0x90].copy_from_slice(&0x200u32.to_le_bytes());
        let options =
            openmt2001::skirmish::Options::from_rules(vec![Default::default(); 7]).unwrap();
        let scratch_scripts = openmt2001::fixtures::ScratchDirectory::new("SKIRMISH_ROUTE");
        let scripts = scratch_scripts.0.clone();
        fs::create_dir_all(scripts.join("MAPS/Multiplayer")).unwrap();
        let mut route = Route {
            press: None,
            keyboard: None,
            setup_panel: setup::SetupPanel::inert(options),
            roster_panel: roster::RosterPanel::inert(vec![]),
            setup: None,
            setup_input: setup::Input::default(),
            roster: None,
            executable: exe,
            scripts: scripts.clone(),
            strings: vec![],
            map: vec![],
            profile: vec![],
            token: 0,
            save_root: PathBuf::new(),
            metadata: [vec![], vec![]],
            request: None,
            busy: false,
            notice: None,
            user_data: None,
            user_notices: Vec::new(),
        };
        route
            .open(Catalog::default(), b"Player", 0, PathBuf::new())
            .unwrap();
        route.setup.as_mut().unwrap().visible = false;
        let domain = openmt2001::skirmish::roster::Roster::new(
            b"Player",
            0,
            std::array::from_fn(|_| b"AI".to_vec()),
            [0; 6],
        )
        .unwrap();
        route.roster = Some(
            roster::State::open(
                setup::Handoff {
                    level_id: 300001,
                    directory: b"net1".to_vec(),
                    map: b"empty.lua".to_vec(),
                    objective_kind: 6,
                    objective_target: 3500.,
                    difficulty: 1,
                    session_name: b"Player".to_vec(),
                },
                domain,
            )
            .unwrap(),
        );
        assert!(route.visible());
        route.keyboard = Some(PointerTarget::Roster(24));
        route.activate_target(route.keyboard, None).unwrap();
        assert!(route.visible());
        assert!(route.setup.as_ref().unwrap().visible);
        assert!(route.roster.is_none());
        assert_eq!(route.keyboard, None);
        assert!(route.request.is_none());
        route
            .open(Catalog::default(), b"Player", 0, PathBuf::new())
            .unwrap();
        assert!(route.visible());
        assert!(route.setup.as_ref().unwrap().visible);
        assert!(route.roster.is_none());
        let (panel, state) = setup::held_fixture();
        route.setup_panel = panel;
        route.setup = Some(state);
        route.mouse(Some([320., 70.]), true);
        route.text("X");
        route.mouse(None, false);
        route.mouse(Some([348., 108.]), true);
        route.mouse(None, false);
        route.mouse(Some([350., 150.]), true);
        for _ in 0..11 {
            route.service_held();
        }
        route.mouse(None, false);
        let setup::Outcome::Roster(h) = route.setup.as_mut().unwrap().confirm() else {
            panic!("setup")
        };
        assert_eq!(
            (h.session_name, h.difficulty, h.objective_target),
            (b"PlayerX".to_vec(), 1, 1200.)
        );
        fs::remove_dir_all(scripts).unwrap();
    }

    #[test]
    fn roster_handoff_preserves_identity_and_back_then_compacts_explicit_ai() {
        let handoff = setup::Handoff {
            level_id: 300001,
            directory: b"net1".to_vec(),
            map: b"empty.lua".to_vec(),
            objective_kind: 6,
            objective_target: 3500.,
            difficulty: 1,
            session_name: b"Justin2".to_vec(),
        };
        let names = std::array::from_fn(|i| format!("token{i}").into_bytes());
        let domain =
            openmt2001::skirmish::roster::Roster::new(b"Justin2", 4, names, [0; 6]).unwrap();
        let mut state = roster::State::open(handoff.clone(), domain).unwrap();
        assert!(!state.enabled(25));
        state.activate(15).unwrap();
        assert!(state.enabled(25));
        state.activate(18).unwrap();
        assert!(state.roster.slots()[0].ready);
        assert!(state.enabled(25));
        let roster::Outcome::Back(back) = state.activate(24).unwrap() else {
            panic!("Back")
        };
        assert_eq!(back, handoff);
        state.visible = true;
        let roster::Outcome::Start {
            setup,
            participants,
        } = state.activate(25).unwrap()
        else {
            panic!("Start")
        };
        assert_eq!(setup, handoff);
        assert_eq!(participants.len(), 2);
        assert_eq!(participants[0].token, Some(4));
        assert_eq!(participants[1].kind, openmt2001::skirmish::roster::Kind::Ai);
        assert_ne!(participants[0].token, participants[1].token);
    }
}

fn setup_action_id(action: setup::Action) -> usize {
    match action {
        setup::Action::Ok => 100,
        setup::Action::Back => 101,
        setup::Action::Minus => 102,
        setup::Action::Plus => 103,
        setup::Action::Name => 104,
        setup::Action::Difficulty(d) => 110 + d as usize,
        setup::Action::Row(r) => 200 + r,
        setup::Action::MapRow(r) => 1000 + r,
        setup::Action::MapScroll { part } => 140 + part,
        setup::Action::Scroll { description, part } => 120 + usize::from(description) * 10 + part,
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum PointerTarget {
    Setup(setup::Action),
    Roster(usize),
    Name,
    Chat,
}
fn matching_release(origin: Option<PointerTarget>, target: Option<PointerTarget>) -> bool {
    origin.is_some() && origin == target
}
#[cfg(test)]
mod pointer_tests {
    use super::*;
    #[test]
    fn press_drag_release_preserves_actual_action() {
        let plus = Some(PointerTarget::Setup(setup::Action::Plus));
        let minus = Some(PointerTarget::Setup(setup::Action::Minus));
        assert!(!matching_release(plus, minus));
        assert!(!matching_release(None, plus));
        assert!(!matching_release(plus, None));
        assert!(matching_release(plus, plus));
        assert!(!matching_release(
            Some(PointerTarget::Setup(setup::Action::Row(0))),
            Some(PointerTarget::Setup(setup::Action::Row(1)))
        ));
        assert!(!matching_release(
            Some(PointerTarget::Roster(0)),
            Some(PointerTarget::Roster(1))
        ));
    }
}

/// Engine-side Skirmish and menu failures have no original text (tycoon.bin
/// has no row for them), so they are logged and not drawn, like the other
/// menu routes' failures.
/// The maps the Skirmish setup offers. A game version that never had the
/// multiplayer map folder is complete without it and raises no notice; only a
/// version that shipped it, or an unrecognised executable, does.
#[cfg(test)]
pub(crate) fn offered_maps(
    scripts: &Path,
    release: openmt2001::executable::release::Release,
) -> Result<crate::skirmish_maps::Catalog, String> {
    offered_maps_with_custom(scripts, release, None)
}
/// Built-in Skirmish maps plus any valid `.lua` maps in the optional
/// read-only `<user_data>/maps/` folder.
pub(crate) fn offered_maps_with_custom(
    scripts: &Path,
    release: openmt2001::executable::release::Release,
    custom_dir: Option<&Path>,
) -> Result<crate::skirmish_maps::Catalog, String> {
    crate::skirmish_maps::Catalog::discover_with_custom(scripts, release, custom_dir)
}
/// Whether `map` is still in the game folder's map picker and can be read
/// for launch, as the city start will need.
#[cfg(test)]
fn map_still_launches(
    scripts: &Path,
    release: openmt2001::executable::release::Release,
    map: &str,
) -> Result<(), String> {
    map_still_launches_with_custom(scripts, release, None, map)
}
fn map_still_launches_with_custom(
    scripts: &Path,
    release: openmt2001::executable::release::Release,
    custom_dir: Option<&Path>,
    map: &str,
) -> Result<(), String> {
    let maps = offered_maps_with_custom(scripts, release, custom_dir)?;
    maps.resolve_launch(scripts, map).map(|_| ())
}
pub fn fail(error: impl std::fmt::Display) {
    eprintln!("Skirmish: {error}");
}

#[cfg(test)]
mod maps_notice_tests {
    use super::*;
    use openmt2001::executable::{notice::Report, release::Release};
    /// Content without a `Maps/Multiplayer` folder, as 1.0, 1.2 and 1.3 ship.
    fn raised(release: Release, entry: impl Fn(&Path, Release)) -> bool {
        let scripts = tempfile::tempdir().unwrap();
        let report = Report::default();
        let _scope = report.enter();
        entry(scripts.path(), release);
        report
            .notices()
            .iter()
            .any(|n| n.feature == "Optional maps")
    }
    #[test]
    fn setup_refresh_and_start_check_raise_no_maps_notice_for_older_versions() {
        for (release, expected) in [
            (Release::V1_0, false),
            (Release::V1_2, false),
            (Release::V1_3, false),
            (Release::V1_4, true),
            (Release::Unrecognized, true),
        ] {
            let setup = raised(release, |s, r| drop(offered_maps(s, r)));
            let start = raised(release, |s, r| drop(map_still_launches(s, r, "empty.lua")));
            assert_eq!(setup, expected, "setup and refresh {release:?}");
            assert_eq!(start, expected, "start check {release:?}");
        }
    }
}

#[cfg(test)]
mod failure_tests {
    use super::*;
    // Inert rendering resources have no pointer hit regions, so the test
    // activates each control target directly, as a click on it would.
    fn fixture() -> Route {
        let exe = fs::read(openmt2001::fixtures::path("EXE")).unwrap();
        let image = PeImage::parse(&exe).unwrap();
        let scripts = openmt2001::fixtures::path("SCRIPTS");
        let catalog = crate::campaign_store::load_catalog(&image, &scripts).unwrap();
        let options = openmt2001::skirmish::Options::from_pe(&image).unwrap();
        let state = setup::State::open(
            catalog,
            b"Justin",
            Some(b"empty.lua".to_vec()),
            &options,
            |_| Ok(6),
        )
        .unwrap();
        let mut strings = vec![vec![]; 2300];
        strings[0] = (0..95).collect();
        Route {
            press: None,
            keyboard: None,
            setup_panel: setup::SetupPanel::inert(options),
            roster_panel: roster::RosterPanel::inert(vec![vec![255]; 1754]),
            setup: Some(state),
            setup_input: setup::Input::default(),
            roster: None,
            executable: exe,
            scripts,
            strings,
            map: (0..95).collect(),
            profile: b"Justin".to_vec(),
            token: 4,
            save_root: PathBuf::new(),
            metadata: [vec![], vec![]],
            request: None,
            busy: false,
            notice: None,
            user_data: None,
            user_notices: Vec::new(),
        }
    }
    #[test]
    fn offline_name_focuses_on_press_and_survives_release_elsewhere() {
        // Only name hit regions and font widths are needed; no original assets.
        let mut exe = vec![0u8; 0x200 + 7 * 24];
        exe[..2].copy_from_slice(b"MZ");
        exe[0x3c..0x40].copy_from_slice(&0x40u32.to_le_bytes());
        exe[0x40..0x44].copy_from_slice(b"PE\0\0");
        exe[0x44..0x46].copy_from_slice(&0x14cu16.to_le_bytes());
        exe[0x46..0x48].copy_from_slice(&1u16.to_le_bytes());
        exe[0x54..0x56].copy_from_slice(&32u16.to_le_bytes());
        exe[0x58..0x5a].copy_from_slice(&0x10bu16.to_le_bytes());
        exe[0x74..0x78].copy_from_slice(&0x0040_0000u32.to_le_bytes());
        exe[0x88..0x8c].copy_from_slice(&(7u32 * 24).to_le_bytes());
        exe[0x8c..0x90].copy_from_slice(&0x200u32.to_le_bytes());
        let options =
            openmt2001::skirmish::Options::from_rules(vec![Default::default(); 7]).unwrap();
        let mut panel = roster::RosterPanel::inert(vec![]);
        panel.test_name_fields();
        let state = roster::State::open(
            setup::Handoff {
                level_id: 300001,
                directory: b"net1".to_vec(),
                map: b"empty.lua".to_vec(),
                objective_kind: 6,
                objective_target: 1.,
                difficulty: 0,
                session_name: b"Game".to_vec(),
            },
            openmt2001::skirmish::roster::Roster::new(
                b"Local",
                0,
                std::array::from_fn(|i| vec![b'A' + i as u8]),
                [0; 6],
            )
            .unwrap(),
        )
        .unwrap();
        let mut route = Route {
            press: None,
            keyboard: None,
            setup_panel: setup::SetupPanel::inert(options),
            roster_panel: panel,
            setup: None,
            setup_input: setup::Input::default(),
            roster: Some(state),
            executable: exe,
            scripts: PathBuf::new(),
            strings: vec![],
            map: (0..95).collect(),
            profile: b"Local".to_vec(),
            token: 0,
            save_root: PathBuf::new(),
            metadata: [vec![], vec![]],
            request: None,
            busy: false,
            notice: None,
            user_data: None,
            user_notices: Vec::new(),
        };
        route.mouse(Some([150., 110.]), true);
        assert!(route.is_editing());
        route.text("x東京\n");
        route.erase();
        route.text("!");
        assert_eq!(
            route.roster.as_ref().unwrap().roster.slots()[0].name,
            b"Local!"
        );
        route.mouse(None, false);
        assert!(route.is_editing());
        route.commit_text();
        assert!(!route.is_editing());
    }
    fn try_click(route: &mut Route, target: PointerTarget) -> Result<(), String> {
        route.keyboard = Some(target);
        route.activate_target(Some(target), None)
    }
    fn click(route: &mut Route, target: PointerTarget) {
        if let Err(error) = try_click(route, target) {
            fail(error);
        }
    }
    #[test]
    #[ignore = "original PE/catalog fixture; root integration required"]
    fn names_space_and_failed_handoff_preserve_retry_choice() {
        let mut route = fixture();
        click(&mut route, PointerTarget::Setup(setup::Action::Name));
        assert!(route.is_editing());
        route.text(" Smith");
        route.commit_text();
        assert!(!route.is_editing(), "Return commits and drops focus");
        click(
            &mut route,
            PointerTarget::Setup(setup::Action::Difficulty(2)),
        );
        click(&mut route, PointerTarget::Setup(setup::Action::Plus));
        let setup::Outcome::Roster(before) = route.setup.as_mut().unwrap().confirm() else {
            panic!("handoff");
        };
        assert_eq!(before.session_name, b"Justin Smith");
        assert_eq!(before.difficulty, 2);
        let ok = PointerTarget::Setup(setup::Action::Ok);
        // unmappable token glyph255 in real initial_roster
        assert_eq!(
            try_click(&mut route, ok).unwrap_err(),
            "unmapped token glyph"
        );
        assert!(route.visible());
        assert!(route.roster.is_none());
        let setup::Outcome::Roster(after) = route.setup.as_mut().unwrap().confirm() else {
            panic!("retry");
        };
        assert_eq!(before, after); // level, difficulty, target, map and name
        // Repair only the injected faulty resource and retry OK.
        route.roster_panel = roster::RosterPanel::inert(vec![vec![1]; 1754]);
        try_click(&mut route, ok).unwrap();
        assert!(!route.setup.as_ref().unwrap().visible);
        assert!(route.roster.as_ref().unwrap().visible);
        click(&mut route, PointerTarget::Name);
        assert!(route.is_editing());
        route.text(" Smith");
        assert_eq!(
            route.roster.as_ref().unwrap().roster.slots()[0].name,
            b"Justin Smith"
        );
        click(&mut route, PointerTarget::Roster(0)); // human left selector
        assert_ne!(
            route.roster.as_ref().unwrap().roster.slots()[0].token,
            Some(4)
        );
        route.busy = true;
        route.roster.as_mut().unwrap().busy = true;
        route.finish(Some("injected spawn failure".into()));
        assert!(!route.busy);
        assert!(route.roster.as_ref().unwrap().visible);
        assert!(!route.roster.as_ref().unwrap().busy);
        assert!(route.roster.as_ref().unwrap().enabled(24));
    }
}

#[cfg(test)]
mod map_action_routing_tests {
    use super::*;
    #[test]
    fn map_actions_keep_row_identity_and_scroll_domain_distinct() {
        let mut ids = std::collections::BTreeSet::new();
        for a in [
            setup::Action::Ok,
            setup::Action::Back,
            setup::Action::Minus,
            setup::Action::Plus,
            setup::Action::Name,
        ] {
            assert!(ids.insert(setup_action_id(a)));
        }
        for d in 0..3 {
            assert!(ids.insert(setup_action_id(setup::Action::Difficulty(d))));
        }
        for part in 0..3 {
            for description in [false, true] {
                assert!(ids.insert(setup_action_id(setup::Action::Scroll { description, part })));
            }
            assert!(ids.insert(setup_action_id(setup::Action::MapScroll { part })));
        }
        // Original map enumeration retains at most256 rows; this ID namespace
        // is distinct from the supplied seven condition rows and generic actions.
        for row in 0..256 {
            assert!(ids.insert(setup_action_id(setup::Action::MapRow(row))));
        }
        for row in 0..7 {
            assert!(ids.insert(setup_action_id(setup::Action::Row(row))));
        }
        assert!(!matching_release(
            Some(PointerTarget::Setup(setup::Action::MapRow(0))),
            Some(PointerTarget::Setup(setup::Action::MapRow(1)))
        ));
        assert!(!matching_release(
            Some(PointerTarget::Setup(setup::Action::MapScroll { part: 2 })),
            Some(PointerTarget::Setup(setup::Action::Scroll {
                description: false,
                part: 2
            }))
        ));
    }
}

#[cfg(test)]
impl Route {
    pub(super) fn routing_test_fixture() -> Self {
        let (setup_panel, _state) = setup::held_fixture();
        Self {
            press: None,
            keyboard: None,
            setup_panel,
            roster_panel: roster::RosterPanel::inert(vec![]),
            setup: None,
            setup_input: Default::default(),
            roster: None,
            executable: vec![],
            scripts: PathBuf::new(),
            strings: vec![],
            map: vec![],
            profile: b"Trial".to_vec(),
            token: 0,
            save_root: PathBuf::new(),
            metadata: Default::default(),
            request: None,
            busy: false,
            notice: None,
            user_data: None,
            user_notices: Vec::new(),
        }
    }
}

#[cfg(test)]
mod held_routing_tests {
    use super::*;
    use crate::menu::{
        Menu,
        held_routing_tests::{center, sequence, silent},
    };

    #[test]
    fn button_origin_hold_cannot_edit_setup_controls() {
        let scratch = tempfile::tempdir().unwrap();
        let mut menu = Menu::routing_test_fixture(scratch.path());
        let (panel, state) = setup::held_fixture();
        menu.skirmish.setup_panel = panel;
        menu.skirmish.setup = Some(state);
        for button in [[525., 415.], [585., 415.]] {
            let setup::Outcome::Roster(before) = menu.skirmish.setup.as_mut().unwrap().confirm()
            else {
                panic!("setup")
            };
            menu.pointer(button);
            menu.mouse_button(true);
            for point in [[350., 150.], [348., 108.], [30., 98.]] {
                menu.pointer(point);
                for _ in 0..16 {
                    menu.desktop_ui_event1(Default::default(), true);
                }
            }
            menu.mouse_button(false);
            assert_eq!(
                menu.skirmish.setup.as_mut().unwrap().confirm(),
                setup::Outcome::Roster(before)
            );
        }
        menu.pointer([350., 150.]);
        menu.mouse_button(true);
        menu.mouse_button(false);
        let setup::Outcome::Roster(after) = menu.skirmish.setup.as_mut().unwrap().confirm() else {
            panic!("setup")
        };
        assert_eq!(after.objective_target, 1100.);
    }

    #[test]
    fn setup_tracks_capture_on_the_first_held_tick_and_ignore_release_position() {
        let scratch = tempfile::tempdir().unwrap();
        let mut menu = Menu::routing_test_fixture(scratch.path());
        let (panel, state) = setup::held_fixture();
        menu.skirmish.setup_panel = panel;
        menu.skirmish.setup = Some(state);
        let positions = |menu: &Menu| {
            menu.skirmish
                .setup
                .as_ref()
                .unwrap()
                .held_scroll_test_positions()
        };
        let tick = |menu: &mut Menu| menu.desktop_ui_event1(Default::default(), true);
        let points = menu.skirmish.setup_panel.held_track_test_points();
        for (bar, point) in points.into_iter().enumerate() {
            let before = positions(&menu);
            menu.pointer(point);
            menu.mouse_button(true);
            assert_eq!(positions(&menu), before, "press does not capture track");
            menu.pointer([-20.; 2]);
            tick(&mut menu);
            assert_eq!(
                positions(&menu),
                before,
                "track was not captured before leaving"
            );
            menu.mouse_button(false);
            menu.pointer(point);
            menu.mouse_button(true);
            tick(&mut menu);
            assert!(positions(&menu)[bar] > 0, "held tick samples track {bar}");
            menu.pointer([700., 700.]);
            tick(&mut menu);
            let bottom = positions(&menu);
            menu.pointer([700., -100.]);
            menu.mouse_button(false);
            tick(&mut menu);
            assert_eq!(positions(&menu), bottom, "release adds no sample");
        }
    }

    #[test]
    fn setup_modifier_capture_keeps_direction_outside_and_across_other_controls() {
        let scratch = tempfile::tempdir().unwrap();
        let mut menu = Menu::routing_test_fixture(scratch.path());
        let (panel, state) = setup::held_fixture();
        menu.skirmish.setup_panel = panel;
        menu.skirmish.setup = Some(state);
        let value = |menu: &mut Menu| {
            let setup::Outcome::Roster(h) = menu.skirmish.setup.as_mut().unwrap().confirm() else {
                panic!("invented setup")
            };
            h.objective_target
        };
        let tick = |menu: &mut Menu| menu.desktop_ui_event1(Default::default(), true);
        menu.pointer([350., 150.]);
        menu.mouse_button(true);
        assert_eq!(value(&mut menu), 1100.);
        menu.pointer([-20.; 2]);
        for _ in 0..openmt2001::gameplay_values::panels::BUTTON_REPEAT_PAUSE_TICKS {
            tick(&mut menu);
        }
        assert_eq!(value(&mut menu), 1100.);
        tick(&mut menu);
        assert_eq!(value(&mut menu), 1200., "captured modifier repeats outside");
        menu.pointer([310., 150.]);
        tick(&mut menu);
        assert_eq!(
            value(&mut menu),
            1300.,
            "opposite modifier cannot replace capture"
        );
        menu.pointer([585., 415.]);
        tick(&mut menu);
        assert_eq!(value(&mut menu), 1400.);
        menu.mouse_button(false);
        tick(&mut menu);
        assert_eq!(value(&mut menu), 1400.);
        assert!(
            menu.skirmish.setup.as_ref().unwrap().visible,
            "release over Back does not activate it"
        );
        menu.pointer([310., 150.]);
        menu.mouse_button(true);
        assert_eq!(value(&mut menu), 1300.);
        menu.mouse_button(false);
    }

    #[test]
    fn mode3_host_and_offline_lobby_menu_route_cues_without_held_actions() {
        let scratch = tempfile::tempdir().unwrap();
        let mut menu = Menu::routing_test_fixture(scratch.path());
        let (panel, state) = setup::held_fixture();
        menu.skirmish.setup_panel = panel;
        menu.skirmish.setup = Some(state);
        let ok = [525., 415.];
        let back = [585., 415.];
        for (point, across) in [(ok, back), (back, ok)] {
            sequence(&mut menu, point, across);
            assert!(menu.skirmish.setup.as_ref().unwrap().visible);
            assert!(menu.skirmish.roster.is_none());
            assert!(menu.skirmish.request.is_none());
        }
        silent(&mut menu, [320., 70.]); // session name
        menu.skirmish.busy = true;
        silent(&mut menu, ok);
        menu.skirmish.busy = false;
        menu.skirmish
            .setup
            .as_mut()
            .unwrap()
            .set_maps(vec![], None)
            .unwrap();
        silent(&mut menu, ok); // no map: disabled OK

        let domain = openmt2001::skirmish::roster::Roster::new(
            b"Trial",
            0,
            std::array::from_fn(|i| vec![b'A' + i as u8]),
            [0; 6],
        )
        .unwrap();
        let handoff = setup::Handoff {
            level_id: 700001,
            directory: b"trial".to_vec(),
            map: b"trial.lua".to_vec(),
            objective_kind: 6,
            objective_target: 1.,
            difficulty: 0,
            session_name: b"Trial".to_vec(),
        };
        let state = roster::State::open(handoff, domain).unwrap();
        menu.skirmish.roster_panel.test_lobby_controls();
        menu.skirmish.roster = Some(state);
        let start = center(menu.skirmish.roster_panel.action_bounds(25).unwrap());
        silent(&mut menu, start); // a single player cannot start
        for id in [2, 3, 12, 19, 20, 21, 22, 23] {
            let point = center(menu.skirmish.roster_panel.action_bounds(id).unwrap());
            silent(&mut menu, point);
        }
        for row in 1..6 {
            menu.skirmish
                .roster
                .as_mut()
                .unwrap()
                .roster
                .toggle_ai(row)
                .unwrap();
        }
        let before = menu
            .skirmish
            .roster
            .as_ref()
            .unwrap()
            .roster
            .slots()
            .clone();
        for id in (0..12).chain(13..19).chain([24, 25]) {
            let point = center(menu.skirmish.roster_panel.action_bounds(id).unwrap());
            let across = center(
                menu.skirmish
                    .roster_panel
                    .action_bounds(if id == 24 { 25 } else { 24 })
                    .unwrap(),
            );
            sequence(&mut menu, point, across);
            assert_eq!(
                menu.skirmish.roster.as_ref().unwrap().roster.slots(),
                &before
            );
            assert!(menu.skirmish.roster.as_ref().unwrap().visible);
            assert!(menu.skirmish.request.is_none());
        }
        silent(&mut menu, [150., 110.]); // editable local name
        menu.pointer(center(menu.skirmish.roster_panel.action_bounds(0).unwrap()));
        menu.mouse_button(true);
        assert!(menu.light_click_on_held_entry());
        assert_eq!(
            menu.skirmish.roster.as_ref().unwrap().roster.slots(),
            &before
        );
        menu.mouse_button(false);
        assert!(!menu.light_click_on_held_entry());
        assert_ne!(
            menu.skirmish.roster.as_ref().unwrap().roster.slots()[0].token,
            before[0].token
        );
    }
}

#[cfg(test)]
mod reopen_tests {
    use super::*;

    fn fixture(root: &Path) -> (Route, Catalog) {
        // A minimal, invented PE container; all game parameters come from
        // engine defaults. No executable instructions or original assets.
        let mut exe = vec![0; 0x200 + 168];
        exe[..2].copy_from_slice(b"MZ");
        exe[0x3c..0x40].copy_from_slice(&0x40u32.to_le_bytes());
        exe[0x40..0x44].copy_from_slice(b"PE\0\0");
        exe[0x44..0x46].copy_from_slice(&0x14cu16.to_le_bytes());
        exe[0x46..0x48].copy_from_slice(&1u16.to_le_bytes());
        exe[0x54..0x56].copy_from_slice(&32u16.to_le_bytes());
        exe[0x58..0x5a].copy_from_slice(&0x10bu16.to_le_bytes());
        exe[0x74..0x78].copy_from_slice(&0x0040_0000u32.to_le_bytes());
        exe[0x88..0x8c].copy_from_slice(&168u32.to_le_bytes());
        exe[0x8c..0x90].copy_from_slice(&0x200u32.to_le_bytes());
        let scripts = root.join("scripts");
        let mut catalog = Catalog::default();
        for (id, directory) in [(300021, "grove1"), (300022, "grove2")] {
            catalog
                .register(
                    openmt2001::level_catalog::Registration {
                        id,
                        directory: directory.as_bytes().to_vec(),
                        labels: Labels::Literal {
                            title: b"Invented grove".to_vec(),
                            description: b"Invented setup test".to_vec(),
                        },
                        checksum: 0,
                    },
                    false,
                    true,
                )
                .unwrap();
            fs::create_dir_all(scripts.join(directory)).unwrap();
            fs::write(scripts.join(directory).join("hub.lua"), b"").unwrap();
        }
        fs::create_dir_all(scripts.join("Maps/Multiplayer")).unwrap();
        for map in ["empty.lua", "grove.lua"] {
            fs::write(
                scripts.join("Maps/Multiplayer").join(map),
                b"-- invented map",
            )
            .unwrap();
            fs::write(scripts.join("Maps").join(map), b"-- invented map").unwrap();
        }
        let (setup_panel, _) = setup::held_fixture();
        let mut strings = vec![vec![]; 2300];
        strings[0] = (0..95).collect();
        for id in [1654, 1655, 1658] {
            strings[id] = crate::load::ascii("Count %d");
        }
        strings[2243] = crate::load::ascii("$");
        let mut roster_panel = roster::RosterPanel::inert(strings.clone());
        roster_panel.test_lobby_controls();
        (
            Route {
                press: None,
                keyboard: None,
                setup_panel,
                roster_panel,
                setup: None,
                setup_input: setup::Input::default(),
                roster: None,
                executable: exe,
                scripts,
                strings,
                map: (0..95).collect(),
                profile: vec![],
                token: 0,
                save_root: PathBuf::new(),
                metadata: [vec![], vec![]],
                request: None,
                busy: false,
                notice: None,
                user_data: None,
                user_notices: Vec::new(),
            },
            catalog,
        )
    }

    fn click(route: &mut Route, p: [f32; 2]) {
        route.mouse(Some(p), true);
        route.mouse(Some(p), false);
    }

    fn handoff(route: &mut Route) -> setup::Handoff {
        let setup::Outcome::Roster(handoff) = route.setup.as_mut().unwrap().confirm() else {
            panic!("expected valid setup");
        };
        handoff
    }

    fn rename(route: &mut Route, name: &str) {
        click(route, [320., 70.]);
        for _ in 0..32 {
            route.erase();
        }
        route.text(name);
    }

    #[test]
    fn session_name_survives_commit_reopen_and_new_route_per_profile() {
        let scratch = openmt2001::fixtures::ScratchDirectory::new("SESSION_REOPEN");
        let (mut route, catalog) = fixture(&scratch.0);
        let saved = scratch.0.join("profiles/cedar");
        route
            .open(catalog.clone(), b"Cedar", 2, saved.clone())
            .unwrap();
        rename(&mut route, "Table night");
        route.commit_text();
        assert!(!route.is_editing());
        route
            .open(catalog.clone(), b"Cedar", 2, saved.clone())
            .unwrap();
        assert_eq!(handoff(&mut route).session_name, b"Table night");
        rename(&mut route, "Sunday table");
        click(&mut route, [525., 415.]); // confirm without Enter
        assert!(route.roster.as_ref().is_some_and(|s| s.visible));
        let (mut relaunched, _) = fixture(&scratch.0);
        relaunched
            .open(catalog.clone(), b"Cedar", 2, saved)
            .unwrap();
        assert_eq!(handoff(&mut relaunched).session_name, b"Sunday table");
        relaunched
            .open(catalog, b"Birch", 0, scratch.0.join("profiles/birch"))
            .unwrap();
        assert_eq!(handoff(&mut relaunched).session_name, b"Birch");
    }

    #[test]
    fn lobby_back_reopens_setup_with_default_scenario_map_and_difficulty() {
        let scratch = openmt2001::fixtures::ScratchDirectory::new("LOBBY_REOPEN");
        let (mut route, catalog) = fixture(&scratch.0);
        route
            .open(catalog, b"Cedar", 2, scratch.0.join("profiles/cedar"))
            .unwrap();
        rename(&mut route, "Table night");
        for point in [[80., 95.], [80., 333.]] {
            route.mouse(Some(point), true);
            route.service_held();
            route.mouse(Some(point), false);
        }
        click(&mut route, [388., 108.]);
        let selected = handoff(&mut route);
        assert_eq!(selected.level_id, 300022);
        assert_eq!(selected.map, b"grove.lua");
        assert_eq!(selected.difficulty, 2);
        click(&mut route, [525., 415.]);
        assert!(route.roster.as_ref().is_some_and(|s| s.visible));
        click(&mut route, [240., 415.]); // lobby Back through its real hit region
        assert!(route.visible());
        let reopened = handoff(&mut route);
        assert_eq!(reopened.difficulty, 0);
        assert_eq!(reopened.level_id, 300021);
        assert_eq!(
            reopened.map,
            openmt2001::skirmish_maps::NO_OVERLAY.as_bytes()
        );
        assert_eq!(reopened.session_name, b"Table night");
        assert_eq!(route.token, 2);
        assert_eq!(route.profile, b"Cedar");
        assert!(route.request.is_none());
    }
}

#[cfg(test)]
#[path = "skirmish_offline_chat_tests.rs"]
mod offline_chat_tests;

#[cfg(test)]
mod missing_map_tests {
    use super::*;

    /// A scripts folder with two invented maps; each is in the picker and in
    /// `MAPS`, as a map pair is.
    fn scripts_with_maps() -> tempfile::TempDir {
        let scripts = tempfile::tempdir().unwrap();
        let maps = scripts.path().join("MAPS");
        let picker = maps.join("Multiplayer");
        fs::create_dir_all(&picker).unwrap();
        for name in ["gone.lua", "kept.lua"] {
            for folder in [&maps, &picker] {
                fs::write(folder.join(name), b"-- invented map\n").unwrap();
            }
        }
        scripts
    }

    /// The route on its lobby screen, ready to Start with `map`, the setup
    /// screen behind it listing the folder as it is now.
    fn route_ready_to_start(scripts: &Path, map: &str) -> Route {
        let mut exe = vec![0u8; 0x200 + 7 * 24];
        exe[..2].copy_from_slice(b"MZ");
        let (panel, mut setup_state) = setup::held_fixture();
        let maps = crate::skirmish_maps::Catalog::discover_for(
            scripts,
            openmt2001::executable::release::Release::Unrecognized,
        )
        .unwrap();
        setup_state.offer_maps(&maps).unwrap();
        setup_state.set_map(Some(map.as_bytes().to_vec()));
        setup_state.visible = false;
        let mut lobby = roster::State::open(
            setup::Handoff {
                level_id: 300001,
                directory: b"net1".to_vec(),
                map: map.as_bytes().to_vec(),
                objective_kind: 6,
                objective_target: 1.,
                difficulty: 0,
                session_name: b"Game".to_vec(),
            },
            openmt2001::skirmish::roster::Roster::new(
                b"Local",
                0,
                std::array::from_fn(|i| vec![b'A' + i as u8]),
                [0; 6],
            )
            .unwrap(),
        )
        .unwrap();
        lobby.activate(13).unwrap(); // a computer player, so Start is enabled
        assert!(lobby.enabled(25));
        Route {
            press: None,
            keyboard: None,
            setup_panel: panel,
            roster_panel: roster::RosterPanel::inert(vec![]),
            setup: Some(setup_state),
            setup_input: setup::Input::default(),
            roster: Some(lobby),
            executable: exe,
            scripts: scripts.to_path_buf(),
            strings: vec![],
            map: (0..95).collect(),
            profile: b"Local".to_vec(),
            token: 0,
            save_root: PathBuf::new(),
            metadata: [vec![], vec![]],
            request: None,
            busy: false,
            notice: None,
            user_data: None,
            user_notices: Vec::new(),
        }
    }
    const START: PointerTarget = PointerTarget::Roster(25);

    #[test]
    fn start_with_a_map_still_in_the_folder_launches() {
        let scripts = scripts_with_maps();
        let mut route = route_ready_to_start(scripts.path(), "gone.lua");
        route.activate_target(Some(START), None).unwrap();
        let request = route.request.as_ref().expect("a start request");
        assert_eq!(request.launch.map, "gone.lua");
        assert!(route.busy && route.notice.is_none());
    }

    #[test]
    fn start_with_a_map_removed_since_setup_stays_in_the_front_end() {
        let scripts = scripts_with_maps();
        let mut route = route_ready_to_start(scripts.path(), "gone.lua");
        // The list was built; now the file goes from the game folder.
        for folder in [
            scripts.path().join("MAPS"),
            scripts.path().join("MAPS/Multiplayer"),
        ] {
            fs::remove_file(folder.join("gone.lua")).unwrap();
        }
        route.activate_target(Some(START), None).unwrap();
        // No city start was committed to, and the player is told which map.
        assert!(route.request.is_none() && !route.busy);
        let notice = route.notice.clone().expect("a notice");
        assert!(notice.contains("gone.lua"), "{notice}");
        assert!(notice.contains("no longer in the game folder"), "{notice}");
        // Back on the setup screen, whose list was read again: the choice has
        // fallen back to the map that is left.
        assert!(route.roster.is_none());
        let state = route.setup.as_mut().filter(|s| s.visible).expect("setup");
        let setup::Outcome::Roster(handoff) = state.confirm() else {
            panic!("setup confirms with the remaining map");
        };
        assert_eq!(handoff.map, b"kept.lua");
        // The next click only answers the notice.
        route.activate_target(Some(START), None).unwrap();
        assert!(route.notice.is_none() && route.request.is_none());
    }

    #[test]
    fn start_with_the_whole_map_folder_gone_returns_to_setup_without_a_picker() {
        let scripts = scripts_with_maps();
        let mut route = route_ready_to_start(scripts.path(), "kept.lua");
        fs::remove_dir_all(scripts.path().join("MAPS")).unwrap();
        route.activate_target(Some(START), None).unwrap();
        assert!(route.request.is_none() && !route.busy);
        assert!(
            route
                .notice
                .as_deref()
                .is_some_and(|n| n.contains("kept.lua"))
        );
        // Content without a map picker, as older versions are, offers no map.
        assert!(route.roster.is_none() && route.setup.as_ref().is_some_and(|s| s.visible));
    }

    #[test]
    fn start_when_the_map_folder_cannot_be_listed_keeps_the_lobby_and_says_so() {
        let scripts = scripts_with_maps();
        let mut route = route_ready_to_start(scripts.path(), "kept.lua");
        // `MAPS` is now something that is not a folder.
        fs::remove_dir_all(scripts.path().join("MAPS")).unwrap();
        fs::write(scripts.path().join("MAPS"), b"not a folder").unwrap();
        route.activate_target(Some(START), None).unwrap();
        assert!(route.request.is_none() && !route.busy);
        assert!(
            route
                .notice
                .as_deref()
                .is_some_and(|n| n.contains("kept.lua"))
        );
        assert!(route.roster.as_ref().is_some_and(|r| r.visible));
    }

    #[test]
    fn custom_user_map_can_be_offered_launched_and_refused_if_deleted() {
        let scripts = scripts_with_maps();
        let user_data = tempfile::tempdir().unwrap();
        let custom = openmt2001::skirmish_maps::custom_maps_dir(user_data.path());
        fs::create_dir(&custom).unwrap();
        fs::write(custom.join("my_island.lua"), b"-- custom island\n").unwrap();

        let catalog = offered_maps_with_custom(
            scripts.path(),
            openmt2001::executable::release::Release::V1_4,
            Some(custom.as_path()),
        )
        .unwrap();
        assert!(catalog.is_custom("my_island.lua"));
        assert!(
            map_still_launches_with_custom(
                scripts.path(),
                openmt2001::executable::release::Release::V1_4,
                Some(custom.as_path()),
                "my_island.lua",
            )
            .is_ok()
        );

        // Launch through Route with user_data configured succeeds while present.
        let mut route = route_ready_to_start(scripts.path(), "my_island.lua");
        route.set_user_data(user_data.path().to_path_buf());
        route.activate_target(Some(START), None).unwrap();
        assert_eq!(route.request.as_ref().unwrap().launch.map, "my_island.lua");
        assert!(route.busy && route.notice.is_none());

        // Deleting the custom map before Start cleanly refuses and refreshes setup.
        fs::remove_file(custom.join("my_island.lua")).unwrap();
        let mut route = route_ready_to_start(scripts.path(), "my_island.lua");
        route.set_user_data(user_data.path().to_path_buf());
        route.activate_target(Some(START), None).unwrap();
        assert!(route.request.is_none() && !route.busy);
        assert!(
            route
                .notice
                .as_deref()
                .is_some_and(|n| n.contains("my_island.lua"))
        );
    }
}
