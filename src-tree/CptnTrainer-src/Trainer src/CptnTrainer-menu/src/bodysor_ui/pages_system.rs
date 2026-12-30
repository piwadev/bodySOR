//! Saved Characters, Settings, and Management (Admin) pages.

use bodysor_core::state::CharacterId;

use crate::paint::Canvas;

use super::BodySorStudio;
use super::theme::*;

fn draw_scrollbar(
    cv: &mut Canvas,
    x: i32,
    y: i32,
    w: i32,
    h: i32,
    total: usize,
    visible: usize,
    offset: usize,
    s: f32,
) {
    if total <= visible || visible == 0 {
        return;
    }
    let sb_x = x + w - sc(5.0, s);
    let thumb_h = ((h * visible as i32) / total as i32).max(sc(20.0, s));
    let max_scroll = total.saturating_sub(visible).max(1);
    let thumb_y = y + ((h - thumb_h) * offset.min(max_scroll) as i32) / max_scroll as i32;
    fill_rect(cv, sb_x, thumb_y, sc(3.0, s), thumb_h, RED_DIM);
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

        // Character switcher + Save Current Appearance button
        let mut bx = x;
        let sw_w = sc(96.0, s);
        draw_button(
            cv,
            &mut self.hits,
            &fonts.small,
            bx,
            y,
            sw_w,
            top_h,
            "Jason",
            self.state.active_character == CharacterId::Jason,
            mx >= bx && mx < bx + sw_w && my >= y && my < y + top_h,
            HitAction::SwitchCharacter(CharacterId::Jason),
        );
        bx += sw_w + sc(6.0, s);
        draw_button(
            cv,
            &mut self.hits,
            &fonts.small,
            bx,
            y,
            sw_w,
            top_h,
            "Lucia",
            self.state.active_character == CharacterId::Lucia,
            mx >= bx && mx < bx + sw_w && my >= y && my < y + top_h,
            HitAction::SwitchCharacter(CharacterId::Lucia),
        );

        let sv_w = sc(170.0, s);
        let sv_x = x + w - sv_w;
        draw_button(
            cv,
            &mut self.hits,
            &fonts.small,
            sv_x,
            y,
            sv_w,
            top_h,
            "+ Save Current Appearance",
            true,
            mx >= sv_x && mx < sv_x + sv_w && my >= y && my < y + top_h,
            HitAction::SaveCharPrompt,
        );

        let list_y = y + top_h + sc(10.0, s);
        let list_h = (y + h - list_y).max(sc(80.0, s));
        fill_rect(cv, x, list_y, w, list_h, BG_SURFACE);
        stroke_rect(cv, x, list_y, w, list_h, BORDER);

        let snaps = self.state.active_profile().saved_appearances.clone();
        if snaps.is_empty() {
            cv.text(
                &fonts.body,
                x + sc(16.0, s),
                list_y + sc(22.0, s),
                "No saved appearances yet for this character.",
                TEXT_SEC,
            );
            cv.text(&fonts.small, x + sc(16.0, s), list_y + sc(48.0, s), "Your active appearance is automatically saved and restored whenever you enter the game or switch characters.", TEXT_MUTED);
            return;
        }

        let row_h = sc(62.0, s);
        let visible = (list_h / row_h).max(1) as usize;
        self.last_list_total = snaps.len();
        self.last_list_visible = visible;
        let scroll = self.saved_scroll.clamp(snaps.len(), visible);
        for (slot, snap) in snaps.iter().skip(scroll).take(visible).enumerate() {
            self.begin_list_row(scroll + slot);
            let ry = list_y + (slot as i32) * row_h;
            let hov = mx >= x && mx < x + w && my >= ry && my < ry + row_h;
            fill_rect(
                cv,
                x + 1,
                ry + 1,
                w - 2,
                row_h - 2,
                if hov { BG_HOVER } else { BG_SURFACE },
            );

            let del_w = sc(72.0, s);
            let load_w = sc(84.0, s);
            let bh = sc(28.0, s);
            let by = ry + sc(17.0, s);
            let del_x = x + w - pad - del_w;
            let load_x = del_x - load_w - sc(6.0, s);
            draw_button(
                cv,
                &mut self.hits,
                &fonts.small,
                load_x,
                by,
                load_w,
                bh,
                "Load",
                true,
                mx >= load_x && mx < load_x + load_w && my >= by && my < by + bh,
                HitAction::LoadSavedChar(snap.id.clone()),
            );
            draw_button(
                cv,
                &mut self.hits,
                &fonts.small,
                del_x,
                by,
                del_w,
                bh,
                "Delete",
                false,
                mx >= del_x && mx < del_x + del_w && my >= by && my < by + bh,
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
                ry + sc(10.0, s),
                max_tw,
                &snap.name,
                TEXT_PRI,
            );
            let sub = format!(
                "{worn_n} equipped items  -  {morph_n} morph sliders  -  Height {:.0}%",
                snap.height_pct
            );
            draw_text_clipped(
                cv,
                &fonts.small,
                x + sc(14.0, s),
                ry + sc(34.0, s),
                max_tw,
                &sub,
                TEXT_SEC,
            );
        }
    }

    pub fn paint_settings(
        &mut self,
        cv: &mut Canvas,
        x: i32,
        y: i32,
        w: i32,
        _h: i32,
        fonts: &StudioFonts,
    ) {
        let s = fonts.scale;
        let mx = self.last_mouse.0;
        let my = self.last_mouse.1;
        let pad = sc(14.0, s);
        let row_h = sc(56.0, s);
        let gap = sc(8.0, s);
        let mut ry = y;

        let rows: Vec<(&str, &str, String, bool, HitAction)> = vec![
            (
                "Preview While Browsing",
                "Show items on your character immediately while browsing; click once more to wear.",
                if self.state.settings.preview_while_browsing {
                    "ON".into()
                } else {
                    "OFF".into()
                },
                self.state.settings.preview_while_browsing,
                HitAction::TogglePreviewWhileBrowsing,
            ),
            (
                "Free Mode (Sandbox)",
                "Unlock and equip store items and outfits without deducting studio balance.",
                if self.state.settings.free_mode {
                    "ON".into()
                } else {
                    "OFF".into()
                },
                self.state.settings.free_mode,
                HitAction::ToggleFreeMode,
            ),
            (
                "Menu Toggle Key",
                "Press to rebind the key that opens and closes bodySOR (default F3).",
                if self.rebinding_open_key {
                    "Press any key...".into()
                } else {
                    vk_label(self.state.settings.open_key)
                },
                self.rebinding_open_key,
                HitAction::StartRebindOpenKey,
            ),
            (
                "Save & Backups",
                "Appearance, wardrobe, and sliders auto-save with rolling backups on every change.",
                "Save Now".into(),
                false,
                HitAction::ManualSave,
            ),
            (
                "Import from viseSOR",
                "Import saved Jason & Lucia body shape sliders from viseSOR and apply them live.",
                "Import Now".into(),
                false,
                HitAction::RunViseSorMigration,
            ),
            (
                "Diagnostic Report (Ctrl+Shift+F9)",
                "Save a sanitized log of dressing, slider, and camera steps to your reports folder.",
                "Save Report".into(),
                false,
                HitAction::SaveDebugReport,
            ),
        ];

        for (title, desc, btn_lbl, primary, act) in rows {
            fill_rect(cv, x, ry, w, row_h, BG_SURFACE);
            stroke_rect(cv, x, ry, w, row_h, BORDER);
            let bw = sc(126.0, s);
            let bh = sc(30.0, s);
            let bx = x + w - pad - bw;
            let by = ry + (row_h - bh) / 2;
            let max_tw = (bx - x - sc(24.0, s)).max(sc(100.0, s));
            draw_text_clipped(
                cv,
                &fonts.heading,
                x + pad,
                ry + sc(10.0, s),
                max_tw,
                title,
                TEXT_PRI,
            );
            draw_text_clipped(
                cv,
                &fonts.small,
                x + pad,
                ry + sc(32.0, s),
                max_tw,
                desc,
                TEXT_SEC,
            );
            draw_button(
                cv,
                &mut self.hits,
                &fonts.small,
                bx,
                by,
                bw,
                bh,
                &btn_lbl,
                primary,
                mx >= bx && mx < bx + bw && my >= by && my < by + bh,
                act,
            );
            ry += row_h + gap;
        }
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
        fill_rect(cv, x, y, w, hdr_h, BG_SURFACE);
        stroke_rect(
            cv,
            x,
            y,
            w,
            hdr_h,
            if self.state.admin.unlocked {
                BORDER_RED
            } else {
                BORDER
            },
        );

        let unlocked = self.state.admin.unlocked;
        let has_pin = self.state.admin.pin.is_some();
        let status_txt = if unlocked {
            if has_pin {
                "Management Unlocked (PIN Protected)"
            } else {
                "Management Unlocked (Local Toggle)"
            }
        } else if has_pin {
            "Management Locked — Enter your PIN to unlock"
        } else {
            "Management Locked — Click Unlock to manage catalog, player & limits"
        };
        draw_text_clipped(
            cv,
            &fonts.heading,
            x + pad,
            y + sc(16.0, s),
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
            if unlocked { "Lock Panel" } else { "Unlock" },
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
                info_y + sc(16.0, s),
                "Local single-player management panel for bodySOR.",
                TEXT_SEC,
            );
            cv.text(&fonts.small, x + pad, info_y + sc(44.0, s), "Edit item prices & visibility, grant or revoke items, configure slider limits, and review the audit log.", TEXT_MUTED);
            return;
        }

        // Subtabs: Items | Player | Limits | Audit Log
        let tab_y = y + hdr_h + sc(8.0, s);
        let tab_h = sc(28.0, s);
        let mut bx = x;
        for (st, lbl, bw) in [
            (AdminSubTab::Items, "Catalog Items", sc(116.0, s)),
            (AdminSubTab::Player, "Player & Outfits", sc(124.0, s)),
            (AdminSubTab::Limits, "Slider Limits", sc(108.0, s)),
            (AdminSubTab::AuditLog, "Audit Log", sc(96.0, s)),
        ] {
            draw_button(
                cv,
                &mut self.hits,
                &fonts.small,
                bx,
                tab_y,
                bw,
                tab_h,
                lbl,
                self.admin_subtab == st,
                mx >= bx && mx < bx + bw && my >= tab_y && my < tab_y + tab_h,
                HitAction::SelectAdminSubTab(st),
            );
            bx += bw + sc(5.0, s);
        }

        let body_y = tab_y + tab_h + sc(8.0, s);
        let body_h = (y + h - body_y).max(sc(80.0, s));
        fill_rect(cv, x, body_y, w, body_h, BG_SURFACE);
        stroke_rect(cv, x, body_y, w, body_h, BORDER);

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
                let scroll = self.admin_scroll.clamp(all_items.len(), visible);
                let items: Vec<_> = all_items
                    .into_iter()
                    .skip(scroll)
                    .take(visible)
                    .cloned()
                    .collect();
                for (i, it) in items.iter().enumerate() {
                    self.begin_list_row(scroll + i);
                    let ry = body_y + (i as i32) * row_h;
                    let bh = sc(26.0, s);
                    let by = ry + sc(10.0, s);
                    let mut rx = x + w - pad;
                    let pw = sc(64.0, s);
                    rx -= pw;
                    draw_button(
                        cv,
                        &mut self.hits,
                        &fonts.small,
                        rx,
                        by,
                        pw,
                        bh,
                        "Price",
                        false,
                        mx >= rx && mx < rx + pw && my >= by && my < by + bh,
                        HitAction::AdminEditItemPricePrompt(it.id),
                    );
                    rx -= sc(76.0, s) + sc(4.0, s);
                    draw_button(
                        cv,
                        &mut self.hits,
                        &fonts.small,
                        rx,
                        by,
                        sc(76.0, s),
                        bh,
                        if it.featured { "Featured" } else { "Feature" },
                        it.featured,
                        mx >= rx && mx < rx + sc(76.0, s) && my >= by && my < by + bh,
                        HitAction::AdminToggleItemFeatured(it.id),
                    );
                    rx -= sc(76.0, s) + sc(4.0, s);
                    draw_button(
                        cv,
                        &mut self.hits,
                        &fonts.small,
                        rx,
                        by,
                        sc(76.0, s),
                        bh,
                        if it.enabled { "Enabled" } else { "Disabled" },
                        it.enabled,
                        mx >= rx && mx < rx + sc(76.0, s) && my >= by && my < by + bh,
                        HitAction::AdminToggleItemEnabled(it.id),
                    );
                    let max_tw = (rx - x - sc(20.0, s)).max(sc(80.0, s));
                    draw_text_clipped(
                        cv,
                        &fonts.body,
                        x + pad,
                        ry + sc(6.0, s),
                        max_tw,
                        &it.display_name(),
                        TEXT_PRI,
                    );
                    draw_text_clipped(
                        cv,
                        &fonts.small,
                        x + pad,
                        ry + sc(26.0, s),
                        max_tw,
                        &format!("Price: ${}", it.base_price),
                        TEXT_MUTED,
                    );
                }
                draw_scrollbar(
                    cv,
                    x,
                    body_y,
                    w,
                    body_h,
                    self.last_list_total,
                    visible,
                    scroll,
                    s,
                );
            }
            AdminSubTab::Player => {
                let mut ry = body_y + sc(10.0, s);
                let bh = sc(28.0, s);
                // Reset active character button
                cv.text(
                    &fonts.heading,
                    x + pad,
                    ry + sc(4.0, s),
                    &format!(
                        "Active Character: {}",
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
                    "Reset Character",
                    true,
                    mx >= rst_x && mx < rst_x + rst_w && my >= ry && my < ry + bh,
                    HitAction::AdminResetCharacter,
                );
                ry += bh + sc(12.0, s);
                cv.text(
                    &fonts.small,
                    x + pad,
                    ry,
                    "GRANT PRE-MADE OUTFITS",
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
                let scroll = self.admin_scroll.clamp(all_outfits.len(), visible);
                for (slot, o) in all_outfits
                    .iter()
                    .skip(scroll)
                    .take(visible)
                    .cloned()
                    .enumerate()
                {
                    self.begin_list_row(scroll + slot);
                    let owned = self.state.owned_outfits.contains(&o.id);
                    draw_text_clipped(
                        cv,
                        &fonts.body,
                        x + pad,
                        ry + sc(8.0, s),
                        w - sc(130.0, s),
                        &o.name,
                        TEXT_PRI,
                    );
                    let gw = sc(88.0, s);
                    let gx = x + w - pad - gw;
                    draw_button(
                        cv,
                        &mut self.hits,
                        &fonts.small,
                        gx,
                        ry + sc(4.0, s),
                        gw,
                        bh,
                        if owned { "Owned" } else { "Grant" },
                        !owned,
                        mx >= gx && mx < gx + gw && my >= ry && my < ry + row_h,
                        HitAction::AdminGrantOutfit(o.id),
                    );
                    ry += row_h;
                }
                draw_scrollbar(
                    cv,
                    x,
                    body_y,
                    w,
                    body_h,
                    self.last_list_total,
                    visible,
                    scroll,
                    s,
                );
            }
            AdminSubTab::Limits => {
                let lim = self.state.admin.slider_limits.clone();
                let rows = [
                    ("Body Min %", lim.body_min_pct, 0u8),
                    ("Body Max %", lim.body_max_pct, 1u8),
                    ("Height Max %", lim.height_max_pct, 2u8),
                    ("Face Min %", lim.face_min_pct, 3u8),
                    ("Face Max %", lim.face_max_pct, 4u8),
                ];
                let row_h = sc(44.0, s);
                let mut ry = body_y + sc(8.0, s);
                for (lbl, val, field) in rows {
                    cv.text(&fonts.body, x + pad, ry + sc(12.0, s), lbl, TEXT_PRI);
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
                    cv.text(
                        &fonts.heading,
                        val_x + sc(8.0, s),
                        ry + sc(12.0, s),
                        &format!("{:.0}%", val),
                        RED_BRIGHT,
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
                    let scroll = self.admin_scroll.clamp(logs.len(), visible);
                    let mut ry = body_y + sc(8.0, s);
                    for (slot, entry) in logs.iter().rev().skip(scroll).take(visible).enumerate() {
                        self.begin_list_row(scroll + slot);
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
                            ry + sc(4.0, s),
                            w - pad * 2,
                            &line,
                            TEXT_SEC,
                        );
                        ry += row_h;
                    }
                    draw_scrollbar(cv, x, body_y, w, body_h, logs.len(), visible, scroll, s);
                }
            }
        }
    }
}
