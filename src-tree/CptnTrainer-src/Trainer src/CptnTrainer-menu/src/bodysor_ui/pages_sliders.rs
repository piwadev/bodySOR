//! Body Customization (36 real BodyShape morphs, Height 100%-125%, 8 Clothes Fit morphs, Presets)
//! and Face & Details (30 real Face bone morphs + Facial Hair & Tattoos catalog).

use bodysor_core::sliders::{
    BodyGroup, FaceSection, BODY_CONTROLS, BODY_PRESETS, FACE_CONTROLS, FIT_CONTROLS,
    HEIGHT_MAX_PCT, HEIGHT_MIN_PCT,
};

use crate::paint::Canvas;

use super::theme::*;
use super::BodySorStudio;
use super::scroll::{ListId, ScrollView, thumb_y};

fn draw_scrollbar(cv: &mut Canvas, x: i32, y: i32, w: i32, h: i32, total: usize, view: &ScrollView, s: f32) {
    if view.max <= 0.0 || total == 0 {
        return;
    }
    let sb_x = x + w - sc(5.0, s);
    let track = h.max(1);
    let content = total as f32 * view.row_h as f32;
    let thumb_h = ((track as f32) * ((view.bottom - view.top) as f32 / content).min(1.0) as f32).max(sc(20.0, s) as f32).min(track as f32) as i32;
    let ty = thumb_y(y, track, thumb_h, view.position, view.max);
    fill_round(cv, sb_x, ty, sc(3.0, s).max(2), thumb_h, 1.5, [255, 255, 255, 46]);
}

impl BodySorStudio {
    fn draw_slider_row(
        &mut self,
        cv: &mut Canvas,
        x: i32,
        y: i32,
        w: i32,
        h: i32,
        label: &str,
        val: f32,
        min_v: f32,
        max_v: f32,
        unit: &str,
        target: DragTarget,
        fonts: &StudioFonts,
    ) {
        let s = fonts.scale;
        let mx = self.last_mouse.0;
        let my = self.last_mouse.1;
        let pad = sc(0.0, s);

        let hov = mx >= x && mx < x + w && my >= y && my < y + h && !cv.y_clipped(my);
        let focused = self.focused_hit.and_then(|fi| self.hits.get(fi)).is_some_and(|hb| {
            matches!(hb.action, HitAction::DragSlider { target: t, .. } if t == target)
                || hb.action == HitAction::ResetSingleSlider(target)
        });
        if hov {
            fill_round(cv, x - sc(8.0, s), y + 1, w + sc(12.0, s), h - 2, sc(8.0, s) as f32, [255, 255, 255, 8]);
        }

        let label_w = sc(160.0, s);
        let rst_w = sc(28.0, s);
        let val_w = sc(64.0, s);
        let track_x0 = x + pad + label_w;
        let track_x1 = (x + w - pad - rst_w - val_w - sc(8.0, s)).max(track_x0 + sc(60.0, s));
        let track_w = track_x1 - track_x0;
        let mid_y = y + h / 2;

        draw_text_clipped(cv, &fonts.body, x + pad, baseline_center(y, h, &fonts.body), label_w - sc(12.0, s), label, TEXT_PRI);

        let tr_h = sc(3.0, s).max(2);
        fill_round(cv, track_x0, mid_y - tr_h / 2, track_w, tr_h, tr_h as f32 / 2.0, [255, 255, 255, 28]);

        let span = (max_v - min_v).max(0.001);
        let t = ((val - min_v) / span).clamp(0.0, 1.0);
        let zero_t = ((0.0 - min_v) / span).clamp(0.0, 1.0);
        let fill_a = track_x0 + (zero_t.min(t) * track_w as f32).round() as i32;
        let fill_b = track_x0 + (zero_t.max(t) * track_w as f32).round() as i32;
        if min_v < 0.0 && max_v > 0.0 {
            let zx = track_x0 + (zero_t * track_w as f32).round() as i32;
            fill_rect(cv, zx, mid_y - sc(5.0, s), 1, sc(10.0, s), [255, 255, 255, 50]);
            if fill_b > fill_a {
                fill_round(cv, fill_a, mid_y - tr_h / 2, fill_b - fill_a, tr_h, tr_h as f32 / 2.0, RED);
            }
        } else {
            let fw = (t * track_w as f32).round() as i32;
            if fw > 0 {
                fill_round(cv, track_x0, mid_y - tr_h / 2, fw, tr_h, tr_h as f32 / 2.0, RED);
            }
        }

        let kx = track_x0 + (t * track_w as f32).round() as i32;
        let kr = if hov || focused { sc(8.0, s) as f32 } else { sc(7.0, s) as f32 };
        fill_circle(cv, kx as f32, mid_y as f32 + 1.0, kr + 1.0, [0, 0, 0, 70]);
        fill_circle(cv, kx as f32, mid_y as f32, kr, TEXT_PRI);

        self.hits.push(HitBox {
            x0: track_x0 - sc(6.0, s),
            y0: y + 2,
            x1: track_x1 + sc(6.0, s),
            y1: y + h - 2,
            action: HitAction::DragSlider { target, x0: track_x0, x1: track_x1 },
        });

        let val_str = if unit == "cm" {
            format!("{:+.1} cm", val)
        } else if min_v >= 0.0 {
            format!("{:.0}%", val)
        } else {
            format!("{:+.0}%", val)
        };
        let changed = (val - if min_v >= 100.0 { 100.0 } else { 0.0 }).abs() > 0.05;
        draw_text_right(cv, &fonts.small, track_x1 + sc(10.0, s) + val_w, baseline_center(y, h, &fonts.small), &val_str, if changed { TEXT_PRI } else { TEXT_MUTED });

        // Reset: a subtle icon, shown while the row is hovered or focused.
        let rx = x + w - pad - rst_w;
        let ry = y + (h - rst_w) / 2;
        let rhov = mx >= rx && mx < rx + rst_w && my >= ry && my < ry + rst_w;
        if hov || focused || rhov {
            if rhov {
                fill_round(cv, rx, ry, rst_w, rst_w, rst_w as f32 / 2.0, BG_HOVER);
            }
            draw_glyph(cv, Glyph::Reset, (rx + rst_w / 2) as f32, (ry + rst_w / 2) as f32, sc(14.0, s) as f32, if rhov { TEXT_PRI } else { TEXT_MUTED });
        }
        self.hits.push(HitBox { x0: rx, y0: ry, x1: rx + rst_w, y1: ry + rst_w, action: HitAction::ResetSingleSlider(target) });
    }

    pub fn paint_body_page(&mut self, cv: &mut Canvas, x: i32, y: i32, w: i32, h: i32, fonts: &StudioFonts) {
        let s = fonts.scale;
        let mx = self.last_mouse.0;
        let my = self.last_mouse.1;
        let top_h = sc(30.0, s);

        // Subtab row: Body Morphs (36) | Height & Fit | Presets  + Save / Cancel
        let mut bx = x;
        for (st, lbl, bw) in [
            (SliderSubTab::Body, "Body morphs", sc(104.0, s)),
            (SliderSubTab::HeightAndFit, "Height & Fit", sc(96.0, s)),
            (SliderSubTab::Stats, "Stats", sc(58.0, s)),
            (SliderSubTab::Presets, "Presets", sc(72.0, s)),
        ] {
            let act = self.slider_subtab == st;
            let used = draw_underline_tab(
                cv, &mut self.hits, &fonts.body, bx, y, top_h + sc(6.0, s), lbl, act,
                mx >= bx && mx < bx + bw && my >= y && my < y + top_h,
                s, HitAction::SelectSliderSubTab(st),
            );
            bx += used + sc(24.0, s);
        }

        // Right-aligned Save / Cancel / Reset
        let save_w = sc(68.0, s);
        let cancel_w = sc(68.0, s);
        let reset_w = sc(64.0, s);
        let mut rx = x + w - save_w;
        draw_button(
            cv, &mut self.hits, &fonts.small, rx, y, save_w, top_h, "Save", self.sliders_dirty,
            mx >= rx && mx < rx + save_w && my >= y && my < y + top_h,
            HitAction::SaveSliders,
        );
        rx -= cancel_w + sc(5.0, s);
        draw_quiet_button(
            cv, &mut self.hits, &fonts.small, rx, y, cancel_w, top_h, "Cancel",
            mx >= rx && mx < rx + cancel_w && my >= y && my < y + top_h, TEXT_SEC,
            HitAction::CancelSliders,
        );
        rx -= reset_w + sc(5.0, s);
        let rst_act = if self.slider_subtab == SliderSubTab::HeightAndFit {
            HitAction::ResetHeightAndFit
        } else {
            HitAction::ResetAllBodySliders
        };
        draw_quiet_button(
            cv, &mut self.hits, &fonts.small, rx, y, reset_w, top_h, "Reset",
            mx >= rx && mx < rx + reset_w && my >= y && my < y + top_h, TEXT_SEC,
            rst_act,
        );

        let mut cy = y + top_h + sc(8.0, s);

        match self.slider_subtab {
            SliderSubTab::Body => {
                // 6 real BodyGroup chips (Chest, Belly & Waist, Hips & Glutes, Legs, Arms & Shoulders, Back & Neck)
                let chip_h = sc(24.0, s);
                let mut cx = x;
                for (gi, grp) in BodyGroup::ALL.iter().enumerate() {
                    let lbl = grp.label();
                    let cw = fonts.small.measure(lbl) as i32 + sc(14.0, s);
                    if cx + cw > x + w && cx > x {
                        cx = x;
                        cy += chip_h + sc(5.0, s);
                    }
                    let act = self.body_group == gi;
                    let hov = mx >= cx && mx < cx + cw && my >= cy && my < cy + chip_h;
                    fill_round(cv, cx, cy, cw, chip_h, chip_h as f32 / 2.0, if act { [255, 255, 255, 28] } else if hov { [255, 255, 255, 14] } else { [0, 0, 0, 0] });
                    
                    cv.text(&fonts.small, cx + sc(7.0, s), baseline_center(cy, chip_h, &fonts.small), lbl, TEXT_PRI);
                    self.hits.push(HitBox { x0: cx, y0: cy, x1: cx + cw, y1: cy + chip_h, action: HitAction::SelectBodyGroup(gi) });
                    cx += cw + sc(5.0, s);
                }

                let list_y = cy + chip_h + sc(8.0, s);
                let list_h = (y + h - list_y).max(sc(80.0, s));
                                
                let active_grp = BodyGroup::ALL[self.body_group.min(BodyGroup::ALL.len() - 1)];
                let lo = self.state.admin.slider_limits.body_min_pct;
                let hi = self.state.admin.slider_limits.body_max_pct;
                let row_h = sc(40.0, s);
                let group_ctrls: Vec<(usize, _)> = BODY_CONTROLS
                    .iter()
                    .enumerate()
                    .filter(|(_, c)| c.group == active_grp)
                    .collect();
                let visible = ((list_h - sc(8.0, s)) / row_h).max(1) as usize;
                self.last_list_total = group_ctrls.len();
                self.last_list_visible = visible;
                let sv = self.begin_scroll_list(cv, ListId::Sliders, group_ctrls.len(), row_h, list_y + sc(4.0, s), (list_h - sc(8.0, s)).max(row_h));
                let scroll = sv.first;
                for (slot, &(idx, ctrl)) in
                    group_ctrls.iter().skip(scroll).take(sv.count).enumerate()
                {
                    self.begin_list_row(scroll + slot);
                    let val = self.body_sliders_pct[idx];
                    let ry = sv.y(slot);
                    self.draw_slider_row(cv, x, ry, w, row_h, ctrl.label, val, lo, hi, "%", DragTarget::Body(idx), fonts);
                }
                self.end_list_rows();
                self.end_scroll_list(cv, &sv);
                draw_scrollbar(cv, x, list_y, w, list_h, group_ctrls.len(), &sv, s);
            }
            SliderSubTab::HeightAndFit => {
                let list_h = (y + h - cy).max(sc(80.0, s));
                                
                let row_h = sc(38.0, s);
                let mut ry = cy + sc(6.0, s);
                let h_max = self.state.admin.slider_limits.height_max_pct.min(HEIGHT_MAX_PCT);
                self.draw_slider_row(
                    cv, x, ry, w, row_h, "Character height",
                    self.height_pct, HEIGHT_MIN_PCT, h_max, "%",
                    DragTarget::Height, fonts,
                );
                ry += row_h + sc(6.0, s);
                fill_rect(cv, x, ry + sc(4.0, s), w, 1, HAIRLINE);
                cv.text(&fonts.small, x, ry + sc(28.0, s), "Clothes fit (cm)", TEXT_MUTED);
                ry += sc(36.0, s);

                let rem_h = (cy + list_h - ry).max(row_h);
                let visible = (rem_h / row_h).max(1) as usize;
                self.last_list_total = FIT_CONTROLS.len();
                self.last_list_visible = visible;
                let sv = self.begin_scroll_list(cv, ListId::Sliders, FIT_CONTROLS.len(), row_h, ry, rem_h);
                let scroll = sv.first;
                for (idx, ctrl) in FIT_CONTROLS.iter().enumerate().skip(scroll).take(sv.count) {
                    self.begin_list_row(idx);
                    let ry = sv.y(idx - scroll);
                    let val = self.fit_sliders_cm[idx];
                    self.draw_slider_row(
                        cv, x, ry, w, row_h, ctrl.label,
                        val, ctrl.min_cm, ctrl.max_cm, "cm",
                        DragTarget::Fit(idx), fonts,
                    );
                }
                self.end_list_rows();
                self.end_scroll_list(cv, &sv);
                draw_scrollbar(cv, x, sv.top, w, rem_h, FIT_CONTROLS.len(), &sv, s);
            }
            SliderSubTab::Stats => {
                let is_lucia = matches!(self.state.active_character, bodysor_core::state::CharacterId::Lucia);
                let status_txt = if !self.game_connected {
                    "Connect in-game to read & apply live GTA VI 1.0.2.1 stats"
                } else if self.stats_natives_ok || self.attr_natives_ok {
                    "Live GTA VI 1.0.2.1 Fitness & Character Attribute stats"
                } else {
                    "Waiting for GTA VI 1.0.2.1 stat natives (Jason / Lucia only)"
                };
                cv.text(&fonts.small, x, cy + sc(14.0, s), status_txt, TEXT_SEC);
                cy += sc(26.0, s);

                let row_h = sc(38.0, s);
                let stat_specs: [(&str, f32, f32, &str); 7] = [
                    ("Strength", 1.0, if is_lucia { 5.0 } else { 4.0 }, " lvl"),
                    ("Cardio / Stamina", 1.0, 4.0, " lvl"),
                    ("Focus", 1.0, 4.0, " lvl"),
                    ("Max Health", 0.0, 100.0, ""),
                    ("Max Stamina", 0.0, 100.0, ""),
                    ("Muscle Rank", 0.0, 100.0, ""),
                    ("Weight Rank", 0.0, 100.0, ""),
                ];
                for (idx, (lbl, min_v, max_v, unit)) in stat_specs.iter().enumerate() {
                    if cy + row_h > y + h - sc(74.0, s) {
                        break;
                    }
                    let val = self.player_stats[idx] as f32;
                    self.draw_slider_row(
                        cv,
                        x,
                        cy,
                        w,
                        row_h,
                        lbl,
                        val,
                        *min_v,
                        *max_v,
                        unit,
                        DragTarget::Stat(idx),
                        fonts,
                    );
                    cy += row_h + sc(4.0, s);
                }

                // Plainly mark GTA V-style stats that GTA VI 1.0.2.1 does not expose.
                let box_y = cy + sc(6.0, s);
                let box_h = sc(58.0, s);
                if box_y + box_h <= y + h {
                    fill_round(cv, x, box_y, w, box_h, sc(10.0, s) as f32, BG_CARD);
                    stroke_round(cv, x, box_y, w, box_h, sc(10.0, s) as f32, 1.0, BORDER);
                    cv.text(
                        &fonts.small,
                        x + sc(12.0, s),
                        box_y + sc(20.0, s),
                        "Not exposed in GTA VI 1.0.2.1 (unsupported on this build):",
                        AMBER,
                    );
                    cv.text(
                        &fonts.small,
                        x + sc(12.0, s),
                        box_y + sc(42.0, s),
                        "Driving, Flying, Shooting, Stealth, Lung Capacity",
                        TEXT_MUTED,
                    );
                }
            }
            SliderSubTab::Presets => {
                let list_h = (y + h - cy).max(sc(80.0, s));
                                
                let row_h = sc(58.0, s);
                let visible = ((list_h - sc(8.0, s)) / row_h).max(1) as usize;
                self.last_list_total = BODY_PRESETS.len();
                self.last_list_visible = visible;
                let sv = self.begin_scroll_list(cv, ListId::Sliders, BODY_PRESETS.len(), row_h, cy + sc(4.0, s), (list_h - sc(8.0, s)).max(row_h));
                let scroll = sv.first;
                let my = sv.mouse_y(my);
                for (pi, preset) in BODY_PRESETS.iter().enumerate().skip(scroll).take(sv.count) {
                    self.begin_list_row(pi);
                    let ry = sv.y(pi - scroll);
                    let hov = mx >= x && mx < x + w && my >= ry && my < ry + row_h;
                    fill_round(cv, x, ry + sc(3.0, s), w - sc(8.0, s), row_h - sc(6.0, s), sc(10.0, s) as f32, if hov { BG_HOVER } else { BG_SURFACE });
                    cv.text(&fonts.heading, x + sc(14.0, s), ry + sc(24.0, s), preset.name, TEXT_PRI);
                    draw_text_clipped(cv, &fonts.small, x + sc(14.0, s), ry + sc(43.0, s), w - sc(130.0, s), preset.description, TEXT_SEC);
                    let bw = sc(92.0, s);
                    let bh = sc(28.0, s);
                    let bx = x + w - sc(12.0, s) - bw;
                    let by = ry + sc(15.0, s);
                    draw_button(
                        cv, &mut self.hits, &fonts.small, bx, by, bw, bh, "Apply", true,
                        mx >= bx && mx < bx + bw && my >= by && my < by + bh,
                        HitAction::ApplyBodyPreset(pi),
                    );
                }
                self.end_list_rows();
                self.end_scroll_list(cv, &sv);
                draw_scrollbar(cv, x, cy, w, list_h, BODY_PRESETS.len(), &sv, s);
            }
        }
    }

    pub fn paint_face_page(&mut self, cv: &mut Canvas, x: i32, y: i32, w: i32, h: i32, fonts: &StudioFonts) {
        let s = fonts.scale;
        let mx = self.last_mouse.0;
        let my = self.last_mouse.1;
        let top_h = sc(30.0, s);

        // Subtab row: Face Morphs (30) | Facial Hair | Tattoos
        let mut bx = x;
        for (st, lbl, bw) in [
            (FaceSubTab::Morphs, "Face", sc(132.0, s)),
            (FaceSubTab::FacialHair, "Facial hair", sc(96.0, s)),
            (FaceSubTab::Tattoos, "Tattoos", sc(84.0, s)),
        ] {
            let act = self.face_subtab == st;
            let used = draw_underline_tab(
                cv, &mut self.hits, &fonts.body, bx, y, top_h + sc(6.0, s), lbl, act,
                mx >= bx && mx < bx + bw && my >= y && my < y + top_h,
                s, HitAction::SelectFaceSubTab(st),
            );
            bx += used + sc(24.0, s);
        }

        if self.face_subtab == FaceSubTab::Morphs {
            let save_w = sc(64.0, s);
            let cancel_w = sc(64.0, s);
            let reset_w = sc(60.0, s);
            let mut rx = x + w - save_w;
            draw_button(cv, &mut self.hits, &fonts.small, rx, y, save_w, top_h, "Save", self.sliders_dirty, mx >= rx && mx < rx + save_w && my >= y && my < y + top_h, HitAction::SaveSliders);
            rx -= cancel_w + sc(5.0, s);
            draw_quiet_button(cv, &mut self.hits, &fonts.small, rx, y, cancel_w, top_h, "Cancel", mx >= rx && mx < rx + cancel_w && my >= y && my < y + top_h, TEXT_SEC, HitAction::CancelSliders);
            rx -= reset_w + sc(5.0, s);
            draw_quiet_button(cv, &mut self.hits, &fonts.small, rx, y, reset_w, top_h, "Reset", mx >= rx && mx < rx + reset_w && my >= y && my < y + top_h, TEXT_SEC, HitAction::ResetAllFaceSliders);

            // 6 FaceSection chips
            let mut cy = y + top_h + sc(8.0, s);
            let chip_h = sc(24.0, s);
            let mut cx = x;
            for (si, sec) in FaceSection::ALL.iter().enumerate() {
                let lbl = sec.label();
                let cw = fonts.small.measure(lbl) as i32 + sc(14.0, s);
                if cx + cw > x + w && cx > x {
                    cx = x;
                    cy += chip_h + sc(5.0, s);
                }
                let act = self.face_section == si;
                let hov = mx >= cx && mx < cx + cw && my >= cy && my < cy + chip_h;
                fill_round(cv, cx, cy, cw, chip_h, chip_h as f32 / 2.0, if act { [255, 255, 255, 28] } else if hov { [255, 255, 255, 14] } else { [0, 0, 0, 0] });
                
                cv.text(&fonts.small, cx + sc(7.0, s), baseline_center(cy, chip_h, &fonts.small), lbl, TEXT_PRI);
                self.hits.push(HitBox { x0: cx, y0: cy, x1: cx + cw, y1: cy + chip_h, action: HitAction::SelectFaceSection(si) });
                cx += cw + sc(5.0, s);
            }

            let list_y = cy + chip_h + sc(8.0, s);
            let list_h = (y + h - list_y).max(sc(80.0, s));
                        
            let active_sec = FaceSection::ALL[self.face_section.min(FaceSection::ALL.len() - 1)];
            let lo = self.state.admin.slider_limits.face_min_pct;
            let hi = self.state.admin.slider_limits.face_max_pct;
            let row_h = sc(40.0, s);
            let sec_ctrls: Vec<(usize, _)> = FACE_CONTROLS
                .iter()
                .enumerate()
                .filter(|(_, c)| c.section == active_sec)
                .collect();
            let visible = ((list_h - sc(8.0, s)) / row_h).max(1) as usize;
            self.last_list_total = sec_ctrls.len();
            self.last_list_visible = visible;
            let sv = self.begin_scroll_list(cv, ListId::Sliders, sec_ctrls.len(), row_h, list_y + sc(4.0, s), (list_h - sc(8.0, s)).max(row_h));
            let scroll = sv.first;
            for (slot, &(idx, ctrl)) in sec_ctrls.iter().skip(scroll).take(sv.count).enumerate() {
                self.begin_list_row(scroll + slot);
                let val = self.face_sliders_pct[idx];
                let ry = sv.y(slot);
                self.draw_slider_row(cv, x, ry, w, row_h, ctrl.label, val, lo, hi, "%", DragTarget::Face(idx), fonts);
            }
            self.end_list_rows();
            self.end_scroll_list(cv, &sv);
            draw_scrollbar(cv, x, list_y, w, list_h, sec_ctrls.len(), &sv, s);
        } else {
            // Facial Hair or Tattoos: use the live catalog page right below the subtabs
            let sub_y = y + top_h + sc(8.0, s);
            let sub_h = (y + h - sub_y).max(sc(80.0, s));
            self.paint_catalog_page(cv, x, sub_y, w, sub_h, fonts);
        }
    }
}
