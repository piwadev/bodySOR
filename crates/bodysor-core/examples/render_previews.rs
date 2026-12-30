//! Offline PNG preview renderer for bodySOR UI pages.

use bodysor_core::admin;
use bodysor_core::catalog::Catalog;
use bodysor_core::economy::purchase_item;
use bodysor_core::png_out::encode_rgba_png;
use bodysor_core::preview::PreviewTarget;
use bodysor_core::render::{render_ui, Canvas};
use bodysor_core::state::{BodySorState, CharacterId};
use bodysor_core::ui::{MainTab, UiApp};
use std::path::PathBuf;

fn save_page(dir: &PathBuf, name: &str, ui: &UiApp, state: &BodySorState, catalog: &Catalog) {
    let mut canvas = Canvas::new(1280, 720);
    render_ui(&mut canvas, ui, state, catalog, true);
    let png = encode_rgba_png(canvas.w, canvas.h, &canvas.rgba);
    let path = dir.join(name);
    std::fs::write(&path, png).expect("write png");
    println!("Rendered {}", path.display());
}

fn main() {
    let out_dir = PathBuf::from("/workspace/bodysor/preview");
    std::fs::create_dir_all(&out_dir).expect("mkdir preview");

    let catalog = Catalog::load();
    let mut state = BodySorState::new_with_starter(&catalog);
    state.migrated_from_visesor = true;

    let starter: Vec<u32> = state.owned_items.iter().copied().collect();
    for id in starter.iter().take(3) {
        let _ = state.equip_item(&catalog, *id);
    }
    let extra = catalog.items.iter().find(|i| !state.owned_items.contains(&i.id) && i.base_price > 200).unwrap().id;
    let _ = purchase_item(&mut state, &catalog, extra);
    state.set_body_slider("chest_muscle", 45.0);
    state.set_body_slider("chest_fat", -15.0);
    state.set_height_pct(108.0);
    state.set_face_slider("head_w", 15.0);
    state.set_face_slider("jaw_w", 25.0);
    state.save_appearance("Jason Street Classic".into(), 1735590000);
    admin::unlock(&mut state, 1735590100);
    let _ = admin::grant_item(&mut state, extra, 1735590105);

    let mut ui = UiApp::new();
    ui.open = true;

    ui.switch_tab(MainTab::Overview);
    save_page(&out_dir, "01_overview.png", &ui, &state, &catalog);

    ui.switch_tab(MainTab::Wardrobe);
    let _ = ui.preview.on_focus(true, PreviewTarget { items: vec![extra], label: catalog.get(extra).unwrap().display_name() }, 0);
    let _ = ui.preview.tick(true, 200);
    save_page(&out_dir, "02_wardrobe.png", &ui, &state, &catalog);

    ui.switch_tab(MainTab::Store);
    save_page(&out_dir, "03_store.png", &ui, &state, &catalog);

    ui.switch_tab(MainTab::Outfits);
    save_page(&out_dir, "04_outfits.png", &ui, &state, &catalog);

    ui.switch_tab(MainTab::Body);
    save_page(&out_dir, "05_body_studio.png", &ui, &state, &catalog);

    state.active_character = CharacterId::Lucia;
    ui.switch_tab(MainTab::Makeup);
    save_page(&out_dir, "06_makeup_lucia.png", &ui, &state, &catalog);

    ui.switch_tab(MainTab::FaceDetails);
    save_page(&out_dir, "07_face_details.png", &ui, &state, &catalog);

    ui.switch_tab(MainTab::Admin);
    save_page(&out_dir, "08_admin.png", &ui, &state, &catalog);
}
