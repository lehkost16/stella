use crate::assets::AssetStore;
use crate::pet::PetEngine;
use std::path::PathBuf;

#[cfg(target_os = "linux")]
mod imp {
    use super::*;
    use crate::input::{InputController, PointerBtn};
    use crate::render::{LogicalRect, Renderer, UiState};
    use crate::theme::SystemThemeWatcher;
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
        wake_now: bool,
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
        input: InputController,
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
            let key: Vec<(i32, i32, i32, i32)> = if self.input.is_pointer_grabbed() {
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

        fn next_delay(&self) -> Duration {
            let target = if (self.ui.hovered || self.ui.picker_open) && !self.input.is_dragging() {
                1.0
            } else {
                0.0
            };
            let dock_moving = (self.ui.dock_alpha - target).abs() >= 0.01;
            if dock_moving || self.input.has_pending_click() {
                return Duration::from_millis(16);
            }
            self.engine
                .next_tick_delay(self.ui.hovered || self.ui.picker_open)
        }

        fn step_and_draw(&mut self) -> Duration {
            let now = Instant::now();
            let dt = now.duration_since(self.last_tick).as_secs_f32();
            self.last_tick = now;

            self.engine.on_battery = self.theme_watcher.poll_on_battery();
            let pending_fired = self.input.poll_pending(&self.assets, &mut self.engine);
            let hold = self.ui.hovered || self.ui.picker_open;
            let engine_dirty = self.engine.step(&self.assets, dt, hold) || pending_fired;
            self.sync_sprite();

            let target = if (self.ui.hovered || self.ui.picker_open) && !self.input.is_dragging() {
                1.0
            } else {
                0.0
            };
            let dock_moving = (self.ui.dock_alpha - target).abs() >= 0.01;
            let anim_dt = dt.clamp(0.0, 0.05);
            self.ui.dock_alpha += (target - self.ui.dock_alpha) * (anim_dt * 12.0).min(1.0);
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

            self.next_delay()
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
                    && self.ui.picker_page
                        < InputController::picker_max_page(&self.assets, &self.engine, &self.ui)
                {
                    self.ui.picker_page += 1;
                } else if let Some(txt) = event.utf8 {
                    if txt.chars().all(|c| !c.is_control()) {
                        self.ui.picker_search.push_str(&txt);
                        self.ui.picker_page = 0;
                    }
                }
                self.needs_redraw = true;
                self.wake_now = true;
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
                        self.input.on_motion(px, py, &mut self.engine, &mut self.ui);
                        dirty = true;
                    }
                    PointerEventKind::Leave { .. } => {
                        self.input.on_leave(&mut self.ui);
                        dirty = true;
                    }
                    PointerEventKind::Press { button, .. } => {
                        let btn = match button {
                            BTN_LEFT => Some(PointerBtn::Left),
                            BTN_RIGHT => Some(PointerBtn::Right),
                            _ => None,
                        };
                        if let Some(b) = btn {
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
                                self.exit = true;
                            }
                            dirty = true;
                        }
                    }
                    PointerEventKind::Release { button, .. } => {
                        let btn = match button {
                            BTN_LEFT => Some(PointerBtn::Left),
                            BTN_RIGHT => Some(PointerBtn::Right),
                            _ => None,
                        };
                        if let Some(b) = btn {
                            if self.input.on_release(b, &self.assets, &mut self.engine) {
                                dirty = true;
                            }
                        }
                    }
                    PointerEventKind::Axis { vertical, .. } => {
                        let dy = vertical.absolute;
                        if dy != 0.0
                            && self.input.on_scroll(
                                dy < 0.0,
                                &self.assets,
                                &self.engine,
                                &mut self.ui,
                            )
                        {
                            dirty = true;
                        }
                    }
                }
            }
            if dirty {
                self.needs_redraw = true;
                self.wake_now = true;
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
        engine.on_battery = theme_watcher.on_battery();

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
            wake_now: false,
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
            input: InputController::new(),
        };

        let mut event_loop: EventLoop<LayerApp> = match EventLoop::try_new() {
            Ok(el) => el,
            Err(_) => return Err((app.assets, app.engine, app.state_path)),
        };
        let handle = event_loop.handle();
        let _ = WaylandSource::new(conn, event_queue).insert(handle);

        // Sleep cleanly inside epoll_wait until exact next timer or Wayland input event (0% idle CPU).
        let mut next_tick_at = Instant::now();
        while !app.exit {
            let wait = next_tick_at.saturating_duration_since(Instant::now());
            if event_loop.dispatch(Some(wait), &mut app).is_err() {
                break;
            }
            let now = Instant::now();
            if now >= next_tick_at {
                let delay = app.step_and_draw();
                next_tick_at = Instant::now() + delay;
            } else if app.wake_now {
                app.wake_now = false;
                let delay = app.next_delay();
                next_tick_at = next_tick_at.min(now + delay);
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
