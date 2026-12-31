//! Renders real Windows GDI antialiased proportional PNG previews of every bodySOR category.
use std::path::PathBuf;
use bodysor_core::admin;
use bodysor_core::preview::PreviewTarget;
use bodysor_core::state::CharacterId;
use bodysor_core::ui::{CameraPreset, MainTab};
use cptn_trainer_menu::bodysor_ui::{BodySorStudio, FaceSubTab, SliderSubTab, StudioFonts};

fn save_shot(studio: &mut BodySorStudio, w: u32, h: u32, fonts: &StudioFonts, path: &PathBuf) {
    let backdrop = [22u8, 26, 36, 255];
    let layers = studio.paint(w, h, fonts);
    let rgba = layers.over(backdrop);
    std::fs::write(path, bodysor_core::png_out::encode_rgba_png(w, h, &rgba)).unwrap();
}

fn main() {
    let out_dir = PathBuf::from(r"Z:\workspace\bodysor\preview\v0.07");
    let _ = std::fs::create_dir_all(&out_dir);

    let (w, h) = (1920u32, 1080u32);
    let src = cptn_trainer_menu::bodysor_fonts();
    let fonts = StudioFonts::new(src.as_ref(), 1.0);

    let mut studio = BodySorStudio::new();
    studio.open = true;
    studio.game_connected = true;
    studio.metaped_ready = true;
    studio.bodyshape_ready = true;
    studio.pose_morphs_ready = true;
    studio.state.active_character = CharacterId::Jason;


    // Seed a few sample item photos (as if captured from the character) so the list shows photos mixed with silhouettes.
    {
        let sample = |kind: u8, col: [u8; 3]| -> cptn_trainer_menu::bodysor_thumbs::ThumbImage {
            let sz = 144usize;
            let mut rgba = vec![0u8; sz * sz * 4];
            for y in 0..sz {
                for x in 0..sz {
                    let fx = x as f32 / sz as f32;
                    let fy = y as f32 / sz as f32;
                    let i = (y * sz + x) * 4;
                    // Soft studio backdrop with a vignette.
                    let v = (1.0 - ((fx - 0.5).powi(2) + (fy - 0.42).powi(2)) * 1.1).clamp(0.5, 1.0);
                    let bg = [74.0 * v, 66.0 * v, 62.0 * v];
                    // Shoulders / neck hint behind the garment.
                    let skin = (fx - 0.5).abs() < 0.07 && fy > 0.08 && fy < 0.30 || (fy > 0.24 && fy < 0.36 && (fx - 0.5).abs() < 0.34 - (fy - 0.24) * 0.4);
                    let mut px = if skin { [176.0 * v, 132.0 * v, 108.0 * v] } else { bg };
                    let inside = match kind {
                        0 => {
                            let dx = (fx - 0.5) / 0.27;
                            let dy = (fy - 0.50) / 0.26;
                            (dx * dx + dy * dy < 1.0 && fy < 0.52) || (fy >= 0.50 && fy < 0.60 && fx > 0.24 && fx < 0.80)
                        }
                        1 => {
                            let torso = (fx - 0.5).abs() < 0.22 && fy > 0.30 && fy < 0.86;
                            let sleeve = fy > 0.30 && fy < 0.52 && (fx - 0.5).abs() < 0.36 && (fx - 0.5).abs() >= 0.22;
                            let neck = (fx - 0.5).abs() < 0.09 && fy > 0.26 && fy < 0.34;
                            (torso || sleeve) && !neck
                        }
                        _ => {
                            let dx = (fx - 0.5) / 0.24;
                            let dy = (fy - 0.52) / 0.30;
                            dx * dx + dy * dy < 1.0 && fy > 0.30
                        }
                    };
                    if inside {
                        let light = 0.86 + 0.30 * (1.0 - fx) + 0.10 * (1.0 - fy);
                        let fold = 1.0 + 0.06 * ((fx * 40.0).sin());
                        px = [col[0] as f32 * light * fold, col[1] as f32 * light * fold, col[2] as f32 * light * fold];
                    }
                    for c in 0..3 {
                        rgba[i + c] = px[c].clamp(0.0, 255.0) as u8;
                    }
                    rgba[i + 3] = 255;
                }
            }
            cptn_trainer_menu::bodysor_thumbs::ThumbImage { w: sz as u32, h: sz as u32, rgba }
        };
        studio.tab = MainTab::Store;
        studio.category_idx = 0;
        let ids = studio.filtered_items();
        let kinds = [0u8, 2, 2, 2];
        let cols = [[214, 70, 110], [40, 40, 44], [150, 150, 156], [90, 92, 100]];
        for (n, &id) in ids.iter().take(4).enumerate() {
            studio.item_thumbs.seed_photo(id, sample(kinds[n], cols[n]));
        }
        let tops: Vec<u32> = studio
            .catalog
            .items
            .iter()
            .filter(|it| it.name.contains("T-Shirt") || it.name.contains("Tank"))
            .map(|it| it.id)
            .take(40)
            .collect();
        for &id in tops.iter() {
            let name = studio.catalog.get(id).map(|i| i.name.clone()).unwrap_or_default();
            let variant = studio.catalog.get(id).map(|i| i.variant.clone()).unwrap_or_default();
            let col = if variant.contains("Pink") || name.contains("Pink") {
                [236, 176, 196]
            } else if variant.contains("Cream") {
                [226, 210, 176]
            } else {
                [232, 232, 228]
            };
            studio.item_thumbs.seed_photo(id, sample(1, col));
        }
        studio.category_idx = 0;
    }

    // 01. Overview
    studio.tab = MainTab::Overview;
    save_shot(&mut studio, w, h, &fonts, &out_dir.join("01_overview.png"));

    // 02. Wardrobe
    studio.tab = MainTab::Wardrobe;
    studio.category_idx = 0;
    save_shot(&mut studio, w, h, &fonts, &out_dir.join("02_wardrobe.png"));

    // 03. Clothing Store (with Preview while browsing ON + active PREVIEW badge)
    studio.tab = MainTab::Store;
    studio.state.settings.preview_while_browsing = true;
    let items = studio.filtered_items();
    if let Some(&first_id) = items.get(1) {
        studio.item_cursor = 1;
        let lbl = studio.catalog.get(first_id).map_or("Item", |i| i.name.as_str()).to_string();
        let _ = studio.preview.on_focus(true, PreviewTarget { items: vec![first_id], label: lbl }, 0);
        let _ = studio.preview.tick(true, 200);
    }
    save_shot(&mut studio, w, h, &fonts, &out_dir.join("03_clothing_store.png"));
    let _ = studio.preview.cancel();

    // 04. Outfits
    studio.tab = MainTab::Outfits;
    studio.cam_preset = CameraPreset::FullBody;
    save_shot(&mut studio, w, h, &fonts, &out_dir.join("04_outfits.png"));

    // 05. Body Customization (real 36 controls)
    studio.tab = MainTab::Body;
    studio.slider_subtab = SliderSubTab::Body;
    studio.body_group = 0;
    studio.body_sliders_pct[0] = 35.0;
    studio.body_sliders_pct[1] = 55.0;
    studio.body_sliders_pct[2] = 20.0;
    studio.sliders_dirty = true;
    studio.cam_preset = CameraPreset::Front;
    save_shot(&mut studio, w, h, &fonts, &out_dir.join("05_body_customization.png"));

    // 05b. Height & Clothes Fit
    studio.slider_subtab = SliderSubTab::HeightAndFit;
    studio.height_pct = 112.0;
    studio.fit_sliders_cm[0] = 2.5;
    studio.fit_sliders_cm[6] = 3.0;
    save_shot(&mut studio, w, h, &fonts, &out_dir.join("05b_height_and_fit.png"));

    // 06. Hairstyles
    studio.tab = MainTab::Hairstyles;
    studio.category_idx = 0;
    studio.cam_preset = CameraPreset::FaceCloseUp;
    save_shot(&mut studio, w, h, &fonts, &out_dir.join("06_hairstyles.png"));

    // 07. Makeup (switch to Lucia)
    studio.state.active_character = CharacterId::Lucia;
    studio.tab = MainTab::Makeup;
    studio.category_idx = 0;
    save_shot(&mut studio, w, h, &fonts, &out_dir.join("07_makeup.png"));

    // 08. Face & Details (30 real Face morphs)
    studio.tab = MainTab::FaceDetails;
    studio.face_subtab = FaceSubTab::Morphs;
    studio.face_section = 1;
    studio.face_sliders_pct[4] = 25.0;
    studio.face_sliders_pct[5] = -15.0;
    save_shot(&mut studio, w, h, &fonts, &out_dir.join("08_face_and_details.png"));

    // 09. Accessories
    studio.tab = MainTab::Accessories;
    studio.category_idx = 0;
    save_shot(&mut studio, w, h, &fonts, &out_dir.join("09_accessories.png"));

    // 10. Saved Characters
    studio.tab = MainTab::SavedCharacters;
    studio.state.save_appearance("Evening Streetwear".into(), 1735600000);
    save_shot(&mut studio, w, h, &fonts, &out_dir.join("10_saved_characters.png"));

    // 11. Settings (with live v0.04 wardrobe sync status + outfit change animation)
    studio.wardrobe_sync_supported = true;
    studio.wardrobe_pool_used = 412;
    studio.wardrobe_pool_most = 5700;
    studio.wardrobe_pending_count = 0;
    for id in studio.state.owned_items.iter().take(42).copied().collect::<Vec<_>>() {
        studio.state.synced_wardrobe_items.insert(id);
    }
    studio.state.failed_wardrobe_items.insert(999_001, "no in-game wardrobe slot".into());
    studio.state.failed_wardrobe_items.insert(999_002, "no in-game wardrobe slot".into());
    studio.tab = MainTab::Settings;
    save_shot(&mut studio, w, h, &fonts, &out_dir.join("11_settings.png"));

    // 12. Management (Unlocked)
    studio.tab = MainTab::Admin;
    admin::unlock(&mut studio.state, 1735600001);
    save_shot(&mut studio, w, h, &fonts, &out_dir.join("12_management.png"));

    // 13. 1440p scaling check
    let fonts_1440 = StudioFonts::new(src.as_ref(), 2560.0 / 1920.0);
    studio.tab = MainTab::Store;
    save_shot(&mut studio, 2560, 1440, &fonts_1440, &out_dir.join("13_scaling_1440p.png"));

    // Extra review shots: clothing bag, buy-all confirmation, category list.
    studio.modal = cptn_trainer_menu::bodysor_ui::ModalKind::None;
    studio.state.active_character = CharacterId::Jason;
    studio.tab = MainTab::Outfits;
    studio.outfits_subtab = cptn_trainer_menu::bodysor_ui::OutfitsSubTab::Custom;
    {
        let profile = studio.state.active_profile_mut();
        for (i, name) in ["Evening Streetwear", "Beach day", "Tailored jacket"].iter().enumerate() {
            profile.custom_outfits.push(bodysor_core::state::CustomOutfit {
                id: format!("bag{i}"),
                name: name.to_string(),
                items: vec![1, 2, 3],
                created_ts: 1735600000,
            });
        }
    }
    // Seed sample outfit thumbnails into cache so the clothing bag preview shows real thumbnails + placeholder.
    {
        let make_portrait = |bg_top: [u8; 3], bg_bot: [u8; 3], jacket: [u8; 3]| -> cptn_trainer_menu::bodysor_thumbs::ThumbImage {
            let sz = 128u32;
            let mut rgba = vec![0u8; (sz * sz * 4) as usize];
            for y in 0..sz {
                let t = y as f32 / (sz - 1) as f32;
                for x in 0..sz {
                    let idx = ((y * sz + x) * 4) as usize;
                    let mut r = bg_top[0] as f32 * (1.0 - t) + bg_bot[0] as f32 * t;
                    let mut g = bg_top[1] as f32 * (1.0 - t) + bg_bot[1] as f32 * t;
                    let mut b = bg_top[2] as f32 * (1.0 - t) + bg_bot[2] as f32 * t;
                    let fx = (x as f32 - 64.0) / 64.0;
                    let fy = (y as f32 - 64.0) / 64.0;
                    // Soft silhouette of head + shoulders/torso
                    let head = (fx * fx) / 0.055 + ((fy + 0.42) * (fy + 0.42)) / 0.075;
                    let torso = (fx * fx) / 0.24 + ((fy - 0.35) * (fy - 0.35)) / 0.55;
                    if head < 1.0 {
                        r = 212.0 - fy * 25.0; g = 172.0 - fy * 20.0; b = 148.0 - fy * 18.0;
                    } else if torso < 1.0 && fy > -0.18 {
                        r = jacket[0] as f32; g = jacket[1] as f32; b = jacket[2] as f32;
                    }
                    rgba[idx] = r.clamp(0.0, 255.0) as u8;
                    rgba[idx + 1] = g.clamp(0.0, 255.0) as u8;
                    rgba[idx + 2] = b.clamp(0.0, 255.0) as u8;
                    rgba[idx + 3] = 255;
                }
            }
            cptn_trainer_menu::bodysor_thumbs::ThumbImage { w: sz, h: sz, rgba }
        };
        studio.thumb_cache.insert("bag0".into(), Some(make_portrait([42, 46, 58], [20, 22, 28], [168, 44, 56])));
        studio.thumb_cache.insert("bag1".into(), Some(make_portrait([54, 72, 92], [28, 38, 52], [220, 198, 162])));
        studio.thumb_cache.insert("bag2".into(), None);
        let _ = studio.preview.apply_manual(PreviewTarget {
            items: vec![1, 2, 3],
            label: "Evening Streetwear".into(),
        });
    }
    save_shot(&mut studio, w, h, &fonts, &out_dir.join("14_clothing_bag.png"));
    let _ = studio.preview.cancel();
    studio.outfits_subtab = cptn_trainer_menu::bodysor_ui::OutfitsSubTab::PreMade;
    studio.modal = cptn_trainer_menu::bodysor_ui::ModalKind::ConfirmBuyAll(2);
    studio.tab = MainTab::Store;
    save_shot(&mut studio, w, h, &fonts, &out_dir.join("15_buy_all_confirm.png"));
    studio.modal = cptn_trainer_menu::bodysor_ui::ModalKind::None;
    studio.category_menu_open = true;
    save_shot(&mut studio, w, h, &fonts, &out_dir.join("16_category_menu.png"));

    // 17. Import Share Code modal (offline BSOR1- round-trip + owned/missing preview)
    let sample_items: Vec<u32> = studio.catalog.items.iter().take(5).map(|i| i.id).collect();
    let payload = bodysor_core::share::SharePayload {
        character: CharacterId::Jason,
        name: "Vice Night Cruiser".to_string(),
        items: sample_items.clone(),
    };
    let code5 = bodysor_core::share::encode_offline_code(&payload).unwrap();
    let decoded5 = bodysor_core::share::decode_offline_code(&code5).unwrap();
    assert_eq!(decoded5.items, sample_items);
    let payload10 = bodysor_core::share::SharePayload {
        character: CharacterId::Lucia,
        name: "Ocean Beach Club".to_string(),
        items: studio.catalog.items.iter().take(10).map(|i| i.id).collect(),
    };
    let code10 = bodysor_core::share::encode_offline_code(&payload10).unwrap();
    println!("SHARE_CODE_CHECK: 5-piece len={} ({}) | 10-piece len={}", code5.len(), code5, code10.len());
    studio.category_menu_open = false;
    studio.state.active_character = CharacterId::Jason;
    studio.tab = MainTab::Outfits;
    studio.outfits_subtab = cptn_trainer_menu::bodysor_ui::OutfitsSubTab::Custom;
    studio.text_buf = "KY9F-W2H7-EE58".to_string();
    studio.share_lookup_code = "KY9FW2H7EE58".to_string();
    studio.share_lookup_pending = false;
    studio.share_lookup_result = Some(("KY9FW2H7EE58".to_string(), Ok(payload.clone())));
    studio.modal = cptn_trainer_menu::bodysor_ui::ModalKind::ImportOutfitCode;
    save_shot(&mut studio, w, h, &fonts, &out_dir.join("17_import_share_code.png"));

    // 18. Share Outfit Result modal (12-char code + offline fallback)
    studio.share_publish_pending = false;
    studio.last_shared_code = Some(("Evening Streetwear".to_string(), "KY9F-W2H7-EE58".to_string(), code5.clone(), None));
    studio.modal = cptn_trainer_menu::bodysor_ui::ModalKind::ShareOutfitResult;
    save_shot(&mut studio, w, h, &fonts, &out_dir.join("18_share_code_result.png"));

    // 19. Controller Mode preview (visible focus highlight + controller button hints bar)
    studio.modal = cptn_trainer_menu::bodysor_ui::ModalKind::None;
    studio.tab = MainTab::Store;
    studio.category_idx = 1;
    studio.item_cursor = 1;
    studio.controller_mode = true;
    studio.keyboard_focus_visible = true;
    // Paint once to populate hit boxes, then focus the first store item row and capture!
    let _ = studio.paint(w, h, &fonts);
    studio.focused_hit = studio.default_content_focus();
    save_shot(&mut studio, w, h, &fonts, &out_dir.join("19_controller_mode.png"));
    studio.controller_mode = false;
    studio.keyboard_focus_visible = false;

    // 20. 4K (3840x2160, 2.0x scale) responsive layout check
    let fonts_4k = StudioFonts::new(src.as_ref(), 2.0);
    studio.tab = MainTab::Store;
    studio.category_idx = 1;
    studio.item_cursor = 1;
    studio.controller_mode = true;
    save_shot(&mut studio, 3840, 2160, &fonts_4k, &out_dir.join("20_scaling_4k.png"));
    studio.controller_mode = false;
    println!("Rendered previews!");
}
