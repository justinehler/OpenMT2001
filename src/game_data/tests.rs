use super::*;
use crate::{
    executable::{
        self, ExecutableData,
        resolver::{Binding, BindingSource, Resolution},
        schema::*,
    },
    pe::PeImage,
};

#[derive(Debug)]
struct Other;
impl GameItem for Other {}
const OTHER: ItemKey<Other> = ItemKey::new("test", "other", 1);

fn declare<T: GameItem>(
    b: &mut StoreBuilder,
    key: ItemKey<T>,
    requirements: Vec<Requirement>,
    deps: Vec<ItemId>,
) {
    b.declare(key, SourceId(0), 0, requirements, deps).unwrap();
}

#[test]
fn duplicate_keys_payloads_and_type_mismatches_are_rejected() {
    let mut b = StoreBuilder::new(Report::default());
    declare(&mut b, OFFER_RETRY, vec![], vec![]);
    assert!(
        b.declare(OFFER_RETRY, SourceId(0), 0, vec![], vec![])
            .is_err()
    );
    let wrong: ItemKey<Other> = ItemKey::new("ai", "offer_retry", 1);
    assert!(b.insert(wrong, Other, false).is_err());
    assert!(b.unavailable(wrong, Absence::Missing).is_err());
    b.insert(
        OFFER_RETRY,
        OfferRetry {
            loan_cash_cutoff: 713.,
        },
        false,
    )
    .unwrap();
    assert!(
        b.insert(
            OFFER_RETRY,
            OfferRetry {
                loan_cash_cutoff: 714.
            },
            true
        )
        .is_err()
    );
    let data = b.finish().unwrap();
    let wrong = data.get(wrong).unwrap_err();
    assert_eq!(wrong.reason, Absence::UnsupportedSchema);
    assert!(wrong.call_site.unwrap().contains("tests.rs"));
    assert_eq!(data.get(OTHER).unwrap_err().reason, Absence::Uncatalogued);
    let other_major: ItemKey<OfferRetry> = ItemKey::new("ai", "offer_retry", 2);
    assert_eq!(
        data.get(other_major).unwrap_err().reason,
        Absence::UnsupportedSchema
    );
}

#[test]
fn partial_store_blocks_only_the_dependent_city_and_reports_once() {
    let report = Report::default();
    let mut b = StoreBuilder::new(report.clone());
    declare(
        &mut b,
        OTHER,
        vec![Requirement::Optional("Decoration")],
        vec![],
    );
    b.unavailable(OTHER, Absence::Ambiguous).unwrap();
    declare(
        &mut b,
        OFFER_RETRY,
        vec![Requirement::RequiredFor {
            city: "test_city",
            feature: "Test city",
        }],
        vec![OTHER.id()],
    );
    b.insert(
        OFFER_RETRY,
        OfferRetry {
            loan_cash_cutoff: 713.,
        },
        true,
    )
    .unwrap();
    let data = b.finish().unwrap();
    for _ in 0..4 {
        assert_eq!(
            data.get(OFFER_RETRY).unwrap_err().reason,
            Absence::DependencyMissing
        );
    }
    assert!(data.require_city("unrelated_city").is_ok());
    let failures = data.require_city("test_city").unwrap_err();
    assert_eq!(failures.len(), 1);
    assert_eq!(failures[0].item, OFFER_RETRY.id());
    assert_eq!(data.capabilities().snapshot(), report.snapshot());
    assert_eq!(report.notices().len(), 2);
    assert!(data.get(OTHER).unwrap_err().affected.contains(&"Test city"));
    assert!(report.notices().iter().any(|r| {
        r.dependency
            .contains("ai.offer_retry@1: Unavailable(DependencyMissing)")
    }));
    assert_eq!(
        data.info(&OTHER.id()).unwrap().availability,
        Availability::Unavailable(Absence::Ambiguous)
    );
}

#[test]
fn cycles_and_undeclared_dependencies_are_catalogue_defects() {
    let mut b = StoreBuilder::new(Report::default());
    declare(&mut b, OTHER, vec![], vec![OTHER.id()]);
    assert!(b.finish().is_err());
    let mut b = StoreBuilder::new(Report::default());
    declare(&mut b, OTHER, vec![], vec![OFFER_RETRY.id()]);
    assert!(b.finish().is_err());
    let invalid: ItemKey<Other> = ItemKey::new("test", "0x123456", 1);
    assert!(
        StoreBuilder::new(Report::default())
            .declare(invalid, SourceId(0), 0, vec![], vec![])
            .is_err()
    );
}

// Invented PE with a scalar at unrelated file/RVA locations. The adapter's
// normalized binding is metadata; no original bytes or scalar digest is used.
fn moved_bytes(value: f32) -> Vec<u8> {
    let mut bytes = vec![0; 0x400];
    bytes[..2].copy_from_slice(b"MZ");
    let put = |bytes: &mut [u8], at: usize, value: u32| {
        bytes[at..at + 4].copy_from_slice(&value.to_le_bytes())
    };
    put(&mut bytes, 0x3c, 0x80);
    bytes[0x80..0x84].copy_from_slice(b"PE\0\0");
    bytes[0x84..0x86].copy_from_slice(&0x14cu16.to_le_bytes());
    bytes[0x86..0x88].copy_from_slice(&1u16.to_le_bytes());
    bytes[0x94..0x96].copy_from_slice(&224u16.to_le_bytes());
    bytes[0x98..0x9a].copy_from_slice(&0x10bu16.to_le_bytes());
    for (at, value) in [
        (0xb4, 0x700000),
        (0x180, 0x100),
        (0x184, 0x3000),
        (0x188, 0x100),
        (0x18c, 0x300),
        (0x19c, 0x4000_0040),
    ] {
        put(&mut bytes, at, value);
    }
    bytes[0x320..0x324].copy_from_slice(&value.to_le_bytes());
    bytes
}

fn moved(value: f32) -> ExecutableData {
    ExecutableData::resolve(
        moved_bytes(value),
        Resolution::new(
            vec![Binding {
                schema: AUCTION_RETRY_CUTOFF,
                source: BindingSource::Raw(SourceSpan {
                    offset: FileOffset(0x320),
                    len: 4,
                }),
            }],
            vec![],
        )
        .unwrap(),
    )
    .unwrap()
}

#[test]
fn moved_pe_produces_named_product_retained_after_source_is_dropped() {
    let source = moved(f32::from_bits(0x43b2_8000));
    let report = Report::default();
    let data = std::sync::Arc::new(
        executable::game_data::extract(&source.view(), report.clone()).unwrap(),
    );
    assert_eq!(
        data.info(&OFFER_RETRY.id()).unwrap().availability,
        Availability::Resolved
    );
    assert_eq!(
        source.view().auction_retry_cutoff().unwrap().to_bits(),
        0x43b2_8000
    );
    assert!(std::ptr::eq(
        source.view().game_data().unwrap(),
        source.view().game_data().unwrap()
    ));
    drop(source);
    let worker = data.clone();
    assert_eq!(
        std::thread::spawn(move || worker.get(OFFER_RETRY).unwrap().loan_cash_cutoff.to_bits())
            .join()
            .unwrap(),
        0x43b2_8000
    );
    // This fixture supplies only the retry item. Other catalogue families may
    // legitimately report absence as subsystem extractors are added.
    assert!(
        report
            .notices()
            .iter()
            .all(|row| row.feature != "AI offer retry")
    );
    assert_eq!(
        data.get(process::FONT_SELECTOR).unwrap_err().reason,
        Absence::Missing
    );
}

#[test]
fn retained_product_wins_over_later_source_payload_changes() {
    let first = moved(713.);
    let data = executable::game_data::extract(&first.view(), Report::default()).unwrap();
    // A facade for remaining unmigrated families cannot make a migrated read
    // reopen or rediscover its source. Use a different valid PE deliberately.
    let bytes = moved_bytes(999.);
    let view = PeImage::with_game_data(&bytes, &data).unwrap();
    assert_eq!(view.auction_retry_cutoff().unwrap(), 713.);
}

#[test]
fn source_absence_preserves_named_reason_and_never_tries_native_fallback() {
    for (state, reason) in [
        (DependencyState::Missing, Absence::Missing),
        (DependencyState::Ambiguous, Absence::Ambiguous),
        (DependencyState::Malformed, Absence::Malformed),
    ] {
        let source = ExecutableData::resolve(
            moved_bytes(999.),
            Resolution::new(
                vec![Binding {
                    schema: AUCTION_RETRY_CUTOFF,
                    source: BindingSource::Unavailable(crate::executable::schema::Unavailable {
                        feature: "Synthetic retry input".into(),
                        state,
                    }),
                }],
                vec![],
            )
            .unwrap(),
        )
        .unwrap();
        let report = Report::default();
        let data = executable::game_data::extract(&source.view(), report.clone()).unwrap();
        assert_eq!(data.get(OFFER_RETRY).unwrap_err().reason, reason);
        let notices = report.notices();
        let retry: Vec<_> = notices
            .iter()
            .filter(|row| row.feature == "AI offer retry")
            .collect();
        assert_eq!(retry.len(), 1);
        assert!(retry[0].dependency.contains("ai.offer_retry@1"));
        assert!(data.require_city("any_city").is_ok());
        // Exercise the real consumer with no other retry inputs in this PE.
        // Optional absence must stop before source reads or RNG advancement.
        let bytes = moved_bytes(999.);
        let image = PeImage::with_game_data(&bytes, &data).unwrap();
        let mut player = crate::player_manager::Player {
            reference: 0,
            bytes: vec![0; 0x1e50],
            auxiliaries: vec![],
        };
        let before = player.bytes.clone();
        assert_eq!(
            crate::ai_messages::offers::auction::inbox::retry(
                &mut player,
                &[0; 128],
                &[[0; 380]; 52],
                true,
                &image,
            )
            .unwrap(),
            0
        );
        assert_eq!(player.bytes, before);
    }
}

#[test]
fn uncatalogued_retry_is_a_named_migration_error_in_the_real_consumer() {
    let data = StoreBuilder::new(Report::default()).finish().unwrap();
    let bytes = moved_bytes(999.);
    let image = PeImage::with_game_data(&bytes, &data).unwrap();
    let mut player = crate::player_manager::Player {
        reference: 0,
        bytes: vec![0; 0x1e50],
        auxiliaries: vec![],
    };
    let error = crate::ai_messages::offers::auction::inbox::retry(
        &mut player,
        &[0; 128],
        &[[0; 380]; 52],
        true,
        &image,
    )
    .unwrap_err();
    assert!(error.contains("ai.offer_retry@1"));
    assert!(error.contains("Uncatalogued"));
    assert!(error.contains("inbox.rs"));
}

#[test]
#[ignore = "requires supplied original v1.4 executable"]
fn original_offer_retry_projection_is_bit_exact_and_shared() {
    let bytes = std::fs::read(crate::fixtures::path("EXE")).unwrap();
    let legacy = PeImage::parse(&bytes).unwrap();
    let data =
        std::sync::Arc::new(executable::game_data::extract(&legacy, Report::default()).unwrap());
    let expected = legacy
        .f32_at(AUCTION_RETRY_CUTOFF.span.start.0)
        .unwrap()
        .to_bits();
    assert_eq!(
        data.get(OFFER_RETRY).unwrap().loan_cash_cutoff.to_bits(),
        expected
    );
    let view = PeImage::with_game_data(&bytes, &data).unwrap();
    assert!(std::ptr::eq(view.game_data().unwrap(), data.as_ref()));
    assert_eq!(view.auction_retry_cutoff().unwrap().to_bits(), expected);
}
