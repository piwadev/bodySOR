//! Catalog, Overview, Wardrobe, Store, Hairstyles, Makeup, Accessories, and Outfits pages.

use bodysor_core::catalog::{CatalogItem, SectionKind};
use bodysor_core::economy::outfit_effective_price;
use bodysor_core::state::CharacterId;
use bodysor_core::ui::{MainTab, SortMode, StoreFilter};

use crate::paint::Canvas;

use super::BodySorStudio;
use super::scroll::{ListId, thumb_y};
use super::theme::*;


fn clean_name(name: &str) -> String {
    let mut n = name.trim().to_string();
    // Catalog names sometimes wrap a short word in quotes: "'J' Baseball Cap".
    n = n.replace('\'', "").replace('"', "");
    n.split_whitespace().collect::<Vec<_>>().join(" ")
}

fn item_detail(variant: &str, cat_name: &str, show_cat: bool) -> String {
    let v = variant.trim();
    let v = v.strip_suffix(" finish").unwrap_or(v).trim();
    if !v.is_empty() {
        if show_cat && !cat_name.is_empty() && !cat_name.eq_ignore_ascii_case(v) {
            format!("{v}  ·  {cat_name}")
        } else {
            v.to_string()
        }
    } else if show_cat {
        cat_name.to_string()
    } else {
        String::new()
    }
}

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
        let mx = self.last_mouse.0;
        let my = self.last_mouse.1;

        let who = self.state.active_character.display_name().to_string();
        let prof = self.state.active_profile();
        let worn = prof.all_worn_items();
        let worn_count = worn.len();
        let owned_count = self.state.owned_items.len();
        let outfit_count = prof.custom_outfits.len();

        cv.text(&fonts.title, x, y + sc(30.0, s), &who, TEXT_PRI);
        let stats = format!(
            "{owned_count} pieces owned    ·    {worn_count} wearing    ·    {outfit_count} saved outfits"
        );
        cv.text(&fonts.small, x, y + sc(56.0, s), &stats, TEXT_SEC);

        // Character switch as a quiet segmented control, plus look actions.
        let row_y = y + sc(76.0, s);
        let row_h = sc(36.0, s);
        let seg_w = sc(150.0, s);
        fill_round(cv, x, row_y, seg_w, row_h, sc(10.0, s) as f32, BG_SURFACE);
        let half = seg_w / 2;
        for (i, (cid, label)) in [(CharacterId::Jason, "Jason"), (CharacterId::Lucia, "Lucia")].iter().enumerate() {
            let bx = x + i as i32 * half;
            let active = self.state.active_character == *cid;
            let hov = mx >= bx && mx < bx + half && my >= row_y && my < row_y + row_h;
            if active {
                fill_round(cv, bx + sc(3.0, s), row_y + sc(3.0, s), half - sc(6.0, s), row_h - sc(6.0, s), sc(8.0, s) as f32, BG_HOVER);
            }
            let tw = fonts.small.measure(label) as i32;
            cv.text(&fonts.small, bx + (half - tw) / 2, baseline_center(row_y, row_h, &fonts.small), label, if active || hov { TEXT_PRI } else { TEXT_MUTED });
            self.hits.push(HitBox { x0: bx, y0: row_y, x1: bx + half, y1: row_y + row_h, action: HitAction::SwitchCharacter(cid.clone()) });
        }
        let mut bx = x + seg_w + sc(12.0, s);
        let tog_lbl = if self.outfit_stripped { "Re-dress" } else { "Undress" };
        let tog_w = fonts.small.measure(tog_lbl) as i32 + sc(28.0, s);
        draw_button(cv, &mut self.hits, &fonts.small, bx, row_y, tog_w, row_h, tog_lbl, false, mx >= bx && mx < bx + tog_w && my >= row_y && my < row_y + row_h, HitAction::ToggleOutfitStripped);
        bx += tog_w + sc(8.0, s);
        let sv_w = sc(104.0, s);
        draw_button(cv, &mut self.hits, &fonts.small, bx, row_y, sv_w, row_h, "Save look", false, mx >= bx && mx < bx + sv_w && my >= row_y && my < row_y + row_h, HitAction::SaveCharPrompt);

        let mut cy = row_y + row_h + sc(32.0, s);
        cv.text(&fonts.small, x, cy, "Go to", TEXT_MUTED);
        cy += sc(14.0, s);

        let quick_tabs = [
            (MainTab::Wardrobe, "Wardrobe", "Everything you own"),
            (MainTab::Store, "Clothing Store", "Browse and buy new pieces"),
            (MainTab::Outfits, "Outfits", "Full looks, ready to wear"),
            (MainTab::Body, "Body", "Shape, height and fit"),
            (MainTab::Hairstyles, "Hairstyles", "Cuts and colours"),
            (MainTab::FaceDetails, "Face & Details", "Features, facial hair, tattoos"),
        ];
        let tile_h = sc(64.0, s);
        for (i, (tab, title, sub)) in quick_tabs.iter().enumerate() {
            let ty = cy + (i as i32) * tile_h;
            let hov = mx >= x && mx < x + w && my >= ty && my < ty + tile_h;
            if hov {
                fill_round(cv, x - sc(8.0, s), ty + sc(4.0, s), w + sc(16.0, s), tile_h - sc(8.0, s), sc(10.0, s) as f32, [255, 255, 255, 10]);
            }
            if i > 0 {
                fill_rect(cv, x, ty, w, 1, HAIRLINE);
            }
            draw_tab_icon(cv, *tab, x, ty + (tile_h - sc(20.0, s)) / 2, sc(20.0, s), if hov { TEXT_PRI } else { TEXT_SEC });
            cv.text(&fonts.body, x + sc(40.0, s), ty + sc(27.0, s), title, TEXT_PRI);
            cv.text(&fonts.small, x + sc(40.0, s), ty + sc(47.0, s), sub, TEXT_MUTED);
            draw_glyph(cv, Glyph::ChevronRight, (x + w - sc(14.0, s)) as f32, (ty + tile_h / 2) as f32, sc(12.0, s) as f32, if hov { TEXT_PRI } else { TEXT_MUTED });
            self.hits.push(HitBox { x0: x, y0: ty, x1: x + w, y1: ty + tile_h, action: HitAction::SelectTab(*tab) });
        }

        let eq_y = cy + 6 * tile_h + sc(28.0, s);
        if y + h - eq_y > sc(60.0, s) {
            cv.text(&fonts.small, x, eq_y, "Wearing now", TEXT_MUTED);
            let row_h = sc(40.0, s);
            let mut ry = eq_y + sc(12.0, s);
            if worn.is_empty() {
                cv.text(&fonts.body, x, ry + sc(24.0, s), "Nothing custom yet.", TEXT_SEC);
                cv.text(&fonts.small, x, ry + sc(46.0, s), "Open the Wardrobe or the Clothing Store to put a look together.", TEXT_MUTED);
            } else {
                for id in worn.into_iter().take(((y + h - ry) / row_h).max(1) as usize) {
                    let name = self.catalog.get(id).map_or_else(|| "Equipped item".to_string(), |i| clean_name(&i.name));
                    let detail = self.catalog.get(id).map(|i| i.variant.clone()).unwrap_or_default();
                    draw_text_clipped(cv, &fonts.body, x, baseline_center(ry, row_h, &fonts.body), w - sc(200.0, s), &name, TEXT_PRI);
                    if !detail.is_empty() {
                        let nw = fonts.body.measure(&name) as i32;
                        draw_text_clipped(cv, &fonts.small, x + nw + sc(12.0, s), baseline_center(ry, row_h, &fonts.small), w - nw - sc(220.0, s), &detail, TEXT_MUTED);
                    }
                    let rm_w = sc(80.0, s);
                    let rm_x = x + w - rm_w;
                    let hov = mx >= x && mx < x + w && my >= ry && my < ry + row_h;
                    if hov {
                        draw_quiet_button(cv, &mut self.hits, &fonts.small, rm_x, ry + sc(4.0, s), rm_w, row_h - sc(8.0, s), "Remove", mx >= rm_x && mx < rm_x + rm_w, TEXT_SEC, HitAction::RemoveItemAction(id));
                    } else {
                        // Keep the control reachable by keyboard even when it is not drawn.
                        self.hits.push(HitBox { x0: rm_x, y0: ry, x1: rm_x + rm_w, y1: ry + row_h, action: HitAction::RemoveItemAction(id) });
                    }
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
                y + sc(32.0, s),
                "Makeup is available for Lucia",
                TEXT_PRI,
            );
            cv.text(&fonts.body, x + sc(16.0, s), y + sc(54.0, s), "Switch to Lucia to browse and apply makeup.", TEXT_SEC);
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

        let bar_h = sc(40.0, s);
        let ctl_gap = sc(8.0, s);
        let sort_raw = self.sort.label();
        let sort_lbl = if sort_raw == "A-Z" { "A to Z" } else { sort_raw };
        let sort_txt = format!("Sort  ·  {sort_lbl}");
        let filt_txt = format!("Show  ·  {}", self.filter.label());
        let filt_w = if self.tab == MainTab::Store {
            fonts.small.measure(&filt_txt) as i32 + sc(40.0, s)
        } else {
            0
        };
        let sort_w = fonts.small.measure(&sort_txt) as i32 + sc(28.0, s);
        let search_w = w - sort_w - filt_w - ctl_gap - if filt_w > 0 { ctl_gap } else { 0 };

        let search_active = self.modal == ModalKind::None && self.search_focused;
        fill_round(cv, x, y, search_w, bar_h, sc(10.0, s) as f32, BG_SURFACE);
        stroke_round(cv, x, y, search_w, bar_h, sc(10.0, s) as f32, if search_active { 1.3 } else { 1.0 }, if search_active { RED } else { BORDER });
        draw_glyph(cv, Glyph::Search, (x + sc(20.0, s)) as f32, (y + bar_h / 2) as f32, sc(15.0, s) as f32, TEXT_MUTED);
        let search_disp = if self.search_query.is_empty() {
            if search_active { "Type to search..." } else { "Search..." }
        } else {
            &self.search_query
        };
        let search_col = if self.search_query.is_empty() { TEXT_MUTED } else { TEXT_PRI };
        draw_text_clipped(cv, &fonts.body, x + sc(36.0, s), baseline_center(y, bar_h, &fonts.body), search_w - sc(70.0, s), search_disp, search_col);
        let search_hit_x1 = if self.search_query.is_empty() { x + search_w } else { x + search_w - sc(34.0, s) };
        self.hits.push(HitBox { x0: x, y0: y, x1: search_hit_x1, y1: y + bar_h, action: HitAction::FocusSearch });
        if !self.search_query.is_empty() {
            let cb = sc(28.0, s);
            let cx0 = x + search_w - cb - sc(6.0, s);
            let cy0 = y + (bar_h - cb) / 2;
            let hov = mx >= cx0 && mx < cx0 + cb && my >= cy0 && my < cy0 + cb;
            if hov {
                fill_round(cv, cx0, cy0, cb, cb, cb as f32 / 2.0, BG_HOVER);
            }
            draw_glyph(cv, Glyph::Close, (cx0 + cb / 2) as f32, (cy0 + cb / 2) as f32, sc(11.0, s) as f32, TEXT_SEC);
            self.hits.push(HitBox { x0: cx0, y0: cy0, x1: cx0 + cb, y1: cy0 + cb, action: HitAction::ClearSearch });
        }

        let mut rx = x + search_w + ctl_gap;
        if filt_w > 0 {
            let hov = mx >= rx && mx < rx + filt_w && my >= y && my < y + bar_h;
            fill_round(cv, rx, y, filt_w, bar_h, sc(10.0, s) as f32, if hov { BG_HOVER } else { BG_SURFACE });
            stroke_round(cv, rx, y, filt_w, bar_h, sc(10.0, s) as f32, 1.0, BORDER);
            let tw = fonts.small.measure(&filt_txt) as i32;
            cv.text(&fonts.small, rx + (filt_w - tw - sc(12.0, s)) / 2, baseline_center(y, bar_h, &fonts.small), &filt_txt, TEXT_PRI);
            draw_glyph(cv, Glyph::ChevronDown, (rx + filt_w - sc(14.0, s)) as f32, (y + bar_h / 2) as f32, sc(10.0, s) as f32, TEXT_SEC);
            self.hits.push(HitBox { x0: rx, y0: y, x1: rx + filt_w, y1: y + bar_h, action: HitAction::CycleFilter });
            rx += filt_w + ctl_gap;
        }
        {
            let hov = mx >= rx && mx < rx + sort_w && my >= y && my < y + bar_h;
            fill_round(cv, rx, y, sort_w, bar_h, sc(10.0, s) as f32, if hov { BG_HOVER } else { BG_SURFACE });
            stroke_round(cv, rx, y, sort_w, bar_h, sc(10.0, s) as f32, 1.0, BORDER);
            let tw = fonts.small.measure(&sort_txt) as i32;
            cv.text(&fonts.small, rx + (sort_w - tw) / 2, baseline_center(y, bar_h, &fonts.small), &sort_txt, TEXT_PRI);
            self.hits.push(HitBox { x0: rx, y0: y, x1: rx + sort_w, y1: y + bar_h, action: HitAction::CycleSort });
        }

        // One category selector: previous, the current category, next.
        let cats = self.categories_for_tab();
        let gender = self.state.active_character.gender();
        let total_cats = cats.len() + 1;
        let sel_h = sc(44.0, s);
        let sel_y = y + bar_h + sc(12.0, s);
        let step = sc(36.0, s);
        let cur = self.category_idx.min(total_cats.saturating_sub(1));
        let prev_x = x;
        let next_x = x + w - step;
        let field_x = prev_x + step + sc(4.0, s);
        let field_w = next_x - sc(4.0, s) - field_x;
        for (bx, g, d) in [(prev_x, Glyph::ChevronLeft, -1i32), (next_x, Glyph::ChevronRight, 1i32)] {
            let hov = mx >= bx && mx < bx + step && my >= sel_y && my < sel_y + sel_h;
            if hov {
                fill_round(cv, bx, sel_y + (sel_h - step) / 2, step, step, step as f32 / 2.0, BG_HOVER);
            }
            draw_glyph(cv, g, (bx + step / 2) as f32, (sel_y + sel_h / 2) as f32, sc(14.0, s) as f32, if hov { TEXT_PRI } else { TEXT_SEC });
            self.hits.push(HitBox { x0: bx, y0: sel_y, x1: bx + step, y1: sel_y + sel_h, action: HitAction::StepCategory(d) });
        }
        let field_hov = mx >= field_x && mx < field_x + field_w && my >= sel_y && my < sel_y + sel_h;
        fill_round(cv, field_x, sel_y, field_w, sel_h, sc(10.0, s) as f32, if field_hov || self.category_menu_open { BG_HOVER } else { BG_SURFACE });
        stroke_round(cv, field_x, sel_y, field_w, sel_h, sc(10.0, s) as f32, 1.0, BORDER);
        let cico = sc(16.0, s);
        draw_tab_icon(cv, self.tab, field_x + sc(12.0, s), sel_y + (sel_h - cico) / 2, cico, TEXT_SEC);
        let cap = "Category";
        let cap_x = field_x + sc(34.0, s);
        cv.text(&fonts.small, cap_x, baseline_center(sel_y, sel_h, &fonts.small), cap, TEXT_MUTED);
        let cap_w = fonts.small.measure(cap) as i32;
        let name = if cur == 0 {
            "All categories".to_string()
        } else {
            cats.get(cur - 1).and_then(|&c| self.catalog.categories.get(c)).map(|c| c.label_for(gender).to_string()).unwrap_or_else(|| "All categories".to_string())
        };
        draw_text_clipped(cv, &fonts.heading, cap_x + cap_w + sc(10.0, s), baseline_center(sel_y, sel_h, &fonts.heading), field_w - cap_w - sc(114.0, s), &name, TEXT_PRI);
        let count_txt = format!("{} of {}", cur + 1, total_cats);
        draw_text_right(cv, &fonts.small, field_x + field_w - sc(36.0, s), baseline_center(sel_y, sel_h, &fonts.small), &count_txt, TEXT_MUTED);
        draw_glyph(cv, Glyph::ChevronDown, (field_x + field_w - sc(18.0, s)) as f32, (sel_y + sel_h / 2) as f32, sc(12.0, s) as f32, TEXT_SEC);
        self.hits.push(HitBox { x0: field_x, y0: sel_y, x1: field_x + field_w, y1: sel_y + sel_h, action: HitAction::ToggleCategoryMenu });
        self.category_anchor = (field_x, sel_y + sel_h + sc(6.0, s), field_w);

        let mut list_y = sel_y + sel_h + sc(12.0, s);
        if self.tab != MainTab::Wardrobe {
            let bh = sc(28.0, s);
            let by = list_y;
            let mut bx = x;
            let scopes: &[(u8, &str)] = if self.category_idx == 0 {
                &[(1, "Buy this section"), (2, "Buy everything")]
            } else {
                &[(0, "Buy this category"), (1, "Buy this section"), (2, "Buy everything")]
            };
            for (idx_s, &(scope, lbl)) in scopes.iter().enumerate() {
                let bw = fonts.small.measure(lbl) as i32 + sc(22.0, s);
                let hov = mx >= bx && mx < bx + bw && my >= by && my < by + bh;
                draw_button(cv, &mut self.hits, &fonts.small, bx, by, bw, bh, lbl, idx_s == 0, hov, HitAction::BuyAllPrompt(scope));
                bx += bw + sc(6.0, s);
            }
            list_y += bh + sc(12.0, s);
        }
        let list_h = (y + h - list_y).max(sc(60.0, s));

        let items = self.filtered_items_cached();
        if items.is_empty() {
            self.paint_empty_state(
                cv, x, list_y, w, list_h,
                if self.tab == MainTab::Wardrobe { "Nothing here yet" } else { "No matches" },
                if self.tab == MainTab::Wardrobe { "Items you buy in the Clothing Store appear in your wardrobe." } else { "Try another category, or clear the search." },
                fonts,
            );
            return;
        }

        // Framed dark list card with crisp rounded border
        let card_pad = sc(4.0, s);
        fill_round(cv, x, list_y, w, list_h, sc(12.0, s) as f32, BG_CARD);
        stroke_round(cv, x, list_y, w, list_h, sc(12.0, s) as f32, 1.0, [255, 255, 255, 20]);
        let inner_y = list_y + card_pad;
        let inner_h = (list_h - card_pad * 2).max(sc(56.0, s));
        let row_h = sc(58.0, s);
        let visible = (inner_h / row_h).max(1) as usize;
        self.last_list_total = items.len();
        self.last_list_visible = visible;
        if self.item_cursor >= items.len() {
            self.item_cursor = items.len().saturating_sub(1);
        }
        let focused_action = self.focused_hit.and_then(|fi| self.hits.get(fi)).map(|h| h.action.clone());
        let sv = self.begin_scroll_list(cv, ListId::Items, items.len(), row_h, inner_y, inner_h);
        let my = sv.mouse_y(my);

        for slot in 0..sv.count {
            let idx = sv.first + slot;
            if idx >= items.len() {
                break;
            }
            let id = items[idx];
            let Some(item_cloned) = self.catalog.get(id).cloned() else {
                continue;
            };
            let item = &item_cloned;
            self.begin_list_row(idx);
            let ry = sv.y(slot);
            let selected = idx == self.item_cursor;
            let hov = mx >= x && mx < x + w && my >= ry && my < ry + row_h;
            if idx > 0 && !selected {
                fill_rect(cv, x + sc(12.0, s), ry, w - sc(24.0, s), 1, HAIRLINE);
            }

            if selected {
                fill_round(cv, x + sc(4.0, s), ry + sc(2.0, s), w - sc(8.0, s), row_h - sc(4.0, s), sc(10.0, s) as f32, BG_SELECTED);
                draw_neon_border(cv, x + sc(4.0, s), ry + sc(2.0, s), w - sc(8.0, s), row_h - sc(4.0, s), sc(10.0, s) as f32, s, false);
                fill_round(cv, x + sc(7.0, s), ry + row_h / 2 - sc(11.0, s), sc(3.0, s).max(2), sc(22.0, s), 1.5, RED_BRIGHT);
            } else if hov {
                fill_round(cv, x + sc(4.0, s), ry + sc(2.0, s), w - sc(8.0, s), row_h - sc(4.0, s), sc(10.0, s) as f32, [255, 255, 255, 11]);
            }

            let owned = self.state.owned_items.contains(&id);
            let equipped = self.state.active_profile().is_equipped(id);
            let previewing = self.preview.is_previewing_item(id);
            let is_pending = self.pending_commits.iter().any(|p| matches!(p, super::PendingCommit::Item { item_id, .. } if *item_id == id));

            let title = clean_name(&item.name);
            let cat_obj = self.catalog.categories.iter().find(|c| c.index == item.cat);
            let cat_name = cat_obj.map_or("", |c| c.label_for(gender));
            let cat_section = cat_obj.map_or(bodysor_core::catalog::SectionKind::Clothing, |c| c.section);
            let detail = item_detail(&item.variant, cat_name, self.category_idx == 0);

            // Crisp 38x38 dark rounded item thumbnail tile on the left
            let tsz = sc(36.0, s);
            let tx = x + sc(16.0, s);
            let ty = ry + (row_h - tsz) / 2;
            let trad = sc(8.0, s) as f32;
            super::item_thumbs::draw_item_thumb(cv, &mut self.item_thumbs, item, cat_name, cat_section, tx, ty, tsz, trad);
            stroke_round(cv, tx, ty, tsz, tsz, trad, 1.0, [255, 255, 255, 24]);

            let act_w = sc(118.0, s);
            let act_x = x + w - sc(16.0, s) - act_w;
            let price_right = x + w - sc(20.0, s);
            let text_x = tx + tsz + sc(14.0, s);
            let text_max_w = (act_x - text_x - sc(14.0, s)).max(sc(80.0, s));

            draw_text_clipped(cv, &fonts.body, text_x, ry + sc(26.0, s), text_max_w, &title, TEXT_PRI);
            if !detail.is_empty() {
                draw_text_clipped(cv, &fonts.small, text_x, ry + sc(46.0, s), text_max_w, &detail, TEXT_MUTED);
            }

            let action = if equipped { HitAction::RemoveItemAction(id) } else { HitAction::PrimaryItemAction(id) };
            let action_focused = focused_action.as_ref() == Some(&&action);
            let show_action = hov || selected || action_focused;
            let buy = !equipped && !owned && !self.state.settings.free_mode && self.tab != MainTab::Wardrobe;

            if !show_action {
                let price = if equipped {
                    "Wearing".to_string()
                } else if owned || self.tab == MainTab::Wardrobe {
                    "Owned".to_string()
                } else if self.state.settings.free_mode {
                    "Free".to_string()
                } else {
                    format!("${}", money(item.base_price))
                };
                let pcol = if equipped { TEXT_PRI } else { TEXT_SEC };
                draw_text_right(cv, &fonts.body, price_right, baseline_center(ry, row_h, &fonts.body), &price, pcol);
                if previewing {
                    let pw = fonts.body.measure(&price) as i32;
                    draw_text_right(cv, &fonts.small, price_right - pw - sc(14.0, s), baseline_center(ry, row_h, &fonts.small), "Previewing", AMBER);
                }
            } else {
                let btn_h = sc(34.0, s);
                let btn_y = ry + (row_h - btn_h) / 2;
                let btn_hov = mx >= act_x && mx < act_x + act_w && my >= btn_y && my < btn_y + btn_h;
                let btn_col = if is_pending {
                    BG_ELEVATED
                } else if !equipped {
                    if btn_hov { RED_BRIGHT } else { RED }
                } else {
                    if btn_hov { BG_HOVER } else { BG_ELEVATED }
                };
                fill_round(cv, act_x, btn_y, act_w, btn_h, sc(9.0, s) as f32, btn_col);
                let label = if is_pending {
                    "Applying...".to_string()
                } else if equipped {
                    "Remove".to_string()
                } else if buy {
                    format!("Buy ${}", money(item.base_price))
                } else {
                    "Wear".to_string()
                };
                let tw = fonts.small.measure(&label) as i32;
                if buy && !is_pending {
                    let csz = sc(14.0, s);
                    let gap = sc(6.0, s);
                    let total_w = csz + gap + tw;
                    let sx = act_x + ((act_w - total_w) / 2).max(4);
                    draw_cart_icon(cv, sx, btn_y + (btn_h - csz) / 2, csz, TEXT_PRI);
                    draw_text_clipped(cv, &fonts.small, sx + csz + gap, baseline_center(btn_y, btn_h, &fonts.small), act_w - csz - gap - 8, &label, TEXT_PRI);
                } else {
                    draw_text_clipped(cv, &fonts.small, act_x + ((act_w - tw) / 2).max(4), baseline_center(btn_y, btn_h, &fonts.small), act_w - 8, &label, if is_pending { TEXT_MUTED } else { TEXT_PRI });
                }
                self.hits.push(HitBox { x0: act_x, y0: btn_y, x1: act_x + act_w, y1: btn_y + btn_h, action });
                if previewing {
                    draw_text_right(cv, &fonts.small, act_x - sc(14.0, s), baseline_center(ry, row_h, &fonts.small), "Previewing", AMBER);
                }
            }

            self.hits.push(HitBox {
                x0: x,
                y0: ry,
                x1: if show_action { act_x - 4 } else { x + w },
                y1: ry + row_h,
                action: HitAction::SelectItemRow(idx),
            });
        }
        self.end_list_rows();
        self.end_scroll_list(cv, &sv);

        if sv.max > 0.0 {
            let sb_x = x + w - sc(2.0, s);
            let thumb_h = ((list_h as f32 * inner_h as f32 / (items.len().max(1) as f32 * row_h as f32)) as i32).clamp(sc(24.0, s).min(list_h), list_h);
            let ty = thumb_y(list_y, list_h, thumb_h, sv.position, sv.max);
            fill_round(cv, sb_x, ty, sc(3.0, s).max(2), thumb_h, 1.5, [255, 255, 255, 46]);
        }
    }

    /// Category dropdown, painted above the page so it receives clicks first.
    pub fn paint_category_menu(&mut self, cv: &mut Canvas, fonts: &StudioFonts) {
        let s = fonts.scale;
        let mx = self.last_mouse.0;
        let my = self.last_mouse.1;
        let cats = self.categories_for_tab();
        let gender = self.state.active_character.gender();
        let total = cats.len() + 1;
        let (ax, ay, aw) = self.category_anchor;
        if aw <= 0 {
            return;
        }
        self.hits.push(HitBox { x0: 0, y0: 0, x1: cv.w, y1: cv.h, action: HitAction::CloseCategoryMenu });
        let row_h = sc(36.0, s);
        let cols = if total > 12 { 2 } else { 1 };
        let rows = total.div_ceil(cols);
        let bottom_limit = (self.panel_bottom.min(cv.h) - sc(if self.controller_mode { 48.0 } else { 12.0 }, s));
        let available = (bottom_limit - ay - sc(12.0, s)).max(row_h * 2);
        let view_h = (rows as i32 * row_h).min(available);
        let menu_h = view_h + sc(12.0, s);
        let menu_w = aw + sc(80.0, s);
        let mx0 = ax - sc(40.0, s);
        let my0 = ay;
        for (k, a) in [(8.0, 30u8), (4.0, 40)] {
            let e = sc(k, s);
            fill_round(cv, mx0 - e, my0 - e + sc(4.0, s), menu_w + e * 2, menu_h + e * 2, sc(14.0, s) as f32 + e as f32, [0, 0, 0, a]);
        }
        fill_round(cv, mx0, my0, menu_w, menu_h, sc(12.0, s) as f32, [26, 26, 29, 255]);
        stroke_round(cv, mx0, my0, menu_w, menu_h, sc(12.0, s) as f32, 1.0, [255, 255, 255, 22]);
        let col_w = (menu_w - sc(12.0, s)) / cols as i32;
        let sv = self.begin_scroll_list(cv, ListId::Categories, rows, row_h, my0 + sc(6.0, s), view_h);
        let my = sv.mouse_y(my);
        self.category_clip = Some((sv.top, sv.bottom));
        for slot in 0..sv.count {
            let r = sv.first + slot;
            for c in 0..cols {
                let ci = c * rows + r;
                if ci >= total {
                    continue;
                }
                let ix = mx0 + sc(6.0, s) + c as i32 * col_w;
                let iy = sv.y(slot);
                let label = if ci == 0 {
                    "All categories".to_string()
                } else {
                    self.catalog.categories[cats[ci - 1]].label_for(gender).to_string()
                };
                let active = self.category_idx == ci;
                let hov = mx >= ix && mx < ix + col_w && my >= iy && my < iy + row_h;
                if hov {
                    fill_round(cv, ix, iy + 1, col_w - sc(2.0, s), row_h - 2, sc(8.0, s) as f32, BG_HOVER);
                }
                if active {
                    fill_circle(cv, (ix + sc(14.0, s)) as f32, (iy + row_h / 2) as f32, sc(3.0, s) as f32, RED);
                }
                draw_text_clipped(cv, &fonts.body, ix + sc(26.0, s), baseline_center(iy, row_h, &fonts.body), col_w - sc(34.0, s), &label, if active { TEXT_PRI } else { TEXT_SEC });
                self.hits.push(HitBox { x0: ix, y0: iy, x1: ix + col_w, y1: iy + row_h, action: HitAction::SelectCategory(ci) });
            }
        }
        self.end_scroll_list(cv, &sv);
        if sv.max > 0.0 {
            let thumb_h = ((view_h as f32 * view_h as f32 / (rows as f32 * row_h as f32)) as i32).clamp(sc(20.0, s).min(view_h), view_h);
            let ty = thumb_y(sv.top, view_h, thumb_h, sv.position, sv.max);
            fill_round(cv, mx0 + menu_w - sc(5.0, s), ty, sc(3.0, s).max(2), thumb_h, 1.5, [255, 255, 255, 70]);
        }
    }

    pub fn paint_empty_state(&self, cv: &mut Canvas, x: i32, y: i32, w: i32, h: i32, title: &str, body: &str, fonts: &StudioFonts) {
        let s = fonts.scale;
        let cy = y + (h / 2).min(sc(180.0, s));
        let cx = x + w / 2;
        let r = sc(26.0, s);
        stroke_round(cv, cx - r, cy - r - sc(20.0, s), r * 2, r * 2, r as f32, 1.2, [255, 255, 255, 40]);
        draw_glyph(cv, Glyph::Search, cx as f32, (cy - sc(20.0, s)) as f32, sc(20.0, s) as f32, TEXT_SEC);
        let tw = fonts.heading.measure(title) as i32;
        cv.text(&fonts.heading, cx - tw / 2, cy + sc(30.0, s), title, TEXT_PRI);
        let bw = fonts.body.measure(body) as i32;
        cv.text(&fonts.body, cx - bw / 2, cy + sc(56.0, s), body, TEXT_SEC);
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
        let bag_n = self.state.active_profile().custom_outfits.len();
        let bag_lbl = format!("Clothing bag  {bag_n}/50");
        for (st, lbl) in [(OutfitsSubTab::PreMade, "Outfit sets".to_string()), (OutfitsSubTab::Custom, bag_lbl)] {
            let act = self.outfits_subtab == st;
            let lw = fonts.body.measure(&lbl) as i32 + sc(8.0, s);
            let hov = mx >= bx && mx < bx + lw && my >= y && my < y + top_h;
            let used = draw_underline_tab(cv, &mut self.hits, &fonts.body, bx, y, top_h + sc(6.0, s), &lbl, act, hov, s, HitAction::SelectOutfitsSubTab(st));
            bx += used + sc(16.0, s);
        }

        let tog_w = sc(112.0, s);
        let save_w = sc(102.0, s);
        let save_x = x + w - save_w;
        let tog_x = save_x - tog_w - sc(6.0, s);
        let tog_lbl = if self.outfit_stripped {
            "Put clothes back"
        } else {
            "Take outfit off"
        };
        let tog_w = fonts.small.measure(tog_lbl) as i32 + sc(18.0, s);
        let tog_x = save_x - tog_w - sc(6.0, s);
        let imp_lbl = "Import";
        let imp_w = fonts.small.measure(imp_lbl) as i32 + sc(18.0, s);
        let imp_x = tog_x - imp_w - sc(6.0, s);
        draw_quiet_button(
            cv, &mut self.hits, &fonts.small,
            imp_x, y, imp_w, top_h, imp_lbl,
            mx >= imp_x && mx < imp_x + imp_w && my >= y && my < y + top_h,
            TEXT_SEC, HitAction::OpenImportOutfitModal,
        );
        draw_quiet_button(
            cv,
            &mut self.hits,
            &fonts.small,
            tog_x,
            y,
            tog_w,
            top_h,
            tog_lbl,
            mx >= tog_x && mx < tog_x + tog_w && my >= y && my < y + top_h,
            TEXT_SEC,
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
            "Save look",
            true,
            mx >= save_x && mx < save_x + save_w && my >= y && my < y + top_h,
            HitAction::CreateCustomOutfitPrompt,
        );

        fill_rect(cv, x, y + top_h + sc(10.0, s), w, 1, HAIRLINE);
        let list_y = y + top_h + sc(22.0, s);
        let list_h = (y + h - list_y).max(sc(80.0, s));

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
                let row_h = sc(68.0, s);
                let visible = (list_h / row_h).max(1) as usize;
                self.last_list_total = outfits.len();
                self.last_list_visible = visible;
                let sv = self.begin_scroll_list(cv, ListId::Outfits, outfits.len(), row_h, list_y, list_h);
                let my = sv.mouse_y(my);
                let scroll = sv.first;
                for (slot, o) in outfits.iter().skip(scroll).take(sv.count).enumerate() {
                    let i = scroll + slot;
                    let ry = sv.y(slot);
                    self.begin_list_row(i);
                    let sel = i == self.outfit_cursor;
                    let hov = mx >= x && mx < x + w && my >= ry && my < ry + row_h;
                    if sel {
                        fill_round(cv, x, ry + sc(2.0, s), w, row_h - sc(4.0, s), sc(10.0, s) as f32, BG_SELECTED);
                        fill_round(cv, x + sc(6.0, s), ry + row_h / 2 - sc(10.0, s), sc(3.0, s).max(2), sc(20.0, s), 1.5, RED);
                    } else if hov {
                        fill_round(cv, x, ry + sc(2.0, s), w, row_h - sc(4.0, s), sc(10.0, s) as f32, [255, 255, 255, 9]);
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
                        ry + sc(26.0, s),
                        max_tw,
                        &o.name,
                        TEXT_PRI,
                    );
                    let owned_txt = format!("{owned_pieces} of {} pieces owned", o.items.len());
                    let sub = if o.description.is_empty() {
                        owned_txt
                    } else {
                        // Keep the ownership count visible even when the description is long.
                        let suffix = format!("   ·   {owned_txt}");
                        if fonts.small.measure(&format!("{}{suffix}", o.description)) <= max_tw {
                            format!("{}{suffix}", o.description)
                        } else {
                            let mut short = String::new();
                            for word in o.description.split_whitespace() {
                                let trial = if short.is_empty() { word.to_string() } else { format!("{short} {word}") };
                                if fonts.small.measure(&format!("{trial}...{suffix}")) > max_tw {
                                    break;
                                }
                                short = trial;
                            }
                            format!("{}...{suffix}", short.trim_end_matches(|c: char| matches!(c, '.' | ',' | ' ')))
                        }
                    };
                    draw_text_clipped(
                        cv,
                        &fonts.small,
                        x + sc(14.0, s),
                        ry + sc(48.0, s),
                        max_tw,
                        &sub,
                        TEXT_SEC,
                    );

                    let lbl = if owned || eff_price == 0 {
                        "Wear".to_string()
                    } else if owned_pieces > 0 {
                        format!("Buy ${}", money(eff_price))
                    } else {
                        format!("Buy ${}", money(eff_price))
                    };
                    let by = ry + (row_h - sc(30.0, s)) / 2;
                    let bh = sc(30.0, s);
                    let btn_hov = mx >= btn_x && mx < btn_x + btn_w && my >= by && my < by + bh;
                    if sel || hov || btn_hov {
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
                            btn_hov,
                            HitAction::PrimaryPremadeOutfit(o.id.clone()),
                        );
                    } else {
                        let price = if owned || eff_price == 0 { "Owned".to_string() } else { format!("${eff_price}") };
                        draw_text_right(cv, &fonts.body, x + w - pad, baseline_center(ry, row_h, &fonts.body), &price, TEXT_SEC);
                        self.hits.push(HitBox { x0: btn_x, y0: by, x1: btn_x + btn_w, y1: by + bh, action: HitAction::PrimaryPremadeOutfit(o.id.clone()) });
                    }
                    self.hits.push(HitBox {
                        x0: x + 1,
                        y0: ry + 1,
                        x1: btn_x - 4,
                        y1: ry + row_h - 1,
                        action: HitAction::SelectOutfitRow(i),
                    });
                }
                self.end_list_rows();
                self.end_scroll_list(cv, &sv);
                if sv.max > 0.0 {
                    let sb_x = x + w - sc(5.0, s);
                    let thumb_h =
                        ((list_h as f32 * list_h as f32 / (outfits.len().max(1) as f32 * row_h as f32)) as i32).clamp(sc(20.0, s).min(list_h), list_h);
                    let ty = thumb_y(list_y, list_h, thumb_h, sv.position, sv.max);
                    fill_round(cv, sb_x, ty, sc(3.0, s).max(2), thumb_h, 1.5, [255, 255, 255, 46]);
                }
            }
            OutfitsSubTab::Custom => {
                let outfits = self.state.active_profile().custom_outfits.clone();
                if outfits.is_empty() {
                    self.paint_empty_state(
                        cv, x, list_y, w, list_h,
                        "Clothing bag is empty",
                        "Put a look together, then choose Save current look to capture it here.",
                        fonts,
                    );
                    return;
                }
                let row_h = sc(92.0, s);
                let visible = (list_h / row_h).max(1) as usize;
                self.last_list_total = outfits.len();
                self.last_list_visible = visible;
                let sv = self.begin_scroll_list(cv, ListId::Outfits, outfits.len(), row_h, list_y, list_h);
                let my = sv.mouse_y(my);
                let scroll = sv.first;
                let active_preview_name = self.preview.active_target().map(|t| t.label.clone());
                for (slot, o) in outfits.iter().skip(scroll).take(sv.count).enumerate() {
                    let ry = sv.y(slot);
                    self.begin_list_row(scroll + slot);
                    if scroll + slot > 0 {
                        fill_rect(cv, x, ry, w, 1, HAIRLINE);
                    }
                    let hov = mx >= x && mx < x + w && my >= ry && my < ry + row_h;
                    let is_prev = active_preview_name.as_deref() == Some(o.name.as_str());
                    if is_prev {
                        fill_round(cv, x, ry + sc(4.0, s), w, row_h - sc(8.0, s), sc(10.0, s) as f32, BG_SELECTED);
                        fill_round(cv, x + sc(4.0, s), ry + row_h / 2 - sc(14.0, s), sc(3.0, s).max(2), sc(28.0, s), 1.5, RED);
                    } else if hov {
                        fill_round(cv, x, ry + sc(4.0, s), w, row_h - sc(8.0, s), sc(10.0, s) as f32, [255, 255, 255, 9]);
                    }

                    // 64x64 rounded outfit thumbnail on the left
                    let tsz = sc(64.0, s);
                    let tx = x + sc(12.0, s);
                    let ty = ry + (row_h - tsz) / 2;
                    let trad = sc(10.0, s) as f32;
                    if let Some(img) = self.get_thumb(&o.id) {
                        cv.picture_rounded(
                            &img.rgba,
                            img.w as usize,
                            img.h as usize,
                            tx,
                            ty,
                            tx + tsz,
                            ty + tsz,
                            trad,
                        );
                        stroke_round(cv, tx, ty, tsz, tsz, trad, 1.0, [255, 255, 255, 22]);
                    } else {
                        fill_round(cv, tx, ty, tsz, tsz, trad, BG_SURFACE);
                        stroke_round(cv, tx, ty, tsz, tsz, trad, 1.0, [255, 255, 255, 16]);
                        let isz = sc(22.0, s);
                        draw_tab_icon(cv, MainTab::Outfits, tx + (tsz - isz) / 2, ty + (tsz - isz) / 2, isz, TEXT_MUTED);
                    }

                    // Clicking the thumbnail previews the outfit
                    self.hits.push(HitBox {
                        x0: tx,
                        y0: ty,
                        x1: tx + tsz,
                        y1: ty + tsz,
                        action: HitAction::PreviewCustomOutfit(o.id.clone()),
                    });

                    let text_x = tx + tsz + sc(14.0, s);
                    let right_edge = x + w - sc(12.0, s);
                    let piece_txt = if o.items.len() == 1 {
                        "1 piece".to_string()
                    } else {
                        format!("{} pieces", o.items.len())
                    };
                    let meta_txt = if is_prev {
                        format!("Previewing   ·   {piece_txt}")
                    } else {
                        piece_txt
                    };
                    let meta_w = fonts.small.measure(&meta_txt) as i32;
                    draw_text_right(
                        cv,
                        &fonts.small,
                        right_edge,
                        ry + sc(31.0, s),
                        &meta_txt,
                        if is_prev { [235, 190, 120, 255] } else { TEXT_MUTED },
                    );
                    let max_tw = (right_edge - meta_w - sc(12.0, s) - text_x).max(sc(80.0, s));
                    draw_text_clipped(
                        cv,
                        &fonts.heading,
                        text_x,
                        ry + sc(31.0, s),
                        max_tw,
                        &o.name,
                        TEXT_PRI,
                    );

                    // Clean action row below the title
                    let bh = sc(28.0, s);
                    let by = ry + sc(49.0, s);
                    let mut ax = text_x;
                    let wear_lbl = "Wear";
                    let wear_w = fonts.small.measure(wear_lbl) as i32 + sc(22.0, s);
                    let wear_hov = mx >= ax && mx < ax + wear_w && my >= by && my < by + bh;
                    draw_button(
                        cv,
                        &mut self.hits,
                        &fonts.small,
                        ax,
                        by,
                        wear_w,
                        bh,
                        wear_lbl,
                        hov || is_prev,
                        wear_hov,
                        HitAction::EquipCustomOutfit(o.id.clone()),
                    );
                    ax += wear_w + sc(6.0, s);
                    let actions: [(&str, HitAction); 6] = [
                        (if is_prev { "Stop preview" } else { "Preview" }, HitAction::PreviewCustomOutfit(o.id.clone())),
                        ("Share", HitAction::ShareCustomOutfit(o.id.clone())),
                        ("Refresh", HitAction::RefreshCustomOutfitThumb(o.id.clone())),
                        ("Update", HitAction::UpdateCustomOutfit(o.id.clone())),
                        ("Rename", HitAction::RenameCustomOutfitPrompt(o.id.clone())),
                        ("Delete", HitAction::DeleteCustomOutfit(o.id.clone())),
                    ];
                    let text_total: i32 = actions.iter().map(|(lbl, _)| fonts.small.measure(lbl)).sum();
                    let action_count = actions.len() as i32;
                    let available = right_edge - ax - sc(2.0, s) * (action_count - 1);
                    let action_pad = ((available - text_total) / action_count).clamp(sc(4.0, s), sc(16.0, s));
                    for (lbl, act) in actions.into_iter() {
                        let bw = fonts.small.measure(lbl) as i32 + action_pad;
                        if ax + bw > right_edge + sc(4.0, s) {
                            break;
                        }
                        let bh_hov = mx >= ax && mx < ax + bw && my >= by && my < by + bh;
                        draw_quiet_button(
                            cv,
                            &mut self.hits,
                            &fonts.small,
                            ax,
                            by,
                            bw,
                            bh,
                            lbl,
                            bh_hov,
                            TEXT_SEC,
                            act,
                        );
                        ax += bw + sc(2.0, s);
                    }
                }
                self.end_list_rows();
                self.end_scroll_list(cv, &sv);
                if sv.max > 0.0 {
                    let sb_x = x + w - sc(5.0, s);
                    let thumb_h =
                        ((list_h as f32 * list_h as f32 / (outfits.len().max(1) as f32 * row_h as f32)) as i32).clamp(sc(20.0, s).min(list_h), list_h);
                    let ty = thumb_y(list_y, list_h, thumb_h, sv.position, sv.max);
                    fill_round(cv, sb_x, ty, sc(3.0, s).max(2), thumb_h, 1.5, [255, 255, 255, 46]);
                }
            }
        }
    }
}
