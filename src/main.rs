mod assets;
mod gpu;
mod input;
mod layer_shell;
mod pet;
mod render;
mod theme;
mod wayland_region;

use assets::AssetStore;
use gpu::GpuPresenter;
use input::{InputController, PointerBtn};
use pet::PetEngine;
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
    let idx_nagato = assets.find_by_dev("nagato_yuki").unwrap_or(0);
    let idx_fox = assets.find_by_dev("fox_oracle").unwrap_or(0);
    let idx_marina = assets.find_by_dev("pirates_girl").unwrap_or(0);

    let mut renderer = Renderer::new();

    // Panel 1 (Top-Left, Light): Nagato Yuki Crisp Pure-Pixel Skill Cast + Expanding Pixel Ring
    {
        let mut g = PetEngine::new(assets, cw, ch);
        g.unit.char_idx = idx_nagato;
        g.unit.x = cw * 0.5;
        g.unit.y = g.floor_y();
        assets.ensure_unit(idx_nagato);
        g.play_active_skill(assets, None);
        for _ in 0..6 {
            g.step(assets, 0.03, false);
        }
        g.unit.phase_t = 0.52;
        let ui = UiState::new();
        renderer.render_scene(&mut pm, assets, &g, &ui, false, dpr, (0.0, 0.0));
    }

    // Panel 2 (Top-Right, Light): Phiria Pure-Pixel Skill Cast + Crisp Pixel Ring + Hover Dock on ⚡
    {
        let mut g = PetEngine::new(assets, cw, ch);
        g.unit.char_idx = idx_phiria;
        g.unit.x = cw * 0.5;
        g.unit.y = g.floor_y();
        g.speech.t = 0.0;
        g.auto_skill = true;
        assets.ensure_unit(idx_phiria);
        g.play_active_skill(assets, None);
        for _ in 0..4 {
            g.step(assets, 0.03, false);
        }
        g.unit.phase_t = 0.28;
        let ui = UiState {
            hovered: true,
            dock_alpha: 1.0,
            hovered_dock: Some(DockBtn::Skill),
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
    input: InputController,
}

impl App {
    fn sync_sprite(&mut self) {
        self.assets.ensure_unit(self.engine.unit.char_idx);
    }

    fn save_now(&self) {
        self.engine.save_state(&self.assets, &self.state_path);
    }

    fn update_input_region(&mut self) {
        let Some(win) = &self.window else { return };
        if let Some(wr) = &mut self.wayland_reg {
            let full_grab = self.input.is_pointer_grabbed();
            if full_grab
                || (!self.engine.fullscreen_mode
                    && (self.ui.hovered || self.ui.picker_open || self.input.is_dragging()))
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
        let fast = self.engine.needs_fast_tick()
            || self.ui.hovered
            || speech_fading
            || self.input.has_pending_click();
        let interval = if fast {
            Duration::from_millis(16)
        } else {
            Duration::from_millis(120)
        };

        if dt >= interval.as_secs_f32() {
            self.last_tick = now;
            let pending_fired = self.input.poll_pending(&self.assets, &mut self.engine);
            let hold = self.ui.hovered || self.ui.picker_open;
            let changed = self.engine.step(&self.assets, dt, hold) || pending_fired;
            self.sync_sprite();

            let target = if (self.ui.hovered || self.ui.picker_open) && !self.input.is_dragging() {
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
                self.input.on_leave(&mut self.ui);
            }
            WindowEvent::CursorMoved { position, .. } => {
                let dpr = self.window.as_ref().map(|w| w.scale_factor() as f32).unwrap_or(1.0);
                let (px, py) = (position.x as f32 / dpr, position.y as f32 / dpr);
                self.cursor_pos = (px, py);
                self.input.on_motion(px, py, &mut self.engine, &mut self.ui);

                if let Some(win) = &self.window {
                    let hand = self.ui.hovered_dock.is_some()
                        || self.engine.hit_unit(px, py)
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
                let dy = match delta {
                    MouseScrollDelta::LineDelta(_, y) => y,
                    MouseScrollDelta::PixelDelta(p) => p.y as f32,
                };
                if dy != 0.0
                    && self
                        .input
                        .on_scroll(dy > 0.0, &self.assets, &self.engine, &mut self.ui)
                {
                    if let Some(win) = &self.window {
                        win.request_redraw();
                    }
                }
            }
            WindowEvent::MouseInput { state, button, .. } => {
                let (px, py) = self.cursor_pos;
                if state == ElementState::Released {
                    let btn = match button {
                        MouseButton::Left => Some(PointerBtn::Left),
                        MouseButton::Right => Some(PointerBtn::Right),
                        _ => None,
                    };
                    if let Some(b) = btn {
                        if self.input.on_release(b, &self.assets, &mut self.engine) {
                            self.update_input_region();
                            if let Some(win) = &self.window {
                                win.request_redraw();
                            }
                        }
                    }
                    return;
                }
                if state != ElementState::Pressed {
                    return;
                }
                if button == MouseButton::Middle && !self.engine.fullscreen_mode {
                    if let Some(win) = &self.window {
                        let _ = win.drag_window();
                    }
                    return;
                }
                let btn = match button {
                    MouseButton::Left => Some(PointerBtn::Left),
                    MouseButton::Right => Some(PointerBtn::Right),
                    _ => None,
                };
                let Some(b) = btn else {
                    return;
                };
                let res = self.input.on_press(
                    b,
                    px,
                    py,
                    &mut self.assets,
                    &mut self.engine,
                    &mut self.ui,
                    &self.state_path,
                );
                if res.exit {
                    event_loop.exit();
                    return;
                }
                if !res.handled && b == PointerBtn::Left && !self.engine.fullscreen_mode {
                    if let Some(win) = &self.window {
                        let _ = win.drag_window();
                    }
                }
                self.update_input_region();
                if let Some(win) = &self.window {
                    win.request_redraw();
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
                            if self.ui.picker_page
                                < InputController::picker_max_page(
                                    &self.assets,
                                    &self.engine,
                                    &self.ui,
                                ) =>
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
                        self.engine.play_active_skill(&self.assets, None);
                    }
                    Key::Character(ref s) => match s.to_lowercase().as_str() {
                        "f" => self.engine.launch_random_pinball(&self.assets),
                        "a" => {
                            self.engine.toggle_auto_rotate();
                            self.save_now();
                        }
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
        input: InputController::new(),
    };
    event_loop.run_app(&mut app).expect("run event loop");
}
