//! Interface construction inputs: panel model names, the layout constants,
//! region names and tables used by the navigator and main panel constructors,
//! and the property panel's tables. Each source block is located once; fields
//! are read at their offsets inside it. Only offsets and long masked code
//! fingerprints are retained.
use super::{
    Anchor,
    contexts::digest,
    font_paths::{locate, ntbs, single},
};
use crate::{
    executable::{raw_pe::RawPe, schema::UserVa},
    game_data::{
        Absence, Requirement, SourceId, StoreBuilder,
        interface::{
            PANEL_LAYOUT, PANEL_MODELS, PROPERTY_PANEL, PanelInfo, PanelLayout, PanelMetrics,
            PanelMode, PanelModels, PanelNames, PanelRegion, PropertyPanel,
        },
    },
    pe::PeImage,
};

/// Blocks, named by their position in the 1.4 file, with their lengths.
const CONSTANTS: usize = 0;
const TABLES: usize = 1;
const NAMES: usize = 2;
const STYLE: usize = 3;
const ASSETS: usize = 4;
const CATEGORIES: usize = 5;
const FIELDS: &[(u32, u32)] = &[
    (0x52501c, 0x250),
    (0x53322c, 0x4c),
    (0x5337dc, 0x1704),
    (0x5362cc, 0x1e8),
    (0x546ccc, 0x720),
    (0x541eac, 32),
];
const KNOWN: &[(&str, [u32; 6])] = &[
    (
        "1401be713210eec37f2eddfedb49afb358cc252a566c6bb0e0d6a64e1c7d4e2b",
        [0x52501c, 0x53322c, 0x5337dc, 0x5362cc, 0x546ccc, 0x541eac],
    ),
    (
        "91bb79b697c9c8b4a06145c655ffc54a300952f600674886252215128d6c2928",
        [0x52301c, 0x53122c, 0x5317dc, 0x5342c4, 0x544ad8, 0x53fe20],
    ),
    (
        "3547d55e1cd6fe608b7d155b9a3283534204a134668c73013215abf2e35b1a95",
        [0x51a01c, 0x52323c, 0x5237fc, 0x526284, 0x536908, 0x531ee0],
    ),
    (
        "c92fb2c76bd5318540a58b748b574f97db99e1361b9889be326b1c7dd8f7d55d",
        [0x51b01c, 0x52422c, 0x5247dc, 0x527294, 0x5377e4, 0x532d70],
    ),
];
const ANCHORS: &[Anchor] = &[
    Anchor {
        root: CONSTANTS,
        operand: 0x4068dd,
        adjust: -100,
        digest: digest("167b7fb2b226ca11aa9c9c5cf8d796192d74f52d224d32539ae9a8f6ee31d6dd"),
    },
    Anchor {
        root: CONSTANTS,
        operand: 0x45a91d,
        adjust: -64,
        digest: digest("e65e5f0b8d67673319ce2d672afcb800dfcf9b3e26e842e317def80191f88215"),
    },
    // The tables end where the separator literal begins.
    Anchor {
        root: TABLES,
        operand: 0x4017d2,
        adjust: -0x4c,
        digest: digest("8a79f88e1e0920e0a34760ccb5649b48456db476f9b14272f6ea6b62c6d9e77c"),
    },
    Anchor {
        root: TABLES,
        operand: 0x4017d2,
        adjust: -0x4c,
        digest: digest("be32c2997f97c771516c261c2e6b197be3d32460a935a299244649387a848bb6"),
    },
    Anchor {
        root: NAMES,
        operand: 0x40703c,
        adjust: -5532,
        digest: digest("c862a345e4ac51ed35b74ad7b12fa4902bc0098f4d98c78e523b956bf82c2343"),
    },
    Anchor {
        root: NAMES,
        operand: 0x418350,
        adjust: -952,
        digest: digest("3823837c3ba30aafa35d40b0333121f5f10befcfef807080435867b37839d986"),
    },
    Anchor {
        root: STYLE,
        operand: 0x40dbd4,
        adjust: 0,
        digest: digest("e084eda31c9c25f011ef5b83e9ccfce93518cdd0c8cdab31f6542c4d47061bc2"),
    },
    Anchor {
        root: STYLE,
        operand: 0x43a97c,
        adjust: -364,
        digest: digest("f46a9af390d35e105bcbfe2f1532cfdb768a82b28846d9da56b5e34ac044d48a"),
    },
    Anchor {
        root: ASSETS,
        operand: 0x4bd6d6,
        adjust: -1816,
        digest: digest("817b6905f64c73661cf6240b6937dfe760b7110ed15814575a34a99b90a91e2c"),
    },
    Anchor {
        root: ASSETS,
        operand: 0x4bd738,
        adjust: -1740,
        digest: digest("ebabd9b5b7c6fe489c0cf2e3f1f9949ecf23229e3b72370780565317c6d87dd9"),
    },
    Anchor {
        root: CATEGORIES,
        operand: 0x4048dd,
        adjust: 0,
        digest: digest("d1f75afd896d0f3b3581df3b9930cbeb1c89d45af26af758b0ce205ba5075397"),
    },
];

/// Model name positions inside the name pool, by registration ordinal.
const PRIMARY_MODELS: [u32; 16] = [
    0x6ec, 0x6cc, 0x6a0, 0x674, 0x648, 0x614, 0x5e4, 0x5b4, 0x578, 0x544, 0x51c, 0x4ec, 0x648,
    0x4c0, 0x490, 0x464,
];
const FRONTEND_MODELS: [u32; 23] = [
    0x43c, 0x404, 0x3d0, 0x3a0, 0x43c, 0x374, 0x348, 0x318, 0x2e8, 0x2b8, 0x28c, 0x260, 0x234,
    0x208, 0x1dc, 0x208, 0x1b0, 0x184, 0x154, 0x128, 0x208, 0x43c, 0x2b8,
];
const AUCTION_MODELS: [u32; 7] = [0xf8, 0xc8, 0x94, 0x64, 0x30, 0x0, 0x184];

type Candidates = [std::collections::BTreeSet<u32>];

/// A located block of the supplied file, read by offset.
struct Block<'a, 'p> {
    raw: &'a RawPe<'p>,
    start: u32,
    len: u32,
}
impl<'a, 'p> Block<'a, 'p> {
    fn new(raw: &'a RawPe<'p>, fields: &Candidates, index: usize) -> Result<Self, Absence> {
        Ok(Self {
            raw,
            start: single(fields.get(index).ok_or(Absence::Malformed)?)?,
            len: FIELDS[index].1,
        })
    }
    fn address(&self, offset: u32, length: u32) -> Result<u32, Absence> {
        if offset.checked_add(length).is_none_or(|end| end > self.len) {
            return Err(Absence::Malformed);
        }
        self.start.checked_add(offset).ok_or(Absence::Malformed)
    }
    fn bytes<const N: usize>(&self, offset: u32) -> Result<[u8; N], Absence> {
        self.raw
            .at(UserVa(self.address(offset, N as u32)?), N)
            .ok()
            .and_then(|bytes| bytes.try_into().ok())
            .ok_or(Absence::Malformed)
    }
    fn word(&self, offset: u32) -> Result<u32, Absence> {
        self.bytes(offset).map(u32::from_le_bytes)
    }
    fn words<const N: usize>(&self, offset: u32) -> Result<[u32; N], Absence> {
        let mut words = [0; N];
        for (index, word) in (0..).zip(&mut words) {
            *word = self.word(offset + index * 4)?;
        }
        Ok(words)
    }
    fn float(&self, offset: u32) -> Result<f32, Absence> {
        let value = f32::from_bits(self.word(offset)?);
        value.is_finite().then_some(value).ok_or(Absence::Malformed)
    }
    fn double(&self, offset: u32) -> Result<f64, Absence> {
        let value = f64::from_le_bytes(self.bytes(offset)?);
        value.is_finite().then_some(value).ok_or(Absence::Malformed)
    }
    fn string(&self, offset: u32) -> Result<Vec<u8>, Absence> {
        ntbs(self.raw, self.address(offset, 1)?)
    }
    /// The string a pointer field of this block refers to.
    fn referenced_string(&self, offset: u32) -> Result<Vec<u8>, Absence> {
        ntbs(self.raw, self.word(offset)?)
    }
}

/// A text field holds the supplied bank's row; consumers use canonical keys.
fn text(image: &PeImage<'_>, native: u32) -> Result<u32, Absence> {
    let key = image.canonical_text_id(native);
    (key != i32::MAX as u32)
        .then_some(key)
        .ok_or(Absence::Malformed)
}

fn panel_models(raw: &RawPe<'_>, fields: &Candidates) -> Result<PanelModels, Absence> {
    let pool = Block::new(raw, fields, ASSETS)?;
    let name = |offset: u32| {
        let name = pool.string(offset)?;
        // A wrongly located pool does not hold model names at these places.
        name.to_ascii_lowercase()
            .ends_with(b".tm")
            .then_some(name)
            .ok_or(Absence::Malformed)
    };
    fn names<const N: usize>(
        offsets: [u32; N],
        name: impl Fn(u32) -> Result<Vec<u8>, Absence>,
    ) -> Result<[Vec<u8>; N], Absence> {
        offsets
            .into_iter()
            .map(name)
            .collect::<Result<Vec<_>, _>>()?
            .try_into()
            .map_err(|_| Absence::Malformed)
    }
    Ok(PanelModels {
        primary: names(PRIMARY_MODELS, name)?,
        frontend: names(FRONTEND_MODELS, name)?,
        auction: names(AUCTION_MODELS, name)?,
    })
}

fn panel_layout(image: &PeImage<'_>, fields: &Candidates) -> Result<PanelLayout, Absence> {
    let raw = image.raw();
    let c = Block::new(raw, fields, CONSTANTS)?;
    let names = Block::new(raw, fields, NAMES)?;
    let style = Block::new(raw, fields, STYLE)?;
    let metrics = PanelMetrics {
        text_inset: c.float(0)?,
        content_inset: c.float(0x4)?,
        bottom_margin: c.float(0xc)?,
        center_factor: c.float(0x10)?,
        status_line_height: c.float(0x14)?,
        edge_margin: c.float(0x18)?,
        zero: c.float(0x24)?,
        explanation_height: c.float(0x3c)?,
        explanation_top: c.float(0x40)?,
        rights_button_top: c.float(0x44)?,
        amount_inset: c.float(0x48)?,
        title_top: c.float(0x4c)?,
        second_pair_top: c.float(0x50)?,
        page_button_top: c.float(0x54)?,
        columns_top: c.float(0x58)?,
        row_advance: c.float(0x5c)?,
        business_final_top: c.float(0x74)?,
        business_button_top: c.float(0x78)?,
        business_row_gap: c.float(0x7c)?,
        business_navigation_top: c.float(0x80)?,
        notice_offset: c.float(0x84)?,
        row_height: c.float(0x88)?,
        shared_title_height: c.float(0x94)?,
        info_icon_inset: c.double(0x1c)?,
        prestige_bias: c.double(0x34)?,
        info_scale: c.double(0x9c)?,
        model_depth_factor: c.float(0x248)?,
    };
    let region = |index: u32| -> Result<PanelRegion, Absence> {
        let at = 0x1494 + index * 20;
        Ok(PanelRegion {
            name: match names.word(at)? {
                0 => None,
                _ => Some(names.referenced_string(at)?),
            },
            colors: names.words(at + 4)?,
        })
    };
    let mode = |index: u32| -> Result<PanelMode, Absence> {
        let at = 0x1520 + index * 20;
        let [image_index, option, button, caption] = names.words(at + 4)?;
        Ok(PanelMode {
            name: names.referenced_string(at)?,
            image: image_index,
            option,
            button,
            caption: text(image, caption)?,
        })
    };
    Ok(PanelLayout {
        metrics,
        regions: [
            region(0)?,
            region(1)?,
            region(2)?,
            region(3)?,
            region(4)?,
            region(5)?,
        ],
        modes: [mode(0)?, mode(1)?, mode(2)?, mode(3)?, mode(4)?, mode(5)?],
        names: PanelNames {
            overlay: names.string(0x15d0)?,
            previous: names.string(0x100)?,
            next: names.string(0xe4)?,
            title_first: names.string(0x80)?,
            title_second: names.string(0x6c)?,
            window: names.string(0x40)?,
            navigator_window: style.string(0x1e0)?,
            navigator_back: names.string(0x16f4)?,
        },
        title_color: style.word(0)?,
        currency_prefix_format: style.string(0x144)?,
        currency_suffix_format: style.string(0x134)?,
    })
}

fn property_panel(image: &PeImage<'_>, fields: &Candidates) -> Result<PropertyPanel, Absence> {
    let raw = image.raw();
    let tables = Block::new(raw, fields, TABLES)?;
    let names = Block::new(raw, fields, NAMES)?;
    let categories = Block::new(raw, fields, CATEGORIES)?;
    fn texts<const N: usize>(
        image: &PeImage<'_>,
        mut words: [u32; N],
    ) -> Result<[u32; N], Absence> {
        for word in &mut words {
            *word = text(image, *word)?;
        }
        Ok(words)
    }
    let mut info = [PanelInfo {
        image: 0,
        caption: 0,
    }; 5];
    for (index, info) in (0..).zip(&mut info) {
        let [image_index, caption] = tables.words(0x24 + index * 8)?;
        *info = PanelInfo {
            image: image_index,
            caption: text(image, caption)?,
        };
    }
    Ok(PropertyPanel {
        row_labels: texts(image, tables.words(0)?)?,
        mode_captions: texts(image, tables.words(0xc)?)?,
        mode_images: tables.words(0x18)?,
        info,
        category_titles: texts(image, names.words(0x1594)?)?,
        utility_categories: categories.words(0)?,
        other_categories: categories.words(16)?,
    })
}

pub(super) fn extract_named(image: &PeImage<'_>, builder: &mut StoreBuilder) -> Result<(), String> {
    let optional = |feature| vec![Requirement::Optional(feature)];
    builder.declare(
        PANEL_MODELS,
        SourceId(0),
        0,
        optional("Interface panel models"),
        vec![],
    )?;
    builder.declare(
        PANEL_LAYOUT,
        SourceId(0),
        0,
        optional("Interface panel layout"),
        vec![],
    )?;
    builder.declare(
        PROPERTY_PANEL,
        SourceId(0),
        0,
        optional("Property panel"),
        vec![],
    )?;
    let fields = locate(image.raw(), FIELDS, ANCHORS, Some(KNOWN));
    let fields = fields.as_ref().map_err(|reason| *reason);
    match fields.and_then(|fields| panel_models(image.raw(), fields)) {
        Ok(value) => builder.insert(PANEL_MODELS, value, false)?,
        Err(reason) => builder.unavailable(PANEL_MODELS, reason)?,
    }
    match fields.and_then(|fields| panel_layout(image, fields)) {
        Ok(value) => builder.insert(PANEL_LAYOUT, value, false)?,
        Err(reason) => builder.unavailable(PANEL_LAYOUT, reason)?,
    }
    match fields.and_then(|fields| property_panel(image, fields)) {
        Ok(value) => builder.insert(PROPERTY_PANEL, value, false)?,
        Err(reason) => builder.unavailable(PROPERTY_PANEL, reason)?,
    }
    Ok(())
}
#[cfg(test)]
mod tests;
