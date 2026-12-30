//! Catalog, Overview, Wardrobe, Store, Hairstyles, Makeup, Accessories, and Outfits pages.

use bodysor_core::catalog::{CatalogItem, SectionKind};
use bodysor_core::economy::outfit_effective_price;
use bodysor_core::state::CharacterId;
use bodysor_core::ui::{MainTab, SortMode, StoreFilter};

use crate::paint::Canvas;

use super::BodySorStudio;
use super::theme::*;

impl BodySorStudio {
    /// Returns the catalog category indices reachable from the current tab.
    pub fn categories_for_tab(&self) -> Vec<usize> {
        let g = self.state.active_character.gender();
        let section_filter: Option<SectionKind> = match self.tab {
            MainTab::Wardrobe | MainTab::Store => None,
            MainTab::Hairstyles => Some(SectionKind::Hairstyles),
            MainTab::Makeup => Some(SectionKind::Makeup),
            MainTab::Accessories => Some(SectionKind::Accessories),
            MainTab::FaceDetails => Some(SectionKind::FaceDetails),
            _ => return Vec::new(),
        };
        let mut out = Vec::new();
        for (idx, cat) in self.catalog.categories.iter().enumerate() {
            if let Some(sec) = section_filter {
                if cat.section != sec {
                    continue;
                }
            } else if cat.section != SectionKind::Clothing
                && cat.section != SectionKind::Accessories
            {
                continue;
            }
            let has_any = self
                .catalog
                .items
                .iter()
                .any(|it| it.cat == cat.index && it.enabled && it.gender.matches(g));
            if has_any {
                out.push(idx);
            }
        }
        out
    }

    /// Returns filtered & sorted item IDs for the current catalog tab (cached).
    pub fn filtered_items_cached(&mut self) -> Vec<u32> {
        let key = (
            self.tab,
            self.category_idx,
            self.search_query.clone(),
            self.filter,
            self.sort,
            self.state.active_character.clone(),
            self.state.owned_items.len(),
            self.catalog.items.len(),
        );
        if let Some((ref ck, ref cached)) = self.filtered_cache {
            if *ck == key {
                return cached.clone();
            }
        }
        let computed = self.filtered_items();
        self.filtered_cache = Some((key, computed.clone()));
        computed
    }

    /// Computes filtered & sorted item IDs for the current catalog tab.
    pub fn filtered_items(&self) -> Vec<u32> {
        let g = self.state.active_character.gender();
        let cats = self.categories_for_tab();
        let selected_cat_index = if self.category_idx == 0 {
            None
        } else {
            cats.get(self.category_idx - 1)
                .and_then(|&ci| self.catalog.categories.get(ci))
                .map(|c| c.index)
        };

        let owned_only = self.tab == MainTab::Wardrobe;
        let q = self.search_query.trim().to_ascii_lowercase();

        let allowed_cats: Option<Vec<u16>> = if selected_cat_index.is_some() {
            None
        } else {
            Some(
                cats.iter()
                    .filter_map(|&ci| self.catalog.categories.get(ci).map(|c| c.index))
                    .collect(),
            )
        };

        let mut list: Vec<&CatalogItem> = self
            .catalog
            .items
            .iter()
            .filter(|it| {
                if !it.enabled || !it.gender.matches(g) {
                    return false;
                }
                if let Some(cidx) = selected_cat_index {
                    if it.cat != cidx {
                        return false;
                    }
                } else if let Some(ref allowed) = allowed_cats {
                    if !allowed.contains(&it.cat) {
                        return false;
                    }
                }
                let owned = self.state.owned_items.contains(&it.id);
                if owned_only && !owned {
                    return false;
                }
                if self.tab == MainTab::Store {
                    match self.filter {
                        StoreFilter::All => {}
                        StoreFilter::Featured => {
                            if !it.featured {
                                return false;
                            }
                        }
                        StoreFilter::NewArrivals => {
                            if !it.new_arrival {
                                return false;
                            }
                        }
                        StoreFilter::Popular => {
                            if !it.popular {
                                return false;
                            }
                        }
                        StoreFilter::Unowned => {
                            if owned {
                                return false;
                            }
                        }
                    }
                }
                if !q.is_empty() {
                    let hay = format!("{} {} {}", it.name, it.variant, it.description)
                        .to_ascii_lowercase();
                    if !hay.contains(&q) {
                        return false;
                    }
                }
                true
            })
            .collect();

        match self.sort {
            SortMode::Alphabetical => list.sort_by(|a, b| a.name.cmp(&b.name)),
            SortMode::Category => list.sort_by(|a, b| a.cat.cmp(&b.cat).then(a.name.cmp(&b.name))),
            SortMode::PriceAsc => {
                list.sort_by(|a, b| a.base_price.cmp(&b.base_price).then(a.name.cmp(&b.name)))
            }
            SortMode::Recent => {
                list.sort_by(|a, b| {
                    let pa = self.state.acquired_order.iter().position(|&x| x == a.id);
                    let pb = self.state.acquired_order.iter().position(|&x| x == b.id);
                    pb.cmp(&pa).then(a.name.cmp(&b.name))
                });
            }
        }
        list.into_iter().map(|i| i.id).collect()
    }

    pub fn paint_overview(
        &mut self,
        cv: &mut Canvas,
        x: i32,
        y: i32,
        w: i32,
        h: i32,
        fonts: &StudioFonts,
    ) {
        let s = fonts.scale;
        let pad = sc(14.0, s);
        let gap = sc(10.0, s);
        let mx = self.last_mouse.0;
        let my = self.last_mouse.1;

        let card_h = sc(96.0, s);
        fill_rect(cv, x, y, w, card_h, BG_SURFACE);
        stroke_rect(cv, x, y, w, card_h, BORDER);
        let who = self.state.active_character.display_name().to_string();
        let prof = self.state.active_profile();
        let worn_count = prof.all_worn_items().len();
        let owned_count = self.state.owned_items.len();
        let outfit_count = prof.custom_outfits.len();
        let slider_count =
            prof.body_sliders.len() + prof.face_sliders.len() + prof.fit_sliders.len();

        cv.text(
            &fonts.heading,
            x + pad,
            y + sc(12.0, s),
            &format!("{who} - Appearance Studio"),
            TEXT_PRI,
        );
        let stats = format!(
            "Wardrobe: {owned_count} owned   |   Equipped: {worn_count}   |   Custom Outfits: {outfit_count}   |   Active Morphs: {slider_count}"
        );
        draw_text_clipped(
            cv,
            &fonts.small,
            x + pad,
            y + sc(38.0, s),
            w - pad * 2,
            &stats,
            TEXT_SEC,
        );

        let btn_y = y + sc(58.0, s);
        let btn_h = sc(28.0, s);
        let mut bx = x + pad;
        let sw_w = sc(84.0, s);
        let is_j = self.state.active_character == CharacterId::Jason;
        draw_button(
            cv,
            &mut self.hits,
            &fonts.small,
            bx,
            btn_y,
            sw_w,
            btn_h,
            "Jason",
            is_j,
            mx >= bx && mx < bx + sw_w && my >= btn_y && my < btn_y + btn_h,
            HitAction::SwitchCharacter(CharacterId::Jason),
        );
        bx += sw_w + sc(6.0, s);
        let is_l = self.state.active_character == CharacterId::Lucia;
        draw_button(
            cv,
            &mut self.hits,
            &fonts.small,
            bx,
            btn_y,
            sw_w,
            btn_h,
            "Lucia",
            is_l,
            mx >= bx && mx < bx + sw_w && my >= btn_y && my < btn_y + btn_h,
            HitAction::SwitchCharacter(CharacterId::Lucia),
        );
        bx += sw_w + sc(10.0, s);
        let tog_w = sc(126.0, s);
        let tog_lbl = if self.outfit_stripped {
            "Restore Outfit"
        } else {
            "Toggle Outfit"
        };
        draw_button(
            cv,
            &mut self.hits,
            &fonts.small,
            bx,
            btn_y,
            tog_w,
            btn_h,
            tog_lbl,
            false,
            mx >= bx && mx < bx + tog_w && my >= btn_y && my < btn_y + btn_h,
            HitAction::ToggleOutfitStripped,
        );
        bx += tog_w + sc(6.0, s);
        let sv_w = sc(104.0, s);
        draw_button(
            cv,
            &mut self.hits,
            &fonts.small,
            bx,
            btn_y,
            sv_w,
            btn_h,
            "Save Look",
            false,
            mx >= bx && mx < bx + sv_w && my >= btn_y && my < btn_y + btn_h,
            HitAction::SaveCharPrompt,
        );

        let mut cy = y + card_h + gap;
        cv.text(&fonts.small, x, cy, "QUICK ACCESS", TEXT_MUTED);
        cy += sc(20.0, s);

        let quick_tabs = [
            (
                MainTab::Wardrobe,
                "Personal Wardrobe",
                "Browse and equip owned items",
            ),
            (
                MainTab::Store,
                "Clothing Store",
                "6,300+ items with live preview",
            ),
            (
                MainTab::Outfits,
                "Outfits",
                "Pre-made sets & custom presets",
            ),
            (
                MainTab::Body,
                "Body & Fit",
                "36 body morphs, height & clothes fit",
            ),
            (
                MainTab::Hairstyles,
                "Hairstyles",
                "Cuts, styles & hair colors",
            ),
            (
                MainTab::FaceDetails,
                "Face & Details",
                "30 face morphs, facial hair & tattoos",
            ),
        ];
        let tile_w = (w - gap) / 2;
        let tile_h = sc(62.0, s);
        for (i, (tab, title, sub)) in quick_tabs.iter().enumerate() {
            let col = (i % 2) as i32;
            let row = (i / 2) as i32;
            let tx = x + col * (tile_w + gap);
            let ty = cy + row * (tile_h + gap);
            let hov = mx >= tx && mx < tx + tile_w && my >= ty && my < ty + tile_h;
            fill_rect(
                cv,
                tx,
                ty,
                tile_w,
                tile_h,
                if hov { BG_HOVER } else { BG_SURFACE },
            );
            stroke_rect(
                cv,
                tx,
                ty,
                tile_w,
                tile_h,
                if hov { BORDER_RED } else { BORDER },
            );
            draw_tab_icon(
                cv,
                *tab,
                tx + pad,
                ty + sc(14.0, s),
                sc(16.0, s),
                RED_BRIGHT,
            );
            cv.text(
                &fonts.heading,
                tx + pad + sc(26.0, s),
                ty + sc(12.0, s),
                title,
                TEXT_PRI,
            );
            draw_text_clipped(
                cv,
                &fonts.small,
                tx + pad + sc(26.0, s),
                ty + sc(35.0, s),
                tile_w - pad * 2 - sc(26.0, s),
                sub,
                TEXT_SEC,
            );
            self.hits.push(HitBox {
                x0: tx,
                y0: ty,
                x1: tx + tile_w,
                y1: ty + tile_h,
                action: HitAction::SelectTab(*tab),
            });
        }

        let eq_y = cy + 3 * (tile_h + gap) + sc(6.0, s);
        let eq_h = (y + h - eq_y).max(0);
        if eq_h > sc(60.0, s) {
            fill_rect(cv, x, eq_y, w, eq_h, BG_SURFACE);
            stroke_rect(cv, x, eq_y, w, eq_h, BORDER);
            cv.text(
                &fonts.small,
                x + pad,
                eq_y + sc(10.0, s),
                "CURRENTLY EQUIPPED",
                TEXT_MUTED,
            );
            let worn = self.state.active_profile().all_worn_items();
            let row_h = sc(28.0, s);
            let mut ry = eq_y + sc(32.0, s);
            if worn.is_empty() {
                cv.text(
                    &fonts.body,
                    x + pad,
                    ry,
                    "No custom items equipped yet. Browse Wardrobe or Store to style your look.",
                    TEXT_SEC,
                );
            } else {
                for id in worn
                    .into_iter()
                    .take(((eq_h - sc(38.0, s)) / row_h).max(1) as usize)
                {
                    let name = self
                        .catalog
                        .get(id)
                        .map_or_else(|| "Equipped Item".to_string(), |i| i.display_name());
                    draw_text_clipped(
                        cv,
                        &fonts.body,
                        x + pad,
                        ry + sc(4.0, s),
                        w - sc(110.0, s),
                        &name,
                        TEXT_PRI,
                    );
                    let rm_w = sc(74.0, s);
                    let rm_x = x + w - pad - rm_w;
                    let hov = mx >= rm_x && mx < rm_x + rm_w && my >= ry && my < ry + row_h - 3;
                    draw_button(
                        cv,
                        &mut self.hits,
                        &fonts.small,
                        rm_x,
                        ry,
                        rm_w,
                        row_h - 3,
                        "Remove",
                        false,
                        hov,
                        HitAction::RemoveItemAction(id),
                    );
                    ry += row_h;
                }
            }
        }
    }

    pub fn paint_catalog_page(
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
        let pad = sc(10.0, s);

        if self.tab == MainTab::Makeup && self.state.active_character == CharacterId::Jason {
            let box_h = sc(116.0, s);
            fill_rect(cv, x, y, w, box_h, BG_SURFACE);
            stroke_rect(cv, x, y, w, box_h, BORDER);
            cv.text(
                &fonts.heading,
                x + sc(16.0, s),
                y + sc(18.0, s),
                "Makeup is available for Lucia",
                TEXT_PRI,
            );
            cv.text(&fonts.body, x + sc(16.0, s), y + sc(46.0, s), "Makeup items belong to Lucia's character catalog. Switch to Lucia to browse and apply makeup.", TEXT_SEC);
            let bw = sc(150.0, s);
            let bh = sc(30.0, s);
            let bx = x + sc(16.0, s);
            let by = y + sc(74.0, s);
            draw_button(
                cv,
                &mut self.hits,
                &fonts.small,
                bx,
                by,
                bw,
                bh,
                "Switch to Lucia",
                true,
                mx >= bx && mx < bx + bw && my >= by && my < by + bh,
                HitAction::SwitchCharacter(CharacterId::Lucia),
            );
            return;
        }

        let bar_h = sc(32.0, s);
        let sort_w = sc(96.0, s);
        let filt_w = if self.tab == MainTab::Store {
            sc(108.0, s)
        } else {
            0
        };
        let search_w = w - sort_w - filt_w - sc(12.0, s) - if filt_w > 0 { sc(6.0, s) } else { 0 };

        let search_active = self.modal == ModalKind::None && self.search_focused;
        fill_rect(cv, x, y, search_w, bar_h, BG_SURFACE);
        stroke_rect(
            cv,
            x,
            y,
            search_w,
            bar_h,
            if search_active { BORDER_RED } else { BORDER },
        );
        let search_disp = if self.search_query.is_empty() {
            if search_active {
                "Type to search..."
            } else {
                "Search items..."
            }
        } else {
            &self.search_query
        };
        let search_col = if self.search_query.is_empty() {
            TEXT_MUTED
        } else {
            TEXT_PRI
        };
        draw_text_clipped(
            cv,
            &fonts.body,
            x + pad,
            baseline_center(y, bar_h, &fonts.body),
            search_w - sc(38.0, s),
            search_disp,
            search_col,
        );
        self.hits.push(HitBox {
            x0: x,
            y0: y,
            x1: x + search_w - sc(26.0, s),
            y1: y + bar_h,
            action: HitAction::FocusSearch,
        });
        if !self.search_query.is_empty() {
            let cx = x + search_w - sc(26.0, s);
            draw_button(
                cv,
                &mut self.hits,
                &fonts.small,
                cx,
                y + 3,
                sc(22.0, s),
                bar_h - 6,
                "X",
                false,
                mx >= cx && mx < cx + sc(22.0, s) && my >= y && my < y + bar_h,
                HitAction::ClearSearch,
            );
        }

        let mut rx = x + search_w + sc(6.0, s);
        if filt_w > 0 {
            let fl = self.filter.label();
            draw_button(
                cv,
                &mut self.hits,
                &fonts.small,
                rx,
                y,
                filt_w,
                bar_h,
                fl,
                false,
                mx >= rx && mx < rx + filt_w && my >= y && my < y + bar_h,
                HitAction::CycleFilter,
            );
            rx += filt_w + sc(6.0, s);
        }
        let sl = format!("Sort: {}", self.sort.label());
        draw_button(
            cv,
            &mut self.hits,
            &fonts.small,
            rx,
            y,
            sort_w,
            bar_h,
            &sl,
            false,
            mx >= rx && mx < rx + sort_w && my >= y && my < y + bar_h,
            HitAction::CycleSort,
        );

        // Subcategory chips (wrapped up to 3 clean rows so every subcategory is reachable)
        let cats = self.categories_for_tab();
        let gender = self.state.active_character.gender();
        let chip_h = sc(24.0, s);
        let mut cx = x;
        let mut cy = y + bar_h + sc(8.0, s);
        let mut chip_rows = 1;
        let total_chips = cats.len() + 1;
        for ci in 0..total_chips {
            let lbl = if ci == 0 {
                "All".to_string()
            } else {
                self.catalog.categories[cats[ci - 1]]
                    .label_for(gender)
                    .to_string()
            };
            let cw = (fonts.small.measure(&lbl) as i32 + sc(16.0, s)).min(sc(140.0, s));
            if cx + cw > x + w && cx > x {
                cx = x;
                cy += chip_h + sc(5.0, s);
                chip_rows += 1;
                if chip_rows > 5 {
                    break;
                }
            }
            let active = self.category_idx == ci;
            let hov = mx >= cx && mx < cx + cw && my >= cy && my < cy + chip_h;
            let bg = if active {
                RED
            } else if hov {
                BG_HOVER
            } else {
                BG_ELEVATED
            };
            fill_rect(cv, cx, cy, cw, chip_h, bg);
            stroke_rect(
                cv,
                cx,
                cy,
                cw,
                chip_h,
                if active { RED_BRIGHT } else { BORDER },
            );
            draw_text_clipped(
                cv,
                &fonts.small,
                cx + sc(8.0, s),
                baseline_center(cy, chip_h, &fonts.small),
                cw - sc(12.0, s),
                &lbl,
                TEXT_PRI,
            );
            self.hits.push(HitBox {
                x0: cx,
                y0: cy,
                x1: cx + cw,
                y1: cy + chip_h,
                action: HitAction::SelectCategory(ci),
            });
            cx += cw + sc(5.0, s);
        }

        let list_y = cy + chip_h + sc(8.0, s);
        let list_h = (y + h - list_y).max(sc(60.0, s));
        fill_rect(cv, x, list_y, w, list_h, BG_SURFACE);
        stroke_rect(cv, x, list_y, w, list_h, BORDER);

        let items = self.filtered_items_cached();
        if items.is_empty() {
            let msg = if self.tab == MainTab::Wardrobe {
                "No owned items match this filter. Visit Clothing Store to unlock items."
            } else {
                "No items match your search or filter."
            };
            cv.text(
                &fonts.body,
                x + sc(16.0, s),
                list_y + sc(20.0, s),
                msg,
                TEXT_SEC,
            );
            return;
        }

        let row_h = sc(52.0, s);
        let visible = (list_h / row_h).max(1) as usize;
        self.last_list_total = items.len();
        self.last_list_visible = visible;
        if self.item_cursor >= items.len() {
            self.item_cursor = items.len().saturating_sub(1);
        }
        // Decoupled scroll: clamp only to list end so wheel scroll never snaps back to cursor.
        let scroll = self.item_scroll.clamp(items.len(), visible);

        for slot in 0..visible {
            let idx = scroll + slot;
            if idx >= items.len() {
                break;
            }
            let id = items[idx];
            if self.catalog.get(id).is_none() {
                continue;
            }
            self.begin_list_row(idx);
            let Some(item) = self.catalog.get(id) else {
                continue;
            };
            let ry = list_y + (slot as i32) * row_h;
            let selected = idx == self.item_cursor;
            let hov = mx >= x && mx < x + w && my >= ry && my < ry + row_h;

            let bg = if selected {
                BG_SELECTED
            } else if hov {
                BG_HOVER
            } else if slot % 2 == 1 {
                [17, 19, 26, 235]
            } else {
                BG_SURFACE
            };
            fill_rect(cv, x + 1, ry + 1, w - 2, row_h - 2, bg);
            if selected {
                fill_rect(cv, x + 1, ry + 1, sc(3.0, s), row_h - 2, RED_BRIGHT);
            } else if hov {
                fill_rect(cv, x + 1, ry + 1, sc(2.0, s), row_h - 2, RED_DIM);
            }

            let owned = self.state.owned_items.contains(&id);
            let equipped = self.state.active_profile().is_equipped(id);
            let previewing = self.preview.is_previewing_item(id);

            let title = item.display_name();
            let cat_name = self
                .catalog
                .categories
                .iter()
                .find(|c| c.index == item.cat)
                .map_or("", |c| c.label_for(gender));
            let sub = if item.description.is_empty() {
                cat_name.to_string()
            } else {
                format!("{cat_name}  -  {}", item.description)
            };

            let act_w = sc(96.0, s);
            let act_x = x + w - pad - act_w;
            let text_max_w = (act_x - x - sc(24.0, s)).max(sc(80.0, s));

            draw_text_clipped(
                cv,
                &fonts.body,
                x + sc(14.0, s),
                ry + sc(21.0, s),
                text_max_w,
                &title,
                TEXT_PRI,
            );
            draw_text_clipped(
                cv,
                &fonts.small,
                x + sc(14.0, s),
                ry + sc(40.0, s),
                text_max_w,
                &sub,
                TEXT_MUTED,
            );

            let mut pill_right = act_x - sc(8.0, s);
            if previewing {
                let pw = fonts.small.measure("PREVIEW") as i32 + sc(16.0, s);
                draw_badge(
                    cv,
                    &fonts.small,
                    pill_right - pw,
                    ry + sc(15.0, s),
                    sc(22.0, s),
                    "PREVIEW",
                    AMBER_BG,
                    AMBER,
                    s,
                );
                pill_right -= pw + sc(6.0, s);
            }
            if equipped {
                let pw = fonts.small.measure("EQUIPPED") as i32 + sc(16.0, s);
                draw_badge(
                    cv,
                    &fonts.small,
                    pill_right - pw,
                    ry + sc(15.0, s),
                    sc(22.0, s),
                    "EQUIPPED",
                    GREEN_BG,
                    GREEN,
                    s,
                );
            } else if owned && self.tab == MainTab::Store {
                let pw = fonts.small.measure("OWNED") as i32 + sc(16.0, s);
                draw_badge(
                    cv,
                    &fonts.small,
                    pill_right - pw,
                    ry + sc(15.0, s),
                    sc(22.0, s),
                    "OWNED",
                    SLATE_BG,
                    SLATE_TXT,
                    s,
                );
            }

            let btn_lbl = if equipped {
                "Unequip".to_string()
            } else if owned || self.state.settings.free_mode {
                if previewing {
                    "Wear Now".to_string()
                } else {
                    "Equip".to_string()
                }
            } else {
                format!("Buy ${}", item.base_price)
            };
            let btn_y = ry + sc(11.0, s);
            let btn_h = sc(30.0, s);
            let btn_hov = mx >= act_x && mx < act_x + act_w && my >= btn_y && my < btn_y + btn_h;
            let action = if equipped {
                HitAction::RemoveItemAction(id)
            } else {
                HitAction::PrimaryItemAction(id)
            };
            draw_button(
                cv,
                &mut self.hits,
                &fonts.small,
                act_x,
                btn_y,
                act_w,
                btn_h,
                &btn_lbl,
                !equipped && !owned,
                btn_hov,
                action,
            );

            self.hits.push(HitBox {
                x0: x + 1,
                y0: ry + 1,
                x1: act_x - 4,
                y1: ry + row_h - 1,
                action: HitAction::SelectItemRow(idx),
            });
        }
        self.end_list_rows();

        if items.len() > visible {
            let sb_x = x + w - sc(5.0, s);
            let thumb_h = ((list_h * visible as i32) / items.len() as i32).max(sc(20.0, s));
            let max_scroll = items.len().saturating_sub(visible).max(1);
            let thumb_y = list_y + ((list_h - thumb_h) * scroll as i32) / max_scroll as i32;
            fill_rect(cv, sb_x, thumb_y, sc(3.0, s), thumb_h, RED_DIM);
        }
    }

    pub fn paint_outfits(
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

        let mut bx = x;
        let t1_w = sc(136.0, s);
        draw_button(
            cv,
            &mut self.hits,
            &fonts.small,
            bx,
            y,
            t1_w,
            top_h,
            "Pre-Made Outfits",
            self.outfits_subtab == OutfitsSubTab::PreMade,
            mx >= bx && mx < bx + t1_w && my >= y && my < y + top_h,
            HitAction::SelectOutfitsSubTab(OutfitsSubTab::PreMade),
        );
        bx += t1_w + sc(6.0, s);
        let t2_w = sc(126.0, s);
        draw_button(
            cv,
            &mut self.hits,
            &fonts.small,
            bx,
            y,
            t2_w,
            top_h,
            "Custom Outfits",
            self.outfits_subtab == OutfitsSubTab::Custom,
            mx >= bx && mx < bx + t2_w && my >= y && my < y + top_h,
            HitAction::SelectOutfitsSubTab(OutfitsSubTab::Custom),
        );

        let tog_w = sc(112.0, s);
        let save_w = sc(112.0, s);
        let save_x = x + w - save_w;
        let tog_x = save_x - tog_w - sc(6.0, s);
        let tog_lbl = if self.outfit_stripped {
            "Restore Outfit"
        } else {
            "Toggle Outfit"
        };
        draw_button(
            cv,
            &mut self.hits,
            &fonts.small,
            tog_x,
            y,
            tog_w,
            top_h,
            tog_lbl,
            false,
            mx >= tog_x && mx < tog_x + tog_w && my >= y && my < y + top_h,
            HitAction::ToggleOutfitStripped,
        );
        draw_button(
            cv,
            &mut self.hits,
            &fonts.small,
            save_x,
            y,
            save_w,
            top_h,
            "+ Save Outfit",
            true,
            mx >= save_x && mx < save_x + save_w && my >= y && my < y + top_h,
            HitAction::CreateCustomOutfitPrompt,
        );

        let list_y = y + top_h + sc(10.0, s);
        let list_h = (y + h - list_y).max(sc(80.0, s));
        fill_rect(cv, x, list_y, w, list_h, BG_SURFACE);
        stroke_rect(cv, x, list_y, w, list_h, BORDER);

        match self.outfits_subtab {
            OutfitsSubTab::PreMade => {
                let g = self.state.active_character.gender();
                let outfits: Vec<_> = self
                    .catalog
                    .premade_outfits
                    .iter()
                    .filter(|o| o.enabled && o.gender.matches(g))
                    .cloned()
                    .collect();
                let row_h = sc(64.0, s);
                let visible = (list_h / row_h).max(1) as usize;
                self.last_list_total = outfits.len();
                self.last_list_visible = visible;
                let scroll = self.outfit_scroll.clamp(outfits.len(), visible);
                for (slot, o) in outfits.iter().skip(scroll).take(visible).enumerate() {
                    let i = scroll + slot;
                    let ry = list_y + (slot as i32) * row_h;
                    self.begin_list_row(i);
                    let sel = i == self.outfit_cursor;
                    let hov = mx >= x && mx < x + w && my >= ry && my < ry + row_h;
                    fill_rect(
                        cv,
                        x + 1,
                        ry + 1,
                        w - 2,
                        row_h - 2,
                        if sel {
                            BG_SELECTED
                        } else if hov {
                            BG_HOVER
                        } else {
                            BG_SURFACE
                        },
                    );
                    if sel {
                        fill_rect(cv, x + 1, ry + 1, sc(3.0, s), row_h - 2, RED_BRIGHT);
                    }

                    let owned = self.state.owned_outfits.contains(&o.id);
                    let eff_price = outfit_effective_price(&self.state, &self.catalog, &o.id);
                    let owned_pieces = o
                        .items
                        .iter()
                        .filter(|id| self.state.owned_items.contains(id))
                        .count();

                    let btn_w = sc(128.0, s);
                    let btn_x = x + w - pad - btn_w;
                    let max_tw = (btn_x - x - sc(24.0, s)).max(sc(80.0, s));
                    draw_text_clipped(
                        cv,
                        &fonts.heading,
                        x + sc(14.0, s),
                        ry + sc(10.0, s),
                        max_tw,
                        &o.name,
                        TEXT_PRI,
                    );
                    let sub = format!(
                        "{}  -  {}/{} pieces owned",
                        o.description,
                        owned_pieces,
                        o.items.len()
                    );
                    draw_text_clipped(
                        cv,
                        &fonts.small,
                        x + sc(14.0, s),
                        ry + sc(35.0, s),
                        max_tw,
                        &sub,
                        TEXT_SEC,
                    );

                    let lbl = if owned || eff_price == 0 {
                        "Equip Set".to_string()
                    } else if owned_pieces > 0 {
                        format!("Buy ${eff_price} (Prorated)")
                    } else {
                        format!("Buy ${eff_price}")
                    };
                    let by = ry + sc(16.0, s);
                    let bh = sc(30.0, s);
                    draw_button(
                        cv,
                        &mut self.hits,
                        &fonts.small,
                        btn_x,
                        by,
                        btn_w,
                        bh,
                        &lbl,
                        !owned && eff_price > 0,
                        mx >= btn_x && mx < btn_x + btn_w && my >= by && my < by + bh,
                        HitAction::PrimaryPremadeOutfit(o.id.clone()),
                    );
                    self.hits.push(HitBox {
                        x0: x + 1,
                        y0: ry + 1,
                        x1: btn_x - 4,
                        y1: ry + row_h - 1,
                        action: HitAction::SelectOutfitRow(i),
                    });
                }
                if outfits.len() > visible {
                    let sb_x = x + w - sc(5.0, s);
                    let thumb_h =
                        ((list_h * visible as i32) / outfits.len() as i32).max(sc(20.0, s));
                    let max_scroll = outfits.len().saturating_sub(visible).max(1);
                    let thumb_y = list_y + ((list_h - thumb_h) * scroll as i32) / max_scroll as i32;
                    fill_rect(cv, sb_x, thumb_y, sc(3.0, s), thumb_h, RED_DIM);
                }
            }
            OutfitsSubTab::Custom => {
                let outfits = self.state.active_profile().custom_outfits.clone();
                if outfits.is_empty() {
                    cv.text(&fonts.body, x + sc(16.0, s), list_y + sc(22.0, s), "No custom outfits saved yet. Equip items you like and click '+ Save Outfit'.", TEXT_SEC);
                    return;
                }
                let row_h = sc(62.0, s);
                let visible = (list_h / row_h).max(1) as usize;
                self.last_list_total = outfits.len();
                self.last_list_visible = visible;
                let scroll = self.outfit_scroll.clamp(outfits.len(), visible);
                for (slot, o) in outfits.iter().skip(scroll).take(visible).enumerate() {
                    let ry = list_y + (slot as i32) * row_h;
                    self.begin_list_row(scroll + slot);
                    let hov = mx >= x && mx < x + w && my >= ry && my < ry + row_h;
                    fill_rect(
                        cv,
                        x + 1,
                        ry + 1,
                        w - 2,
                        row_h - 2,
                        if hov { BG_HOVER } else { BG_SURFACE },
                    );

                    let bw = sc(54.0, s);
                    let bh = sc(28.0, s);
                    let by = ry + sc(17.0, s);
                    let gap = sc(4.0, s);
                    let mut rx = x + w - pad - bw;
                    draw_button(
                        cv,
                        &mut self.hits,
                        &fonts.small,
                        rx,
                        by,
                        bw,
                        bh,
                        "Del",
                        false,
                        mx >= rx && mx < rx + bw && my >= by && my < by + bh,
                        HitAction::DeleteCustomOutfit(o.id.clone()),
                    );
                    rx -= bw + gap;
                    draw_button(
                        cv,
                        &mut self.hits,
                        &fonts.small,
                        rx,
                        by,
                        bw,
                        bh,
                        "Dup",
                        false,
                        mx >= rx && mx < rx + bw && my >= by && my < by + bh,
                        HitAction::DuplicateCustomOutfit(o.id.clone()),
                    );
                    rx -= bw + gap;
                    draw_button(
                        cv,
                        &mut self.hits,
                        &fonts.small,
                        rx,
                        by,
                        bw,
                        bh,
                        "Ren",
                        false,
                        mx >= rx && mx < rx + bw && my >= by && my < by + bh,
                        HitAction::RenameCustomOutfitPrompt(o.id.clone()),
                    );
                    rx -= sc(62.0, s) + gap;
                    draw_button(
                        cv,
                        &mut self.hits,
                        &fonts.small,
                        rx,
                        by,
                        sc(62.0, s),
                        bh,
                        "Update",
                        false,
                        mx >= rx && mx < rx + sc(62.0, s) && my >= by && my < by + bh,
                        HitAction::UpdateCustomOutfit(o.id.clone()),
                    );
                    rx -= sc(62.0, s) + gap;
                    draw_button(
                        cv,
                        &mut self.hits,
                        &fonts.small,
                        rx,
                        by,
                        sc(62.0, s),
                        bh,
                        "Equip",
                        true,
                        mx >= rx && mx < rx + sc(62.0, s) && my >= by && my < by + bh,
                        HitAction::EquipCustomOutfit(o.id.clone()),
                    );

                    let max_tw = (rx - x - sc(22.0, s)).max(sc(60.0, s));
                    draw_text_clipped(
                        cv,
                        &fonts.heading,
                        x + sc(14.0, s),
                        ry + sc(10.0, s),
                        max_tw,
                        &o.name,
                        TEXT_PRI,
                    );
                    draw_text_clipped(
                        cv,
                        &fonts.small,
                        x + sc(14.0, s),
                        ry + sc(34.0, s),
                        max_tw,
                        &format!("{} items", o.items.len()),
                        TEXT_MUTED,
                    );
                }
                if outfits.len() > visible {
                    let sb_x = x + w - sc(5.0, s);
                    let thumb_h =
                        ((list_h * visible as i32) / outfits.len() as i32).max(sc(20.0, s));
                    let max_scroll = outfits.len().saturating_sub(visible).max(1);
                    let thumb_y = list_y + ((list_h - thumb_h) * scroll as i32) / max_scroll as i32;
                    fill_rect(cv, sb_x, thumb_y, sc(3.0, s), thumb_h, RED_DIM);
                }
            }
        }
    }
}
