#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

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
                "../Resources/assets",
            ] {
                let p = dir.join(rel);
                if has_catalog(&p) {
                    return Some(p);
                }
            }
        }
    }
    #[cfg(target_os = "windows")]
    {
        for var in ["LOCALAPPDATA", "APPDATA"] {
            if let Ok(base) = env::var(var) {
                if !base.is_empty() {
                    let p = PathBuf::from(base).join("stella").join("assets");
                    if has_catalog(&p) {
                        return Some(p);
                    }
                }
            }
        }
    }
    #[cfg(target_os = "macos")]
    {
        if let Ok(home) = env::var("HOME") {
            let p = PathBuf::from(home).join("Library/Application Support/stella/assets");
            if has_catalog(&p) {
                return Some(p);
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
    let cw = 360.0f32;
    let ch = 260.0f32;
    let dpr = 2.0f32;
    let mut pm = Pixmap::new((cw * 3.0 * dpr) as u32, (ch * 2.0 * dpr) as u32)
        .ok_or("Pixmap alloc failed")?;

    let mut light_p = tiny_skia::Paint::default();
    light_p.set_color(Color::from_rgba8(220, 226, 236, 255));
    pm.fill_rect(
        tiny_skia::Rect::from_xywh(0.0, 0.0, cw * 3.0 * dpr, ch * dpr).unwrap(),
        &light_p,
        tiny_skia::Transform::identity(),
        None,
    );
    let mut dark_p = tiny_skia::Paint::default();
    dark_p.set_color(Color::from_rgba8(34, 39, 49, 255));
    pm.fill_rect(
        tiny_skia::Rect::from_xywh(0.0, ch * dpr, cw * 3.0 * dpr, ch * dpr).unwrap(),
        &dark_p,
        tiny_skia::Transform::identity(),
        None,
    );

    // 6 Elements x 6 Skill Shapes showcase (Light row: Thunder+Burst, Water+Buff, Light+Orbit; Dark row: Fire+Front, Wind+Heal, Dark+Target).
    let panels: [(&str, bool, usize, f32, bool, (f32, f32)); 6] = [
        ("fox_oracle", false, 7, 0.42, true, (0.0, 0.0)),           // Thunder + Burst (Light bg + dock ⚡)
        ("drawing_witch", false, 7, 0.44, false, (cw, 0.0)),        // Water + Buff (Light bg + rising ↑ rings)
        ("ruin_girl", false, 7, 0.44, false, (cw * 2.0, 0.0)),      // Light + Orbit (Light bg + 3 multiballs)
        ("clarisse", true, 5, 0.46, false, (0.0, ch)),              // Fire + Front (Dark bg + forward crescent)
        ("wind_oracle", true, 8, 0.36, false, (cw, ch)),            // Wind + Heal (Dark bg + rising '+' wave)
        ("dimension_witch", true, 7, 0.44, false, (cw * 2.0, ch)),  // Dark + Target (Dark bg + lock reticle)
    ];

    let mut renderer = Renderer::new();
    for (dev, dark, steps, pose_t, show_dock, off) in panels {
        let idx = assets.find_by_dev(dev).unwrap_or(0);
        let mut g = PetEngine::new(assets, cw, ch);
        g.unit.char_idx = idx;
        g.unit.x = cw * 0.5;
        g.unit.y = g.floor_y();
        g.speech.t = 0.0;
        g.auto_skill = true;
        assets.ensure_unit(idx);
        g.play_active_skill(assets, None);
        for _ in 0..steps {
            g.step(assets, 0.03, false);
        }
        g.unit.phase_t = pose_t;
        let ui = if show_dock {
            UiState {
                hovered: true,
                dock_alpha: 1.0,
                hovered_dock: Some(DockBtn::MoveMode),
                ..UiState::new()
            }
        } else {
            UiState::new()
        };
        renderer.render_scene(&mut pm, assets, &g, &ui, dark, dpr, off);
    }

    save_pixmap_png(&pm, out_path)
}

#[cfg(target_os = "macos")]
fn macos_cursor_logical() -> Option<(f32, f32)> {
    #[repr(C)]
    struct CGPoint {
        x: f64,
        y: f64,
    }
    #[link(name = "CoreGraphics", kind = "framework")]
    extern "C" {
        fn CGEventCreate(source: *const std::ffi::c_void) -> *mut std::ffi::c_void;
        fn CGEventGetLocation(event: *const std::ffi::c_void) -> CGPoint;
    }
    #[link(name = "CoreFoundation", kind = "framework")]
    extern "C" {
        fn CFRelease(cf: *const std::ffi::c_void);
    }
    unsafe {
        let ev = CGEventCreate(std::ptr::null());
        if ev.is_null() {
            return None;
        }
        let pt = CGEventGetLocation(ev);
        CFRelease(ev);
        Some((pt.x as f32, pt.y as f32))
    }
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
    #[cfg(target_os = "macos")]
    macos_hittest: bool,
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
        #[cfg(target_os = "windows")]
        if self.ui.dock_alpha > 0.02 || self.ui.picker_open {
            // Paint a 1/255 invisible bridge between pet feet and hover dock so WS_EX_LAYERED
            // never triggers a spurious CursorLeft when moving from the pet onto the dock.
            let bar = Renderer::dock_bar_rect(&self.engine);
            let top = (self.engine.shadow_y() - 6.0).min(bar.y);
            let h = (bar.y + bar.h - top).max(1.0);
            if let Some(rect) = tiny_skia::Rect::from_xywh(bar.x, top, bar.w, h) {
                let mut paint = tiny_skia::Paint::default();
                paint.set_color(Color::from_rgba8(0, 0, 0, 1));
                pm.fill_rect(rect, &paint, tiny_skia::Transform::from_scale(dpr, dpr), None);
            }
        }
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
                // Keep 1px shy of exact display height on Windows so DWM never forces opaque fullscreen.
                #[cfg(target_os = "windows")]
                {
                    init_h = (sz.height - 1.0).max(260.0);
                }
                #[cfg(not(target_os = "windows"))]
                {
                    init_h = sz.height;
                }
                init_pos = Some(mon.position());
            }
        }

        let attrs = Window::default_attributes()
            .with_title("Stella")
            .with_decorations(false)
            .with_transparent(!cfg!(target_os = "windows"))
            .with_resizable(false)
            .with_window_level(WindowLevel::AlwaysOnTop)
            .with_inner_size(LogicalSize::new(init_w, init_h));

        #[cfg(target_os = "windows")]
        let attrs = {
            use winit::platform::windows::WindowAttributesExtWindows;
            attrs
                .with_skip_taskbar(true)
                .with_undecorated_shadow(false)
        };
        #[cfg(target_os = "macos")]
        let attrs = {
            use winit::platform::macos::WindowAttributesExtMacOS;
            attrs
                .with_has_shadow(false)
                .with_titlebar_transparent(true)
                .with_movable_by_window_background(false)
        };

        let win = Arc::new(event_loop.create_window(attrs).expect("create window"));
        if let Some(pos) = init_pos {
            win.set_outer_position(pos);
        }
        if let Some(t) = win.theme() {
            self.engine.theme_dark = matches!(t, WinitTheme::Dark);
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
        let target = if (self.ui.hovered || self.ui.picker_open) && !self.input.is_dragging() {
            1.0
        } else {
            0.0
        };
        let dock_moving = (self.ui.dock_alpha - target).abs() >= 0.01;
        let hold = self.ui.hovered || self.ui.picker_open;
        let interval = if dock_moving || self.input.has_pending_click() {
            Duration::from_millis(16)
        } else {
            self.engine.next_tick_delay(hold)
        };

        if dt >= interval.as_secs_f32() {
            self.last_tick = now;
            let pending_fired = self.input.poll_pending(&self.assets, &mut self.engine);
            let changed = self.engine.step(&self.assets, dt, hold) || pending_fired;
            self.sync_sprite();

            let anim_dt = dt.clamp(0.0, 0.05);
            self.ui.dock_alpha += (target - self.ui.dock_alpha) * (anim_dt * 12.0).min(1.0);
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
        #[cfg(target_os = "macos")]
        if self.engine.fullscreen_mode {
            if let Some(win) = &self.window {
                let hit = if self.input.is_pointer_grabbed() || self.ui.picker_open {
                    true
                } else if let (Some((gx, gy)), Ok(wpos)) =
                    (macos_cursor_logical(), win.inner_position())
                {
                    let sf = win.scale_factor() as f32;
                    let lx = gx - (wpos.x as f32 / sf);
                    let ly = gy - (wpos.y as f32 / sf);
                    self.renderer
                        .interactive_rects(&self.engine, &self.ui)
                        .iter()
                        .any(|r| r.contains(lx, ly))
                } else {
                    false
                };
                if hit != self.macos_hittest {
                    let _ = win.set_cursor_hittest(hit);
                    self.macos_hittest = hit;
                }
            }
        }
        let next_wait = if (self.ui.dock_alpha - target).abs() >= 0.01
            || self.input.has_pending_click()
        {
            Duration::from_millis(16)
        } else {
            self.engine.next_tick_delay(hold)
        };
        #[cfg(target_os = "macos")]
        let next_wait = if self.engine.fullscreen_mode && !self.macos_hittest {
            // Poll CoreGraphics cursor gently during macOS click-through so hovering the pet wakes immediately.
            next_wait.min(Duration::from_millis(60))
        } else {
            next_wait
        };
        event_loop.set_control_flow(ControlFlow::WaitUntil(self.last_tick + next_wait));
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
                        "m" => {
                            self.engine.cycle_move_mode(true);
                            self.save_now();
                        }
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
        #[cfg(target_os = "macos")]
        macos_hittest: true,
    };
    event_loop.run_app(&mut app).expect("run event loop");
}
