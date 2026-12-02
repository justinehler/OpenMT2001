//! Incremental source-owned Build manager (439be0/420f20). The retained
//! catalog supplies geometry; executable descriptions and images are borrowed
//! from their real resource owner. No complete process graph is activated here.
use super::{typed_panel::*, *};
use crate::intro::camera_live::visual_construction::{ImageRef, Visual};

pub struct RegionDescription {
    pub name: String,
    pub colors: [u32; 4],
}
pub struct StageDescription {
    pub name: String,
    pub image: usize,
}
/// Descriptions are executable resource data, never localized text embedded in
/// this constructor. Images are the already registered process image owners.
pub struct Resources {
    pub regions: [RegionDescription; 6],
    pub stages: [StageDescription; 4],
    pub images: BTreeMap<usize, ImageRef>,
    pub stage_images: [usize; 5],
}
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ConstructionPhase {
    Bound,
    Stages,
    Controls,
    Complete,
    Failed,
}
pub struct Region {
    pub bounds: [f32; 4],
    pub colors: [u32; 4],
}
pub struct Stage {
    pub id: WidgetId,
    pub bounds: [f32; 4],
    pub visual: Visual,
    pub disabled: u8,
    pub shown: u8,
}
pub struct BuildManager {
    pub owner: PanelOwner,
    pub regions: Vec<Region>,
    pub stages: Vec<Box<Stage>>,
    pub controls: Vec<Box<Control>>,
    pub phase: ConstructionPhase,
    pub window: RetainedText,
    pub quality_flags: [u8; 3],
    pub category: Option<u32>,
    pub picked: Option<u32>,
    pub selected_item: Option<i32>,
    pub locked_catalog: Option<i32>,
    pub committed: bool,
    pub step: Option<u32>,
}
impl BuildManager {
    pub fn begin(builder: &mut Builder) -> Result<Self, String> {
        Ok(Self {
            owner: PanelOwner::bind(builder, PanelId::G, values::BUILD_OWNER_SPAN, None)?,
            regions: Vec::new(),
            stages: Vec::new(),
            controls: Vec::new(),
            phase: ConstructionPhase::Bound,
            window: RetainedText::new([0.; 4]),
            quality_flags: [0; 3],
            category: None,
            picked: None,
            selected_item: None,
            locked_catalog: None,
            committed: false,
            step: None,
        })
    }
    /// First 420f20 allocation prefix. Retain each child before any initializer
    /// can fail. Later labels/lists/sliders must return before finish_layout.
    pub fn construct_stages(
        &mut self,
        builder: &mut Builder,
        resources: &Resources,
    ) -> Result<(), String> {
        if self.phase != ConstructionPhase::Bound {
            return Err("Build manager stage construction cannot replay".into());
        }
        self.phase = ConstructionPhase::Failed;
        for description in &resources.regions {
            self.regions.push(Region {
                bounds: named(builder, PanelId::G, &description.name)?,
                colors: description.colors,
            });
        }
        for (index, description) in resources.stages.iter().enumerate() {
            let mut bounds = named(builder, PanelId::G, &description.name)?;
            bounds[1] -= values::BUILD_STAGE_OFFSETS[index];
            bounds[3] -= values::BUILD_STAGE_OFFSETS[index];
            let id = self.owner.child(index as u32);
            self.stages.push(Box::new(Stage {
                id,
                bounds,
                visual: Visual::normal_fields(),
                disabled: 0,
                shown: 1,
            }));
            let stage = self.stages.last_mut().unwrap();
            stage.visual.initialize442600(bounds)?;
            //442760 images retain the supplied normal/down/disabled/hover/extra
            //identities; 442780 then installs the separate icon rectangle/image.
            for (offset, slot) in [0x300, 0x304, 0x308, 0x30c, 0x310]
                .into_iter()
                .zip(resources.stage_images)
            {
                stage.visual.images.insert(
                    offset,
                    *resources
                        .images
                        .get(&slot)
                        .ok_or("Build stage style image absent")?,
                );
            }
            stage
                .visual
                .images
                .insert(0x348, stage.visual.images[&0x300]);
            stage.visual.images.insert(
                0x32c,
                *resources
                    .images
                    .get(&description.image)
                    .ok_or("Build stage icon absent")?,
            );
            stage.visual.icon_bounds = [bounds[0], bounds[1], bounds[2], bounds[3], 0.5];
            stage
                .visual
                .scalars
                .insert(0x13c, values::BUILD_CONTROL_MODE);
        }
        self.stages.last_mut().unwrap().disabled = 1;
        self.phase = ConstructionPhase::Stages;
        Ok(())
    }
}

/// Scalar resource measurements are normalized by the image owner before this
/// constructor borrows them. No duplicate image registry is created here.
pub struct ControlResources {
    pub space: Vec<u8>,
    pub dimensions: Vec<u8>,
    pub floors: Vec<u8>,
    pub time: Vec<u8>,
    pub design: Vec<u8>,
    pub button_size: [i32; 2],
    pub quality_size: [i32; 2],
    pub arrow_size: [i32; 2],
    pub row_size: [i32; 2],
    pub indicator_arrow_size: [[i32; 2]; 2],
    pub cancel_images: [usize; 5],
    pub confirm_images: [usize; 5],
    pub quality_image: usize,
    pub quality_active_image: usize,
    pub back_images: [usize; 5],
    pub heading_background: u32,
}
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Role {
    Title,
    Cancel,
    Confirm,
    KindList,
    KindHeading,
    KindSelection,
    Tab(usize),
    Catalog,
    CatalogHeading,
    CatalogSelection,
    CatalogScroll,
    Products,
    ProductsHeading,
    DimensionsHeading,
    Dimensions,
    FootprintHeading,
    FloorSlider,
    FloorHeading,
    Floors,
    Time,
    DesignSlider,
    DesignHeading,
    Design,
    StockHeading,
    Stock,
    Footer,
    Quality(usize),
    QualityCaption(usize),
    Header,
    Quote,
    Back(usize),
}
pub struct ProfileRow {
    pub identifier: u32,
    pub marker: i32,
    pub separator: u8,
    pub icon: i32,
}
pub struct ProfileRows {
    pub text: RetainedText,
    pub selected: i32,
    pub current: i32,
    pub count: usize,
    pub capacity: usize,
    pub slots: Vec<Option<ProfileRow>>,
    pub indicator: Option<WidgetId>,
    pub focused: u8,
    pub latched: u8,
    pub hover: i32,
}
impl ProfileRows {
    fn born() -> Self {
        Self {
            text: RetainedText::new([0.; 4]),
            selected: -1,
            current: 0,
            count: 0,
            capacity: 0,
            slots: (0..values::BUILD_PROFILE_LIMIT).map(|_| None).collect(),
            indicator: None,
            focused: 0,
            latched: 0,
            hover: 0,
        }
    }
    fn initialize(&mut self, bounds: [f32; 4], fonts: &mut Fonts) -> Result<(), String> {
        self.text.text.set_font(fonts, values::BUILD_TEXT_FONT)?;
        self.text.text.gap = values::BUILD_PROFILE_GAP;
        self.text.text.inset = values::BUILD_PROFILE_HORIZONTAL;
        self.text.align(fonts)?;
        let [x, y] = values::BUILD_PROFILE_INSET;
        self.text.text.extent440900([
            bounds[0] + x,
            bounds[1] + y,
            bounds[2] - x,
            bounds[3] - y,
        ])?;
        // Empty constructor text has no X reads; measure reaches the real shared
        // font selector and computes its retained measured extent.
        self.text.text.measure(fonts)
    }
    pub fn capacity(&mut self, count: usize) -> Result<(), String> {
        if count > self.slots.len() {
            return Err("Build profile capacity exceeds retained storage".into());
        }
        self.capacity = count;
        self.selected = -1;
        self.count = 0;
        self.text.clear()?;
        for slot in self.slots.iter_mut().take(count) {
            *slot = Some(ProfileRow {
                identifier: u32::MAX,
                marker: -1,
                separator: 0,
                icon: -1,
            });
        }
        Ok(())
    }
    pub fn append_identifier(
        &mut self,
        row: usize,
        id: u32,
        fonts: &mut Fonts,
    ) -> Result<(), String> {
        if row >= self.capacity {
            return Err("Build profile row outside active capacity".into());
        }
        self.slots[row]
            .as_mut()
            .ok_or("Build profile row uninitialized")?
            .identifier = id;
        self.text.identifier(fonts, id)?;
        self.count += 1;
        Ok(())
    }
    pub fn append_literal(
        &mut self,
        row: usize,
        bytes: &[u8],
        fonts: &mut Fonts,
    ) -> Result<(), String> {
        if row >= self.capacity {
            return Err("Build profile row outside active capacity".into());
        }
        self.text
            .text
            .literal441770_unaligned(fonts, bytes, &mut self.text.x)?;
        self.count += 1;
        Ok(())
    }
}
pub struct RichRows {
    pub texts: [RetainedText; 3],
    pub chosen: i32,
    pub selectable: u8,
    pub selected: Vec<u8>,
    pub indicator: Option<WidgetId>,
}
pub struct Arrow {
    pub key: u32,
    pub visual: Visual,
    pub disabled: u8,
}
pub struct Indicator {
    pub track: [f32; 4],
    pub bounds: [f32; 4],
    pub vertical: bool,
    pub position: i32,
    pub extent: f32,
    pub active: u8,
    pub disabled: u8,
    pub dragging: u8,
    pub center: f32,
    pub attached: Option<WidgetId>,
    pub arrows: Vec<Box<Arrow>>,
}
pub enum Body {
    Text(RetainedText),
    Visual(Visual),
    Profile(ProfileRows),
    Rich(RichRows),
    Indicator(Indicator),
}
pub struct Control {
    pub id: WidgetId,
    pub role: Role,
    pub bounds: [f32; 4],
    pub shown: u8,
    pub disabled: u8,
    pub body: Body,
}
impl BuildManager {
    fn push(&mut self, role: Role, bounds: [f32; 4], body: Body) -> usize {
        let key = self.owner.panel.children.len() as u32;
        let id = self.owner.child(key);
        self.controls.push(Box::new(Control {
            id,
            role,
            bounds,
            shown: 1,
            disabled: 0,
            body,
        }));
        self.controls.len() - 1
    }
    pub fn control(&self, role: Role) -> Result<&Control, String> {
        self.controls
            .iter()
            .find(|c| c.role == role)
            .map(|c| &**c)
            .ok_or("Build control absent".into())
    }
    fn control_mut(&mut self, role: Role) -> Result<&mut Control, String> {
        self.controls
            .iter_mut()
            .find(|c| c.role == role)
            .map(|c| &mut **c)
            .ok_or("Build control absent".into())
    }
    fn text_mut(&mut self, role: Role) -> Result<&mut RetainedText, String> {
        match &mut self.control_mut(role)?.body {
            Body::Text(t) => Ok(t),
            _ => Err("Build control is not Text".into()),
        }
    }
    fn literal(text: &mut RetainedText, fonts: &mut Fonts, bytes: &[u8]) -> Result<(), String> {
        text.clear()?;
        text.text.literal441770_unaligned(fonts, bytes, &mut text.x)
    }
    fn text(
        &mut self,
        role: Role,
        bounds: [f32; 4],
        font: u32,
        fonts: &mut Fonts,
    ) -> Result<(), String> {
        let i = self.push(role, bounds, Body::Text(RetainedText::new([0.; 4])));
        let Body::Text(t) = &mut self.controls[i].body else {
            unreachable!()
        };
        t.text.extent440900(bounds)?;
        if font == values::BUILD_QUALITY_FONT {
            Ok(())
        } else {
            t.text.set_font(fonts, font)
        }
    }
    fn identifier(
        &mut self,
        role: Role,
        id: u32,
        color: u32,
        style: u32,
        fonts: &mut Fonts,
    ) -> Result<(), String> {
        let t = self.text_mut(role)?;
        t.clear()?;
        t.identifier(fonts, id)?;
        t.text.colors[..t.text.group.count as usize].fill(color as u8);
        t.text.style440650(
            style,
            values::PANEL_KEEP_STYLE_OFFSET,
            values::PANEL_KEEP_STYLE_OFFSET,
        );
        Ok(())
    }
    fn visual(
        &mut self,
        role: Role,
        bounds: [f32; 4],
        images: [Option<usize>; 5],
        bank: &Resources,
    ) -> Result<(), String> {
        let i = self.push(role, bounds, Body::Visual(Visual::normal_fields()));
        let Body::Visual(v) = &mut self.controls[i].body else {
            unreachable!()
        };
        v.initialize442600(bounds)?;
        for (offset, index) in [0x300, 0x304, 0x308, 0x30c, 0x310].into_iter().zip(images) {
            v.images.insert(
                offset,
                match index {
                    Some(i) => *bank.images.get(&i).ok_or("Build control image absent")?,
                    None => ImageRef::Invalid,
                },
            );
        }
        v.images.insert(0x348, v.images[&0x300]);
        if !matches!(role, Role::Quality(_)) {
            v.scalars.insert(0x13c, values::BUILD_CONTROL_MODE);
        }
        Ok(())
    }
    fn visual_caption(&mut self, role: Role, id: u32, fonts: &mut Fonts) -> Result<(), String> {
        let Body::Visual(v) = &mut self.control_mut(role)?.body else {
            unreachable!()
        };
        v.caption.set_font(fonts, values::BUILD_BUTTON_FONT)?;
        v.caption.style440650(
            values::PANEL_CENTER_STYLE,
            values::PANEL_KEEP_STYLE_OFFSET,
            values::PANEL_KEEP_STYLE_OFFSET,
        );
        if role == Role::Confirm {
            v.caption_identifier442960(fonts, id)
        } else {
            let x = v.caption_x.get_or_insert_with(Vec::new);
            v.caption.identifier441220_unaligned(fonts, id, x)
        }
    }
    fn line(&self, top: f32) -> [f32; 4] {
        let b = self.regions[0].bounds;
        [
            b[0],
            b[1] + top,
            b[2],
            b[1] + top + values::BUILD_LINE_HEIGHT,
        ]
    }
    fn row(
        &mut self,
        list: Option<Role>,
        heading: Role,
        selection: Option<Role>,
        top: f32,
        height: f32,
        fonts: &mut Fonts,
        r: &ControlResources,
    ) -> Result<(), String> {
        let title = self.line(top);
        let body = [title[0], title[3], title[2], title[3] + height];
        if let Some(role) = list {
            let i = self.push(role, body, Body::Profile(ProfileRows::born()));
            let Body::Profile(p) = &mut self.controls[i].body else {
                unreachable!()
            };
            p.initialize(body, fonts)?;
        }
        self.text(heading, title, values::BUILD_TEXT_FONT, fonts)?;
        {
            let t = self.text_mut(heading)?;
            t.text.background = 1;
            t.text.background_color = r.heading_background;
        }
        if let Some(role) = selection {
            let bounds = [
                body[0],
                body[1],
                body[2],
                body[1] + values::BUILD_LINE_HEIGHT,
            ];
            self.text(role, bounds, values::BUILD_QUALITY_FONT, fonts)?;
            let t = self.text_mut(role)?;
            Self::literal(t, fonts, &r.space)?;
            t.text.set_font(fonts, values::BUILD_TEXT_FONT)?;
            t.text.background = 1;
            t.text.background_color = values::BUILD_VALUE_BACKGROUND;
        }
        Ok(())
    }
    fn indicator(
        &mut self,
        role: Role,
        x: i32,
        y: i32,
        length: i32,
        vertical: bool,
        bank: &Resources,
        r: &ControlResources,
    ) -> Result<(), String> {
        let [w, h] = r.row_size;
        let inset = values::BUILD_INDICATOR_INSET;
        let track = if vertical {
            [
                x as f32,
                (y + h + inset) as f32,
                (x + w) as f32,
                (y - h + length - inset) as f32,
            ]
        } else {
            [
                (x + w) as f32,
                (y + inset) as f32,
                (x - w + length) as f32,
                (y + h - inset) as f32,
            ]
        };
        let i = self.push(
            role,
            track,
            Body::Indicator(Indicator {
                track,
                bounds: track,
                vertical,
                position: 0,
                extent: values::BUILD_INDICATOR_INITIAL_EXTENT,
                active: 1,
                disabled: 0,
                dragging: 0,
                center: 0.,
                attached: None,
                arrows: Vec::new(),
            }),
        );
        let Body::Indicator(s) = &mut self.controls[i].body else {
            unreachable!()
        };
        let [aw, ah] = r.indicator_arrow_size[usize::from(vertical)];
        for key in 0..2 {
            let (left, top) = if key == 0 {
                (x, y)
            } else if vertical {
                (x, y - h + length)
            } else {
                (x - w + length, y)
            };
            let bounds = [
                left as f32,
                top as f32,
                (left + aw) as f32,
                (top + ah) as f32,
            ];
            s.arrows.push(Box::new(Arrow {
                key: key as u32,
                visual: Visual::normal_fields(),
                disabled: 0,
            }));
            let a = s.arrows.last_mut().unwrap();
            a.visual.initialize442600(bounds)?;
            let indices = values::BUILD_INDICATOR_ARROW_IMAGES[usize::from(vertical)][key];
            super::clock_construction::assign_images(
                &mut a.visual,
                &bank.images,
                indices.map(Some),
            )?;
            a.visual.scalars.insert(
                0x13c,
                if vertical {
                    values::PANEL_CENTER_STYLE
                } else {
                    values::BUILD_CONTROL_MODE
                },
            );
        }
        if track[3] - track[1] < values::BUILD_INDICATOR_MINIMUM {
            let grow = (values::BUILD_INDICATOR_MINIMUM - (track[3] - track[1])) * 0.5;
            s.bounds[1] -= grow;
            s.bounds[3] += grow;
        }
        let adjusted = s.bounds;
        self.controls[i].bounds = adjusted;
        Ok(())
    }
    /// Completes the remaining allocation graph. Texts are separate allocated
    /// owners; embedded captions and indicator arrows never enter the root list.
    pub fn construct_controls(
        &mut self,
        bank: &Resources,
        r: &ControlResources,
        fonts: &mut Fonts,
    ) -> Result<(), String> {
        if self.phase != ConstructionPhase::Stages {
            return Err("Build controls require the retained stage frontier".into());
        }
        self.phase = ConstructionPhase::Failed;
        self.controls_inner(bank, r, fonts)?;
        self.phase = ConstructionPhase::Controls;
        Ok(())
    }
    fn controls_inner(
        &mut self,
        bank: &Resources,
        r: &ControlResources,
        fonts: &mut Fonts,
    ) -> Result<(), String> {
        self.window.text.extent440900(self.regions[0].bounds)?;
        let mut title = self.regions[3].bounds;
        title[0] += values::BUILD_TITLE_INSET;
        title[2] += values::BUILD_TITLE_INSET;
        title[3] = self.regions[4].bounds[3];
        self.text(Role::Title, title, values::BUILD_QUALITY_FONT, fonts)?;
        Self::literal(self.text_mut(Role::Title)?, fonts, &r.space)?;
        self.text_mut(Role::Title)?.text.style440650(
            values::PANEL_CENTER_STYLE,
            values::PANEL_KEEP_STYLE_OFFSET,
            values::PANEL_KEEP_STYLE_OFFSET,
        );
        self.text_mut(Role::Title)?
            .text
            .set_font(fonts, values::BUILD_TITLE_FONT)?;
        let b = self.regions[0].bounds;
        let [w, h] = r.button_size.map(|v| v as f32);
        let y = b[1] + values::BUILD_BUTTON_TOP;
        let x = b[2] - w - values::BUILD_TITLE_INSET;
        self.visual(
            Role::Cancel,
            [x, y, x + w, y + h],
            r.cancel_images.map(Some),
            bank,
        )?;
        self.visual_caption(Role::Cancel, values::BUILD_TEXT_IDS[0], fonts)?;
        let x = b[0] + values::BUILD_TITLE_INSET;
        self.visual(
            Role::Confirm,
            [x, y, x + w, y + h],
            r.confirm_images.map(Some),
            bank,
        )?;
        self.visual_caption(Role::Confirm, values::BUILD_TEXT_IDS[1], fonts)?;
        self.row(
            Some(Role::KindList),
            Role::KindHeading,
            Some(Role::KindSelection),
            0.,
            values::BUILD_KIND_HEIGHT,
            fonts,
            r,
        )?;
        self.identifier(
            Role::KindHeading,
            values::BUILD_TEXT_IDS[2],
            values::BUILD_HEADING_COLOR_INDEX,
            values::PANEL_CENTER_STYLE,
            fonts,
        )?;
        for i in 0..3 {
            let mut bounds =
                self.line(values::BUILD_LINE_HEIGHT + i as f32 * values::BUILD_TAB_ADVANCE);
            bounds[2] -= values::BUILD_TAB_RIGHT_INSET;
            self.visual(Role::Tab(i), bounds, [None; 5], bank)?;
            self.control_mut(Role::Tab(i))?.shown = 0;
        }
        let span = values::BUILD_CATALOG_HEIGHT_SUBTRACTIONS
            .into_iter()
            .fold(b[3] - b[1], |v, s| v - s)
            .trunc();
        let title = self.line(values::BUILD_CATALOG_TOP);
        let body = [
            b[0],
            title[3],
            b[2] - r.row_size[0] as f32,
            title[3] + span - values::BUILD_CATALOG_BOTTOM_INSET,
        ];
        let i = self.push(
            Role::Catalog,
            body,
            Body::Rich(RichRows {
                texts: std::array::from_fn(|_| RetainedText::new([0.; 4])),
                chosen: -1,
                selectable: 0,
                selected: Vec::new(),
                indicator: None,
            }),
        );
        let Body::Rich(c) = &mut self.controls[i].body else {
            unreachable!()
        };
        for t in &mut c.texts {
            t.text.extent440900(body)?;
            t.clear()?;
        }
        for (t, style) in c.texts.iter_mut().zip(values::BUILD_CATALOG_STYLES) {
            t.text.style440650(style[0] as u32, style[1], style[2]);
            t.text.gap = values::BUILD_CATALOG_TEXT_GAP;
            t.text.set_font(fonts, values::BUILD_TEXT_FONT)?;
        }
        c.selectable = 1;
        self.text(Role::CatalogHeading, title, values::BUILD_TEXT_FONT, fonts)?;
        {
            let t = self.text_mut(Role::CatalogHeading)?;
            t.text.background = 1;
            t.text.background_color = r.heading_background;
        }
        self.text(
            Role::CatalogSelection,
            [b[0], body[1], b[2], body[1] + values::BUILD_LINE_HEIGHT],
            values::BUILD_QUALITY_FONT,
            fonts,
        )?;
        {
            let t = self.text_mut(Role::CatalogSelection)?;
            Self::literal(t, fonts, &r.space)?;
            t.text.set_font(fonts, values::BUILD_TEXT_FONT)?;
            t.text.background = 1;
            t.text.background_color = values::BUILD_VALUE_BACKGROUND;
        }
        self.indicator(
            Role::CatalogScroll,
            (b[2] - r.row_size[0] as f32).trunc() as i32,
            body[1].trunc() as i32,
            (body[3] - body[1] + values::BUILD_CATALOG_BOTTOM_INSET).trunc() as i32,
            true,
            bank,
            r,
        )?;
        let catalog_id = self.control(Role::Catalog)?.id;
        let scroll_id = self.control(Role::CatalogScroll)?.id;
        if let Body::Rich(c) = &mut self.control_mut(Role::Catalog)?.body {
            c.indicator = Some(scroll_id);
        }
        if let Body::Indicator(s) = &mut self.control_mut(Role::CatalogScroll)?.body {
            s.attached = Some(catalog_id);
        }
        self.set_indicator_active(Role::CatalogScroll, 0)?;
        let span = values::BUILD_PRODUCTS_HEIGHT_SUBTRACTIONS
            .into_iter()
            .fold(b[3] - b[1], |v, s| v - s)
            .trunc();
        self.row(
            Some(Role::Products),
            Role::ProductsHeading,
            None,
            span,
            values::BUILD_PRODUCTS_TOP,
            fonts,
            r,
        )?;
        if let Body::Profile(p) = &mut self.control_mut(Role::Products)?.body {
            p.capacity(values::BUILD_PRODUCTS_CAPACITY)?;
        }
        self.identifier(
            Role::ProductsHeading,
            values::BUILD_TEXT_IDS[3],
            values::BUILD_HEADING_COLOR_INDEX,
            values::PANEL_CENTER_STYLE,
            fonts,
        )?;
        self.row(
            None,
            Role::DimensionsHeading,
            Some(Role::Dimensions),
            values::BUILD_DIMENSIONS_TOP,
            values::BUILD_DIMENSIONS_HEIGHT,
            fonts,
            r,
        )?;
        self.identifier(
            Role::DimensionsHeading,
            values::BUILD_TEXT_IDS[4],
            values::BUILD_HEADING_COLOR_INDEX,
            values::PANEL_CENTER_STYLE,
            fonts,
        )?;
        Self::literal(self.text_mut(Role::Dimensions)?, fonts, &r.dimensions)?;
        self.row(
            None,
            Role::FootprintHeading,
            None,
            values::BUILD_FOOTPRINT_TOP,
            values::BUILD_LINE_HEIGHT,
            fonts,
            r,
        )?;
        self.identifier(
            Role::FootprintHeading,
            values::BUILD_TEXT_IDS[5],
            values::BUILD_HEADING_COLOR_INDEX,
            values::PANEL_CENTER_STYLE,
            fonts,
        )?;
        self.indicator(
            Role::FloorSlider,
            b[0].trunc() as i32,
            (b[1] + values::BUILD_FLOOR_SLIDER_TOP).trunc() as i32,
            (b[2] - b[0]).trunc() as i32,
            false,
            bank,
            r,
        )?;
        if let Body::Indicator(s) = &mut self.control_mut(Role::FloorSlider)?.body {
            s.extent = values::BUILD_SLIDER_MAXIMUM;
        }
        self.text(
            Role::FloorHeading,
            self.line(values::BUILD_FLOOR_HEADING_TOP),
            values::BUILD_QUALITY_FONT,
            fonts,
        )?;
        self.text(
            Role::Floors,
            self.line(values::BUILD_FLOOR_HEADING_TOP),
            values::BUILD_QUALITY_FONT,
            fonts,
        )?;
        self.identifier(
            Role::FloorHeading,
            values::BUILD_TEXT_IDS[6],
            values::BUILD_VALUE_COLOR_INDEX,
            values::BUILD_ADJUSTMENT_HEADING_STYLE,
            fonts,
        )?;
        Self::literal(self.text_mut(Role::Floors)?, fonts, &r.floors)?;
        self.text_mut(Role::FloorHeading)?
            .text
            .set_font(fonts, values::BUILD_TEXT_FONT)?;
        self.text_mut(Role::Floors)?
            .text
            .set_font(fonts, values::BUILD_TEXT_FONT)?;
        {
            let t = self.text_mut(Role::FloorHeading)?;
            t.text.colors[..t.text.group.count as usize]
                .fill(values::BUILD_HEADING_COLOR_INDEX as u8);
        }
        self.text_mut(Role::Floors)?.text.style440650(
            values::COMPARISON_AMOUNT_STYLE,
            values::PANEL_KEEP_STYLE_OFFSET,
            values::PANEL_KEEP_STYLE_OFFSET,
        );
        self.text(
            Role::Time,
            self.line(values::BUILD_TIME_TOP),
            values::BUILD_TEXT_FONT,
            fonts,
        )?;
        Self::literal(self.text_mut(Role::Time)?, fonts, &r.time)?;
        {
            let t = self.text_mut(Role::Time)?;
            t.text.background = 1;
            t.text.background_color = values::BUILD_VALUE_BACKGROUND;
            t.text.style = values::PANEL_CENTER_STYLE;
        }
        self.indicator(
            Role::DesignSlider,
            b[0].trunc() as i32,
            (b[1] + values::BUILD_DESIGN_SLIDER_TOP).trunc() as i32,
            (b[2] - b[0]).trunc() as i32,
            false,
            bank,
            r,
        )?;
        if let Body::Indicator(s) = &mut self.control_mut(Role::DesignSlider)?.body {
            s.extent = values::BUILD_SLIDER_MAXIMUM;
        }
        for (head, value, top, id, bytes) in [
            (
                Role::DesignHeading,
                Role::Design,
                values::BUILD_DESIGN_TOP,
                values::BUILD_TEXT_IDS[7],
                &r.design,
            ),
            (
                Role::StockHeading,
                Role::Stock,
                values::BUILD_STOCK_TOP,
                values::BUILD_TEXT_IDS[8],
                &r.space,
            ),
        ] {
            self.text(head, self.line(top), values::BUILD_QUALITY_FONT, fonts)?;
            self.text(value, self.line(top), values::BUILD_QUALITY_FONT, fonts)?;
            self.identifier(
                head,
                id,
                values::BUILD_VALUE_COLOR_INDEX,
                values::BUILD_ADJUSTMENT_HEADING_STYLE,
                fonts,
            )?;
            Self::literal(self.text_mut(value)?, fonts, bytes)?;
            self.text_mut(head)?
                .text
                .set_font(fonts, values::BUILD_TEXT_FONT)?;
            self.text_mut(value)?
                .text
                .set_font(fonts, values::BUILD_TEXT_FONT)?;
            {
                let t = self.text_mut(head)?;
                t.text.colors[..t.text.group.count as usize]
                    .fill(values::BUILD_HEADING_COLOR_INDEX as u8);
            }
            self.text_mut(value)?.text.style = values::COMPARISON_AMOUNT_STYLE;
        }
        self.text(
            Role::Footer,
            self.line(values::BUILD_STOCK_TOP + values::BUILD_LINE_HEIGHT),
            values::BUILD_QUALITY_FONT,
            fonts,
        )?;
        {
            let t = self.text_mut(Role::Footer)?;
            Self::literal(t, fonts, &r.space)?;
            t.text.background = 1;
            t.text.background_color = values::BUILD_VALUE_BACKGROUND;
        }
        let [w, h] = r.quality_size.map(|v| v as f32);
        for i in 0..3 {
            let x = b[0] + values::BUILD_QUALITY_LEFT[i];
            let y = b[1] + values::BUILD_QUALITY_TOP;
            self.visual(
                Role::Quality(i),
                [x, y, x + w, y + h],
                [Some(r.quality_image), None, None, None, None],
                bank,
            )?;
            if i != 0 {
                self.control_mut(Role::Quality(i))?.shown = 0;
            }
            self.text(
                Role::QualityCaption(i),
                [x + w, y, x + w + values::BUILD_QUALITY_TEXT_WIDTH, y + h],
                values::BUILD_QUALITY_FONT,
                fonts,
            )?;
            let t = self.text_mut(Role::QualityCaption(i))?;
            t.text.set_font(fonts, values::BUILD_QUALITY_FONT)?;
            t.text.resize_unaligned(&mut t.x)?;
            let color = if i == 1 {
                values::BUILD_HEADING_COLOR_INDEX
            } else {
                values::BUILD_VALUE_COLOR_INDEX
            };
            t.text.colors[..t.text.group.count as usize].fill(color as u8);
            t.identifier(fonts, values::BUILD_TEXT_IDS[9 + i])?;
            t.text.style440650(
                values::PANEL_LEFT_STYLE,
                values::PANEL_KEEP_STYLE_OFFSET,
                values::PANEL_KEEP_STYLE_OFFSET,
            );
        }
        self.text(
            Role::Header,
            self.line(values::BUILD_HEADER_TOP),
            values::BUILD_TEXT_FONT,
            fonts,
        )?;
        self.identifier(
            Role::Header,
            values::BUILD_TEXT_IDS[12],
            values::BUILD_HEADING_COLOR_INDEX,
            values::PANEL_CENTER_STYLE,
            fonts,
        )?;
        self.text(
            Role::Quote,
            self.line(values::BUILD_QUOTE_TOP),
            values::BUILD_TEXT_FONT,
            fonts,
        )?;
        {
            let t = self.text_mut(Role::Quote)?;
            Self::literal(t, fonts, &r.space)?;
            t.text.background = 1;
            t.text.background_color = values::BUILD_VALUE_BACKGROUND;
            t.text.style = values::PANEL_CENTER_STYLE;
        }
        let [w, h] = r.arrow_size.map(|v| v as f32);
        let x = b[2] - w - values::BUILD_ARROW_INSET;
        for (i, y) in values::BUILD_ARROW_TOP.into_iter().enumerate() {
            let inset = if i == 0 {
                values::BUILD_ARROW_FIRST_BOTTOM_INSET
            } else {
                values::BUILD_ARROW_INSET
            };
            self.visual(
                Role::Back(i),
                [x, y, x + w - values::BUILD_ARROW_INSET, y + h - inset],
                r.back_images.map(Some),
                bank,
            )?;
            self.control_mut(Role::Back(i))?.shown = 0;
        }
        Ok(())
    }
}

impl BuildManager {
    fn select_quality(
        &mut self,
        index: usize,
        bank: &Resources,
        r: &ControlResources,
    ) -> Result<(), String> {
        if index >= self.quality_flags.len() {
            return Err("Build quality index outside retained controls".into());
        }
        self.quality_flags.fill(0);
        for i in 0..self.quality_flags.len() {
            let Body::Visual(v) = &mut self.control_mut(Role::Quality(i))?.body else {
                unreachable!()
            };
            v.images.insert(
                0x300,
                *bank
                    .images
                    .get(&r.quality_image)
                    .ok_or("Build inactive quality image absent")?,
            );
            v.images.insert(0x348, v.images[&0x300]);
            for o in [0x304, 0x308, 0x30c, 0x310] {
                v.images.insert(o, ImageRef::Invalid);
            }
        }
        self.quality_flags[index] = 1;
        let Body::Visual(v) = &mut self.control_mut(Role::Quality(index))?.body else {
            unreachable!()
        };
        v.images.insert(
            0x300,
            *bank
                .images
                .get(&r.quality_active_image)
                .ok_or("Build active quality image absent")?,
        );
        v.images.insert(0x348, v.images[&0x300]);
        Ok(())
    }
    pub fn finish(
        &mut self,
        builder: &mut Builder,
        bank: &Resources,
        r: &ControlResources,
    ) -> Result<(), String> {
        if self.phase != ConstructionPhase::Controls {
            return Err("Build finish requires completed controls".into());
        }
        self.phase = ConstructionPhase::Failed;
        self.select_quality(0, bank, r)?;
        self.owner.finish_layout(builder)?;
        self.phase = ConstructionPhase::Complete;
        Ok(())
    }
}
impl Primary {
    pub fn build_manager(&self) -> Option<&BuildManager> {
        self.build_manager.as_ref()
    }
    pub fn construct_build_manager(
        &mut self,
        bank: &Resources,
        resources: &ControlResources,
        fonts: &mut Fonts,
    ) -> Result<(), String> {
        if self.build_manager.is_some() || self.phase == Phase::Failed {
            return Err("Build manager construction cannot replay".into());
        }
        let next = self
            .group
            .as_ref()
            .map(|g| g.links.len())
            .ok_or("Build manager requires the earlier Primary owners")?;
        if registration::PRIMARY.get(next).map(|e| e.id) != Some(PanelId::G) {
            return Err("Build manager requires Primary registration slot 4".into());
        }
        self.phase = Phase::ConstructingBuildManager;
        let result = (|| {
            self.build_manager = Some(BuildManager::begin(&mut self.builder)?);
            let g = self.build_manager.as_mut().unwrap();
            g.construct_stages(&mut self.builder, bank)?;
            g.construct_controls(bank, resources, fonts)?;
            g.finish(&mut self.builder, bank, resources)?;
            let mut g = self.build_manager.take().unwrap();
            let result = self.register_panel(&mut g.owner);
            self.build_manager = Some(g);
            result
        })();
        self.phase = if result.is_ok() {
            Phase::AwaitingLocator
        } else {
            Phase::Failed
        };
        result
    }
}

/// Synchronous effects owned by the containing game, with no successful
/// default implementations. Preview IDs refer to actual simulation records.
pub trait Host {
    fn layout_enabled(&mut self, enabled: bool) -> Result<(), String>;
    fn build_flag(&mut self, enabled: bool) -> Result<(), String>;
    fn remove_preview(&mut self, category: u32, picked: u32) -> Result<(), String>;
    fn disable_main(&mut self) -> Result<(), String>;
    fn present_main(&mut self) -> Result<(), String>;
    fn clear_main_selection(&mut self) -> Result<(), String>;
    fn main_mode(&mut self, mode: u32) -> Result<(), String>;
    fn catalog_scroll_changed(&mut self, value: i32) -> Result<(), String>;
}
pub struct Show {
    pub main_requested: u8,
    pub landlord: bool,
    pub residential_available: bool,
    pub landscape_available: bool,
    pub property_title: Option<u32>,
    pub property_color: Option<u32>,
}
/// Advanced planner input remains a typed handoff to the simulation/preview
/// controller. Returning one does not apply a build or claim installed input.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Action {
    Confirm,
    SelectQuality(usize),
    Step(u32),
    Kind(u32),
    Catalog(u32),
    Floor(u32),
    Design(u32),
}
impl BuildManager {
    fn ready(&self) -> Result<(), String> {
        if self.phase != ConstructionPhase::Complete {
            return Err("Build manager lifecycle outside completed owner".into());
        }
        self.owner.require_registered()
    }
    fn close_on_error<T>(&mut self, result: Result<T, String>) -> Result<T, String> {
        if result.is_err() {
            self.phase = ConstructionPhase::Failed;
        }
        result
    }
    fn set_indicator_active(&mut self, role: Role, value: u8) -> Result<(), String> {
        let range = if role == Role::CatalogScroll {
            let Body::Rich(r) = &self.control(Role::Catalog)?.body else {
                unreachable!()
            };
            Some(
                (r.texts[0].text.group.count.max(r.texts[1].text.group.count) as i32)
                    .wrapping_sub(r.texts[0].text.visible as i32)
                    .wrapping_add(1) as f32,
            )
        } else {
            None
        };
        let c = self.control_mut(role)?;
        c.shown = value;
        let Body::Indicator(s) = &mut c.body else {
            unreachable!()
        };
        s.active = value;
        if let Some(range) = range {
            s.extent = range;
        }
        let disabled = if value == 0 {
            1
        } else if s.extent <= 0. {
            s.extent = 0.;
            1
        } else {
            0
        };
        c.disabled = disabled;
        s.disabled = disabled;
        for a in &mut s.arrows {
            a.disabled = disabled;
            a.visual.scalars.insert(0x333, disabled as u32);
            if disabled != 0 {
                a.visual.scalars.insert(0x335, 0);
            }
        }
        Ok(())
    }
    fn reset_inner(
        &mut self,
        host: &mut impl Host,
        bank: &Resources,
        r: &ControlResources,
        fonts: &mut Fonts,
    ) -> Result<(), String> {
        host.layout_enabled(true)?;
        host.build_flag(false)?;
        let Body::Visual(confirm) = &mut self.control_mut(Role::Confirm)?.body else {
            unreachable!()
        };
        confirm.scalars.insert(0x333, 1);
        confirm.scalars.insert(0x335, 0);
        self.set_indicator_active(Role::FloorSlider, 0)?;
        self.set_indicator_active(Role::DesignSlider, 0)?;
        for i in 0..3 {
            self.control_mut(Role::Quality(i))?.shown = 0;
        }
        if let Body::Profile(p) = &mut self.control_mut(Role::KindList)?.body {
            p.selected = -1;
        }
        self.control_mut(Role::KindSelection)?.shown = 0;
        if let Body::Rich(c) = &mut self.control_mut(Role::Catalog)?.body {
            c.selected.fill(0);
        }
        if let Body::Indicator(s) = &mut self.control_mut(Role::CatalogScroll)?.body {
            s.position = 0;
            let span = if s.vertical {
                s.track[3] - s.track[1]
            } else {
                s.track[2] - s.track[0]
            };
            let denominator = s.extent + 1.;
            let unit = span / denominator;
            s.center = unit * 0.5;
            if !s.center.is_finite() {
                return Err("Build catalog scroll leaves finite indicator domain".into());
            }
        }
        host.catalog_scroll_changed(0)?;
        if let Body::Profile(p) = &mut self.control_mut(Role::Products)?.body {
            p.capacity(values::BUILD_PRODUCTS_CAPACITY)?;
            for row in 0..values::BUILD_PRODUCTS_CAPACITY {
                p.append_literal(row, &r.space, fonts)?;
            }
        }
        Self::literal(self.text_mut(Role::Dimensions)?, fonts, &r.dimensions)?;
        self.select_quality(0, bank, r)?;
        if let (Some(category), Some(picked)) = (self.category, self.picked) {
            host.remove_preview(category, picked)?;
        }
        self.picked = None;
        Ok(())
    }
    pub fn reset(
        &mut self,
        host: &mut impl Host,
        bank: &Resources,
        r: &ControlResources,
        fonts: &mut Fonts,
    ) -> Result<(), String> {
        self.ready()?;
        let result = self.reset_inner(host, bank, r, fonts);
        if result.is_ok() {
            self.owner.events.push(ConstructionEvent::Reset);
        }
        self.close_on_error(result)
    }
    pub fn clear_selection(&mut self) -> Result<(), String> {
        self.ready()?;
        self.selected_item = Some(-1);
        self.locked_catalog = Some(values::BUILD_LOCKED_CATALOG_RESET);
        self.category = None;
        self.picked = None;
        Ok(())
    }
    fn step_zero(&mut self) -> Result<(), String> {
        for role in [
            Role::KindSelection,
            Role::KindList,
            Role::Catalog,
            Role::Products,
            Role::Quality(0),
            Role::Quality(1),
            Role::Quality(2),
            Role::Back(0),
            Role::Back(1),
            Role::Back(2),
            Role::Tab(0),
            Role::Tab(1),
        ] {
            self.control_mut(role)?.shown = 0;
        }
        self.set_indicator_active(Role::CatalogScroll, 0)?;
        self.set_indicator_active(Role::FloorSlider, 0)?;
        self.set_indicator_active(Role::DesignSlider, 0)?;
        for stage in &mut self.stages {
            stage.shown = 0;
        }
        let Body::Visual(v) = &mut self.control_mut(Role::Confirm)?.body else {
            unreachable!()
        };
        v.scalars.insert(0x333, 1);
        v.scalars.insert(0x335, 0);
        self.step = Some(0);
        self.stages[0].shown = 1;
        self.control_mut(Role::KindList)?.shown = 1;
        self.control_mut(Role::Tab(0))?.shown = 1;
        self.control_mut(Role::Tab(1))?.shown = 0;
        self.control_mut(Role::Tab(2))?.shown = 0;
        Ok(())
    }
    pub fn show(
        &mut self,
        input: &Show,
        host: &mut impl Host,
        bank: &Resources,
        r: &ControlResources,
        fonts: &mut Fonts,
    ) -> Result<(), String> {
        self.ready()?;
        let result = (|| {
            if self.owner.begin_show()? {
                if input.main_requested == 1 {
                    host.disable_main()?;
                }
                self.committed = false;
                self.reset_inner(host, bank, r, fonts)?;
                let Body::Profile(p) = &mut self.control_mut(Role::KindList)?.body else {
                    unreachable!()
                };
                let capacity = if input.landlord {
                    3
                } else if input.residential_available {
                    2
                } else {
                    1
                };
                p.capacity(capacity)?;
                p.append_identifier(0, values::BUILD_KIND_TEXT_IDS[0], fonts)?;
                if input.landlord || input.residential_available {
                    p.append_identifier(1, values::BUILD_KIND_TEXT_IDS[1], fonts)?;
                }
                if input.landlord && input.landscape_available {
                    p.append_identifier(2, values::BUILD_KIND_TEXT_IDS[2], fonts)?;
                }
                self.step_zero()?;
                if let Some(color) = input.property_color {
                    let faded = (color & 0x00ff_ffff) | (((color >> 24) / 3) << 24);
                    self.regions[2].colors = [color, color, faded, faded];
                }
                if let Some(base) = input.property_title {
                    let title = self.text_mut(Role::Title)?;
                    title.clear()?;
                    title.identifier(fonts, base.wrapping_add(values::BUILD_TITLE_ID_DELTA))?;
                }
                self.owner.finish_show();
            }
            Ok(())
        })();
        self.close_on_error(result)
    }
    pub fn hide(&mut self, host: &mut impl Host, group: &mut PointerGroup) -> Result<(), String> {
        self.ready()?;
        let result = (|| {
            if self.owner.begin_hide()? {
                host.layout_enabled(true)?;
                host.build_flag(false)?;
                if !self.committed {
                    if let (Some(category), Some(picked)) = (self.category, self.picked) {
                        host.remove_preview(category, picked)?;
                    }
                }
                self.owner.finish_hide(group);
            }
            Ok(())
        })();
        self.close_on_error(result)
    }
    /// Decode actual retained sender identities. Simulation changes are explicit
    /// handoffs; cancel and the step-zero refresh have complete local consumers.
    pub fn input_action(
        &mut self,
        code: u32,
        sender: u32,
        value: u32,
        host: &mut impl Host,
        group: &mut PointerGroup,
        bank: &Resources,
        r: &ControlResources,
        fonts: &mut Fonts,
    ) -> Result<Option<Action>, String> {
        self.ready()?;
        let role = self
            .controls
            .iter()
            .find(|c| c.id.kind == WidgetKind::PrimaryChild(sender))
            .map(|c| c.role);
        let result = (|| {
            Ok(match (code, role) {
                (12, Some(Role::Cancel)) => {
                    self.hide(host, group)?;
                    host.clear_main_selection()?;
                    host.present_main()?;
                    host.main_mode(values::BUILD_MAIN_MODE)?;
                    None
                }
                (12, Some(Role::Confirm)) => Some(Action::Confirm),
                (12, Some(Role::Quality(i))) => {
                    self.select_quality(i, bank, r)?;
                    Some(Action::SelectQuality(i))
                }
                (12, Some(Role::Tab(0) | Role::Back(0))) => {
                    self.reset_inner(host, bank, r, fonts)?;
                    self.step_zero()?;
                    None
                }
                (12, None) if sender == 0 => {
                    self.reset_inner(host, bank, r, fonts)?;
                    self.step_zero()?;
                    None
                }
                (12, None) if sender < self.stages.len() as u32 => Some(Action::Step(sender)),
                (12, Some(Role::Tab(i) | Role::Back(i))) => Some(Action::Step(i as u32)),
                (25, Some(Role::FloorSlider)) => Some(Action::Floor(value)),
                (25, Some(Role::DesignSlider)) => Some(Action::Design(value)),
                (29, Some(Role::KindList)) => Some(Action::Kind(value)),
                (28, Some(Role::Catalog)) => Some(Action::Catalog(value)),
                _ => None,
            })
        })();
        self.close_on_error(result)
    }
}
impl Primary {
    pub fn show_build_manager(
        &mut self,
        input: &Show,
        host: &mut impl Host,
        bank: &Resources,
        r: &ControlResources,
        fonts: &mut Fonts,
    ) -> Result<(), String> {
        if self.phase == Phase::Failed {
            return Err("Primary failed".into());
        }
        let result = self
            .build_manager
            .as_mut()
            .ok_or("Build manager absent")?
            .show(input, host, bank, r, fonts);
        if result.is_err() {
            self.phase = Phase::Failed;
        }
        result
    }
    pub fn hide_build_manager(&mut self, host: &mut impl Host) -> Result<(), String> {
        if self.phase == Phase::Failed {
            return Err("Primary failed".into());
        }
        let result = self
            .build_manager
            .as_mut()
            .ok_or("Build manager absent")?
            .hide(host, self.group.as_mut().ok_or("Primary absent")?);
        if result.is_err() {
            self.phase = Phase::Failed;
        }
        result
    }
}

impl Primary {
    pub fn reset_build_manager(
        &mut self,
        host: &mut impl Host,
        bank: &Resources,
        r: &ControlResources,
        fonts: &mut Fonts,
    ) -> Result<(), String> {
        if self.phase == Phase::Failed {
            return Err("Primary failed".into());
        }
        let result = self
            .build_manager
            .as_mut()
            .ok_or("Build manager absent")?
            .reset(host, bank, r, fonts);
        if result.is_err() {
            self.phase = Phase::Failed;
        }
        result
    }
    pub fn build_manager_input(
        &mut self,
        code: u32,
        sender: u32,
        value: u32,
        host: &mut impl Host,
        bank: &Resources,
        r: &ControlResources,
        fonts: &mut Fonts,
    ) -> Result<Option<Action>, String> {
        if self.phase == Phase::Failed {
            return Err("Primary failed".into());
        }
        let result = self
            .build_manager
            .as_mut()
            .ok_or("Build manager absent")?
            .input_action(
                code,
                sender,
                value,
                host,
                self.group.as_mut().ok_or("Primary absent")?,
                bank,
                r,
                fonts,
            );
        if result.is_err() {
            self.phase = Phase::Failed;
        }
        result
    }
}

#[cfg(test)]
pub(super) mod tests {
    use super::*;
    use crate::intro::camera_live::primitive_factory::tests as primitive;
    pub(super) fn primary() -> Primary {
        let mut data = (*primitive::data()).clone();
        let models = registration::PRIMARY
            .iter()
            .filter_map(|entry| {
                let registration::Descriptor::Model(i) = entry.descriptor else {
                    return None;
                };
                let path = format!("authored/panel_{i}.tm");
                data.models.primary[i as usize] = path.as_bytes().to_vec();
                let mut model = primitive::model(5);
                if entry.id == PanelId::G {
                    for i in 0..10 {
                        let first = model.frames[0].len();
                        let l = 13. + i as f32 * 3.;
                        let top = 31. + i as f32 * 2.;
                        for frame in &mut model.frames {
                            frame.extend([
                                [l, -top - 320., 2.],
                                [l + 240., -top - 320., 2.],
                                [l, -top, 2.],
                            ]);
                        }
                        let part = model.parts.len();
                        model
                            .parts
                            .push(crate::intro::camera_live::panel_models::CpuPart {
                                header: model.parts[0].header,
                                indices: vec![first, first + 1, first + 2],
                            });
                        let name = if i < 6 {
                            format!("ZONE_{i}")
                        } else {
                            format!("BUTTON_{}", i - 6)
                        };
                        let mut record = [0; 35];
                        record[..name.len()].copy_from_slice(name.as_bytes());
                        record[33] = part as u8;
                        model.records35.push(record);
                    }
                }
                model.source.panel = entry.id;
                model.source.path = path;
                Some(model)
            })
            .collect();
        Primary::new(Arc::new(data), models).unwrap()
    }
    pub(crate) fn resources() -> Resources {
        Resources {
            regions: std::array::from_fn(|i| RegionDescription {
                name: format!("ZONE_{i}"),
                colors: [i as u32; 4],
            }),
            stages: std::array::from_fn(|i| StageDescription {
                name: format!("BUTTON_{i}"),
                image: i,
            }),
            images: (0..8).map(|i| (i, ImageRef::Invalid)).collect(),
            stage_images: [0, 1, 2, 3, 4],
        }
    }
    #[test]
    fn bound_descriptor_and_ordered_stage_prefix_remain_incomplete() {
        let mut p = primary();
        let mut g = BuildManager::begin(&mut p.builder).unwrap();
        assert_eq!(g.owner.descriptor, DescriptorIdentity::Archive(PanelId::G));
        g.construct_stages(&mut p.builder, &resources()).unwrap();
        assert_eq!(g.phase, ConstructionPhase::Stages);
        assert_eq!(g.regions.len(), 6);
        assert_eq!(
            g.stages.iter().map(|s| s.id.kind).collect::<Vec<_>>(),
            (0..4).map(WidgetKind::PrimaryChild).collect::<Vec<_>>()
        );
        assert_eq!(g.owner.panel.children.len(), 4);
        assert_eq!(
            g.stages.iter().map(|s| s.disabled).collect::<Vec<_>>(),
            [0, 0, 0, 1]
        );
        assert!(!g.owner.layout_complete());
        assert!(g.owner.mark_registered().is_err());
        assert!(p.register_panel(&mut g.owner).is_err());
        assert!(p.require_complete().is_err());
        assert!(g.construct_stages(&mut p.builder, &resources()).is_err());
    }
    #[test]
    fn stage_failure_retains_first_allocated_visual_and_forbids_retry() {
        let mut p = primary();
        let mut g = BuildManager::begin(&mut p.builder).unwrap();
        let mut input = resources();
        input.images.remove(&2);
        assert!(g.construct_stages(&mut p.builder, &input).is_err());
        assert_eq!(g.phase, ConstructionPhase::Failed);
        assert_eq!(g.stages.len(), 1);
        assert_eq!(g.owner.panel.children.len(), 1);
        assert!(g.stages[0].visual.images.contains_key(&0x304));
        assert!(g.construct_stages(&mut p.builder, &resources()).is_err());
        assert!(!g.owner.layout_complete());
    }
    fn fonts() -> Fonts {
        let mut f = crate::ui_text::case_zero_text::fixtures::fonts();
        let base = f.fonts[&0].clone();
        for font in 1..=3 {
            f.fonts.insert(font, base.clone());
        }
        f.language = crate::ui_text::resources::PackedLanguage::test_rows(
            std::iter::once((0..=255).collect())
                .chain((1..1900).map(|_| b"Q".to_vec()))
                .collect(),
        );
        f
    }
    pub(crate) fn control_resources() -> ControlResources {
        ControlResources {
            space: b" ".to_vec(),
            dimensions: b"7 by 9".to_vec(),
            floors: b"3 of 8".to_vec(),
            time: b"41 ticks".to_vec(),
            design: b"8 forms".to_vec(),
            button_size: [19, 11],
            quality_size: [7, 9],
            arrow_size: [8, 10],
            row_size: [6, 8],
            indicator_arrow_size: [[6, 8], [6, 8]],
            cancel_images: [0, 1, 2, 3, 4],
            confirm_images: [1, 2, 3, 4, 0],
            quality_image: 5,
            quality_active_image: 6,
            back_images: [2, 3, 4, 5, 6],
            heading_background: 0xffabcdea,
        }
    }
    fn controls() -> (Primary, BuildManager, Fonts, Resources, ControlResources) {
        let mut p = primary();
        let mut g = BuildManager::begin(&mut p.builder).unwrap();
        let mut bank = resources();
        bank.images = (0..200).map(|i| (i, ImageRef::Invalid)).collect();
        g.construct_stages(&mut p.builder, &bank).unwrap();
        // Deliberately authored large extents exercise nonempty text/slider layout.
        for region in &mut g.regions {
            region.bounds = [11., 17., 251., 337.];
        }
        let mut f = fonts();
        let r = control_resources();
        g.construct_controls(&bank, &r, &mut f).unwrap();
        (p, g, f, bank, r)
    }
    #[test]
    fn controls_retain_full_root_order_and_distinct_nested_arrows_and_texts() {
        let (_, g, _, _, _) = controls();
        assert_eq!(g.phase, ConstructionPhase::Controls);
        assert_eq!(g.owner.panel.children.len(), 43);
        let floor = g.control(Role::FloorSlider).unwrap();
        assert_eq!(
            floor.bounds[3] - floor.bounds[1],
            values::BUILD_INDICATOR_MINIMUM
        );

        assert_eq!(g.control(Role::CatalogScroll).unwrap().shown, 0);
        let Body::Rich(catalog) = &g.control(Role::Catalog).unwrap().body else {
            panic!()
        };
        let expected = (catalog.texts[0].text.group.count as i32)
            .wrapping_sub(catalog.texts[0].text.visible as i32)
            .wrapping_add(1) as f32;
        let Body::Indicator(scroll) = &g.control(Role::CatalogScroll).unwrap().body else {
            panic!()
        };
        assert_eq!(scroll.extent, expected);
        assert!(scroll.arrows.iter().all(|a| a.visual.scalars[&0x333] == 1));

        let expected = [
            Role::Title,
            Role::Cancel,
            Role::Confirm,
            Role::KindList,
            Role::KindHeading,
            Role::KindSelection,
            Role::Tab(0),
            Role::Tab(1),
            Role::Tab(2),
            Role::Catalog,
            Role::CatalogHeading,
            Role::CatalogSelection,
            Role::CatalogScroll,
            Role::Products,
            Role::ProductsHeading,
            Role::DimensionsHeading,
            Role::Dimensions,
            Role::FootprintHeading,
            Role::FloorSlider,
            Role::FloorHeading,
            Role::Floors,
            Role::Time,
            Role::DesignSlider,
            Role::DesignHeading,
            Role::Design,
            Role::StockHeading,
            Role::Stock,
            Role::Footer,
            Role::Quality(0),
            Role::QualityCaption(0),
            Role::Quality(1),
            Role::QualityCaption(1),
            Role::Quality(2),
            Role::QualityCaption(2),
            Role::Header,
            Role::Quote,
            Role::Back(0),
            Role::Back(1),
            Role::Back(2),
        ];
        assert_eq!(
            g.controls.iter().map(|c| c.role).collect::<Vec<_>>(),
            expected
        );
        for (i, c) in g.controls.iter().enumerate() {
            assert_eq!(c.id.kind, WidgetKind::PrimaryChild((i + 4) as u32));
        }
        for role in [Role::CatalogScroll, Role::FloorSlider, Role::DesignSlider] {
            let Body::Indicator(s) = &g.control(role).unwrap().body else {
                panic!()
            };
            assert_eq!(s.arrows.iter().map(|a| a.key).collect::<Vec<_>>(), [0, 1]);
        }
        let Body::Rich(c) = &g.control(Role::Catalog).unwrap().body else {
            panic!()
        };
        assert_eq!(c.texts.len(), 3);
        assert_eq!(c.selectable, 1);
        assert_eq!(
            c.indicator,
            Some(g.control(Role::CatalogScroll).unwrap().id)
        );
        assert!(!g.owner.layout_complete());
    }
    #[test]
    fn controls_keep_supplied_labels_and_partial_failures_without_replay() {
        let (_, g, _, _, _) = controls();
        let Body::Text(dimensions) = &g.control(Role::Dimensions).unwrap().body else {
            panic!()
        };
        assert!(dimensions.text.group.count > 0);
        assert_eq!(dimensions.text.font, values::BUILD_TEXT_FONT);
        let Body::Profile(p) = &g.control(Role::Products).unwrap().body else {
            panic!()
        };
        assert_eq!(p.capacity, values::BUILD_PRODUCTS_CAPACITY);
        assert_eq!(p.selected, -1);
        let mut p = primary();
        let mut g = BuildManager::begin(&mut p.builder).unwrap();
        let mut bank = resources();
        g.construct_stages(&mut p.builder, &bank).unwrap();
        bank.images.clear();
        let mut f = fonts();
        assert!(
            g.construct_controls(&bank, &control_resources(), &mut f)
                .is_err()
        );
        assert_eq!(g.controls.len(), 2);
        assert_eq!(
            g.control(Role::Cancel).unwrap().id.kind,
            WidgetKind::PrimaryChild(5)
        );
        assert_eq!(g.phase, ConstructionPhase::Failed);
        assert!(
            g.construct_controls(&resources(), &control_resources(), &mut f)
                .is_err()
        );
        assert!(!g.owner.layout_complete());
    }
    fn frontier(p: &mut Primary, count: usize) {
        let ids = registration::PRIMARY[..count]
            .iter()
            .map(|e| e.id)
            .collect::<Vec<_>>();
        p.group = Some(PointerGroup {
            enabled: 0,
            blocks_input: 0,
            links: Links::synthetic_draw_order(&ids),
            dwell: None,
            selected: None,
            hovered: None,
            key_target: None,
        });
    }
    #[test]
    fn only_final_layout_can_register_in_fifth_primary_position() {
        let (mut p, mut g, _, bank, r) = controls();
        frontier(&mut p, 4);
        assert!(p.register_panel(&mut g.owner).is_err());
        g.finish(&mut p.builder, &bank, &r).unwrap();
        assert_eq!(g.quality_flags, [1, 0, 0]);
        assert!(g.owner.layout_complete());
        assert_eq!(g.window.text.bounds, g.regions[0].bounds);
        frontier(&mut p, 3);
        assert!(p.register_panel(&mut g.owner).is_err());
        frontier(&mut p, 4);
        p.register_panel(&mut g.owner).unwrap();
        assert_eq!(p.group().unwrap().links.head, Some(PanelId::G));
        assert_eq!(p.group().unwrap().links.len(), 5);
        assert!(p.require_complete().is_err());
        assert!(g.finish(&mut p.builder, &bank, &r).is_err());
    }
    #[test]
    fn containing_constructor_retains_real_owner_and_refuses_skips_replay_and_failed_finish() {
        let mut p = primary();
        let mut f = fonts();
        let mut bank = resources();
        bank.images = (0..200).map(|i| (i, ImageRef::Invalid)).collect();
        let r = control_resources();
        assert!(p.construct_build_manager(&bank, &r, &mut f).is_err());
        assert!(p.build_manager().is_none());
        frontier(&mut p, 4);
        p.construct_build_manager(&bank, &r, &mut f).unwrap();
        assert_eq!(p.phase(), Phase::AwaitingLocator);
        assert!(
            p.build_manager()
                .unwrap()
                .owner
                .require_registered()
                .is_ok()
        );
        assert!(p.construct_build_manager(&bank, &r, &mut f).is_err());
        let (mut p, mut g, _, mut bank, r) = controls();
        bank.images.remove(&r.quality_active_image);
        assert!(g.finish(&mut p.builder, &bank, &r).is_err());
        assert_eq!(g.phase, ConstructionPhase::Failed);
        assert!(!g.owner.layout_complete());
        assert!(g.finish(&mut p.builder, &bank, &r).is_err());
    }
    #[derive(Default)]
    struct World {
        calls: Vec<String>,
        fail_remove: bool,
    }
    impl Host for World {
        fn layout_enabled(&mut self, v: bool) -> Result<(), String> {
            self.calls.push(format!("layout {v}"));
            Ok(())
        }
        fn build_flag(&mut self, v: bool) -> Result<(), String> {
            self.calls.push(format!("flag {v}"));
            Ok(())
        }
        fn remove_preview(&mut self, c: u32, p: u32) -> Result<(), String> {
            self.calls.push(format!("remove {c} {p}"));
            if self.fail_remove {
                Err("authored refusal".into())
            } else {
                Ok(())
            }
        }
        fn disable_main(&mut self) -> Result<(), String> {
            self.calls.push("disable main".into());
            Ok(())
        }
        fn present_main(&mut self) -> Result<(), String> {
            self.calls.push("present main".into());
            Ok(())
        }
        fn clear_main_selection(&mut self) -> Result<(), String> {
            self.calls.push("clear main".into());
            Ok(())
        }
        fn main_mode(&mut self, v: u32) -> Result<(), String> {
            self.calls.push(format!("mode {v}"));
            Ok(())
        }
        fn catalog_scroll_changed(&mut self, v: i32) -> Result<(), String> {
            self.calls.push(format!("scroll {v}"));
            Ok(())
        }
    }
    fn complete() -> (Primary, BuildManager, Fonts, Resources, ControlResources) {
        let (mut p, mut g, f, b, r) = controls();
        g.finish(&mut p.builder, &b, &r).unwrap();
        frontier(&mut p, 4);
        p.register_panel(&mut g.owner).unwrap();
        (p, g, f, b, r)
    }
    fn show_input() -> Show {
        Show {
            main_requested: 1,
            landlord: true,
            residential_available: false,
            landscape_available: false,
            property_title: Some(5),
            property_color: Some(0xff7193ab),
        }
    }
    #[test]
    fn visibility_reset_and_input_use_same_texts_and_selected_cleanup_order() {
        let (mut p, mut g, mut f, b, r) = complete();
        let mut w = World::default();
        let addresses = g
            .controls
            .iter()
            .map(|c| &**c as *const Control)
            .collect::<Vec<_>>();
        g.show(&show_input(), &mut w, &b, &r, &mut f).unwrap();
        assert_eq!(g.step, Some(0));
        assert_eq!(
            w.calls,
            ["disable main", "layout true", "flag false", "scroll 0"]
        );
        let Body::Profile(list) = &g.control(Role::KindList).unwrap().body else {
            panic!()
        };
        assert_eq!((list.capacity, list.count), (3, 2));
        let title = g
            .text_mut(Role::Title)
            .unwrap()
            .text
            .group
            .row(0)
            .unwrap()
            .to_vec();
        g.category = Some(41);
        g.picked = Some(73);
        g.reset(&mut w, &b, &r, &mut f).unwrap();
        assert_eq!(g.picked, None);
        assert!(w.calls.iter().any(|c| c == "remove 41 73"));
        let Body::Indicator(scroll) = &g.control(Role::CatalogScroll).unwrap().body else {
            panic!()
        };
        assert_eq!(scroll.position, 0);
        assert!(scroll.center.is_finite());
        assert_ne!(scroll.center, 0.);

        assert_eq!(
            g.text_mut(Role::Title).unwrap().text.group.row(0).unwrap(),
            title
        );
        let Body::Profile(products) = &g.control(Role::Products).unwrap().body else {
            panic!()
        };
        assert_eq!(products.count, values::BUILD_PRODUCTS_CAPACITY);
        let cancel = match g.control(Role::Cancel).unwrap().id.kind {
            WidgetKind::PrimaryChild(k) => k,
            _ => panic!(),
        };
        p.group.as_mut().unwrap().selected = Some(g.control(Role::Cancel).unwrap().id);
        g.input_action(
            12,
            cancel,
            0,
            &mut w,
            p.group.as_mut().unwrap(),
            &b,
            &r,
            &mut f,
        )
        .unwrap();
        assert_eq!(g.owner.panel.requested, 0);
        assert_eq!(p.group().unwrap().selected, None);
        assert_eq!(
            &w.calls[w.calls.len() - 3..],
            [
                "clear main",
                "present main",
                &format!("mode {}", values::BUILD_MAIN_MODE)
            ]
        );
        g.clear_selection().unwrap();
        assert_eq!(g.selected_item, Some(-1));
        assert_eq!(g.locked_catalog, Some(values::BUILD_LOCKED_CATALOG_RESET));
        assert_eq!(g.category, None);
        assert_eq!(
            addresses,
            g.controls
                .iter()
                .map(|c| &**c as *const Control)
                .collect::<Vec<_>>()
        );
    }
    #[test]
    fn failed_hide_preserves_selection_and_closes_every_lifecycle_entry() {
        let (mut p, mut g, mut f, b, r) = complete();
        let mut w = World::default();
        g.show(&show_input(), &mut w, &b, &r, &mut f).unwrap();
        g.category = Some(13);
        g.picked = Some(29);
        w.fail_remove = true;
        p.group.as_mut().unwrap().selected = Some(g.control(Role::Cancel).unwrap().id);
        assert!(g.hide(&mut w, p.group.as_mut().unwrap()).is_err());
        assert_eq!(g.phase, ConstructionPhase::Failed);
        assert_eq!(g.owner.panel.moving, 1);
        assert!(p.group().unwrap().selected.is_some());
        let calls = w.calls.clone();
        assert!(g.reset(&mut w, &b, &r, &mut f).is_err());
        assert!(g.show(&show_input(), &mut w, &b, &r, &mut f).is_err());
        assert!(g.clear_selection().is_err());
        assert_eq!(w.calls, calls);
    }
    #[test]
    fn adjustment_captions_format_before_font_change_and_empty_color_fill_stays_empty() {
        let mut p = primary();
        let mut g = BuildManager::begin(&mut p.builder).unwrap();
        let mut bank = resources();
        bank.images = (0..200).map(|i| (i, ImageRef::Invalid)).collect();
        g.construct_stages(&mut p.builder, &bank).unwrap();
        assert!(g.regions[0].bounds[2] > g.regions[0].bounds[0]);
        assert_eq!(g.stages[0].bounds[1], 43. - values::BUILD_STAGE_OFFSETS[0]);
        for region in &mut g.regions {
            region.bounds = [0., 0., 80., 320.];
        }
        let mut f = fonts();
        for glyph in 0..=255 {
            let at = 4 + glyph * 44 + 32;
            f.fonts.get_mut(&values::BUILD_TEXT_FONT).unwrap().table[at..at + 4]
                .copy_from_slice(&1i32.to_le_bytes());
        }
        let mut r = control_resources();
        r.floors = b"Q Q Q Q Q Q Q Q Q Q".to_vec();
        g.construct_controls(&bank, &r, &mut f).unwrap();
        let floors = g.text_mut(Role::Floors).unwrap();
        assert_eq!(floors.text.font, values::BUILD_TEXT_FONT);
        assert!(floors.text.group.count > 1);
        for role in [Role::FloorHeading, Role::DesignHeading, Role::StockHeading] {
            assert_eq!(
                g.text_mut(role).unwrap().text.style,
                values::BUILD_ADJUSTMENT_HEADING_STYLE
            );
        }
        for i in 0..3 {
            let t = g.text_mut(Role::QualityCaption(i)).unwrap();
            assert!(t.text.group.count > 0);
            assert!(
                t.text.colors[..t.text.group.count as usize]
                    .iter()
                    .all(|&c| c == 0)
            );
        }
    }
}
