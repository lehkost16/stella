#[cfg(not(target_os = "windows"))]
mod imp {
    use std::sync::Arc;
    use tiny_skia::Pixmap;
    use wgpu::{
        BindGroup, BindGroupDescriptor, BindGroupEntry, BindGroupLayout, BindGroupLayoutDescriptor,
        BindGroupLayoutEntry, BindingResource, BindingType, BlendState, ColorTargetState,
        ColorWrites, CompositeAlphaMode, Device, Extent3d, FilterMode, FragmentState, Instance,
        LoadOp, Operations, Origin3d, PipelineLayoutDescriptor, PresentMode, Queue,
        RenderPassColorAttachment, RenderPassDescriptor, RenderPipeline, RenderPipelineDescriptor,
        Sampler, SamplerBindingType, SamplerDescriptor, ShaderModuleDescriptor, ShaderSource,
        ShaderStages, StoreOp, Surface, SurfaceConfiguration, TexelCopyBufferLayout,
        TexelCopyTextureInfo, Texture, TextureAspect, TextureDescriptor, TextureDimension,
        TextureFormat, TextureSampleType, TextureUsages, TextureViewDescriptor,
        TextureViewDimension, VertexState,
    };
    use winit::window::Window;

    const SHADER_WGSL: &str = r#"
struct VsOut {
    @builtin(position) pos: vec4<f32>,
    @location(0) uv: vec2<f32>,
};

@vertex
fn vs_main(@builtin(vertex_index) idx: u32) -> VsOut {
    var out: VsOut;
    let x = f32((idx << 1u) & 2u);
    let y = f32(idx & 2u);
    out.pos = vec4<f32>(x * 2.0 - 1.0, 1.0 - y * 2.0, 0.0, 1.0);
    out.uv = vec2<f32>(x, y);
    return out;
}

@group(0) @binding(0) var u_tex: texture_2d<f32>;
@group(0) @binding(1) var u_samp: sampler;

@fragment
fn fs_main(in: VsOut) -> @location(0) vec4<f32> {
    return textureSample(u_tex, u_samp, in.uv);
}

@fragment
fn fs_main_post(in: VsOut) -> @location(0) vec4<f32> {
    let c = textureSample(u_tex, u_samp, in.uv);
    if (c.a > 0.0001) {
        return vec4<f32>(c.rgb / c.a, c.a);
    }
    return vec4<f32>(0.0, 0.0, 0.0, 0.0);
}
"#;

    pub struct GpuPresenter {
    surface: Surface<'static>,
    device: Device,
    queue: Queue,
    config: SurfaceConfiguration,
    pipeline: RenderPipeline,
    bgl: BindGroupLayout,
    sampler: Sampler,
    texture: Texture,
    bind_group: BindGroup,
    tex_w: u32,
    tex_h: u32,
}

impl GpuPresenter {
    pub fn new(window: Arc<Window>) -> Result<Self, String> {
        let size = window.inner_size();
        let w = size.width.max(1);
        let h = size.height.max(1);

        let instance = Instance::default();
        let surface = instance
            .create_surface(window)
            .map_err(|e| format!("create_surface: {e}"))?;
        let adapter = pollster::block_on(instance.request_adapter(&wgpu::RequestAdapterOptions {
            power_preference: wgpu::PowerPreference::LowPower,
            compatible_surface: Some(&surface),
            force_fallback_adapter: false,
        }))
        .ok_or_else(|| "No compatible GPU adapter found".to_string())?;

        let (device, queue) = pollster::block_on(adapter.request_device(
            &wgpu::DeviceDescriptor {
                label: Some("wf-pet-device"),
                required_features: wgpu::Features::empty(),
                required_limits: wgpu::Limits::downlevel_webgl2_defaults()
                    .using_resolution(adapter.limits()),
                memory_hints: wgpu::MemoryHints::MemoryUsage,
            },
            None,
        ))
        .map_err(|e| format!("request_device: {e}"))?;

        let caps = surface.get_capabilities(&adapter);
        // Prefer non-sRGB surface so tiny-skia's sRGB premultiplied bytes pass through untouched.
        let format = caps
            .formats
            .iter()
            .copied()
            .find(|f| !f.is_srgb())
            .unwrap_or(caps.formats[0]);

        let alpha_mode = if caps.alpha_modes.contains(&CompositeAlphaMode::PreMultiplied) {
            CompositeAlphaMode::PreMultiplied
        } else if caps.alpha_modes.contains(&CompositeAlphaMode::PostMultiplied) {
            CompositeAlphaMode::PostMultiplied
        } else {
            caps.alpha_modes[0]
        };

        let config = SurfaceConfiguration {
            usage: TextureUsages::RENDER_ATTACHMENT,
            format,
            width: w,
            height: h,
            present_mode: PresentMode::Fifo,
            alpha_mode,
            view_formats: vec![],
            desired_maximum_frame_latency: 2,
        };
        surface.configure(&device, &config);

        let bgl = device.create_bind_group_layout(&BindGroupLayoutDescriptor {
            label: Some("quad-bgl"),
            entries: &[
                BindGroupLayoutEntry {
                    binding: 0,
                    visibility: ShaderStages::FRAGMENT,
                    ty: BindingType::Texture {
                        multisampled: false,
                        view_dimension: TextureViewDimension::D2,
                        sample_type: TextureSampleType::Float { filterable: true },
                    },
                    count: None,
                },
                BindGroupLayoutEntry {
                    binding: 1,
                    visibility: ShaderStages::FRAGMENT,
                    ty: BindingType::Sampler(SamplerBindingType::Filtering),
                    count: None,
                },
            ],
        });

        let shader = device.create_shader_module(ShaderModuleDescriptor {
            label: Some("quad-wgsl"),
            source: ShaderSource::Wgsl(SHADER_WGSL.into()),
        });
        let layout = device.create_pipeline_layout(&PipelineLayoutDescriptor {
            label: Some("quad-pl"),
            bind_group_layouts: &[&bgl],
            push_constant_ranges: &[],
        });
        let frag_entry = if alpha_mode == CompositeAlphaMode::PostMultiplied {
            // Un-premultiply tiny-skia bytes for PostMultiplied compositors (e.g. macOS Metal).
            "fs_main_post"
        } else {
            "fs_main"
        };
        let pipeline = device.create_render_pipeline(&RenderPipelineDescriptor {
            label: Some("quad-pipe"),
            layout: Some(&layout),
            vertex: VertexState {
                module: &shader,
                entry_point: Some("vs_main"),
                buffers: &[],
                compilation_options: Default::default(),
            },
            fragment: Some(FragmentState {
                module: &shader,
                entry_point: Some(frag_entry),
                targets: &[Some(ColorTargetState {
                    format,
                    blend: Some(BlendState::REPLACE),
                    write_mask: ColorWrites::ALL,
                })],
                compilation_options: Default::default(),
            }),
            primitive: Default::default(),
            depth_stencil: None,
            multisample: Default::default(),
            multiview: None,
            cache: None,
        });

        let sampler = device.create_sampler(&SamplerDescriptor {
            mag_filter: FilterMode::Nearest,
            min_filter: FilterMode::Nearest,
            ..Default::default()
        });

        let (texture, bind_group) = Self::create_tex(&device, &bgl, &sampler, w, h, format.is_srgb());
        Ok(Self {
            surface,
            device,
            queue,
            config,
            pipeline,
            bgl,
            sampler,
            texture,
            bind_group,
            tex_w: w,
            tex_h: h,
        })
    }

    fn create_tex(
        device: &Device,
        bgl: &BindGroupLayout,
        sampler: &Sampler,
        w: u32,
        h: u32,
        srgb: bool,
    ) -> (Texture, BindGroup) {
        let texture = device.create_texture(&TextureDescriptor {
            label: Some("canvas-tex"),
            size: Extent3d {
                width: w,
                height: h,
                depth_or_array_layers: 1,
            },
            mip_level_count: 1,
            sample_count: 1,
            dimension: TextureDimension::D2,
            format: if srgb {
                TextureFormat::Rgba8UnormSrgb
            } else {
                TextureFormat::Rgba8Unorm
            },
            usage: TextureUsages::TEXTURE_BINDING | TextureUsages::COPY_DST,
            view_formats: &[],
        });
        let view = texture.create_view(&TextureViewDescriptor::default());
        let bg = device.create_bind_group(&BindGroupDescriptor {
            label: Some("canvas-bg"),
            layout: bgl,
            entries: &[
                BindGroupEntry {
                    binding: 0,
                    resource: BindingResource::TextureView(&view),
                },
                BindGroupEntry {
                    binding: 1,
                    resource: BindingResource::Sampler(sampler),
                },
            ],
        });
        (texture, bg)
    }

    pub fn resize(&mut self, w: u32, h: u32) {
        let w = w.max(1);
        let h = h.max(1);
        if self.config.width == w && self.config.height == h {
            return;
        }
        self.config.width = w;
        self.config.height = h;
        self.surface.configure(&self.device, &self.config);
        let (t, bg) = Self::create_tex(
            &self.device,
            &self.bgl,
            &self.sampler,
            w,
            h,
            self.config.format.is_srgb(),
        );
        self.texture = t;
        self.bind_group = bg;
        self.tex_w = w;
        self.tex_h = h;
    }

    pub fn present(&mut self, pm: &Pixmap) {
        if pm.width() != self.tex_w || pm.height() != self.tex_h {
            self.resize(pm.width(), pm.height());
        }
        self.queue.write_texture(
            TexelCopyTextureInfo {
                texture: &self.texture,
                mip_level: 0,
                origin: Origin3d::ZERO,
                aspect: TextureAspect::All,
            },
            pm.data(),
            TexelCopyBufferLayout {
                offset: 0,
                bytes_per_row: Some(pm.width() * 4),
                rows_per_image: Some(pm.height()),
            },
            Extent3d {
                width: pm.width(),
                height: pm.height(),
                depth_or_array_layers: 1,
            },
        );

        let frame = match self.surface.get_current_texture() {
            Ok(f) => f,
            Err(wgpu::SurfaceError::Lost | wgpu::SurfaceError::Outdated) => {
                self.surface.configure(&self.device, &self.config);
                return;
            }
            Err(_) => return,
        };
        let view = frame.texture.create_view(&TextureViewDescriptor::default());
        let mut enc = self.device.create_command_encoder(&Default::default());
        {
            let mut rp = enc.begin_render_pass(&RenderPassDescriptor {
                label: Some("present-pass"),
                color_attachments: &[Some(RenderPassColorAttachment {
                    view: &view,
                    resolve_target: None,
                    ops: Operations {
                        load: LoadOp::Clear(wgpu::Color::TRANSPARENT),
                        store: StoreOp::Store,
                    },
                })],
                depth_stencil_attachment: None,
                occlusion_query_set: None,
                timestamp_writes: None,
            });
            rp.set_pipeline(&self.pipeline);
            rp.set_bind_group(0, &self.bind_group, &[]);
            rp.draw(0..3, 0..1);
        }
        self.queue.submit(Some(enc.finish()));
        frame.present();
    }
}
}

/// Native Win32 WS_EX_LAYERED + UpdateLayeredWindow presenter: true per-pixel transparency and
/// automatic alpha==0 click-through on all Windows 10/11 GPUs (wgpu 24 DX12 only exposes Opaque).
#[cfg(target_os = "windows")]
mod imp {
    use raw_window_handle::{HasWindowHandle, RawWindowHandle};
    use std::ffi::c_void;
    use std::ptr;
    use std::sync::Arc;
    use tiny_skia::Pixmap;
    use winit::window::Window;

    type Hwnd = isize;
    type Hdc = isize;
    type Hbitmap = isize;
    type Hgdiobj = isize;

    const GWL_EXSTYLE: i32 = -20;
    const WS_EX_LAYERED: isize = 0x0008_0000;
    const ULW_ALPHA: u32 = 0x0000_0002;
    const AC_SRC_OVER: u8 = 0x00;
    const AC_SRC_ALPHA: u8 = 0x01;
    const BI_RGB: u32 = 0;
    const DIB_RGB_COLORS: u32 = 0;

    #[repr(C)]
    struct Point {
        x: i32,
        y: i32,
    }

    #[repr(C)]
    struct Size {
        cx: i32,
        cy: i32,
    }

    #[repr(C)]
    struct BlendFunction {
        blend_op: u8,
        blend_flags: u8,
        source_constant_alpha: u8,
        alpha_format: u8,
    }

    #[repr(C)]
    struct BitmapInfoHeader {
        bi_size: u32,
        bi_width: i32,
        bi_height: i32,
        bi_planes: u16,
        bi_bit_count: u16,
        bi_compression: u32,
        bi_size_image: u32,
        bi_x_pels_per_meter: i32,
        bi_y_pels_per_meter: i32,
        bi_clr_used: u32,
        bi_clr_important: u32,
    }

    #[repr(C)]
    struct BitmapInfo {
        bmi_header: BitmapInfoHeader,
        bmi_colors: [u32; 1],
    }

    #[link(name = "user32")]
    extern "system" {
        #[cfg(target_pointer_width = "64")]
        fn GetWindowLongPtrW(hwnd: Hwnd, index: i32) -> isize;
        #[cfg(target_pointer_width = "64")]
        fn SetWindowLongPtrW(hwnd: Hwnd, index: i32, new_long: isize) -> isize;
        #[cfg(target_pointer_width = "32")]
        fn GetWindowLongW(hwnd: Hwnd, index: i32) -> isize;
        #[cfg(target_pointer_width = "32")]
        fn SetWindowLongW(hwnd: Hwnd, index: i32, new_long: isize) -> isize;
        fn GetDC(hwnd: Hwnd) -> Hdc;
        fn ReleaseDC(hwnd: Hwnd, hdc: Hdc) -> i32;
        fn UpdateLayeredWindow(
            hwnd: Hwnd,
            hdc_dst: Hdc,
            ppt_dst: *const Point,
            psize: *const Size,
            hdc_src: Hdc,
            ppt_src: *const Point,
            cr_key: u32,
            pblend: *const BlendFunction,
            dw_flags: u32,
        ) -> i32;
    }

    #[link(name = "gdi32")]
    extern "system" {
        fn CreateCompatibleDC(hdc: Hdc) -> Hdc;
        fn DeleteDC(hdc: Hdc) -> i32;
        fn CreateDIBSection(
            hdc: Hdc,
            pbmi: *const BitmapInfo,
            usage: u32,
            ppv_bits: *mut *mut c_void,
            h_section: isize,
            offset: u32,
        ) -> Hbitmap;
        fn SelectObject(hdc: Hdc, h: Hgdiobj) -> Hgdiobj;
        fn DeleteObject(ho: Hgdiobj) -> i32;
    }

    pub struct GpuPresenter {
        hwnd: Hwnd,
        mem_dc: Hdc,
        bmp: Hbitmap,
        old_bmp: Hgdiobj,
        bits: *mut u8,
        w: u32,
        h: u32,
    }

    impl GpuPresenter {
        pub fn new(window: Arc<Window>) -> Result<Self, String> {
            let wh = window
                .window_handle()
                .map_err(|e| format!("window_handle: {e}"))?
                .as_raw();
            let hwnd = match wh {
                RawWindowHandle::Win32(h) => h.hwnd.get(),
                _ => return Err("Expected Win32 window handle".into()),
            };
            unsafe {
                #[cfg(target_pointer_width = "64")]
                {
                    let ex = GetWindowLongPtrW(hwnd, GWL_EXSTYLE);
                    SetWindowLongPtrW(hwnd, GWL_EXSTYLE, ex | WS_EX_LAYERED);
                }
                #[cfg(target_pointer_width = "32")]
                {
                    let ex = GetWindowLongW(hwnd, GWL_EXSTYLE);
                    SetWindowLongW(hwnd, GWL_EXSTYLE, ex | WS_EX_LAYERED);
                }
            }
            let screen_dc = unsafe { GetDC(0) };
            let mem_dc = unsafe { CreateCompatibleDC(screen_dc) };
            unsafe { ReleaseDC(0, screen_dc) };
            if mem_dc == 0 {
                return Err("CreateCompatibleDC failed".into());
            }
            let mut p = Self {
                hwnd,
                mem_dc,
                bmp: 0,
                old_bmp: 0,
                bits: ptr::null_mut(),
                w: 0,
                h: 0,
            };
            let sz = window.inner_size();
            p.resize(sz.width.max(1), sz.height.max(1));
            Ok(p)
        }

        fn release_bitmap(&mut self) {
            if self.bmp != 0 {
                unsafe {
                    if self.old_bmp != 0 {
                        SelectObject(self.mem_dc, self.old_bmp);
                    }
                    DeleteObject(self.bmp);
                }
                self.bmp = 0;
                self.old_bmp = 0;
                self.bits = ptr::null_mut();
            }
        }

        pub fn resize(&mut self, w: u32, h: u32) {
            let w = w.max(1);
            let h = h.max(1);
            if self.w == w && self.h == h && !self.bits.is_null() {
                return;
            }
            self.release_bitmap();
            let bmi = BitmapInfo {
                bmi_header: BitmapInfoHeader {
                    bi_size: std::mem::size_of::<BitmapInfoHeader>() as u32,
                    bi_width: w as i32,
                    // Negative height selects top-down DIB matching tiny-skia row order.
                    bi_height: -(h as i32),
                    bi_planes: 1,
                    bi_bit_count: 32,
                    bi_compression: BI_RGB,
                    bi_size_image: 0,
                    bi_x_pels_per_meter: 0,
                    bi_y_pels_per_meter: 0,
                    bi_clr_used: 0,
                    bi_clr_important: 0,
                },
                bmi_colors: [0],
            };
            let mut raw_bits: *mut c_void = ptr::null_mut();
            let bmp = unsafe {
                CreateDIBSection(self.mem_dc, &bmi, DIB_RGB_COLORS, &mut raw_bits, 0, 0)
            };
            if bmp != 0 && !raw_bits.is_null() {
                let old = unsafe { SelectObject(self.mem_dc, bmp) };
                self.bmp = bmp;
                self.old_bmp = old;
                self.bits = raw_bits as *mut u8;
                self.w = w;
                self.h = h;
            }
        }

        pub fn present(&mut self, pm: &Pixmap) {
            if pm.width() != self.w || pm.height() != self.h {
                self.resize(pm.width(), pm.height());
            }
            if self.bits.is_null() {
                return;
            }
            let src = pm.data();
            let dst = unsafe { std::slice::from_raw_parts_mut(self.bits, src.len()) };
            // Swap premultiplied RGBA8888 (tiny-skia) -> premultiplied BGRA8888 (Win32 AC_SRC_ALPHA).
            for i in (0..src.len()).step_by(4) {
                dst[i] = src[i + 2];
                dst[i + 1] = src[i + 1];
                dst[i + 2] = src[i];
                dst[i + 3] = src[i + 3];
            }
            let sz = Size {
                cx: self.w as i32,
                cy: self.h as i32,
            };
            let pt_src = Point { x: 0, y: 0 };
            let blend = BlendFunction {
                blend_op: AC_SRC_OVER,
                blend_flags: 0,
                source_constant_alpha: 255,
                alpha_format: AC_SRC_ALPHA,
            };
            unsafe {
                let screen_dc = GetDC(0);
                UpdateLayeredWindow(
                    self.hwnd,
                    screen_dc,
                    ptr::null(),
                    &sz,
                    self.mem_dc,
                    &pt_src,
                    0,
                    &blend,
                    ULW_ALPHA,
                );
                ReleaseDC(0, screen_dc);
            }
        }
    }

    impl Drop for GpuPresenter {
        fn drop(&mut self) {
            self.release_bitmap();
            if self.mem_dc != 0 {
                unsafe { DeleteDC(self.mem_dc) };
            }
        }
    }
}

pub use imp::GpuPresenter;
