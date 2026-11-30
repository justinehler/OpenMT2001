//! In-game Chat panel opened from Player Comparison (0x41a920/0x427210): recipient
//! toggles, All, Close and the input line.
use openmt2001::network::chat::{Recipients, View};

/// The common byte editor (443aa0) admits each character separately, including
/// multi-character input events. Widths use the drawing font's reference units.
pub fn append_text(
    input: &mut Vec<u8>,
    text: &str,
    max_bytes: usize,
    max_width: i32,
    mut measure: impl FnMut(&[u8]) -> Result<i32, String>,
) {
    for byte in text.chars().filter_map(openmt2001::code_page::windows_1252) {
        if input.len() >= max_bytes {
            break;
        }
        input.push(byte);
        if !measure(input).is_ok_and(|width| width <= max_width) {
            input.pop();
        }
    }
}

/// Glyph encoding used by the in-city chat's drawing and measurement paths.
pub fn glyphs(text: &[u8]) -> Vec<u8> {
    text.iter().map(|b| b.saturating_sub(32)).collect()
}

#[derive(Default)]
pub struct Panel {
    pub open: bool,
    pub recipients: Recipients,
    pub input: Vec<u8>,
    pressed: Option<usize>,
}
impl Panel {
    /// A token clicked in Player Comparison (compact manager index). The first click
    /// opens the panel with only that player selected; later clicks toggle players, and
    /// the local player's own token selects All.
    pub fn select_player(&mut self, manager: usize, chat: &View) {
        let row = chat
            .snapshot
            .rows
            .iter()
            .enumerate()
            .filter(|(_, r)| {
                matches!(
                    r.player.kind,
                    openmt2001::network::RowKind::Human | openmt2001::network::RowKind::Ai
                )
            })
            .nth(manager)
            .map(|(i, _)| i);
        let Some(row) = row else {
            return;
        };
        if !self.open {
            self.recipients.clear();
            self.open = true;
        }
        if chat.snapshot.rows[row].peer == Some(chat.local_peer) {
            self.recipients.all();
        } else {
            self.recipients.0[row] = !self.recipients.0[row];
        }
    }
    pub fn text(&mut self, text: &str, measure: impl FnMut(&[u8]) -> Result<i32, String>) {
        append_text(&mut self.input, text, 128, 230, measure);
    }
    /// Enter always clears the input and keeps the panel focused (41aae0).
    /// Only text addressed to another player is submitted, so no-recipient
    /// commits produce neither a network message nor a local echo.
    pub fn take_submission(&mut self, chat: &View) -> Option<(Vec<u8>, Recipients)> {
        let text = std::mem::take(&mut self.input);
        let local = chat.snapshot.local_row(chat.local_peer)?;
        if text.is_empty() || self.recipients.mask(local) == 0 {
            return None;
        }
        Some((text, self.recipients))
    }
    pub fn close(&mut self) {
        self.open = false;
        self.input.clear();
        self.pressed = None;
    }
    pub fn mouse(&mut self, point: Option<[i32; 2]>, down: bool, layout: &Layout, chat: &View) {
        let target = Self::click_target(point, layout, chat);
        if down {
            self.pressed = target;
        } else if self.pressed.take().is_some_and(|p| Some(p) == target) {
            match target {
                Some(6) => self.recipients.all(),
                Some(7) => self.close(),
                Some(i) if i < 6 => self.recipients.0[i] = !self.recipients.0[i],
                _ => (),
            }
        }
    }
    pub fn click_target(point: Option<[i32; 2]>, layout: &Layout, chat: &View) -> Option<usize> {
        let others = other_rows(chat);
        point.and_then(|p| {
            let p = p.map(|v| v as f32 * 0.5);
            if inside(layout.all, p) {
                Some(6)
            } else if inside(layout.close, p) {
                Some(7)
            } else {
                layout
                    .icons
                    .iter()
                    .zip(&others)
                    .find(|(b, _)| inside(**b, p))
                    .map(|(_, &row)| row)
            }
        })
    }
}
fn inside([l, t, r, b]: [f32; 4], [x, y]: [f32; 2]) -> bool {
    x >= l && x <= r && y >= t && y <= b
}
pub fn other_rows(chat: &View) -> Vec<usize> {
    chat.snapshot
        .rows
        .iter()
        .enumerate()
        .filter(|(_, row)| {
            matches!(
                row.player.kind,
                openmt2001::network::RowKind::Human | openmt2001::network::RowKind::Ai
            ) && row.peer != Some(chat.local_peer)
        })
        .map(|(i, _)| i)
        .collect()
}
#[derive(Clone)]
pub struct Layout {
    pub title: [f32; 4],
    pub backing: [f32; 4],
    pub to: [f32; 4],
    pub input: [f32; 4],
    pub all: [f32; 4],
    pub close: [f32; 4],
    pub icons: [[f32; 4]; 5],
}
pub struct Art {
    pub base: Vec<crate::ui::Surface>,
    pub layout: Layout,
    pub body: u32,
}
impl Art {
    pub fn load(
        index: &openmt2001::archive::ArchiveIndex,
        archive: &[u8],
        body: u32,
    ) -> Result<Self, String> {
        let name = "gamedata2/brand_new_panels/chat_panel_v2.tm";
        let entry = index.find(name).ok_or("Missing Chat panel")?;
        let bytes = archive
            .get(entry.offset as usize..(entry.offset + entry.length) as usize)
            .ok_or("Chat panel asset range")?;
        let mesh = openmt2001::mesh::CachedMesh::parse(bytes)?;
        let frame = mesh.frames.saturating_sub(1);
        let regions = openmt2001::ui_mesh::regions(&mesh, frame)?;
        let bounds = |name: &str| {
            regions
                .iter()
                .find(|r| r.name == name || r.name.ends_with(&format!("_{name}")))
                .map(|r| r.bounds)
                .ok_or_else(|| format!("Missing Chat region {name}"))
        };
        let layout = Layout {
            title: bounds("CHAT_TITLE_AREA")?,
            backing: bounds("CHAT_BACKING")?,
            to: bounds("CHAT_TO_LABEL")?,
            input: bounds("CHAT_INPUT_AREA")?,
            all: bounds("CHAT_ALL_BUTTON")?,
            close: bounds("CHAT_CANCEL_BUTTON")?,
            icons: [
                bounds("CHAT_ICON_SLOT1")?,
                bounds("CHAT_ICON_SLOT2")?,
                bounds("CHAT_ICON_SLOT3")?,
                bounds("CHAT_ICON_SLOT4")?,
                bounds("CHAT_ICON_SLOT5")?,
            ],
        };
        let (base, _) = crate::ui::panel_frame_base(
            index,
            archive,
            name,
            &(0..mesh.parts.len()).collect::<Vec<_>>(),
            frame,
        )?;
        Ok(Self { base, layout, body })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn chat_entry_preserves_windows_1252_bytes_through_submission_codec() {
        use openmt2001::network::{Frame, Message, chat::Packet, codec};
        // Both lobby (50/250) and city (128/230) use the common byte editor.
        for (max_bytes, max_width) in [(50, 250), (128, 230)] {
            let mut input = Vec::new();
            append_text(
                &mut input,
                "é€’—東京\n\u{7f}\u{81}",
                max_bytes,
                max_width,
                |_| Ok(0),
            );
            assert_eq!(input, [0xe9, 0x80, 0x92, 0x97]);
            let frame = Frame {
                session: [1; 16],
                sequence: 0,
                message: Message::Chat(Packet {
                    sender: 0,
                    recipients: 0,
                    text: input,
                }),
            };
            assert_eq!(
                codec::decode(&codec::encode(&frame).unwrap()).unwrap(),
                frame
            );
        }
    }

    #[test]
    fn city_chat_refuses_overwidth_characters_and_admits_equality() {
        let mut tab = crate::ui::synthetic_text_font(11, 12);
        let at = 4 + usize::from(b'i' - 32) * 44 + 32;
        tab[at..at + 4].copy_from_slice(&2i32.to_le_bytes());
        let measure = |text: &[u8]| crate::ui::text_width(&tab, &glyphs(text), 1.);
        let mut panel = Panel::default();
        panel.text(&"w".repeat(22), measure);
        panel.text(&"i".repeat(9), measure);
        assert_eq!(measure(&panel.input).unwrap(), 229);
        // A multi-character event applies admission to each character: the
        // refused wide character does not prevent a later narrow one fitting.
        panel.text("wiw", measure);
        assert_eq!(
            panel.input,
            format!("{}{}", "w".repeat(22), "i".repeat(10)).as_bytes()
        );
        assert_eq!(measure(&panel.input).unwrap(), 230);
        let mut typed = Panel::default();
        for character in format!("{}{}wiw", "w".repeat(22), "i".repeat(9)).chars() {
            typed.text(&character.to_string(), measure);
        }
        assert_eq!(typed.input, panel.input);
    }

    #[test]
    fn city_chat_keeps_byte_cap_and_rejects_unmeasurable_input() {
        let tab = crate::ui::synthetic_text_font(2, 12);
        let mut panel = Panel::default();
        panel.text(&"i".repeat(200), |text| {
            crate::ui::text_width(&tab, &glyphs(text), 1.)
        });
        assert_eq!(panel.input, vec![b'i'; 128]);
        panel.input.clear();
        panel.text("hello", |_| Err("missing metric".into()));
        assert!(panel.input.is_empty());
    }
    #[test]
    fn chat_panel_selects_opponents_all_six_and_cancels_unsent_text() {
        use openmt2001::network::lobby::{Request, Settings, Snapshot};
        let mut snapshot = Snapshot::host(
            Settings {
                name: b"Game".to_vec(),
                level: 300001,
                parameter_bits: 10000f32.to_bits(),
                difficulty: 0,
                map: b"Map".to_vec(),
                map_checksum: 0,
            },
            b"Host".to_vec(),
            0,
        )
        .unwrap();
        snapshot
            .request(
                1,
                Request::Join {
                    name: b"Blue".to_vec(),
                    token: 3,
                },
            )
            .unwrap();
        let chat = View {
            snapshot,
            local_peer: 0,
            lines: vec![],
        };
        let layout = Layout {
            title: [0.; 4],
            backing: [0.; 4],
            to: [0.; 4],
            input: [0.; 4],
            all: [100., 10., 120., 30.],
            close: [130., 10., 160., 30.],
            icons: [[10., 10., 30., 30.]; 5],
        };
        assert_eq!(Panel::click_target(Some([40, 40]), &layout, &chat), Some(1));
        assert_eq!(
            Panel::click_target(Some([220, 40]), &layout, &chat),
            Some(6)
        );
        assert_eq!(
            Panel::click_target(Some([280, 40]), &layout, &chat),
            Some(7)
        );
        assert_eq!(Panel::click_target(Some([400, 400]), &layout, &chat), None);
        assert_eq!(Panel::click_target(None, &layout, &chat), None);
        let mut panel = Panel::default();
        panel.recipients.all();
        panel.select_player(1, &chat);
        assert!(panel.open);
        assert_eq!(
            panel.recipients.0,
            [false, true, false, false, false, false]
        );
        panel.mouse(Some([40, 40]), true, &layout, &chat);
        panel.mouse(Some([40, 40]), false, &layout, &chat);
        assert_eq!(panel.recipients.0, [false; 6]);
        panel.mouse(Some([220, 40]), true, &layout, &chat);
        panel.mouse(Some([220, 40]), false, &layout, &chat);
        assert_eq!(panel.recipients.0, [true; 6]);
        panel.text(&"x".repeat(200), |text| Ok(text.len() as i32));
        assert_eq!(panel.input.len(), 128);
        panel.mouse(Some([280, 40]), true, &layout, &chat);
        panel.mouse(Some([280, 40]), false, &layout, &chat);
        assert!(!panel.open);
        assert!(panel.input.is_empty());
        panel.select_player(0, &chat);
        assert_eq!(panel.recipients.0, [true; 6]);
    }
    #[test]
    fn enter_clears_and_keeps_focus_but_only_submits_for_another_player() {
        use openmt2001::network::lobby::{Request, Settings, Snapshot};
        let mut snapshot = Snapshot::host(
            Settings {
                name: b"Game".to_vec(),
                level: 300001,
                parameter_bits: 10000f32.to_bits(),
                difficulty: 0,
                map: b"Map".to_vec(),
                map_checksum: 0,
            },
            b"Host".to_vec(),
            0,
        )
        .unwrap();
        snapshot
            .request(
                1,
                Request::Join {
                    name: b"Blue".to_vec(),
                    token: 3,
                },
            )
            .unwrap();
        let chat = View {
            snapshot,
            local_peer: 0,
            lines: vec![],
        };
        let mut panel = Panel::default();
        panel.select_player(0, &chat);
        panel.recipients.clear();
        panel.text("nobody", |_| Ok(0));
        assert_eq!(panel.take_submission(&chat), None);
        assert!(panel.input.is_empty());
        assert!(panel.open, "the open chat remains the text-entry target");
        panel.recipients.0[0] = true;
        panel.text("self only", |_| Ok(0));
        assert_eq!(panel.take_submission(&chat), None);
        assert!(panel.input.is_empty());
        assert!(panel.open);
        panel.recipients.0[1] = true;
        panel.text("hello", |_| Ok(0));
        let (text, recipients) = panel.take_submission(&chat).unwrap();
        assert_eq!((text.as_slice(), recipients.mask(0)), (&b"hello"[..], 0b10));
        assert!(panel.input.is_empty());
        assert_eq!(panel.take_submission(&chat), None);
    }
    #[test]
    #[ignore = "requires original Chat mesh and UI textures"]
    fn chat_original_authored_regions_load() {
        let dir = std::fs::read(openmt2001::fixtures::path("ARCHIVE_DIR")).unwrap();
        let archive = std::fs::read(openmt2001::fixtures::path("ARCHIVE_BIN")).unwrap();
        let index = openmt2001::archive::ArchiveIndex::parse(&dir, archive.len() as u64).unwrap();
        let art = Art::load(&index, &archive, 0xbb000a28).unwrap();
        assert!(!art.base.is_empty());
        for bounds in [
            art.layout.title,
            art.layout.input,
            art.layout.all,
            art.layout.close,
        ] {
            assert!(bounds[0] < bounds[2] && bounds[1] < bounds[3]);
        }
    }
}
