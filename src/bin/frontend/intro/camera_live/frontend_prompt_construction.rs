//! Secondary17 is another real instance of the shared modal subtype. It moves
//! no Primary owner and borrows no Primary mutable graph or model descriptor.
use super::super::super::visual_construction::ImageRef;
use super::super::primary_construction::prompt_construction::Prompt;
pub use super::super::primary_construction::prompt_construction::{Host, InitialText};
use super::*;
pub struct Modal {
    pub prompt: Prompt,
}
impl Modal {
    pub fn begin(b: &mut Builder) -> Result<Self, String> {
        Ok(Self {
            prompt: Prompt::begin_for(b, PanelId::Frontend(17))?,
        })
    }
    pub fn layout(
        &mut self,
        b: &mut Builder,
        f: &mut Fonts,
        images: [ImageRef; 3],
        text: InitialText<'_>,
        host: &mut impl Host,
    ) -> Result<(), String> {
        self.prompt.layout(b, f, images, text, host)
    }
    pub fn register(&mut self, g: &mut PointerGroup) -> Result<(), String> {
        self.prompt.owner.register_in_group(g)
    }
}
impl Secondary {
    pub fn frontend_prompt(&self) -> Option<&Prompt> {
        self.frontend_prompt.as_ref().map(|p| &p.prompt)
    }
    pub fn construct_frontend_prompt(
        &mut self,
        f: &mut Fonts,
        images: [ImageRef; 3],
        text: InitialText<'_>,
        host: &mut impl Host,
    ) -> Result<(), String> {
        self.admit(17)?;
        let result = (|| {
            self.frontend_prompt = Some(Modal::begin(&mut self.builder)?);
            let p = self.frontend_prompt.as_mut().unwrap();
            p.layout(&mut self.builder, f, images, text, host)?;
            Self::register(&mut self.group, &mut p.prompt.owner)
        })();
        self.failed = result.is_err();
        result
    }
    pub fn show_frontend_prompt(
        &mut self,
        f: &mut Fonts,
        in_game: bool,
        host: &mut impl Host,
    ) -> Result<(), String> {
        if self.failed {
            return Err("Secondary failed".into());
        }
        let result = self
            .frontend_prompt
            .as_mut()
            .ok_or("Secondary prompt absent")?
            .prompt
            .show(f, in_game, host);
        if result.is_err() {
            self.failed = true;
        }
        result
    }
    pub fn hide_frontend_prompt(
        &mut self,
        f: &mut Fonts,
        in_game: bool,
        host: &mut impl Host,
    ) -> Result<(), String> {
        if self.failed {
            return Err("Secondary failed".into());
        }
        let result = self
            .frontend_prompt
            .as_mut()
            .ok_or("Secondary prompt absent")?
            .prompt
            .hide(&mut self.group, f, in_game, host);
        if result.is_err() {
            self.failed = true;
        }
        result
    }
    pub fn reset_frontend_prompt(&mut self) -> Result<(), String> {
        if self.failed {
            return Err("Secondary failed".into());
        }
        let result = self
            .frontend_prompt
            .as_mut()
            .ok_or("Secondary prompt absent")?
            .prompt
            .reset();
        if result.is_err() {
            self.failed = true;
        }
        result
    }
    pub fn frontend_prompt_event(
        &mut self,
        code: u32,
        action: u32,
        keys: [bool; 2],
        old_keys: [bool; 2],
        f: &mut Fonts,
        in_game: bool,
        host: &mut impl Host,
    ) -> Result<(), String> {
        if self.failed {
            return Err("Secondary failed".into());
        }
        let result = self
            .frontend_prompt
            .as_mut()
            .ok_or("Secondary prompt absent")?
            .prompt
            .event(
                code,
                action,
                keys,
                old_keys,
                &mut self.group,
                f,
                in_game,
                host,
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
    use crate::intro::camera_live::ui_graph::WidgetKind;
    #[derive(Default)]
    struct Effects {
        calls: Vec<String>,
        fail_gap: bool,
    }
    impl Host for Effects {
        fn setup_gap_write(&mut self, row: usize, _: i8) -> Result<(), String> {
            self.calls.push(format!("gap {row}"));
            if self.fail_gap {
                Err("authored containing write failure".into())
            } else {
                Ok(())
            }
        }
        fn publish_buttons(&mut self, buttons: [WidgetId; 3]) -> Result<(), String> {
            assert!(buttons.iter().all(|id| id.panel == PanelId::Frontend(17)));
            assert_eq!(
                buttons.map(|id| id.kind),
                [
                    WidgetKind::FrontendChild(0),
                    WidgetKind::FrontendChild(1),
                    WidgetKind::FrontendChild(2)
                ]
            );
            self.calls.push("aliases".into());
            Ok(())
        }
        fn button_dimensions(&mut self) -> Result<[i32; 2], String> {
            self.calls.push("dimensions".into());
            Ok([13, 9])
        }
        fn disable_controls(&mut self) -> Result<(), String> {
            self.calls.push("disable".into());
            Ok(())
        }
        fn enable_control_tree(&mut self, key: u32) -> Result<(), String> {
            self.calls.push(format!("enable {key}"));
            Ok(())
        }
        fn restore_controls(&mut self) -> Result<(), String> {
            self.calls.push("restore".into());
            Ok(())
        }
        fn finish_auction_ui(&mut self) -> Result<(), String> {
            self.calls.push("finish".into());
            Ok(())
        }
        fn reply(&mut self, callback: u64, key: u32, context: u32) -> Result<(), String> {
            self.calls.push(format!("reply {callback} {key} {context}"));
            Ok(())
        }
        fn dismiss_context(&mut self, context: u32) -> Result<(), String> {
            self.calls.push(format!("dismiss {context}"));
            Ok(())
        }
    }
    fn text() -> InitialText<'static> {
        InitialText {
            title: b"Ax",
            body: b"By",
            button: b"Cz",
        }
    }
    fn setup() -> (Builder, Modal, Fonts, PointerGroup, Effects) {
        let mut b = fixture::builder(
            17,
            &[
                "PROMPT_MAIN_BACKING",
                "PROMPT_TITLE_AREA",
                "PROMPT_PORTRAIT",
            ],
        );
        let mut p = Modal::begin(&mut b).unwrap();
        let mut f = fixture::fonts();
        let mut h = Effects::default();
        p.layout(&mut b, &mut f, [ImageRef::Null; 3], text(), &mut h)
            .unwrap();
        let mut g = fixture::group(17);
        p.register(&mut g).unwrap();
        (b, p, f, g, h)
    }
    #[test]
    fn frontend_prompt_retains_four_records_reverse_buttons_and_slot() {
        let (mut b, mut p, mut f, mut g, mut h) = setup();
        assert_eq!(g.links.head, Some(PanelId::Frontend(17)));
        assert_eq!(p.prompt.owner.panel.group, Group::Secondary);
        assert_eq!(
            p.prompt
                .owner
                .panel
                .children
                .iter()
                .map(|id| id.kind)
                .collect::<Vec<_>>(),
            values::PROMPT_BUTTON_KEYS
                .into_iter()
                .map(WidgetKind::FrontendChild)
                .collect::<Vec<_>>()
        );
        assert_eq!(p.prompt.records.len(), 4);
        assert!(p.prompt.records.iter().all(|r| r.text_count == 2));
        let label = &p.prompt.records[0].labels[0] as *const _;
        p.prompt.show(&mut f, false, &mut h).unwrap();
        p.prompt.hide(&mut g, &mut f, false, &mut h).unwrap();
        p.prompt.reset().unwrap();
        assert_eq!(label, &p.prompt.records[0].labels[0] as *const _);
        assert!(
            p.layout(&mut b, &mut f, [ImageRef::Null; 3], text(), &mut h)
                .is_err()
        );
    }
    #[test]
    fn frontend_prompt_event_replies_before_context_dismissal() {
        let (_, mut p, mut f, mut g, mut h) = setup();
        p.prompt.show(&mut f, false, &mut h).unwrap();
        let head = p.prompt.head.unwrap();
        p.prompt.records[head].callback = Some(71);
        p.prompt.records[head].context = 53;
        h.calls.clear();
        p.prompt
            .event(12, 0, [false; 2], [false; 2], &mut g, &mut f, false, &mut h)
            .unwrap();
        assert_eq!(h.calls, ["reply 71 0 53", "dismiss 53"]);
        assert!(p.prompt.head.is_none());
    }
    #[test]
    fn frontend_prompt_partial_gap_failure_cannot_register_or_replay() {
        let mut b = fixture::builder(
            17,
            &[
                "PROMPT_MAIN_BACKING",
                "PROMPT_TITLE_AREA",
                "PROMPT_PORTRAIT",
            ],
        );
        let mut p = Modal::begin(&mut b).unwrap();
        let mut f = fixture::fonts();
        let mut h = Effects {
            fail_gap: true,
            ..Default::default()
        };
        assert!(
            p.layout(&mut b, &mut f, [ImageRef::Null; 3], text(), &mut h)
                .is_err()
        );
        assert_eq!(p.prompt.records[0].text_count, 2);
        assert!(p.prompt.buttons.is_empty());
        assert!(p.register(&mut fixture::group(17)).is_err());
        assert!(
            p.layout(&mut b, &mut f, [ImageRef::Null; 3], text(), &mut h)
                .is_err()
        );
    }
    #[test]
    fn containing_secondary_prompt_rejects_skips_and_retains_failed_owner() {
        let mut s = super::super::tests::secondary();
        let mut f = fixture::fonts();
        let mut h = Effects::default();
        assert!(
            s.construct_frontend_prompt(&mut f, [ImageRef::Null; 3], text(), &mut h)
                .is_err()
        );
        assert!(s.frontend_prompt().is_none());
        s.group = fixture::group(17);
        let model = s
            .builder
            .resources
            .models
            .get_mut(&PanelId::Frontend(17))
            .unwrap();
        for name in [
            "PROMPT_MAIN_BACKING",
            "PROMPT_TITLE_AREA",
            "PROMPT_PORTRAIT",
        ] {
            let mut record = [0; 35];
            record[..name.len()].copy_from_slice(name.as_bytes());
            record[33] = 1;
            model.records35.push(record);
        }
        s.construct_frontend_prompt(&mut f, [ImageRef::Null; 3], text(), &mut h)
            .unwrap();
        s.show_frontend_prompt(&mut f, false, &mut h).unwrap();
        s.hide_frontend_prompt(&mut f, false, &mut h).unwrap();
        s.reset_frontend_prompt().unwrap();
        assert!(
            s.construct_frontend_prompt(&mut f, [ImageRef::Null; 3], text(), &mut h)
                .is_err()
        );
        assert!(s.require_complete().is_err());
    }
}
