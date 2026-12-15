use crate::render::LogicalRect;
use winit::window::Window;

#[cfg(target_os = "linux")]
mod imp {
    use super::*;
    use raw_window_handle::{HasDisplayHandle, HasWindowHandle, RawDisplayHandle, RawWindowHandle};
    use wayland_backend::client::ObjectId;
    use wayland_backend::sys::client::Backend;
    use wayland_client::protocol::{wl_compositor, wl_registry, wl_surface};
    use wayland_client::{Connection, Dispatch, EventQueue, Proxy, QueueHandle};

    struct RegState {
        compositor: Option<wl_compositor::WlCompositor>,
    }

    impl Dispatch<wl_registry::WlRegistry, ()> for RegState {
        fn event(
            state: &mut Self,
            reg: &wl_registry::WlRegistry,
            event: wl_registry::Event,
            _: &(),
            _: &Connection,
            qh: &QueueHandle<Self>,
        ) {
            if let wl_registry::Event::Global {
                name,
                interface,
                version,
            } = event
            {
                if interface == "wl_compositor" && state.compositor.is_none() {
                    state.compositor =
                        Some(reg.bind::<wl_compositor::WlCompositor, _, _>(name, version.min(4), qh, ()));
                }
            }
        }
    }

    impl Dispatch<wl_compositor::WlCompositor, ()> for RegState {
        fn event(
            _: &mut Self,
            _: &wl_compositor::WlCompositor,
            _: wl_compositor::Event,
            _: &(),
            _: &Connection,
            _: &QueueHandle<Self>,
        ) {
        }
    }

    impl Dispatch<wayland_client::protocol::wl_region::WlRegion, ()> for RegState {
        fn event(
            _: &mut Self,
            _: &wayland_client::protocol::wl_region::WlRegion,
            _: wayland_client::protocol::wl_region::Event,
            _: &(),
            _: &Connection,
            _: &QueueHandle<Self>,
        ) {
        }
    }

    pub struct InputRegion {
        conn: Connection,
        queue: EventQueue<RegState>,
        state: RegState,
        surface: wl_surface::WlSurface,
        last_key: Vec<(i32, i32, i32, i32)>,
    }

    impl InputRegion {
        pub fn new(window: &Window) -> Option<Self> {
            let dh = window.display_handle().ok()?.as_raw();
            let wh = window.window_handle().ok()?.as_raw();
            let (disp_ptr, surf_ptr) = match (dh, wh) {
                (RawDisplayHandle::Wayland(d), RawWindowHandle::Wayland(w)) => {
                    (d.display.as_ptr(), w.surface.as_ptr())
                }
                _ => return None,
            };

            let backend = unsafe { Backend::from_foreign_display(disp_ptr.cast()) };
            let conn = Connection::from_backend(backend);
            let display = conn.display();
            let mut queue: EventQueue<RegState> = conn.new_event_queue();
            let qh = queue.handle();
            let mut state = RegState { compositor: None };
            let _reg = display.get_registry(&qh, ());
            let _ = queue.roundtrip(&mut state);
            state.compositor.as_ref()?;

            let sid = unsafe {
                ObjectId::from_ptr(wl_surface::WlSurface::interface(), surf_ptr.cast()).ok()?
            };
            let surface = wl_surface::WlSurface::from_id(&conn, sid).ok()?;
            Some(Self {
                conn,
                queue,
                state,
                surface,
                last_key: Vec::new(),
            })
        }

        pub fn set_rects(&mut self, rects: &[LogicalRect]) {
            let key: Vec<(i32, i32, i32, i32)> = rects
                .iter()
                .map(|r| {
                    (
                        r.x.floor() as i32,
                        r.y.floor() as i32,
                        r.w.ceil().max(1.0) as i32,
                        r.h.ceil().max(1.0) as i32,
                    )
                })
                .collect();
            if key == self.last_key {
                return;
            }
            self.last_key = key;
            let Some(comp) = &self.state.compositor else {
                return;
            };
            let qh = self.queue.handle();
            let region = comp.create_region(&qh, ());
            for &(x, y, w, h) in &self.last_key {
                region.add(x, y, w, h);
            }
            self.surface.set_input_region(Some(&region));
            region.destroy();
            let _ = self.conn.flush();
        }
    }
}

#[cfg(not(target_os = "linux"))]
mod imp {
    use super::*;
    pub struct InputRegion;
    impl InputRegion {
        pub fn new(_window: &Window) -> Option<Self> {
            None
        }
        pub fn set_rects(&mut self, _rects: &[LogicalRect]) {}
    }
}

pub use imp::InputRegion;
