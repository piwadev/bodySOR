//! bodySOR Core - standalone clothing, wardrobe & character customization engine.
//! Catalog and GTA VI 1.0.2.1 customization definitions adapted from ACDevkit/Kerosene (MIT License).

pub mod admin;
pub mod catalog;
pub mod economy;
pub mod font;
pub mod native_pack;
pub mod png_out;
pub mod preview;
pub mod render;
pub mod share;
pub mod sliders;
pub mod state;
pub mod storage;
pub mod nav;
pub mod ui;

#[cfg(test)]
mod tests {
    use super::*;
    use catalog::{Catalog, Gender, ItemOverride, SectionKind};
    use economy::{purchase_item, purchase_outfit, PurchaseError};
    use preview::{PreviewAction, PreviewController, PreviewTarget, PREVIEW_DEBOUNCE_MS};
    use state::{BodySorState, CharacterId};
    use storage::{load_state, migrate_visesor_toml, save_state, StorageError};
    use ui::{MainTab, UiApp};

    fn temp_path(name: &str) -> std::path::PathBuf {
        std::env::temp_dir().join(format!("bodysor_test_{name}_{}.toml", std::process::id()))
    }

    #[test]
    fn t01_catalog_loads_all_items_and_categories() {
        let cat = Catalog::load();
        assert_eq!(cat.categories.len(), 43);
        assert!(cat.items.len() >= 6300, "expected >=6300 items, got {}", cat.items.len());
        assert!(!cat.premade_outfits.is_empty());
    }

    #[test]
    fn t02_purchase_save_rejoin_and_no_double_charge() {
        let cat = Catalog::load();
        let mut st = BodySorState::new_with_starter(&cat);
        let target = cat.items.iter().find(|i| !st.owned_items.contains(&i.id) && i.enabled).unwrap().id;
        let expected_price = cat.get(target).unwrap().base_price as u64;
        let start_bal = st.wallet_balance;

        let rec = purchase_item(&mut st, &cat, target).expect("first purchase succeeds");
        assert_eq!(rec.charged, expected_price);
        assert_eq!(st.wallet_balance, start_bal - expected_price);
        assert!(st.owned_items.contains(&target));

        let dup = purchase_item(&mut st, &cat, target);
        assert_eq!(dup, Err(PurchaseError::AlreadyOwned));
        assert_eq!(st.wallet_balance, start_bal - expected_price);

        let p = temp_path("purchase_rejoin");
        let _ = std::fs::remove_file(&p);
        save_state(&st, &p).expect("save succeeds");
        let mut cat2 = Catalog::load();
        let reloaded = load_state(&p, &mut cat2);
        assert!(reloaded.owned_items.contains(&target));
        assert_eq!(reloaded.wallet_balance, start_bal - expected_price);
        let _ = std::fs::remove_file(&p);
    }

    #[test]
    fn t03_equip_unequip_separate_from_ownership() {
        let cat = Catalog::load();
        let mut st = BodySorState::new_with_starter(&cat);
        let unowned = cat.items.iter().find(|i| !st.owned_items.contains(&i.id)).unwrap().id;
        assert!(st.equip_item(&cat, unowned).is_err(), "cannot equip unowned item");

        let owned = *st.owned_items.iter().next().unwrap();
        st.equip_item(&cat, owned).expect("equip owned item");
        assert!(st.active_profile().is_equipped(owned));
        assert!(st.unequip_item(&cat, owned));
        assert!(!st.active_profile().is_equipped(owned));
        assert!(st.owned_items.contains(&owned), "unequipping must keep ownership");
    }

    #[test]
    fn t04_custom_outfits_and_premade_outfits() {
        let cat = Catalog::load();
        let mut st = BodySorState::new_with_starter(&cat);
        let premade = cat.premade_outfits[0].clone();

        let rec = purchase_outfit(&mut st, &cat, &premade.id).expect("buy premade outfit");
        assert_eq!(rec.charged, premade.price as u64);
        assert!(st.owned_outfits.contains(&premade.id));
        for &pid in &premade.items {
            assert!(st.owned_items.contains(&pid));
        }

        let applied = st.apply_outfit_items(&cat, &premade.items);
        assert_eq!(applied, premade.items.len());

        let cid = st.create_custom_outfit("Night Run".into(), premade.items.clone(), 100);
        assert!(st.rename_custom_outfit(&cid, "Vice Night Run".into()));
        assert_eq!(st.active_profile().custom_outfits[0].name, "Vice Night Run");
        assert!(st.delete_custom_outfit(&cid));
        assert!(st.active_profile().custom_outfits.is_empty());
    }

    #[test]
    fn t05_body_hair_makeup_face_and_saved_appearances() {
        let cat = Catalog::load();
        let mut st = BodySorState::new_with_starter(&cat);
        st.active_character = CharacterId::Lucia;

        st.set_body_slider("chest_muscle", 65.0);
        st.set_body_slider("hip_width", 35.0);
        st.set_height_pct(112.0);
        st.set_fit_slider("chest", 2.5);

        st.set_face_slider("jaw_w", -20.0);
        st.set_face_slider("cheek_s", 40.0);

        let hair = cat.items.iter().find(|i| cat.section_of(i) == SectionKind::Hairstyles && i.gender.matches(Gender::Female)).unwrap().id;
        let makeup = cat.items.iter().find(|i| cat.section_of(i) == SectionKind::Makeup && i.gender.matches(Gender::Female)).unwrap().id;
        let tattoo = cat.items.iter().find(|i| cat.section_of(i) == SectionKind::FaceDetails && i.gender.matches(Gender::Female)).unwrap().id;

        for id in [hair, makeup, tattoo] {
            purchase_item(&mut st, &cat, id).unwrap();
            st.equip_item(&cat, id).unwrap();
        }

        let snap_id = st.save_appearance("Lucia Glam".into(), 200);

        st.set_height_pct(100.0);
        st.set_body_slider("chest_muscle", 0.0);
        st.set_face_slider("jaw_w", 0.0);
        st.unequip_item(&cat, makeup);

        assert!(st.load_appearance(&snap_id));
        let p = st.active_profile();
        assert_eq!(p.height_pct, 112.0);
        assert_eq!(p.body_sliders.get("chest_muscle"), Some(&65.0));
        assert_eq!(p.face_sliders.get("jaw_w"), Some(&-20.0));
        assert!(p.is_equipped(hair));
        assert!(p.is_equipped(makeup));
        assert!(p.is_equipped(tattoo));
    }

    #[test]
    fn t06_visesor_migration_imports_bodyshape_without_loss() {
        let cat = Catalog::load();
        let mut st = BodySorState::new_with_starter(&cat);
        let visesor_toml = r#"
[bodyshape.jason.controls]
chest_muscle = 80.0
biceps = 110.0

[bodyshape.jason.base]
083E8443 = 0.45

[bodyshape.lucia.controls]
hip_width = 50.0
butt_size = 75.0
"#;
        let rep = migrate_visesor_toml(visesor_toml, &mut st).expect("migration succeeds");
        assert_eq!(rep.jason_controls, 2);
        assert_eq!(rep.jason_bases, 1);
        assert_eq!(rep.lucia_controls, 2);
        assert!(st.migrated_from_visesor);
        assert_eq!(st.profiles["jason"].body_sliders.get("chest_muscle"), Some(&80.0));
        assert_eq!(st.profiles["lucia"].body_sliders.get("butt_size"), Some(&75.0));
    }

    #[test]
    fn t07_preview_while_browsing_debounce_cancel_and_never_persisted() {
        let mut cat = Catalog::load();
        let mut st = BodySorState::new_with_starter(&cat);
        st.settings.preview_while_browsing = true;

        let mut pc = PreviewController::new();
        let t1 = PreviewTarget { items: vec![111], label: "Jacket A".into() };
        let t2 = PreviewTarget { items: vec![222], label: "Jacket B".into() };

        assert_eq!(pc.on_focus(true, t1, 1000), PreviewAction::None);
        assert_eq!(pc.tick(true, 1050), PreviewAction::None);
        assert_eq!(pc.on_focus(true, t2.clone(), 1080), PreviewAction::None);
        assert_eq!(pc.tick(true, 1080 + PREVIEW_DEBOUNCE_MS - 1), PreviewAction::None);
        assert_eq!(pc.tick(true, 1080 + PREVIEW_DEBOUNCE_MS), PreviewAction::ApplyTemporary(t2));
        assert!(pc.is_previewing_item(222));

        let p = temp_path("preview_not_persisted");
        let _ = std::fs::remove_file(&p);
        save_state(&st, &p).unwrap();
        let reloaded = load_state(&p, &mut cat);
        assert!(!reloaded.active_profile().is_equipped(222));
        assert!(reloaded.settings.preview_while_browsing);

        assert_eq!(pc.cancel(), PreviewAction::RestoreWorn);
        assert!(pc.active().is_none());
        let _ = std::fs::remove_file(&p);
    }

    #[test]
    fn t08_corrupt_save_never_overwritten_and_admin_requires_unlock() {
        let mut cat = Catalog::load();
        let p = temp_path("corrupt_guard");
        std::fs::write(&p, "this is = [not valid toml").unwrap();
        let st = load_state(&p, &mut cat);
        assert!(st.storage_read_only);
        assert!(st.load_warning.is_some());
        assert!(matches!(save_state(&st, &p), Err(StorageError::ReadOnlyAfterCorruptLoad)));
        assert_eq!(std::fs::read_to_string(&p).unwrap(), "this is = [not valid toml");
        let _ = std::fs::remove_file(&p);

        let mut st2 = BodySorState::new_with_starter(&cat);
        let first_id = cat.items[0].id;
        assert!(admin::edit_item(&mut st2, &mut cat, first_id, ItemOverride { price: Some(999), ..Default::default() }, 10).is_err());
        admin::unlock(&mut st2, 11);
        admin::edit_item(&mut st2, &mut cat, first_id, ItemOverride { price: Some(999), ..Default::default() }, 12).unwrap();
        assert_eq!(cat.get(first_id).unwrap().base_price, 999);
        assert!(st2.admin.action_log.len() >= 2);
    }

    #[test]
    fn t09_ui_tabs_render_cleanly() {
        let cat = Catalog::load();
        let st = BodySorState::new_with_starter(&cat);
        let mut ui = UiApp::new();
        let mut canvas = render::Canvas::new(1280, 720);
        for tab in MainTab::ALL {
            ui.switch_tab(tab);
            render::render_ui(&mut canvas, &ui, &st, &cat, true);
        }
        assert_eq!(canvas.rgba.len(), 1280 * 720 * 4);
    }
}
