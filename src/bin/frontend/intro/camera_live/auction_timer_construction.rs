//! Auction(1) retains the countdown and embedded title/seconds Text owners.
use super::typed_panel::{ConstructionEvent, PanelOwner, RetainedText, named};
use super::*;
use openmt2001::{
    auction_controls::{TimerCall, TurnTimer},
    gameplay_values::panels as values,
};
pub trait Host {
    fn stop_sound(&mut self, sound: u32) -> Result<(), String>;
    fn counter_sound(&mut self) -> Result<u32, String>;
    fn seconds_text(&mut self, seconds: i32) -> Result<Vec<u8>, String>;
    fn status_text(&mut self, no_sale: bool) -> Result<Vec<u8>, String>;
}
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Event {
    Embedded(u8),
    Title,
    Seconds,
}
pub struct TimerPanel {
    pub owner: PanelOwner,
    pub title: RetainedText,
    pub seconds: RetainedText,
    pub backing: [f32; 4],
    pub timer: TurnTimer,
    pub events: Vec<Event>,
    started: bool,
    failed: bool,
}
impl TimerPanel {
    fn begin(builder: &mut Builder) -> Result<Self, String> {
        Ok(Self {
            owner: PanelOwner::bind(builder, PanelId::Auction(1), 0x6fc, None)?,
            title: RetainedText::new([0.; 4]),
            seconds: RetainedText::new([0.; 4]),
            backing: [0.; 4],
            // Sound/display are the untouched static preimages before show.
            timer: TurnTimer {
                remaining: 0,
                sound: 0,
                last: 0,
            },
            events: vec![Event::Embedded(0), Event::Embedded(1)],
            started: false,
            failed: false,
        })
    }
    fn layout(&mut self, builder: &mut Builder, fonts: &mut Fonts) -> Result<(), String> {
        if self.started {
            return Err("Auction timer layout cannot replay".into());
        }
        self.started = true;
        let result = (|| {
            self.title.text.style440650(
                values::PANEL_CENTER_STYLE,
                values::PANEL_KEEP_STYLE_OFFSET,
                values::PANEL_KEEP_STYLE_OFFSET,
            );
            self.title.text.extent440900(named(
                builder,
                self.owner.id,
                "AUCTION_TIMER_TITLE_LABEL",
            )?)?;
            self.title
                .text
                .set_font(fonts, values::AUCTION_LABEL_FONT)?;
            self.title.clear()?;
            self.title.identifier(fonts, values::AUCTION_TIMER_TITLE)?;
            self.events.push(Event::Title);
            self.seconds.text.style440650(
                values::PANEL_CENTER_STYLE,
                values::PANEL_KEEP_STYLE_OFFSET,
                values::PANEL_KEEP_STYLE_OFFSET,
            );
            self.seconds.text.extent440900(named(
                builder,
                self.owner.id,
                "AUCTION_TIMER_TIMER_AREA",
            )?)?;
            self.seconds
                .text
                .set_font(fonts, values::AUCTION_TIMER_FONT)?;
            self.seconds.clear()?;
            self.events.push(Event::Seconds);
            self.timer.remaining = values::AUCTION_TURN_TICKS;
            self.backing = named(builder, self.owner.id, "AUCTION_TIMER_BACKING")?;
            self.owner.finish_layout(builder)
        })();
        self.failed = result.is_err();
        result
    }
    fn ready(&self) -> Result<(), String> {
        if self.failed {
            return Err("Auction timer failed; no replay".into());
        }
        self.owner.require_registered()
    }
    pub fn set_remaining(&mut self, ticks: u32) -> Result<(), String> {
        self.ready()?;
        self.timer.remaining = ticks;
        Ok(())
    }
    pub fn show(&mut self) -> Result<(), String> {
        self.ready()?;
        if self.owner.begin_show()? {
            self.timer.sound = 0;
            self.timer.last = -1;
            self.owner.finish_show();
        }
        Ok(())
    }
    pub fn hide(&mut self, group: &mut PointerGroup) -> Result<(), String> {
        self.ready()?;
        self.owner.hide(group)?;
        Ok(())
    }
    /// Source clear-selection and clear-layout return without timer mutation.
    pub fn reset(&mut self) -> Result<(), String> {
        self.ready()?;
        self.owner.events.push(ConstructionEvent::Reset);
        Ok(())
    }
    pub fn event(
        &mut self,
        code: u32,
        current: u32,
        player: u8,
        winner: u32,
        no_sale: bool,
        fonts: &mut Fonts,
        host: &mut impl Host,
    ) -> Result<(), String> {
        self.ready()?;
        if code != 1 || !self.owner.panel.body() || self.owner.panel.block34c != 0 {
            return Ok(());
        }
        let text = &mut self.seconds;
        let result = self.timer.tick(current, player, winner, no_sale, |call| {
            match call {
                TimerCall::ReleaseSound(sound) => {
                    host.stop_sound(sound)?;
                }
                TimerCall::CreateSound => return host.counter_sound(),
                TimerCall::ClearText => {
                    text.clear()?;
                }
                TimerCall::WriteSeconds(seconds) => {
                    let bytes = host.seconds_text(seconds)?;
                    text.text
                        .literal441770_unaligned(fonts, &bytes, &mut text.x)?;
                }
                TimerCall::Label { no_sale } => {
                    text.clear()?;
                    let bytes = host.status_text(no_sale)?;
                    text.text
                        .literal441770_unaligned(fonts, &bytes, &mut text.x)?;
                }
            }
            Ok(0)
        });
        self.failed = result.is_err();
        result
    }
}
impl Tertiary {
    pub fn construct_timer(&mut self, fonts: &mut Fonts) -> Result<(), String> {
        self.require_next(PanelId::Auction(1))?;
        if self.timer.is_some() {
            return Err("Auction timer already retained".into());
        }
        let result = (|| {
            self.timer = Some(TimerPanel::begin(&mut self.builder)?);
            self.timer
                .as_mut()
                .unwrap()
                .layout(&mut self.builder, fonts)?;
            let mut panel = self.timer.take().unwrap();
            let result = self.register(&mut panel.owner);
            self.timer = Some(panel);
            result
        })();
        self.failed = result.is_err();
        result
    }
}
#[cfg(test)]
mod tests {
    use super::super::tests::{fonts, tertiary, through_bid};
    use super::*;
    #[derive(Default)]
    struct Services {
        log: Vec<String>,
        fail_sound: bool,
    }
    impl Host for Services {
        fn stop_sound(&mut self, sound: u32) -> Result<(), String> {
            self.log.push(format!("stop:{sound}"));
            Ok(())
        }
        fn counter_sound(&mut self) -> Result<u32, String> {
            self.log.push("play".into());
            if self.fail_sound {
                Err("authored sound failure".into())
            } else {
                Ok(91)
            }
        }
        fn seconds_text(&mut self, seconds: i32) -> Result<Vec<u8>, String> {
            self.log.push(format!("seconds:{seconds}"));
            Ok(format!("T{seconds}").into_bytes())
        }
        fn status_text(&mut self, no_sale: bool) -> Result<Vec<u8>, String> {
            self.log.push(format!("status:{no_sale}"));
            Ok(if no_sale {
                b"Away".to_vec()
            } else {
                b"Here".to_vec()
            })
        }
    }
    #[test]
    fn timer_retains_embedded_order_and_sixth_registration() {
        let (mut t, mut f) = (tertiary(), fonts());
        assert!(t.construct_timer(&mut f).is_err());
        through_bid(&mut t, &mut f);
        t.construct_timer(&mut f).unwrap();
        assert_eq!(t.group.links.len(), 6);
        assert_eq!(t.group.links.head, Some(PanelId::Auction(1)));
        let q = t.timer.as_mut().unwrap();
        assert_eq!(
            q.owner.descriptor,
            DescriptorIdentity::Archive(PanelId::Auction(1))
        );
        assert!(q.owner.panel.children.is_empty());
        assert_eq!(
            q.events,
            vec![
                Event::Embedded(0),
                Event::Embedded(1),
                Event::Title,
                Event::Seconds
            ]
        );
        assert_eq!(q.title.text.group.row(0).unwrap(), [1]);
        assert_eq!(q.seconds.text.group.count, 0);
        assert_eq!(q.timer.remaining, values::AUCTION_TURN_TICKS);
        assert_eq!(q.timer.last, 0);
        let pointers = (&q.title as *const _, &q.seconds as *const _);
        let mut host = Services::default();
        q.event(1, 4, 4, u32::MAX, false, &mut f, &mut host)
            .unwrap();
        assert!(host.log.is_empty());
        q.set_remaining(121).unwrap();
        q.show().unwrap();
        assert_eq!(q.timer.remaining, 121);
        assert_eq!(q.timer.last, -1);
        q.owner.panel.moving = 0;
        q.timer.sound = 17;
        q.event(1, 4, 4, u32::MAX, false, &mut f, &mut host)
            .unwrap();
        assert_eq!(host.log, vec!["stop:17", "play", "seconds:2"]);
        assert_eq!(q.timer.remaining, 120);
        assert_eq!(q.seconds.text.group.row(0).unwrap(), f.map(b"T2").unwrap());
        host.log.clear();
        q.event(1, 8, 4, u32::MAX, true, &mut f, &mut host).unwrap();
        assert_eq!(host.log, vec!["status:true"]);
        assert_eq!(
            q.seconds.text.group.row(0).unwrap(),
            f.map(b"Away").unwrap()
        );
        let timer = q.timer.clone();
        q.hide(&mut t.group).unwrap();
        q.reset().unwrap();
        assert_eq!(q.timer, timer);
        assert_eq!(pointers, (&q.title as *const _, &q.seconds as *const _));
        assert!(t.construct_timer(&mut f).is_err());
        assert!(t.require_complete().is_err());
    }
    #[test]
    fn timer_layout_and_sound_failure_keep_reached_state_without_replay() {
        let (mut t, mut f) = (tertiary(), fonts());
        through_bid(&mut t, &mut f);
        f.fonts.remove(&values::AUCTION_TIMER_FONT);
        assert!(t.construct_timer(&mut f).is_err());
        let q = t.timer.as_ref().unwrap();
        assert_eq!(q.title.text.group.row(0).unwrap(), [1]);
        assert!(!q.owner.layout_complete());
        assert_eq!(t.group.links.len(), 5);
        assert!(t.failed());
        let (mut t, mut f) = (tertiary(), fonts());
        through_bid(&mut t, &mut f);
        t.construct_timer(&mut f).unwrap();
        let q = t.timer.as_mut().unwrap();
        q.show().unwrap();
        q.owner.panel.moving = 0;
        q.set_remaining(121).unwrap();
        q.timer.sound = 17;
        let mut host = Services {
            fail_sound: true,
            ..Default::default()
        };
        assert!(
            q.event(1, 4, 4, u32::MAX, false, &mut f, &mut host)
                .is_err()
        );
        assert_eq!(q.timer.remaining, 120);
        assert_eq!(q.timer.sound, 0);
        assert_eq!(q.timer.last, -1);
        assert_eq!(host.log, vec!["stop:17", "play"]);
        assert!(
            q.event(1, 4, 4, u32::MAX, false, &mut f, &mut host)
                .is_err()
        );
        assert_eq!(host.log, vec!["stop:17", "play"]);
        assert!(q.reset().is_err());
    }
}
