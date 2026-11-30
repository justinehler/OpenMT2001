//! Supplied-layout coverage through Menu's pointer and button input route.
use super::*;

fn click(menu: &mut Menu, [l, t, r, b]: [f32; 4]) {
    menu.pointer([(l + r) * 0.5, (t + b) * 0.5]);
    menu.mouse_button(true);
    menu.mouse_button(false);
}

#[test]
#[ignore = "requires original menu assets, fonts and scripts"]
fn original_profile_overflow_opens_and_reopens_through_pointer() {
    let read = |key| fs::read(openmt2001::fixtures::path(key)).unwrap();
    let directory = read("ARCHIVE_DIR");
    let archive = read("ARCHIVE_BIN");
    let executable = read("EXE");
    let index = ArchiveIndex::parse(&directory, archive.len() as u64).unwrap();
    let parameter = openmt2001::fixtures::path("PARAMETERS");
    let exe = openmt2001::fixtures::path("EXE");
    let scratch = openmt2001::fixtures::ScratchDirectory::new("PROFILE_POINTER_REOPEN");
    let root = scratch.0.clone();
    fs::create_dir_all(&root).unwrap();
    let names = (1..=12)
        .map(|i| format!("Player{i:02}\n"))
        .collect::<String>();
    fs::write(
        root.join("profiles.txt"),
        format!("OpenMT2001 profiles 1\n9\n{names}"),
    )
    .unwrap();
    let mut menu = Menu::new(
        Assets::load(
            &index,
            &archive,
            parameter.parent().unwrap().parent().unwrap(),
            &exe.parent()
                .unwrap()
                .parent()
                .unwrap()
                .join("US/language/usa"),
            &openmt2001::fixtures::path("SCRIPTS"),
            root.clone(),
            root.join("saves"),
            &executable,
        )
        .unwrap(),
    );
    // Profile::load derives this layout from the shipped panel and list font.
    let (_, _, layout) = menu.profile.selection_layout_for_test();
    let rows = layout.visible_rows();
    assert_eq!(rows, 7);
    assert!(menu.profile.store.names.len() > rows);
    assert!(!menu.profile.visible);
    let name_bounds = menu.assets.bounds[0];
    let entry = index
        .find("gamedata2\\brand_new_panels\\login_select.tm")
        .unwrap();
    let mesh =
        CachedMesh::parse(&archive[entry.offset as usize..(entry.offset + entry.length) as usize])
            .unwrap();
    let back_bounds = ui_mesh::regions(&mesh, 0).unwrap()[12].bounds;

    // 0x498a00 rebuilds; 0x498850 reveals the active identity at the last row.
    click(&mut menu, name_bounds);
    assert!(menu.profile.visible && menu.profile.name.is_none());
    let (chosen, first, _) = menu.profile.selection_layout_for_test();
    assert_eq!((chosen, first), (Some(9), 3));
    let [x, y] = layout.text_origin(rows - 1);
    assert_eq!(menu.profile.hit([x + 1., y + 1.]), Some(4 + 9));

    // Deliver wheel input while the pointer is over the list, then Back.
    menu.pointer(layout.text_origin(0));
    menu.scroll(-100);
    let (chosen, first, _) = menu.profile.selection_layout_for_test();
    assert_eq!((chosen, first), (Some(9), 0));
    assert_ne!(menu.profile.hit([x + 1., y + 1.]), Some(4 + 9));
    click(&mut menu, back_bounds);
    assert!(!menu.profile.visible);
    assert_eq!(menu.profile.store.current, Some(9));

    click(&mut menu, name_bounds);
    assert!(menu.profile.visible && menu.profile.name.is_none());
    let (chosen, first, _) = menu.profile.selection_layout_for_test();
    assert_eq!((chosen, first), (Some(9), 3));
    assert_eq!(menu.profile.hit([x + 1., y + 1.]), Some(4 + 9));
}
