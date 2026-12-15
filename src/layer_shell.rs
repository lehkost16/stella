use crate::assets::AssetStore;
use crate::pet::PetEngine;
use std::path::PathBuf;

#[cfg(target_os = "linux")]
mod imp {
    use super::*;
    use crate::render::{DockBtn, LogicalRect, Renderer, UiState};
    use crate::theme::SystemThemeWatcher;
    use calloop::timer::{TimeoutAction, Timer};
    use calloop::EventLoop;
    use calloop_wayland_source::WaylandSource;
    use smithay_client_toolkit::{
        compositor::{CompositorHandler, CompositorState, Region},
        delegate_compositor, delegate_keyboard, delegate_layer, delegate_output, delegate_pointer,
        delegate_registry, delegate_seat, delegate_shm,
        output::{OutputHandler, OutputState},
        registry::{ProvidesRegistryState, RegistryState},
        registry_handlers,
        seat::{
            keyboard::{KeyEvent, KeyboardHandler, Keysym, Modifiers},
            pointer::{PointerEvent, PointerEventKind, PointerHandler},
            Capability, SeatHandler, SeatState,
        },
        shell::{
            wlr_layer::{
                Anchor, KeyboardInteractivity, Layer, LayerShell, LayerShellHandler, LayerSurface,
                LayerSurfaceConfigure,
            },
            WaylandSurface,
        },
        shm::{slot::SlotPool, Shm, ShmHandler},
    };
    use std::collections::HashMap;
    use std::time::{Duration, Instant};
    use tiny_skia::Pixmap;
    use wayland_client::{
        globals::registry_queue_init,
        protocol::{wl_keyboard, wl_output, wl_pointer, wl_seat, wl_shm, wl_surface},
        Connection, Dispatch, QueueHandle,
    };
    use wayland_protocols::wp::fractional_scale::v1::client::{
        wp_fractional_scale_manager_v1, wp_fractional_scale_v1,
    };
    use wayland_protocols::wp::viewporter::client::{wp_viewport, wp_viewporter};

    const BTN_LEFT: u32 = 0x110;
    const BTN_RIGHT: u32 = 0x111;

    #[derive(Clone, Copy, Default)]
    struct PxRect {
        x0: u32,
        y0: u32,
        x1: u32,
        y1: u32,
    }

    impl PxRect {
        fn empty() -> Self {
            Self::default()
        }
        fn is_empty(self) -> bool {
            self.x1 <= self.x0 || self.y1 <= self.y0
        }
        fn from_logical(r: LogicalRect, dpr: f32, max_w: u32, max_h: u32) -> Self {
            if r.w <= 0.0 || r.h <= 0.0 {
                return Self::empty();
            }
            let x0 = ((r.x * dpr).floor().max(0.0) as u32).min(max_w);
            let y0 = ((r.y * dpr).floor().max(0.0) as u32).min(max_h);
            let x1 = (((r.x + r.w) * dpr).ceil().max(0.0) as u32).min(max_w);
            let y1 = (((r.y + r.h) * dpr).ceil().max(0.0) as u32).min(max_h);
            Self { x0, y0, x1, y1 }
        }
    }

    struct LayerApp {
        registry_state: RegistryState,
        compositor: CompositorState,
        seat_state: SeatState,
        output_state: OutputState,
        shm: Shm,
        layer: LayerSurface,
        viewport: Option<wp_viewport::WpViewport>,
        _frac_scale: Option<wp_fractional_scale_v1::WpFractionalScaleV1>,
        pool: Option<SlotPool>,
        keyboard: Option<wl_keyboard::WlKeyboard>,
        pointer: Option<wl_pointer::WlPointer>,

        width: u32,
        height: u32,
        int_scale: u32,
        frac_scale_120: Option<u32>,
        configured: bool,
        needs_redraw: bool,
        exit: bool,
        kb_on_demand: bool,

        assets: AssetStore,
        engine: PetEngine,
        ui: UiState,
        renderer: Renderer,
        state_path: PathBuf,
        theme_watcher: SystemThemeWatcher,

        canvas: Option<Pixmap>,
        slot_dirty: HashMap<usize, PxRect>,
        last_region_key: Vec<(i32, i32, i32, i32)>,

        last_tick: Instant,
        press_pos: (f32, f32),
        pressing_left_unit: bool,
        dragging_move: bool,
        pressing_right_unit: bool,
        pressing_launch_btn: bool,
        dragging_aim: bool,
        last_click_time: Instant,
    }

    impl LayerApp {
        fn effective_dpr(&self) -> f32 {
            if let (Some(_), Some(s120)) = (&self.viewport, self.frac_scale_120) {
                (s120 as f32) / 120.0
            } else {
                self.int_scale.max(1) as f32
            }
        }

        fn physical_size(&self) -> (u32, u32) {
            if let (Some(_), Some(s120)) = (&self.viewport, self.frac_scale_120) {
                let pw = ((self.width as u64 * s120 as u64 + 60) / 120) as u32;
                let ph = ((self.height as u64 * s120 as u64 + 60) / 120) as u32;
                (pw.max(1), ph.max(1))
            } else {
                (
                    (self.width * self.int_scale).max(1),
                    (self.height * self.int_scale).max(1),
                )
            }
        }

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

        fn update_keyboard_mode(&mut self) {
            let want = self.ui.picker_open;
            if want != self.kb_on_demand {
                self.kb_on_demand = want;
                self.layer.set_keyboard_interactivity(if want {
                    KeyboardInteractivity::OnDemand
                } else {
                    KeyboardInteractivity::None
                });
            }
        }

        fn update_input_region(&mut self) {
            // While dragging (left-drag move or right-drag slingshot), accept pointer motion
            // across the full screen so dragging never breaks; otherwise keep tight click-through.
            let key: Vec<(i32, i32, i32, i32)> =
                if self.pressing_left_unit || self.pressing_right_unit || self.pressing_launch_btn {
                vec![(0, 0, self.width as i32, self.height as i32)]
            } else {
                self.renderer
                    .interactive_rects(&self.engine, &self.ui)
                    .iter()
                    .map(|r| {
                        (
                            r.x.floor() as i32,
                            r.y.floor() as i32,
                            r.w.ceil().max(1.0) as i32,
                            r.h.ceil().max(1.0) as i32,
                        )
                    })
                    .collect()
            };
            if key == self.last_region_key {
                return;
            }
            self.last_region_key = key;
            if let Ok(reg) = Region::new(&self.compositor) {
                for &(x, y, w, h) in &self.last_region_key {
                    reg.add(x, y, w, h);
                }
                self.layer.wl_surface().set_input_region(Some(reg.wl_region()));
            }
        }

        fn ensure_buffers(&mut self) {
            let (pw, ph) = self.physical_size();
            if pw == 0 || ph == 0 {
                return;
            }
            if self.pool.is_none() {
                self.slot_dirty.clear();
                // Pre-size for 2 buffers so SlotPool never remaps mid-session under double buffering.
                self.pool = SlotPool::new((pw as usize) * (ph as usize) * 8, &self.shm).ok();
            }
        }

        fn draw_frame(&mut self) {
            if !self.configured || self.width == 0 || self.height == 0 {
                return;
            }
            self.needs_redraw = false;
            self.ensure_buffers();
            let (pw, ph) = self.physical_size();
            let dpr = self.effective_dpr();

            let curr = PxRect::from_logical(
                self.renderer.visual_bounds(&self.assets, &self.engine, &self.ui),
                dpr,
                pw,
                ph,
            );

            let Some(pool) = self.pool.as_mut() else {
                return;
            };
            let stride = (pw as i32) * 4;
            let Ok((buffer, shm_bytes)) =
                pool.create_buffer(pw as i32, ph as i32, stride, wl_shm::Format::Argb8888)
            else {
                return;
            };

            let dst_stride = (pw as usize) * 4;
            let buf_key = shm_bytes.as_ptr() as usize;
            // Track and clear the EXACT previous dirty rect of THIS specific shm buffer slot,
            // guaranteeing zero stale pixels even across multi-buffer reuse or sudden jumps.
            let old = if let Some(&prev) = self.slot_dirty.get(&buf_key) {
                if !prev.is_empty() {
                    for y in prev.y0..prev.y1 {
                        let s = (y as usize) * dst_stride + (prev.x0 as usize) * 4;
                        let e = (y as usize) * dst_stride + (prev.x1 as usize) * 4;
                        shm_bytes[s..e].fill(0);
                    }
                }
                prev
            } else {
                // If SlotPool grew/remapped its mmap, zero once cleanly to avoid any stale residue.
                if self.slot_dirty.len() >= 3 {
                    shm_bytes.fill(0);
                    self.slot_dirty.clear();
                    PxRect {
                        x0: 0,
                        y0: 0,
                        x1: pw,
                        y1: ph,
                    }
                } else {
                    PxRect::empty()
                }
            };

            if !curr.is_empty() {
                let cw = curr.x1 - curr.x0;
                let ch = curr.y1 - curr.y0;
                let need_new = self
                    .canvas
                    .as_ref()
                    .map(|p| p.width() != cw || p.height() != ch)
                    .unwrap_or(true);
                if need_new {
                    self.canvas = Pixmap::new(cw, ch);
                }
                if let Some(pm) = self.canvas.as_mut() {
                    pm.data_mut().fill(0);
                    let ox = -(curr.x0 as f32) / dpr;
                    let oy = -(curr.y0 as f32) / dpr;
                    self.renderer.render_scene(
                        pm,
                        &self.assets,
                        &self.engine,
                        &self.ui,
                        self.engine.theme_dark,
                        dpr,
                        (ox, oy),
                    );
                    let src = pm.data();
                    let src_stride = (cw as usize) * 4;
                    for row in 0..ch as usize {
                        let d_row = ((curr.y0 as usize) + row) * dst_stride + (curr.x0 as usize) * 4;
                        let s_row = row * src_stride;
                        for col in 0..cw as usize {
                            let si = s_row + col * 4;
                            let di = d_row + col * 4;
                            shm_bytes[di] = src[si + 2];
                            shm_bytes[di + 1] = src[si + 1];
                            shm_bytes[di + 2] = src[si];
                            shm_bytes[di + 3] = src[si + 3];
                        }
                    }
                }
            }
            self.slot_dirty.insert(buf_key, curr);

            self.update_keyboard_mode();
            self.update_input_region();

            let surf = self.layer.wl_surface();
            if let (Some(vp), Some(_)) = (&self.viewport, self.frac_scale_120) {
                // wp_fractional_scale_v1 requires wl_surface buffer scale = 1 with viewport destination.
                surf.set_buffer_scale(1);
                vp.set_destination(self.width as i32, self.height as i32);
            } else {
                surf.set_buffer_scale(self.int_scale as i32);
            }
            if !old.is_empty() {
                surf.damage_buffer(
                    old.x0 as i32,
                    old.y0 as i32,
                    (old.x1 - old.x0) as i32,
                    (old.y1 - old.y0) as i32,
                );
            }
            if !curr.is_empty() {
                surf.damage_buffer(
                    curr.x0 as i32,
                    curr.y0 as i32,
                    (curr.x1 - curr.x0) as i32,
                    (curr.y1 - curr.y0) as i32,
                );
            }
            let _ = buffer.attach_to(surf);
            self.layer.commit();
        }

        fn step_and_draw(&mut self) -> Duration {
            let now = Instant::now();
            let dt = now.duration_since(self.last_tick).as_secs_f32();
            self.last_tick = now;

            let hold = self.ui.hovered || self.ui.picker_open;
            let engine_dirty = self.engine.step(&self.assets, dt, hold);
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

            if let Some(dk) = self.theme_watcher.poll() {
                if dk != self.engine.theme_dark {
                    self.engine.theme_dark = dk;
                    self.needs_redraw = true;
                }
            }

            if engine_dirty || dock_moving || self.needs_redraw {
                self.draw_frame();
            }

            let speech_fading = self.engine.speech.t > 0.0
                && (self.engine.speech.t < 0.40
                    || (self.engine.speech.max_t - self.engine.speech.t) < 0.16);
            let fast = self.engine.needs_fast_tick() || dock_moving || speech_fading;
            if fast {
                Duration::from_millis(16)
            } else {
                Duration::from_millis(120)
            }
        }

        fn handle_press(&mut self, button: u32, px: f32, py: f32) {
            if self.ui.picker_open {
                if Renderer::picker_rect(&self.engine).contains(px, py) {
                    if button == BTN_LEFT {
                        if Renderer::picker_close_rect(&self.engine).contains(px, py) {
                            self.ui.picker_open = false;
                            self.ui.picker_search.clear();
                            return;
                        }
                        if Renderer::picker_gacha_rect(&self.engine).contains(px, py) {
                            self.engine
                                .roll_random_char(&self.assets, self.ui.picker_filter);
                            self.sync_sprite();
                            self.save_now();
                            return;
                        }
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
                                return;
                            }
                        }
                        if Renderer::picker_prev_rect(&self.engine).contains(px, py)
                            && self.ui.picker_page > 0
                        {
                            self.ui.picker_page -= 1;
                            return;
                        }
                        if Renderer::picker_next_rect(&self.engine).contains(px, py)
                            && self.ui.picker_page < self.picker_max_page()
                        {
                            self.ui.picker_page += 1;
                            return;
                        }
                    }
                    let list = self.assets.filter(
                        self.ui.picker_filter,
                        &self.engine.favs,
                        &self.ui.picker_search,
                    );
                    let page_size = Renderer::picker_page_size(&self.engine);
                    for s in 0..page_size {
                        if !Renderer::picker_cell_rect(&self.engine, s).contains(px, py) {
                            continue;
                        }
                        let idx = self.ui.picker_page * page_size + s;
                        if let Some(&ci) = list.get(idx) {
                            if button == BTN_RIGHT {
                                self.engine.toggle_favorite(ci);
                                self.save_now();
                            } else if button == BTN_LEFT {
                                self.engine.set_char(&self.assets, ci);
                                self.sync_sprite();
                                self.save_now();
                                self.ui.picker_open = false;
                            }
                        }
                        return;
                    }
                    return;
                } else if !Renderer::dock_bar_rect(&self.engine).contains(px, py)
                    && !(button == BTN_RIGHT && self.engine.hit_unit(px, py))
                {
                    self.ui.picker_open = false;
                }
            }

            if button == BTN_RIGHT {
                if self.engine.hit_unit(px, py) {
                    self.pressing_right_unit = true;
                    self.press_pos = (px, py);
                    self.dragging_aim = false;
                }
                return;
            }

            if button != BTN_LEFT {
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
                        self.exit = true;
                    }
                }
                return;
            }

            if self.engine.hit_unit(px, py) {
                self.pressing_left_unit = true;
                self.press_pos = (px, py);
                self.dragging_move = false;
            }
        }

        fn handle_release(&mut self, button: u32) {
            if button == BTN_RIGHT && self.pressing_right_unit {
                self.pressing_right_unit = false;
                if self.dragging_aim {
                    self.dragging_aim = false;
                    self.engine.release_drag_aim(&self.assets);
                } else {
                    self.ui.picker_open = !self.ui.picker_open;
                }
                return;
            }
            if button == BTN_LEFT && self.pressing_launch_btn {
                self.pressing_launch_btn = false;
                if self.dragging_aim {
                    self.dragging_aim = false;
                    self.engine.release_drag_aim(&self.assets);
                } else {
                    self.engine.launch_random_pinball(&self.assets);
                }
                return;
            }
            if button != BTN_LEFT || !self.pressing_left_unit {
                return;
            }
            self.pressing_left_unit = false;
            if self.dragging_move {
                self.dragging_move = false;
                self.engine.end_drag_move();
            } else {
                let now = Instant::now();
                let is_dbl = now.duration_since(self.last_click_time) < Duration::from_millis(340);
                self.last_click_time = now;
                if is_dbl {
                    self.engine.play_special(&self.assets);
                    self.last_click_time = now - Duration::from_secs(5);
                } else {
                    self.engine.poke_unit(&self.assets);
                }
            }
        }

        fn handle_motion(&mut self, px: f32, py: f32) {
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
                    && (px - self.press_pos.0).hypot(py - self.press_pos.1) > 8.0
                {
                    self.dragging_move = true;
                    self.ui.picker_open = false;
                    self.engine.begin_drag_move(self.press_pos.0, self.press_pos.1);
                }
                if self.dragging_move {
                    self.engine.update_drag_move(px, py);
                }
            }

            if self.pressing_right_unit || self.pressing_launch_btn {
                let thresh = if self.pressing_launch_btn { 8.0 } else { 10.0 };
                if !self.dragging_aim
                    && (px - self.press_pos.0).hypot(py - self.press_pos.1) > thresh
                {
                    self.dragging_aim = true;
                    self.ui.picker_open = false;
                    self.engine.begin_drag_aim(px, py);
                }
                if self.dragging_aim {
                    self.engine.update_drag_aim(px, py);
                }
            }
        }
    }

    impl Dispatch<wp_viewporter::WpViewporter, ()> for LayerApp {
        fn event(
            _: &mut Self,
            _: &wp_viewporter::WpViewporter,
            _: wp_viewporter::Event,
            _: &(),
            _: &Connection,
            _: &QueueHandle<Self>,
        ) {
        }
    }

    impl Dispatch<wp_viewport::WpViewport, ()> for LayerApp {
        fn event(
            _: &mut Self,
            _: &wp_viewport::WpViewport,
            _: wp_viewport::Event,
            _: &(),
            _: &Connection,
            _: &QueueHandle<Self>,
        ) {
        }
    }

    impl Dispatch<wp_fractional_scale_manager_v1::WpFractionalScaleManagerV1, ()> for LayerApp {
        fn event(
            _: &mut Self,
            _: &wp_fractional_scale_manager_v1::WpFractionalScaleManagerV1,
            _: wp_fractional_scale_manager_v1::Event,
            _: &(),
            _: &Connection,
            _: &QueueHandle<Self>,
        ) {
        }
    }

    impl Dispatch<wp_fractional_scale_v1::WpFractionalScaleV1, ()> for LayerApp {
        fn event(
            state: &mut Self,
            _: &wp_fractional_scale_v1::WpFractionalScaleV1,
            event: wp_fractional_scale_v1::Event,
            _: &(),
            _: &Connection,
            _: &QueueHandle<Self>,
        ) {
            if let wp_fractional_scale_v1::Event::PreferredScale { scale } = event {
                let s = scale.max(60);
                if state.frac_scale_120 != Some(s) {
                    state.frac_scale_120 = Some(s);
                    state.pool = None;
                    state.slot_dirty.clear();
                    state.needs_redraw = true;
                    if state.configured {
                        state.draw_frame();
                    }
                }
            }
        }
    }

    impl CompositorHandler for LayerApp {
        fn scale_factor_changed(
            &mut self,
            _: &Connection,
            _: &QueueHandle<Self>,
            _: &wl_surface::WlSurface,
            new_factor: i32,
        ) {
            let nf = new_factor.max(1) as u32;
            if nf != self.int_scale {
                self.int_scale = nf;
                if self.frac_scale_120.is_none() {
                    self.pool = None;
                    self.slot_dirty.clear();
                    self.needs_redraw = true;
                }
            }
        }
        fn transform_changed(
            &mut self,
            _: &Connection,
            _: &QueueHandle<Self>,
            _: &wl_surface::WlSurface,
            _: wl_output::Transform,
        ) {
        }
        fn frame(
            &mut self,
            _: &Connection,
            _: &QueueHandle<Self>,
            _: &wl_surface::WlSurface,
            _: u32,
        ) {
        }
        fn surface_enter(
            &mut self,
            _: &Connection,
            _: &QueueHandle<Self>,
            _: &wl_surface::WlSurface,
            _: &wl_output::WlOutput,
        ) {
        }
        fn surface_leave(
            &mut self,
            _: &Connection,
            _: &QueueHandle<Self>,
            _: &wl_surface::WlSurface,
            _: &wl_output::WlOutput,
        ) {
        }
    }

    impl OutputHandler for LayerApp {
        fn output_state(&mut self) -> &mut OutputState {
            &mut self.output_state
        }
        fn new_output(&mut self, _: &Connection, _: &QueueHandle<Self>, _: wl_output::WlOutput) {}
        fn update_output(&mut self, _: &Connection, _: &QueueHandle<Self>, _: wl_output::WlOutput) {}
        fn output_destroyed(
            &mut self,
            _: &Connection,
            _: &QueueHandle<Self>,
            _: wl_output::WlOutput,
        ) {
        }
    }

    impl LayerShellHandler for LayerApp {
        fn closed(&mut self, _: &Connection, _: &QueueHandle<Self>, _: &LayerSurface) {
            self.exit = true;
        }

        fn configure(
            &mut self,
            _: &Connection,
            _: &QueueHandle<Self>,
            _: &LayerSurface,
            configure: LayerSurfaceConfigure,
            _: u32,
        ) {
            let nw = if configure.new_size.0 > 0 {
                configure.new_size.0
            } else {
                1280
            };
            let nh = if configure.new_size.1 > 0 {
                configure.new_size.1
            } else {
                720
            };
            if nw != self.width || nh != self.height {
                self.width = nw;
                self.height = nh;
                self.pool = None;
                self.slot_dirty.clear();
            }
            self.engine.set_stage_size(nw as f32, nh as f32);
            self.configured = true;
            self.needs_redraw = true;
            self.draw_frame();
        }
    }

    impl SeatHandler for LayerApp {
        fn seat_state(&mut self) -> &mut SeatState {
            &mut self.seat_state
        }
        fn new_seat(&mut self, _: &Connection, _: &QueueHandle<Self>, _: wl_seat::WlSeat) {}
        fn new_capability(
            &mut self,
            _: &Connection,
            qh: &QueueHandle<Self>,
            seat: wl_seat::WlSeat,
            capability: Capability,
        ) {
            if capability == Capability::Keyboard && self.keyboard.is_none() {
                self.keyboard = self.seat_state.get_keyboard(qh, &seat, None).ok();
            }
            if capability == Capability::Pointer && self.pointer.is_none() {
                self.pointer = self.seat_state.get_pointer(qh, &seat).ok();
            }
        }
        fn remove_capability(
            &mut self,
            _: &Connection,
            _: &QueueHandle<Self>,
            _: wl_seat::WlSeat,
            capability: Capability,
        ) {
            if capability == Capability::Keyboard {
                if let Some(kb) = self.keyboard.take() {
                    kb.release();
                }
            }
            if capability == Capability::Pointer {
                if let Some(pt) = self.pointer.take() {
                    pt.release();
                }
            }
        }
        fn remove_seat(&mut self, _: &Connection, _: &QueueHandle<Self>, _: wl_seat::WlSeat) {}
    }

    impl KeyboardHandler for LayerApp {
        fn enter(
            &mut self,
            _: &Connection,
            _: &QueueHandle<Self>,
            _: &wl_keyboard::WlKeyboard,
            _: &wl_surface::WlSurface,
            _: u32,
            _: &[u32],
            _: &[Keysym],
        ) {
        }
        fn leave(
            &mut self,
            _: &Connection,
            _: &QueueHandle<Self>,
            _: &wl_keyboard::WlKeyboard,
            _: &wl_surface::WlSurface,
            _: u32,
        ) {
        }
        fn press_key(
            &mut self,
            _: &Connection,
            _: &QueueHandle<Self>,
            _: &wl_keyboard::WlKeyboard,
            _: u32,
            event: KeyEvent,
        ) {
            if self.ui.picker_open {
                if event.keysym == Keysym::Escape {
                    if !self.ui.picker_search.is_empty() {
                        self.ui.picker_search.clear();
                        self.ui.picker_page = 0;
                    } else {
                        self.ui.picker_open = false;
                    }
                } else if event.keysym == Keysym::BackSpace {
                    self.ui.picker_search.pop();
                    self.ui.picker_page = 0;
                } else if event.keysym == Keysym::Left && self.ui.picker_page > 0 {
                    self.ui.picker_page -= 1;
                } else if event.keysym == Keysym::Right
                    && self.ui.picker_page < self.picker_max_page()
                {
                    self.ui.picker_page += 1;
                } else if let Some(txt) = event.utf8 {
                    if txt.chars().all(|c| !c.is_control()) {
                        self.ui.picker_search.push_str(&txt);
                        self.ui.picker_page = 0;
                    }
                }
                self.needs_redraw = true;
                self.draw_frame();
            }
        }
        fn release_key(
            &mut self,
            _: &Connection,
            _: &QueueHandle<Self>,
            _: &wl_keyboard::WlKeyboard,
            _: u32,
            _: KeyEvent,
        ) {
        }
        fn update_modifiers(
            &mut self,
            _: &Connection,
            _: &QueueHandle<Self>,
            _: &wl_keyboard::WlKeyboard,
            _: u32,
            _: Modifiers,
            _: u32,
        ) {
        }
    }

    impl PointerHandler for LayerApp {
        fn pointer_frame(
            &mut self,
            _: &Connection,
            _: &QueueHandle<Self>,
            _: &wl_pointer::WlPointer,
            events: &[PointerEvent],
        ) {
            let mut dirty = false;
            for ev in events {
                if &ev.surface != self.layer.wl_surface() {
                    continue;
                }
                let (px, py) = (ev.position.0 as f32, ev.position.1 as f32);
                match ev.kind {
                    PointerEventKind::Enter { .. } | PointerEventKind::Motion { .. } => {
                        self.handle_motion(px, py);
                        dirty = true;
                    }
                    PointerEventKind::Leave { .. } => {
                        self.ui.hovered = false;
                        self.ui.hovered_dock = None;
                        self.ui.picker_hover_cell = None;
                        dirty = true;
                    }
                    PointerEventKind::Press { button, .. } => {
                        self.handle_press(button, px, py);
                        dirty = true;
                    }
                    PointerEventKind::Release { button, .. } => {
                        self.handle_release(button);
                        dirty = true;
                    }
                    PointerEventKind::Axis { vertical, .. } => {
                        if self.ui.picker_open {
                            let dy = vertical.absolute;
                            if dy < 0.0 && self.ui.picker_page > 0 {
                                self.ui.picker_page -= 1;
                                dirty = true;
                            } else if dy > 0.0 && self.ui.picker_page < self.picker_max_page() {
                                self.ui.picker_page += 1;
                                dirty = true;
                            }
                        }
                    }
                }
            }
            if dirty {
                self.needs_redraw = true;
                self.draw_frame();
            }
        }
    }

    impl ShmHandler for LayerApp {
        fn shm_state(&mut self) -> &mut Shm {
            &mut self.shm
        }
    }

    delegate_compositor!(LayerApp);
    delegate_output!(LayerApp);
    delegate_shm!(LayerApp);
    delegate_seat!(LayerApp);
    delegate_keyboard!(LayerApp);
    delegate_pointer!(LayerApp);
    delegate_layer!(LayerApp);
    delegate_registry!(LayerApp);

    impl ProvidesRegistryState for LayerApp {
        fn registry(&mut self) -> &mut RegistryState {
            &mut self.registry_state
        }
        registry_handlers![OutputState, SeatState];
    }

    pub fn try_run(
        mut assets: AssetStore,
        engine: PetEngine,
        state_path: PathBuf,
    ) -> Result<(), (AssetStore, PetEngine, PathBuf)> {
        let Ok(conn) = Connection::connect_to_env() else {
            return Err((assets, engine, state_path));
        };
        let Ok((globals, event_queue)) = registry_queue_init::<LayerApp>(&conn) else {
            return Err((assets, engine, state_path));
        };
        let qh = event_queue.handle();
        let Ok(compositor) = CompositorState::bind(&globals, &qh) else {
            return Err((assets, engine, state_path));
        };
        let Ok(layer_shell) = LayerShell::bind(&globals, &qh) else {
            return Err((assets, engine, state_path));
        };
        let Ok(shm) = Shm::bind(&globals, &qh) else {
            return Err((assets, engine, state_path));
        };

        let surface = compositor.create_surface(&qh);
        // Bind wp_viewporter + wp_fractional_scale_v1 for exact 1:1 physical pixel rendering!
        let (viewport, frac_scale) = match (
            globals.bind::<wp_viewporter::WpViewporter, _, _>(&qh, 1..=1, ()),
            globals.bind::<wp_fractional_scale_manager_v1::WpFractionalScaleManagerV1, _, _>(
                &qh,
                1..=1,
                (),
            ),
        ) {
            (Ok(vpr), Ok(fsm)) => {
                let vp = vpr.get_viewport(&surface, &qh, ());
                let fs = fsm.get_fractional_scale(&surface, &qh, ());
                (Some(vp), Some(fs))
            }
            _ => (None, None),
        };

        let layer = layer_shell.create_layer_surface(
            &qh,
            surface,
            Layer::Overlay,
            Some("stella"),
            None,
        );
        layer.set_anchor(Anchor::TOP | Anchor::BOTTOM | Anchor::LEFT | Anchor::RIGHT);
        layer.set_size(0, 0);
        layer.set_exclusive_zone(-1);
        layer.set_keyboard_interactivity(KeyboardInteractivity::None);
        layer.commit();

        assets.ensure_unit(engine.unit.char_idx);
        let (theme_watcher, sys_dark) = SystemThemeWatcher::new();
        let mut engine = engine;
        engine.theme_dark = sys_dark;

        let mut app = LayerApp {
            registry_state: RegistryState::new(&globals),
            compositor,
            seat_state: SeatState::new(&globals, &qh),
            output_state: OutputState::new(&globals, &qh),
            shm,
            layer,
            viewport,
            _frac_scale: frac_scale,
            pool: None,
            keyboard: None,
            pointer: None,
            width: 0,
            height: 0,
            int_scale: 1,
            frac_scale_120: None,
            configured: false,
            needs_redraw: true,
            exit: false,
            kb_on_demand: false,
            assets,
            engine,
            ui: UiState::new(),
            renderer: Renderer::new(),
            state_path,
            theme_watcher,
            canvas: None,
            slot_dirty: HashMap::new(),
            last_region_key: Vec::new(),
            last_tick: Instant::now(),
            press_pos: (0.0, 0.0),
            pressing_left_unit: false,
            dragging_move: false,
            pressing_right_unit: false,
            pressing_launch_btn: false,
            dragging_aim: false,
            last_click_time: Instant::now() - Duration::from_secs(5),
        };

        let mut event_loop: EventLoop<LayerApp> = match EventLoop::try_new() {
            Ok(el) => el,
            Err(_) => return Err((app.assets, app.engine, app.state_path)),
        };
        let handle = event_loop.handle();
        let _ = WaylandSource::new(conn, event_queue).insert(handle.clone());
        let _ = handle.insert_source(Timer::immediate(), |_, _, state: &mut LayerApp| {
            let next = state.step_and_draw();
            TimeoutAction::ToDuration(next)
        });

        while !app.exit {
            if event_loop
                .dispatch(Some(Duration::from_millis(80)), &mut app)
                .is_err()
            {
                break;
            }
        }
        app.save_now();
        Ok(())
    }
}

#[cfg(not(target_os = "linux"))]
mod imp {
    use super::*;
    pub fn try_run(
        assets: AssetStore,
        engine: PetEngine,
        state_path: PathBuf,
    ) -> Result<(), (AssetStore, PetEngine, PathBuf)> {
        Err((assets, engine, state_path))
    }
}

pub use imp::try_run;
