//! Vulkan (wgpu) 2D batch renderer.
//!
//! All public drawing helpers append triangles to a per-frame buffer. A single
//! `present()` uploads the buffer once, binds one pipeline, and issues one draw
//! per texture/scissor batch. This keeps per-frame allocations and state changes
//! low, which matters on mobile GPUs such as the Mali G72 MP3.

use std::cell::{Cell, RefCell};
use std::collections::HashMap;
use std::sync::Arc;

use bytemuck::{Pod, Zeroable};
use winit::window::Window;

use crate::color::Color;
use crate::math::{Rect, Vec2};
use crate::texture::FilterMode;

pub(crate) const ATLAS_SIZE: u32 = 2048;

#[repr(C)]
#[derive(Clone, Copy, Debug, Pod, Zeroable)]
pub(crate) struct Vertex {
    pub pos: [f32; 2],
    pub uv: [f32; 2],
    pub color: [f32; 4],
}

impl Vertex {
    #[inline]
    fn new(pos: [f32; 2], uv: [f32; 2], color: Color) -> Self {
        Self {
            pos,
            uv,
            color: [color.r, color.g, color.b, color.a],
        }
    }
}

pub(crate) struct GpuTexture {
    pub width: u32,
    pub height: u32,
    pub texture: wgpu::Texture,
    pub view: wgpu::TextureView,
    pub sampler: wgpu::Sampler,
    pub bind_group: wgpu::BindGroup,
    pub filter: FilterMode,
}

pub(crate) struct Gfx {
    #[cfg_attr(not(target_os = "android"), allow(dead_code))]
    pub instance: wgpu::Instance,
    #[cfg_attr(not(target_os = "android"), allow(dead_code))]
    pub adapter: wgpu::Adapter,
    pub device: wgpu::Device,
    pub queue: wgpu::Queue,
    /// `None` while an Android activity is suspended between `Suspended` and
    /// `Resumed`. The device and all textures stay alive across that gap.
    pub surface: Option<wgpu::Surface<'static>>,
    pub config: Option<wgpu::SurfaceConfiguration>,
    #[cfg_attr(not(target_os = "android"), allow(dead_code))]
    pub format: wgpu::TextureFormat,
    pub bind_group_layout: wgpu::BindGroupLayout,
    pub pipeline: wgpu::RenderPipeline,
    pub egui_renderer: egui_wgpu::Renderer,
    pub vertex_buffer: wgpu::Buffer,
    pub vertex_capacity: u64,
    pub textures: HashMap<u64, GpuTexture>,
    pub next_texture: u64,
    pub white: u64,
    pub atlas: u64,
    pub pending_delete: Vec<u64>,
}

thread_local! {
    static RENDERER: RefCell<Option<Gfx>> = const { RefCell::new(None) };
    static SCREEN: Cell<(f32, f32)> = const { Cell::new((1280.0, 720.0)) };
    static DRAW: RefCell<DrawList> = RefCell::new(DrawList::default());
}

#[derive(Default)]
struct DrawList {
    vertices: Vec<Vertex>,
    ranges: Vec<DrawRange>,
    scissor: Option<(u32, u32, u32, u32)>,
    clear: Option<Color>,
}

struct DrawRange {
    start: u32,
    end: u32,
    texture: u64,
    scissor: Option<(u32, u32, u32, u32)>,
}

impl DrawList {
    fn add(&mut self, texture: u64, vertices: &[Vertex]) {
        if vertices.is_empty() {
            return;
        }
        let start = self.vertices.len() as u32;
        self.vertices.extend_from_slice(vertices);
        let end = self.vertices.len() as u32;
        if let Some(last) = self.ranges.last_mut() {
            if last.texture == texture && last.scissor == self.scissor {
                last.end = end;
                return;
            }
        }
        self.ranges.push(DrawRange {
            start,
            end,
            texture,
            scissor: self.scissor,
        });
    }
}

const SHADER: &str = r#"
struct VsOut {
    @builtin(position) pos: vec4<f32>,
    @location(0) uv: vec2<f32>,
    @location(1) color: vec4<f32>,
};

@group(0) @binding(0) var t: texture_2d<f32>;
@group(0) @binding(1) var s: sampler;

@vertex
fn vs_main(@location(0) pos: vec2<f32>, @location(1) uv: vec2<f32>, @location(2) color: vec4<f32>) -> VsOut {
    var out: VsOut;
    out.pos = vec4<f32>(pos, 0.0, 1.0);
    out.uv = uv;
    out.color = color;
    return out;
}

@fragment
fn fs_main(in: VsOut) -> @location(0) vec4<f32> {
    let tex = textureSample(t, s, in.uv);
    return vec4<f32>(tex.rgb * in.color.rgb, tex.a * in.color.a);
}
"#;

impl Gfx {
    pub(crate) fn new(window: Arc<Window>, _sample_count: u32) -> Self {
        let instance = wgpu::Instance::new(wgpu::InstanceDescriptor {
            backends: wgpu::Backends::VULKAN,
            ..Default::default()
        });
        let surface = instance
            .create_surface(window.clone())
            .expect("failed to create Vulkan surface");

        let adapter = pollster::block_on(instance.request_adapter(&wgpu::RequestAdapterOptions {
            power_preference: wgpu::PowerPreference::HighPerformance,
            compatible_surface: Some(&surface),
            force_fallback_adapter: false,
        }))
        .expect(
            "no Vulkan adapter found; install a Vulkan-capable GPU driver \
             (Mali G72 on Android, vendor driver on Windows)",
        );

        let info = adapter.get_info();
        eprintln!(
            "[vulkan] adapter: {} ({:?}, {:?})",
            info.name, info.backend, info.device_type
        );

        let (device, queue) = pollster::block_on(adapter.request_device(
            &wgpu::DeviceDescriptor {
                label: Some("hoi4-vulkan-device"),
                required_features: wgpu::Features::empty(),
                required_limits: wgpu::Limits::downlevel_webgl2_defaults()
                    .using_resolution(adapter.limits()),
            },
            None,
        ))
        .expect("failed to create Vulkan device");

        let caps = surface.get_capabilities(&adapter);
        let format = caps
            .formats
            .iter()
            .copied()
            .find(|f| !f.is_srgb())
            .or_else(|| caps.formats.first().copied())
            .expect("surface has no formats");
        let present_mode = if caps.present_modes.contains(&wgpu::PresentMode::Fifo) {
            wgpu::PresentMode::Fifo
        } else {
            caps.present_modes[0]
        };
        let alpha_mode = caps.alpha_modes[0];

        let size = window.inner_size();
        let config = wgpu::SurfaceConfiguration {
            usage: wgpu::TextureUsages::RENDER_ATTACHMENT,
            format,
            width: size.width.max(1),
            height: size.height.max(1),
            present_mode,
            alpha_mode,
            view_formats: vec![],
            desired_maximum_frame_latency: 2,
        };
        surface.configure(&device, &config);

        let bind_group_layout =
            device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
                label: Some("hoi4-bind-group-layout"),
                entries: &[
                    wgpu::BindGroupLayoutEntry {
                        binding: 0,
                        visibility: wgpu::ShaderStages::FRAGMENT,
                        ty: wgpu::BindingType::Texture {
                            sample_type: wgpu::TextureSampleType::Float { filterable: true },
                            view_dimension: wgpu::TextureViewDimension::D2,
                            multisampled: false,
                        },
                        count: None,
                    },
                    wgpu::BindGroupLayoutEntry {
                        binding: 1,
                        visibility: wgpu::ShaderStages::FRAGMENT,
                        ty: wgpu::BindingType::Sampler(wgpu::SamplerBindingType::Filtering),
                        count: None,
                    },
                ],
            });

        let pipeline = Self::build_pipeline(&device, &bind_group_layout, format);
        let egui_renderer = egui_wgpu::Renderer::new(&device, format, None, 1);

        let vertex_capacity = 64 * 1024;
        let vertex_buffer = device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("hoi4-vertices"),
            size: vertex_capacity,
            usage: wgpu::BufferUsages::VERTEX | wgpu::BufferUsages::COPY_DST,
            mapped_at_creation: false,
        });

        let mut gfx = Self {
            instance,
            adapter,
            device,
            queue,
            surface: Some(surface),
            config: Some(config),
            format,
            bind_group_layout,
            pipeline,
            egui_renderer,
            vertex_buffer,
            vertex_capacity,
            textures: HashMap::new(),
            next_texture: 1,
            white: 0,
            atlas: 0,
            pending_delete: Vec::new(),
        };
        gfx.white = gfx.create_texture(1, 1, &[255, 255, 255, 255], FilterMode::Nearest);
        let atlas = vec![0u8; (ATLAS_SIZE * ATLAS_SIZE * 4) as usize];
        gfx.atlas = gfx.create_texture(ATLAS_SIZE, ATLAS_SIZE, &atlas, FilterMode::Linear);
        gfx
    }

    fn build_pipeline(
        device: &wgpu::Device,
        bind_group_layout: &wgpu::BindGroupLayout,
        format: wgpu::TextureFormat,
    ) -> wgpu::RenderPipeline {
        let shader = device.create_shader_module(wgpu::ShaderModuleDescriptor {
            label: Some("hoi4-shader"),
            source: wgpu::ShaderSource::Wgsl(SHADER.into()),
        });
        let pipeline_layout =
            device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
                label: Some("hoi4-pipeline-layout"),
                bind_group_layouts: &[bind_group_layout],
                push_constant_ranges: &[],
            });
        device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
            label: Some("hoi4-pipeline"),
            layout: Some(&pipeline_layout),
            vertex: wgpu::VertexState {
                module: &shader,
                entry_point: "vs_main",
                buffers: &[wgpu::VertexBufferLayout {
                    array_stride: std::mem::size_of::<Vertex>() as u64,
                    step_mode: wgpu::VertexStepMode::Vertex,
                    attributes: &[
                        wgpu::VertexAttribute {
                            format: wgpu::VertexFormat::Float32x2,
                            offset: 0,
                            shader_location: 0,
                        },
                        wgpu::VertexAttribute {
                            format: wgpu::VertexFormat::Float32x2,
                            offset: 8,
                            shader_location: 1,
                        },
                        wgpu::VertexAttribute {
                            format: wgpu::VertexFormat::Float32x4,
                            offset: 16,
                            shader_location: 2,
                        },
                    ],
                }],
            },
            fragment: Some(wgpu::FragmentState {
                module: &shader,
                entry_point: "fs_main",
                targets: &[Some(wgpu::ColorTargetState {
                    format,
                    blend: Some(wgpu::BlendState::ALPHA_BLENDING),
                    write_mask: wgpu::ColorWrites::ALL,
                })],
            }),
            primitive: wgpu::PrimitiveState {
                topology: wgpu::PrimitiveTopology::TriangleList,
                ..Default::default()
            },
            depth_stencil: None,
            multisample: wgpu::MultisampleState::default(),
            multiview: None,
        })
    }

    /// Rebuild the swapchain after Android recreates the native window.
    /// The device, pipeline and all loaded textures survive the suspend.
    #[cfg_attr(not(target_os = "android"), allow(dead_code))]
    fn recreate_surface(&mut self, window: Arc<Window>) {
        let surface = self
            .instance
            .create_surface(window.clone())
            .expect("failed to recreate Vulkan surface");
        let caps = surface.get_capabilities(&self.adapter);
        let format = if caps.formats.contains(&self.format) {
            self.format
        } else {
            caps.formats
                .iter()
                .copied()
                .find(|f| !f.is_srgb())
                .or_else(|| caps.formats.first().copied())
                .expect("surface has no formats")
        };
        let present_mode = if caps.present_modes.contains(&wgpu::PresentMode::Fifo) {
            wgpu::PresentMode::Fifo
        } else {
            caps.present_modes[0]
        };
        if format != self.format {
            // A driver is allowed to report a different preferred format after
            // the surface is recreated; the pipeline is format-specific.
            let pipeline = Self::build_pipeline(&self.device, &self.bind_group_layout, format);
            self.pipeline = pipeline;
            self.format = format;
        }
        let size = window.inner_size();
        let config = wgpu::SurfaceConfiguration {
            usage: wgpu::TextureUsages::RENDER_ATTACHMENT,
            format,
            width: size.width.max(1),
            height: size.height.max(1),
            present_mode,
            alpha_mode: caps.alpha_modes[0],
            view_formats: vec![],
            desired_maximum_frame_latency: 2,
        };
        surface.configure(&self.device, &config);
        self.surface = Some(surface);
        self.config = Some(config);
    }

    fn create_bind_group(
        device: &wgpu::Device,
        layout: &wgpu::BindGroupLayout,
        view: &wgpu::TextureView,
        sampler: &wgpu::Sampler,
    ) -> wgpu::BindGroup {
        device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: Some("hoi4-texture-bind-group"),
            layout,
            entries: &[
                wgpu::BindGroupEntry {
                    binding: 0,
                    resource: wgpu::BindingResource::TextureView(view),
                },
                wgpu::BindGroupEntry {
                    binding: 1,
                    resource: wgpu::BindingResource::Sampler(sampler),
                },
            ],
        })
    }

    fn make_sampler(device: &wgpu::Device, filter: FilterMode) -> wgpu::Sampler {
        let mode = match filter {
            FilterMode::Nearest => wgpu::FilterMode::Nearest,
            FilterMode::Linear => wgpu::FilterMode::Linear,
        };
        device.create_sampler(&wgpu::SamplerDescriptor {
            label: Some("hoi4-sampler"),
            address_mode_u: wgpu::AddressMode::ClampToEdge,
            address_mode_v: wgpu::AddressMode::ClampToEdge,
            address_mode_w: wgpu::AddressMode::ClampToEdge,
            mag_filter: mode,
            min_filter: mode,
            mipmap_filter: wgpu::FilterMode::Nearest,
            ..Default::default()
        })
    }

    fn create_texture(&mut self, width: u32, height: u32, rgba: &[u8], filter: FilterMode) -> u64 {
        let texture = self.device.create_texture(&wgpu::TextureDescriptor {
            label: Some("hoi4-texture"),
            size: wgpu::Extent3d {
                width,
                height,
                depth_or_array_layers: 1,
            },
            mip_level_count: 1,
            sample_count: 1,
            dimension: wgpu::TextureDimension::D2,
            format: wgpu::TextureFormat::Rgba8Unorm,
            usage: wgpu::TextureUsages::TEXTURE_BINDING | wgpu::TextureUsages::COPY_DST,
            view_formats: &[],
        });
        // Textures are zero-initialised by wgpu, so only upload when we were
        // actually handed pixels. This keeps the (initially empty) glyph atlas
        // from costing a 16 MiB upload at startup.
        if rgba.len() >= (width as usize) * (height as usize) * 4 {
            write_rgba(&self.queue, &texture, width, height, rgba, 0, 0);
        }
        let view = texture.create_view(&wgpu::TextureViewDescriptor::default());
        let sampler = Self::make_sampler(&self.device, filter);
        let bind_group =
            Self::create_bind_group(&self.device, &self.bind_group_layout, &view, &sampler);
        let id = self.next_texture;
        self.next_texture += 1;
        self.textures.insert(
            id,
            GpuTexture {
                width,
                height,
                texture,
                view,
                sampler,
                bind_group,
                filter,
            },
        );
        id
    }

    fn update_texture_region(
        &mut self,
        id: u64,
        x: u32,
        y: u32,
        width: u32,
        height: u32,
        rgba: &[u8],
    ) {
        let Some(tex) = self.textures.get(&id) else {
            return;
        };
        if width == 0
            || height == 0
            || x + width > tex.width
            || y + height > tex.height
        {
            return;
        }
        write_rgba(&self.queue, &tex.texture, width, height, rgba, x, y);
    }

    fn ensure_vertex_capacity(&mut self, bytes: u64) {
        if bytes <= self.vertex_capacity {
            return;
        }
        let mut capacity = self.vertex_capacity.max(64 * 1024);
        while capacity < bytes {
            capacity *= 2;
        }
        self.vertex_buffer = self.device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("hoi4-vertices"),
            size: capacity,
            usage: wgpu::BufferUsages::VERTEX | wgpu::BufferUsages::COPY_DST,
            mapped_at_creation: false,
        });
        self.vertex_capacity = capacity;
    }

    fn configure(&mut self, width: u32, height: u32) {
        if let (Some(surface), Some(config)) = (self.surface.as_ref(), self.config.as_mut()) {
            config.width = width.max(1);
            config.height = height.max(1);
            surface.configure(&self.device, config);
        }
    }
}

fn write_rgba(
    queue: &wgpu::Queue,
    texture: &wgpu::Texture,
    width: u32,
    height: u32,
    rgba: &[u8],
    origin_x: u32,
    origin_y: u32,
) {
    if width == 0 || height == 0 {
        return;
    }
    let unpadded = width as usize * 4;
    let align = wgpu::COPY_BYTES_PER_ROW_ALIGNMENT as usize;
    let padded = unpadded.div_ceil(align) * align;
    let layout = wgpu::ImageDataLayout {
        offset: 0,
        bytes_per_row: Some(padded as u32),
        rows_per_image: Some(height),
    };
    let size = wgpu::Extent3d {
        width,
        height,
        depth_or_array_layers: 1,
    };
    let copy = wgpu::ImageCopyTexture {
        texture,
        mip_level: 0,
        origin: wgpu::Origin3d {
            x: origin_x,
            y: origin_y,
            z: 0,
        },
        aspect: wgpu::TextureAspect::All,
    };
    if padded == unpadded {
        queue.write_texture(copy, rgba, layout, size);
    } else {
        let mut buffer = vec![0u8; padded * height as usize];
        for row in 0..height as usize {
            let src = &rgba[row * unpadded..(row + 1) * unpadded];
            buffer[row * padded..row * padded + unpadded].copy_from_slice(src);
        }
        queue.write_texture(copy, &buffer, layout, size);
    }
}

pub(crate) fn install(gfx: Gfx) {
    RENDERER.with(|renderer| {
        *renderer.borrow_mut() = Some(gfx);
    });
}

/// Drop the swapchain when Android suspends the activity. Textures and the
/// Vulkan device are kept so the campaign state survives an app switch.
#[cfg_attr(not(target_os = "android"), allow(dead_code))]
pub(crate) fn detach_surface() {
    RENDERER.with(|renderer| {
        if let Some(gfx) = renderer.borrow_mut().as_mut() {
            gfx.surface = None;
            gfx.config = None;
        }
    });
}

/// Recreate the swapchain for the newly created Android window on `Resumed`.
#[cfg_attr(not(target_os = "android"), allow(dead_code))]
pub(crate) fn attach_surface(window: Arc<Window>) {
    RENDERER.with(|renderer| {
        if let Some(gfx) = renderer.borrow_mut().as_mut() {
            gfx.recreate_surface(window);
        }
    });
}

pub(crate) fn set_screen_size(width: f32, height: f32) {
    SCREEN.with(|screen| screen.set((width.max(1.0), height.max(1.0))));
}

pub(crate) fn screen_size() -> (f32, f32) {
    SCREEN.with(|screen| screen.get())
}

pub(crate) fn white_texture() -> u64 {
    RENDERER.with(|renderer| renderer.borrow().as_ref().map_or(0, |g| g.white))
}

pub(crate) fn atlas_texture() -> u64 {
    RENDERER.with(|renderer| renderer.borrow().as_ref().map_or(0, |g| g.atlas))
}

pub(crate) fn create_texture(width: u32, height: u32, rgba: &[u8], filter: FilterMode) -> u64 {
    RENDERER.with(|renderer| {
        renderer
            .borrow_mut()
            .as_mut()
            .map_or(0, |gfx| gfx.create_texture(width, height, rgba, filter))
    })
}

pub(crate) fn update_texture(
    id: u64,
    x: u32,
    y: u32,
    width: u32,
    height: u32,
    rgba: &[u8],
) {
    RENDERER.with(|renderer| {
        if let Some(gfx) = renderer.borrow_mut().as_mut() {
            gfx.update_texture_region(id, x, y, width, height, rgba);
        }
    });
}

pub(crate) fn set_texture_filter(id: u64, filter: FilterMode) {
    RENDERER.with(|renderer| {
        if let Some(gfx) = renderer.borrow_mut().as_mut() {
            let Some(tex) = gfx.textures.get_mut(&id) else {
                return;
            };
            if tex.filter == filter {
                return;
            }
            let sampler = Gfx::make_sampler(&gfx.device, filter);
            let bind_group =
                Gfx::create_bind_group(&gfx.device, &gfx.bind_group_layout, &tex.view, &sampler);
            tex.sampler = sampler;
            tex.bind_group = bind_group;
            tex.filter = filter;
        }
    });
}

pub(crate) fn queue_texture_delete(id: u64) {
    if id == 0 {
        return;
    }
    RENDERER.with(|renderer| {
        if let Ok(mut renderer) = renderer.try_borrow_mut() {
            if let Some(gfx) = renderer.as_mut() {
                gfx.pending_delete.push(id);
            }
        }
    });
}

/// Physical-pixel scissor, as used by `hoi_ui`'s clip guard.
pub(crate) fn set_scissor_px(rect: Option<(i32, i32, i32, i32)>) {
    DRAW.with(|draw| {
        draw.borrow_mut().scissor = rect.and_then(|(x, y, w, h)| {
            if w <= 0 || h <= 0 {
                return None;
            }
            Some((x.max(0) as u32, y.max(0) as u32, w as u32, h as u32))
        });
    });
}

pub(crate) fn begin_frame() {
    crate::ui::begin_frame();
    DRAW.with(|draw| {
        let mut draw = draw.borrow_mut();
        draw.vertices.clear();
        draw.ranges.clear();
        draw.scissor = None;
        draw.clear = None;
    });
}

#[inline]
fn to_ndc(x: f32, y: f32) -> [f32; 2] {
    let (w, h) = screen_size();
    [x / w * 2.0 - 1.0, 1.0 - y / h * 2.0]
}

fn push(atlas: u64, vertices: &[Vertex]) {
    DRAW.with(|draw| draw.borrow_mut().add(atlas, vertices));
}

/// Push a screen-space textured quad. `uv` is in normalized texture space.
pub(crate) fn push_textured_quad(texture: u64, dest: Rect, uv: Rect, color: Color) {
    push_textured_quad_rotated(texture, dest, uv, color, 0.0, None);
}

/// Push a textured quad, optionally rotated around a screen-space pivot.
pub(crate) fn push_textured_quad_rotated(
    texture: u64,
    dest: Rect,
    uv: Rect,
    color: Color,
    rotation: f32,
    pivot: Option<Vec2>,
) {
    if dest.w <= 0.0 || dest.h <= 0.0 || color.a <= 0.0 {
        return;
    }
    let (x0, y0) = (dest.x, dest.y);
    let (x1, y1) = (dest.x + dest.w, dest.y + dest.h);
    let (u0, v0) = (uv.x, uv.y);
    let (u1, v1) = (uv.x + uv.w, uv.y + uv.h);
    let color = Color::new(
        color.r.clamp(0.0, 1.0),
        color.g.clamp(0.0, 1.0),
        color.b.clamp(0.0, 1.0),
        color.a.clamp(0.0, 1.0),
    );

    let pivot = pivot.unwrap_or_else(|| dest.center());
    let rot = |x: f32, y: f32| -> [f32; 2] {
        if rotation == 0.0 {
            return to_ndc(x, y);
        }
        let (sin, cos) = rotation.sin_cos();
        let dx = x - pivot.x;
        let dy = y - pivot.y;
        to_ndc(pivot.x + dx * cos - dy * sin, pivot.y + dx * sin + dy * cos)
    };

    let p00 = Vertex::new(rot(x0, y0), [u0, v0], color);
    let p10 = Vertex::new(rot(x1, y0), [u1, v0], color);
    let p11 = Vertex::new(rot(x1, y1), [u1, v1], color);
    let p01 = Vertex::new(rot(x0, y1), [u0, v1], color);
    push(texture, &[p00, p10, p11, p00, p11, p01]);
}

fn solid_quad(x: f32, y: f32, w: f32, h: f32, color: Color) {
    if w <= 0.0 || h <= 0.0 || color.a <= 0.0 {
        return;
    }
    let white = white_texture();
    push_textured_quad(
        white,
        Rect::new(x, y, w, h),
        Rect::new(0.5, 0.5, 0.0, 0.0),
        color,
    );
}

pub fn clear_background(color: Color) {
    DRAW.with(|draw| draw.borrow_mut().clear = Some(color));
}

pub fn draw_rectangle(x: f32, y: f32, w: f32, h: f32, color: Color) {
    solid_quad(x, y, w, h, color);
}

pub fn draw_rectangle_lines(x: f32, y: f32, w: f32, h: f32, thickness: f32, color: Color) {
    if w <= 0.0 || h <= 0.0 || thickness <= 0.0 {
        return;
    }
    let t = thickness.min(w * 0.5).min(h * 0.5);
    solid_quad(x, y, w, t, color);
    solid_quad(x, y + h - t, w, t, color);
    solid_quad(x, y + t, t, h - t * 2.0, color);
    solid_quad(x + w - t, y + t, t, h - t * 2.0, color);
}

pub fn draw_line(x1: f32, y1: f32, x2: f32, y2: f32, thickness: f32, color: Color) {
    if thickness <= 0.0 || color.a <= 0.0 {
        return;
    }
    let dx = x2 - x1;
    let dy = y2 - y1;
    let len = (dx * dx + dy * dy).sqrt();
    if len <= 1.0e-6 {
        return;
    }
    let nx = -dy / len * thickness * 0.5;
    let ny = dx / len * thickness * 0.5;
    let white = white_texture();
    let p0 = Vertex::new(to_ndc(x1 + nx, y1 + ny), [0.5, 0.5], color);
    let p1 = Vertex::new(to_ndc(x2 + nx, y2 + ny), [0.5, 0.5], color);
    let p2 = Vertex::new(to_ndc(x2 - nx, y2 - ny), [0.5, 0.5], color);
    let p3 = Vertex::new(to_ndc(x1 - nx, y1 - ny), [0.5, 0.5], color);
    push(white, &[p0, p1, p2, p0, p2, p3]);
}

pub fn draw_triangle(a: Vec2, b: Vec2, c: Vec2, color: Color) {
    if color.a <= 0.0 {
        return;
    }
    let white = white_texture();
    let p0 = Vertex::new(to_ndc(a.x, a.y), [0.5, 0.5], color);
    let p1 = Vertex::new(to_ndc(b.x, b.y), [0.5, 0.5], color);
    let p2 = Vertex::new(to_ndc(c.x, c.y), [0.5, 0.5], color);
    push(white, &[p0, p1, p2]);
}

fn circle_segments(radius: f32) -> u32 {
    ((radius * 1.5) as u32).clamp(12, 64)
}

pub fn draw_circle(x: f32, y: f32, radius: f32, color: Color) {
    if radius <= 0.0 || color.a <= 0.0 {
        return;
    }
    let segments = circle_segments(radius);
    let white = white_texture();
    let center = Vertex::new(to_ndc(x, y), [0.5, 0.5], color);
    let mut prev = Vertex::new(to_ndc(x + radius, y), [0.5, 0.5], color);
    let mut vertices = Vec::with_capacity(segments as usize * 3);
    for i in 1..=segments {
        let angle = std::f32::consts::TAU * i as f32 / segments as f32;
        let next = Vertex::new(
            to_ndc(x + radius * angle.cos(), y + radius * angle.sin()),
            [0.5, 0.5],
            color,
        );
        vertices.extend_from_slice(&[center, prev, next]);
        prev = next;
    }
    push(white, &vertices);
}

pub fn draw_circle_lines(x: f32, y: f32, radius: f32, thickness: f32, color: Color) {
    if radius <= 0.0 || thickness <= 0.0 || color.a <= 0.0 {
        return;
    }
    let segments = circle_segments(radius);
    let white = white_texture();
    let inner = (radius - thickness * 0.5).max(0.0);
    let outer = radius + thickness * 0.5;
    let mut vertices = Vec::with_capacity(segments as usize * 6);
    let mut prev = (
        Vertex::new(to_ndc(x + outer, y), [0.5, 0.5], color),
        Vertex::new(to_ndc(x + inner, y), [0.5, 0.5], color),
    );
    for i in 1..=segments {
        let angle = std::f32::consts::TAU * i as f32 / segments as f32;
        let (sin, cos) = angle.sin_cos();
        let next = (
            Vertex::new(to_ndc(x + outer * cos, y + outer * sin), [0.5, 0.5], color),
            Vertex::new(to_ndc(x + inner * cos, y + inner * sin), [0.5, 0.5], color),
        );
        vertices.extend_from_slice(&[
            prev.0, prev.1, next.1, prev.0, next.1, next.0,
        ]);
        prev = next;
    }
    push(white, &vertices);
}

fn clamped_scissor(
    scissor: Option<(u32, u32, u32, u32)>,
    width: u32,
    height: u32,
) -> Option<(u32, u32, u32, u32)> {
    match scissor {
        None => Some((0, 0, width, height)),
        Some((x, y, w, h)) => {
            let x = x.min(width);
            let y = y.min(height);
            let w = w.min(width.saturating_sub(x));
            let h = h.min(height.saturating_sub(y));
            if w == 0 || h == 0 {
                None
            } else {
                Some((x, y, w, h))
            }
        }
    }
}

/// Upload pending atlas glyphs, draw the batch, present, and request the next
/// frame. Called by [`crate::window::NextFrame`].
pub(crate) fn present() {
    let (vertices, ranges, clear) = DRAW.with(|draw| {
        let mut draw = draw.borrow_mut();
        (
            std::mem::take(&mut draw.vertices),
            std::mem::take(&mut draw.ranges),
            draw.clear,
        )
    });
    let atlas_uploads = crate::text::take_atlas_uploads();

    RENDERER.with(|renderer| {
        let mut guard = renderer.borrow_mut();
        let Some(gfx) = guard.as_mut() else {
            return;
        };

        let atlas = gfx.atlas;
        for upload in &atlas_uploads {
            gfx.update_texture_region(atlas, upload.x, upload.y, upload.width, upload.height, &upload.bytes);
        }

        let clear = clear.unwrap_or(Color::BLACK);
        let Some(config) = gfx.config.as_ref() else {
            // Android activity is suspended; nothing to present to.
            frame_finished();
            return;
        };
        let width = config.width;
        let height = config.height;
        let frame_result = match gfx.surface.as_ref() {
            Some(surface) => surface.get_current_texture(),
            None => {
                frame_finished();
                return;
            }
        };
        let frame = match frame_result {
            Ok(frame) => frame,
            Err(wgpu::SurfaceError::Lost | wgpu::SurfaceError::Outdated) => {
                gfx.configure(width, height);
                frame_finished();
                return;
            }
            Err(wgpu::SurfaceError::OutOfMemory) => {
                eprintln!("[vulkan] surface out of memory");
                frame_finished();
                return;
            }
            Err(error) => {
                eprintln!("[vulkan] surface acquire failed: {error:?}");
                frame_finished();
                return;
            }
        };

        if !vertices.is_empty() {
            let bytes = bytemuck::cast_slice::<Vertex, u8>(&vertices);
            gfx.ensure_vertex_capacity(bytes.len() as u64);
            gfx.queue.write_buffer(&gfx.vertex_buffer, 0, bytes);
        }

        let view = frame
            .texture
            .create_view(&wgpu::TextureViewDescriptor::default());
        let mut encoder = gfx
            .device
            .create_command_encoder(&wgpu::CommandEncoderDescriptor {
                label: Some("hoi4-encoder"),
            });
        {
            let mut pass = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
                label: Some("hoi4-pass"),
                color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                    view: &view,
                    resolve_target: None,
                    ops: wgpu::Operations {
                        load: wgpu::LoadOp::Clear(wgpu::Color {
                            r: clear.r as f64,
                            g: clear.g as f64,
                            b: clear.b as f64,
                            a: clear.a as f64,
                        }),
                        store: wgpu::StoreOp::Store,
                    },
                })],
                depth_stencil_attachment: None,
                timestamp_writes: None,
                occlusion_query_set: None,
            });
            pass.set_pipeline(&gfx.pipeline);
            if !vertices.is_empty() {
                pass.set_vertex_buffer(0, gfx.vertex_buffer.slice(..));
            }
            for range in &ranges {
                if range.start >= range.end {
                    continue;
                }
                let Some(scissor) = clamped_scissor(range.scissor, width, height) else {
                    continue;
                };
                let texture = if gfx.textures.contains_key(&range.texture) {
                    &gfx.textures[&range.texture]
                } else {
                    &gfx.textures[&gfx.white]
                };
                pass.set_bind_group(0, &texture.bind_group, &[]);
                pass.set_scissor_rect(scissor.0, scissor.1, scissor.2, scissor.3);
                pass.draw(range.start..range.end, 0..1);
            }
        }
        let (paint_jobs, textures_delta) = crate::ui::take_paint();
        // Texture uploads (in particular egui's font atlas) must be processed
        // even on frames without paint jobs: egui sends the full allocation on
        // the first frame and incremental sub-rectangles afterwards.
        // Free removed textures before uploading new ones so a released id is
        // never deleted again after a subsequent upload in the same frame.
        for id in &textures_delta.free {
            gfx.egui_renderer.free_texture(id);
        }
        for (id, delta) in &textures_delta.set {
            gfx.egui_renderer
                .update_texture(&gfx.device, &gfx.queue, *id, delta);
        }
        if !paint_jobs.is_empty() {
            let descriptor = crate::ui::screen_descriptor(width, height);
            let _command_buffers = gfx.egui_renderer.update_buffers(
                &gfx.device,
                &gfx.queue,
                &mut encoder,
                &paint_jobs,
                &descriptor,
            );
            let mut pass = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
                label: Some("egui-pass"),
                color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                    view: &view,
                    resolve_target: None,
                    ops: wgpu::Operations {
                        load: wgpu::LoadOp::Load,
                        store: wgpu::StoreOp::Store,
                    },
                })],
                depth_stencil_attachment: None,
                timestamp_writes: None,
                occlusion_query_set: None,
            });
            gfx.egui_renderer
                .render(&mut pass, &paint_jobs, &descriptor);
        }
        gfx.queue.submit(Some(encoder.finish()));
        frame.present();

        for id in std::mem::take(&mut gfx.pending_delete) {
            gfx.textures.remove(&id);
        }
    });

    frame_finished();
}

fn frame_finished() {
    crate::input::end_frame();
    crate::window::request_redraw();
}

pub(crate) fn resize(width: u32, height: u32) {
    RENDERER.with(|renderer| {
        if let Some(gfx) = renderer.borrow_mut().as_mut() {
            gfx.configure(width, height);
        }
    });
}
