use super::*;

pub fn synthetic_assets() -> Assets {
    let tab = ui::synthetic_text_font(8, 11);
    let map = (0..96).collect::<Vec<_>>();
    Assets {
        base: Vec::new(),
        bounds: vec![[0., 0., 100., 20.]; 26],
        list_layout: openmt2001::frontend_list::Layout::new([32., 95., 303., 357.], 12., 3.)
            .unwrap(),
        info_layout: openmt2001::frontend_list::Layout::new([338., 287., 588., 379.], 12., 3.)
            .unwrap(),
        font1: vec![Surface::solid(); 2],
        font2: vec![Surface::solid(); 2],
        font4: vec![Surface::solid(); 2],
        tab1: tab.clone(),
        tab2: tab.clone(),
        tab4: tab,
        strings: vec![map; 0x700],
        level_text: openmt2001::level_text::LevelTextCatalog::default(),
        slider_textures: vec![Surface::solid(); 109],
    }
}

pub fn view(rows: usize) -> View {
    View {
        visible: true,
        slots: (0..rows)
            .map(|i| crate::save_menu::Slot {
                id: format!("{i}.sav"),
                name: format!("Slot{i}"),
                modified: None,
                metadata: Err("synthetic row".into()),
            })
            .collect(),
        ..View::default()
    }
}

pub fn first(view: &View) -> usize {
    view.first
}

/// An invented selected save with a pending destructive-action prompt.
pub fn confirmation(delete: bool) -> View {
    let mut view = view(1);
    view.selected = Some(0);
    view.modal = Some(if delete {
        Modal::Delete
    } else {
        Modal::Overwrite
    });
    view
}

/// A visible Save dialog with its Save As name entry modal open.
pub fn naming() -> View {
    let mut view = view(0);
    view.modal = Some(Modal::Name);
    view
}
