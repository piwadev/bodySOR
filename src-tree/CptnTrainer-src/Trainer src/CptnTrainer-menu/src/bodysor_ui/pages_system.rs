//! Saved Characters, Settings, and Management (Admin) pages.

use bodysor_core::state::CharacterId;

use crate::paint::Canvas;

use super::BodySorStudio;
use super::scroll::{ListId, ScrollView, thumb_y};
use super::theme::*;

fn draw_scrollbar(cv: &mut Canvas, x: i32, y: i32, w: i32, h: i32, total: usize, view: &ScrollView, s: f32) {
    if view.max <= 0.0 || total == 0 {
        return;
    }
    let sb_x = x + w - sc(5.0, s);
    let track = h.max(1);
    let content = total as f32 * view.row_h as f32;
    let thumb_h = ((track as f32) * ((view.bottom - view.top) as f32 / content).min(1.0))
        .max(sc(20.0, s) as f32)
        .min(track as f32) as i32;
    let ty = thumb_y(y, track, thumb_h, view.position, view.max);
    fill_round(cv, sb_x, ty, sc(3.0, s).max(2), thumb_h, 1.5, [255, 255, 255, 46]);
}

impl BodySorStudio {
    pub fn paint_saved_characters(
        &mut self,
        cv: &mut Canvas,
        x: i32,
        y: i32,
        w: i32,
        h: i32,
        fonts: &StudioFonts,
    ) {
        let s = fonts.scale;
        let mx = self.last_mouse.0;
        let my = self.last_mouse.1;
        let pad = sc(12.0, s);
        let top_h = sc(32.0, s);

        // Character switch as a quiet segmented control.
        let seg_w = sc(150.0, s);
        fill_round(cv, x, y, seg_w, top_h, sc(10.0, s) as f32, BG_SURFACE);
        let half = seg_w / 2;
        for (i, (cid, label)) in [(CharacterId::Jason, "Jason"), (CharacterId::Lucia, "Lucia")].iter().enumerate() {
            let bx = x + i as i32 * half;
            let active = self.state.active_character == *cid;
            let hov = mx >= bx && mx < bx + half && my >= y && my < y + top_h;
            if active {
                fill_round(cv, bx + sc(3.0, s), y + sc(3.0, s), half - sc(6.0, s), top_h - sc(6.0, s), sc(8.0, s) as f32, BG_HOVER);
            }
            let tw = fonts.small.measure(label) as i32;
            cv.text(&fonts.small, bx + (half - tw) / 2, baseline_center(y, top_h, &fonts.small), label, if active || hov { TEXT_PRI } else { TEXT_MUTED });
            self.hits.push(HitBox { x0: bx, y0: y, x1: bx + half, y1: y + top_h, action: HitAction::SwitchCharacter(cid.clone()) });
        }

        let sv_lbl = "Save current look";
        let sv_w = fonts.small.measure(sv_lbl) as i32 + sc(28.0, s);
        let sv_x = x + w - sv_w;
        draw_button(
            cv,
            &mut self.hits,
            &fonts.small,
            sv_x,
            y,
            sv_w,
            top_h,
            sv_lbl,
            true,
            mx >= sv_x && mx < sv_x + sv_w && my >= y && my < y + top_h,
            HitAction::SaveCharPrompt,
        );

        let list_y = y + top_h + sc(10.0, s);
        let list_h = (y + h - list_y).max(sc(80.0, s));

        let snaps = self.state.active_profile().saved_appearances.clone();
        if snaps.is_empty() {
            cv.text(
                &fonts.body,
                x + sc(16.0, s),
                list_y + sc(22.0, s),
                "No saved looks for this character yet.",
                TEXT_SEC,
            );
            draw_text_clipped(cv, &fonts.small, x + sc(16.0, s), list_y + sc(48.0, s), w - sc(32.0, s), "Your current appearance is saved and restored automatically.", TEXT_MUTED);
            return;
        }

        let row_h = sc(62.0, s);
        let visible = (list_h / row_h).max(1) as usize;
        self.last_list_total = snaps.len();
        self.last_list_visible = visible;
        let sv = self.begin_scroll_list(cv, ListId::Saved, snaps.len(), row_h, list_y, list_h);
        let my = sv.mouse_y(my);
        let scroll = sv.first;
        for (slot, snap) in snaps.iter().skip(scroll).take(sv.count).enumerate() {
            self.begin_list_row(scroll + slot);
            let ry = sv.y(slot);
            let hov = mx >= x && mx < x + w && my >= ry && my < ry + row_h;
            if hov {
                fill_round(cv, x, ry + sc(2.0, s), w, row_h - sc(4.0, s), sc(10.0, s) as f32, [255, 255, 255, 9]);
            }

            let del_w = sc(72.0, s);
            let load_w = sc(84.0, s);
            let bh = sc(28.0, s);
            let by = ry + sc(17.0, s);
            let del_x = x + w - pad - del_w;
            let load_x = del_x - load_w - sc(6.0, s);
            draw_quiet_button(
                cv,
                &mut self.hits,
                &fonts.small,
                load_x,
                by,
                load_w,
                bh,
                "Load",
                mx >= load_x && mx < load_x + load_w && my >= by && my < by + bh,
                TEXT_PRI,
                HitAction::LoadSavedChar(snap.id.clone()),
            );
            draw_quiet_button(
                cv,
                &mut self.hits,
                &fonts.small,
                del_x,
                by,
                del_w,
                bh,
                "Delete",
                mx >= del_x && mx < del_x + del_w && my >= by && my < by + bh,
                TEXT_SEC,
                HitAction::DeleteSavedChar(snap.id.clone()),
            );

            let max_tw = (load_x - x - sc(24.0, s)).max(sc(80.0, s));
            let worn_n = snap.equipped.len() + snap.layered_items.len();
            let morph_n =
                snap.body_sliders.len() + snap.face_sliders.len() + snap.fit_sliders.len();
            draw_text_clipped(
                cv,
                &fonts.heading,
                x + sc(14.0, s),
                ry + sc(26.0, s),
                max_tw,
                &snap.name,
                TEXT_PRI,
            );
            let sub = format!(
                "{worn_n} pieces  ·  {morph_n} sliders  ·  Height {:.0}%",
                snap.height_pct
            );
            draw_text_clipped(
                cv,
                &fonts.small,
                x + sc(14.0, s),
                ry + sc(46.0, s),
                max_tw,
                &sub,
                TEXT_SEC,
            );
        }
        self.end_list_rows();
        self.end_scroll_list(cv, &sv);
        draw_scrollbar(cv, x, list_y, w, list_h, snaps.len(), &sv, s);
    }

    pub fn paint_settings(
        &mut self,
        cv: &mut Canvas,
        x: i32,
        y: i32,
        w: i32,
        h: i32,
        fonts: &StudioFonts,
    ) {
        let s = fonts.scale;
        let mx = self.last_mouse.0;
        let my = self.last_mouse.1;
        let pad = sc(14.0, s);
        let row_h = sc(62.0, s);
        let mut ry;

        let synced_n = self.state.synced_wardrobe_items.len();
        let failed_n = self.state.failed_wardrobe_items.len();
        let pending_n = self.wardrobe_pending_count;
        let sync_desc = if !self.game_connected {
            format!("Synced {synced_n} · Skipped {failed_n} · Connects when you enter the game.")
        } else if !self.wardrobe_sync_supported {
            "Unavailable on this game build. Your bodySOR wardrobe still works normally.".to_string()
        } else {
            let pool_txt = if self.wardrobe_pool_most > 0 {
                format!(" · Pool {}/{}", self.wardrobe_pool_used, self.wardrobe_pool_most)
            } else {
                String::new()
            };
            format!("Synced {synced_n} · Pending {pending_n} · Skipped {failed_n}{pool_txt}")
        };
        let rows: Vec<(&str, String, String, bool, HitAction)> = vec![
            (
                "Preview while browsing",
                "Show a piece on your character while you browse. Click again to wear it.".into(),
                if self.state.settings.preview_while_browsing {
                    "ON".into()
                } else {
                    "OFF".into()
                },
                self.state.settings.preview_while_browsing,
                HitAction::TogglePreviewWhileBrowsing,
            ),
            (
                "Free mode",
                "Buy and wear store pieces without spending your balance.".into(),
                if self.state.settings.free_mode {
                    "ON".into()
                } else {
                    "OFF".into()
                },
                self.state.settings.free_mode,
                HitAction::ToggleFreeMode,
            ),
            (
                "Keep this outfit on",
                "Put your outfit back on if the game changes it. Pauses in cutscenes.".into(),
                if self.state.settings.force_outfit { "ON".into() } else { "OFF".into() },
                self.state.settings.force_outfit,
                HitAction::ToggleForceOutfit,
            ),
            (
                "Outfit change animation",
                "Take-off and put-on sequence on outfit change. Skips when unsafe.".into(),
                if self.state.settings.dress_animation { "ON".into() } else { "OFF".into() },
                self.state.settings.dress_animation,
                HitAction::ToggleDressAnimation,
            ),
            (
                "Save item photos while browsing",
                "Save a photo of each piece shown on your character and use it in lists.".into(),
                if self.state.settings.save_item_photos { "ON".into() } else { "OFF".into() },
                self.state.settings.save_item_photos,
                HitAction::ToggleSaveItemPhotos,
            ),
            (
                "Clear item photos",
                "Delete all saved item photos. Lists go back to the simple pictures.".into(),
                "Clear".into(),
                false,
                HitAction::ClearItemPhotos,
            ),
            (
                "In-game wardrobe sync",
                sync_desc,
                if failed_n > 0 { "Retry failed".into() } else { "Sync now".into() },
                false,
                HitAction::RetryWardrobeSync,
            ),
            (
                "Menu key",
                "Change the key that opens and closes bodySOR. Default is F3.".into(),
                if self.rebinding_open_key {
                    "Press any key...".into()
                } else {
                    vk_label(self.state.settings.open_key)
                },
                self.rebinding_open_key,
                HitAction::StartRebindOpenKey,
            ),
            (
                "Save and backups",
                "Every change is saved automatically, with backups.".into(),
                "Save now".into(),
                false,
                HitAction::ManualSave,
            ),
            (
                "Import from viseSOR",
                "Bring over Jason and Lucia body sliders saved by viseSOR.".into(),
                "Import".into(),
                false,
                HitAction::RunViseSorMigration,
            ),
            (
                "Troubleshooting report",
                "Save a report of crashes and clothing problems you can send.".into(),
                "Save report".into(),
                false,
                HitAction::SaveDebugReport,
            ),
        ];

        let settings_h = h.max(row_h);
        self.last_list_total = rows.len();
        self.last_list_visible = (settings_h / row_h).max(1) as usize;
        let sv = self.begin_scroll_list(cv, ListId::Settings, rows.len(), row_h, y, settings_h);
        let settings_total = rows.len();
        let my = sv.mouse_y(my);
        for (slot, (i, (title, desc, btn_lbl, primary, act))) in rows.into_iter().enumerate().skip(sv.first).take(sv.count).enumerate() {
            ry = sv.y(slot);
            self.begin_list_row(i);
            let hov = mx >= x && mx < x + w && my >= ry && my < ry + row_h;
            if i > 0 {
                fill_rect(cv, x, ry, w, 1, HAIRLINE);
            }
            let is_toggle = matches!(act, HitAction::TogglePreviewWhileBrowsing | HitAction::ToggleFreeMode | HitAction::ToggleForceOutfit | HitAction::ToggleDressAnimation | HitAction::ToggleSaveItemPhotos);
            let bw = if is_toggle { sc(40.0, s) } else { (fonts.small.measure(&btn_lbl) as i32 + sc(28.0, s)).max(sc(96.0, s)) };
            let bh = if is_toggle { sc(22.0, s) } else { sc(34.0, s) };
            let bx = x + w - bw;
            let by = ry + (row_h - bh) / 2;
            let max_tw = (bx - x - sc(24.0, s)).max(sc(100.0, s));
            draw_text_clipped(cv, &fonts.body, x, ry + sc(24.0, s), max_tw, title, TEXT_PRI);
            draw_text_clipped(cv, &fonts.small, x, ry + sc(46.0, s), max_tw, &desc, TEXT_MUTED);
            if is_toggle {
                draw_switch(cv, primary, bx, by, bw, bh);
                self.hits.push(HitBox { x0: x, y0: ry, x1: x + w, y1: ry + row_h, action: act });
            } else {
                let bh_hov = hov && mx >= bx;
                fill_round(cv, bx, by, bw, bh, sc(9.0, s) as f32, if primary { RED } else if bh_hov { BG_HOVER } else { BG_ELEVATED });
                let tw = fonts.small.measure(&btn_lbl) as i32;
                cv.text(&fonts.small, bx + (bw - tw) / 2, baseline_center(by, bh, &fonts.small), &btn_lbl, TEXT_PRI);
                self.hits.push(HitBox { x0: bx, y0: by, x1: bx + bw, y1: by + bh, action: act });
            }
        }
        self.end_list_rows();
        self.end_scroll_list(cv, &sv);
        draw_scrollbar(cv, x + sc(10.0, s), y, w, settings_h, settings_total, &sv, s);
    }

    pub fn paint_admin(
        &mut self,
        cv: &mut Canvas,
        x: i32,
        y: i32,
        w: i32,
        h: i32,
        fonts: &StudioFonts,
    ) {
        let s = fonts.scale;
        let mx = self.last_mouse.0;
        let my = self.last_mouse.1;
        let pad = sc(12.0, s);

        // Lock / Unlock header card
        let hdr_h = sc(54.0, s);
        fill_round(cv, x, y, w, hdr_h, sc(12.0, s) as f32, BG_SURFACE);

        let unlocked = self.state.admin.unlocked;
        let has_pin = self.state.admin.pin.is_some();
        let status_txt = if unlocked {
            if has_pin {
                "Management unlocked (PIN protected)"
            } else {
                "Management unlocked"
            }
        } else if has_pin {
            "Management locked — enter your PIN"
        } else {
            "Management locked"
        };
        draw_text_clipped(
            cv,
            &fonts.heading,
            x + pad,
            baseline_center(y, hdr_h, &fonts.heading),
            w - sc(250.0, s),
            status_txt,
            TEXT_PRI,
        );

        let bh = sc(28.0, s);
        let by = y + (hdr_h - bh) / 2;
        let lock_w = sc(104.0, s);
        let lock_x = x + w - pad - lock_w;
        let lock_act = if unlocked {
            HitAction::ToggleAdminLock
        } else if has_pin {
            HitAction::OpenAdminPinPrompt
        } else {
            HitAction::ToggleAdminLock
        };
        draw_button(
            cv,
            &mut self.hits,
            &fonts.small,
            lock_x,
            by,
            lock_w,
            bh,
            if unlocked { "Lock panel" } else { "Unlock" },
            !unlocked,
            mx >= lock_x && mx < lock_x + lock_w && my >= by && my < by + bh,
            lock_act,
        );
        if unlocked {
            let pin_w = sc(108.0, s);
            let pin_x = lock_x - pin_w - sc(6.0, s);
            draw_button(
                cv,
                &mut self.hits,
                &fonts.small,
                pin_x,
                by,
                pin_w,
                bh,
                if has_pin { "Change PIN" } else { "Set PIN" },
                false,
                mx >= pin_x && mx < pin_x + pin_w && my >= by && my < by + bh,
                HitAction::OpenAdminSetPinPrompt,
            );
        }

        if !unlocked {
            let info_y = y + hdr_h + sc(12.0, s);
            fill_rect(cv, x, info_y, w, sc(84.0, s), BG_SURFACE);
            stroke_rect(cv, x, info_y, w, sc(84.0, s), BORDER);
            cv.text(
                &fonts.body,
                x + pad,
                info_y + sc(30.0, s),
                "Local single-player management panel for bodySOR.",
                TEXT_SEC,
            );
            cv.text(&fonts.small, x + pad, info_y + sc(54.0, s), "Edit item prices and visibility, grant or revoke items,", TEXT_MUTED);
            cv.text(&fonts.small, x + pad, info_y + sc(72.0, s), "configure slider limits, and review the audit log.", TEXT_MUTED);
            return;
        }

        // Subtabs: Items | Player | Limits | Audit Log
        let tab_y = y + hdr_h + sc(8.0, s);
        let tab_h = sc(28.0, s);
        let mut bx = x;
        for (st, lbl) in [
            (AdminSubTab::Items, "Catalog items"),
            (AdminSubTab::Player, "Player & outfits"),
            (AdminSubTab::Limits, "Slider limits"),
            (AdminSubTab::AuditLog, "Audit log"),
        ] {
            let hov = mx >= bx && mx < bx + fonts.body.measure(lbl) as i32 + sc(16.0, s) && my >= tab_y && my < tab_y + tab_h;
            let used = draw_underline_tab(cv, &mut self.hits, &fonts.body, bx, tab_y, tab_h + sc(6.0, s), lbl, self.admin_subtab == st, hov, s, HitAction::SelectAdminSubTab(st));
            bx += used + sc(22.0, s);
        }

        let body_y = tab_y + tab_h + sc(28.0, s);
        let body_h = (y + h - body_y).max(sc(80.0, s));

        match self.admin_subtab {
            AdminSubTab::Items => {
                let row_h = sc(46.0, s);
                let visible = (body_h / row_h).max(1) as usize;
                let g = self.state.active_character.gender();
                let all_items: Vec<_> = self
                    .catalog
                    .items
                    .iter()
                    .filter(|i| i.gender.matches(g))
                    .collect();
                self.last_list_total = all_items.len();
                self.last_list_visible = visible;
                let count = all_items.len();
                // The catalog borrow ends here; pick the visible items after registering the list.
                drop(all_items);
                let sv = self.begin_scroll_list(cv, ListId::Admin, count, row_h, body_y, body_h);
                let my = sv.mouse_y(my);
                let scroll = sv.first;
                let items: Vec<_> = self
                    .catalog
                    .items
                    .iter()
                    .filter(|i| i.gender.matches(g))
                    .skip(scroll)
                    .take(sv.count)
                    .cloned()
                    .collect();
                for (i, it) in items.iter().enumerate() {
                    self.begin_list_row(scroll + i);
                    let ry = sv.y(i);
                    let bh = sc(26.0, s);
                    let by = ry + sc(10.0, s);
                    let mut rx = x + w - pad;
                    let pw = sc(64.0, s);
                    rx -= pw;
                    draw_quiet_button(
                        cv,
                        &mut self.hits,
                        &fonts.small,
                        rx,
                        by,
                        pw,
                        bh,
                        "Price",
                        mx >= rx && mx < rx + pw && my >= by && my < by + bh,
                        TEXT_SEC,
                        HitAction::AdminEditItemPricePrompt(it.id),
                    );
                    rx -= sc(76.0, s) + sc(4.0, s);
                    draw_quiet_button(
                        cv,
                        &mut self.hits,
                        &fonts.small,
                        rx,
                        by,
                        sc(76.0, s),
                        bh,
                        if it.featured { "Featured" } else { "Feature" },
                        mx >= rx && mx < rx + sc(76.0, s) && my >= by && my < by + bh,
                        if it.featured { TEXT_PRI } else { TEXT_MUTED },
                        HitAction::AdminToggleItemFeatured(it.id),
                    );
                    rx -= sc(76.0, s) + sc(4.0, s);
                    draw_quiet_button(
                        cv,
                        &mut self.hits,
                        &fonts.small,
                        rx,
                        by,
                        sc(76.0, s),
                        bh,
                        if it.enabled { "Enabled" } else { "Disabled" },
                        mx >= rx && mx < rx + sc(76.0, s) && my >= by && my < by + bh,
                        if it.enabled { TEXT_PRI } else { TEXT_MUTED },
                        HitAction::AdminToggleItemEnabled(it.id),
                    );
                    let max_tw = (rx - x - sc(20.0, s)).max(sc(80.0, s));
                    draw_text_clipped(
                        cv,
                        &fonts.body,
                        x + pad,
                        ry + sc(19.0, s),
                        max_tw,
                        &it.display_name(),
                        TEXT_PRI,
                    );
                    draw_text_clipped(
                        cv,
                        &fonts.small,
                        x + pad,
                        ry + sc(37.0, s),
                        max_tw,
                        &format!("Price: ${}", money(it.base_price)),
                        TEXT_MUTED,
                    );
                }
                self.end_list_rows();
                self.end_scroll_list(cv, &sv);
                draw_scrollbar(cv, x, body_y, w, body_h, self.last_list_total, &sv, s);
            }
            AdminSubTab::Player => {
                let mut ry = body_y + sc(10.0, s);
                let bh = sc(28.0, s);
                // Reset active character button
                cv.text(
                    &fonts.heading,
                    x + pad,
                    baseline_center(ry, bh, &fonts.heading),
                    &format!(
                        "Active character: {}",
                        self.state.active_character.display_name()
                    ),
                    TEXT_PRI,
                );
                let rst_w = sc(148.0, s);
                let rst_x = x + w - pad - rst_w;
                draw_button(
                    cv,
                    &mut self.hits,
                    &fonts.small,
                    rst_x,
                    ry,
                    rst_w,
                    bh,
                    "Reset character",
                    false,
                    mx >= rst_x && mx < rst_x + rst_w && my >= ry && my < ry + bh,
                    HitAction::AdminResetCharacter,
                );
                ry += bh + sc(12.0, s);
                cv.text(
                    &fonts.small,
                    x + pad,
                    ry + sc(12.0, s),
                    "Outfit sets",
                    TEXT_MUTED,
                );
                ry += sc(20.0, s);
                let row_h = sc(38.0, s);
                let g = self.state.active_character.gender();
                let all_outfits: Vec<_> = self
                    .catalog
                    .premade_outfits
                    .iter()
                    .filter(|o| o.gender.matches(g))
                    .cloned()
                    .collect();
                let rem_h = (body_y + body_h - ry).max(row_h);
                let visible = (rem_h / row_h).max(1) as usize;
                self.last_list_total = all_outfits.len();
                self.last_list_visible = visible;
                let sv = self.begin_scroll_list(cv, ListId::Admin, all_outfits.len(), row_h, ry, rem_h);
                let my = sv.mouse_y(my);
                let scroll = sv.first;
                for (slot, o) in all_outfits
                    .iter()
                    .skip(scroll)
                    .take(sv.count)
                    .cloned()
                    .enumerate()
                {
                    self.begin_list_row(scroll + slot);
                    let ry = sv.y(slot);
                    let owned = self.state.owned_outfits.contains(&o.id);
                    draw_text_clipped(
                        cv,
                        &fonts.body,
                        x + pad,
                        baseline_center(ry + sc(4.0, s), bh, &fonts.body),
                        w - sc(130.0, s),
                        &o.name,
                        TEXT_PRI,
                    );
                    let gw = sc(88.0, s);
                    let gx = x + w - pad - gw;
                    draw_quiet_button(
                        cv,
                        &mut self.hits,
                        &fonts.small,
                        gx,
                        ry + sc(4.0, s),
                        gw,
                        bh,
                        if owned { "Owned" } else { "Grant" },
                        mx >= gx && mx < gx + gw && my >= ry && my < ry + row_h,
                        if owned { TEXT_MUTED } else { TEXT_PRI },
                        HitAction::AdminGrantOutfit(o.id),
                    );
                }
                self.end_list_rows();
                self.end_scroll_list(cv, &sv);
                draw_scrollbar(cv, x, sv.top, w, rem_h, self.last_list_total, &sv, s);
            }
            AdminSubTab::Limits => {
                let lim = self.state.admin.slider_limits.clone();
                let rows = [
                    ("Body minimum (%)", lim.body_min_pct, 0u8),
                    ("Body maximum (%)", lim.body_max_pct, 1u8),
                    ("Height maximum (%)", lim.height_max_pct, 2u8),
                    ("Face minimum (%)", lim.face_min_pct, 3u8),
                    ("Face maximum (%)", lim.face_max_pct, 4u8),
                ];
                let row_h = sc(44.0, s);
                let mut ry = body_y + sc(8.0, s);
                for (lbl, val, field) in rows {
                    cv.text(&fonts.body, x + pad, baseline_center(ry + sc(8.0, s), sc(28.0, s), &fonts.body), lbl, TEXT_PRI);
                    let bw = sc(38.0, s);
                    let bh = sc(28.0, s);
                    let by = ry + sc(8.0, s);
                    let plus_x = x + w - pad - bw;
                    let val_x = plus_x - sc(68.0, s);
                    let minus_x = val_x - bw - sc(8.0, s);
                    draw_button(
                        cv,
                        &mut self.hits,
                        &fonts.small,
                        minus_x,
                        by,
                        bw,
                        bh,
                        "-",
                        false,
                        mx >= minus_x && mx < minus_x + bw && my >= by && my < by + bh,
                        HitAction::AdminAdjustLimit { field, delta: -5.0 },
                    );
                    let value_text = format!("{:.0}%", val);
                    cv.text(
                        &fonts.body,
                        val_x + (plus_x - val_x - fonts.body.measure(&value_text)) / 2,
                        baseline_center(by, bh, &fonts.body),
                        &value_text,
                        TEXT_PRI,
                    );
                    draw_button(
                        cv,
                        &mut self.hits,
                        &fonts.small,
                        plus_x,
                        by,
                        bw,
                        bh,
                        "+",
                        false,
                        mx >= plus_x && mx < plus_x + bw && my >= by && my < by + bh,
                        HitAction::AdminAdjustLimit { field, delta: 5.0 },
                    );
                    ry += row_h;
                }
            }
            AdminSubTab::AuditLog => {
                let logs = self.state.admin.action_log.clone();
                if logs.is_empty() {
                    cv.text(
                        &fonts.body,
                        x + pad,
                        body_y + sc(18.0, s),
                        "No management actions logged yet.",
                        TEXT_SEC,
                    );
                } else {
                    let row_h = sc(26.0, s);
                    let visible = ((body_h - sc(16.0, s)) / row_h).max(1) as usize;
                    self.last_list_total = logs.len();
                    self.last_list_visible = visible;
                    let sv = self.begin_scroll_list(cv, ListId::Admin, logs.len(), row_h, body_y + sc(8.0, s), (body_h - sc(16.0, s)).max(row_h));
                    let scroll = sv.first;
                    for (slot, entry) in logs.iter().rev().skip(scroll).take(sv.count).enumerate() {
                        self.begin_list_row(scroll + slot);
                        let ry = sv.y(slot);
                        self.hits.push(HitBox {
                            x0: x + 1,
                            y0: ry,
                            x1: x + w - 1,
                            y1: ry + row_h,
                            action: HitAction::FocusOnly,
                        });
                        let line = format!(
                            "#{} [{}] {} - {}",
                            entry.seq, entry.action, entry.target, entry.detail
                        );
                        draw_text_clipped(
                            cv,
                            &fonts.small,
                            x + pad,
                            baseline_center(ry, row_h, &fonts.small),
                            w - pad * 2,
                            &line,
                            TEXT_SEC,
                        );
                    }
                    self.end_list_rows();
                    self.end_scroll_list(cv, &sv);
                    draw_scrollbar(cv, x, body_y, w, body_h, logs.len(), &sv, s);
                }
            }
        }
    }
}
