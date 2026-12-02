//! Source-owned console layout, group-dimming wrapper and submitted-input path.
use super::typed_panel::{self, InputControl, PanelOwner, RetainedText};
use crate::intro::camera_live::{
    case_zero_text::Fonts,
    primitive_factory::Builder,
    ui_graph::{Panel, PanelId, PointerGroup},
};
use openmt2001::gameplay_values::panel_notices as values;

pub const ID: PanelId = PanelId::OtherPrimary(15);
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Phase {
    Bound,
    Layout,
    Ready,
    Failed,
}
pub(super) const OUTPUT_REGION: &str = "P_CONSOLE_MAIN_WINDOW";
pub(super) const INPUT_REGION: &str = "P_CONSOLE_INPUT_WINDOW";

/// Text is borrowed from the player's resource owner, including version-specific
/// build stamps. No original console strings or command names live in this module.
pub struct Resources {
    pub build_time: Vec<u8>,
    pub build_date: Vec<u8>,
    pub cursor: Vec<u8>,
    pub height_sample: Vec<u8>,
    pub space: Vec<u8>,
}
/// The containing group retains one shared counter across all modal wrappers.
pub struct Dimming {
    pub depth: u32,
}
impl Dimming {
    pub fn after_constructor() -> Self {
        Self { depth: 0 }
    }
}
pub trait OtherPanels {
    fn panel_mut(&mut self, id: PanelId) -> Result<&mut Panel, String>;
}
/// Commands and error text belong to the actual caller's registry/resources.
pub trait Commands {
    fn count(&self) -> usize;
    fn name(&self, index: usize) -> Result<&[u8], String>;
    fn has_callback(&self, index: usize) -> Result<bool, String>;
    fn invoke(&mut self, index: usize, arguments: &[u8]) -> Result<(), String>;
    fn unknown_text(&mut self, token: &[u8]) -> Result<Vec<u8>, String>;
    fn error_dialog(&mut self, text: &[u8]) -> Result<(), String>;
}
pub struct LogRow {
    pub bytes: Vec<u8>,
    pub style: u8,
}
pub struct Console {
    pub owner: PanelOwner,
    pub output: RetainedText,
    pub stamp: RetainedText,
    pub input: Option<Box<InputControl>>,
    pub keyboard_input: Vec<u8>,
    pub keyboard_length: usize,
    pub history: Box<[LogRow; values::CONSOLE_HISTORY_ROWS]>,
    pub history_first: usize,
    pub history_next: usize,
    pub scrolling: u8,
    pub notice_gate: u8,
    pub dialog_enabled: u8,
    pub visible: u8,
    resources: Resources,
    phase: Phase,
}
impl super::Primary {
    pub fn console(&self) -> Option<&Console> {
        self.console.as_ref()
    }
    pub fn console_mut(&mut self) -> Option<&mut Console> {
        self.console.as_mut()
    }
    pub fn construct_console(
        &mut self,
        fonts: &mut Fonts,
        resources: Resources,
    ) -> Result<(), String> {
        if self.phase == super::Phase::Failed
            || self.console.is_some()
            || self
                .group
                .as_ref()
                .and_then(|g| crate::intro::camera_live::registration::PRIMARY.get(g.links.len()))
                .map(|e| e.id)
                != Some(ID)
        {
            return Err("Console requires its exact next Primary slot".into());
        }
        let result = (|| {
            self.console = Some(Console::begin(&mut self.builder, resources)?);
            let console = self.console.as_mut().unwrap();
            console.layout(&mut self.builder, fonts)?;
            self.group.as_mut().unwrap().links.register(ID)?;
            console.owner.mark_registered()
        })();
        if result.is_err() {
            self.phase = super::Phase::Failed;
        }
        result
    }
}
impl Console {
    pub fn begin(builder: &mut Builder, resources: Resources) -> Result<Self, String> {
        let output = RetainedText::new([0.; 4]);
        let stamp = RetainedText::new([0.; 4]);
        let keyboard_input = resources.cursor.clone();
        let history = Box::new(std::array::from_fn(|_| LogRow {
            bytes: Vec::new(),
            style: 0,
        }));
        let owner = PanelOwner::bind(builder, ID, 0x2624, None)?;
        Ok(Self {
            owner,
            output,
            stamp,
            input: None,
            keyboard_input,
            keyboard_length: 0,
            history,
            history_first: 0,
            history_next: 0,
            scrolling: 0,
            notice_gate: 0,
            dialog_enabled: 0,
            visible: 0,
            resources,
            phase: Phase::Bound,
        })
    }
    pub fn phase(&self) -> Phase {
        self.phase
    }
    pub fn layout(&mut self, builder: &mut Builder, fonts: &mut Fonts) -> Result<(), String> {
        if self.phase != Phase::Bound {
            return Err("Console layout cannot replay".into());
        }
        self.phase = Phase::Layout;
        let result = self.layout_inner(builder, fonts);
        self.phase = if result.is_ok() {
            Phase::Ready
        } else {
            Phase::Failed
        };
        result
    }
    fn layout_inner(&mut self, builder: &mut Builder, fonts: &mut Fonts) -> Result<(), String> {
        let output = typed_panel::named(builder, ID, OUTPUT_REGION)?;
        self.output.text.extent440900(output)?;
        self.output.text.visible = values::CONSOLE_OUTPUT_ROWS;
        self.output.text.style440650(
            values::CONSOLE_OUTPUT_STYLE,
            values::CONSOLE_OUTPUT_INSET,
            values::CONSOLE_OUTPUT_SCROLL,
        );
        let bounds = typed_panel::named(builder, ID, INPUT_REGION)?;
        let id = self.owner.input_child(0);
        self.input = Some(Box::new(InputControl::new(id, bounds)));
        self.input.as_mut().unwrap().enabled = 1;
        self.stamp.clear()?;
        self.stamp.text.literal441770_unaligned(
            fonts,
            &self.resources.build_time,
            &mut self.stamp.x,
        )?;
        self.stamp.text.literal441770_unaligned(
            fonts,
            &self.resources.build_date,
            &mut self.stamp.x,
        )?;
        self.stamp
            .text
            .style440650(values::CONSOLE_STAMP_STYLE, 0, 0);
        // These four native stores do not invoke the Text extent setter.
        self.stamp.text.bounds = values::CONSOLE_STAMP_BOUNDS;
        self.owner.finish_layout(builder)
    }
    fn ready(&self) -> Result<(), String> {
        if self.phase != Phase::Ready {
            return Err("Console requires completed layout".into());
        }
        self.owner.require_registered()
    }
    /// Group lower/restore and the visible word are distinct from the common
    /// panel requested byte. The containing visibility caller owns that byte.
    pub fn show(
        &mut self,
        group: &PointerGroup,
        dimming: &mut Dimming,
        others: &mut impl OtherPanels,
    ) -> Result<(), String> {
        self.ready()?;
        group.links.next(ID)?;
        if dimming.depth == 0 {
            if let Err(error) = self.visit_group(group, others, |panel| {
                panel.fading = 1;
                panel.fade_step = values::CONSOLE_FADE_OUT;
            }) {
                self.phase = Phase::Failed;
                return Err(error);
            }
        }
        dimming.depth = dimming.depth.wrapping_add(1);
        brighten(&mut self.owner.panel);
        self.owner.panel.block34d = 1;
        self.visible = 1;
        Ok(())
    }
    pub fn hide(
        &mut self,
        group: &PointerGroup,
        dimming: &mut Dimming,
        others: &mut impl OtherPanels,
    ) -> Result<(), String> {
        self.ready()?;
        group.links.next(ID)?;
        dimming.depth = dimming.depth.wrapping_sub(1);
        if dimming.depth == 0 {
            if let Err(error) = self.visit_group(group, others, brighten) {
                self.phase = Phase::Failed;
                return Err(error);
            }
        }
        self.owner.panel.block34d = 0;
        self.visible = 0;
        Ok(())
    }
    fn visit_group(
        &mut self,
        group: &PointerGroup,
        others: &mut impl OtherPanels,
        mut apply: impl FnMut(&mut Panel),
    ) -> Result<(), String> {
        let mut node = group.links.head;
        while let Some(id) = node {
            if id == ID {
                apply(&mut self.owner.panel);
            } else {
                apply(others.panel_mut(id)?);
            }
            node = group.links.next(id)?;
        }
        Ok(())
    }
    /// The specialized clear-selection slot is RET; layout is never replayed
    /// to reset the history, stamp, input or constructor-born cursor buffer.
    pub fn reset(&mut self) -> Result<(), String> {
        self.ready()
    }
    pub fn append_log(
        &mut self,
        fonts: &mut Fonts,
        text: &[u8],
        kind: u32,
        commands: &mut impl Commands,
    ) -> Result<(), String> {
        self.ready()?;
        if text.len() >= values::CONSOLE_BUFFER_BYTES || text.contains(&0) {
            return Err("Console log exceeds native byte row".into());
        }
        let row = &mut self.history[self.history_next];
        row.bytes = if text.is_empty() {
            self.resources.space.clone()
        } else {
            text.to_vec()
        };
        row.style = match kind as u8 {
            2 => values::CONSOLE_ERROR_STYLE,
            1 => values::CONSOLE_INPUT_STYLE,
            _ => values::CONSOLE_NORMAL_STYLE,
        };
        self.output.clear()?;
        self.history_next += 1;
        let indices = if self.scrolling == 0 {
            (self.history_first..self.history_next).collect::<Vec<_>>()
        } else {
            (self.history_first..values::CONSOLE_HISTORY_ROWS)
                .chain(0..self.history_first)
                .collect()
        };
        for index in indices {
            let row = &self.history[index];
            self.output
                .text
                .literal441770_unaligned(fonts, &row.bytes, &mut self.output.x)?;
            let at = if self.scrolling == 0 {
                index
            } else {
                self.output
                    .text
                    .group
                    .count
                    .checked_sub(1)
                    .ok_or("Console formatted row absent")? as usize
            };
            *self
                .output
                .text
                .colors
                .get_mut(at)
                .ok_or("Console style has no formatted row")? = row.style;
        }
        if self.history_next == self.history_first {
            self.history_first += 1;
            self.scrolling = 1;
        }
        if self.history_next == values::CONSOLE_HISTORY_ROWS {
            self.history_next = 0;
            self.history_first = 1;
            self.scrolling = 1;
        }
        if self.dialog_enabled != 0 && self.notice_gate != 0 && kind as u8 == 2 {
            commands.error_dialog(text)?;
        }
        Ok(())
    }
    /// Event 22 submits the retained input widget, scans every registration
    /// (the last matching command wins), then clears the SAME widget.
    pub fn event(
        &mut self,
        code: u32,
        fonts: &mut Fonts,
        commands: &mut impl Commands,
    ) -> Result<(), String> {
        self.ready()?;
        if code != values::CONSOLE_SUBMIT_EVENT {
            return Ok(());
        }
        let result = (|| {
            let submitted = self
                .input
                .as_ref()
                .ok_or("Console input absent")?
                .buffer
                .clone();
            self.append_log(fonts, &submitted, 1, commands)?;
            let mut at = 0;
            while submitted
                .get(at)
                .is_some_and(|b| [b' ', b'\t', b'\r'].contains(b))
            {
                at += 1;
            }
            let start = at;
            while submitted
                .get(at)
                .is_some_and(|b| ![b' ', b'\n', b'\t', 0].contains(b))
            {
                at += 1;
            }
            let mut token = submitted[start..at].to_vec();
            if !token.is_empty() && !token.starts_with(b"//") {
                if !token.is_ascii() {
                    return Err("Console token needs supplied locale uppercase".into());
                }
                token.make_ascii_uppercase();
                let mut selected = -1i8;
                for index in 0..commands.count() {
                    if commands.name(index)? == token {
                        selected = index as i8;
                    }
                }
                if selected != -1 {
                    let index = usize::try_from(selected).map_err(
                        |_| "Console command reaches negative signed-byte registry index",
                    )?;
                    if commands.has_callback(index)? {
                        commands.invoke(index, &submitted[at..])?;
                    }
                } else {
                    let warning = commands.unknown_text(&token)?;
                    self.append_log(fonts, &warning, 2, commands)?;
                }
            }
            self.input
                .as_mut()
                .unwrap()
                .set_text(fonts, b"", &self.resources.height_sample)
        })();
        if result.is_err() {
            self.phase = Phase::Failed;
        }
        result
    }
}
fn brighten(panel: &mut Panel) {
    if panel.alpha < u8::MAX {
        panel.fading = 1;
        panel.fade_step = values::CONSOLE_FADE_IN;
    } else {
        panel.fading = 0;
    }
}

#[cfg(test)]
pub(super) mod tests {
    use super::*;
    use crate::intro::camera_live::{
        navigation::Group, primitive_factory, process_image::Cells, registration,
        ui_graph::WidgetKind,
    };
    pub(crate) fn resources() -> Resources {
        Resources {
            build_time: b"07:42".to_vec(),
            build_date: b"QX cycle".to_vec(),
            cursor: b"!".to_vec(),
            height_sample: b"v".to_vec(),
            space: b" ".to_vec(),
        }
    }
    fn builder() -> Builder {
        let mut data = (*primitive_factory::tests::data()).clone();
        let ordinal = match registration::PRIMARY
            .iter()
            .find(|e| e.id == ID)
            .unwrap()
            .descriptor
        {
            registration::Descriptor::Model(n) => n,
            _ => unreachable!(),
        };
        data.models.primary[ordinal as usize] = b"qx7/nt645.tm".to_vec();
        let mut model = primitive_factory::tests::model(2);
        model.source.panel = ID;
        model.source.path = "qx7/nt645.tm".into();
        model.records35 = ["P_CONSOLE_MAIN_WINDOW", "P_CONSOLE_INPUT_WINDOW"]
            .iter()
            .enumerate()
            .map(|(i, name)| {
                let mut record = [0; 35];
                record[..name.len()].copy_from_slice(name.as_bytes());
                record[33] = i as u8;
                record
            })
            .collect();
        let mut builder = Builder::new(Cells::interface_birth(), std::sync::Arc::new(data));
        builder.add_primary_model(model).unwrap();
        builder
    }
    fn panel() -> (Console, Fonts) {
        let mut builder = builder();
        let mut panel = Console::begin(&mut builder, resources()).unwrap();
        let mut fonts = crate::ui_text::case_zero_text::fixtures::fonts();
        panel.layout(&mut builder, &mut fonts).unwrap();
        panel.owner.mark_registered().unwrap();
        (panel, fonts)
    }
    #[derive(Default)]
    struct Registry {
        names: Vec<Vec<u8>>,
        invocations: Vec<(usize, Vec<u8>)>,
        dialogs: Vec<Vec<u8>>,
        fail: bool,
    }
    impl Commands for Registry {
        fn count(&self) -> usize {
            self.names.len()
        }
        fn name(&self, index: usize) -> Result<&[u8], String> {
            self.names
                .get(index)
                .map(Vec::as_slice)
                .ok_or("invented command absent".into())
        }
        fn has_callback(&self, _: usize) -> Result<bool, String> {
            Ok(true)
        }
        fn invoke(&mut self, index: usize, args: &[u8]) -> Result<(), String> {
            self.invocations.push((index, args.to_vec()));
            if self.fail {
                Err("invented callback refusal".into())
            } else {
                Ok(())
            }
        }
        fn unknown_text(&mut self, _: &[u8]) -> Result<Vec<u8>, String> {
            Ok(b"bad qx".to_vec())
        }
        fn error_dialog(&mut self, text: &[u8]) -> Result<(), String> {
            self.dialogs.push(text.to_vec());
            Ok(())
        }
    }
    #[test]
    fn layout_retains_two_embedded_texts_and_one_input_in_exact_slot() {
        let (panel, _) = panel();
        assert_eq!(panel.phase(), Phase::Ready);
        assert_eq!(
            registration::PRIMARY.iter().position(|e| e.id == ID),
            Some(15)
        );
        assert_eq!(
            panel.owner.descriptor,
            primitive_factory::DescriptorIdentity::Archive(ID)
        );
        assert_eq!(panel.owner.panel.children.len(), 1);
        let input = panel.input.as_ref().unwrap();
        assert_eq!(input.id.kind, WidgetKind::PrimaryInput(0));
        assert_eq!(panel.owner.panel.children[0], input.id);
        assert_eq!(input.enabled, 1);
        assert_eq!(input.caret_visible, None);
        assert_eq!((input.max_width, input.max_length), (-1, -1));
        assert_eq!(panel.output.text.visible, values::CONSOLE_OUTPUT_ROWS);
        assert_eq!(panel.stamp.text.group.count, 2);
        assert_eq!(panel.stamp.text.bounds, values::CONSOLE_STAMP_BOUNDS);
        assert_eq!(panel.keyboard_input, b"!");
        assert_eq!(
            (
                panel.history_first,
                panel.history_next,
                panel.keyboard_length
            ),
            (0, 0, 0)
        );
    }
    #[test]
    fn failed_stamp_retains_constructed_input_and_prevents_layout_replay() {
        let mut builder = builder();
        let mut panel = Console::begin(&mut builder, resources()).unwrap();
        let mut fonts = crate::ui_text::case_zero_text::fixtures::fonts();
        fonts.fonts.clear();
        fonts.selector.cached = 73;
        assert!(panel.layout(&mut builder, &mut fonts).is_err());
        assert_eq!(panel.phase(), Phase::Failed);
        assert!(panel.input.is_some());
        assert!(!panel.owner.layout_complete());
        assert!(panel.owner.mark_registered().is_err());
        assert!(panel.layout(&mut builder, &mut fonts).is_err());
    }
    struct Others(std::collections::BTreeMap<PanelId, Panel>);
    impl OtherPanels for Others {
        fn panel_mut(&mut self, id: PanelId) -> Result<&mut Panel, String> {
            self.0
                .get_mut(&id)
                .ok_or("invented retained panel absent".into())
        }
    }
    #[test]
    fn visibility_wraps_shared_group_dimming_and_preserves_input_history_and_requested_byte() {
        let (mut panel, mut fonts) = panel();
        let input = &**panel.input.as_ref().unwrap() as *const InputControl;
        let output = &panel.output.text as *const _;
        let mut commands = Registry::default();
        panel
            .append_log(&mut fonts, b"qx", 0, &mut commands)
            .unwrap();
        let group = PointerGroup::after_constructor(vec![PanelId::D, ID], None);
        let mut others = Others(std::collections::BTreeMap::from([(
            PanelId::D,
            Panel::bound(Group::Primary, 3, 1, [0.; 2], false, None, 200).unwrap(),
        )]));
        let mut dimming = Dimming::after_constructor();
        panel.show(&group, &mut dimming, &mut others).unwrap();
        assert_eq!(
            (dimming.depth, panel.visible, panel.owner.panel.block34d),
            (1, 1, 1)
        );
        assert_eq!(others.0[&PanelId::D].fade_step, values::CONSOLE_FADE_OUT);
        assert_eq!(panel.owner.panel.requested, 0);
        panel.show(&group, &mut dimming, &mut others).unwrap();
        assert_eq!(dimming.depth, 2);
        panel.hide(&group, &mut dimming, &mut others).unwrap();
        assert_eq!(others.0[&PanelId::D].fade_step, values::CONSOLE_FADE_OUT);
        panel.hide(&group, &mut dimming, &mut others).unwrap();
        assert_eq!(others.0[&PanelId::D].fade_step, values::CONSOLE_FADE_IN);
        assert_eq!(
            (dimming.depth, panel.visible, panel.owner.panel.block34d),
            (0, 0, 0)
        );
        panel.reset().unwrap();
        assert_eq!(panel.history_next, 1);
        assert_eq!(
            input,
            &**panel.input.as_ref().unwrap() as *const InputControl
        );
        assert_eq!(output, &panel.output.text as *const _);
    }
    #[test]
    fn submitted_input_keeps_arguments_and_last_matching_command_then_clears_same_widget() {
        let (mut panel, mut fonts) = panel();
        let mut commands = Registry {
            names: vec![b"QX73".to_vec(), b"QX73".to_vec()],
            ..Default::default()
        };
        panel
            .input
            .as_mut()
            .unwrap()
            .set_text(&mut fonts, b"  qx73 p", b"v")
            .unwrap();
        let input = &**panel.input.as_ref().unwrap() as *const InputControl;
        panel
            .event(values::CONSOLE_SUBMIT_EVENT, &mut fonts, &mut commands)
            .unwrap();
        assert_eq!(commands.invocations, [(1, b" p".to_vec())]);
        assert_eq!(panel.history[0].bytes, b"  qx73 p");
        assert_eq!(panel.history[0].style, values::CONSOLE_INPUT_STYLE);
        assert!(panel.input.as_ref().unwrap().buffer.is_empty());
        assert_eq!(
            input,
            &**panel.input.as_ref().unwrap() as *const InputControl
        );
    }
    #[test]
    fn failed_command_keeps_submission_and_history_without_callback_replay() {
        let (mut panel, mut fonts) = panel();
        let mut commands = Registry {
            names: vec![b"QX73".to_vec()],
            fail: true,
            ..Default::default()
        };
        panel
            .input
            .as_mut()
            .unwrap()
            .set_text(&mut fonts, b"qx73 p", b"v")
            .unwrap();
        assert!(
            panel
                .event(values::CONSOLE_SUBMIT_EVENT, &mut fonts, &mut commands)
                .is_err()
        );
        assert_eq!(panel.phase(), Phase::Failed);
        assert_eq!(panel.history_next, 1);
        assert_eq!(panel.input.as_ref().unwrap().buffer, b"qx73 p");
        assert!(
            panel
                .event(values::CONSOLE_SUBMIT_EVENT, &mut fonts, &mut commands)
                .is_err()
        );
        assert_eq!(commands.invocations.len(), 1);
    }
    #[test]
    fn command_selection_keeps_signed_byte_sentinel_and_rejects_negative_index_frontier() {
        for ordinal in [u8::MAX, i8::MIN as u8] {
            let (mut panel, mut fonts) = panel();
            let mut commands = Registry {
                names: vec![Vec::new(); usize::from(ordinal) + 1],
                ..Default::default()
            };
            commands.names[usize::from(ordinal)] = b"QX73".to_vec();
            panel
                .input
                .as_mut()
                .unwrap()
                .set_text(&mut fonts, b"qx73", b"v")
                .unwrap();
            let result = panel.event(values::CONSOLE_SUBMIT_EVENT, &mut fonts, &mut commands);
            assert!(commands.invocations.is_empty());
            if ordinal == u8::MAX {
                assert!(result.is_ok());
                assert_eq!(panel.history_next, 2);
                assert!(panel.input.as_ref().unwrap().buffer.is_empty());
            } else {
                assert!(result.is_err());
                assert_eq!(panel.phase(), Phase::Failed);
                assert_eq!(panel.history_next, 1);
                assert_eq!(panel.input.as_ref().unwrap().buffer, b"qx73");
            }
        }
    }
    #[test]
    fn log_ring_uses_original_wrap_and_error_gates_without_replacing_output_owner() {
        let (mut panel, mut fonts) = panel();
        let mut commands = Registry::default();
        for index in 0..=values::CONSOLE_HISTORY_ROWS {
            panel
                .append_log(
                    &mut fonts,
                    format!("qx-{index}").as_bytes(),
                    0,
                    &mut commands,
                )
                .unwrap();
        }
        assert_eq!(
            (panel.history_first, panel.history_next, panel.scrolling),
            (2, 1, 1)
        );
        panel.dialog_enabled = 1;
        panel.notice_gate = 1;
        panel
            .append_log(&mut fonts, b"qx err", 2, &mut commands)
            .unwrap();
        assert_eq!(commands.dialogs, [b"qx err".to_vec()]);
        assert_eq!(panel.history[1].style, values::CONSOLE_ERROR_STYLE);
    }
    #[test]
    fn containing_constructor_admits_only_console_slot_and_retains_input_and_stamp() {
        use crate::intro::camera_live::{
            primitive_factory::primary_construction::Primary,
            ui_graph::{self, ReportInputs},
        };
        let mut seed = builder();
        let mut data = (*seed.data).clone();
        let mut models = Vec::new();
        for entry in registration::PRIMARY {
            if let registration::Descriptor::Model(ordinal) = entry.descriptor {
                let mut model = if entry.id == ID {
                    seed.resources.models.remove(&ID).unwrap()
                } else {
                    primitive_factory::tests::model(2)
                };
                model.source.panel = entry.id;
                model.source.path = format!("qx7/node-{ordinal}.tm");
                data.models.primary[ordinal as usize] = model.source.path.as_bytes().to_vec();
                models.push(model);
            }
        }
        let mut primary = Primary::new(std::sync::Arc::new(data), models).unwrap();
        let mut fonts = crate::ui_text::case_zero_text::fixtures::fonts();
        let input = ReportInputs {
            buildings: std::array::from_fn(|_| ui_graph::Building {
                active: 0,
                owner_color: None,
            }),
            properties: std::array::from_fn(|_| ui_graph::Property {
                active: 0,
                excluded: 0,
                title: i32::MAX,
            }),
            titles: vec![],
        };
        primary
            .construct_world(&input, [0; 600], &mut fonts)
            .unwrap();
        assert!(primary.construct_console(&mut fonts, resources()).is_err());
        assert!(primary.console().is_none());
        // Invented predecessor links isolate this registration boundary. They
        // do not manufacture successful production layouts for other panels.
        primary.group = Some(PointerGroup::after_constructor(
            registration::PRIMARY
                .iter()
                .take_while(|e| e.id != ID)
                .map(|e| e.id)
                .collect(),
            None,
        ));
        primary.construct_console(&mut fonts, resources()).unwrap();
        assert_eq!(primary.group().unwrap().links.head, Some(ID));
        assert_eq!(primary.group().unwrap().links.len(), 16);
        assert_eq!(primary.console().unwrap().stamp.text.group.count, 2);
        assert!(primary.console().unwrap().input.is_some());
        assert!(primary.construct_console(&mut fonts, resources()).is_err());
        assert!(primary.require_complete().is_err());
    }
}
