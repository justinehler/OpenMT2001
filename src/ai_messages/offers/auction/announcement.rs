//! Original41d900 message1, including the8b22d8 pause latch.
use super::admission::Presentation;

/// Relative order of the persistent announcement and normal message panels.
/// 43c8e0 follows live next links after 43c600 promotes a panel to the head.
/// Promotion revisits the panels previously ahead of the promoted allocation
/// in that same pass, even though only one 50 Hz callback was dispatched.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Dispatch {
    announcement_first: bool,
    announcement_pending: bool,
    message_pending: bool,
}

impl Dispatch {
    /// Fresh native loads show the announcement again (465810/43be20),
    /// requesting promotion without restoring any serialized UI list links.
    pub fn for_native_load(visible: bool) -> Self {
        Self {
            announcement_pending: visible,
            ..Self::default()
        }
    }

    pub(crate) fn save_word(self) -> u32 {
        u32::from(self.announcement_first)
            | (u32::from(self.announcement_pending) << 1)
            | (u32::from(self.message_pending) << 2)
    }

    pub(crate) fn from_save_word(word: u32) -> Result<Self, String> {
        if word & !7 != 0 {
            return Err("invalid auction announcement dispatch flags".into());
        }
        Ok(Self {
            announcement_first: word & 1 != 0,
            announcement_pending: word & 2 != 0,
            message_pending: word & 4 != 0,
        })
    }

    pub fn show_announcement(&mut self) {
        self.announcement_pending = true;
    }

    pub fn show_message(&mut self) {
        self.message_pending = true;
    }

    /// Start one 43c8e0 pass. Promotions are consumed at each visit, so a
    /// callback can request another promotion before the walk reaches it.
    pub fn first(&self) -> Panel {
        if self.announcement_first {
            Panel::Announcement
        } else {
            Panel::Message
        }
    }

    pub fn enter(&mut self, panel: Panel) {
        let announcement = panel == Panel::Announcement;
        let pending = if announcement {
            &mut self.announcement_pending
        } else {
            &mut self.message_pending
        };
        if std::mem::take(pending) {
            self.announcement_first = announcement;
        }
    }

    /// Read the live next link after the panel callback has completed.
    pub fn next(&self, panel: Panel) -> Option<Panel> {
        (panel == self.first()).then_some(match panel {
            Panel::Announcement => Panel::Message,
            Panel::Message => Panel::Announcement,
        })
    }

    pub fn advance(&mut self, iterations: u32) -> u32 {
        let mut updates = 0;
        for _ in 0..iterations {
            let mut next = Some(self.first());
            while let Some(panel) = next {
                self.enter(panel);
                updates += u32::from(panel == Panel::Announcement);
                next = self.next(panel);
            }
        }
        updates
    }
}
/// The two persistent panel allocations projected from the native UI list.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Panel {
    Announcement,
    Message,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Call {
    ReleaseSound(u32),
    ///4ad760("ambi_any_build_hospitalbeep.wav",0,0,0,1,100).
    CreateSound,
    Diagnostic(u32),
    ClearSeconds,
    WriteSeconds(i32),
}
pub fn advance(
    state: &mut Presentation,
    controller_exists: bool,
    paused: bool,
    mut call: impl FnMut(Call, &mut Presentation) -> Result<u32, String>,
) -> Result<(), String> {
    if state.countdown == 0 || paused {
        return Ok(());
    }
    if let Some(tick) = crate::ai_trace::tick() {
        eprintln!(
            "UI t={tick} before={} after={}",
            state.countdown,
            state.countdown.wrapping_sub(1)
        );
    }
    state.countdown = state.countdown.wrapping_sub(1);
    let count = state.countdown as i32;
    if count % 50 != 0 || !controller_exists {
        return Ok(());
    }
    let seconds = count / 50;
    if seconds <= 5 {
        if state.countdown_last != seconds {
            if state.countdown_sound != 0 {
                call(Call::ReleaseSound(state.countdown_sound), state)?;
                state.countdown_sound = 0;
            }
            state.countdown_sound = call(Call::CreateSound, state)?;
        }
        state.countdown_last = seconds;
    }
    if !(0..52).contains(&(state.announcement[0] as i32)) {
        call(Call::Diagnostic(0x534c24), state)?;
    }
    if state.announcement[1] as i32 <= -1 {
        call(Call::Diagnostic(0x534bf8), state)?;
    }
    if seconds <= -1 {
        call(Call::Diagnostic(0x534bc8), state)?;
    }
    if state.announcement[2] as i32 <= 0 {
        call(Call::Diagnostic(0x534b9c), state)?;
    }
    call(Call::ClearSeconds, state)?;
    call(Call::WriteSeconds(seconds), state)?;
    Ok(())
}

#[cfg(test)]
mod dispatch_tests {
    use super::*;
    use crate::player_manager::{Player, put, word};

    #[test]
    fn message_promotion_revisits_announcement_before_the_ai_gate() {
        let mut dispatch = Dispatch::default();
        dispatch.show_announcement();
        assert_eq!(dispatch.advance(1), 1);

        let mut presentation = Presentation {
            countdown: 12,
            ..Default::default()
        };
        dispatch.show_message();
        // Two interface callbacks precede the next scheduler iteration. The
        // first walks announcement, message (promote), announcement again.
        let updates = dispatch.advance(1) + dispatch.advance(1);
        assert_eq!(updates, 3);
        for _ in 0..updates {
            advance(&mut presentation, true, false, |_, _| Ok(0)).unwrap();
        }
        let mut player = Player {
            reference: 1,
            bytes: vec![0; 0x1e50],
            auxiliaries: vec![],
        };
        put(&mut player.bytes, 0x240, 2);
        put(&mut player.bytes, 4, 2000f32.to_bits());
        let mut profiles = [[0; 0x650]];
        profiles[0][0x5be] = 10;
        assert!(
            crate::ai_guards::auction(
                &mut player,
                &profiles,
                Some(crate::ai_guards::Auction {
                    active: true,
                    progress: presentation.countdown as i32,
                }),
            )
            .unwrap()
        );
        assert_eq!(presentation.countdown, 9);
        assert_eq!(word(&player.bytes, 0x240), 7);
    }

    #[test]
    fn message_timeout_and_announcement_zero_keep_panel_order_and_visibility() {
        let mut dispatch = Dispatch::default();
        dispatch.show_announcement();
        dispatch.advance(1);
        dispatch.show_message();
        let mut messages = crate::prompt_queue::State::default();
        messages.advance_to(0);
        messages.submit(crate::prompt_queue::Request {
            script: None,
            dialog: Some(crate::human_dialog::Dialog {
                timeout: true,
                timeout_ticks: Some(1),
                ..Default::default()
            }),
            title: 0,
            body: 0,
            dismissal_id: 0,
            card: None,
        });
        let mut presentation = Presentation {
            countdown: 3,
            visible: true,
            announcement: [1, 0, 550],
            ..Default::default()
        };
        let mut seconds = Vec::new();
        for tick in 1..=2 {
            for _ in 0..dispatch.advance(1) {
                advance(&mut presentation, true, false, |call, _| {
                    if let Call::WriteSeconds(value) = call {
                        seconds.push(value);
                    }
                    Ok(0)
                })
                .unwrap();
            }
            messages.advance_to(tick);
            if tick == 1 {
                assert!(messages.take_dialog_replies().is_empty());
            }
        }
        // 42a1f0 times out on N+1 and replies before closing the head.
        assert_eq!(messages.take_dialog_replies()[0].button, 0);
        messages.finish_dismiss(vec![]);
        assert!(messages.request().is_none());
        // 41d900 leaves the announcement visible at zero. Room entry is a
        // separate scheduled command (465330/451720), never a timeout callback.
        assert_eq!(presentation.countdown, 0);
        assert!(presentation.visible);
        assert_eq!(seconds, [0]);
        // Hiding the modal does not undo its earlier promotion (43c600).
        dispatch.show_message();
        assert_eq!(dispatch.advance(1), 1);
        advance(&mut presentation, true, false, |_, _| {
            panic!("zero countdown callback")
        })
        .unwrap();
    }

    #[test]
    fn promotions_keep_their_order_across_hidden_and_suppressed_passes() {
        let mut dispatch = Dispatch::default();
        dispatch.show_announcement();
        assert_eq!(dispatch.advance(4), 4);
        dispatch.show_message();
        assert_eq!(dispatch.advance(0), 0);
        assert_eq!(dispatch.advance(4), 5);
        // Re-showing a message already at the front does not revisit anything.
        dispatch.show_message();
        assert_eq!(dispatch.advance(1), 1);
        dispatch.show_announcement();
        assert_eq!(dispatch.advance(1), 1);
        dispatch.show_message();
        assert_eq!(dispatch.advance(1), 2);
        assert_eq!(dispatch.advance(1), 1);
    }
}

#[test]
#[ignore = "requires original auction announcement capture"]
fn matches_native_announcement() {
    let bytes = std::fs::read(crate::fixtures::path("NATIVE_AUCTION_ANNOUNCEMENT")).unwrap();
    struct Reader<'a>(&'a [u8]);
    impl<'a> Reader<'a> {
        fn take(&mut self, n: usize) -> &'a [u8] {
            let (a, b) = self.0.split_at(n);
            self.0 = b;
            a
        }
        fn word(&mut self) -> u32 {
            u32::from_le_bytes(self.take(4).try_into().unwrap())
        }
    }
    let mut r = Reader(&bytes);
    assert_eq!(r.take(8), b"MTAUAN01");
    assert_eq!(r.word(), 0x037f);
    let count = r.word();
    for case in 0..count {
        let exists = r.take(1)[0] != 0;
        let paused = r.take(1)[0] != 0;
        let mut state = Presentation {
            countdown: r.word(),
            announcement: [r.word(), r.word(), r.word()],
            countdown_sound: r.word(),
            countdown_last: r.word() as i32,
            ..Default::default()
        };
        let expected = r.take(24);
        let n = r.word();
        let trace: Vec<Vec<u32>> = (0..n)
            .map(|_| {
                let n = r.word();
                (0..n).map(|_| r.word()).collect()
            })
            .collect();
        let mut actual = vec![];
        advance(&mut state, exists, paused, |call, _| {
            actual.push(match call {
                Call::ReleaseSound(v) => vec![0, v],
                Call::CreateSound => vec![1],
                Call::Diagnostic(v) => vec![2, v],
                Call::ClearSeconds => vec![3],
                Call::WriteSeconds(v) => vec![4, v as u32],
            });
            Ok(0x12345)
        })
        .unwrap();
        assert_eq!(actual, trace, "case{case}");
        let actual: Vec<u8> = [
            state.countdown,
            state.announcement[0],
            state.announcement[1],
            state.announcement[2],
            state.countdown_sound,
            state.countdown_last as u32,
        ]
        .into_iter()
        .flat_map(u32::to_le_bytes)
        .collect();
        assert_eq!(actual, expected, "case{case}");
    }
    assert!(r.0.is_empty());
}
