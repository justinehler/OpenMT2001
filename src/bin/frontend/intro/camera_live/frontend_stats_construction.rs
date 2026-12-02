//! Secondary statistics screen. Embedded notices remain separate from the
//! nine allocated selectors, with supplied model names and image identities.
use super::super::super::visual_construction::{ImageRef, Visual};
use super::{frontend_text::*, typed_panel::*, *};

pub struct Resources<'a> {
    pub regions: [&'a str; 27],
    pub arrow_images: [[ImageRef; 4]; 2],
    pub separator: &'a [u8],
    pub empty: &'a [u8],
}
pub struct Player<'a> {
    pub name: &'a [u8],
    pub normal: ImageRef,
    pub hover: ImageRef,
}
#[derive(Clone, Copy)]
pub struct State {
    pub running: bool,
    pub network: bool,
    pub objective: i32,
    pub alternate_return: bool,
}
pub trait Host {
    fn mode(&mut self) -> Result<i32, String>;
    fn set_mode(&mut self, mode: i32) -> Result<(), String>;
    fn pause(&mut self, paused: bool) -> Result<(), String>;
    fn present(&mut self, id: PanelId) -> Result<(), String>;
}
pub struct Selector {
    pub visual: Visual,
    pub bounds: [f32; 4],
    pub shown: bool,
    pub rgb: Option<[u8; 3]>,
}
pub struct Statistics {
    pub owner: PanelOwner,
    pub notices: [RetainedText; 10],
    pub regions: [[f32; 4]; 27],
    pub selectors: Vec<Box<Selector>>,
    pub mode: i32,
    pub previous: i32,
    started: bool,
    failed: bool,
}
impl Statistics {
    pub fn begin(b: &mut Builder) -> Result<Self, String> {
        Ok(Self {
            owner: PanelOwner::bind(b, PanelId::Frontend(14), values::FRONTEND_STATS_SPAN, None)?,
            notices: std::array::from_fn(|_| RetainedText::new([0.; 4])),
            regions: [[0.; 4]; 27],
            selectors: Vec::new(),
            mode: 0,
            previous: 0,
            started: false,
            failed: false,
        })
    }
    pub fn layout(
        &mut self,
        b: &mut Builder,
        f: &mut Fonts,
        r: &Resources<'_>,
    ) -> Result<(), String> {
        if self.started {
            return Err("Statistics layout cannot replay".into());
        }
        self.started = true;
        let result = (|| {
            for (bounds, name) in self.regions.iter_mut().zip(r.regions) {
                *bounds = typed_panel::named(b, self.owner.id, name)?;
            }
            for (row, notice) in self.notices.iter_mut().enumerate() {
                notice.text.style440650(
                    values::FRONTEND_STATS_TEXT_STYLES[row],
                    values::PANEL_KEEP_STYLE_OFFSET,
                    values::PANEL_KEEP_STYLE_OFFSET,
                );
                notice.text.bounds = self.regions[values::FRONTEND_STATS_TEXT_REGIONS[row]];
                notice.text.extent440900(notice.text.bounds)?;
                notice
                    .text
                    .set_font(f, values::FRONTEND_STATS_TEXT_FONTS[row])?;
                notice.clear()?;
                notice.text.line_mode = 1;
                if let Some(id) = values::FRONTEND_STATS_TEXT_IDS[row] {
                    notice.identifier(f, id)?;
                } else {
                    notice.text.literal441770_unaligned(
                        f,
                        if row == 1 { r.separator } else { r.empty },
                        &mut notice.x,
                    )?;
                }
            }
            for key in 0..values::FRONTEND_STATS_SELECTOR_REGIONS.len() {
                let bounds = self.regions[values::FRONTEND_STATS_SELECTOR_REGIONS[key]];
                self.owner.child(key as u32);
                self.selectors.push(Box::new(Selector {
                    visual: Visual::normal_fields(),
                    bounds,
                    shown: true,
                    rgb: None,
                }));
                let selector = self.selectors.last_mut().unwrap();
                let v = &mut selector.visual;
                v.initialize442600(bounds)?;
                let images = if key == 1 || key == 2 {
                    r.arrow_images[key - 1]
                } else {
                    [ImageRef::Invalid; 4]
                };
                for (offset, image) in [0x300, 0x30c, 0x304, 0x308, 0x310, 0x348].into_iter().zip([
                    images[0],
                    images[1],
                    images[2],
                    images[3],
                    ImageRef::Invalid,
                    images[0],
                ]) {
                    v.images.insert(offset, image);
                }
                v.scalars.insert(0x13c, values::FRONTEND_ACTION_MODE);
                v.scalars.insert(0x33c, 0);
                if key == 0 {
                    v.caption_identifier442960(f, values::FRONTEND_STATS_OK)?;
                    selector.rgb = Some(values::FRONTEND_STATS_OK_RGB);
                } else {
                    v.caption_literal442a20(f, r.empty)?;
                }
                v.caption.extent440900(bounds)?;
                v.caption.set_font(
                    f,
                    if key == 0 {
                        values::FRONTEND_ACTION_FONT
                    } else {
                        values::FRONTEND_INFORMATION_FONT
                    },
                )?;
                v.caption.style440650(
                    values::PANEL_CENTER_STYLE,
                    values::PANEL_KEEP_STYLE_OFFSET,
                    values::PANEL_KEEP_STYLE_OFFSET,
                );
                if key >= values::FRONTEND_STATS_PLAYER_SELECTOR_START {
                    v.scalars.insert(0x338, 1);
                }
            }
            self.owner.finish_layout(b)
        })();
        self.failed = result.is_err();
        result
    }
    fn ready(&self) -> Result<(), String> {
        if self.failed {
            return Err("Statistics failed; no replay".into());
        }
        self.owner.require_registered()
    }
    pub fn register(&mut self, g: &mut PointerGroup) -> Result<(), String> {
        if self.failed {
            return Err("Statistics layout failed".into());
        }
        self.owner.register_in_group(g)
    }
    fn select_mode(&mut self, f: &mut Fonts, mode: i32) -> Result<(), String> {
        self.mode = if mode < 0 {
            values::FRONTEND_STATS_LAST_MODE
        } else if mode > values::FRONTEND_STATS_LAST_MODE {
            0
        } else {
            mode
        };
        let text = &mut self.notices[values::FRONTEND_STATS_MODE_NOTICE];
        text.clear()?;
        text.identifier(f, values::FRONTEND_STATS_MODE_IDS[self.mode as usize])
    }
    pub fn show(
        &mut self,
        f: &mut Fonts,
        players: &[Player<'_>],
        state: State,
        host: &mut impl Host,
    ) -> Result<(), String> {
        self.ready()?;
        let result = (|| {
            if !self.owner.begin_show()? {
                return Ok(());
            }
            for row in (0..values::FRONTEND_STATS_PLAYER_COUNT).rev() {
                self.selectors[row + values::FRONTEND_STATS_PLAYER_SELECTOR_START].shown = false;
                self.notices[row + values::FRONTEND_STATS_PLAYER_NOTICE_START].clear()?;
            }
            if players.len() > values::FRONTEND_STATS_PLAYER_COUNT {
                return Err("Statistics player count exceeds retained selectors".into());
            }
            for (row, player) in players.iter().enumerate().rev() {
                let selector =
                    &mut self.selectors[row + values::FRONTEND_STATS_PLAYER_SELECTOR_START];
                selector.shown = true;
                if selector.visual.scalars[&0x338] == 1 {
                    selector.visual.scalars.insert(0x336, 1);
                }
                for (offset, image) in [0x300, 0x348, 0x304, 0x308, 0x30c, 0x310].into_iter().zip([
                    player.normal,
                    player.normal,
                    player.hover,
                    ImageRef::Invalid,
                    player.normal,
                    player.hover,
                ]) {
                    selector.visual.images.insert(offset, image);
                }
                literal(
                    &mut self.notices[row + values::FRONTEND_STATS_PLAYER_NOTICE_START],
                    f,
                    player.name,
                )?;
            }
            self.select_mode(
                f,
                match state.objective {
                    1 | 2 if !state.running => values::FRONTEND_STATS_LAST_MODE,
                    3 => 4,
                    4 | 5 => 1,
                    6 => 0,
                    _ => 2,
                },
            )?;
            if state.running && host.mode()? != values::FRONTEND_STATS_GAME_MODE {
                self.previous = host.mode()?;
                host.set_mode(values::FRONTEND_STATS_GAME_MODE)?;
                if !state.network {
                    host.pause(true)?;
                }
            }
            self.owner.finish_show();
            Ok(())
        })();
        self.failed = result.is_err();
        result
    }
    pub fn hide(&mut self, g: &mut PointerGroup) -> Result<(), String> {
        self.ready()?;
        self.owner.hide(g).map(|_| ())
    }
    pub fn reset(&mut self) -> Result<(), String> {
        self.ready()?;
        self.owner.events.push(ConstructionEvent::Reset);
        Ok(())
    }
    pub fn event(
        &mut self,
        code: u32,
        action: u32,
        f: &mut Fonts,
        state: State,
        host: &mut impl Host,
        g: &mut PointerGroup,
    ) -> Result<(), String> {
        self.ready()?;
        let result = (|| {
            if code != values::FRONTEND_CLICK_EVENT {
                return Ok(());
            }
            let extended = !state.running && matches!(state.objective, 1 | 2);
            match action {
                2 => {
                    let next = self.mode + 1;
                    self.select_mode(
                        f,
                        if !extended && next == values::FRONTEND_STATS_LAST_MODE {
                            0
                        } else {
                            next
                        },
                    )?;
                }
                1 => {
                    let previous = self.mode - 1;
                    self.select_mode(
                        f,
                        if !extended && self.mode == 0 {
                            values::FRONTEND_STATS_LAST_MODE - 1
                        } else {
                            previous
                        },
                    )?;
                }
                0 => {
                    self.hide(g)?;
                    if state.running {
                        host.set_mode(self.previous)?;
                        if !state.network {
                            host.pause(false)?;
                        }
                    } else {
                        host.present(PanelId::Frontend(if state.alternate_return {
                            9
                        } else {
                            4
                        }))?;
                    }
                }
                _ => (),
            }
            Ok(())
        })();
        self.failed = result.is_err();
        result
    }
}
impl Secondary {
    pub fn statistics(&self) -> Option<&Statistics> {
        self.statistics.as_ref()
    }
    pub fn construct_statistics(&mut self, f: &mut Fonts, r: &Resources<'_>) -> Result<(), String> {
        self.admit(14)?;
        let result = (|| {
            self.statistics = Some(Statistics::begin(&mut self.builder)?);
            let p = self.statistics.as_mut().unwrap();
            p.layout(&mut self.builder, f, r)?;
            Self::register(&mut self.group, &mut p.owner)
        })();
        self.failed = result.is_err();
        result
    }
    pub fn show_statistics(
        &mut self,
        f: &mut Fonts,
        players: &[Player<'_>],
        state: State,
        host: &mut impl Host,
    ) -> Result<(), String> {
        if self.failed {
            return Err("Secondary failed".into());
        }
        let result = self
            .statistics
            .as_mut()
            .ok_or("Statistics absent")?
            .show(f, players, state, host);
        if result.is_err() {
            self.failed = true;
        }
        result
    }
    pub fn hide_statistics(&mut self) -> Result<(), String> {
        if self.failed {
            return Err("Secondary failed".into());
        }
        self.statistics
            .as_mut()
            .ok_or("Statistics absent")?
            .hide(&mut self.group)
    }
    pub fn reset_statistics(&mut self) -> Result<(), String> {
        if self.failed {
            return Err("Secondary failed".into());
        }
        self.statistics.as_mut().ok_or("Statistics absent")?.reset()
    }
    pub fn statistics_event(
        &mut self,
        code: u32,
        action: u32,
        f: &mut Fonts,
        state: State,
        host: &mut impl Host,
    ) -> Result<(), String> {
        if self.failed {
            return Err("Secondary failed".into());
        }
        let result = self.statistics.as_mut().ok_or("Statistics absent")?.event(
            code,
            action,
            f,
            state,
            host,
            &mut self.group,
        );
        if result.is_err() {
            self.failed = true;
        }
        result
    }
}
#[cfg(test)]
mod tests {
    use super::super::super::frontend_test_support as fixture;
    use super::*;
    #[derive(Default)]
    struct Effects {
        calls: Vec<String>,
        mode: i32,
        fail: bool,
    }
    impl Host for Effects {
        fn mode(&mut self) -> Result<i32, String> {
            self.calls.push("query".into());
            Ok(self.mode)
        }
        fn set_mode(&mut self, mode: i32) -> Result<(), String> {
            self.calls.push(format!("mode {mode}"));
            if self.fail {
                return Err("authored mode failure".into());
            }
            self.mode = mode;
            Ok(())
        }
        fn pause(&mut self, p: bool) -> Result<(), String> {
            self.calls.push(format!("pause {p}"));
            Ok(())
        }
        fn present(&mut self, p: PanelId) -> Result<(), String> {
            self.calls.push(format!("present {p:?}"));
            Ok(())
        }
    }
    fn resources() -> Resources<'static> {
        Resources {
            regions: ["main"; 27],
            arrow_images: [[ImageRef::Null; 4], [ImageRef::Invalid; 4]],
            separator: b"Ax",
            empty: b"",
        }
    }
    fn state() -> State {
        State {
            running: true,
            network: false,
            objective: 17,
            alternate_return: false,
        }
    }
    fn setup() -> (Builder, Statistics, Fonts, PointerGroup) {
        let mut b = fixture::builder(14, &[]);
        let mut p = Statistics::begin(&mut b).unwrap();
        let mut f = fixture::fonts();
        p.layout(&mut b, &mut f, &resources()).unwrap();
        let mut g = fixture::group(14);
        p.register(&mut g).unwrap();
        (b, p, f, g)
    }
    #[test]
    fn statistics_retains_embedded_notices_and_nine_selector_order() {
        let (mut b, mut p, mut f, mut g) = setup();
        assert_eq!(
            p.owner.events,
            std::iter::once(ConstructionEvent::Bound)
                .chain((0..9).map(ConstructionEvent::Child))
                .chain([
                    ConstructionEvent::LayoutReturned,
                    ConstructionEvent::Registered
                ])
                .collect::<Vec<_>>()
        );
        assert_eq!(p.notices.len(), 10);
        assert_eq!(g.links.head, Some(PanelId::Frontend(14)));
        assert!(p.notices[0].text.group.count > 0);
        assert!(p.selectors[0].visual.scalars.contains_key(&0x2f4));
        assert!(!p.selectors[1].visual.scalars.contains_key(&0x2f4));
        let embedded = &p.notices[0] as *const RetainedText;
        let visual = &*p.selectors[2] as *const Selector;
        let bytes = p.notices[0].text.group.bytes.clone();
        let mut h = Effects {
            mode: 17,
            ..Default::default()
        };
        p.show(
            &mut f,
            &[Player {
                name: b"Cobalt",
                normal: ImageRef::Null,
                hover: ImageRef::Invalid,
            }],
            state(),
            &mut h,
        )
        .unwrap();
        assert_eq!(h.calls, ["query", "query", "mode 4", "pause true"]);
        assert!(p.selectors[values::FRONTEND_STATS_PLAYER_SELECTOR_START].shown);
        assert!(!p.selectors.last().unwrap().shown);
        p.hide(&mut g).unwrap();
        p.reset().unwrap();
        assert_eq!(embedded, &p.notices[0] as *const RetainedText);
        assert_eq!(visual, &*p.selectors[2] as *const Selector);
        assert_eq!(bytes, p.notices[0].text.group.bytes);
        assert!(p.layout(&mut b, &mut f, &resources()).is_err());
    }
    #[test]
    fn statistics_mode_switch_and_close_restore_the_actual_previous_mode() {
        let (_, mut p, mut f, mut g) = setup();
        let mut h = Effects {
            mode: 23,
            ..Default::default()
        };
        p.show(&mut f, &[], state(), &mut h).unwrap();
        let old = p.mode;
        p.event(12, 2, &mut f, state(), &mut h, &mut g).unwrap();
        assert_eq!(p.mode, old + 1);
        p.event(12, 1, &mut f, state(), &mut h, &mut g).unwrap();
        assert_eq!(p.mode, old);
        p.event(12, 0, &mut f, state(), &mut h, &mut g).unwrap();
        assert_eq!(h.calls.last(), Some(&"pause false".to_string()));
        assert_eq!(h.mode, 23);
        assert_eq!(p.owner.panel.requested, 0);
    }
    #[test]
    fn statistics_failure_retains_show_prefix_and_prevents_replay() {
        let (_, mut p, mut f, _) = setup();
        let mut h = Effects {
            mode: 31,
            fail: true,
            ..Default::default()
        };
        assert!(p.show(&mut f, &[], state(), &mut h).is_err());
        assert_eq!(p.owner.panel.requested, 1);
        assert_eq!(p.owner.panel.moving, 1);
        let calls = h.calls.clone();
        assert!(p.show(&mut f, &[], state(), &mut h).is_err());
        assert!(p.reset().is_err());
        assert_eq!(calls, h.calls);
        let mut b = fixture::builder(14, &[]);
        let mut p = Statistics::begin(&mut b).unwrap();
        let mut f = fixture::fonts();
        f.fonts.remove(&4);
        assert!(p.layout(&mut b, &mut f, &resources()).is_err());
        assert!(p.selectors.is_empty());
        assert!(p.register(&mut fixture::group(14)).is_err());
        assert!(
            p.layout(&mut b, &mut fixture::fonts(), &resources())
                .is_err()
        );
    }
    #[test]
    fn containing_statistics_rejects_skipped_slots_then_retains_real_owner() {
        let mut s = super::super::tests::secondary();
        let mut f = fixture::fonts();
        assert!(s.construct_statistics(&mut f, &resources()).is_err());
        assert!(s.statistics().is_none());
        s.group = fixture::group(14);
        s.construct_statistics(&mut f, &resources()).unwrap();
        s.show_statistics(
            &mut f,
            &[],
            state(),
            &mut Effects {
                mode: 19,
                ..Default::default()
            },
        )
        .unwrap();
        s.hide_statistics().unwrap();
        s.reset_statistics().unwrap();
        assert!(s.construct_statistics(&mut f, &resources()).is_err());
        assert!(s.require_complete().is_err());
    }
}
