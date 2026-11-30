use super::*;
use crate::executable::process;
use std::collections::BTreeSet;

/// Block positions inside the authored data section.
const PLACES: [u32; 6] = [0x100, 0x400, 0x800, 0x2000, 0x2400, 0x2c00];
const SECTION: usize = 0x4000;

struct Fixture {
    bytes: Vec<u8>,
    starts: [u32; 6],
}
impl Fixture {
    /// Authored values only: every number and name here is invented.
    fn new(shift: u32) -> Self {
        let (mut bytes, _, bindings) = process::tests::fixture_fields(false, false, &[(0, 4)]);
        let data_offset = bytes.len() - 64;
        bytes.resize(data_offset + SECTION, 0);
        bytes[0x178 + 40 + 16..0x178 + 40 + 20].copy_from_slice(&(SECTION as u32).to_le_bytes());
        // The helper put its one field a stride into the data section.
        let data = bindings[0].native.0 - 1024;
        let starts = PLACES.map(|place| data + place + shift);
        let mut fixture = Self { bytes, starts };
        fixture.fill();
        fixture
    }
    fn put(&mut self, address: u32, value: &[u8]) {
        let offset = RawPe::parse(&self.bytes)
            .unwrap()
            .file_offset(UserVa(address), value.len())
            .unwrap()
            .0;
        self.bytes[offset..offset + value.len()].copy_from_slice(value);
    }
    fn word(&mut self, block: usize, offset: u32, value: u32) {
        self.put(self.starts[block] + offset, &value.to_le_bytes());
    }
    fn string(&mut self, block: usize, offset: u32, value: &str) {
        self.put(self.starts[block] + offset, format!("{value}\0").as_bytes());
    }
    fn fill(&mut self) {
        for offset in (0..FIELDS[CONSTANTS].1).step_by(4) {
            self.word(CONSTANTS, offset, (offset as f32 + 0.25).to_bits());
        }
        for (offset, value) in [(0x1c, 1.5f64), (0x34, 2.5), (0x9c, 3.5)] {
            self.put(self.starts[CONSTANTS] + offset, &value.to_le_bytes());
        }
        for offset in (0..FIELDS[TABLES].1).step_by(4) {
            self.word(TABLES, offset, 100 + offset / 4);
        }
        for (offset, name) in [
            (0x40, "window"),
            (0x6c, "second"),
            (0x80, "first"),
            (0xe4, "next"),
            (0x100, "previous"),
            (0x15d0, "overlay"),
            (0x16f4, "back"),
        ] {
            self.string(NAMES, offset, name);
        }
        let shared = self.starts[NAMES] + 0x40;
        for row in 0..6 {
            let region = 0x1494 + row * 20;
            self.word(NAMES, region, if row == 0 { shared } else { 0 });
            let mode = 0x1520 + row * 20;
            self.word(NAMES, mode, shared);
            for column in 0..4 {
                self.word(NAMES, region + 4 + column * 4, row * 10 + column);
                self.word(NAMES, mode + 4 + column * 4, row * 10 + column + 5);
            }
        }
        for row in 0..5 {
            self.word(NAMES, 0x1594 + row * 4, 200 + row);
        }
        self.word(STYLE, 0, 0x0102_0304);
        self.string(STYLE, 0x134, "suffix");
        self.string(STYLE, 0x144, "prefix");
        self.string(STYLE, 0x1e0, "frame");
        // Registrations that share a slot share one authored name.
        for offset in PRIMARY_MODELS
            .into_iter()
            .chain(FRONTEND_MODELS)
            .chain(AUCTION_MODELS)
        {
            self.string(ASSETS, offset, &format!("m{:x}.tm", offset / 4));
        }
        for index in 0..8 {
            self.word(CATEGORIES, index * 4, 30 + index);
        }
    }
    fn candidates(&self) -> Vec<BTreeSet<u32>> {
        self.starts.iter().map(|&start| [start].into()).collect()
    }
    fn products(
        &self,
        fields: &Candidates,
    ) -> (
        Result<PanelModels, Absence>,
        Result<PanelLayout, Absence>,
        Result<PropertyPanel, Absence>,
    ) {
        let image = PeImage::parse(&self.bytes).unwrap();
        (
            panel_models(image.raw(), fields),
            panel_layout(&image, fields),
            property_panel(&image, fields),
        )
    }
}

#[test]
fn moved_blocks_give_the_same_authored_products() {
    let first = Fixture::new(0);
    let moved = Fixture::new(0x40);
    let (models, layout, property) = first.products(&first.candidates());
    let (moved_models, moved_layout, moved_property) = moved.products(&moved.candidates());
    assert_eq!(models, moved_models);
    assert_eq!(layout, moved_layout);
    assert_eq!(property, moved_property);
    let (models, layout, property) = (models.unwrap(), layout.unwrap(), property.unwrap());
    assert_eq!(models.primary[4], models.primary[12]);
    assert_eq!(layout.metrics.text_inset, 0.25);
    assert_eq!(layout.metrics.info_scale, 3.5);
    assert_eq!(layout.regions[0].name.as_deref(), Some(&b"window"[..]));
    assert_eq!(layout.regions[1].name, None);
    assert_eq!(layout.modes[1].button, 17);
    assert_eq!(layout.modes[1].caption, 18);
    assert_eq!(layout.names.navigator_back, b"back");
    assert_eq!(property.row_labels, [100, 101, 102]);
    assert_eq!(property.info[4].caption, 118);
    assert_eq!(property.category_titles, [200, 201, 202, 203, 204]);
    assert_eq!(property.other_categories, [34, 35, 36, 37]);
}

#[test]
fn missing_ambiguous_and_malformed_blocks_stay_unavailable() {
    let fixture = Fixture::new(0);
    let mut fields = fixture.candidates();
    fields[ASSETS].clear();
    fields[TABLES].insert(fixture.starts[TABLES] + 4);
    let (models, layout, property) = fixture.products(&fields);
    assert_eq!(models, Err(Absence::Missing));
    assert!(layout.is_ok(), "an unrelated block stays local");
    assert_eq!(property, Err(Absence::Ambiguous));

    // A name pool pointing at something other than model names.
    let mut fields = fixture.candidates();
    fields[ASSETS] = [fixture.starts[CONSTANTS]].into();
    assert_eq!(fixture.products(&fields).0, Err(Absence::Malformed));

    let mut nonfinite = Fixture::new(0);
    nonfinite.word(CONSTANTS, 0, f32::NAN.to_bits());
    let fields = nonfinite.candidates();
    assert_eq!(nonfinite.products(&fields).1, Err(Absence::Malformed));
}

/// One supplied file: the reviewed positions and the code contexts alone give
/// the same products, and they equal the 1.4 file's.
fn original(name: &str) {
    let bytes = std::fs::read(crate::fixtures::path(name)).unwrap();
    let latest = std::fs::read(crate::fixtures::path("EXE")).unwrap();
    let products = |bytes: &[u8], known: bool| {
        let image = PeImage::parse(bytes).unwrap();
        let fields = locate(image.raw(), FIELDS, ANCHORS, known.then_some(KNOWN)).unwrap();
        (
            panel_models(image.raw(), &fields).unwrap(),
            panel_layout(&image, &fields).unwrap(),
            property_panel(&image, &fields).unwrap(),
        )
    };
    let expected = products(&latest, true);
    assert_eq!(products(&bytes, true), expected);
    assert_eq!(products(&bytes, false), expected);
    let store =
        crate::executable::game_data::extract(&PeImage::parse(&bytes).unwrap(), Default::default())
            .unwrap();
    assert_eq!(store.get(PANEL_MODELS).unwrap(), &expected.0);
    assert_eq!(store.get(PANEL_LAYOUT).unwrap(), &expected.1);
    assert_eq!(store.get(PROPERTY_PANEL).unwrap(), &expected.2);
}

#[test]
#[ignore = "requires supplied 1.4 executable"]
fn original_v14_construction_inputs() {
    original("EXE");
}
#[test]
#[ignore = "requires supplied 1.3 and 1.4 executables"]
fn original_v13_construction_inputs() {
    original("EXE_13");
}
#[test]
#[ignore = "requires supplied 1.0 and 1.4 executables"]
fn original_v10_construction_inputs() {
    original("EXE_10");
}
#[test]
#[ignore = "requires supplied 1.2 and 1.4 executables"]
fn original_v12_construction_inputs() {
    original("EXE_12");
}

/// On 1.4 every field equals what the constructors previously read at its
/// position, text identities included.
#[test]
#[ignore = "requires supplied 1.4 executable"]
fn original_v14_products_equal_the_positions_they_replace() {
    let bytes = std::fs::read(crate::fixtures::path("EXE")).unwrap();
    let image = PeImage::parse(&bytes).unwrap();
    let store = crate::executable::game_data::extract(&image, Default::default()).unwrap();
    let models = store.get(PANEL_MODELS).unwrap();
    let layout = store.get(PANEL_LAYOUT).unwrap();
    let property = store.get(PROPERTY_PANEL).unwrap();

    let word = |at: u32| u32::from_le_bytes(image.at(at, 4).unwrap().try_into().unwrap());
    let words = |at: u32, count: u32| (0..count).map(|i| word(at + i * 4)).collect::<Vec<_>>();
    let float = |at: u32| f32::from_bits(word(at));
    let double = |at: u32| f64::from_le_bytes(image.at(at, 8).unwrap().try_into().unwrap());
    let string = |at: u32| ntbs(image.raw(), at).unwrap();

    let m = layout.metrics;
    for (value, at) in [
        (m.text_inset, 0x52501c),
        (m.content_inset, 0x525020),
        (m.bottom_margin, 0x525028),
        (m.center_factor, 0x52502c),
        (m.status_line_height, 0x525030),
        (m.edge_margin, 0x525034),
        (m.zero, 0x525040),
        (m.explanation_height, 0x525058),
        (m.explanation_top, 0x52505c),
        (m.rights_button_top, 0x525060),
        (m.amount_inset, 0x525064),
        (m.title_top, 0x525068),
        (m.second_pair_top, 0x52506c),
        (m.page_button_top, 0x525070),
        (m.columns_top, 0x525074),
        (m.row_advance, 0x525078),
        (m.business_final_top, 0x525090),
        (m.business_button_top, 0x525094),
        (m.business_row_gap, 0x525098),
        (m.business_navigation_top, 0x52509c),
        (m.notice_offset, 0x5250a0),
        (m.row_height, 0x5250a4),
        (m.shared_title_height, 0x5250b0),
        (m.model_depth_factor, 0x525264),
    ] {
        assert_eq!(value.to_bits(), float(at).to_bits(), "{at:x}");
    }
    assert_eq!(m.info_icon_inset, double(0x525038));
    assert_eq!(m.prestige_bias, double(0x525050));
    assert_eq!(m.info_scale, double(0x5250b8));

    for (i, region) in (0..).zip(&layout.regions) {
        let at = 0x534c70 + i * 20;
        assert_eq!(region.name, (word(at) != 0).then(|| string(word(at))));
        assert_eq!(region.colors.to_vec(), words(at + 4, 4));
    }
    for (i, mode) in (0..).zip(&layout.modes) {
        let at = 0x534cfc + i * 20;
        assert_eq!(mode.name, string(word(at)));
        assert_eq!(
            vec![mode.image, mode.option, mode.button, mode.caption],
            words(at + 4, 4)
        );
    }
    let n = &layout.names;
    for (value, at) in [
        (&n.overlay, 0x534dac),
        (&n.previous, 0x5338dc),
        (&n.next, 0x5338c0),
        (&n.title_first, 0x53385c),
        (&n.title_second, 0x533848),
        (&n.window, 0x53381c),
        (&n.navigator_window, 0x5364ac),
        (&n.navigator_back, 0x534ed0),
        (&layout.currency_prefix_format, 0x536410),
        (&layout.currency_suffix_format, 0x536400),
    ] {
        assert_eq!(value, &string(at), "{at:x}");
    }
    assert_eq!(layout.title_color, word(0x5362cc));

    assert_eq!(property.row_labels.to_vec(), words(0x53322c, 3));
    assert_eq!(property.mode_captions.to_vec(), words(0x533238, 3));
    assert_eq!(property.mode_images.to_vec(), words(0x533244, 3));
    for (i, info) in (0..).zip(&property.info) {
        assert_eq!(vec![info.image, info.caption], words(0x533250 + i * 8, 2));
    }
    assert_eq!(property.category_titles.to_vec(), words(0x534d70, 5));
    assert_eq!(property.utility_categories.to_vec(), words(0x541eac, 4));
    assert_eq!(property.other_categories.to_vec(), words(0x541ebc, 4));

    // Model names, by the positions each registration ordinal used.
    for (names, positions) in [
        (&models.primary[..], PRIMARY_MODELS.as_slice()),
        (&models.frontend[..], FRONTEND_MODELS.as_slice()),
        (&models.auction[..], AUCTION_MODELS.as_slice()),
    ] {
        for (name, offset) in names.iter().zip(positions) {
            assert_eq!(name, &string(0x546ccc + offset));
        }
    }
}
