use crate::ui::{self, Surface};
use openmt2001::content_path::ContentPath as _;
pub use openmt2001::prompt_queue::*;
use openmt2001::{
    archive::ArchiveIndex,
    game_data::notices::{MULTIPLAYER_WARNINGS, MultiplayerWarnings},
    render::{PreparedScene, Renderer},
    texture::TextureSet,
};
use std::{fs, path::Path};

fn card_body(request: &Request, strings: &[Vec<u8>]) -> Result<Vec<Vec<u8>>, String> {
    let card = request.card.ok_or("missing card presentation")?;
    let end = card
        .actor
        .iter()
        .position(|b| *b == 0)
        .unwrap_or(card.actor.len());
    // 41bdf0 passes the code-page name to 441150 -> 4e7fe0 -> 4e7690.
    let name = openmt2001::prompt_format::map_text_lossy(
        &card.actor[..end],
        strings.first().ok_or("card language map missing")?,
    );
    let Some(template) = strings.get(request.body as usize) else {
        openmt2001::content_notice::once(
            openmt2001::content_notice::Feature::Labels,
            "An event-card label is unavailable in the supplied language bank; leaving its text empty.",
        );
        return Ok(Vec::new());
    };
    // 41c906/41c947 use 441150 -> 4e8410 -> 4e7fe0, just as 41b800 does.
    // This also expands block references inside the card name in the notice.
    let mut body = vec![
        openmt2001::prompt_format::resource(
            template,
            strings,
            &[openmt2001::prompt_format::Argument::Glyphs(&name)],
        )
        .glyphs,
    ];
    if let Some(bits) = card.amount {
        let amount = f32::from_bits(bits);
        if !amount.is_finite() {
            return Err("non-finite card notification amount".into());
        }
        //43a950 formats the stored absolute float with two decimal places.
        //4c1496 obtains currency placement/symbol from these language entries.
        let value: Vec<_> = ui::decimal2(amount)?.bytes().map(|b| b - 32).collect();
        let symbol = strings.get(2243).ok_or("card currency symbol missing")?;
        let left = strings.get(2244).and_then(|s| s.first()) == Some(&0x4c);
        let currency = if left {
            [symbol.as_slice(), value.as_slice()].concat()
        } else {
            [value.as_slice(), symbol.as_slice()].concat()
        };
        let affected = card
            .affected_body
            .unwrap_or_else(|| request.body.wrapping_add(1));
        let Some(template) = strings.get(affected as usize) else {
            openmt2001::content_notice::once(
                openmt2001::content_notice::Feature::Labels,
                "An event-card label is unavailable in the supplied language bank; leaving its text empty.",
            );
            return Ok(body);
        };
        body.push(
            openmt2001::prompt_format::resource(
                template,
                strings,
                &[openmt2001::prompt_format::Argument::Glyphs(&currency)],
            )
            .glyphs,
        );
    }
    Ok(body)
}

/// Original4406a0 styles3/4 and4419f0: independent integer origins/offsets
/// and complete glyphs. Prompt text does not enable the optional renderer
/// clipping rectangle (+1b0 remains zero).
///
/// The line pitch (+0x140) is the height of "W" (0x5365b0) in the field's own
/// font, which render/measure select just before 4406a0 runs, plus the signed
/// line gap byte at +0x144. Alignments 3..5 centre the block as
/// `rows * height + (rows - 1) * gap`.
#[allow(clippy::too_many_arguments)]
fn text_quads(
    tab: &[u8],
    language: &[u8],
    paragraphs: &[Vec<u8>],
    bounds: [f32; 4],
    center: bool,
    x_margin: i32,
    y_margin: i32,
    line_gap: i32,
    parent_offset: [f32; 2],
) -> Result<Vec<openmt2001::font::GlyphQuad>, String> {
    let font = openmt2001::font::Font::parse(tab)?;
    let height_at = 4 + usize::from(b'W' - 32) * 44 + 36;
    let height = i32::from_le_bytes(
        tab.get(height_at..height_at + 4)
            .ok_or("prompt W metric missing")?
            .try_into()
            .unwrap(),
    );
    let rows = text_rows(tab, language, paragraphs, bounds, x_margin)?;
    let count = rows.len().max(1) as f64;
    let pitch = height + line_gap;
    let top = (f64::from(bounds[1]) + f64::from(y_margin)).trunc() as f32
        + ((f64::from(bounds[3])
            - f64::from(bounds[1])
            - (count * f64::from(height) + (count - 1.) * f64::from(line_gap)))
            * 0.5)
            .trunc() as f32;
    let mut quads = Vec::new();
    for (index, row) in rows.iter().enumerate() {
        let width = ui::text_width(tab, row, 1.)?;
        let left = bounds[0].trunc()
            + if center {
                ((f64::from(bounds[2]) - f64::from(bounds[0]) - f64::from(width)
                    + f64::from(x_margin))
                    * 0.5
                    + 0.5)
                    .trunc() as f32
            } else {
                (x_margin + 2) as f32
            };
        quads.extend(font.layout(
            row,
            openmt2001::font::Layout {
                origin: [
                    left + parent_offset[0].trunc(),
                    top + index as f32 * pitch as f32 + parent_offset[1].trunc(),
                ],
                depth: 0.5,
                scale: 1.,
                gap: -1,
                baseline: 0,
            },
        )?);
    }
    Ok(quads)
}

/// 429b50 stores this line gap in the activated prompt body field.
const BODY_LINE_GAP: i32 = 2;

fn text_rows(
    tab: &[u8],
    language: &[u8],
    paragraphs: &[Vec<u8>],
    bounds: [f32; 4],
    x_margin: i32,
) -> Result<Vec<Vec<u8>>, String> {
    let mut rows = Vec::new();
    for text in paragraphs {
        let (offsets, copy) = wrap_with_language(
            tab,
            text,
            (f64::from(bounds[2]) - f64::from(bounds[0]) - f64::from(x_margin) * 2.).trunc() as i32,
            -1,
            language,
        )?;
        for pair in offsets.windows(2) {
            let end = pair[1].saturating_sub(1).min(copy.len());
            rows.push(copy[pair[0].min(end)..end].to_vec());
        }
    }
    Ok(rows)
}

/// 428fd0 resolves the mesh's named title/main/portrait rectangles; 429af0
/// reserves the portrait column and 429630 places buttons in the lower quarter.
struct PanelLayout {
    main: [f32; 4],
    title: [f32; 4],
    portrait: [f32; 4],
    body: [f32; 4],
    button: [f32; 4],
}
impl PanelLayout {
    fn from_regions(regions: &[[f32; 4]]) -> Result<Self, String> {
        let [_, title, main, portrait, ..] = regions else {
            return Err("prompt mesh needs border, title, main and portrait regions".into());
        };
        let y = ((f64::from(main[1]) + 3. * f64::from(main[3])) * 0.25 + 2.) as f32;
        let x = ((f64::from(main[2]) - f64::from(main[0]) - 60.) / 2. + f64::from(main[0])) as f32;
        Ok(Self {
            main: *main,
            title: *title,
            portrait: *portrait,
            body: [portrait[2], main[1], main[2], y],
            button: [x, y, x + 60., y + 24.],
        })
    }
}

/// Native43b5f0 computes the root hit rectangle from every vertex in the
/// active mesh frame, including backing edges outside the named text regions.
fn parent_input_bounds(bytes: &[u8]) -> Result<[f32; 4], String> {
    let mesh = openmt2001::mesh::CachedMesh::parse(bytes)?;
    openmt2001::ui_mesh::parent_bounds(&mesh, 0)
}
fn parent_input_hit(bounds: [f32; 4], pointer: [f32; 2], offset: [f32; 2]) -> bool {
    openmt2001::ui_mesh::parent_hit(bounds, pointer, offset)
}
pub struct Assets {
    main: [f32; 4],
    input_bounds: [f32; 4],
    base: Vec<Surface>,
    portrait: Surface,
    card_portraits: Vec<Surface>,
    buttons: Vec<Surface>,
    fonts: Vec<Vec<Surface>>,
    tabs: Vec<Vec<u8>>,
    strings: Vec<Vec<u8>>,
    warning_strings: std::collections::BTreeMap<u32, Vec<u8>>,
    title: [f32; 4],
    body: [f32; 4],
    pub button: [f32; 4],
}
impl Assets {
    /// Synthetic prompt geometry and fonts for frontend integration tests.
    #[cfg(any(test, feature = "test-support"))]
    pub fn synthetic_frontend(strings: Vec<Vec<u8>>) -> Self {
        Self {
            main: [180., 120., 500., 320.],
            input_bounds: [170., 100., 510., 330.],
            base: vec![],
            portrait: Surface::solid(),
            card_portraits: vec![],
            buttons: vec![],
            fonts: vec![vec![Surface::solid()]; 2],
            tabs: vec![ui::synthetic_text_font(8, 12); 2],
            strings,
            warning_strings: Default::default(),
            title: [180., 100., 500., 120.],
            body: [180., 120., 500., 260.],
            button: [290., 280., 390., 310.],
        }
    }
    pub fn apply_board(
        &mut self,
        board: &openmt2001::packed_language::PackedLanguage,
    ) -> Result<(), String> {
        crate::board_selection::overlay(&mut self.strings, board)
    }

    pub fn load(
        index: &ArchiveIndex,
        archive: &[u8],
        installer: &Path,
        strings: &[&[u8]],
        image: &openmt2001::pe::PeImage<'_>,
    ) -> Result<Self, String> {
        Self::load_panel(index, archive, installer, strings, image, "prompt_panel.tm")
    }
    /// In-game primary prompt owner: 43ced7..43cee9 attaches panel slot 7,
    /// registered from prompt_objectives.tm at 4bd794..4bd79f. Frontend dialogs
    /// retain the distinct prompt_panel.tm registered at 4bd942..4bd94b.
    pub fn load_portrait(
        index: &ArchiveIndex,
        archive: &[u8],
        installer: &Path,
        strings: &[&[u8]],
        image: &openmt2001::pe::PeImage<'_>,
    ) -> Result<Self, String> {
        Self::load_panel(
            index,
            archive,
            installer,
            strings,
            image,
            "prompt_objectives.tm",
        )
    }
    fn load_panel(
        index: &ArchiveIndex,
        archive: &[u8],
        installer: &Path,
        strings: &[&[u8]],
        image: &openmt2001::pe::PeImage<'_>,
        panel: &str,
    ) -> Result<Self, String> {
        let name = format!("gamedata2/brand_new_panels/{panel}");
        let (mut base, regions) = ui::panel_base(
            index,
            archive,
            &name,
            // Only the border is visible model geometry; parts1/2 are
            // reverse-facing layout regions replaced by native runtime fills.
            &[0],
        )?;
        let layout = PanelLayout::from_regions(&regions)?;
        let payload = |name: &str| -> Result<&[u8], String> {
            let e = index.find(name).ok_or("prompt asset missing")?;
            archive
                .get(e.offset as usize..(e.offset + e.length) as usize)
                .ok_or("prompt asset range".into())
        };
        let generic = TextureSet::parse(payload("gamedata2/GenericTextures640/textures.gtd")?)
            .map_err(|e| e.to_string())?;
        let input_bounds = parent_input_bounds(payload(&name)?)?;
        let mut portrait = Surface::from_cached_texture(
            generic.textures.get(302).ok_or("prompt portrait missing")?,
        );
        textured_rect(&mut portrait, layout.portrait);
        let card_portraits = generic
            .textures
            .get(263..273)
            .ok_or("card portraits missing")?
            .iter()
            .map(|texture| {
                let mut surface = Surface::from_cached_texture(texture);
                textured_rect(&mut surface, layout.portrait);
                surface
            })
            .collect();
        let buttons = generic.textures[79..82]
            .iter()
            .map(Surface::from_cached_texture)
            .collect::<Vec<_>>();
        let textures = TextureSet::parse(payload("gamedata2/font640/textures.gtd")?)
            .map_err(|e| e.to_string())?;
        let fonts = vec![
            textures.textures[..2]
                .iter()
                .map(Surface::from_cached_texture)
                .collect(),
            textures.textures[6..8]
                .iter()
                .map(Surface::from_cached_texture)
                .collect(),
        ];
        let tabs = ["cust640p.tab", "tahoma10bldnoantip.tab"]
            .iter()
            .map(|n| {
                fs::read(installer.content_join("Standard/fonts").content_join(n))
                    .map_err(|e| e.to_string())
            })
            .collect::<Result<Vec<_>, _>>()?;
        let main = layout.main;
        // Original5254c0+10 ->42a150 draws this PE-backed body before
        // the model border;43c3a0 then draws429e30's title and children.
        let body_color = image
            .game_data()?
            .get(openmt2001::game_data::panels::TEXT_PALETTE)
            .map_err(|e| e.to_string())?
            .colors[14];
        let mut backing = Surface::solid();
        backing.rect(main, [body_color; 4]);
        base.insert(0, backing);
        Ok(Self {
            main,
            input_bounds,
            base,
            portrait,
            card_portraits,
            buttons,
            fonts,
            tabs,
            strings: crate::tooltip::localized_strings(installer, strings)?,
            warning_strings: load_warning_strings(
                image.game_data()?.get(MULTIPLAYER_WARNINGS).ok(),
                strings,
            )?,
            title: layout.title,
            body: layout.body,
            button: layout.button,
        })
    }
    pub fn dialog_buttons(&self, count: usize) -> Vec<[f32; 4]> {
        crate::human_dialog::buttons(self.main, count)
    }
    /// 429f03..429f64 starts the tutorial arrow at the prompt widget centre.
    pub fn arrow_origin(&self) -> [f32; 2] {
        [
            (self.main[0] + self.main[2]) * 0.5,
            (self.main[1] + self.main[3]) * 0.5,
        ]
    }
    /// Native 4db740 stores the two PositionPrompt coordinates on the prompt
    /// widget. They translate its button and all rendered prompt surfaces.
    pub fn button_at(&self, offset: [f32; 2]) -> [f32; 4] {
        [
            self.button[0] + offset[0],
            self.button[1] + offset[1],
            self.button[2] + offset[0],
            self.button[3] + offset[1],
        ]
    }
    /// Original5254c0+24→43bca0→43bc70 tests the actual visible prompt
    /// parent's mesh rectangle before looking for an enabled button child.
    pub fn input_occupied(&self, pointer: [f32; 2], offset: [f32; 2]) -> bool {
        parent_input_hit(self.input_bounds, pointer, offset)
    }
    pub fn prepare(&self, renderer: &Renderer, state: &State) -> Result<PreparedScene, String> {
        self.prepare_positioned(renderer, state, [0.; 2])
    }
    /// Present a local original generic dialog without enrolling it in the
    /// Host prompt queue. Save Game owns its confirmation callback and uses
    /// this same 429e30 panel, typography and 429630 button geometry.
    pub fn prepare_error(
        &self,
        renderer: &Renderer,
        message: &str,
    ) -> Result<PreparedScene, String> {
        self.prepare_notice(renderer, 1488, message)
    }
    pub fn prepare_notice(
        &self,
        renderer: &Renderer,
        title: u32,
        message: &str,
    ) -> Result<PreparedScene, String> {
        let mut state = State::default();
        state.submit(Request {
            script: None,
            dialog: None,
            title,
            body: 0,
            dismissal_id: 0,
            card: None,
        });
        state.literal_body = Some(error_glyphs(&self.strings, message)?);
        self.prepare(renderer, &state)
    }
    /// A notice with the engine's own title and text (plain ASCII), for the
    /// front end's failures that no language row describes. Like
    /// `prepare_notice` it has one button and no timeout.
    pub fn prepare_titled_notice(
        &self,
        renderer: &Renderer,
        title: &str,
        message: &str,
    ) -> Result<PreparedScene, String> {
        // Literal prompt text consumes `%` escapes: a map name may hold one.
        let literal = |text: &str| -> std::sync::Arc<[u8]> {
            let mut bytes = Vec::with_capacity(text.len());
            for byte in text.bytes() {
                bytes.push(byte);
                if byte == b'%' {
                    bytes.push(byte);
                }
            }
            bytes.into()
        };
        let mut state = State::default();
        state.submit(Request {
            script: Some(ScriptText {
                title: Some(literal(title)),
                body: Some(literal(message)),
                format_value: 0,
                timeout: false,
            }),
            dialog: None,
            title: 0,
            body: 0,
            dismissal_id: 0,
            card: None,
        });
        self.prepare(renderer, &state)
    }
    pub fn prepare_dialog(
        &self,
        renderer: &Renderer,
        dialog: crate::human_dialog::Dialog,
        cursor: [f32; 2],
        pressed_button: Option<usize>,
    ) -> Result<PreparedScene, String> {
        self.prepare_request(
            renderer,
            Request {
                script: None,
                dialog: Some(dialog),
                title: dialog.title,
                body: dialog.body,
                dismissal_id: 0,
                card: None,
            },
            cursor,
            pressed_button,
        )
    }
    /// Shared modal preparation, including executable-backed literal fields.
    pub fn prepare_request(
        &self,
        renderer: &Renderer,
        request: Request,
        cursor: [f32; 2],
        pressed_button: Option<usize>,
    ) -> Result<PreparedScene, String> {
        let mut state = State::default();
        state.submit(request);
        state.cursor(cursor);
        state.pressed_dialog = pressed_button;
        self.prepare(renderer, &state)
    }
    pub fn prepare_positioned(
        &self,
        renderer: &Renderer,
        state: &State,
        offset: [f32; 2],
    ) -> Result<PreparedScene, String> {
        self.prepare_with_button(renderer, state, true, offset)
    }
    /// Exact visual key for caching `prepare_snapshot` across unchanged frames.
    pub fn snapshot_cache_key(
        &self,
        snapshot: &Snapshot,
        offset: [f32; 2],
    ) -> Option<(u64, Request, [u8; 4], [u32; 2])> {
        let state = snapshot.state();
        let request = state.request()?;
        let buttons = request
            .dialog
            .map(|d| self.dialog_buttons(d.button_count))
            .unwrap_or_else(|| vec![self.button]);
        let cursor = [state.cursor[0] - offset[0], state.cursor[1] - offset[1]];
        let mut button_states = [u8::MAX; 4];
        for (i, bounds) in buttons.into_iter().take(4).enumerate() {
            let hit = cursor[0] >= bounds[0]
                && cursor[0] <= bounds[2]
                && cursor[1] >= bounds[1]
                && cursor[1] <= bounds[3];
            let pressed = if request.dialog.is_some() {
                state.pressed_dialog == Some(i)
            } else {
                state.pressed
            };
            button_states[i] = if pressed && hit {
                2
            } else if hit {
                1
            } else {
                0
            };
        }
        Some((
            snapshot.generation(),
            request,
            button_states,
            offset.map(f32::to_bits),
        ))
    }
    /// Live queue snapshots own their head, so expiry during preparation can
    /// neither remove the request nor retain a worker queue lock here.
    pub fn prepare_snapshot(
        &self,
        renderer: &Renderer,
        snapshot: &Snapshot,
        offset: [f32; 2],
    ) -> Result<PreparedScene, String> {
        let surfaces = self.snapshot_surfaces(snapshot, offset)?;
        self.prepare_surfaces(renderer, &surfaces)
    }
    fn snapshot_surfaces(
        &self,
        snapshot: &Snapshot,
        offset: [f32; 2],
    ) -> Result<Vec<Surface>, String> {
        self.message_surfaces(snapshot.state(), true, offset, None)
    }
    /// Interface.CreateMessage shares the prompt body but does not create the
    /// OK control that CreatePrompt appends.
    pub fn prepare_message(
        &self,
        renderer: &Renderer,
        state: &State,
    ) -> Result<PreparedScene, String> {
        self.prepare_message_positioned(renderer, state, [0.; 2])
    }
    pub fn prepare_message_positioned(
        &self,
        renderer: &Renderer,
        state: &State,
        offset: [f32; 2],
    ) -> Result<PreparedScene, String> {
        self.prepare_with_button(renderer, state, false, offset)
    }
    pub fn desktop_quit_hit_at(&self, cursor: [f32; 2], right: bool) -> Option<usize> {
        self.frontend_dialog_hit_at(cursor, right, 2)
    }
    pub fn frontend_dialog_hit_at(
        &self,
        cursor: [f32; 2],
        right: bool,
        count: usize,
    ) -> Option<usize> {
        use crate::desktop_quit;
        if right || !desktop_quit::hit(self.input_bounds, cursor) {
            return None;
        }
        self.dialog_buttons(count)
            .iter()
            .position(|bounds| desktop_quit::hit(*bounds, cursor))
    }
    pub fn desktop_quit_hit(&self, modal: &crate::desktop_quit::Modal) -> Option<usize> {
        modal
            .pointer()
            .and_then(|p| self.desktop_quit_hit_at(p, modal.blocked_by_right()))
    }
    pub fn prepare_desktop_quit(
        &self,
        renderer: &Renderer,
        modal: &crate::desktop_quit::Modal,
    ) -> Result<PreparedScene, String> {
        self.prepare_frontend_dialog(renderer, crate::desktop_quit::dialog(), modal)
    }
    /// The frontend uses the same portrait-free prompt owner (88c0d4) for
    /// Quit, profile deletion and duplicate registration.
    pub fn prepare_frontend_dialog(
        &self,
        renderer: &Renderer,
        dialog: crate::human_dialog::Dialog,
        modal: &crate::desktop_quit::Modal,
    ) -> Result<PreparedScene, String> {
        let surfaces = self.frontend_dialog_surfaces(dialog, modal)?;
        self.prepare_surfaces(renderer, &surfaces)
    }
    pub(crate) fn frontend_dialog_surfaces(
        &self,
        dialog: crate::human_dialog::Dialog,
        modal: &crate::desktop_quit::Modal,
    ) -> Result<Vec<Surface>, String> {
        let mut state = State::default();
        state.submit(Request {
            script: None,
            dialog: Some(dialog),
            title: dialog.title,
            body: dialog.body,
            dismissal_id: 0,
            card: None,
        });
        state.cursor(modal.pointer().unwrap_or([-1.; 2]));
        state.pressed_dialog = modal.pressed_button();
        self.message_surfaces(&state, true, crate::desktop_quit::OFFSET, Some(modal))
    }
    /// The Save Game Overwrite and Delete Saved Game confirmations (497f60,
    /// 4981d0) and the Load Game Delete confirmation (495191) raise the same
    /// portrait-free 88c0d4 owner as Quit: 43b5d0(0,0) and 4295d0 select the
    /// full-width body and the solid green/red buttons. The screen keeps its
    /// own reply, so only the pointer and held button are presented here.
    pub fn prepare_screen_confirmation(
        &self,
        renderer: &Renderer,
        dialog: crate::human_dialog::Dialog,
        cursor: [f32; 2],
        pressed_button: Option<usize>,
    ) -> Result<PreparedScene, String> {
        let surfaces = self.screen_confirmation_surfaces(dialog, cursor, pressed_button)?;
        self.prepare_surfaces(renderer, &surfaces)
    }
    pub(crate) fn screen_confirmation_surfaces(
        &self,
        dialog: crate::human_dialog::Dialog,
        cursor: [f32; 2],
        pressed_button: Option<usize>,
    ) -> Result<Vec<Surface>, String> {
        let modal = crate::desktop_quit::Modal::presented(cursor, pressed_button);
        self.frontend_dialog_surfaces(dialog, &modal)
    }
    /// In-city Options Quit (49e970) raises the same portrait-free 88c0d4
    /// owner as desktop Quit: 43b5d0(0,0) and 4295d0 select the full-width
    /// body and colored buttons, and 429b50 places it at (-40, 0). The
    /// request stays in the city's prompt state, which owns its reply.
    pub fn prepare_frontend_prompt(
        &self,
        renderer: &Renderer,
        state: &State,
    ) -> Result<PreparedScene, String> {
        let surfaces = self.frontend_prompt_surfaces(state)?;
        self.prepare_surfaces(renderer, &surfaces)
    }
    pub fn frontend_prompt_surfaces(&self, state: &State) -> Result<Vec<Surface>, String> {
        let modal = crate::desktop_quit::Modal::presented(state.cursor, state.pressed_dialog);
        self.message_surfaces(state, true, crate::desktop_quit::OFFSET, Some(&modal))
    }
    /// Button bounds of a portrait-free 88c0d4 prompt, translated with it.
    pub fn frontend_dialog_buttons(&self, count: usize) -> Vec<[f32; 4]> {
        let [x, y] = crate::desktop_quit::OFFSET;
        self.dialog_buttons(count)
            .into_iter()
            .map(|[l, t, r, b]| [l + x, t + y, r + x, b + y])
            .collect()
    }
    fn prepare_with_button(
        &self,
        renderer: &Renderer,
        state: &State,
        show_button: bool,
        offset: [f32; 2],
    ) -> Result<PreparedScene, String> {
        let surfaces = self.message_surfaces(state, show_button, offset, None)?;
        self.prepare_surfaces(renderer, &surfaces)
    }
    /// Portrait drawn in the ordinary prompt's portrait column. A modal with
    /// `NO_PORTRAIT`, or with a portrait outside the original texture registry,
    /// is drawn without one; an unknown portrait is logged, never fatal.
    fn portrait_surface(&self, portrait: Option<u32>) -> Option<Surface> {
        match portrait {
            Some(302) | None => Some(self.portrait.clone()),
            Some(crate::human_dialog::NO_PORTRAIT) => None,
            Some(id) => {
                let surface = self.card_portraits.get(id.wrapping_sub(263) as usize);
                if surface.is_none() {
                    log_unknown_portrait(id);
                }
                surface.cloned()
            }
        }
    }
    fn message_surfaces(
        &self,
        state: &State,
        show_button: bool,
        offset: [f32; 2],
        desktop: Option<&crate::desktop_quit::Modal>,
    ) -> Result<Vec<Surface>, String> {
        let request = state.request().ok_or("no active prompt")?;
        let mut surfaces = self.base.clone();
        // Original429e30 submits this title gradient before prompt strings.
        let mut title = Surface::solid();
        title.rect(self.title, [0xff909090, 0xff909090, 0x7f909090, 0x7f909090]);
        surfaces.push(title);
        let portrait = request
            .dialog
            .map(|d| d.portrait)
            .or_else(|| request.card.map(|c| c.portrait));
        if desktop.is_none()
            && let Some(surface) = self.portrait_surface(portrait)
        {
            surfaces.push(surface);
        }
        let buttons = if show_button {
            request
                .dialog
                .map(|d| self.dialog_buttons(d.button_count))
                .unwrap_or_else(|| vec![self.button])
        } else {
            Vec::new()
        };
        for (i, bounds) in buttons.iter().copied().enumerate() {
            let cursor = [state.cursor[0] - offset[0], state.cursor[1] - offset[1]];
            let hit = cursor[0] >= bounds[0]
                && cursor[0] <= bounds[2]
                && cursor[1] >= bounds[1]
                && cursor[1] <= bounds[3];
            let pressed = if request.dialog.is_some() {
                state.pressed_dialog == Some(i)
            } else {
                state.pressed
            };
            if let Some(modal) = desktop {
                let hover = self.frontend_dialog_hit_at(
                    modal.pointer().unwrap_or([-1.; 2]),
                    modal.blocked_by_right(),
                    buttons.len(),
                ) == Some(i);
                let mut button = Surface::solid();
                ui::button_state(
                    &mut button,
                    bounds,
                    crate::desktop_quit::COLORS[i],
                    modal.button_state(i, hover),
                )?;
                surfaces.push(button);
                continue;
            }
            let mut button = self.buttons[if pressed && hit {
                2
            } else if hit {
                1
            } else {
                0
            }]
            .clone();
            textured_rect(&mut button, bounds);
            surfaces.push(button);
        }
        // Every prompt owner's text objects keep their constructed vertical
        // offset of 0: 440160 -> 440540 clears +0x19c, setup 428fd0 configures
        // them with (4,4,-999), and the portrait path's 429af0 reconfigures
        // the body with (3,4,-999). Both leave +0x19c alone, so 4406a0 places
        // the rows in their bounds with no extra vertical drop.
        //
        // Line gap (+0x144): 440540 clears it on construction. 429b50 writes
        // 2 to the activated slot's body field (+0x1cc +0x144 at 429ca4) on
        // every activation, portrait or not; 428fd0's own gap store at 429229
        // indexes past the slot's two fields, so the title and the button
        // labels keep gap 0. With font0's W height of 8 the body pitch is 10.
        let mut text_fields = vec![
            (
                1,
                request.dialog.map_or(request.title, |d| d.title),
                self.title,
                true,
                4,
                0,
            ),
            (
                0,
                request.dialog.map_or(request.body, |d| d.body),
                if desktop.is_some() {
                    [
                        self.main[0],
                        self.main[1],
                        self.main[2],
                        ((3. * f64::from(self.main[3]) + f64::from(self.main[1])) * 0.25 + 2.)
                            as f32,
                    ]
                } else {
                    self.body
                },
                desktop.is_some(), // original no-portrait format(4,4); portrait path unchanged
                4,
                BODY_LINE_GAP,
            ),
        ];
        for (i, bounds) in buttons.into_iter().enumerate() {
            text_fields.push((
                1,
                request
                    .dialog
                    .map_or(if request.card.is_some() { 1437 } else { 1707 }, |d| {
                        d.buttons[i]
                    }),
                bounds,
                true,
                0,
                0,
            ));
        }
        //429e30 traverses the two retained prompt fields in reverse order:
        //body first, title second. Child button labels follow their parent.
        let mut text_fields = text_fields.into_iter().enumerate().collect::<Vec<_>>();
        text_fields.swap(0, 1);
        let text_surface_start = surfaces.len();
        for (field_index, (font, id, bounds, center, margin, line_gap)) in text_fields {
            let scripted = if field_index < 2 {
                script_field(&request, field_index, &self.strings)?
            } else {
                None
            };
            let formatted = if let Some(text) = self.warning_strings.get(&id) {
                Some(vec![text.clone()])
            } else if scripted.is_some() {
                scripted
            } else if font == 0 && state.literal_body.is_some() {
                state.literal_body.clone().map(|text| vec![text])
            } else if field_index == 0
                && let Some(dialog) = request.dialog
            {
                Some(vec![dialog.title_text(&self.strings)?])
            } else if font == 0
                && let Some(dialog) = request.dialog
            {
                Some(dialog.paragraphs(&self.strings)?)
            } else if font == 0 && request.card.is_some() {
                Some(card_body(&request, &self.strings)?)
            } else {
                None
            };
            let ordinary = if formatted.is_none() {
                vec![
                    self.strings
                        .get(id as usize)
                        .ok_or("prompt language ID out of range")?
                        .clone(),
                ]
            } else {
                Vec::new()
            };
            let paragraphs = formatted.as_ref().unwrap_or(&ordinary);
            let paragraphs = paragraphs
                .iter()
                .map(|text| ui::supported_text(&self.tabs[font], text))
                .collect::<Result<Vec<_>, _>>()?;
            let mut pages = self.fonts[font].clone();
            for quad in text_quads(
                &self.tabs[font],
                &self.strings[0],
                &paragraphs,
                bounds,
                center,
                margin,
                0,
                line_gap,
                offset,
            )? {
                pages
                    .get_mut(quad.page)
                    .ok_or("prompt glyph page missing")?
                    .quad(
                        quad.positions.map(|p| [p[0], p[1]]),
                        quad.uv,
                        [0xffffffff; 4],
                    );
            }
            surfaces.extend(pages);
        }
        for surface in &mut surfaces[..text_surface_start] {
            for vertex in &mut surface.vertices {
                vertex[0] += offset[0];
                vertex[1] += offset[1];
            }
        }
        Ok(surfaces)
    }
    fn prepare_surfaces(
        &self,
        renderer: &Renderer,
        surfaces: &[Surface],
    ) -> Result<PreparedScene, String> {
        let draws = surfaces.iter().map(Surface::draw).collect::<Vec<_>>();
        renderer.prepare(&draws, PROJECTION, None)
    }
}

/// 0x481520 uses executable literals rather than localized row IDs. Take them
/// from the named data and map them through the loaded alphabet, under the
/// message IDs the dialog queues carry. A copy whose literals could not be
/// located still has to be told to acknowledge, so the engine says so itself.
fn load_warning_strings(
    texts: Option<&MultiplayerWarnings>,
    strings: &[&[u8]],
) -> Result<std::collections::BTreeMap<u32, Vec<u8>>, String> {
    use openmt2001::network::synchronization::sample::{Field, WARNING_TITLE};
    let alphabet = strings.first().ok_or("prompt language map missing")?;
    let own = openmt2001::engine_wording::multiplayer_warnings();
    let texts = texts.unwrap_or(&own);
    Field::ALL
        .into_iter()
        .map(Field::message_id)
        .zip(&texts.differences)
        .chain([
            (WARNING_TITLE, &texts.title),
            (
                openmt2001::network::commands::LATE_MESSAGE,
                &texts.late_command,
            ),
        ])
        .map(|(id, text)| Ok((id, literal_glyphs(text, alphabet)?)))
        .collect()
}

#[cfg(test)]
mod synchronization_warning_tests {
    use super::*;
    use openmt2001::network::synchronization::sample::{Field, WARNING_TITLE};

    #[test]
    fn warning_text_is_named_by_meaning_and_mapped_through_language_row_zero() {
        let alphabet: Vec<_> = (0..224u8).map(|c| c.wrapping_add(7)).collect();
        let text = |index: usize| format!("Synthetic {index}").into_bytes();
        let texts = MultiplayerWarnings {
            title: text(7),
            differences: std::array::from_fn(text),
            late_command: text(8),
        };
        let strings = load_warning_strings(Some(&texts), &[&alphabet]).unwrap();
        let ids: Vec<_> = Field::ALL
            .into_iter()
            .map(Field::message_id)
            .chain([WARNING_TITLE, openmt2001::network::commands::LATE_MESSAGE])
            .collect();
        assert_eq!(strings.len(), 9);
        for (index, id) in ids.iter().enumerate() {
            assert_eq!(
                strings[id],
                literal_glyphs(&text(index), &alphabet).unwrap()
            );
        }
        // Without the literals every queued warning still has words to show.
        let own = load_warning_strings(None, &[&alphabet]).unwrap();
        assert_eq!(own.len(), 9);
        let wording = openmt2001::engine_wording::multiplayer_warnings();
        for (id, text) in Field::ALL
            .into_iter()
            .map(Field::message_id)
            .zip(&wording.differences)
        {
            assert_eq!(own[&id], literal_glyphs(text, &alphabet).unwrap());
        }
        assert_eq!(
            own[&WARNING_TITLE],
            literal_glyphs(&wording.title, &alphabet).unwrap()
        );
        assert!(load_warning_strings(None, &[]).is_err());
    }
}
/// Log each distinct unknown portrait once: prompts are rebuilt every frame.
fn log_unknown_portrait(id: u32) {
    use std::sync::atomic::{AtomicU32, Ordering};
    static LAST: AtomicU32 = AtomicU32::new(crate::human_dialog::NO_PORTRAIT);
    if LAST.swap(id, Ordering::Relaxed) != id {
        eprintln!(
            "Modal portrait {id} is outside the original texture registry; drawing it without a portrait"
        );
    }
}
// Original 4f093f..4f0957 builds the HUD projection with 640x480 extents.
// The viewport scales these coordinates; the mesh width and anchor stay fixed.
const PROJECTION: [f32; 16] = [
    2. / 640.,
    0.,
    0.,
    0.,
    0.,
    -2. / 480.,
    0.,
    0.,
    0.,
    0.,
    1.,
    0.,
    -1.,
    1.,
    0.,
    1.,
];

#[cfg(test)]
#[path = "prompt_layout_tests.rs"]
mod layout_tests;

fn textured_rect(surface: &mut Surface, b: [f32; 4]) {
    surface.quad(
        [[b[0], b[1]], [b[0], b[3]], [b[2], b[3]], [b[2], b[1]]],
        [[0., 0.], [0., 1.], [1., 1.], [1., 0.]],
        [0xffffffff; 4],
    );
}

#[cfg(any(test, feature = "test-support"))]
pub fn verify_card_panel(scene: &openmt2001::render_scene::Scene, player: &[u8; 440]) {
    let read = |key| fs::read(openmt2001::fixtures::path(key)).unwrap();
    let executable = read("OPENMT2001_EXE");
    let image = openmt2001::pe::PeImage::parse(&executable).unwrap();
    let directory = read("OPENMT2001_ARCHIVE_DIR");
    let archive = read("OPENMT2001_ARCHIVE_BIN");
    let index = ArchiveIndex::parse(&directory, archive.len() as u64).unwrap();
    let parameter = openmt2001::fixtures::path("PARAMETERS");
    let installer = parameter.parent().unwrap().parent().unwrap();
    let exe_path = openmt2001::fixtures::path("EXE");
    let language = exe_path
        .parent()
        .unwrap()
        .parent()
        .unwrap()
        .join("US/language/usa");
    let offsets = fs::read(language.join("tycoon.off")).unwrap();
    let bytes = fs::read(language.join("tycoon.bin")).unwrap();
    let mut at = 0;
    let strings = offsets
        .as_chunks::<2>()
        .0
        .iter()
        .map(|n| {
            let end = at + u16::from_le_bytes(*n) as usize;
            let text = &bytes[at..end];
            at = end;
            text
        })
        .collect::<Vec<_>>();
    let assets = Assets::load(&index, &archive, installer, &strings, &image).unwrap();
    let mut actor = vec![0; 0x220];
    actor[4..444].copy_from_slice(player);
    let request = card_request(
        &image,
        &actor,
        openmt2001::event_cards::effects::Notice {
            player: 0,
            card: 16,
            enabled: true,
            affected: true,
            amount: -1234.125,
        },
    )
    .unwrap();
    let text = card_body(&request, &assets.strings).unwrap();
    assert_eq!(text.len(), 2);
    assert!(
        !text
            .iter()
            .any(|line| line.windows(2).any(|w| w == [b'%' - 32, b's' - 32]))
    );
    let mut state = State::default();
    state.submit(request);
    #[cfg(feature = "capture")]
    if let Ok(path) = std::env::var("OPENMT2001_EVENT_NOTICE_CAPTURE") {
        let mut descriptor = wgpu::InstanceDescriptor::new_without_display_handle();
        if cfg!(windows) {
            descriptor.backends = wgpu::Backends::DX12;
        }
        let renderer = pollster::block_on(Renderer::new(descriptor)).unwrap();
        let prepared = assets.prepare(&renderer, &state).unwrap();
        crate::capture_test::capture(&renderer, Some(&prepared), scene, &path);
    }
    for _ in 0..1000 {
        state.tick();
        assert!(state.request().is_some());
    }
    assert_eq!(state.tick(), None);
    assert!(
        state.request().is_none(),
        "card timeout carries no Lua dismissal callback"
    );
    let _ = scene;
}

#[cfg(test)]
mod tests {
    fn reminder_level(
        labels: openmt2001::level_catalog::Labels,
        id: i32,
    ) -> openmt2001::level_catalog::Level {
        let mut catalog = openmt2001::level_catalog::Catalog::default();
        catalog
            .register(
                openmt2001::level_catalog::Registration {
                    id,
                    directory: b"synthetic".to_vec(),
                    labels,
                    checksum: 0,
                },
                true,
                true,
            )
            .unwrap();
        catalog.levels.remove(0)
    }
    #[test]
    fn scenario_reminder_uses_active_level_text_and_one_ok_button() {
        use openmt2001::level_catalog::Labels;
        let level = reminder_level(
            Labels::Localized {
                title: 100,
                description: 101,
            },
            200003,
        );
        let request = super::scenario_reminder(&level, false, 6);
        let dialog = request.dialog.unwrap();
        assert_eq!(
            (dialog.title, dialog.body, dialog.portrait),
            (100, 101, 302)
        );
        assert_eq!((dialog.buttons, dialog.button_count), ([1437, 0], 1));
        assert_eq!((dialog.callback, dialog.context), (0, 0));
        assert_eq!(dialog.title_argument, None);
        let custom = reminder_level(
            Labels::Literal {
                title: b"Custom title".to_vec(),
                description: b"Custom objective".to_vec(),
            },
            500000,
        );
        for network in [false, true] {
            for objective in 1..=6 {
                let request = super::scenario_reminder(&custom, network, objective);
                assert_eq!(request.dialog.unwrap().title_argument, None);
                let script = request.script.unwrap();
                assert_eq!(script.title.as_deref(), Some(b"Custom title".as_slice()));
                assert_eq!(script.body.as_deref(), Some(b"Custom objective".as_slice()));
            }
        }
    }
    #[test]
    fn scenario_reminder_skirmish_and_network_use_objective_title_and_selected_target() {
        use crate::human_dialog::Argument::{Currency, Integer};
        use openmt2001::level_catalog::Labels;
        for (network, id) in [(false, 300001), (true, 200003)] {
            let mut level = reminder_level(
                Labels::Localized {
                    title: 100,
                    description: 101,
                },
                id,
            );
            level.set_objective_target(3500.);
            for (objective, title, argument) in [
                (1, 1825, Integer(3500)),
                (2, 1826, Integer(3500)),
                (3, 1821, Currency(3500)),
                (4, 1823, Integer(3500)),
                (5, 1824, Currency(3500)),
                (6, 1822, Integer(3500)),
            ] {
                let request = super::scenario_reminder(&level, network, objective);
                let dialog = request.dialog.unwrap();
                assert_eq!((request.title, request.body), (title, 101));
                assert_eq!(
                    (dialog.title, dialog.body, dialog.portrait),
                    (title, 101, 302)
                );
                assert_eq!(dialog.title_argument, Some(argument));
                assert_eq!((dialog.buttons, dialog.button_count), ([1437, 0], 1));
                assert!(request.script.is_none());
            }
            for objective in [0, 7] {
                let dialog = super::scenario_reminder(&level, network, objective)
                    .dialog
                    .unwrap();
                assert_eq!((dialog.title, dialog.body), (100, 101));
                assert_eq!(dialog.title_argument, None);
            }
        }
    }

    #[test]
    #[ignore = "original prompt complete glyph streams at037f"]
    fn matches_native_prompt_text_geometry() {
        let bytes = std::fs::read(openmt2001::fixtures::path("NATIVE_PROMPT_TEXT")).unwrap();
        assert_eq!(&bytes[..8], b"MTPGTX01");
        let mut at = 8;
        let word = |at: &mut usize| {
            let value = u32::from_le_bytes(bytes[*at..*at + 4].try_into().unwrap());
            *at += 4;
            value
        };
        assert_eq!(word(&mut at), 0x037f);
        let mut fonts = std::collections::BTreeMap::new();
        for _ in 0..word(&mut at) {
            let key = word(&mut at);
            let length = word(&mut at) as usize;
            fonts.insert(key, &bytes[at..at + length]);
            at += length;
        }
        for case in 0..word(&mut at) {
            let font = word(&mut at);
            let style = word(&mut at);
            let bounds = std::array::from_fn(|_| f32::from_bits(word(&mut at)));
            let x_margin = word(&mut at) as i32;
            let y_margin = word(&mut at) as i32;
            let parent_offset = std::array::from_fn(|_| f32::from_bits(word(&mut at)));
            let mut paragraphs = Vec::new();
            for _ in 0..word(&mut at) {
                let length = word(&mut at) as usize;
                paragraphs.push(bytes[at..at + length].to_vec());
                at += length;
            }
            let quads = super::text_quads(
                fonts[&font],
                &super::test_probe_language_map(),
                &paragraphs,
                bounds,
                style == 4,
                x_margin,
                y_margin,
                0,
                parent_offset,
            )
            .unwrap();
            for page in 0..2 {
                let count = word(&mut at) as usize;
                let actual = quads.iter().filter(|q| q.page == page).collect::<Vec<_>>();
                assert_eq!(actual.len(), count, "native prompt case{case} page{page}");
                for (glyph, quad) in actual.iter().enumerate() {
                    for corner in 0..4 {
                        for axis in 0..3 {
                            assert_eq!(
                                quad.positions[corner][axis].to_bits(),
                                word(&mut at),
                                "native prompt case{case} glyph{glyph} position{corner}/{axis}"
                            );
                        }
                    }
                }
                for (glyph, quad) in actual.iter().enumerate() {
                    for corner in 0..4 {
                        for axis in 0..2 {
                            assert_eq!(
                                quad.uv[corner][axis].to_bits(),
                                word(&mut at),
                                "native prompt case{case} glyph{glyph} uv{corner}/{axis}"
                            );
                        }
                    }
                }
            }
        }
        assert_eq!(at, bytes.len());
    }
    #[test]
    fn deferred_worker_callback_preserves_full_queue_replacement() {
        let mut state = super::State::default();
        let request = |id| super::Request {
            script: None,
            title: id,
            body: id,
            dismissal_id: id,
            dialog: None,
            card: None,
        };
        for id in 1..=4 {
            state.submit(request(id));
        }
        assert_eq!(state.begin_dismiss(), Some(1));
        assert_eq!(state.request().unwrap().dismissal_id, 1);
        assert_eq!(state.begin_dismiss(), None);
        state.finish_dismiss(vec![request(5)]);
        for id in [2, 3, 5] {
            assert_eq!(state.dismiss_with(|_, _| {}), Some(id));
        }
        assert!(state.request().is_none());
    }
    #[test]
    #[ignore = "private original card notice calls"]
    fn matches_native_card_notice() {
        use openmt2001::event_cards::effects::Notice;
        let executable = std::fs::read(openmt2001::fixtures::path("EXE")).unwrap();
        let image = openmt2001::pe::PeImage::parse(&executable).unwrap();
        let bytes = std::fs::read(openmt2001::fixtures::path("NATIVE_EVENT_NOTICE")).unwrap();
        assert_eq!(&bytes[..8], b"MTECN002");
        let mut at = 8;
        let read = |at: &mut usize| {
            let word = u32::from_le_bytes(bytes[*at..*at + 4].try_into().unwrap());
            *at += 4;
            word
        };
        for _ in 0..read(&mut at) {
            let [card, character, gate, affected, amount, count, _] =
                std::array::from_fn(|_| read(&mut at));
            let expected: Vec<[u32; 5]> = (0..count)
                .map(|_| std::array::from_fn(|_| read(&mut at)))
                .collect();
            if gate != 0 {
                assert!(
                    expected.is_empty(),
                    "original current-player/suppression gate"
                );
                continue;
            }
            let mut actor = vec![0; 0x220];
            actor[0x150..0x154].copy_from_slice(&character.to_le_bytes());
            actor[0x158..0x166].copy_from_slice(b"Original Actor");
            let request = super::card_request(
                &image,
                &actor,
                Notice {
                    player: 0,
                    card,
                    enabled: true,
                    affected: affected != 0,
                    amount: f32::from_bits(amount),
                },
            )
            .unwrap();
            let presentation = request.card.unwrap();
            assert_eq!(request.dismissal_id, 0);
            assert_eq!(&presentation.actor[..14], b"Original Actor");
            let mut actual = vec![
                [0x43be20, 0, 0, 0, 0],
                [0x429af0, 1, presentation.portrait, 0, 0],
                [0x429820, 3, 0, request.title, 0],
                [0x441940, 0, 0, 0, 0],
                [0x441150, 2, request.body, 0x10010158, 0],
            ];
            if let Some(amount) = presentation.amount {
                actual.push([0x43a950, 1, amount, 0, 0]);
                actual.push([0x441150, 2, request.body + 1, 0x10040000, 0]);
            }
            actual.extend([[0x429a60, 1, 1, 0, 0], [0x4298b0, 2, 0, 1437, 0]]);
            assert_eq!(actual, expected, "card {card} affected {affected}");
        }
        for _ in 0..read(&mut at) {
            let initial = read(&mut at) as i32;
            let expected_steps = read(&mut at);
            let remaining = read(&mut at) as i32;
            let mut state = super::State::default();
            state.submit(super::Request {
                script: None,
                title: 1,
                body: 2,
                dismissal_id: 3,
                dialog: None,
                card: None,
            });
            state.slots[state.head.unwrap()].remaining = initial;
            for step in 1..=expected_steps {
                let callback = state.tick();
                assert_eq!(callback, (step == expected_steps).then_some(3));
                assert!(state.request().is_some(), "callback runs before unlink");
            }
            assert_eq!(state.slots[state.head.unwrap()].remaining, remaining);
            state.finish_dismiss(Vec::new());
            assert!(state.request().is_none());
        }
        assert_eq!(at, bytes.len());
    }
    #[test]
    fn dismissal_callback_runs_before_slot_is_freed() {
        let mut state = super::State::default();
        for id in 1..=4 {
            state.submit(super::Request {
                script: None,
                title: id,
                body: id,
                dismissal_id: id,
                dialog: None,
                card: None,
            });
        }
        assert_eq!(
            state.dismiss_with(|s, id| {
                assert_eq!(id, 1);
                assert_eq!(s.request().unwrap().dismissal_id, 1);
                let replaced = s
                    .submit(super::Request {
                        script: None,
                        title: 5,
                        body: 5,
                        dismissal_id: 5,
                        dialog: None,
                        card: None,
                    })
                    .unwrap();
                assert_eq!(replaced.dismissal_id, 4);
            }),
            Some(1)
        );
        for id in [2, 3, 5] {
            assert_eq!(state.dismiss_with(|_, _| {}), Some(id));
        }
        assert!(state.request().is_none());
    }
    #[test]
    #[ignore = "private original prompt queue fixture"]
    fn matches_native_prompt_queue() {
        let bytes = std::fs::read(openmt2001::fixtures::path("NATIVE_PROMPT_QUEUE")).unwrap();
        assert_eq!(&bytes[..8], b"MTPQUE01");
        let mut at = 8;
        fn word(b: &[u8], at: &mut usize) -> u32 {
            let v = u32::from_le_bytes(b[*at..*at + 4].try_into().unwrap());
            *at += 4;
            v
        }
        let index = |i: Option<usize>| i.map_or(u32::MAX, |i| i as u32);
        for _ in 0..word(&bytes, &mut at) {
            let mut state = super::State::default();
            for _ in 0..word(&bytes, &mut at) {
                let command = word(&bytes, &mut at);
                let event = word(&bytes, &mut at);
                let actual = if command != 0 {
                    state.submit(super::Request {
                        script: None,
                        title: command,
                        body: command,
                        dismissal_id: command,
                        dialog: None,
                        card: None,
                    });
                    0
                } else {
                    state.dismiss_with(|_, _| {}).unwrap_or(0)
                };
                assert_eq!(actual, event);
                let mut snapshot = vec![index(state.head), index(state.last)];
                for slot in &state.slots {
                    snapshot.extend([
                        u32::from(slot.active),
                        slot.request.as_ref().map_or(0, |r| r.dismissal_id),
                        index(slot.next),
                    ]);
                }
                for value in snapshot {
                    assert_eq!(value, word(&bytes, &mut at));
                }
            }
        }
        assert_eq!(at, bytes.len());
    }
    #[test]
    fn dismissal_requires_matching_release_and_preserves_callback_id() {
        let mut state = super::State::default();
        let bounds = [10., 10., 70., 34.];
        for id in [0, 1, u32::MAX] {
            state.submit(super::Request {
                script: None,
                title: 1898,
                body: 1899,
                dismissal_id: id,
                dialog: None,
                card: None,
            });
            state.cursor([20., 20.]);
            state.left_button(true, bounds);
            state.cursor([0., 0.]);
            assert_eq!(state.left_button(false, bounds), None);
            assert!(state.request().is_some());
            state.cursor([20., 20.]);
            state.left_button(true, bounds);
            state.cancel_press();
            assert_eq!(state.left_button(false, bounds), None);
            assert!(state.request().is_some());
            state.left_button(true, bounds);
            assert_eq!(state.left_button(false, bounds), (id != 0).then_some(id));
            assert!(state.request().is_none());
        }
    }
    #[test]
    #[ignore = "private original prompt wrapping fixture"]
    fn matches_native_prompt_wrap() {
        check_native_prompt_wrap("OPENMT2001_NATIVE_PROMPT_WRAP", 0);
    }
    #[test]
    #[ignore = "private original production prompt font gap−1/037f wrapping fixture"]
    fn matches_native_production_prompt_wrap() {
        check_native_prompt_wrap("OPENMT2001_NATIVE_PRODUCTION_PROMPT_WRAP", -1);
    }
    #[test]
    #[ignore = "private original prompt mesh and native parent input fixture"]
    fn matches_native_prompt_parent_input() {
        let read = |key| std::fs::read(openmt2001::fixtures::path(key)).unwrap();
        let bytes = read("OPENMT2001_NATIVE_PROMPT_INPUT");
        assert_eq!(&bytes[..8], b"MTPINP01");
        assert_eq!(u32::from_le_bytes(bytes[8..12].try_into().unwrap()), 0x037f);
        let directory = read("OPENMT2001_ARCHIVE_DIR");
        let archive = read("OPENMT2001_ARCHIVE_BIN");
        let index =
            openmt2001::archive::ArchiveIndex::parse(&directory, archive.len() as u64).unwrap();
        let entry = index
            .find("gamedata2/brand_new_panels/prompt_panel.tm")
            .unwrap();
        let bounds = super::parent_input_bounds(
            &archive[entry.offset as usize..(entry.offset + entry.length) as usize],
        )
        .unwrap();
        for (i, bound) in bounds.iter().enumerate() {
            assert_eq!(
                bound.to_bits(),
                u32::from_le_bytes(bytes[12 + i * 4..16 + i * 4].try_into().unwrap())
            );
        }
        let count = u32::from_le_bytes(bytes[32..36].try_into().unwrap()) as usize;
        assert_eq!(bytes.len(), 36 + count * 24);
        for row in bytes[36..].as_chunks::<24>().0 {
            let word = |at| u32::from_le_bytes(row[at..at + 4].try_into().unwrap());
            let offset = [f32::from_bits(word(0)), f32::from_bits(word(4))];
            let visible = word(8) != 0;
            let pointer = [word(12) as i32 as f32, word(16) as i32 as f32];
            assert_eq!(
                visible && super::parent_input_hit(bounds, pointer, offset),
                word(20) != 0,
                "native prompt visible={visible} offset={offset:?} pointer={pointer:?}"
            );
        }
    }
    fn check_native_prompt_wrap(key: &str, gap: i32) {
        let bytes = std::fs::read(openmt2001::fixtures::path(key)).unwrap();
        assert_eq!(&bytes[..8], b"MTPWRP01");
        let mut at = 8;
        fn word(b: &[u8], at: &mut usize) -> usize {
            let v = u32::from_le_bytes(b[*at..*at + 4].try_into().unwrap()) as usize;
            *at += 4;
            v
        }
        let mut fonts = vec![];
        for _ in 0..word(&bytes, &mut at) {
            let n = word(&bytes, &mut at);
            fonts.push(&bytes[at..at + n]);
            at += n;
        }
        for case in 0..word(&bytes, &mut at) {
            let font = word(&bytes, &mut at);
            let id = word(&bytes, &mut at);
            let width = word(&bytes, &mut at);
            let len = word(&bytes, &mut at);
            let count = word(&bytes, &mut at);
            let text = &bytes[at..at + len];
            at += len;
            let expected = (0..=count)
                .map(|_| word(&bytes, &mut at))
                .collect::<Vec<_>>();
            let copy = &bytes[at..at + len];
            at += len;
            let actual = super::wrap_with_language(
                fonts[font],
                text,
                width as i32,
                gap,
                &super::test_probe_language_map(),
            )
            .unwrap();
            assert_eq!(actual.0, expected, "case{case} id{id} width{width}");
            assert_eq!(actual.1, copy);
        }
        assert_eq!(at, bytes.len());
    }
}

#[test]
#[ignore = "requires original modal resources and GPU"]
fn original_human_dialog_resources() {
    let read = |key| fs::read(openmt2001::fixtures::path(key)).unwrap();
    let directory = read("OPENMT2001_ARCHIVE_DIR");
    let archive = read("OPENMT2001_ARCHIVE_BIN");
    let executable = read("OPENMT2001_EXE");
    let image = openmt2001::pe::PeImage::parse(&executable).unwrap();
    let index = ArchiveIndex::parse(&directory, archive.len() as u64).unwrap();
    let parameter = openmt2001::fixtures::path("PARAMETERS");
    let installer = parameter.parent().unwrap().parent().unwrap();
    let exe = openmt2001::fixtures::path("EXE");
    let language = exe
        .parent()
        .unwrap()
        .parent()
        .unwrap()
        .join("US/language/usa");
    let offsets = fs::read(language.join("tycoon.off")).unwrap();
    let bytes = fs::read(language.join("tycoon.bin")).unwrap();
    let mut at = 0;
    let strings = offsets
        .as_chunks::<2>()
        .0
        .iter()
        .map(|n| {
            let end = at + usize::from(u16::from_le_bytes(*n));
            let s = &bytes[at..end];
            at = end;
            s
        })
        .collect::<Vec<_>>();
    let assets = Assets::load(&index, &archive, installer, &strings, &image).unwrap();
    let mut name = [0; 96];
    name[..4].copy_from_slice(b"ref\0");
    let category = u32::from_le_bytes(image.at(0x5385a0 + 33 * 88, 4).unwrap().try_into().unwrap());
    let portrait = u32::from_le_bytes(image.at(0x541afc + 2 * 40, 4).unwrap().try_into().unwrap());
    let mut dialog = crate::human_dialog::Dialog::default();
    for (address, args, count) in [
        (0x429af0, [portrait, 0, 0, 0], 1),
        (0x429820, [0, 0x6b0, 0, 0], 3),
        (0x429a60, [2, 0, 0, 0], 1),
        (0x4298b0, [0, 0x6a8, 0, 0], 2),
        (0x4298b0, [1, 0x6a9, 0, 0], 2),
        (0x441940, [0; 4], 0),
        (0x440d40, [0x6b1, 0, 1750, category], 4),
        (0x429ac0, [0; 4], 1),
    ] {
        dialog.ui(address, args, count, Some(name)).unwrap();
    }
    dialog.callback = 0x48b350;
    dialog.context = 0x23;
    let text = dialog.paragraphs(&assets.strings).unwrap();
    println!(
        "{}",
        String::from_utf8(text[0].iter().map(|b| b + 32).collect()).unwrap()
    );
    // The player's own offer sentence, with the name, price and board street filled in.
    let board = openmt2001::packed_language::PackedLanguage::load_board(
        &installer.content_join("Standard/fonts/board/usa/tycoon"),
    )
    .unwrap();
    let street = board
        .row(category.checked_sub(2242).unwrap() + 1)
        .unwrap()
        .to_vec();
    assert!(!street.is_empty());
    assert_ne!(street.as_slice(), strings[category as usize]);
    let mut rest = strings[0x6b1];
    let mut expected = Vec::new();
    for (kind, value) in [
        (b's', b"ref".map(|b| b - 32).to_vec()),
        (b'd', b"1750".map(|b| b - 32).to_vec()),
        (b'i', street),
    ] {
        let marker = [b'%' - 32, kind - 32];
        let at = rest.windows(2).position(|pair| pair == marker).unwrap();
        expected.extend_from_slice(&rest[..at]);
        expected.extend(value);
        rest = &rest[at + 2..];
    }
    expected.extend_from_slice(rest);
    assert_eq!(text[0], expected);
    let mut state = State::default();
    state.submit(Request {
        script: None,
        title: 0,
        body: 0,
        dismissal_id: 0,
        card: None,
        dialog: Some(dialog),
    });
    for _ in 0..1200 {
        state.tick();
    }
    assert!(state.request().is_some(), "offer timeout disabled");
    let bounds = assets.dialog_buttons(2);
    state.cursor([
        (bounds[1][0] + bounds[1][2]) * 0.5,
        (bounds[1][1] + bounds[1][3]) * 0.5,
    ]);
    state.dialog_mouse(true, &bounds);
    state.dialog_mouse(false, &bounds);
    assert_eq!(
        state.take_dialog_replies(),
        vec![crate::human_dialog::Reply {
            callback: 0x48b350,
            context: 0x23,
            button: 1
        }]
    );
    assert!(
        state.request().is_some(),
        "slot stays live until synchronous reply finishes"
    );
    #[cfg(feature = "capture")]
    if let Ok(path) = std::env::var("OPENMT2001_HUMAN_DIALOG_CAPTURE") {
        let mut descriptor = wgpu::InstanceDescriptor::new_without_display_handle();
        if cfg!(windows) {
            descriptor.backends = wgpu::Backends::DX12;
        }
        let renderer = pollster::block_on(Renderer::new(descriptor)).unwrap();
        let panel = assets.prepare(&renderer, &state).unwrap();
        crate::capture_test::capture_standalone(&renderer, &panel, &path);
        let mut tip = State::default();
        tip.submit(Request {
            script: None,
            title: 1934,
            body: 1935,
            dismissal_id: 1,
            dialog: None,
            card: None,
        });
        tip.cursor([-1.; 2]);
        let panel = assets.prepare(&renderer, &tip).unwrap();
        crate::capture_test::capture_standalone(
            &renderer,
            &panel,
            "frontend/popup-starting-out-native-text.png",
        );
        let panel = assets
            .prepare_message_positioned(&renderer, &tip, [0., -140.])
            .unwrap();
        crate::capture_test::capture_standalone(
            &renderer,
            &panel,
            "frontend/popup-positioned-message-native-text.png",
        );
        let mut actor = vec![0; 0x220];
        actor[0x150..0x154].copy_from_slice(&2u32.to_le_bytes());
        actor[0x158..0x15e].copy_from_slice(b"Justin");
        let mut card = State::default();
        card.submit(
            card_request(
                &image,
                &actor,
                openmt2001::event_cards::effects::Notice {
                    player: 0,
                    card: 16,
                    enabled: true,
                    affected: true,
                    amount: -1234.125,
                },
            )
            .unwrap(),
        );
        card.cursor([-1.; 2]);
        let panel = assets.prepare(&renderer, &card).unwrap();
        crate::capture_test::capture_standalone(
            &renderer,
            &panel,
            "frontend/popup-card-native-text.png",
        );
    }
    state.finish_dismiss(Vec::new());
    assert!(state.request().is_none());
}

fn error_glyphs(strings: &[Vec<u8>], message: &str) -> Result<Vec<u8>, String> {
    let map = strings.first().ok_or("Language map missing")?;
    message
        .chars()
        .take(400)
        .map(|c| {
            let b = if c.is_ascii() && !c.is_control() {
                c as u8
            } else {
                b'?'
            };
            map.get((b - 32) as usize)
                .copied()
                .ok_or("Error glyph missing".to_string())
        })
        .collect()
}
#[cfg(test)]
mod route_error_text_tests {
    use super::*;
    #[test]
    fn error_body_is_visible_glyph_data_for_existing_prompt() {
        let rows = vec![(0..224).map(|i| i as u8).collect()];
        assert_eq!(
            error_glyphs(&rows, "Worker failed").unwrap(),
            b"Worker failed".iter().map(|b| b - 32).collect::<Vec<_>>()
        );
        assert_eq!(error_glyphs(&rows, "é").unwrap(), vec![b'?' - 32]);
    }
}

#[cfg(test)]
mod owned_script_tests {
    use super::*;
    fn request(id: u32) -> Request {
        Request {
            title: 0,
            body: 0,
            dismissal_id: id,
            dialog: None,
            card: None,
            script: Some(ScriptText {
                title: Some(format!("Synthetic {id}").into_bytes().into()),
                body: Some(b"A test zone is available.".as_slice().into()),
                format_value: 0,
                timeout: true,
            }),
        }
    }
    #[test]
    fn byte_mapping_and_safe_format_policy() {
        let row: Vec<u8> = (0..224).map(|i| (i as u8).wrapping_add(7)).collect();
        assert_eq!(
            literal_glyphs(b"A%%\n\xff\0ignored", &row).unwrap(),
            vec![row[33], row[5], row[0x3c], row[0x4e], row[223]]
        );
        for end in [b'\r', b'\t', 1] {
            assert_eq!(
                literal_glyphs(&[b'A', end, b'B'], &row).unwrap(),
                vec![row[33]]
            );
        }
        for raw in [b"%s".as_slice(), b"%d", b"%", b"%08x"] {
            assert!(literal_glyphs(raw, &row).is_err());
        }
    }
    #[test]
    fn four_owned_slots_replacement_and_deferred_callback() {
        let mut state = State::default();
        for id in 1..=4 {
            state.submit(request(id));
        }
        let retained = state.request().unwrap();
        assert_eq!(state.begin_dismiss(), Some(1));
        state.finish_dismiss(vec![request(5)]);
        for id in [2, 3, 5] {
            let r = state.request().unwrap();
            assert_eq!(
                r.script.unwrap().title.unwrap().as_ref(),
                format!("Synthetic {id}").as_bytes()
            );
            assert_eq!(state.dismiss_with(|_, _| {}), Some(id));
        }
        assert_eq!(
            retained.script.unwrap().title.unwrap().as_ref(),
            b"Synthetic 1"
        );
        assert!(state.request().is_none());
    }
    #[test]
    fn render_preparation_bypasses_missing_resource_and_formats_numeric_field() {
        let mut rows = vec![(0..224).map(|i| i as u8).collect::<Vec<_>>()];
        rows.push(b"%d".iter().map(|b| b - 32).collect());
        rows.push(vec![33, 34]);
        let mut r = request(1);
        r.title = u32::MAX;
        assert_eq!(
            script_field(&r, 0, &rows).unwrap().unwrap()[0],
            literal_glyphs(b"Synthetic 1", &rows[0]).unwrap()
        );
        r.body = 1;
        r.script.as_mut().unwrap().body = None;
        r.script.as_mut().unwrap().format_value = 2;
        assert_eq!(script_field(&r, 1, &rows).unwrap(), Some(vec![vec![18]]));
    }
}

#[cfg(test)]
mod resource_format_tests {
    use super::*;
    fn encoded(raw: &[u8], row: &[u8]) -> Vec<u8> {
        raw.iter().map(|b| row[usize::from(b - 32)]).collect()
    }
    #[test]
    fn decimal_and_language_reference_use_the_same_script_word() {
        for shift in [0u8, 17] {
            let row: Vec<u8> = (0..224).map(|i| (i as u8).wrapping_add(shift)).collect();
            let mut strings = vec![row.clone(); 8];
            strings[1] = encoded(b"Count %d", &row);
            strings[7] = encoded(b"Other", &row);
            let mut r = Request {
                title: 1,
                body: 1,
                dismissal_id: 0,
                dialog: None,
                card: None,
                script: Some(ScriptText {
                    title: None,
                    body: None,
                    format_value: 7,
                    timeout: true,
                }),
            };
            assert_eq!(
                script_field(&r, 0, &strings).unwrap(),
                Some(vec![encoded(b"Count 7", &row)])
            );
            for (word, expected) in [(u32::MAX, b"Count -1".as_slice()), (0, b"Count 0")] {
                r.script.as_mut().unwrap().format_value = word;
                assert_eq!(
                    script_field(&r, 1, &strings).unwrap(),
                    Some(vec![encoded(expected, &row)])
                );
            }
            strings[1] = encoded(b"%i", &row);
            r.script.as_mut().unwrap().format_value = 7;
            assert_eq!(
                script_field(&r, 0, &strings).unwrap(),
                Some(vec![strings[7].clone()])
            );
        }
    }
    #[test]
    fn script_fields_expand_board_directives_and_keep_failed_gather_prefixes() {
        let row: Vec<u8> = (0..224).map(|i| i as u8).collect();
        let mut strings = vec![vec![]; 2449];
        strings[0] = row.clone();
        strings[1] = encoded(b"Zone %b19. Bid %c50.", &row);
        strings[2243] = encoded(b"$", &row);
        strings[2244] = vec![b'L'];
        strings[2323] = encoded(b"Synthetic", &row);
        let request = Request {
            title: 1,
            body: 1,
            dismissal_id: 0,
            dialog: None,
            card: None,
            script: Some(ScriptText {
                title: None,
                body: None,
                format_value: 0,
                timeout: true,
            }),
        };
        assert_eq!(
            script_field(&request, 1, &strings).unwrap(),
            Some(vec![encoded(b"Zone Synthetic. Bid $50.", &row)])
        );
        strings[1] = encoded(b"Prefix %s", &row);
        assert_eq!(
            script_field(&request, 1, &strings).unwrap(),
            Some(vec![encoded(b"Prefix ", &row)])
        );
    }
    #[test]
    fn actual_synthetic_font_quads_from_prepared_script_fields() {
        let row: Vec<u8> = (0..224).map(|i| i as u8).collect();
        let r = Request {
            title: u32::MAX,
            body: u32::MAX,
            dismissal_id: 0,
            dialog: None,
            card: None,
            script: Some(ScriptText {
                title: Some(b"AB".as_slice().into()),
                body: Some(b"CD".as_slice().into()),
                format_value: 0,
                timeout: true,
            }),
        };
        let mut tab = vec![0; 4 + 224 * 44];
        tab[..4].copy_from_slice(&224u32.to_le_bytes());
        for glyph in tab[4..].as_chunks_mut::<44>().0 {
            glyph[32..36].copy_from_slice(&8i32.to_le_bytes());
            glyph[36..40].copy_from_slice(&12i32.to_le_bytes());
        }
        // Real field resolution -> wrap -> Font::layout, body first, then centered title.
        let body = text_quads(
            &tab,
            &test_language_map(),
            &script_field(&r, 1, std::slice::from_ref(&row))
                .unwrap()
                .unwrap(),
            [0., 0., 100., 24.],
            false,
            0,
            0,
            0,
            [0., 0.],
        )
        .unwrap();
        let title = text_quads(
            &tab,
            &test_language_map(),
            &script_field(&r, 0, &[row]).unwrap().unwrap(),
            [0., 0., 100., 24.],
            true,
            0,
            0,
            0,
            [0., 0.],
        )
        .unwrap();
        assert_eq!(body.len(), 2);
        assert_eq!(title.len(), 2);
        assert_eq!(body[0].positions[0][0], 1.5);
        assert!(title[0].positions[0][0] > body[0].positions[0][0]);
        assert_eq!(body[1].positions[0][0] - body[0].positions[0][0], 7.);
    }
}

#[cfg(test)]
mod desktop_quit_assets_tests {
    use super::*;
    #[test]
    #[ignore = "requires supplied v1.4 USA prompt assets; optional capture feature + OPENMT2001_DESKTOP_QUIT_CAPTURE directory"]
    fn original_quit_full_body_colored_buttons_and_offset_surfaces() {
        let read = |key| fs::read(openmt2001::fixtures::path(key)).unwrap();
        let directory = read("OPENMT2001_ARCHIVE_DIR");
        let archive = read("OPENMT2001_ARCHIVE_BIN");
        let index = ArchiveIndex::parse(&directory, archive.len() as u64).unwrap();
        let parameter = openmt2001::fixtures::path("PARAMETERS");
        let installer = parameter.parent().unwrap().parent().unwrap();
        let exe = openmt2001::fixtures::path("EXE");
        let language = exe
            .parent()
            .unwrap()
            .parent()
            .unwrap()
            .join("US/language/usa");
        let offsets = fs::read(language.join("tycoon.off")).unwrap();
        let bytes = fs::read(language.join("tycoon.bin")).unwrap();
        let mut at = 0;
        let strings = offsets
            .as_chunks::<2>()
            .0
            .iter()
            .map(|n| {
                let end = at + usize::from(u16::from_le_bytes(*n));
                let row = &bytes[at..end];
                at = end;
                row
            })
            .collect::<Vec<_>>();
        let executable = read("OPENMT2001_EXE");
        let image = openmt2001::pe::PeImage::parse(&executable).unwrap();
        let assets = Assets::load(&index, &archive, installer, &strings, &image).unwrap();
        let mut modal = crate::desktop_quit::Modal::default();
        modal.open(None);
        let mut state = State::default();
        state.submit(Request {
            script: None,
            dialog: Some(crate::desktop_quit::dialog()),
            title: 1765,
            body: 1766,
            dismissal_id: 0,
            card: None,
        });
        let surfaces = assets
            .message_surfaces(&state, true, [-40., 0.], Some(&modal))
            .unwrap();
        assert_eq!(
            assets.main.map(f32::to_bits),
            [224.8_f32, 180.292_1, 505.183_78, 303.631_7].map(f32::to_bits)
        );
        assert_eq!(assets.input_bounds[0].to_bits(), 224.004_49_f32.to_bits());
        // Shared mesh parts retain their authored positions, shifted once.
        for (base, actual) in assets.base.iter().zip(&surfaces) {
            for (before, after) in base.vertices.iter().zip(&actual.vertices) {
                assert_eq!(after[0], before[0] - 40.);
                assert_eq!(after[1], before[1]);
            }
        }
        let base = assets.base.len();
        let green = &surfaces[base + 1];
        let red = &surfaces[base + 2];
        // No portrait surface between title and two SOLID colored backgrounds.
        assert_eq!([green.width, green.height, red.width, red.height], [1; 4]);
        assert!(
            green
                .vertices
                .iter()
                .any(|v| v[3] == 80. / 255. && v[4] == 148. / 255. && v[5] == 34. / 255.)
        );
        assert!(
            red.vertices
                .iter()
                .any(|v| v[3] == 175. / 255. && v[4] == 6. / 255. && v[5] == 6. / 255.)
        );
        assert!(
            assets
                .desktop_quit_hit_at([250., 274.796_8], false)
                .is_some()
        );
        assert_eq!(assets.desktop_quit_hit_at([250., 274.796_8], true), None);
        // Exact USA language identity prevents accidentally using the unpatched table.
        let supplied = openmt2001::packed_language::PackedLanguage::load(
            &openmt2001::fixtures::path("LANGUAGE").join("tycoon"),
        )
        .unwrap();
        for id in [1765_u32, 1766, 1636, 1637] {
            let shown = assets.strings[id as usize].as_slice();
            assert!(!shown.is_empty(), "quit prompt row {id}");
            assert_eq!(shown, supplied.row(id).unwrap(), "row {id}");
        }
        // Body spans the whole default main width, centered with original4/4
        // layout, instead of reserving the portrait-right column.
        let body_bounds = [assets.main[0], assets.main[1], assets.main[2], 274.796_8];
        let body = text_quads(
            &assets.tabs[0],
            &assets.strings[0],
            &[assets.strings[1766].clone()],
            body_bounds,
            true,
            4,
            4,
            BODY_LINE_GAP,
            [-40., 0.],
        )
        .unwrap();
        assert!(!body.is_empty());
        assert!(
            body.iter()
                .flat_map(|q| q.positions)
                .any(|p| p[0] < 261.961)
        );
        let body_pages = &surfaces[base + 3..base + 3 + assets.fonts[0].len()];
        assert!(
            body_pages
                .iter()
                .flat_map(|s| &s.vertices)
                .any(|v| v[0] < 261.961)
        );
        // Existing ordinary dialog defaults still include portrait302 and keep
        // the historical portrait-column bounds. This variant is not global.
        // Since #433 the ordinary owner draws the no-portrait word (429b50's
        // 0xffffffff, which the Quit producers never replace) without a
        // portrait instead of failing, as in-city Quit needs.
        let ordinary = assets
            .message_surfaces(&state, true, [0.; 2], None)
            .unwrap();
        assert!(
            ordinary
                .iter()
                .all(|s| s.vertices != assets.portrait.vertices),
            "the no-portrait word draws no portrait"
        );
        let mut ordinary_state = State::default();
        ordinary_state.submit(Request {
            script: None,
            dialog: Some(crate::human_dialog::Dialog {
                title: 1765,
                body: 1766,
                buttons: [1636, 1637],
                button_count: 2,
                timeout: false,
                ..Default::default()
            }),
            title: 1765,
            body: 1766,
            dismissal_id: 0,
            card: None,
        });
        let ordinary = assets
            .message_surfaces(&ordinary_state, true, [0.; 2], None)
            .unwrap();
        assert_eq!(ordinary[base + 1].vertices, assets.portrait.vertices);
        #[cfg(feature = "capture")]
        if let Ok(path) = std::env::var("OPENMT2001_DESKTOP_QUIT_CAPTURE") {
            let path = std::path::PathBuf::from(path);
            assert!(path.is_dir(), "supply an owned existing output directory");
            let mut descriptor = wgpu::InstanceDescriptor::new_without_display_handle();
            if cfg!(windows) {
                descriptor.backends = wgpu::Backends::DX12;
            }
            let renderer = pollster::block_on(Renderer::new(descriptor)).unwrap();
            for (name, point, pressed) in [
                ("idle", None, false),
                ("yes-hover", Some([250., 280.]), false),
                ("yes-pressed", Some([250., 280.]), true),
                ("no-hover", Some([370., 280.]), false),
            ] {
                modal.cancel_pointer();
                if let Some(point) = point {
                    modal.cursor(point);
                }
                if pressed {
                    let hit = assets.desktop_quit_hit(&modal);
                    modal.left(true, hit);
                }
                let panel = assets.prepare_desktop_quit(&renderer, &modal).unwrap();
                let file = path.join(format!("desktop-quit-{name}.png"));
                crate::capture_test::capture_standalone(&renderer, &panel, file.to_str().unwrap());
            }
        }
    }
}

#[cfg(test)]
mod script_message_tests {
    use super::*;
    use openmt2001::{
        level_script::Command,
        lua4::{Runtime, Value},
    };

    fn request(context: u32, tutorial: bool, button: bool) -> Request {
        openmt2001::prompt_queue::script_request(
            &[
                Value::Number(1.),
                Value::Number(2.),
                Value::Number(f64::from(context)),
                Value::Number(-23.),
            ],
            tutorial,
            button,
        )
        .unwrap()
    }
    fn record(
        hooks: &mut openmt2001::session::Hooks,
        id: u32,
        arguments: &[Value],
    ) -> Result<Option<f64>, String> {
        let command = match id {
            5 => Command::Prompt,
            724 => Command::TutorialMessage,
            _ => return Ok(None),
        };
        openmt2001::level_script::Hooks::command(hooks, command, arguments)?;
        Ok(None)
    }

    #[test]
    fn script_message_mixed_lua_order_and_four_record_reuse() {
        let mut vm = Runtime::new().unwrap();
        vm.register_coerced("Message", 724, "ppnn").unwrap();
        vm.register_coerced("Prompt", 5, "ppnn").unwrap();
        let mut hooks = openmt2001::session::Hooks::new();
        vm.execute("queue", b"Message(1,2,11,-23); Prompt(1,2,12); Message(1,2,13); Prompt(1,2,14); Message(1,2,15)",
            &mut |id, args| record(&mut hooks, id, args)).unwrap();
        let mut state = State::default();
        for (command, args) in &hooks.commands {
            state.submit(
                openmt2001::prompt_queue::script_request(
                    args,
                    false,
                    matches!(command, Command::Prompt),
                )
                .unwrap(),
            );
        }
        for (context, count) in [(11, 0), (12, 1), (13, 0), (15, 0)] {
            let current = state.request().unwrap();
            assert_eq!(
                (
                    current.dialog.unwrap().context,
                    current.dialog.unwrap().button_count
                ),
                (context, count)
            );
            assert_eq!(hooks.script_prompt().unwrap().dismissal_id, context);
            if count == 1 {
                assert_eq!(current.dialog.unwrap().buttons[0], 1707);
            }
            state.finish_dismiss(vec![]);
            hooks.close_script_prompt(false);
        }
        assert!(state.request().is_none());
        assert!(hooks.script_prompt().is_none());
    }

    #[test]
    fn script_message_integer_value_is_independent_of_continuation() {
        let current = request(77, false, false);
        let rows = vec![
            (0..224).collect(),
            b"Value %d".iter().map(|b| b - 32).collect(),
            b"Body %d".iter().map(|b| b - 32).collect(),
        ];
        let encode = |s: &[u8]| s.iter().map(|b| b - 32).collect::<Vec<_>>();
        assert_eq!(
            script_field(&current, 0, &rows).unwrap(),
            Some(vec![encode(b"Value -23")])
        );
        assert_eq!(
            script_field(&current, 1, &rows).unwrap(),
            Some(vec![encode(b"Body -23")])
        );
        assert_eq!(current.dialog.unwrap().context, 77);
    }

    #[test]
    fn script_message_timeout_and_keys_deliver_one_continuation() {
        for key in [None, Some(0), Some(1)] {
            let mut state = State::default();
            state.advance_to(0);
            state.submit(request(77, false, false));
            state.dialog_button(0);
            assert!(state.take_dialog_replies().is_empty(), "no mouse button");
            if let Some(key) = key {
                let mut edges = [false; 2];
                edges[key] = true;
                state.dialog_event1(edges);
                assert!(state.take_dialog_replies().is_empty(), "first event arms");
                state.dialog_event1(edges);
            } else {
                state.advance_to(1000);
                assert!(state.take_dialog_replies().is_empty());
                state.advance_to(1001);
            }
            let replies = state.take_dialog_replies();
            assert_eq!(replies.len(), 1);
            assert_eq!(
                (replies[0].context, replies[0].button),
                (77, key.unwrap_or(0) as u32)
            );
            state.advance_to(2002);
            state.dialog_event1([true, true]);
            assert!(
                state.take_dialog_replies().is_empty(),
                "callback is pending"
            );
            let mut vm = Runtime::new().unwrap();
            vm.execute("continuation", b"calls=0; context=0; function CATCHEVENT_InterfacePromptDismiss(a) calls=calls+1; context=a end; function Count() return calls end; function Context() return context end", &mut |_,_| Ok(None)).unwrap();
            for reply in replies {
                vm.call(
                    "CATCHEVENT_InterfacePromptDismiss",
                    &[f64::from(reply.context)],
                    &mut |_, _| Ok(None),
                )
                .unwrap();
            }
            state.finish_dismiss(vec![]);
            assert_eq!(
                vm.call_number("Count", &[], &mut |_, _| Ok(None)).unwrap(),
                1.
            );
            assert_eq!(
                vm.call_number("Context", &[], &mut |_, _| Ok(None))
                    .unwrap(),
                77.
            );
            assert!(state.request().is_none());
        }
    }

    #[test]
    fn script_message_tutorial_closes_after_successor_admission() {
        let mut state = State::default();
        state.advance_to(0);
        state.submit(request(11, true, false));
        assert!(!state.blocks_controls());
        state.advance_to(100_000);
        assert!(state.take_dialog_replies().is_empty());
        // The callback runs while all four records are still occupied.
        for context in 12..=14 {
            state.submit(request(context, true, true));
        }
        state.apply_requests(vec![request(15, true, false)], &[1]);
        for context in [12, 13, 15] {
            assert_eq!(state.request().unwrap().dismissal_id, context);
            state.finish_dismiss(vec![]);
        }
        assert!(state.request().is_none());
        state.submit(request(16, false, false));
        assert!(
            state.blocks_controls(),
            "ordinary messages use modal admission"
        );
    }

    #[test]
    #[ignore = "requires original v1.4 executable and shipped tutorial Lua"]
    fn original_script_message_shipped_tutorial_call() {
        let executable = fs::read(openmt2001::fixtures::path("EXE")).unwrap();
        let image = openmt2001::pe::PeImage::parse(&executable).unwrap();
        let mut vm = Runtime::new().unwrap();
        let _bindings = openmt2001::level_script::Bindings::register(&mut vm, &image).unwrap();
        vm.execute("tutorial globals", b"Tweaks={}", &mut |_, _| Ok(None))
            .unwrap();
        let script = openmt2001::fixtures::path("DEFAULT_SETTINGS")
            .parent()
            .unwrap()
            .parent()
            .unwrap()
            .join("TUTORIAL2/hub.lua");
        let mut hooks = openmt2001::session::Hooks::new();
        vm.execute(
            "shipped tutorial",
            &fs::read(script).unwrap(),
            &mut |id, args| record(&mut hooks, id, args),
        )
        .unwrap();
        vm.call("CreatePrompt", &[4.], &mut |id, args| {
            record(&mut hooks, id, args)
        })
        .unwrap();
        let (command, args) = &hooks.commands[0];
        assert!(matches!(command, Command::TutorialMessage));
        let current = openmt2001::prompt_queue::script_request(args, true, false).unwrap();
        assert_eq!(
            (current.dialog.unwrap().button_count, current.dismissal_id),
            (0, 5)
        );
        assert!(!current.dialog.unwrap().timeout);
        assert_eq!(current.body, current.title + 4);
        assert_eq!(current.script.as_ref().unwrap().format_value, 0);
        let mut state = State::default();
        state.advance_to(0);
        state.submit(current);
        state.advance_to(1002);
        assert!(state.take_dialog_replies().is_empty());
        state.dialog_event1([false; 2]);
        state.dialog_event1([false, true]);
        assert_eq!(state.take_dialog_replies()[0].context, 5);
    }
}

#[cfg(test)]
mod card_text_tests {
    use super::*;
    fn encoded(text: &[u8]) -> Vec<u8> {
        text.iter().map(|b| b - 32).collect()
    }
    fn request() -> Request {
        let mut actor = [0; 96];
        // Inserted names must remain literal, even when they contain directives.
        actor[..7].copy_from_slice(b"Sam %b2");
        Request {
            script: None,
            dialog: None,
            title: 1488,
            body: 1,
            dismissal_id: 0,
            card: Some(CardText {
                affected_body: None,
                portrait: 0,
                actor,
                amount: Some(10f32.to_bits()),
            }),
        }
    }
    #[test]
    fn missing_notice_body_does_not_fail_card_presentation() {
        let report = openmt2001::executable::notice::Report::default();
        let _scope = report.enter();
        let mut request = request();
        request.body = i32::MAX as u32;
        for _ in 0..3 {
            assert!(card_body(&request, &[Vec::new()]).unwrap().is_empty());
        }
        assert_eq!(
            report
                .notices()
                .iter()
                .filter(|n| n.feature == "Labels")
                .count(),
            1
        );
    }
    #[test]
    fn peer_names_all_bytes_lengths_and_tokens_draw_in_card_and_human_dialogs() {
        use crate::ui::peer_text_test as peer;
        use openmt2001::human_dialog::{Argument, Dialog};
        let tab = ui::synthetic_text_font(5, 8);
        let mut rows = vec![vec![]; 2449];
        rows[1] = encoded(b"%s played a card.");
        for map in [peer::alphabet(), (0..95).collect()] {
            rows[0] = map;
            for name in peer::cases() {
                let _ = peer::received_snapshot(&name, 2);
                let mut request = request();
                request.card.as_mut().unwrap().amount = None;
                let actor = &mut request.card.as_mut().unwrap().actor;
                actor.fill(0);
                let count = name.len().min(actor.len());
                actor[..count].copy_from_slice(&name[..count]);
                let card = card_body(&request, &rows).unwrap();
                let dialog = Dialog {
                    body: 1,
                    arguments: [
                        Argument::name(&name),
                        Argument::Integer(0),
                        Argument::Integer(0),
                    ],
                    argument_count: 1,
                    ..Default::default()
                };
                let human = dialog.paragraphs(&rows).unwrap();
                for paragraphs in [card, human] {
                    let paragraphs = paragraphs
                        .iter()
                        .map(|p| ui::supported_text(&tab, p).unwrap())
                        .collect::<Vec<_>>();
                    text_quads(
                        &tab,
                        &rows[0],
                        &paragraphs,
                        [0., 0., 300., 120.],
                        false,
                        4,
                        0,
                        2,
                        [0.; 2],
                    )
                    .unwrap();
                }
            }
        }
    }

    #[test]
    fn notice_resolves_card_name_and_affected_body_with_literal_actor() {
        let mut rows = vec![vec![]; 2449];
        rows[0] = (0..224).map(|n| n as u8).collect();
        rows[1] = encoded(b"%s waved a '%b28' token.");
        rows[2] = encoded(b"Keeper of %b21: %s.");
        rows[2243] = encoded(b"$");
        rows[2244] = vec![b'L'];
        rows[2247 + 21 * 4] = encoded(b"Lantern Workshop");
        rows[2247 + 28 * 4] = encoded(b"Trinkets");
        assert_eq!(
            card_body(&request(), &rows).unwrap(),
            vec![
                encoded(b"Sam %b2 waved a 'Trinkets' token."),
                encoded(b"Keeper of Lantern Workshop: $10.00."),
            ]
        );
        rows[1] = encoded(b"%s used a token.");
        rows[2] = encoded(b"You lost %s.");
        assert_eq!(
            card_body(&request(), &rows).unwrap(),
            vec![
                encoded(b"Sam %b2 used a token."),
                encoded(b"You lost $10.00."),
            ]
        );
    }
    #[test]
    fn announcement_names_follow_selected_language() {
        let mut rows = vec![vec![]; 2245];
        rows[0] = (0..224).map(|n| n as u8).collect();
        rows[0][0xe9 - 32] = 137;
        rows[1] = encoded(b"%s played a card.");
        rows[2] = encoded(b"You paid %s.");
        rows[2243] = encoded(b"$");
        rows[2244] = vec![b'L'];
        let mut request = request();
        for (name, glyphs) in [
            (
                b"Andr\xe9".as_slice(),
                [encoded(b"Andr"), vec![137]].concat(),
            ),
            (b"Pip".as_slice(), encoded(b"Pip")),
        ] {
            let mut actor = [0; 96];
            actor[..name.len()].copy_from_slice(name);
            actor[name.len() + 1] = b'X';
            request.card.as_mut().unwrap().actor = actor;
            assert_eq!(
                card_body(&request, &rows).unwrap(),
                vec![
                    [glyphs, encoded(b" played a card.")].concat(),
                    encoded(b"You paid $10.00."),
                ]
            );
            assert_eq!(request.card.unwrap().actor, actor);
        }
        rows[0][0xe9 - 32] = 149;
        request.card.as_mut().unwrap().actor[..5].copy_from_slice(b"Andr\xe9");
        assert_eq!(card_body(&request, &rows).unwrap()[0][4], 149);
    }
    #[test]
    #[ignore = "requires original card table, language and board labels"]
    fn every_original_card_notice_resolves_block_placeholders() {
        let bytes = fs::read(openmt2001::fixtures::path("EXE")).unwrap();
        let image = openmt2001::pe::PeImage::parse(&bytes).unwrap();
        let language = openmt2001::packed_language::PackedLanguage::load(
            &openmt2001::fixtures::path("LANGUAGE").join("tycoon"),
        )
        .unwrap();
        let strings = crate::tooltip::localized_strings(
            &openmt2001::fixtures::path("INSTALLER"),
            &language.rows(),
        )
        .unwrap();
        let mut request = request();
        request.card.as_mut().unwrap().actor = [0; 96];
        request.card.as_mut().unwrap().actor[..3].copy_from_slice(b"Sam");
        let placeholder = encoded(b"%b");
        for card in 0..openmt2001::event_cards::COUNT as u32 {
            let row = openmt2001::event_cards::lifecycle::card_row(&image, card).unwrap();
            request.body = u32::from_le_bytes(row[4..8].try_into().unwrap()) + 1;
            for id in [request.body, request.body + 1] {
                assert!(
                    openmt2001::prompt_format::resource(
                        &strings[id as usize],
                        &strings,
                        &[openmt2001::prompt_format::Argument::Glyphs(&encoded(
                            b"Sam"
                        ))],
                    )
                    .complete,
                    "card {card} row {id}"
                );
            }
            for text in card_body(&request, &strings).unwrap() {
                assert!(!text.windows(2).any(|w| w == placeholder), "card {card}");
            }
        }
    }
}

#[cfg(test)]
fn test_language_map() -> Vec<u8> {
    (0..224).map(|glyph| glyph as u8).collect()
}

#[cfg(test)]
fn test_probe_language_map() -> Vec<u8> {
    // The original wrap probes injected these row0 entries. The geometry
    // probe prefixed row0 with 32 zero bytes; it has the same three controls.
    // They differ from the shipped alphabet used by the running game.
    let mut row = vec![0; 256];
    row[0x3c] = 28;
    row[0x4e] = 46;
    row
}
