//! Renders real Windows GDI antialiased proportional PNG previews of bodySOR Appearance Studio.
use std::path::PathBuf;
use bodysor_core::preview::PreviewTarget;
use bodysor_core::ui::{CameraPreset, MainTab};
use cptn_trainer_menu::bodysor_ui::{BodySorStudio, SliderSubTab, StudioFonts};

fn main() {
    let out_dir = PathBuf::from(r"Z:\workspace\bodysor\preview");
    let _ = std::fs::create_dir_all(&out_dir);

    let (w, h) = (1920u32, 1080u32);
    let src = cptn_trainer_menu::system_fonts();
    let fonts = StudioFonts::new(src.as_ref(), 1.0);

    // Dark studio backdrop representing the GTA VI world behind the transparent overlay
    let backdrop = [20u8, 24, 34, 255];

    let mut studio = BodySorStudio::new();
    studio.open = true;
    studio.game_connected = true;
    studio.metaped_ready = true;
    studio.bodyshape_ready = true;
    studio.live_worn_count = 14;
    studio.assets_released = 6;

    // 1. Wardrobe + Preview while browsing ON + active TEMPORARY PREVIEW pill
    studio.tab = MainTab::Store;
    studio.state.settings.preview_while_browsing = true;
    let items = studio.filtered_items();
    if let Some(&first_id) = items.get(2) {
        studio.item_cursor = 2;
        let lbl = studio.catalog.get(first_id).map_or("Item", |i| i.name.as_str()).to_string();
        let _ = studio.preview.on_focus(true, PreviewTarget { items: vec![first_id], label: lbl }, 0);
        let _ = studio.preview.tick(true, 200);
    }
    let layers = studio.paint(w, h, &fonts);
    let rgba = layers.over(backdrop);
    std::fs::write(&out_dir.join("01_wardrobe_preview_mode.png"), bodysor_core::png_out::encode_rgba_png(w, h, &rgba)).unwrap();

    // 2. Body Sliders (36 LIVE) + honestly marked unsupported Face/Height/Fit tabs
    let _ = studio.preview.cancel();
    studio.tab = MainTab::Body;
    studio.slider_subtab = SliderSubTab::BodyReal;
    studio.body_group = 0;
    studio.body_sliders[0] = 0.45;
    studio.body_sliders[1] = 0.30;
    studio.body_sliders[2] = 0.25;
    studio.body_sliders[3] = 0.60;
    studio.body_sliders[4] = 0.15;
    studio.body_sliders[5] = -0.10;
    studio.cam_preset = CameraPreset::Front;
    let layers = studio.paint(w, h, &fonts);
    let rgba = layers.over(backdrop);
    std::fs::write(&out_dir.join("02_body_sliders.png"), bodysor_core::png_out::encode_rgba_png(w, h, &rgba)).unwrap();

    // 3. Outfits (Pre-made + Custom)
    studio.tab = MainTab::Outfits;
    studio.cam_preset = CameraPreset::FullBody;
    let layers = studio.paint(w, h, &fonts);
    let rgba = layers.over(backdrop);
    std::fs::write(&out_dir.join("03_outfits.png"), bodysor_core::png_out::encode_rgba_png(w, h, &rgba)).unwrap();

    // 4. Settings & Coexistence Diagnostics
    studio.tab = MainTab::Settings;
    let layers = studio.paint(w, h, &fonts);
    let rgba = layers.over(backdrop);
    std::fs::write(&out_dir.join("04_settings_coexistence.png"), bodysor_core::png_out::encode_rgba_png(w, h, &rgba)).unwrap();

    println!("Rendered 4 real Windows GDI antialiased PNG previews!");
}
