mod assets;
mod gpu;
mod layer_shell;
mod pet;
mod render;
mod theme;
mod wayland_region;

use assets::AssetStore;
use gpu::GpuPresenter;
use pet::{PetEngine, PetPhase};
use render::{DockBtn, Renderer, UiState};
use theme::SystemThemeWatcher;
use std::env;
use std::fs::File;
use std::io::BufWriter;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::{Duration, Instant};
use tiny_skia::{Color, Pixmap};
use wayland_region::InputRegion;
use winit::application::ApplicationHandler;
use winit::dpi::LogicalSize;
use winit::event::{ElementState, MouseButton, MouseScrollDelta, WindowEvent};
use winit::event_loop::{ActiveEventLoop, ControlFlow, EventLoop};
use winit::keyboard::{Key, NamedKey};
use winit::window::{CursorIcon, Theme as WinitTheme, Window, WindowId, WindowLevel};

const COMPACT_W: f32 = 380.0;
const COMPACT_H: f32 = 300.0;

fn has_catalog(dir: &Path) -> bool {
    dir.join("catalog.tsv").is_file()
}

fn resolve_assets_dir(override_dir: Option<&str>) -> Option<PathBuf> {
    if let Some(d) = override_dir {
        let p = PathBuf::from(d);
        if has_catalog(&p) {
            return Some(p);
        }
    }
    if let Ok(exe) = env::current_exe() {
        if let Some(dir) = exe.parent() {
            for rel in [
                "assets",
                "../assets",
                "../../assets",
                "../share/stella/assets",
            ] {
                let p = dir.join(rel);
                if has_catalog(&p) {
                    return Some(p);
                }
            }
        }
    }
    if let Ok(xdg) = env::var("XDG_DATA_HOME") {
        if !xdg.is_empty() {
            let p = PathBuf::from(xdg).join("stella").join("assets");
            if has_catalog(&p) {
                return Some(p);
            }
        }
    }
    if let Ok(home) = env::var("HOME") {
        let p = PathBuf::from(home).join(".local/share/stella/assets");
        if has_catalog(&p) {
            return Some(p);
        }
    }
    let cwd = PathBuf::from("assets");
    if has_catalog(&cwd) {
        return Some(cwd);
    }
    None
}

fn save_pixmap_png(pm: &Pixmap, path: &Path) -> Result<(), String> {
    let file = File::create(path).map_err(|e| e.to_string())?;
    let mut enc = png::Encoder::new(BufWriter::new(file), pm.width(), pm.height());
    enc.set_color(png::ColorType::Rgba);
    enc.set_depth(png::BitDepth::Eight);
    let mut writer = enc.write_header().map_err(|e| e.to_string())?;
    let src = pm.data();
    let mut out = vec![0u8; src.len()];
    for i in (0..src.len()).step_by(4) {
        let a = src[i + 3];
        if a == 0 {
            continue;
        }
        let af = a as f32 / 255.0;
        out[i] = ((src[i] as f32 / af).min(255.0)) as u8;
        out[i + 1] = ((src[i + 1] as f32 / af).min(255.0)) as u8;
        out[i + 2] = ((src[i + 2] as f32 / af).min(255.0)) as u8;
        out[i + 3] = a;
    }
    writer.write_image_data(&out).map_err(|e| e.to_string())
}

fn render_preview_png(assets: &mut AssetStore, out_path: &Path) -> Result<(), String> {
    let cw = 480.0f32;
    let ch = 300.0f32;
    let dpr = 2.0f32;
    let mut pm = Pixmap::new((cw * 2.0 * dpr) as u32, (ch * 2.0 * dpr) as u32)
        .ok_or("Pixmap alloc failed")?;

    let mut light_p = tiny_skia::Paint::default();
    light_p.set_color(Color::from_rgba8(220, 226, 236, 255));
    pm.fill_rect(
        tiny_skia::Rect::from_xywh(0.0, 0.0, cw * 2.0 * dpr, ch * dpr).unwrap(),
        &light_p,
        tiny_skia::Transform::identity(),
        None,
    );
    let mut dark_p = tiny_skia::Paint::default();
    dark_p.set_color(Color::from_rgba8(34, 39, 49, 255));
    pm.fill_rect(
        tiny_skia::Rect::from_xywh(0.0, ch * dpr, cw * 2.0 * dpr, ch * dpr).unwrap(),
        &dark_p,
        tiny_skia::Transform::identity(),
        None,
    );

    let idx_clarisse = assets.find_by_dev("clarisse").unwrap_or(0);
    let idx_phiria = assets.find_by_dev("wind_oracle").unwrap_or(0);
    let idx_fox = assets.find_by_dev("fox_oracle").unwrap_or(0);
    let idx_marina = assets.find_by_dev("pirates_girl").unwrap_or(0);

    let mut renderer = Renderer::new();

    // Panel 1 (Top-Left, Light): Clarisse Pure Special Cut-in + Skill Banner (NO dialogue stacked!)
    {
        let mut g = PetEngine::new(assets, cw, ch);
        g.unit.char_idx = idx_clarisse;
        g.unit.x = cw * 0.5;
        g.unit.y = g.floor_y();
        assets.ensure_unit(idx_clarisse);
        g.play_special(assets);
        g.unit.phase = PetPhase::SpecialPose;
        g.unit.phase_t = 0.28;
        g.step(assets, 0.01, false);
        let ui = UiState::new();
        renderer.render_scene(&mut pm, assets, &g, &ui, false, dpr, (0.0, 0.0));
    }

    // Panel 2 (Top-Right, Light): Phiria skill_ready + Minimal Solo Dock with Auto-Rotate ON
    {
        let mut g = PetEngine::new(assets, cw, ch);
        g.unit.char_idx = idx_phiria;
        g.unit.x = cw * 0.5;
        g.unit.y = g.floor_y();
        g.speech.t = 0.0;
        g.auto_rotate = true;
        assets.ensure_unit(idx_phiria);
        g.play_skill_ready(assets);
        g.unit.phase_t = 0.25;
        let ui = UiState {
            hovered: true,
            dock_alpha: 1.0,
            hovered_dock: Some(DockBtn::AutoRotate),
            ..UiState::new()
        };
        renderer.render_scene(&mut pm, assets, &g, &ui, false, dpr, (cw, 0.0));
    }

    // Panel 3 (Bottom-Left, Dark): Expanded Translucent 2-Row Character Drawer below Pet + Dock
    {
        let mut g = PetEngine::new(assets, cw, ch);
        g.unit.char_idx = idx_clarisse;
        g.unit.x = cw * 0.5;
        g.unit.y = 82.0;
        g.speech.t = 0.0;
        g.favs[idx_clarisse] = true;
        g.favs[idx_marina] = true;
        assets.ensure_unit(idx_clarisse);
        let ui = UiState {
            hovered: true,
            dock_alpha: 1.0,
            picker_open: true,
            hovered_dock: Some(DockBtn::Char),
            ..UiState::new()
        };
        renderer.render_scene(&mut pm, assets, &g, &ui, true, dpr, (0.0, ch));
    }

    // Panel 4 (Bottom-Right, Dark): Inoho (fox_oracle) Left-Click Cheer + Curated Short Bubble
    {
        let mut g = PetEngine::new(assets, cw, ch);
        g.unit.char_idx = idx_fox;
        g.unit.x = cw * 0.5;
        g.unit.y = g.floor_y();
        assets.ensure_unit(idx_fox);
        g.poke_unit(assets);
        g.speech.t = 4.2;
        g.step(assets, 0.06, false);
        let ui = UiState::new();
        renderer.render_scene(&mut pm, assets, &g, &ui, true, dpr, (cw, ch));
    }

    save_pixmap_png(&pm, out_path)
}

struct App {
    assets: AssetStore,
    engine: PetEngine,
    ui: UiState,
    renderer: Renderer,
    state_path: PathBuf,
    theme_watcher: SystemThemeWatcher,

    window: Option<Arc<Window>>,
    gpu: Option<GpuPresenter>,
    wayland_reg: Option<InputRegion>,
    canvas: Option<Pixmap>,

    last_tick: Instant,
    cursor_pos: (f32, f32),
    press_pos: (f32, f32),
    pressing_left_unit: bool,
    dragging_move: bool,
    pressing_right_unit: bool,
    pressing_launch_btn: bool,
    dragging_aim: bool,
    last_click_time: Instant,
}

impl App {
    fn sync_sprite(&mut self) {
        self.assets.ensure_unit(self.engine.unit.char_idx);
    }

    fn save_now(&self) {
        self.engine.save_state(&self.assets, &self.state_path);
    }

    fn picker_max_page(&self) -> usize {
        let n = self
            .assets
            .filter(self.ui.picker_filter, &self.engine.favs, &self.ui.picker_search)
            .len();
        let page_size = Renderer::picker_page_size(&self.engine).max(1);
        ((n + page_size - 1) / page_size).saturating_sub(1)
    }

    fn update_input_region(&mut self) {
        let Some(win) = &self.window else { return };
        if let Some(wr) = &mut self.wayland_reg {
            let full_grab = self.pressing_left_unit
                || self.pressing_right_unit
                || self.pressing_launch_btn;
            if full_grab
                || (!self.engine.fullscreen_mode
                    && (self.ui.hovered
                        || self.ui.picker_open
                        || self.dragging_aim
                        || self.dragging_move))
            {
                let sz = win.inner_size().to_logical::<f32>(win.scale_factor());
                wr.set_rects(&[render::LogicalRect {
                    x: 0.0,
                    y: 0.0,
                    w: sz.width,
                    h: sz.height,
                }]);
            } else {
                let rects = self.renderer.interactive_rects(&self.engine, &self.ui);
                wr.set_rects(&rects);
            }
        }
    }

    fn toggle_window_mode(&mut self) {
        self.engine.fullscreen_mode = !self.engine.fullscreen_mode;
        if let Some(win) = &self.window {
            let sf = win.scale_factor();
            if self.engine.fullscreen_mode {
                if let Some(mon) = win.current_monitor().or_else(|| win.primary_monitor()) {
                    let sz = mon.size().to_logical::<f32>(sf);
                    let _ = win.request_inner_size(LogicalSize::new(sz.width, sz.height));
                    win.set_outer_position(mon.position());
                }
            } else {
                let _ = win.request_inner_size(LogicalSize::new(COMPACT_W, COMPACT_H));
            }
        }
        self.save_now();
    }

    fn redraw(&mut self) {
        let Some(win) = &self.window else { return };
        let phys = win.inner_size();
        if phys.width == 0 || phys.height == 0 {
            return;
        }
        let dpr = win.scale_factor() as f32;
        if self.canvas.as_ref().map(|p| (p.width(), p.height())) != Some((phys.width, phys.height))
        {
            self.canvas = Pixmap::new(phys.width, phys.height);
        }
        let Some(pm) = self.canvas.as_mut() else {
            return;
        };
        pm.fill(Color::TRANSPARENT);
        self.renderer.render_scene(
            pm,
            &self.assets,
            &self.engine,
            &self.ui,
            self.engine.theme_dark,
            dpr,
            (0.0, 0.0),
        );
        if let Some(gpu) = self.gpu.as_mut() {
            gpu.present(pm);
        }
    }
}

impl ApplicationHandler for App {
    fn resumed(&mut self, event_loop: &ActiveEventLoop) {
        if self.window.is_some() {
            return;
        }
        let mut init_w = COMPACT_W;
        let mut init_h = COMPACT_H;
        let mut init_pos = None;
        if self.engine.fullscreen_mode {
            if let Some(mon) = event_loop.primary_monitor() {
                let sf = mon.scale_factor();
                let sz = mon.size().to_logical::<f32>(sf);
                init_w = sz.width;
                init_h = sz.height;
                init_pos = Some(mon.position());
            }
        }

        let attrs = Window::default_attributes()
            .with_title("Stella")
            .with_decorations(false)
            .with_transparent(true)
            .with_resizable(false)
            .with_window_level(WindowLevel::AlwaysOnTop)
            .with_inner_size(LogicalSize::new(init_w, init_h));

        let win = Arc::new(event_loop.create_window(attrs).expect("create window"));
        if let Some(pos) = init_pos {
            win.set_outer_position(pos);
        }
        self.engine.set_stage_size(init_w, init_h);
        self.sync_sprite();

        match GpuPresenter::new(win.clone()) {
            Ok(gpu) => self.gpu = Some(gpu),
            Err(e) => eprintln!("wgpu init warning: {e}"),
        }
        self.wayland_reg = InputRegion::new(&win);
        self.window = Some(win);
        self.update_input_region();
        self.redraw();
    }

    fn about_to_wait(&mut self, event_loop: &ActiveEventLoop) {
        let now = Instant::now();
        let dt = now.duration_since(self.last_tick).as_secs_f32();
        let speech_fading = self.engine.speech.t > 0.0
            && (self.engine.speech.t < 0.40
                || (self.engine.speech.max_t - self.engine.speech.t) < 0.16);
        let fast = self.engine.needs_fast_tick() || self.ui.hovered || speech_fading;
        let interval = if fast {
            Duration::from_millis(16)
        } else {
            Duration::from_millis(120)
        };

        if dt >= interval.as_secs_f32() {
            self.last_tick = now;
            let hold = self.ui.hovered || self.ui.picker_open;
            let changed = self.engine.step(&self.assets, dt, hold);
            self.sync_sprite();

            let target = if (self.ui.hovered || self.ui.picker_open)
                && !self.dragging_aim
                && !self.dragging_move
            {
                1.0
            } else {
                0.0
            };
            let dock_moving = (self.ui.dock_alpha - target).abs() >= 0.01;
            self.ui.dock_alpha += (target - self.ui.dock_alpha) * (dt * 12.0).min(1.0);
            if (self.ui.dock_alpha - target).abs() < 0.01 {
                self.ui.dock_alpha = target;
            }
            let mut theme_changed = false;
            if let Some(dk) = self.theme_watcher.poll() {
                if dk != self.engine.theme_dark {
                    self.engine.theme_dark = dk;
                    theme_changed = true;
                }
            }
            if changed || dock_moving || theme_changed {
                self.update_input_region();
                if let Some(win) = &self.window {
                    win.request_redraw();
                }
            }
        }
        event_loop.set_control_flow(ControlFlow::WaitUntil(self.last_tick + interval));
    }

    fn window_event(&mut self, event_loop: &ActiveEventLoop, _id: WindowId, ev: WindowEvent) {
        match ev {
            WindowEvent::CloseRequested => {
                self.save_now();
                event_loop.exit();
            }
            WindowEvent::Resized(sz) => {
                if let Some(win) = &self.window {
                    let log = sz.to_logical::<f32>(win.scale_factor());
                    self.engine.set_stage_size(log.width, log.height);
                }
                if let Some(gpu) = self.gpu.as_mut() {
                    gpu.resize(sz.width, sz.height);
                }
                self.update_input_region();
            }
            WindowEvent::RedrawRequested => {
                self.redraw();
            }
            WindowEvent::ThemeChanged(t) => {
                let dk = matches!(t, WinitTheme::Dark);
                if dk != self.engine.theme_dark {
                    self.engine.theme_dark = dk;
                    if let Some(win) = &self.window {
                        win.request_redraw();
                    }
                }
            }
            WindowEvent::CursorLeft { .. } => {
                self.ui.hovered = false;
                self.ui.hovered_dock = None;
                self.ui.picker_hover_cell = None;
            }
            WindowEvent::CursorMoved { position, .. } => {
                let dpr = self.window.as_ref().map(|w| w.scale_factor() as f32).unwrap_or(1.0);
                let (px, py) = (position.x as f32 / dpr, position.y as f32 / dpr);
                self.cursor_pos = (px, py);

                let hit_u = self.engine.hit_unit(px, py);
                if hit_u && !self.ui.picker_open && !self.dragging_aim && !self.dragging_move {
                    self.engine.glance_at(px);
                }
                self.ui.hovered_dock = Renderer::hit_dock(&self.engine, &self.ui, px, py);
                self.ui.picker_hover_cell = None;
                if self.ui.picker_open && Renderer::picker_rect(&self.engine).contains(px, py) {
                    let page_size = Renderer::picker_page_size(&self.engine);
                    for s in 0..page_size {
                        if Renderer::picker_cell_rect(&self.engine, s).contains(px, py) {
                            self.ui.picker_hover_cell = Some(s);
                            break;
                        }
                    }
                }
                let dock_zone = Renderer::dock_bar_rect(&self.engine).expanded(18.0);
                self.ui.hovered = hit_u
                    || self.ui.hovered_dock.is_some()
                    || self.ui.picker_open
                    || dock_zone.contains(px, py);

                if self.pressing_left_unit {
                    if !self.dragging_move
                        && (px - self.press_pos.0).hypot(py - self.press_pos.1) > 6.0
                    {
                        self.dragging_move = true;
                        self.ui.picker_open = false;
                        self.engine.begin_drag_move(self.press_pos.0, self.press_pos.1);
                    }
                    if self.dragging_move {
                        self.engine.update_drag_move(px, py);
                    }
                }

                if self.pressing_right_unit {
                    self.engine.update_drag_aim(px, py);
                } else if self.pressing_launch_btn {
                    if !self.dragging_aim
                        && (px - self.press_pos.0).hypot(py - self.press_pos.1) > 8.0
                    {
                        self.dragging_aim = true;
                        self.ui.picker_open = false;
                        self.engine.begin_drag_aim(px, py);
                    }
                    if self.dragging_aim {
                        self.engine.update_drag_aim(px, py);
                    }
                }

                if let Some(win) = &self.window {
                    let hand = self.ui.hovered_dock.is_some()
                        || hit_u
                        || self.ui.picker_hover_cell.is_some();
                    win.set_cursor(if hand {
                        CursorIcon::Pointer
                    } else {
                        CursorIcon::Default
                    });
                    win.request_redraw();
                }
            }
            WindowEvent::MouseWheel { delta, .. } => {
                if !self.ui.picker_open {
                    return;
                }
                let dy = match delta {
                    MouseScrollDelta::LineDelta(_, y) => y,
                    MouseScrollDelta::PixelDelta(p) => p.y as f32,
                };
                if dy > 0.0 && self.ui.picker_page > 0 {
                    self.ui.picker_page -= 1;
                } else if dy < 0.0 && self.ui.picker_page < self.picker_max_page() {
                    self.ui.picker_page += 1;
                }
                if let Some(win) = &self.window {
                    win.request_redraw();
                }
            }
            WindowEvent::MouseInput { state, button, .. } => {
                let (px, py) = self.cursor_pos;
                if state == ElementState::Released && button == MouseButton::Right {
                    if self.pressing_right_unit {
                        self.pressing_right_unit = false;
                        self.dragging_aim = false;
                        self.engine.release_drag_aim(&self.assets);
                        self.update_input_region();
                        if let Some(win) = &self.window {
                            win.request_redraw();
                        }
                    }
                    return;
                }
                if state == ElementState::Released && button == MouseButton::Left {
                    if self.pressing_launch_btn {
                        self.pressing_launch_btn = false;
                        if self.dragging_aim {
                            self.dragging_aim = false;
                            self.engine.release_drag_aim(&self.assets);
                        } else {
                            self.engine.launch_random_pinball(&self.assets);
                        }
                        if let Some(win) = &self.window {
                            win.request_redraw();
                        }
                        return;
                    }
                    if self.pressing_left_unit {
                        self.pressing_left_unit = false;
                        if self.dragging_move {
                            self.dragging_move = false;
                            self.engine.end_drag_move();
                        } else {
                            let now = Instant::now();
                            let is_dbl =
                                now.duration_since(self.last_click_time) < Duration::from_millis(340);
                            self.last_click_time = now;
                            if is_dbl {
                                self.engine.play_special(&self.assets);
                                self.last_click_time = now - Duration::from_secs(5);
                            } else {
                                self.engine.poke_unit(&self.assets);
                            }
                        }
                        if let Some(win) = &self.window {
                            win.request_redraw();
                        }
                    }
                    return;
                }
                if state != ElementState::Pressed {
                    return;
                }

                if self.ui.picker_open {
                    if Renderer::picker_rect(&self.engine).contains(px, py) {
                        if button == MouseButton::Left {
                            if Renderer::picker_close_rect(&self.engine).contains(px, py) {
                                self.ui.picker_open = false;
                                self.ui.picker_search.clear();
                            } else if Renderer::picker_gacha_rect(&self.engine).contains(px, py) {
                                self.engine.roll_random_char(&self.assets, self.ui.picker_filter);
                                self.sync_sprite();
                                self.save_now();
                            } else if Renderer::picker_prev_rect(&self.engine).contains(px, py)
                                && self.ui.picker_page > 0
                            {
                                self.ui.picker_page -= 1;
                            } else if Renderer::picker_next_rect(&self.engine).contains(px, py)
                                && self.ui.picker_page < self.picker_max_page()
                            {
                                self.ui.picker_page += 1;
                            } else {
                                let mut hit_filter = false;
                                for i in 0..8 {
                                    if Renderer::picker_filter_rect(&self.engine, i).contains(px, py) {
                                        self.ui.picker_filter = if i == 0 {
                                            -1
                                        } else if i == 1 {
                                            -2
                                        } else {
                                            i as i32 - 2
                                        };
                                        self.engine.rotate_filter = self.ui.picker_filter;
                                        self.ui.picker_page = 0;
                                        hit_filter = true;
                                        break;
                                    }
                                }
                                if !hit_filter {
                                    let list = self.assets.filter(
                                        self.ui.picker_filter,
                                        &self.engine.favs,
                                        &self.ui.picker_search,
                                    );
                                    let page_size = Renderer::picker_page_size(&self.engine);
                                    for s in 0..page_size {
                                        if Renderer::picker_cell_rect(&self.engine, s).contains(px, py) {
                                            if let Some(&ci) = list.get(self.ui.picker_page * page_size + s) {
                                                self.engine.set_char(&self.assets, ci);
                                                self.sync_sprite();
                                                self.save_now();
                                                self.ui.picker_open = false;
                                            }
                                            break;
                                        }
                                    }
                                }
                            }
                        } else if button == MouseButton::Right {
                            let list = self.assets.filter(
                                self.ui.picker_filter,
                                &self.engine.favs,
                                &self.ui.picker_search,
                            );
                            let page_size = Renderer::picker_page_size(&self.engine);
                            for s in 0..page_size {
                                if Renderer::picker_cell_rect(&self.engine, s).contains(px, py) {
                                    if let Some(&ci) = list.get(self.ui.picker_page * page_size + s) {
                                        self.engine.toggle_favorite(ci);
                                        self.save_now();
                                    }
                                    break;
                                }
                            }
                        }
                        if let Some(win) = &self.window {
                            win.request_redraw();
                        }
                        return;
                    } else if !Renderer::dock_bar_rect(&self.engine).contains(px, py) {
                        self.ui.picker_open = false;
                    }
                }

                if button == MouseButton::Right {
                    if self.engine.hit_unit(px, py) {
                        self.ui.picker_open = false;
                        self.pressing_right_unit = true;
                        self.press_pos = (px, py);
                        self.dragging_aim = true;
                        self.engine.begin_drag_aim(px, py);
                        self.update_input_region();
                        if let Some(win) = &self.window {
                            win.request_redraw();
                        }
                    }
                    return;
                }

                if button == MouseButton::Middle && !self.engine.fullscreen_mode {
                    if let Some(win) = &self.window {
                        let _ = win.drag_window();
                    }
                    return;
                }

                if button != MouseButton::Left {
                    return;
                }

                if let Some(btn) = Renderer::hit_dock(&self.engine, &self.ui, px, py) {
                    match btn {
                        DockBtn::Prev => {
                            self.engine.step_char(&self.assets, -1, self.ui.picker_filter);
                            self.sync_sprite();
                            self.save_now();
                        }
                        DockBtn::Char => {
                            self.ui.picker_open = !self.ui.picker_open;
                        }
                        DockBtn::Next => {
                            self.engine.step_char(&self.assets, 1, self.ui.picker_filter);
                            self.sync_sprite();
                            self.save_now();
                        }
                        DockBtn::Special => {
                            self.ui.picker_open = false;
                            self.engine.play_special(&self.assets);
                        }
                        DockBtn::Launch => {
                            self.ui.picker_open = false;
                            self.pressing_launch_btn = true;
                            self.press_pos = (px, py);
                            self.dragging_aim = false;
                        }
                        DockBtn::AutoRotate => {
                            self.engine.toggle_auto_rotate();
                            self.save_now();
                        }
                        DockBtn::Quit => {
                            self.save_now();
                            event_loop.exit();
                        }
                    }
                    if let Some(win) = &self.window {
                        win.request_redraw();
                    }
                    return;
                }

                if self.engine.hit_unit(px, py) {
                    self.pressing_left_unit = true;
                    self.press_pos = (px, py);
                    self.dragging_move = false;
                    return;
                }

                if !self.engine.fullscreen_mode {
                    if let Some(win) = &self.window {
                        let _ = win.drag_window();
                    }
                }
            }
            WindowEvent::KeyboardInput { event, .. } => {
                if event.state != ElementState::Pressed {
                    return;
                }
                if self.ui.picker_open {
                    match event.logical_key {
                        Key::Named(NamedKey::Escape) => {
                            if !self.ui.picker_search.is_empty() {
                                self.ui.picker_search.clear();
                                self.ui.picker_page = 0;
                            } else {
                                self.ui.picker_open = false;
                            }
                        }
                        Key::Named(NamedKey::Backspace) => {
                            self.ui.picker_search.pop();
                            self.ui.picker_page = 0;
                        }
                        Key::Named(NamedKey::ArrowLeft) if self.ui.picker_page > 0 => {
                            self.ui.picker_page -= 1;
                        }
                        Key::Named(NamedKey::ArrowRight)
                            if self.ui.picker_page < self.picker_max_page() =>
                        {
                            self.ui.picker_page += 1;
                        }
                        Key::Character(s) => {
                            if s.chars().all(|c| !c.is_control()) {
                                self.ui.picker_search.push_str(&s);
                                self.ui.picker_page = 0;
                            }
                        }
                        _ => {}
                    }
                    if let Some(win) = &self.window {
                        win.request_redraw();
                    }
                    return;
                }

                match event.logical_key {
                    Key::Named(NamedKey::Space) => {
                        self.engine.play_special(&self.assets);
                    }
                    Key::Named(NamedKey::Tab) => {
                        self.ui.picker_open = true;
                    }
                    Key::Character(ref s) => match s.to_lowercase().as_str() {
                        "f" => self.engine.launch_random_pinball(&self.assets),
                        "a" => {
                            self.engine.toggle_auto_rotate();
                            self.save_now();
                        }
                        "c" => self.ui.picker_open = true,
                        "g" | "r" => {
                            self.engine.roll_random_char(&self.assets, self.ui.picker_filter);
                            self.sync_sprite();
                            self.save_now();
                        }
                        "w" => self.toggle_window_mode(),
                        "q" => {
                            self.save_now();
                            event_loop.exit();
                        }
                        _ => {}
                    },
                    _ => {}
                }
                if let Some(win) = &self.window {
                    win.request_redraw();
                }
            }
            _ => {}
        }
    }
}

fn main() {
    let args: Vec<String> = env::args().collect();
    let mut assets_arg: Option<String> = None;
    let mut preview_out: Option<String> = None;
    let mut force_compact = false;

    let mut i = 1;
    while i < args.len() {
        match args[i].as_str() {
            "--assets" if i + 1 < args.len() => {
                assets_arg = Some(args[i + 1].clone());
                i += 2;
            }
            "--render-preview" if i + 1 < args.len() => {
                preview_out = Some(args[i + 1].clone());
                i += 2;
            }
            "--compact" => {
                force_compact = true;
                i += 1;
            }
            "-h" | "--help" => {
                println!(
                    "Usage: stella [--assets DIR] [--compact] [--render-preview OUT.png]"
                );
                return;
            }
            _ => i += 1,
        }
    }

    let Some(assets_dir) = resolve_assets_dir(assets_arg.as_deref()) else {
        eprintln!("Error: assets/catalog.tsv not found.");
        std::process::exit(1);
    };
    let mut assets = match AssetStore::load(&assets_dir) {
        Ok(a) => a,
        Err(e) => {
            eprintln!("Error: {e}");
            std::process::exit(1);
        }
    };

    if let Some(out) = preview_out {
        if let Err(e) = render_preview_png(&mut assets, Path::new(&out)) {
            eprintln!("Preview render failed: {e}");
            std::process::exit(1);
        }
        return;
    }

    let mut engine = PetEngine::new(&assets, COMPACT_W, COMPACT_H);
    let state_path = PetEngine::default_state_path();
    engine.load_state(&assets, &state_path);
    engine.theme_dark = theme::detect_system_dark();
    if force_compact {
        engine.fullscreen_mode = false;
    }

    // Prefer native Wayland wlr-layer-shell (zero borders, zero tiling, 1:1 fractional scale)
    // on Hyprland/Sway/Niri/KDE/Wayfire; falls back to winit+wgpu elsewhere.
    let (assets, engine, state_path) = if !force_compact {
        match layer_shell::try_run(assets, engine, state_path) {
            Ok(()) => return,
            Err(back) => back,
        }
    } else {
        (assets, engine, state_path)
    };

    let (theme_watcher, sys_dark) = SystemThemeWatcher::new();
    let mut engine = engine;
    engine.theme_dark = sys_dark;
    let event_loop = EventLoop::new().expect("create event loop");
    let mut app = App {
        assets,
        engine,
        ui: UiState::new(),
        renderer: Renderer::new(),
        state_path,
        theme_watcher,
        window: None,
        gpu: None,
        wayland_reg: None,
        canvas: None,
        last_tick: Instant::now(),
        cursor_pos: (0.0, 0.0),
        press_pos: (0.0, 0.0),
        pressing_left_unit: false,
        dragging_move: false,
        pressing_right_unit: false,
        pressing_launch_btn: false,
        dragging_aim: false,
        last_click_time: Instant::now() - Duration::from_secs(5),
    };
    event_loop.run_app(&mut app).expect("run event loop");
}
