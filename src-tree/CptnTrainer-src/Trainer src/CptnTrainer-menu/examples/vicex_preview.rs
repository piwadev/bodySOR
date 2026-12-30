use cptn_trainer_menu::model::{Input, Right, Value, View};
use cptn_trainer_menu::vicex::{self, Theme};
use cptn_trainer_menu::{App, overlay::Painter, system_fonts};
use std::path::Path;

struct Img {
    w: usize,
    h: usize,
    px: Vec<u8>,
}

impl Img {
    fn new(w: usize, h: usize) -> Self {
        let mut px = vec![0u8; w * h * 4];
        // Subtle dark graphite-slate studio backdrop with faint teal-blue vignette
        for y in 0..h {
            let fy = y as f32 / h.max(1) as f32;
            for x in 0..w {
                let fx = x as f32 / w.max(1) as f32;
                let dx = fx - 0.5;
                let dy = fy - 0.35;
                let glow = (1.0 - (dx * dx * 2.2 + dy * dy * 2.8).sqrt()).clamp(0.0, 1.0);
                let r = (10.0 + glow * 8.0) as u8;
                let g = (14.0 + glow * 22.0) as u8;
                let b = (20.0 + glow * 30.0) as u8;
                let o = (y * w + x) * 4;
                px[o] = r;
                px[o + 1] = g;
                px[o + 2] = b;
                px[o + 3] = 255;
            }
        }
        Self { w, h, px }
    }

    fn blit_rgba(&mut self, dx: i32, dy: i32, sw: usize, sh: usize, src: &[u8]) {
        for sy in 0..sh {
            let ty = dy + sy as i32;
            if ty < 0 || ty >= self.h as i32 {
                continue;
            }
            for sx in 0..sw {
                let tx = dx + sx as i32;
                if tx < 0 || tx >= self.w as i32 {
                    continue;
                }
                let so = (sy * sw + sx) * 4;
                let sa = src[so + 3] as u32;
                if sa == 0 {
                    continue;
                }
                let to = (ty as usize * self.w + tx as usize) * 4;
                if sa == 255 {
                    self.px[to..to + 4].copy_from_slice(&src[so..so + 4]);
                } else {
                    let inv = 255 - sa;
                    for ch in 0..3 {
                        let out = src[so + ch] as u32 + (self.px[to + ch] as u32 * inv + 127) / 255;
                        self.px[to + ch] = out.min(255) as u8;
                    }
                    self.px[to + 3] = 255;
                }
            }
        }
    }

    fn save(&self, path: &str) {
        if let Some(p) = Path::new(path).parent() {
            let _ = std::fs::create_dir_all(p);
        }
        let png = cptn_trainer_menu::png::encode(self.w as u32, self.h as u32, 4, self.w * 4, &self.px);
        std::fs::write(path, png).expect("write png");
        println!("wrote {path} ({}x{})", self.w, self.h);
    }
}

fn render_sheet(out: &str, panels: &[cptn_trainer_menu::paint::Layers]) {
    let gap = 28usize;
    let margin = 36usize;
    let max_h = panels.iter().map(|l| l.height as usize).max().unwrap_or(0);
    let total_w: usize = panels.iter().map(|l| l.width as usize).sum::<usize>()
        + gap * panels.len().saturating_sub(1)
        + margin * 2;
    let total_h = max_h + margin * 2;
    let mut img = Img::new(total_w, total_h);
    let mut x = margin as i32;
    for l in panels {
        img.blit_rgba(x, margin as i32, l.width as usize, l.height as usize, &l.normal);
        x += l.width as i32 + gap as i32;
    }
    img.save(out);
}

fn select_row(app: &mut App, target_id: &str) {
    for _ in 0..32 {
        let v = app.menu.view(&app.backend);
        if v.rows.get(v.highlight).is_some_and(|r| r.id == target_id) {
            return;
        }
        app.handle(Input::Down);
    }
}

/// Preview-only helper: mark game actions as available and flip specified toggles ON
/// so previews show active glow, live status chip, and realistic in-game states.
fn live_preview_view(mut view: View, on_indices: &[usize], active_total: usize) -> View {
    for (i, r) in view.rows.iter_mut().enumerate() {
        r.enabled = true;
        if on_indices.contains(&i) {
            if matches!(r.right, Right::Toggle(_)) {
                r.right = Right::Toggle(true);
            }
        }
    }
    if view.footer_warns && view.footer.to_ascii_lowercase().contains("not available") {
        view.footer_warns = false;
        view.footer = view
            .rows
            .get(view.highlight)
            .map(|r| r.help.clone())
            .filter(|h| !h.trim().is_empty())
            .unwrap_or_default();
    }
    view.active_count = active_total;
    view
}

fn paint_theme(view: &View, painter: &mut Painter, scale: f32, theme: &Theme) -> cptn_trainer_menu::paint::Layers {
    vicex::set_theme_for_preview(theme.clone());
    vicex::paint_with(view, painter, scale, theme, 0).expect("paint")
}

fn main() {
    let out_dir = std::env::args()
        .nth(1)
        .unwrap_or_else(|| "/workspace/vicex-trainer/preview/v0.02b".into());
    let scale = 1.0f32;
    let mut painter = Painter::new(system_fonts());
    let _ = vicex::theme_set("visesor.reset", Value::None);
    let t_default = Theme::visesor();

    // 1. Overview: Player, Vehicle, World (with realistic active toggles & status chip)
    let mut app_player = App::new(system_fonts());
    app_player.handle(Input::Toggle);
    app_player.menu.mouse_category(0, &mut app_player.backend);
    let v_player = live_preview_view(app_player.menu.view(&app_player.backend), &[0, 1, 4], 5);
    let p_player = paint_theme(&v_player, &mut painter, scale, &t_default);

    let mut app_veh = App::new(system_fonts());
    app_veh.handle(Input::Toggle);
    app_veh.menu.mouse_category(1, &mut app_veh.backend);
    for _ in 0..3 { app_veh.handle(Input::Down); }
    let v_veh = live_preview_view(app_veh.menu.view(&app_veh.backend), &[2, 3], 5);
    let p_veh = paint_theme(&v_veh, &mut painter, scale, &t_default);

    let mut app_world = App::new(system_fonts());
    app_world.handle(Input::Toggle);
    app_world.menu.mouse_category(5, &mut app_world.backend);
    for _ in 0..3 { app_world.handle(Input::Down); }
    let v_world = live_preview_view(app_world.menu.view(&app_world.backend), &[3, 5], 5);
    let p_world = paint_theme(&v_world, &mut painter, scale, &t_default);

    render_sheet(&format!("{out_dir}/overview.png"), &[p_player, p_veh, p_world]);

    // 2. Submenu: Wanted level stepper + Spawn vehicle submenu
    let mut app_w = App::new(system_fonts());
    app_w.handle(Input::Toggle);
    app_w.menu.mouse_category(0, &mut app_w.backend);
    app_w.handle(Input::Down);
    app_w.handle(Input::Down);
    let mut vw = live_preview_view(app_w.menu.view(&app_w.backend), &[0, 1], 3);
    if let Some(r) = vw.rows.get_mut(2) {
        r.right = Right::Value("3 stars".into());
    }
    let p_wanted = paint_theme(&vw, &mut painter, scale, &t_default);

    let mut app_sub = App::new(system_fonts());
    app_sub.handle(Input::Toggle);
    app_sub.menu.mouse_category(1, &mut app_sub.backend);
    let vv = app_sub.menu.view(&app_sub.backend);
    if let Some(srow) = vv.rows.iter().find(|r| matches!(r.right, Right::Submenu)) {
        let sid = srow.id;
        select_row(&mut app_sub, sid);
        app_sub.handle(Input::Select);
        app_sub.handle(Input::Down);
    }
    let v_sub = live_preview_view(app_sub.menu.view(&app_sub.backend), &[], 3);
    let p_sub = paint_theme(&v_sub, &mut painter, scale, &t_default);
    render_sheet(&format!("{out_dir}/submenu.png"), &[p_wanted, p_sub]);

    // 2b. Vehicle Spawner: Spawn inside vehicle toggle + Vehicle preview card (Cars)
    let mut app_sp = App::new(system_fonts());
    app_sp.handle(Input::Toggle);
    app_sp.menu.mouse_category(1, &mut app_sp.backend);
    select_row(&mut app_sp, "go.spawn");
    app_sp.handle(Input::Select);
    select_row(&mut app_sp, "spawn.inside");
    let v_sp_root = live_preview_view(app_sp.menu.view(&app_sp.backend), &[1], 4);
    let p_sp_root = paint_theme(&v_sp_root, &mut painter, scale, &t_default);

    // Enter Cars -> Supercars and highlight a real vehicle to show the Vehicle Preview Card
    select_row(&mut app_sp, "go.spawn_cars");
    app_sp.handle(Input::Select);
    for _ in 0..3 { app_sp.handle(Input::Down); }
    app_sp.handle(Input::Select);
    app_sp.handle(Input::Down);
    let v_sp_car = live_preview_view(app_sp.menu.view(&app_sp.backend), &[], 4);
    let p_sp_car = paint_theme(&v_sp_car, &mut painter, scale, &t_default);
    render_sheet(&format!("{out_dir}/spawner.png"), &[p_sp_root, p_sp_car]);

    // 2c. Weapons preview: Assault Rifles (matched image) + Equipment (Binoculars placeholder)
    {
        let mut app_w1 = App::new(system_fonts());
        app_w1.handle(Input::Toggle);
        app_w1.menu.mouse_category(3, &mut app_w1.backend); // Weapons
        // Open Give Weapon -> Assault Rifles (cat 4)
        let vw0 = app_w1.menu.view(&app_w1.backend);
        if let Some(give_row) = vw0.rows.iter().find(|r| r.id == "go.weapons" || r.label.contains("Give")) {
            let gid = give_row.id;
            select_row(&mut app_w1, gid);
            app_w1.handle(Input::Select);
        }
        // Highlight Assault Rifles (index 4) and open
        for _ in 0..4 { app_w1.handle(Input::Down); }
        app_w1.handle(Input::Select);
        // Move to Kozlov KZ-59 (matched image)
        for _ in 0..4 { app_w1.handle(Input::Down); }
        let v_w1 = live_preview_view(app_w1.menu.view(&app_w1.backend), &[], 4);
        let p_w1 = paint_theme(&v_w1, &mut painter, scale, &t_default);

        // Equipment -> Binoculars (icon placeholder)
        let mut app_w2 = App::new(system_fonts());
        app_w2.handle(Input::Toggle);
        app_w2.menu.mouse_category(3, &mut app_w2.backend);
        let vw2 = app_w2.menu.view(&app_w2.backend);
        if let Some(give_row) = vw2.rows.iter().find(|r| r.id == "go.weapons" || r.label.contains("Give")) {
            let gid = give_row.id;
            select_row(&mut app_w2, gid);
            app_w2.handle(Input::Select);
        }
        for _ in 0..13 { app_w2.handle(Input::Down); }
        app_w2.handle(Input::Select);
        let v_w2 = live_preview_view(app_w2.menu.view(&app_w2.backend), &[], 4);
        let p_w2 = paint_theme(&v_w2, &mut painter, scale, &t_default);
        render_sheet(&format!("{out_dir}/weapons.png"), &[p_w1, p_w2]);
    }

    // 2d. Mod Shop preview: populate realistic inspected vehicle state -> Root + Body group
    {
        use std::sync::atomic::Ordering;
        {
            let mut car = cptn_trainer_menu::vehshop::SHARED.lock().unwrap();
            car.vehicle = [1, 1];
            car.readable = true;
            car.why = "";
            car.model = 0xE72C_8698_3FEF_4C16; // lowline
            car.slots = vec![
                0x1324_C9DA, // Engine (perf)
                0x3A25_339A, // Brakes (perf)
                0xE7A4_B1F5, // Front Bumper (body, short)
                0x8CB8_1681, // Spoiler (body, short)
                0x8011_6E55, // Exhaust (body, short)
                0x5FBD_8E4D, // Rims (wheels, long -> 20 items)
            ];
            car.parts = vec![
                vec![0x0030_4A04, 0x003B_B86C],
                vec![0x0025_DEA7, 0x005F_9FBC],
                vec![0x004C_E24C, 0x0011_C240, 0x0059_8AF3],
                vec![0x0014_AB88, 0x0077_B6A6, 0x0015_87F2, 0x002E_D1BC],
                vec![0x0025_DEA7, 0x005F_9FBC],
                (0..20).map(|i| 0x0002_2AE1 + i).collect(),
            ];
            car.fitted = vec![0x003B_B86C, 0, 0x004C_E24C, 0x0077_B6A6, 0, 0x0002_2AE3];
            car.own_parts = car.parts.clone();
            car.catalog_paints = true;
        }
        cptn_trainer_menu::vehshop::STOCK_CHANGED.store(3, Ordering::Relaxed);
        cptn_trainer_menu::vehshop::CAN_UNDO_RANDOM.store(true, Ordering::Relaxed);

        let mut app_ms = App::new(system_fonts());
        app_ms.handle(Input::Toggle);
        app_ms.menu.mouse_category(1, &mut app_ms.backend); // Vehicle
        select_row(&mut app_ms, "go.vshop");
        app_ms.handle(Input::Select);
        let v_ms_root = live_preview_view(app_ms.menu.view(&app_ms.backend), &[], 4);
        let p_ms_root = paint_theme(&v_ms_root, &mut painter, scale, &t_default);

        // Open Body group to show inline Choice rows with "(k/N)"
        select_row(&mut app_ms, "go.vshop.group.3");
        app_ms.handle(Input::Select);
        app_ms.handle(Input::Down);
        let v_ms_body = live_preview_view(app_ms.menu.view(&app_ms.backend), &[], 4);
        let p_ms_body = paint_theme(&v_ms_body, &mut painter, scale, &t_default);
        render_sheet(&format!("{out_dir}/modshop.png"), &[p_ms_root, p_ms_body]);

        // 2e. Aimbot preview: Weapon -> Aimbot submenu + Teleport page
        {
            let mut app_ab = App::new(system_fonts());
            app_ab.handle(Input::Toggle);
            app_ab.menu.mouse_category(3, &mut app_ab.backend); // Weapon
            select_row(&mut app_ab, "go.wpn_aimbot");
            app_ab.handle(Input::Select);
            let v_ab = live_preview_view(app_ab.menu.view(&app_ab.backend), &[5, 6], 2);
            let p_ab = paint_theme(&v_ab, &mut painter, scale, &t_default);
            render_sheet(&format!("{out_dir}/aimbot.png"), &[p_ab]);

            let mut app_tp = App::new(system_fonts());
            app_tp.handle(Input::Toggle);
            app_tp.menu.mouse_category(4, &mut app_tp.backend); // Teleport
            let v_tp = live_preview_view(app_tp.menu.view(&app_tp.backend), &[], 2);
            let p_tp = paint_theme(&v_tp, &mut painter, scale, &t_default);
            render_sheet(&format!("{out_dir}/teleport.png"), &[p_tp]);
        }

        // Reset SHARED so nothing leaks
        *cptn_trainer_menu::vehshop::SHARED.lock().unwrap() = Default::default();
        cptn_trainer_menu::vehshop::STOCK_CHANGED.store(0, Ordering::Relaxed);
        cptn_trainer_menu::vehshop::CAN_UNDO_RANDOM.store(false, Ordering::Relaxed);
    }

    // 3. Display & Color Editor
    let mut app_disp = App::new(system_fonts());
    app_disp.handle(Input::Toggle);
    app_disp.menu.mouse_display();
    select_row(&mut app_disp, "visesor.preset");
    let v_disp = live_preview_view(app_disp.menu.view(&app_disp.backend), &[], 5);
    let p_disp = paint_theme(&v_disp, &mut painter, scale, &t_default);

    let mut app_col = App::new(system_fonts());
    app_col.handle(Input::Toggle);
    app_col.menu.mouse_display();
    select_row(&mut app_col, "go.visesor.accent");
    app_col.handle(Input::Select);
    let v_col = live_preview_view(app_col.menu.view(&app_col.backend), &[], 5);
    let p_col = paint_theme(&v_col, &mut painter, scale, &t_default);
    render_sheet(&format!("{out_dir}/display.png"), &[p_disp, p_col]);

    // 4. Alternate Themes (Black & Red, Sunset Amber, Cyber Pink)
    let t_red = Theme::from_preset(3);
    let t_amber = Theme::from_preset(4);
    let t_pink = Theme::from_preset(5);
    let p_red = paint_theme(&v_player, &mut painter, scale, &t_red);
    let p_amber = paint_theme(&v_veh, &mut painter, scale, &t_amber);
    let p_pink = paint_theme(&v_world, &mut painter, scale, &t_pink);
    render_sheet(&format!("{out_dir}/theme_alt.png"), &[p_red, p_amber, p_pink]);

    // 5. Keybinds preview: (a) Player page with bound keycaps, (b) Capture modal overlay, (c) SYSTEM -> Keybinds page
    {
        use cptn_trainer_menu::keybinds::{self, KeyChord, VK_XBUTTON1};
        let _ = keybinds::clear_all();

        let mut app_kb = App::new(system_fonts());
        app_kb.handle(Input::Toggle);
        app_kb.menu.mouse_category(0, &mut app_kb.backend);
        let vp_ids: Vec<&'static str> = app_kb.menu.view(&app_kb.backend).rows.iter().map(|r| r.id).collect();
        if let Some(&id0) = vp_ids.first() { let _ = keybinds::assign(id0, KeyChord::single(0x74), true); }
        if let Some(&id3) = vp_ids.get(3) { let _ = keybinds::assign(id3, KeyChord::single(VK_XBUTTON1), true); }
        if let Some(&id4) = vp_ids.get(4) { let _ = keybinds::assign(id4, KeyChord::new(b'N', true, false, false), true); }

        app_kb.menu.mouse_category(1, &mut app_kb.backend);
        let vv_ids: Vec<&'static str> = app_kb.menu.view(&app_kb.backend).rows.iter().map(|r| r.id).collect();
        if let Some(&vid) = vv_ids.get(4) { let _ = keybinds::assign(vid, KeyChord::new(b'R', false, false, true), true); }

        // (a) Player page showing bound keycaps on rows + [B: F5] pill in detail strip
        app_kb.menu.mouse_category(0, &mut app_kb.backend);
        let v_kb1 = live_preview_view(app_kb.menu.view(&app_kb.backend), &[0, 4], 4);
        let p_kb1 = paint_theme(&v_kb1, &mut painter, scale, &t_default);

        // (b) Capture prompt overlay (showing conflict warning + Replace/Cancel)
        let mut v_kb2 = v_kb1.clone();
        v_kb2.bind_capture = Some(cptn_trainer_menu::model::BindCaptureView {
            target_label: "Noclip".into(),
            current_bind: Some("Ctrl+N".into()),
            is_open_key: false,
            pending_label: None,
            conflict: Some("F5 is already bound to God mode. Clear or rebind God mode first.".into()),
        });
        let p_kb2 = paint_theme(&v_kb2, &mut painter, scale, &t_default);

        // (c) Keybinds management page in SYSTEM group
        app_kb.menu.mouse_keybinds();
        let v_kb3 = live_preview_view(app_kb.menu.view(&app_kb.backend), &[0, 1, 4, 6], 4);
        let p_kb3 = paint_theme(&v_kb3, &mut painter, scale, &t_default);

        render_sheet(&format!("{out_dir}/keybinds.png"), &[p_kb1, p_kb2, p_kb3]);
        let _ = keybinds::clear_all();
    }

    // 6. Performance Overlay preview (/workspace/vicex-trainer/preview/v0.02b/perf.png)
    // Example values in the preview only!
    {
        use cptn_trainer_menu::perf_hud::{self, Config, Snapshot};
        let mut graph = Vec::with_capacity(60);
        for i in 0..60 {
            let wave = ((i as f32 * 0.35).sin() * 1.4) + ((i as f32 * 0.13).cos() * 0.8);
            let spike = if i == 24 { 14.5 } else if i == 47 { 9.2 } else { 0.0 };
            graph.push((11.4 + wave + spike).max(6.0));
        }
        let snap_sim = Snapshot {
            output_fps: None,
            base_fps: Some(88.0),
            frame_ms: Some(11.4),
            avg_fps: Some(86.0),
            low_1pct_fps: Some(61.0),
            graph_ms: graph.clone(),
            cpu_pct: Some(38.0),
            ram_used_gb: Some(14.6),
            ram_total_gb: Some(32.0),
            gpu_pct: Some(84.0),
            vram_used_gb: Some(8.4),
            vram_total_gb: Some(12.0),
            framegen: None,
        };
        let cfg_full = Config {
            enabled: true,
            corner: 0,
            scale: 1.25,
            opacity: 94,
            ..Config::default()
        };
        let cfg_compact = Config {
            enabled: true,
            corner: 0,
            scale: 1.25,
            opacity: 94,
            show_cpu: false,
            show_ram: false,
            ..Config::default()
        };
        let mut hud_painter = cptn_trainer_menu::overlay::Painter::new(system_fonts());
        let mut cmds_full = Vec::new();
        perf_hud::draw_snapshot(&mut cmds_full, 400.0, 420.0, &cfg_full, &snap_sim);
        let p_full = hud_painter.paint(&cmds_full, 1.0).expect("full perf hud");

        let mut cmds_compact = Vec::new();
        perf_hud::draw_snapshot(&mut cmds_compact, 400.0, 420.0, &cfg_compact, &snap_sim);
        let p_compact = hud_painter.paint(&cmds_compact, 1.0).expect("compact perf hud");

        render_sheet(&format!("{out_dir}/perf.png"), &[p_full.layers, p_compact.layers]);
    }

    // v0.06: cleaned World page with skeleton options, and Aimbot page with the FOV circle row.
    {
        let mut app = App::new(system_fonts());
        app.handle(Input::Toggle);
        app.menu.mouse_category(5, &mut app.backend);
        select_row(&mut app, "display.skeleton");
        let v = live_preview_view(app.menu.view(&app.backend), &[], 3);
        let panel = paint_theme(&v, &mut painter, scale, &t_default);

        let mut app2 = App::new(system_fonts());
        app2.handle(Input::Toggle);
        app2.menu.mouse_category(3, &mut app2.backend);
        select_row(&mut app2, "go.wpn_aimbot");
        app2.handle(Input::Select);
        select_row(&mut app2, "weapons.aimbot_circle");
        let v2 = live_preview_view(app2.menu.view(&app2.backend), &[7], 2);
        let panel2 = paint_theme(&v2, &mut painter, scale, &t_default);
        render_sheet(&format!("{out_dir}/menu-clean.png"), &[panel, panel2]);
    }

    // v0.06: FOV circle and skeleton ESP drawn by the same overlay code.
    {
        use cptn_trainer_menu::skeleton::{self, Camera, Figure};
        let cam = Camera {
            pos: [0.0, 0.0, 1.6],
            right: [1.0, 0.0, 0.0],
            fwd: [0.0, 1.0, 0.0],
            up: [0.0, 0.0, 1.0],
            fov_deg: 50.0,
            aspect: 16.0 / 9.0,
        };
        let person = |x: f32, y: f32, target: bool| -> Figure {
            let z = 0.0;
            let pts = [
                [x, y, z + 0.72],
                [x, y, z + 0.55],
                [x, y, z + 0.28],
                [x, y, z + 0.02],
                [x - 0.18, y, z + 0.50],
                [x - 0.32, y, z + 0.22],
                [x - 0.38, y, z - 0.02],
                [x + 0.18, y, z + 0.50],
                [x + 0.32, y, z + 0.22],
                [x + 0.38, y, z - 0.02],
                [x - 0.10, y, z - 0.05],
                [x - 0.12, y, z - 0.48],
                [x - 0.12, y, z - 0.92],
                [x + 0.10, y, z - 0.05],
                [x + 0.12, y, z - 0.48],
                [x + 0.12, y, z - 0.92],
            ];
            let bones: Vec<Option<[f32; 3]>> = pts.iter().map(|p| Some(*p)).collect();
            skeleton::build_figure([x, y, z], &bones, target).expect("preview skeleton")
        };
        skeleton::set_fov_circle(true);
        cptn_trainer_menu::aimbot::set_enabled(true);
        skeleton::set_skeleton_on(true);
        skeleton::publish(vec![
            person(-1.6, 8.0, false),
            person(0.3, 7.2, true),
            person(2.1, 9.0, false),
            skeleton::fallback_figure([3.6, 10.0, 0.0], false),
        ]);
        let mut cmds = Vec::new();
        skeleton::draw_with_camera(&mut cmds, &cam);
        let mut hud = Painter::new(system_fonts());
        let painted = hud.paint(&cmds, 1.0).expect("overlay");
        let mut img = Img::new(1920, 1080);
        // Dim street-like backdrop.
        for y in 0..1080 {
            for x in 0..1920 {
                let o = (y * 1920 + x) * 4;
                let road = y > 620;
                img.px[o] = if road { 38 } else { 72 };
                img.px[o + 1] = if road { 40 } else { 92 };
                img.px[o + 2] = if road { 46 } else { 110 };
            }
        }
        let (ox, oy) = painted.origin;
        let lw = painted.layers.width as usize;
        let lh = painted.layers.height as usize;
        let src = &painted.layers.normal;
        for sy in 0..lh {
            let ty = oy + sy as i32;
            if ty < 0 || ty >= 1080 { continue; }
            for sx in 0..lw {
                let tx = ox + sx as i32;
                if tx < 0 || tx >= 1920 { continue; }
                let so = (sy * lw + sx) * 4;
                let a = src[so + 3] as u32;
                if a == 0 { continue; }
                let to = (ty as usize * 1920 + tx as usize) * 4;
                for c in 0..3 {
                    let v = src[so + c] as u32 + img.px[to + c] as u32 * (255 - a) / 255;
                    img.px[to + c] = v.min(255) as u8;
                }
            }
        }
        img.save(&format!("{out_dir}/fov-skeleton.png"));
        skeleton::set_skeleton_on(false);
        skeleton::set_fov_circle(false);
        cptn_trainer_menu::aimbot::set_enabled(false);
    }
}
