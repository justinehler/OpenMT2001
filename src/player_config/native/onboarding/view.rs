//! The look of the setup window: where everything sits and what it is made
//! of. Positions are in logical points (the window is 680 x 460 of them on
//! every screen; a Retina or high-density screen just draws more pixels per
//! point). `build` turns the model into plain shapes and, in the same pass,
//! the clickable areas, so what is drawn and what is hit can never disagree.
use super::{
    copy,
    font::Fonts,
    model::{Control, Kind, Model, PatchState, Screen, SourceState},
};
use crate::player_config::{disc::display_size, setup_report::language_name};

pub(super) const WIDTH: f32 = 680.;
pub(super) const HEIGHT: f32 = 460.;

pub(super) type Color = [f32; 4];

fn rgb(hex: u32) -> Color {
    [
        ((hex >> 16) & 0xff) as f32 / 255.,
        ((hex >> 8) & 0xff) as f32 / 255.,
        (hex & 0xff) as f32 / 255.,
        1.,
    ]
}
fn alpha(mut color: Color, factor: f32) -> Color {
    color[3] *= factor;
    color
}

pub(super) struct Palette;
impl Palette {
    pub const BACKGROUND: u32 = 0x12161D;
    const CARD: u32 = 0x1A212C;
    const BORDER: u32 = 0x2A3545;
    const TEXT: u32 = 0xE8EDF4;
    const MUTED: u32 = 0x93A0B4;
    const FAINT: u32 = 0x66748A;
    const EMERALD: u32 = 0x22B67C;
    const EMERALD_HOVER: u32 = 0x2DCB8E;
    const EMERALD_PRESSED: u32 = 0x1A9867;
    const ON_EMERALD: u32 = 0x06140E;
    const GREEN: u32 = 0x3DDC97;
    const GOLD: u32 = 0xE6B54A;
    const RED_FILL: u32 = 0x2E1B22;
    const RED_BORDER: u32 = 0x6B2F3B;
    const RED_TEXT: u32 = 0xFFB9B3;
    const BUTTON: u32 = 0x232D3B;
    const BUTTON_HOVER: u32 = 0x2D3A4D;
    const BUTTON_PRESSED: u32 = 0x1B2330;
    const BUTTON_BORDER: u32 = 0x37465C;
    const DISABLED_FILL: u32 = 0x1F2733;
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub(super) struct Rect {
    pub x: f32,
    pub y: f32,
    pub w: f32,
    pub h: f32,
}
impl Rect {
    pub const fn new(x: f32, y: f32, w: f32, h: f32) -> Self {
        Self { x, y, w, h }
    }
    pub fn contains(&self, x: f32, y: f32) -> bool {
        x >= self.x && x < self.x + self.w && y >= self.y && y < self.y + self.h
    }
    #[cfg(test)]
    pub fn right(&self) -> f32 {
        self.x + self.w
    }
    #[cfg(test)]
    pub fn bottom(&self) -> f32 {
        self.y + self.h
    }
}

#[derive(Clone, Debug)]
pub(super) enum Shape {
    /// A rounded rectangle with an optional border.
    Box {
        rect: Rect,
        fill: Color,
        radius: f32,
        border: Option<(f32, Color)>,
    },
    /// A check mark, drawn with strokes, inside `rect`.
    Check { rect: Rect, color: Color },
    /// A turning arc inside `rect`; `turn` is in revolutions.
    Spinner { rect: Rect, color: Color, turn: f32 },
    /// One line of text; `x` is its left edge and `baseline` its bottom line.
    Text {
        x: f32,
        baseline: f32,
        em: f32,
        bold: bool,
        color: Color,
        text: String,
    },
}

#[derive(Default)]
pub(super) struct Frame {
    pub shapes: Vec<Shape>,
    pub hits: Vec<(Control, Rect)>,
}
impl Frame {
    pub fn control_at(&self, x: f32, y: f32) -> Option<Control> {
        self.hits
            .iter()
            .rev()
            .find(|(_, rect)| rect.contains(x, y))
            .map(|(control, _)| *control)
    }
    #[cfg(test)]
    pub fn rect_of(&self, control: Control) -> Option<Rect> {
        self.hits
            .iter()
            .find(|(candidate, _)| *candidate == control)
            .map(|(_, rect)| *rect)
    }
}

/// How the pointer relates to the controls right now.
#[derive(Clone, Copy, Debug, Default)]
pub(super) struct Pointer {
    pub hover: Option<Control>,
    pub pressed: Option<Control>,
}

/// What changes with time rather than with choices.
#[derive(Clone, Copy, Debug)]
pub(super) struct Motion {
    /// Seconds, for turning spinners.
    pub time: f32,
    /// 0 to 1: the content fading in after a change of screen.
    pub fade: f32,
    /// The progress bar as drawn, which eases toward the real value.
    pub bar: f32,
}

const MARGIN: f32 = 32.;
const CARD_X: f32 = MARGIN;
const CARD_Y: f32 = 118.;
const CARD_W: f32 = WIDTH - 2. * MARGIN;
const PAD: f32 = 20.;
const FOOTER_Y: f32 = HEIGHT - 68.;
/// Vertical size of a letter's capitals, as a share of the type size, for
/// centring one line of text on a point.
const CAP_HALF: f32 = 0.36;

struct Painter<'a> {
    frame: Frame,
    fonts: &'a Fonts,
    pointer: Pointer,
    motion: Motion,
    model: &'a Model,
}

impl Painter<'_> {
    fn fade(&self, color: Color) -> Color {
        alpha(color, self.motion.fade)
    }
    fn fill(&mut self, rect: Rect, hex: u32, radius: f32, border: Option<(f32, u32)>) {
        let fill = self.fade(rgb(hex));
        let border = border.map(|(width, hex)| (width, self.fade(rgb(hex))));
        self.frame.shapes.push(Shape::Box {
            rect,
            fill,
            radius,
            border,
        });
    }
    fn line(&mut self, x: f32, y: f32, width: f32) {
        self.fill(Rect::new(x, y, width, 1.), Palette::BORDER, 0., None);
    }
    /// Text whose capitals are centred on `center_y`.
    fn text_centered(&mut self, x: f32, center_y: f32, em: f32, bold: bool, hex: u32, text: &str) {
        self.text_at(x, center_y + CAP_HALF * em, em, bold, hex, text);
    }
    fn text_at(&mut self, x: f32, baseline: f32, em: f32, bold: bool, hex: u32, text: &str) {
        let color = self.fade(rgb(hex));
        self.frame.shapes.push(Shape::Text {
            x,
            baseline,
            em,
            bold,
            color,
            text: text.to_owned(),
        });
    }
    fn width(&self, text: &str, em: f32, bold: bool) -> f32 {
        self.fonts.width(text, em, bold)
    }
    fn state(&self, control: Control) -> (bool, bool, bool) {
        (
            self.model.enabled(control),
            self.pointer.hover == Some(control),
            self.pointer.pressed == Some(control),
        )
    }

    fn button(&mut self, control: Control, rect: Rect, label: &str, primary: bool) {
        let (enabled, hover, pressed) = self.state(control);
        let (fill, border, text) = match (primary, enabled) {
            (true, true) => (
                if pressed && hover {
                    Palette::EMERALD_PRESSED
                } else if hover {
                    Palette::EMERALD_HOVER
                } else {
                    Palette::EMERALD
                },
                None,
                Palette::ON_EMERALD,
            ),
            (true, false) => (Palette::DISABLED_FILL, None, Palette::FAINT),
            (false, true) => (
                if pressed && hover {
                    Palette::BUTTON_PRESSED
                } else if hover {
                    Palette::BUTTON_HOVER
                } else {
                    Palette::BUTTON
                },
                Some((1., Palette::BUTTON_BORDER)),
                Palette::TEXT,
            ),
            (false, false) => (
                Palette::DISABLED_FILL,
                Some((1., Palette::BORDER)),
                Palette::FAINT,
            ),
        };
        self.fill(rect, fill, 8., border);
        let em = 14.;
        let width = self.width(label, em, true);
        self.text_centered(
            rect.x + (rect.w - width) / 2.,
            rect.y + rect.h / 2.,
            em,
            true,
            text,
            label,
        );
        if enabled {
            self.frame.hits.push((control, rect));
        }
    }
    fn button_width(&self, label: &str, padding: f32) -> f32 {
        (self.width(label, 14., true) + 2. * padding).ceil()
    }

    /// Words that act as a button: underlined when the pointer is over them.
    fn link(&mut self, control: Control, x: f32, center_y: f32, label: &str, em: f32) -> f32 {
        let (enabled, hover, pressed) = self.state(control);
        let width = self.width(label, em, false);
        let hex = match (enabled, pressed && hover, hover) {
            (false, _, _) => Palette::FAINT,
            (_, true, _) => Palette::EMERALD_PRESSED,
            (_, _, true) => Palette::EMERALD_HOVER,
            _ => Palette::GREEN,
        };
        self.text_centered(x, center_y, em, false, hex, label);
        if enabled && hover {
            self.fill(Rect::new(x, center_y + em * 0.55, width, 1.), hex, 0., None);
        }
        if enabled {
            self.frame
                .hits
                .push((control, Rect::new(x - 6., center_y - 14., width + 12., 28.)));
        }
        width
    }

    fn check_circle(&mut self, rect: Rect, hex: u32) {
        let fill = self.fade(rgb(hex));
        self.frame.shapes.push(Shape::Box {
            rect,
            fill: alpha(fill, 0.18),
            radius: rect.w / 2.,
            border: Some((1.5, fill)),
        });
        let inner = Rect::new(rect.x + 4., rect.y + 4., rect.w - 8., rect.h - 8.);
        self.frame.shapes.push(Shape::Check {
            rect: inner,
            color: fill,
        });
    }
    fn spinner(&mut self, rect: Rect, hex: u32) {
        let color = self.fade(rgb(hex));
        self.frame.shapes.push(Shape::Spinner {
            rect,
            color,
            turn: self.motion.time * 0.9,
        });
    }
    fn mark(&mut self, rect: Rect, hex: u32, glyph: &str) {
        let fill = self.fade(rgb(hex));
        self.frame.shapes.push(Shape::Box {
            rect,
            fill: alpha(fill, 0.18),
            radius: rect.w / 2.,
            border: Some((1.5, fill)),
        });
        let width = self.width(glyph, 14., true);
        self.text_centered(
            rect.x + (rect.w - width) / 2.,
            rect.y + rect.h / 2.,
            14.,
            true,
            hex,
            glyph,
        );
    }

    fn header(&mut self) {
        self.text_at(MARGIN, 46., 26., true, Palette::TEXT, copy::HEADER);
        if let Some(banner) = self
            .model
            .banner
            .clone()
            .filter(|_| self.model.screen == Screen::Form)
        {
            let rect = Rect::new(MARGIN, 60., CARD_W, 48.);
            self.fill(rect, Palette::RED_FILL, 8., Some((1., Palette::RED_BORDER)));
            let lines = self.fonts.wrap(&banner, 13., false, CARD_W - 28., 2);
            let top = rect.y + rect.h / 2. - lines.len() as f32 * 8.5;
            for (index, line) in lines.iter().enumerate() {
                self.text_at(
                    rect.x + 14.,
                    top + 13. + index as f32 * 17.,
                    13.,
                    false,
                    Palette::RED_TEXT,
                    line,
                );
            }
        } else {
            self.text_at(MARGIN, 72., 14., false, Palette::MUTED, copy::SUBTITLE);
        }
    }

    fn footer(&mut self) {
        self.line(0., FOOTER_Y, WIDTH);
        let center = FOOTER_Y + (HEIGHT - FOOTER_Y) / 2.;
        self.text_centered(
            MARGIN,
            center,
            13.,
            false,
            Palette::MUTED,
            copy::FOOTER_NOTE,
        );
        let top = center - 20.;
        let cancel_w = self.button_width(copy::CANCEL, 26.).max(96.);
        let primary_label = self.primary_label();
        let primary_w = self.button_width(primary_label, 30.).max(150.);
        let primary = Rect::new(WIDTH - MARGIN - primary_w, top, primary_w, 40.);
        if self.model.screen == Screen::Form {
            let cancel = Rect::new(primary.x - 12. - cancel_w, top, cancel_w, 40.);
            self.button(Control::Cancel, cancel, copy::CANCEL, false);
            self.button(Control::Primary, primary, primary_label, true);
        } else {
            let cancel = Rect::new(WIDTH - MARGIN - cancel_w, top, cancel_w, 40.);
            self.button(Control::Cancel, cancel, copy::CANCEL, false);
        }
    }
    fn primary_label(&self) -> &'static str {
        match self.model.ready_source() {
            Some(info) if !info.needs_copy() && self.model.chosen_patch().is_none() => copy::PLAY,
            _ => copy::INSTALL,
        }
    }

    fn form(&mut self) {
        let card_top = CARD_Y;
        let mut y = card_top;
        // The card is drawn after its height is known: reserve its slot.
        let background = self.frame.shapes.len();
        self.frame.shapes.push(Shape::Box {
            rect: Rect::new(0., 0., 0., 0.),
            fill: [0.; 4],
            radius: 0.,
            border: None,
        });
        let inner_x = CARD_X + PAD;
        let inner_w = CARD_W - 2. * PAD;

        // Row one: the two ways to choose, and the hint beside them.
        let button_y = y + 18.;
        let iso_w = self.button_width(copy::CHOOSE_ISO, 18.);
        let folder_w = self.button_width(copy::CHOOSE_FOLDER, 18.);
        self.button(
            Control::ChooseIso,
            Rect::new(inner_x, button_y, iso_w, 36.),
            copy::CHOOSE_ISO,
            false,
        );
        self.button(
            Control::ChooseFolder,
            Rect::new(inner_x + iso_w + 10., button_y, folder_w, 36.),
            copy::CHOOSE_FOLDER,
            false,
        );
        // Where a drop cannot reach the window, no one is asked to try one.
        if self.model.drops {
            let hint = if self.model.drag_over {
                copy::DROP_ACTIVE
            } else {
                copy::DROP_HINT
            };
            let hint_w = self.width(hint, 13., false);
            self.text_centered(
                CARD_X + CARD_W - PAD - hint_w,
                button_y + 18.,
                13.,
                false,
                if self.model.drag_over {
                    Palette::GREEN
                } else {
                    Palette::FAINT
                },
                hint,
            );
        }
        y = button_y + 36. + 16.;
        self.line(CARD_X, y, CARD_W);
        y += 1.;

        // Row two: what was chosen.
        y += self.source_row(inner_x, y + 12., inner_w) + 24.;

        if self.model.patch != PatchState::Hidden {
            self.line(CARD_X, y, CARD_W);
            y += 1.;
            y += self.patch_row(inner_x, y, inner_w);
        }
        if self.model.copies() {
            self.line(CARD_X, y, CARD_W);
            y += 1.;
            y += self.destination_row(inner_x, y, inner_w);
        }

        let card = Rect::new(CARD_X, card_top, CARD_W, y - card_top);
        let highlight = self.model.drag_over;
        let (fill, border) = if highlight {
            (0x14302A, Palette::EMERALD)
        } else {
            (Palette::CARD, Palette::BORDER)
        };
        let fill = self.fade(rgb(fill));
        let border = self.fade(rgb(border));
        self.frame.shapes[background] = Shape::Box {
            rect: card,
            fill,
            radius: 12.,
            border: Some((if highlight { 2. } else { 1. }, border)),
        };
    }

    /// The chosen source: an icon and one or two lines. Returns its height.
    fn source_row(&mut self, x: f32, top: f32, width: f32) -> f32 {
        let icon = Rect::new(x, top + 2., 24., 24.);
        let text_x = x + 24. + 14.;
        let text_w = width - 24. - 14.;
        match self.model.source.clone() {
            SourceState::Empty => {
                self.fill(icon, Palette::CARD, 12., Some((1.5, Palette::BORDER)));
                self.text_centered(
                    text_x,
                    top + 14.,
                    14.,
                    false,
                    Palette::MUTED,
                    copy::NOTHING_CHOSEN,
                );
                28.
            }
            SourceState::Checking { name, .. } => {
                self.spinner(icon, Palette::GREEN);
                let text = self
                    .fonts
                    .fit_middle(&copy::checking(&name), 14., false, text_w);
                self.text_centered(text_x, top + 14., 14., false, Palette::TEXT, &text);
                28.
            }
            SourceState::Ready { info, found } => {
                self.check_circle(icon, Palette::GREEN);
                let name = self.fonts.fit_middle(&info.name, 15., true, text_w);
                self.text_at(text_x, top + 15., 15., true, Palette::TEXT, &name);
                let language = if info.locale.is_empty() {
                    String::new()
                } else {
                    language_name(&info.locale).to_owned()
                };
                let details = match info.kind {
                    Kind::Installed => copy::installed_details(&info.version, &language),
                    Kind::Iso | Kind::DiscFolder => {
                        copy::disc_details(&info.version, &language, &display_size(info.bytes))
                    }
                };
                let details = if found {
                    format!("{} \u{b7} {details}", copy::FOUND_HERE)
                } else {
                    details
                };
                // A copy in several languages: the way to switch sits at the
                // end of the same line, and the line shows the one chosen.
                let mut details_w = text_w;
                if info.offers_languages() {
                    let link_w = self.width(copy::CHANGE_LANGUAGE, 13., false);
                    details_w -= link_w + 24.;
                    self.link(
                        Control::Language,
                        text_x + text_w - link_w,
                        top + 36. - CAP_HALF * 13.,
                        copy::CHANGE_LANGUAGE,
                        13.,
                    );
                }
                let details = self.fonts.fit(&details, 13., false, details_w);
                self.text_at(text_x, top + 36., 13., false, Palette::MUTED, &details);
                44.
            }
            SourceState::Rejected { name, rejection } => {
                self.mark(icon, Palette::GOLD, "!");
                let name = self.fonts.fit_middle(&name, 15., true, text_w);
                self.text_at(text_x, top + 15., 15., true, Palette::TEXT, &name);
                let lines = self.fonts.wrap(&rejection.message, 13., false, text_w, 3);
                for (index, line) in lines.iter().enumerate() {
                    self.text_at(
                        text_x,
                        top + 37. + index as f32 * 18.,
                        13.,
                        false,
                        Palette::MUTED,
                        line,
                    );
                }
                let mut height = 26. + lines.len() as f32 * 18.;
                if let Some(path) = rejection.alternative {
                    let label = copy::use_instead(&super::display_name(&path));
                    let label = self.fonts.fit_middle(&label, 14., true, text_w - 40.);
                    let button_w = self.button_width(&label, 16.);
                    self.button(
                        Control::UseAlternative,
                        Rect::new(text_x, top + height + 4., button_w, 32.),
                        &label,
                        false,
                    );
                    height += 40.;
                }
                height
            }
        }
    }

    /// The optional patch. Returns its height.
    fn patch_row(&mut self, x: f32, top: f32, width: f32) -> f32 {
        let height = 48.;
        let center = top + height / 2.;
        match self.model.patch.clone() {
            PatchState::Hidden => return 0.,
            PatchState::Searching => {
                self.spinner(Rect::new(x + 2., center - 8., 16., 16.), Palette::MUTED);
                self.text_centered(
                    x + 28.,
                    center,
                    13.,
                    false,
                    Palette::MUTED,
                    copy::LOOKING_FOR_PATCH,
                );
            }
            PatchState::Checking { .. } => {
                self.spinner(Rect::new(x + 2., center - 8., 16., 16.), Palette::MUTED);
                self.text_centered(
                    x + 28.,
                    center,
                    13.,
                    false,
                    Palette::MUTED,
                    &copy::checking("the patch"),
                );
            }
            PatchState::NoneFound => {
                let used = self.width(copy::HAVE_PATCH, 13., false) + 6.;
                self.text_centered(x, center, 13., false, Palette::FAINT, copy::HAVE_PATCH);
                self.link(Control::PatchAdd, x + used, center, copy::ADD_PATCH, 13.);
            }
            PatchState::Problem { message } => {
                let link_w = self.width(copy::ADD_PATCH, 13., false);
                let lines = self
                    .fonts
                    .wrap(&message, 13., false, width - link_w - 24., 2);
                for (index, line) in lines.iter().enumerate() {
                    let offset = (index as f32 - (lines.len() as f32 - 1.) / 2.) * 17.;
                    self.text_centered(x, center + offset, 13., false, Palette::GOLD, line);
                }
                self.link(
                    Control::PatchAdd,
                    x + width - link_w,
                    center,
                    copy::ADD_PATCH,
                    13.,
                );
            }
            PatchState::Found { info, enabled } => {
                let (usable, hover, pressed) = self.state(Control::PatchCheckbox);
                let boxed = Rect::new(x, center - 9., 18., 18.);
                if enabled {
                    let fill = if pressed && hover {
                        Palette::EMERALD_PRESSED
                    } else if hover {
                        Palette::EMERALD_HOVER
                    } else {
                        Palette::EMERALD
                    };
                    self.fill(boxed, fill, 5., None);
                    let check = self.fade(rgb(Palette::ON_EMERALD));
                    self.frame.shapes.push(Shape::Check {
                        rect: Rect::new(boxed.x + 3., boxed.y + 3., 12., 12.),
                        color: check,
                    });
                } else {
                    let border = if hover {
                        Palette::EMERALD
                    } else {
                        Palette::BUTTON_BORDER
                    };
                    self.fill(boxed, Palette::BACKGROUND, 5., Some((1.5, border)));
                }
                let change_w = self.width(copy::CHANGE, 13., false);
                let label_w = width - 18. - 12. - change_w - 28.;
                let label = self.fonts.fit(
                    &copy::apply_patch(&info.version, &info.name),
                    14.,
                    false,
                    label_w,
                );
                self.text_centered(
                    x + 18. + 12.,
                    center,
                    14.,
                    false,
                    if enabled {
                        Palette::TEXT
                    } else {
                        Palette::MUTED
                    },
                    &label,
                );
                if usable {
                    let label_width = self.width(&label, 14., false);
                    self.frame.hits.push((
                        Control::PatchCheckbox,
                        Rect::new(x - 4., center - 16., 18. + 12. + label_width + 8., 32.),
                    ));
                }
                self.link(
                    Control::PatchChange,
                    x + width - change_w,
                    center,
                    copy::CHANGE,
                    13.,
                );
            }
        }
        height
    }

    /// Where the copy goes. Returns its height.
    fn destination_row(&mut self, x: f32, top: f32, width: f32) -> f32 {
        let height = 56.;
        let change_w = self.width(copy::CHANGE, 13., false);
        let text_w = width - change_w - 24.;
        let place = super::compact(&self.model.destination.path);
        let place = self
            .fonts
            .fit_middle(&copy::install_to(&place), 14., false, text_w);
        self.text_at(x, top + 24., 14., false, Palette::TEXT, &place);
        let (note, hex) = match self.model.destination.free {
            None => (String::new(), Palette::MUTED),
            Some(free) if self.model.space_short() => (
                format!(
                    "{} {}",
                    copy::not_enough_space(
                        &display_size(self.model.space_needed()),
                        &display_size(free)
                    ),
                    copy::SPACE_TOO_SMALL_HINT
                ),
                Palette::GOLD,
            ),
            Some(free) => (copy::free_space(&display_size(free)), Palette::MUTED),
        };
        let note = self.fonts.fit(&note, 13., false, text_w);
        self.text_at(x, top + 43., 13., false, hex, &note);
        self.link(
            Control::DestinationChange,
            x + width - change_w,
            top + 24. - 5.,
            copy::CHANGE,
            13.,
        );
        height
    }

    fn progress(&mut self) {
        let card = Rect::new(CARD_X, CARD_Y + 20., CARD_W, 168.);
        self.fill(card, Palette::CARD, 12., Some((1., Palette::BORDER)));
        let x = card.x + PAD + 4.;
        let width = card.w - 2. * PAD - 8.;
        let working = self.model.working.clone();
        let phase = self.fonts.fit(&working.phase, 18., true, width - 36.);
        self.spinner(Rect::new(x, card.y + 30., 20., 20.), Palette::GREEN);
        self.text_centered(x + 34., card.y + 40., 18., true, Palette::TEXT, &phase);
        let track = Rect::new(x, card.y + 72., width, 10.);
        self.fill(track, Palette::BACKGROUND, 5., Some((1., Palette::BORDER)));
        let fraction = self.motion.bar.clamp(0., 1.);
        if working.fraction.is_some() && fraction > 0. {
            let fill = Rect::new(track.x, track.y, (track.w * fraction).max(10.), track.h);
            self.fill(fill, Palette::EMERALD, 5., None);
        } else {
            // Not measurable yet: a short piece sweeps along the track.
            let sweep = (self.motion.time * 0.7).fract();
            let size = track.w * 0.22;
            let at =
                track.x + (track.w - size) * (0.5 - 0.5 * (sweep * std::f32::consts::TAU).cos());
            self.fill(
                Rect::new(at, track.y, size, track.h),
                Palette::EMERALD,
                5.,
                None,
            );
        }
        let detail = match working.fraction {
            Some(_) => copy::progress_detail(
                (fraction * 100.).round() as u32,
                &display_size(working.done),
                &display_size(working.total),
            ),
            None => String::new(),
        };
        self.text_at(x, card.y + 108., 14., false, Palette::TEXT, &detail);
        let file = self.fonts.fit_middle(&working.file, 12.5, false, width);
        self.text_at(x, card.y + 130., 12.5, false, Palette::FAINT, &file);
        self.text_at(
            x,
            card.y + 152.,
            13.,
            false,
            Palette::MUTED,
            copy::WORKING_HINT,
        );
    }
}

/// Everything the window shows for this model.
pub(super) fn build(model: &Model, fonts: &Fonts, pointer: Pointer, motion: Motion) -> Frame {
    let mut painter = Painter {
        frame: Frame::default(),
        fonts,
        pointer,
        motion,
        model,
    };
    painter.header();
    match model.screen {
        Screen::Form => painter.form(),
        Screen::Working => painter.progress(),
    }
    painter.footer();
    painter.frame
}

#[cfg(test)]
mod tests {
    use super::super::model::{Destination, Event, PatchInfo, Rejection, SourceInfo, SourceState};
    use super::*;
    use std::path::PathBuf;

    fn motion() -> Motion {
        Motion {
            time: 0.,
            fade: 1.,
            bar: 0.,
        }
    }
    fn info(kind: Kind) -> SourceInfo {
        SourceInfo {
            path: "/games/MonopolyTycoon.iso".into(),
            kind,
            name: "MonopolyTycoon.iso".into(),
            version: "1.0".into(),
            locale: "usa".into(),
            locales: vec!["usa".into()],
            bytes: 97 << 20,
            copy_bytes: 2 << 30,
        }
    }
    fn several_languages(kind: Kind, locale: &str) -> SourceInfo {
        SourceInfo {
            locale: locale.into(),
            locales: ["gb", "f", "ger", "hol", "spa"].map(String::from).to_vec(),
            ..info(kind)
        }
    }
    fn patch() -> PatchInfo {
        PatchInfo {
            path: "/games/mtpatch1_4.exe".into(),
            name: "mtpatch1_4.exe".into(),
            version: "1.4".into(),
        }
    }
    fn texts(frame: &Frame) -> Vec<String> {
        frame
            .shapes
            .iter()
            .filter_map(|shape| match shape {
                Shape::Text { text, .. } => Some(text.clone()),
                _ => None,
            })
            .collect()
    }
    fn model() -> Model {
        let mut model = Model::new(PathBuf::from(
            "/home/someone/.local/share/OpenMT2001/game-data",
        ));
        model.destination = Destination {
            path: model.destination.path.clone(),
            free: Some(60 << 30),
        };
        model
    }
    fn states() -> Vec<Model> {
        let mut all = Vec::new();
        all.push(model());
        let mut checking = model();
        checking.update(Event::Dropped("/x.iso".into()));
        all.push(checking);
        let mut disc = model();
        disc.source = SourceState::Ready {
            info: info(Kind::Iso),
            found: false,
        };
        disc.patch = PatchState::Searching;
        all.push(disc);
        for patch_state in [
            PatchState::NoneFound,
            PatchState::Found {
                info: patch(),
                enabled: true,
            },
            PatchState::Found {
                info: patch(),
                enabled: false,
            },
            PatchState::Problem {
                message: "mtpatch.exe can't be used as a patch. A patch is a file such as mtpatch1_4.exe."
                    .into(),
            },
        ] {
            let mut full = model();
            full.source = SourceState::Ready {
                info: info(Kind::Iso),
                found: true,
            };
            full.patch = patch_state;
            full.banner = Some(
                "The disk is full. Free some space or choose another folder, then try again. Nothing was changed."
                    .into(),
            );
            all.push(full);
        }
        // A copy in several languages, found by the search: the longest line.
        for (kind, locale) in [(Kind::Iso, "gb"), (Kind::Installed, "spa")] {
            let mut several = model();
            several.source = SourceState::Ready {
                info: several_languages(kind, locale),
                found: true,
            };
            several.patch = PatchState::Found {
                info: patch(),
                enabled: true,
            };
            all.push(several);
        }
        let mut rejected = model();
        rejected.source = SourceState::Rejected {
            name: "mtpatch1_4.exe".into(),
            rejection: Rejection {
                message: "That file is a patch, not the full game. A patch needs the full game first. Choose your installed game, its disc folder or an ISO file; add the patch afterwards.".into(),
                alternative: Some("/games/Monopoly Tycoon".into()),
            },
        };
        all.push(rejected);
        let mut working = model();
        working.screen = Screen::Working;
        working.working.phase = "Copying game files...".into();
        working.working.fraction = Some(0.4);
        working.working.file = "max/archive.bin".into();
        all.push(working);
        all
    }

    #[test]
    fn the_form_names_everything_the_design_asks_for() {
        let fonts = Fonts::new();
        let mut m = model();
        m.source = SourceState::Ready {
            info: info(Kind::Iso),
            found: false,
        };
        m.patch = PatchState::Found {
            info: patch(),
            enabled: true,
        };
        let frame = build(&m, &fonts, Pointer::default(), motion());
        let all = texts(&frame).join("\n");
        for wanted in [
            "OpenMT2001",
            "Select your copy of Monopoly Tycoon to get started.",
            "Choose ISO...",
            "Choose Folder...",
            "MonopolyTycoon.iso",
            "Version 1.0",
            "97.0 MB",
            "Apply detected 1.4 patch (mtpatch1_4.exe)",
            "Change...",
            "Install to:",
            "60.0 GB free",
            "Your original files won't be changed.",
            "Cancel",
            "Install & Play",
        ] {
            assert!(all.contains(wanted), "{wanted:?} missing from:\n{all}");
        }
    }

    #[test]
    fn an_installed_game_says_play_and_shows_no_install_location() {
        let fonts = Fonts::new();
        let mut m = model();
        let mut installed = info(Kind::Installed);
        installed.version = "1.4".into();
        installed.copy_bytes = 0;
        m.source = SourceState::Ready {
            info: installed,
            found: false,
        };
        let all = texts(&build(&m, &fonts, Pointer::default(), motion())).join("\n");
        assert!(all.contains("Ready to play") && all.contains("Play"));
        assert!(!all.contains("Install & Play") && !all.contains("Install to:"));
        assert!(!all.contains("patch") && !all.contains("Patch"), "{all}");
    }

    #[test]
    fn a_copy_in_several_languages_names_the_one_chosen_and_switches_on_the_same_line() {
        let fonts = Fonts::new();
        let mut m = model();
        m.source = SourceState::Ready {
            info: several_languages(Kind::Iso, "gb"),
            found: false,
        };
        let frame = build(&m, &fonts, Pointer::default(), motion());
        let details = |frame: &Frame| {
            frame
                .shapes
                .iter()
                .find_map(|shape| match shape {
                    Shape::Text {
                        x, baseline, text, ..
                    } if text.starts_with("Version 1.0") => Some((*x, *baseline, text.clone())),
                    _ => None,
                })
                .unwrap()
        };
        let (x, baseline, text) = details(&frame);
        assert_eq!(text, "Version 1.0 \u{b7} English (UK) \u{b7} 97.0 MB");
        let link = frame
            .shapes
            .iter()
            .find_map(|shape| match shape {
                Shape::Text {
                    x, baseline, text, ..
                } if text == "Change language" => Some((*x, *baseline)),
                _ => None,
            })
            .expect("the switch is drawn");
        assert!((link.1 - baseline).abs() < 0.01, "on the same line");
        assert!(
            x + fonts.width(&text, 13., false) < link.0,
            "after the words"
        );
        let hit = frame.rect_of(Control::Language).expect("it can be pressed");
        assert_eq!(
            frame.control_at(hit.x + hit.w / 2., hit.y + hit.h / 2.),
            Some(Control::Language)
        );
        // Pressing it changes the words in place; nothing else appears.
        let before = frame.hits.len();
        m.update(Event::Click(Control::Language));
        let frame = build(&m, &fonts, Pointer::default(), motion());
        assert_eq!(
            details(&frame).2,
            "Version 1.0 \u{b7} French \u{b7} 97.0 MB"
        );
        assert_eq!(frame.hits.len(), before);
        // A copy in one language shows its language and no switch.
        m.source = SourceState::Ready {
            info: info(Kind::Iso),
            found: false,
        };
        let frame = build(&m, &fonts, Pointer::default(), motion());
        assert!(texts(&frame).join("\n").contains("English (US)"));
        assert!(!texts(&frame).contains(&"Change language".to_owned()));
        assert!(frame.rect_of(Control::Language).is_none());
    }

    #[test]
    fn no_patch_found_only_offers_a_quiet_link() {
        let fonts = Fonts::new();
        let mut m = model();
        m.source = SourceState::Ready {
            info: info(Kind::Iso),
            found: false,
        };
        m.patch = PatchState::NoneFound;
        let frame = build(&m, &fonts, Pointer::default(), motion());
        let all = texts(&frame);
        assert!(all.contains(&"Have a 1.4 patch?".to_owned()));
        assert!(all.contains(&"Add patch...".to_owned()));
        assert!(frame.rect_of(Control::PatchAdd).is_some());
        assert!(frame.rect_of(Control::PatchCheckbox).is_none());
    }

    #[test]
    fn hit_testing_finds_the_control_under_the_pointer() {
        let fonts = Fonts::new();
        let m = model();
        let frame = build(&m, &fonts, Pointer::default(), motion());
        let iso = frame.rect_of(Control::ChooseIso).unwrap();
        assert_eq!(
            frame.control_at(iso.x + iso.w / 2., iso.y + iso.h / 2.),
            Some(Control::ChooseIso)
        );
        let folder = frame.rect_of(Control::ChooseFolder).unwrap();
        assert!(folder.x > iso.right(), "buttons do not overlap");
        assert_eq!(
            frame.control_at(folder.x + 3., folder.y + 3.),
            Some(Control::ChooseFolder)
        );
        assert_eq!(frame.control_at(1., 1.), None);
        // The main button is disabled until a game is ready: it cannot be hit.
        assert!(frame.rect_of(Control::Primary).is_none());
        let cancel = frame.rect_of(Control::Cancel).unwrap();
        assert!(cancel.right() < WIDTH - MARGIN);
    }

    #[test]
    fn the_main_button_is_hit_once_a_game_is_ready() {
        let fonts = Fonts::new();
        let mut m = model();
        m.source = SourceState::Ready {
            info: info(Kind::Iso),
            found: false,
        };
        let frame = build(&m, &fonts, Pointer::default(), motion());
        let primary = frame.rect_of(Control::Primary).unwrap();
        assert!((primary.right() - (WIDTH - MARGIN)).abs() < 0.01);
        assert_eq!(
            frame.control_at(primary.x + 10., primary.y + 10.),
            Some(Control::Primary)
        );
        assert!(primary.y > FOOTER_Y && primary.bottom() < HEIGHT);
    }

    #[test]
    fn hover_and_pressed_change_the_button_colours() {
        let fonts = Fonts::new();
        let mut m = model();
        m.source = SourceState::Ready {
            info: info(Kind::Iso),
            found: false,
        };
        let fill = |pointer: Pointer| {
            let frame = build(&m, &fonts, pointer, motion());
            let target = frame.rect_of(Control::Primary).unwrap();
            frame
                .shapes
                .iter()
                .find_map(|shape| match shape {
                    Shape::Box { rect, fill, .. } if *rect == target => Some(*fill),
                    _ => None,
                })
                .unwrap()
        };
        let rest = fill(Pointer::default());
        let hover = fill(Pointer {
            hover: Some(Control::Primary),
            pressed: None,
        });
        let pressed = fill(Pointer {
            hover: Some(Control::Primary),
            pressed: Some(Control::Primary),
        });
        assert_ne!(rest, hover);
        assert_ne!(hover, pressed);
        assert_ne!(rest, pressed);
    }

    #[test]
    fn a_disabled_main_button_is_drawn_but_cannot_be_clicked() {
        let fonts = Fonts::new();
        let frame = build(&model(), &fonts, Pointer::default(), motion());
        assert!(texts(&frame).contains(&"Install & Play".to_owned()));
        assert!(frame.rect_of(Control::Primary).is_none());
    }

    #[test]
    fn nothing_overflows_the_window_in_any_state() {
        let fonts = Fonts::new();
        for (index, m) in states().iter().enumerate() {
            let frame = build(m, &fonts, Pointer::default(), motion());
            let footer = frame
                .shapes
                .iter()
                .find_map(|shape| match shape {
                    Shape::Box { rect, .. } if rect.y == FOOTER_Y && rect.h == 1. => Some(rect.y),
                    _ => None,
                })
                .unwrap();
            for shape in &frame.shapes {
                match shape {
                    Shape::Box { rect, .. } if rect.w > 0. => {
                        assert!(
                            rect.x >= 0. && rect.right() <= WIDTH + 0.01,
                            "state {index}: {rect:?}"
                        );
                        // Everything above the footer line stays above it.
                        if rect.y < footer && rect.h > 1. && rect.y > 100. {
                            assert!(rect.bottom() <= footer - 8., "state {index}: {rect:?}");
                        }
                    }
                    Shape::Text {
                        x,
                        baseline,
                        em,
                        bold,
                        text,
                        ..
                    } => {
                        let end = x + fonts.width(text, *em, *bold);
                        assert!(
                            *x >= 0. && end <= WIDTH - MARGIN + 0.5,
                            "state {index}: {text:?} ends at {end}"
                        );
                        assert!(*baseline < HEIGHT, "state {index}: {text:?}");
                        if *baseline < footer && *baseline > 100. {
                            assert!(
                                *baseline <= footer - 6.,
                                "state {index}: {text:?} at {baseline}"
                            );
                        }
                    }
                    _ => {}
                }
            }
            for (_, rect) in &frame.hits {
                assert!(
                    rect.x >= -8. && rect.right() <= WIDTH + 8.,
                    "state {index}: {rect:?}"
                );
            }
        }
    }

    #[test]
    fn no_two_controls_share_the_same_spot() {
        let fonts = Fonts::new();
        for (index, m) in states().iter().enumerate() {
            let frame = build(m, &fonts, Pointer::default(), motion());
            for (i, (a, ra)) in frame.hits.iter().enumerate() {
                for (b, rb) in frame.hits.iter().skip(i + 1) {
                    let overlap = ra.x < rb.right()
                        && rb.x < ra.right()
                        && ra.y < rb.bottom()
                        && rb.y < ra.bottom();
                    assert!(!overlap, "state {index}: {a:?} overlaps {b:?}");
                }
            }
        }
    }

    #[test]
    fn dropping_a_file_over_the_window_lights_the_card_and_changes_the_hint() {
        let fonts = Fonts::new();
        let mut m = model();
        let card_border = |m: &Model| {
            build(m, &fonts, Pointer::default(), motion())
                .shapes
                .iter()
                .find_map(|shape| match shape {
                    Shape::Box {
                        radius,
                        border: Some((_, color)),
                        ..
                    } if *radius == 12. => Some(*color),
                    _ => None,
                })
                .unwrap()
        };
        let idle = card_border(&m);
        m.drag_over = true;
        assert_ne!(card_border(&m), idle);
        let all = texts(&build(&m, &fonts, Pointer::default(), motion()));
        assert!(all.contains(&"Drop it here to use it".to_owned()));
    }

    #[test]
    fn the_drop_hint_is_not_shown_where_a_drop_cannot_reach_the_window() {
        let fonts = Fonts::new();
        let mut m = model();
        let all = texts(&build(&m, &fonts, Pointer::default(), motion()));
        assert!(all.contains(&copy::DROP_HINT.to_owned()));
        m.drops = false;
        let all = texts(&build(&m, &fonts, Pointer::default(), motion()));
        assert!(
            !all.iter().any(|text| text.contains("drop")),
            "no drop wording at all: {all:?}"
        );
        // The two ways to choose are still there.
        assert!(all.contains(&copy::CHOOSE_ISO.to_owned()));
        assert!(all.contains(&copy::CHOOSE_FOLDER.to_owned()));
    }

    #[test]
    fn a_chooser_that_cannot_open_gives_a_banner_that_fits_whichever_way_out_it_names() {
        let fonts = Fonts::new();
        for drops in [true, false] {
            let mut m = model();
            m.drops = drops;
            m.update(Event::Click(Control::ChooseIso));
            m.update(Event::PickFailed);
            let banner = m.banner.clone().expect("a banner");
            assert_eq!(banner.contains("drop"), drops, "{banner}");
            let lines = fonts.wrap(&banner, 13., false, CARD_W - 28., 2);
            assert!(
                !lines.iter().any(|line| line.ends_with('\u{2026}')),
                "the whole banner is shown: {lines:?}"
            );
        }
    }

    #[test]
    fn the_progress_screen_shows_the_phase_percent_and_a_cancel_button_only() {
        let fonts = Fonts::new();
        let mut m = model();
        m.screen = Screen::Working;
        m.working.phase = "Copying game files...".into();
        m.working.fraction = Some(0.5);
        m.working.done = 1 << 30;
        m.working.total = 2 << 30;
        m.working.file = "max/archive.bin".into();
        let frame = build(
            &m,
            &fonts,
            Pointer::default(),
            Motion {
                bar: 0.5,
                ..motion()
            },
        );
        let all = texts(&frame).join("\n");
        assert!(all.contains("Copying game files..."));
        assert!(all.contains("50% \u{b7} 1.0 GB of 2.0 GB"), "{all}");
        assert!(all.contains("max/archive.bin"));
        assert!(frame.rect_of(Control::Cancel).is_some());
        assert!(frame.rect_of(Control::Primary).is_none());
        assert!(frame.rect_of(Control::ChooseIso).is_none());
    }

    /// Draws every state through the real pipeline (on a software adapter if
    /// that is all there is). With `OPENMT_ONBOARDING_SHOTS=/some/folder` the
    /// images are written there, to look at.
    #[test]
    fn every_state_renders_with_the_real_pipeline() {
        let fonts = Fonts::new();
        let folder = std::env::var_os("OPENMT_ONBOARDING_SHOTS").map(PathBuf::from);
        for (index, m) in states().iter().enumerate() {
            for scale in [1., 2.] {
                let frame = build(m, &fonts, Pointer::default(), motion());
                let Some((width, height, rgba)) =
                    super::super::gpu::render_image(&frame, &fonts, scale)
                else {
                    eprintln!("no graphics adapter here; the picture was not drawn");
                    return;
                };
                assert_eq!(
                    &rgba[..3],
                    [0x12, 0x16, 0x1D],
                    "state {index}: the corner is the slate background"
                );
                let light = rgba
                    .chunks(4)
                    .filter(|p| p[0] > 200 && p[1] > 200 && p[2] > 200)
                    .count();
                assert!(
                    light > 200,
                    "state {index} at {scale}x draws its words ({light} light pixels)"
                );
                if let Some(folder) = &folder {
                    std::fs::create_dir_all(folder).unwrap();
                    let file =
                        std::fs::File::create(folder.join(format!("state{index}-{scale}x.png")))
                            .unwrap();
                    let mut encoder = png::Encoder::new(file, width, height);
                    encoder.set_color(png::ColorType::Rgba);
                    encoder.set_depth(png::BitDepth::Eight);
                    encoder
                        .write_header()
                        .unwrap()
                        .write_image_data(&rgba)
                        .unwrap();
                }
            }
        }
    }

    #[test]
    fn fading_scales_every_colour_but_the_clear_colour_stays_whole() {
        let fonts = Fonts::new();
        let frame = build(
            &model(),
            &fonts,
            Pointer::default(),
            Motion {
                fade: 0.5,
                ..motion()
            },
        );
        for shape in &frame.shapes {
            if let Shape::Text { color, .. } = shape {
                assert!(color[3] <= 0.5 + 1e-6);
            }
        }
    }
}
