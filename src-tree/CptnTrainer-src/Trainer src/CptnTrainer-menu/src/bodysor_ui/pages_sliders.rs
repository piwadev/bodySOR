//! Body Customization (36 real BodyShape morphs, Height 100%-125%, 8 Clothes Fit morphs, Presets)
//! and Face & Details (30 real Face bone morphs + Facial Hair & Tattoos catalog).

use bodysor_core::sliders::{
    BodyGroup, FaceSection, BODY_CONTROLS, BODY_PRESETS, FACE_CONTROLS, FIT_CONTROLS,
    HEIGHT_MAX_PCT, HEIGHT_MIN_PCT,
};

use crate::paint::Canvas;

use super::theme::*;
use super::BodySorStudio;

fn draw_scrollbar(cv: &mut Canvas, x: i32, y: i32, w: i32, h: i32, total: usize, visible: usize, offset: usize, s: f32) {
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
        let pad = sc(12.0, s);

        let hov = mx >= x && mx < x + w && my >= y && my < y + h;
        fill_rect(cv, x + 1, y + 1, w - 2, h - 2, if hov { BG_HOVER } else { BG_SURFACE });

        let label_w = sc(152.0, s);
        let rst_w = sc(28.0, s);
        let val_w = sc(62.0, s);
        let track_x0 = x + pad + label_w;
        let track_x1 = (x + w - pad - rst_w - val_w - sc(12.0, s)).max(track_x0 + sc(60.0, s));
        let track_w = track_x1 - track_x0;
        let mid_y = y + h / 2;

        draw_text_clipped(cv, &fonts.body, x + pad, baseline_center(y, h, &fonts.body), label_w - sc(8.0, s), label, TEXT_PRI);

        // Slider track
        let tr_h = sc(6.0, s).max(4);
        fill_rect(cv, track_x0, mid_y - tr_h / 2, track_w, tr_h, BG_ELEVATED);
        stroke_rect(cv, track_x0, mid_y - tr_h / 2, track_w, tr_h, BORDER);

        let span = (max_v - min_v).max(0.001);
        let t = ((val - min_v) / span).clamp(0.0, 1.0);
        let zero_t = ((0.0 - min_v) / span).clamp(0.0, 1.0);
        let fill_a = track_x0 + (zero_t.min(t) * track_w as f32).round() as i32;
        let fill_b = track_x0 + (zero_t.max(t) * track_w as f32).round() as i32;
        if min_v < 0.0 && max_v > 0.0 {
            let zx = track_x0 + (zero_t * track_w as f32).round() as i32;
            fill_rect(cv, zx, mid_y - tr_h, 1, tr_h * 2, TEXT_MUTED);
            fill_rect(cv, fill_a, mid_y - tr_h / 2, (fill_b - fill_a).max(1), tr_h, RED);
        } else {
            fill_rect(cv, track_x0, mid_y - tr_h / 2, (t * track_w as f32).round() as i32, tr_h, RED);
        }

        // Thumb knob
        let kx = track_x0 + (t * track_w as f32).round() as i32;
        let kw = sc(10.0, s).max(8);
        let kh = sc(16.0, s).max(12);
        fill_rect(cv, kx - kw / 2, mid_y - kh / 2, kw, kh, TEXT_PRI);
        stroke_rect(cv, kx - kw / 2, mid_y - kh / 2, kw, kh, RED_BRIGHT);

        // Hit box for dragging
        self.hits.push(HitBox {
            x0: track_x0 - sc(6.0, s),
            y0: y + 2,
            x1: track_x1 + sc(6.0, s),
            y1: y + h - 2,
            action: HitAction::DragSlider { target, x0: track_x0, x1: track_x1 },
        });

        // Numeric value
        let val_str = if unit == "cm" {
            format!("{:+.1}cm", val)
        } else if min_v >= 0.0 {
            format!("{:.0}%", val)
        } else {
            format!("{:+.0}%", val)
        };
        let vx = track_x1 + sc(10.0, s);
        let vcol = if (val - if min_v >= 100.0 { 100.0 } else { 0.0 }).abs() > 0.05 { RED_BRIGHT } else { TEXT_SEC };
        cv.text(&fonts.small, vx, baseline_center(y, h, &fonts.small), &val_str, vcol);

        // Individual reset button
        let rx = x + w - pad - rst_w;
        let ry = y + (h - sc(22.0, s)) / 2;
        let rh = sc(22.0, s);
        let rhov = mx >= rx && mx < rx + rst_w && my >= ry && my < ry + rh;
        draw_button(cv, &mut self.hits, &fonts.small, rx, ry, rst_w, rh, "R", false, rhov, HitAction::ResetSingleSlider(target));
    }

    pub fn paint_body_page(&mut self, cv: &mut Canvas, x: i32, y: i32, w: i32, h: i32, fonts: &StudioFonts) {
        let s = fonts.scale;
        let mx = self.last_mouse.0;
        let my = self.last_mouse.1;
        let top_h = sc(30.0, s);

        // Subtab row: Body Morphs (36) | Height & Fit | Presets  + Save / Cancel
        let mut bx = x;
        for (st, lbl, bw) in [
            (SliderSubTab::Body, "Body Morphs", sc(112.0, s)),
            (SliderSubTab::HeightAndFit, "Height & Fit", sc(106.0, s)),
            (SliderSubTab::Presets, "Presets", sc(82.0, s)),
        ] {
            let act = self.slider_subtab == st;
            draw_button(
                cv, &mut self.hits, &fonts.small, bx, y, bw, top_h, lbl, act,
                mx >= bx && mx < bx + bw && my >= y && my < y + top_h,
                HitAction::SelectSliderSubTab(st),
            );
            bx += bw + sc(5.0, s);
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
        draw_button(
            cv, &mut self.hits, &fonts.small, rx, y, cancel_w, top_h, "Cancel", false,
            mx >= rx && mx < rx + cancel_w && my >= y && my < y + top_h,
            HitAction::CancelSliders,
        );
        rx -= reset_w + sc(5.0, s);
        let rst_act = if self.slider_subtab == SliderSubTab::HeightAndFit {
            HitAction::ResetHeightAndFit
        } else {
            HitAction::ResetAllBodySliders
        };
        draw_button(
            cv, &mut self.hits, &fonts.small, rx, y, reset_w, top_h, "Reset", false,
            mx >= rx && mx < rx + reset_w && my >= y && my < y + top_h,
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
                    fill_rect(cv, cx, cy, cw, chip_h, if act { RED } else if hov { BG_HOVER } else { BG_ELEVATED });
                    stroke_rect(cv, cx, cy, cw, chip_h, if act { RED_BRIGHT } else { BORDER });
                    cv.text(&fonts.small, cx + sc(7.0, s), baseline_center(cy, chip_h, &fonts.small), lbl, TEXT_PRI);
                    self.hits.push(HitBox { x0: cx, y0: cy, x1: cx + cw, y1: cy + chip_h, action: HitAction::SelectBodyGroup(gi) });
                    cx += cw + sc(5.0, s);
                }

                let list_y = cy + chip_h + sc(8.0, s);
                let list_h = (y + h - list_y).max(sc(80.0, s));
                fill_rect(cv, x, list_y, w, list_h, BG_SURFACE);
                stroke_rect(cv, x, list_y, w, list_h, BORDER);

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
                let scroll = self.slider_scroll.clamp(group_ctrls.len(), visible);
                let mut ry = list_y + sc(4.0, s);
                for (slot, &(idx, ctrl)) in
                    group_ctrls.iter().skip(scroll).take(visible).enumerate()
                {
                    self.begin_list_row(scroll + slot);
                    let val = self.body_sliders_pct[idx];
                    self.draw_slider_row(cv, x, ry, w, row_h, ctrl.label, val, lo, hi, "%", DragTarget::Body(idx), fonts);
                    ry += row_h;
                }
                self.end_list_rows();
                draw_scrollbar(
                    cv,
                    x,
                    list_y,
                    w,
                    list_h,
                    group_ctrls.len(),
                    visible,
                    scroll,
                    s,
                );
            }
            SliderSubTab::HeightAndFit => {
                let list_h = (y + h - cy).max(sc(80.0, s));
                fill_rect(cv, x, cy, w, list_h, BG_SURFACE);
                stroke_rect(cv, x, cy, w, list_h, BORDER);

                let row_h = sc(38.0, s);
                let mut ry = cy + sc(6.0, s);
                let h_max = self.state.admin.slider_limits.height_max_pct.min(HEIGHT_MAX_PCT);
                self.draw_slider_row(
                    cv, x, ry, w, row_h, "Character Height",
                    self.height_pct, HEIGHT_MIN_PCT, h_max, "%",
                    DragTarget::Height, fonts,
                );
                ry += row_h + sc(6.0, s);
                cv.text(&fonts.small, x + sc(12.0, s), ry, "CLOTHES FIT & AXIAL REACH (cm)", TEXT_MUTED);
                ry += sc(20.0, s);

                let rem_h = (cy + list_h - ry).max(row_h);
                let visible = (rem_h / row_h).max(1) as usize;
                self.last_list_total = FIT_CONTROLS.len();
                self.last_list_visible = visible;
                let scroll = self.slider_scroll.clamp(FIT_CONTROLS.len(), visible);
                for (idx, ctrl) in FIT_CONTROLS.iter().enumerate().skip(scroll).take(visible) {
                    self.begin_list_row(idx);
                    let val = self.fit_sliders_cm[idx];
                    self.draw_slider_row(
                        cv, x, ry, w, row_h, ctrl.label,
                        val, ctrl.min_cm, ctrl.max_cm, "cm",
                        DragTarget::Fit(idx), fonts,
                    );
                    ry += row_h;
                }
                draw_scrollbar(cv, x, cy, w, list_h, FIT_CONTROLS.len(), visible, scroll, s);
            }
            SliderSubTab::Presets => {
                let list_h = (y + h - cy).max(sc(80.0, s));
                fill_rect(cv, x, cy, w, list_h, BG_SURFACE);
                stroke_rect(cv, x, cy, w, list_h, BORDER);

                let row_h = sc(58.0, s);
                let visible = ((list_h - sc(8.0, s)) / row_h).max(1) as usize;
                self.last_list_total = BODY_PRESETS.len();
                self.last_list_visible = visible;
                let scroll = self.slider_scroll.clamp(BODY_PRESETS.len(), visible);
                let mut ry = cy + sc(4.0, s);
                for (pi, preset) in BODY_PRESETS.iter().enumerate().skip(scroll).take(visible) {
                    self.begin_list_row(pi);
                    let hov = mx >= x && mx < x + w && my >= ry && my < ry + row_h;
                    fill_rect(cv, x + 1, ry + 1, w - 2, row_h - 2, if hov { BG_HOVER } else { BG_SURFACE });
                    cv.text(&fonts.heading, x + sc(14.0, s), ry + sc(9.0, s), preset.name, TEXT_PRI);
                    draw_text_clipped(cv, &fonts.small, x + sc(14.0, s), ry + sc(32.0, s), w - sc(130.0, s), preset.description, TEXT_SEC);
                    let bw = sc(92.0, s);
                    let bh = sc(28.0, s);
                    let bx = x + w - sc(12.0, s) - bw;
                    let by = ry + sc(15.0, s);
                    draw_button(
                        cv, &mut self.hits, &fonts.small, bx, by, bw, bh, "Apply", true,
                        mx >= bx && mx < bx + bw && my >= by && my < by + bh,
                        HitAction::ApplyBodyPreset(pi),
                    );
                    ry += row_h;
                }
                draw_scrollbar(cv, x, cy, w, list_h, BODY_PRESETS.len(), visible, scroll, s);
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
            (FaceSubTab::Morphs, "Face Morphs (30)", sc(132.0, s)),
            (FaceSubTab::FacialHair, "Facial Hair", sc(96.0, s)),
            (FaceSubTab::Tattoos, "Tattoos", sc(84.0, s)),
        ] {
            let act = self.face_subtab == st;
            draw_button(
                cv, &mut self.hits, &fonts.small, bx, y, bw, top_h, lbl, act,
                mx >= bx && mx < bx + bw && my >= y && my < y + top_h,
                HitAction::SelectFaceSubTab(st),
            );
            bx += bw + sc(5.0, s);
        }

        if self.face_subtab == FaceSubTab::Morphs {
            let save_w = sc(64.0, s);
            let cancel_w = sc(64.0, s);
            let reset_w = sc(60.0, s);
            let mut rx = x + w - save_w;
            draw_button(cv, &mut self.hits, &fonts.small, rx, y, save_w, top_h, "Save", self.sliders_dirty, mx >= rx && mx < rx + save_w && my >= y && my < y + top_h, HitAction::SaveSliders);
            rx -= cancel_w + sc(5.0, s);
            draw_button(cv, &mut self.hits, &fonts.small, rx, y, cancel_w, top_h, "Cancel", false, mx >= rx && mx < rx + cancel_w && my >= y && my < y + top_h, HitAction::CancelSliders);
            rx -= reset_w + sc(5.0, s);
            draw_button(cv, &mut self.hits, &fonts.small, rx, y, reset_w, top_h, "Reset", false, mx >= rx && mx < rx + reset_w && my >= y && my < y + top_h, HitAction::ResetAllFaceSliders);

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
                fill_rect(cv, cx, cy, cw, chip_h, if act { RED } else if hov { BG_HOVER } else { BG_ELEVATED });
                stroke_rect(cv, cx, cy, cw, chip_h, if act { RED_BRIGHT } else { BORDER });
                cv.text(&fonts.small, cx + sc(7.0, s), baseline_center(cy, chip_h, &fonts.small), lbl, TEXT_PRI);
                self.hits.push(HitBox { x0: cx, y0: cy, x1: cx + cw, y1: cy + chip_h, action: HitAction::SelectFaceSection(si) });
                cx += cw + sc(5.0, s);
            }

            let list_y = cy + chip_h + sc(8.0, s);
            let list_h = (y + h - list_y).max(sc(80.0, s));
            fill_rect(cv, x, list_y, w, list_h, BG_SURFACE);
            stroke_rect(cv, x, list_y, w, list_h, BORDER);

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
            let scroll = self.slider_scroll.clamp(sec_ctrls.len(), visible);
            let mut ry = list_y + sc(4.0, s);
            for (slot, &(idx, ctrl)) in sec_ctrls.iter().skip(scroll).take(visible).enumerate() {
                self.begin_list_row(scroll + slot);
                let val = self.face_sliders_pct[idx];
                self.draw_slider_row(cv, x, ry, w, row_h, ctrl.label, val, lo, hi, "%", DragTarget::Face(idx), fonts);
                ry += row_h;
            }
            draw_scrollbar(cv, x, list_y, w, list_h, sec_ctrls.len(), visible, scroll, s);
        } else {
            // Facial Hair or Tattoos: use the live catalog page right below the subtabs
            let sub_y = y + top_h + sc(8.0, s);
            let sub_h = (y + h - sub_y).max(sc(80.0, s));
            self.paint_catalog_page(cv, x, sub_y, w, sub_h, fonts);
        }
    }
}
