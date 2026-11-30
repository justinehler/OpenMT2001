use chrono::TimeZone;
use openmt2001::{level_text::ascii, packed_language::PackedLanguage};

fn check_list_and_hud_suffixes(language: &PackedLanguage) {
    let am = language.row(1374).unwrap();
    let pm = language.row(1375).unwrap();
    for (hour, list_time, hud_time, hud_suffix) in [
        (9, "9:21am ", "9:21", am),
        (12, "12:21am ", "12:21", pm),
        (17, "5:21pm ", "5:21", pm),
    ] {
        let local = chrono::Local
            .with_ymd_and_hms(2026, 6, 21, hour, 21, 0)
            .single()
            .unwrap();
        // This is the shared formatter called by both Save and Load lists.
        let list = crate::save_menu::format_modified_local(Some(local.into())).unwrap();
        assert!(list.starts_with(&ascii(list_time)));
        let mut hud = ascii(hud_time);
        hud.extend_from_slice(hud_suffix);
        hud.extend(ascii(" 1930"));
        assert_eq!(super::clock_text(hour, 219, 1930, am, pm), hud);
    }
}

#[test]
fn spanish_save_and_load_suffixes_stay_fixed_while_hud_is_localized() {
    let mut rows = vec![vec![]; 1376];
    rows[1374] = ascii("a.m.");
    rows[1375] = ascii("p.m.");
    check_list_and_hud_suffixes(&PackedLanguage::test_rows(rows));
}

#[test]
#[ignore = "requires original European language tables"]
fn original_save_and_load_suffixes_and_non_english_hud() {
    for (fixture, languages) in [
        (
            "PROMPT_LANGUAGE_EURO1",
            &["f", "gb", "ger", "hol", "ita", "spa"][..],
        ),
        (
            "PROMPT_LANGUAGE_EURO2",
            &["dan", "fin", "gb", "nor", "swe"][..],
        ),
    ] {
        let root = openmt2001::fixtures::path(fixture);
        for name in languages {
            let language = PackedLanguage::load(&root.join(name).join("tycoon")).unwrap();
            if *name == "spa" {
                assert_ne!(language.row(1374).unwrap(), ascii("am"));
                assert_ne!(language.row(1375).unwrap(), ascii("pm"));
            }
            check_list_and_hud_suffixes(&language);
        }
    }
}
