pub mod lighting;
pub mod postfx;

use std::sync::Arc;
use std::time::Duration;

use bytemuck::{Pod, Zeroable};
use glam::Vec2;
use web_time::Instant;
use winit::window::Window;

use crate::biomes::BiomePalette;
use crate::gfx::lighting::{Light2D, LightingPass, MAX_LIGHTS};
use crate::gfx::postfx::{MAX_REFRACTS, PostFxPipeline};
use crate::map::GameMap;
use crate::types::{BiomeId, BoardLayout, Color, PostFxMode, UiRect};

const RESIZE_DEBOUNCE_MS: u64 = 150;

const SHADER_SOURCE: &str = concat!(
    include_str!("shaders_common.wgsl"),
    "\n",
    include_str!("shaders_shapes.wgsl"),
    "\n",
    include_str!("shaders_post.wgsl"),
);

pub const SHAPE_CIRCLE: u32 = 0;
pub const SHAPE_CAPSULE: u32 = 1;
pub const SHAPE_ROUND_RECT: u32 = 2;
pub const SHAPE_PORTAL: u32 = 3;
pub const SHAPE_BOOST_TILE: u32 = 4;
pub const SHAPE_ARC: u32 = 5;
pub const SHAPE_STAR: u32 = 6;
pub const SHAPE_SHOCKWAVE: u32 = 7;

#[inline]
pub fn color_to_linear(c: Color) -> [f32; 4] {
    [
        c.r.max(0.0).powf(2.2),
        c.g.max(0.0).powf(2.2),
        c.b.max(0.0).powf(2.2),
        c.a.clamp(0.0, 1.0),
    ]
}

#[repr(C)]
#[derive(Clone, Copy, Pod, Zeroable)]
pub struct ShapeInstance {
    pub p0: [f32; 2],
    pub p1: [f32; 2],
    pub params: [f32; 4],
    pub color: [f32; 4],
    pub color2: [f32; 4],
    pub kind_pad: [u32; 4],
}

impl ShapeInstance {
    const ATTRIBS: [wgpu::VertexAttribute; 6] = wgpu::vertex_attr_array![
        0 => Float32x2,
        1 => Float32x2,
        2 => Float32x4,
        3 => Float32x4,
        4 => Float32x4,
        5 => Uint32x4,
    ];

    fn desc() -> wgpu::VertexBufferLayout<'static> {
        wgpu::VertexBufferLayout {
            array_stride: std::mem::size_of::<Self>() as wgpu::BufferAddress,
            step_mode: wgpu::VertexStepMode::Instance,
            attributes: &Self::ATTRIBS,
        }
    }
}

pub struct ShapeBatch {
    instances: Vec<ShapeInstance>,
}

impl Default for ShapeBatch {
    fn default() -> Self {
        Self::new()
    }
}

impl ShapeBatch {
    pub fn new() -> Self {
        Self {
            instances: Vec::with_capacity(4096),
        }
    }

    pub fn clear(&mut self) {
        self.instances.clear();
    }

    pub fn len(&self) -> usize {
        self.instances.len()
    }

    pub fn is_empty(&self) -> bool {
        self.instances.is_empty()
    }

    pub fn as_slice(&self) -> &[ShapeInstance] {
        &self.instances
    }

    pub fn circle(&mut self, center: Vec2, radius: f32, color: Color) {
        self.circle_gloss(center, radius, color, 0.0);
    }

    pub fn circle_gloss(&mut self, center: Vec2, radius: f32, color: Color, spec: f32) {
        let c = color_to_linear(color);
        self.instances.push(ShapeInstance {
            p0: [center.x, center.y],
            p1: [radius.max(0.5), 0.0],
            params: [0.0, spec, 0.0, 0.0],
            color: c,
            color2: c,
            kind_pad: [SHAPE_CIRCLE, 0, 0, 0],
        });
    }

    pub fn circle_outline(&mut self, center: Vec2, radius: f32, border: f32, color: Color) {
        let c = color_to_linear(color);
        self.instances.push(ShapeInstance {
            p0: [center.x, center.y],
            p1: [radius.max(0.5), border.max(0.8)],
            params: [0.0, 0.0, 0.0, 0.0],
            color: c,
            color2: c,
            kind_pad: [SHAPE_CIRCLE, 0, 0, 0],
        });
    }

    pub fn glow_orb(&mut self, center: Vec2, radius: f32, softness: f32, color: Color) {
        let c = color_to_linear(color);
        self.instances.push(ShapeInstance {
            p0: [center.x, center.y],
            p1: [radius.max(0.5), 0.0],
            params: [softness.max(1.0), 0.0, 0.0, 0.0],
            color: c,
            color2: c,
            kind_pad: [SHAPE_CIRCLE, 0, 0, 0],
        });
    }

    pub fn shadow_circle(&mut self, center: Vec2, radius: f32, softness: f32, color: Color) {
        let c = color_to_linear(color);
        self.instances.push(ShapeInstance {
            p0: [center.x, center.y],
            p1: [radius.max(0.5), 0.0],
            params: [softness.max(1.5), 0.0, 0.0, 0.0],
            color: c,
            color2: c,
            kind_pad: [SHAPE_CIRCLE, 1, 0, 0],
        });
    }

    pub fn capsule(&mut self, p0: Vec2, p1: Vec2, r0: f32, r1: f32, color: Color, gloss: f32) {
        self.capsule_grad(p0, p1, r0, r1, color, color, gloss);
    }

    #[allow(clippy::too_many_arguments)]
    pub fn capsule_grad(
        &mut self,
        p0: Vec2,
        p1: Vec2,
        r0: f32,
        r1: f32,
        c0: Color,
        c1: Color,
        gloss: f32,
    ) {
        self.instances.push(ShapeInstance {
            p0: [p0.x, p0.y],
            p1: [p1.x, p1.y],
            params: [r0.max(0.4), r1.max(0.4), gloss, 0.0],
            color: color_to_linear(c0),
            color2: color_to_linear(c1),
            kind_pad: [SHAPE_CAPSULE, 0, 0, 0],
        });
    }

    /// 2.5D процедурный сегмент тела змейки (цилиндрические нормали + материал биома/скина + Digestive Pulse).
    #[allow(clippy::too_many_arguments)]
    pub fn serpent_capsule(
        &mut self,
        p0: Vec2,
        p1: Vec2,
        r0: f32,
        r1: f32,
        c0: Color,
        c1: Color,
        pulse_val: f32,
        t_body: f32,
        skin_mat: u32,
    ) {
        self.instances.push(ShapeInstance {
            p0: [p0.x, p0.y],
            p1: [p1.x, p1.y],
            params: [r0.max(0.5), r1.max(0.5), pulse_val, t_body],
            color: color_to_linear(c0),
            color2: color_to_linear(c1),
            kind_pad: [SHAPE_CAPSULE, 2, skin_mat, 0],
        });
    }

    pub fn shadow_capsule(
        &mut self,
        p0: Vec2,
        p1: Vec2,
        r0: f32,
        r1: f32,
        blur_pad: f32,
        color: Color,
    ) {
        let c = color_to_linear(color);
        self.instances.push(ShapeInstance {
            p0: [p0.x, p0.y],
            p1: [p1.x, p1.y],
            params: [r0.max(0.5), r1.max(0.5), 0.0, blur_pad.max(3.0)],
            color: c,
            color2: c,
            kind_pad: [SHAPE_CAPSULE, 1, 0, 0],
        });
    }

    pub fn capsule_glow(
        &mut self,
        p0: Vec2,
        p1: Vec2,
        r0: f32,
        r1: f32,
        color: Color,
        glow_pad: f32,
    ) {
        let c = color_to_linear(color);
        self.instances.push(ShapeInstance {
            p0: [p0.x, p0.y],
            p1: [p1.x, p1.y],
            params: [r0.max(0.4), r1.max(0.4), 0.0, glow_pad.max(1.0)],
            color: c,
            color2: c,
            kind_pad: [SHAPE_CAPSULE, 0, 0, 0],
        });
    }

    pub fn line(&mut self, p0: Vec2, p1: Vec2, thickness: f32, color: Color) {
        let r = (thickness * 0.5).max(0.5);
        self.capsule(p0, p1, r, r, color, 0.0);
    }

    pub fn rect(&mut self, x: f32, y: f32, w: f32, h: f32, color: Color) {
        self.round_rect(x, y, w, h, 0.0, color);
    }

    pub fn round_rect(&mut self, x: f32, y: f32, w: f32, h: f32, radius: f32, color: Color) {
        if w <= 0.0 || h <= 0.0 {
            return;
        }
        let c = color_to_linear(color);
        self.instances.push(ShapeInstance {
            p0: [x + w * 0.5, y + h * 0.5],
            p1: [w * 0.5, h * 0.5],
            params: [radius.max(0.0), 0.0, 0.0, 0.0],
            color: c,
            color2: c,
            kind_pad: [SHAPE_ROUND_RECT, 0, 0, 0],
        });
    }

    #[allow(clippy::too_many_arguments)]
    pub fn shadow_round_rect(
        &mut self,
        x: f32,
        y: f32,
        w: f32,
        h: f32,
        radius: f32,
        blur: f32,
        color: Color,
    ) {
        if w <= 0.0 || h <= 0.0 {
            return;
        }
        let c = color_to_linear(color);
        self.instances.push(ShapeInstance {
            p0: [x + w * 0.5, y + h * 0.5],
            p1: [w * 0.5, h * 0.5],
            params: [radius.max(0.0), blur.max(4.0), 0.0, 0.0],
            color: c,
            color2: c,
            kind_pad: [SHAPE_ROUND_RECT, 1, 0, 0],
        });
    }

    pub fn rect_outline(&mut self, x: f32, y: f32, w: f32, h: f32, border: f32, color: Color) {
        self.round_rect_outline(x, y, w, h, 0.0, border, color);
    }

    #[allow(clippy::too_many_arguments)]
    pub fn round_rect_outline(
        &mut self,
        x: f32,
        y: f32,
        w: f32,
        h: f32,
        radius: f32,
        border: f32,
        color: Color,
    ) {
        if w <= 0.0 || h <= 0.0 {
            return;
        }
        let c = color_to_linear(color);
        self.instances.push(ShapeInstance {
            p0: [x + w * 0.5, y + h * 0.5],
            p1: [w * 0.5, h * 0.5],
            params: [radius.max(0.0), border.max(0.8), 0.0, 0.0],
            color: c,
            color2: c,
            kind_pad: [SHAPE_ROUND_RECT, 0, 0, 0],
        });
    }

    #[allow(clippy::too_many_arguments)]
    pub fn glass_panel(
        &mut self,
        x: f32,
        y: f32,
        w: f32,
        h: f32,
        radius: f32,
        border: f32,
        fill: Color,
        edge: Color,
        highlight: f32,
    ) {
        if w <= 0.0 || h <= 0.0 {
            return;
        }
        self.instances.push(ShapeInstance {
            p0: [x + w * 0.5, y + h * 0.5],
            p1: [w * 0.5, h * 0.5],
            params: [radius.max(0.0), border.max(1.0), 1.0, highlight],
            color: color_to_linear(fill),
            color2: color_to_linear(edge),
            kind_pad: [SHAPE_ROUND_RECT, 0, 0, 0],
        });
    }

    #[allow(clippy::too_many_arguments)]
    pub fn obstacle_block(
        &mut self,
        x: f32,
        y: f32,
        w: f32,
        h: f32,
        radius: f32,
        fill: Color,
        edge: Color,
        beat: f32,
    ) {
        if w <= 0.0 || h <= 0.0 {
            return;
        }
        self.instances.push(ShapeInstance {
            p0: [x + w * 0.5, y + h * 0.5],
            p1: [w * 0.5, h * 0.5],
            params: [radius.max(1.5), 2.0, 2.0, beat],
            color: color_to_linear(fill),
            color2: color_to_linear(edge),
            kind_pad: [SHAPE_ROUND_RECT, 0, 0, 0],
        });
    }

    pub fn portal(
        &mut self,
        center: Vec2,
        radius: f32,
        spin: f32,
        shape_id: u8,
        color: Color,
        core_color: Color,
    ) {
        self.instances.push(ShapeInstance {
            p0: [center.x, center.y],
            p1: [radius.max(2.0), spin],
            params: [0.0, 0.0, shape_id as f32, 0.0],
            color: color_to_linear(color),
            color2: color_to_linear(core_color),
            kind_pad: [SHAPE_PORTAL, 0, 0, 0],
        });
    }

    pub fn boost_tile(
        &mut self,
        center: Vec2,
        half_ext: Vec2,
        dir: Vec2,
        radius: f32,
        color: Color,
        chevron_color: Color,
    ) {
        self.instances.push(ShapeInstance {
            p0: [center.x, center.y],
            p1: [half_ext.x.max(2.0), half_ext.y.max(2.0)],
            params: [dir.x, dir.y, radius.max(1.0), 0.0],
            color: color_to_linear(color),
            color2: color_to_linear(chevron_color),
            kind_pad: [SHAPE_BOOST_TILE, 0, 0, 0],
        });
    }

    pub fn arc(
        &mut self,
        center: Vec2,
        radius: f32,
        thickness: f32,
        start_angle: f32,
        sweep: f32,
        color: Color,
    ) {
        if sweep <= 0.005 {
            return;
        }
        let c = color_to_linear(color);
        self.instances.push(ShapeInstance {
            p0: [center.x, center.y],
            p1: [radius.max(1.0), thickness.max(1.0)],
            params: [start_angle, sweep, 0.0, 0.0],
            color: c,
            color2: c,
            kind_pad: [SHAPE_ARC, 0, 0, 0],
        });
    }

    pub fn star(
        &mut self,
        center: Vec2,
        radius: f32,
        inner_ratio: f32,
        rot: f32,
        color: Color,
        core_color: Color,
    ) {
        self.instances.push(ShapeInstance {
            p0: [center.x, center.y],
            p1: [radius.max(1.0), inner_ratio],
            params: [rot, 0.0, 0.0, 0.0],
            color: color_to_linear(color),
            color2: color_to_linear(core_color),
            kind_pad: [SHAPE_STAR, 0, 0, 0],
        });
    }

    pub fn star_outline(
        &mut self,
        center: Vec2,
        radius: f32,
        inner_ratio: f32,
        rot: f32,
        border: f32,
        color: Color,
    ) {
        let c = color_to_linear(color);
        self.instances.push(ShapeInstance {
            p0: [center.x, center.y],
            p1: [radius.max(1.0), inner_ratio],
            params: [rot, 0.0, border.max(0.8), 0.0],
            color: c,
            color2: c,
            kind_pad: [SHAPE_STAR, 0, 0, 0],
        });
    }

    pub fn shockwave(&mut self, center: Vec2, radius: f32, thickness: f32, color: Color) {
        let c = color_to_linear(color);
        self.instances.push(ShapeInstance {
            p0: [center.x, center.y],
            p1: [radius.max(1.0), thickness.max(1.5)],
            params: [0.0; 4],
            color: c,
            color2: c,
            kind_pad: [SHAPE_SHOCKWAVE, 0, 0, 0],
        });
    }
}

#[repr(C)]
#[derive(Clone, Copy, Pod, Zeroable)]
struct BackdropUniform {
    rect: [f32; 4],
    screen_time_biome: [f32; 4],
    fx: [f32; 4],
    flags: [f32; 4],
    bg_col: [f32; 4],
    accent1: [f32; 4],
    accent2: [f32; 4],
    warm_col: [f32; 4],
}

#[repr(C)]
#[derive(Clone, Copy, Pod, Zeroable)]
struct ShapeUniform {
    screen_time_beat: [f32; 4],
    fx: [f32; 4],
    board_rect: [f32; 4],
}

#[repr(C)]
#[derive(Clone, Copy, Pod, Zeroable)]
struct BlitUniform {
    rect: [f32; 4],
    screen_mode: [f32; 4],
}

struct GrowableInstanceBuffer {
    buf: wgpu::Buffer,
    capacity: usize,
}

impl GrowableInstanceBuffer {
    fn new(device: &wgpu::Device, label: &str, initial_cap: usize) -> Self {
        let cap = initial_cap.max(64);
        let buf = device.create_buffer(&wgpu::BufferDescriptor {
            label: Some(label),
            size: (cap * std::mem::size_of::<ShapeInstance>()) as u64,
            usage: wgpu::BufferUsages::VERTEX | wgpu::BufferUsages::COPY_DST,
            mapped_at_creation: false,
        });
        Self { buf, capacity: cap }
    }

    fn upload(
        &mut self,
        device: &wgpu::Device,
        queue: &wgpu::Queue,
        label: &str,
        data: &[ShapeInstance],
    ) {
        if data.is_empty() {
            return;
        }
        if data.len() > self.capacity {
            let new_cap = data.len().next_power_of_two().max(self.capacity * 2);
            self.buf = device.create_buffer(&wgpu::BufferDescriptor {
                label: Some(label),
                size: (new_cap * std::mem::size_of::<ShapeInstance>()) as u64,
                usage: wgpu::BufferUsages::VERTEX | wgpu::BufferUsages::COPY_DST,
                mapped_at_creation: false,
            });
            self.capacity = new_cap;
        }
        queue.write_buffer(&self.buf, 0, bytemuck::cast_slice(data));
    }
}

pub struct DebugBlitRequest {
    pub sdf_rect: UiRect,
    pub mip_rects: [UiRect; 4],
    pub draw_mips: bool,
}

pub struct FrameParams<'a> {
    pub layout: &'a BoardLayout,
    pub biome: BiomeId,
    pub pal: &'a BiomePalette,
    pub lights: &'a [Light2D; MAX_LIGHTS],
    pub lighting_enabled: bool,
    pub postfx_mode: PostFxMode,
    pub bloom_intensity: f32,
    pub backdrop_brightness: f32,
    pub reduced_motion: bool,
    pub time: f32,
    pub beat: f32,
    pub combo_heat: f32,
    pub slowmo: f32,
    pub shake: f32,
    pub refracts: [[f32; 4]; MAX_REFRACTS],
    pub refract_count: u32,
    pub world_split: usize,
    pub debug_blit: Option<DebugBlitRequest>,
}

pub struct Renderer {
    surface: wgpu::Surface<'static>,
    device: wgpu::Device,
    queue: wgpu::Queue,
    surface_config: wgpu::SurfaceConfiguration,
    surface_format: wgpu::TextureFormat,
    hdr_format: wgpu::TextureFormat,
    sampler: wgpu::Sampler,

    backdrop_pipe: wgpu::RenderPipeline,
    backdrop_ubufs: [wgpu::Buffer; 5],
    backdrop_bgs: [wgpu::BindGroup; 5],

    shape_pipe_hdr: wgpu::RenderPipeline,
    shape_pipe_surface: wgpu::RenderPipeline,
    shape_ubuf: wgpu::Buffer,
    shape_bg: wgpu::BindGroup,
    hdr_inst_buf: GrowableInstanceBuffer,
    debug_inst_buf: GrowableInstanceBuffer,

    blit_pipe: wgpu::RenderPipeline,
    blit_bgl: wgpu::BindGroupLayout,
    blit_ubufs: [wgpu::Buffer; 5],
    blit_sdf_bg: wgpu::BindGroup,
    blit_mip_bgs: Option<[wgpu::BindGroup; 4]>,
    blit_synced_pyramid: u64,

    lighting: LightingPass,
    postfx: PostFxPipeline,

    pending_resize: Option<((u32, u32), Instant)>,
}

impl Renderer {
    pub async fn new(window: Arc<Window>, map: &GameMap, map_version: u64) -> Result<Self, String> {
        let size = window.inner_size();
        let width = size.width.max(2);
        let height = size.height.max(2);

        let instance = wgpu::Instance::default();
        let surface = instance
            .create_surface(window)
            .map_err(|e| format!("create_surface: {e}"))?;

        let adapter = instance
            .request_adapter(&wgpu::RequestAdapterOptions {
                power_preference: wgpu::PowerPreference::HighPerformance,
                compatible_surface: Some(&surface),
                force_fallback_adapter: false,
                apply_limit_buckets: false,
            })
            .await
            .map_err(|e| format!("request_adapter: {e}"))?;

        let use_rg11b10 = adapter
            .features()
            .contains(wgpu::Features::RG11B10UFLOAT_RENDERABLE);
        let hdr_format = if use_rg11b10 {
            wgpu::TextureFormat::Rg11b10Ufloat
        } else {
            wgpu::TextureFormat::Rgba16Float
        };
        let required_features = if use_rg11b10 {
            wgpu::Features::RG11B10UFLOAT_RENDERABLE
        } else {
            wgpu::Features::empty()
        };

        #[cfg(target_arch = "wasm32")]
        let required_limits =
            wgpu::Limits::downlevel_webgl2_defaults().using_resolution(adapter.limits());
        #[cfg(not(target_arch = "wasm32"))]
        let required_limits = wgpu::Limits::default().using_resolution(adapter.limits());

        let (device, queue) = adapter
            .request_device(&wgpu::DeviceDescriptor {
                label: Some("serpent_sanctuary_device"),
                required_features,
                required_limits,
                ..Default::default()
            })
            .await
            .map_err(|e| format!("request_device: {e}"))?;

        let caps = surface.get_capabilities(&adapter);
        let surface_format = caps
            .formats
            .iter()
            .copied()
            .find(wgpu::TextureFormat::has_srgb_suffix)
            .or_else(|| caps.formats.first().copied())
            .ok_or_else(|| "no supported surface format".to_owned())?;

        // На Metal используем CompositeAlphaMode::PreMultiplied для корректной композиции macOS
        let alpha_mode = if caps
            .alpha_modes
            .contains(&wgpu::CompositeAlphaMode::PreMultiplied)
        {
            wgpu::CompositeAlphaMode::PreMultiplied
        } else if caps.alpha_modes.contains(&wgpu::CompositeAlphaMode::Opaque) {
            wgpu::CompositeAlphaMode::Opaque
        } else {
            caps.alpha_modes
                .first()
                .copied()
                .unwrap_or(wgpu::CompositeAlphaMode::Auto)
        };

        let surface_config = wgpu::SurfaceConfiguration {
            usage: wgpu::TextureUsages::RENDER_ATTACHMENT,
            format: surface_format,
            color_space: wgpu::SurfaceColorSpace::Auto,
            width,
            height,
            present_mode: wgpu::PresentMode::AutoVsync,
            alpha_mode,
            view_formats: vec![],
            desired_maximum_frame_latency: 2,
        };
        surface.configure(&device, &surface_config);

        let shader = device.create_shader_module(wgpu::ShaderModuleDescriptor {
            label: Some("serpent_sanctuary_wgsl"),
            source: wgpu::ShaderSource::Wgsl(SHADER_SOURCE.into()),
        });

        let sampler = device.create_sampler(&wgpu::SamplerDescriptor {
            label: Some("linear_clamp_sampler"),
            address_mode_u: wgpu::AddressMode::ClampToEdge,
            address_mode_v: wgpu::AddressMode::ClampToEdge,
            address_mode_w: wgpu::AddressMode::ClampToEdge,
            mag_filter: wgpu::FilterMode::Linear,
            min_filter: wgpu::FilterMode::Linear,
            mipmap_filter: wgpu::MipmapFilterMode::Linear,
            ..Default::default()
        });

        let backdrop_bgl = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            label: Some("backdrop_bgl"),
            entries: &[wgpu::BindGroupLayoutEntry {
                binding: 0,
                visibility: wgpu::ShaderStages::VERTEX_FRAGMENT,
                ty: wgpu::BindingType::Buffer {
                    ty: wgpu::BufferBindingType::Uniform,
                    has_dynamic_offset: false,
                    min_binding_size: None,
                },
                count: None,
            }],
        });
        let backdrop_pl = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
            label: Some("backdrop_pl"),
            bind_group_layouts: &[Some(&backdrop_bgl)],
            ..Default::default()
        });
        let backdrop_pipe = device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
            label: Some("backdrop_pipe"),
            layout: Some(&backdrop_pl),
            vertex: wgpu::VertexState {
                module: &shader,
                entry_point: Some("vs_backdrop"),
                compilation_options: wgpu::PipelineCompilationOptions::default(),
                buffers: &[],
            },
            primitive: wgpu::PrimitiveState::default(),
            depth_stencil: None,
            multisample: wgpu::MultisampleState::default(),
            fragment: Some(wgpu::FragmentState {
                module: &shader,
                entry_point: Some("fs_backdrop"),
                compilation_options: wgpu::PipelineCompilationOptions::default(),
                targets: &[Some(wgpu::ColorTargetState {
                    format: hdr_format,
                    blend: None,
                    write_mask: wgpu::ColorWrites::ALL,
                })],
            }),
            multiview_mask: None,
            cache: None,
        });
        let backdrop_ubufs: [wgpu::Buffer; 5] = std::array::from_fn(|i| {
            device.create_buffer(&wgpu::BufferDescriptor {
                label: Some(&format!("backdrop_u_{i}")),
                size: std::mem::size_of::<BackdropUniform>() as u64,
                usage: wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST,
                mapped_at_creation: false,
            })
        });
        let backdrop_bgs: [wgpu::BindGroup; 5] = std::array::from_fn(|i| {
            device.create_bind_group(&wgpu::BindGroupDescriptor {
                label: Some(&format!("backdrop_bg_{i}")),
                layout: &backdrop_bgl,
                entries: &[wgpu::BindGroupEntry {
                    binding: 0,
                    resource: backdrop_ubufs[i].as_entire_binding(),
                }],
            })
        });

        let shape_bgl = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            label: Some("shape_bgl"),
            entries: &[wgpu::BindGroupLayoutEntry {
                binding: 4,
                visibility: wgpu::ShaderStages::VERTEX_FRAGMENT,
                ty: wgpu::BindingType::Buffer {
                    ty: wgpu::BufferBindingType::Uniform,
                    has_dynamic_offset: false,
                    min_binding_size: None,
                },
                count: None,
            }],
        });
        let shape_pl = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
            label: Some("shape_pl"),
            bind_group_layouts: &[Some(&shape_bgl)],
            ..Default::default()
        });
        let shape_pipe_hdr =
            make_shape_pipeline(&device, &shader, &shape_pl, hdr_format, "shape_hdr");
        let shape_pipe_surface =
            make_shape_pipeline(&device, &shader, &shape_pl, surface_format, "shape_surf");

        let shape_ubuf = device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("shape_u"),
            size: std::mem::size_of::<ShapeUniform>() as u64,
            usage: wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST,
            mapped_at_creation: false,
        });
        let shape_bg = device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: Some("shape_bg"),
            layout: &shape_bgl,
            entries: &[wgpu::BindGroupEntry {
                binding: 4,
                resource: shape_ubuf.as_entire_binding(),
            }],
        });

        let lighting = LightingPass::new(
            &device,
            &queue,
            &shader,
            &sampler,
            hdr_format,
            map,
            map_version,
        );
        let postfx = PostFxPipeline::new(
            &device,
            &shader,
            &sampler,
            hdr_format,
            surface_format,
            width,
            height,
        );

        let blit_bgl = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            label: Some("blit_bgl"),
            entries: &[
                wgpu::BindGroupLayoutEntry {
                    binding: 3,
                    visibility: wgpu::ShaderStages::FRAGMENT,
                    ty: wgpu::BindingType::Sampler(wgpu::SamplerBindingType::Filtering),
                    count: None,
                },
                wgpu::BindGroupLayoutEntry {
                    binding: 6,
                    visibility: wgpu::ShaderStages::FRAGMENT,
                    ty: wgpu::BindingType::Texture {
                        sample_type: wgpu::TextureSampleType::Float { filterable: true },
                        view_dimension: wgpu::TextureViewDimension::D2,
                        multisampled: false,
                    },
                    count: None,
                },
                wgpu::BindGroupLayoutEntry {
                    binding: 9,
                    visibility: wgpu::ShaderStages::VERTEX_FRAGMENT,
                    ty: wgpu::BindingType::Buffer {
                        ty: wgpu::BufferBindingType::Uniform,
                        has_dynamic_offset: false,
                        min_binding_size: None,
                    },
                    count: None,
                },
            ],
        });
        let blit_pl = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
            label: Some("blit_pl"),
            bind_group_layouts: &[Some(&blit_bgl)],
            ..Default::default()
        });
        let blit_pipe = device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
            label: Some("blit_pipe"),
            layout: Some(&blit_pl),
            vertex: wgpu::VertexState {
                module: &shader,
                entry_point: Some("vs_blit"),
                compilation_options: wgpu::PipelineCompilationOptions::default(),
                buffers: &[],
            },
            primitive: wgpu::PrimitiveState::default(),
            depth_stencil: None,
            multisample: wgpu::MultisampleState::default(),
            fragment: Some(wgpu::FragmentState {
                module: &shader,
                entry_point: Some("fs_blit"),
                compilation_options: wgpu::PipelineCompilationOptions::default(),
                targets: &[Some(wgpu::ColorTargetState {
                    format: surface_format,
                    blend: None,
                    write_mask: wgpu::ColorWrites::ALL,
                })],
            }),
            multiview_mask: None,
            cache: None,
        });

        let blit_ubufs: [wgpu::Buffer; 5] = std::array::from_fn(|i| {
            device.create_buffer(&wgpu::BufferDescriptor {
                label: Some(&format!("blit_u_{i}")),
                size: std::mem::size_of::<BlitUniform>() as u64,
                usage: wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST,
                mapped_at_creation: false,
            })
        });
        let blit_sdf_bg = make_blit_bg(
            &device,
            &blit_bgl,
            &sampler,
            &lighting.sdf_view,
            &blit_ubufs[0],
            "blit_sdf_bg",
        );

        let hdr_inst_buf = GrowableInstanceBuffer::new(&device, "hdr_shapes_vbo", 4096);
        let debug_inst_buf = GrowableInstanceBuffer::new(&device, "debug_shapes_vbo", 1024);

        Ok(Self {
            surface,
            device,
            queue,
            surface_config,
            surface_format,
            hdr_format,
            sampler,
            backdrop_pipe,
            backdrop_ubufs,
            backdrop_bgs,
            shape_pipe_hdr,
            shape_pipe_surface,
            shape_ubuf,
            shape_bg,
            hdr_inst_buf,
            debug_inst_buf,
            blit_pipe,
            blit_bgl,
            blit_ubufs,
            blit_sdf_bg,
            blit_mip_bgs: None,
            blit_synced_pyramid: 0,
            lighting,
            postfx,
            pending_resize: None,
        })
    }

    pub fn hdr_format_name(&self) -> &'static str {
        if self.hdr_format == wgpu::TextureFormat::Rg11b10Ufloat {
            "RG11B10F"
        } else {
            "RGBA16F"
        }
    }

    pub fn on_resize(&mut self, width: u32, height: u32) {
        if width == 0 || height == 0 {
            return;
        }
        if width != self.surface_config.width || height != self.surface_config.height {
            self.surface_config.width = width;
            self.surface_config.height = height;
            self.surface.configure(&self.device, &self.surface_config);
            self.pending_resize = Some((
                (width, height),
                Instant::now() + Duration::from_millis(RESIZE_DEBOUNCE_MS),
            ));
        }
    }

    pub fn sync_map(&mut self, map: &GameMap, map_version: u64) {
        self.lighting.sync_map(&self.queue, map, map_version);
    }

    pub fn is_bloom_active(&self) -> bool {
        self.postfx.last_bloom_active
    }

    pub fn debug_mip_sizes(&self) -> Option<[(u32, u32); 4]> {
        self.postfx.debug_mip_views().map(|v| {
            [
                (v[0].1, v[0].2),
                (v[1].1, v[1].2),
                (v[2].1, v[2].2),
                (v[3].1, v[3].2),
            ]
        })
    }

    fn sync_debug_mip_bgs(&mut self) {
        if self.blit_synced_pyramid == self.postfx.pyramid_version {
            return;
        }
        self.blit_synced_pyramid = self.postfx.pyramid_version;
        self.blit_mip_bgs = self.postfx.debug_mip_views().map(|mip_views| {
            std::array::from_fn(|i| {
                make_blit_bg(
                    &self.device,
                    &self.blit_bgl,
                    &self.sampler,
                    mip_views[i].0,
                    &self.blit_ubufs[i + 1],
                    &format!("blit_mip_bg_{i}"),
                )
            })
        });
    }

    pub fn render_frame(
        &mut self,
        params: &FrameParams<'_>,
        hdr_shapes: &ShapeBatch,
        debug_shapes: &ShapeBatch,
    ) {
        if self.surface_config.width == 0 || self.surface_config.height == 0 {
            return;
        }

        // Отложенный debounced resize с освобождением старых текстур до аллокации новых
        if let Some(((w, h), deadline)) = self.pending_resize
            && Instant::now() >= deadline
        {
            self.pending_resize = None;
            self.blit_mip_bgs = None;
            self.postfx.resize(&self.device, &self.sampler, w, h);
        }

        // Ленивое включение/выключение Bloom-пирамиды
        let want_bloom = params.postfx_mode != PostFxMode::Off && params.bloom_intensity > 0.001;
        if !want_bloom && self.blit_mip_bgs.is_some() {
            self.blit_mip_bgs = None;
        }
        self.postfx
            .ensure_bloom_state(&self.device, &self.sampler, want_bloom);
        self.sync_debug_mip_bgs();

        let frame = match self.surface.get_current_texture() {
            wgpu::CurrentSurfaceTexture::Success(frame)
            | wgpu::CurrentSurfaceTexture::Suboptimal(frame) => frame,
            wgpu::CurrentSurfaceTexture::Outdated | wgpu::CurrentSurfaceTexture::Lost => {
                self.surface.configure(&self.device, &self.surface_config);
                return;
            }
            _ => return,
        };
        let swapchain_view = frame
            .texture
            .create_view(&wgpu::TextureViewDescriptor::default());

        let Some(scene_view) = self.postfx.scene_view() else {
            return;
        };

        let layout = params.layout;
        let sw = layout.screen_w;
        let sh = layout.screen_h;

        let m = 48.0;
        let backdrop_rects = [
            [0.0, 0.0, sw, sh],
            [-m, -m, sw + m * 2.0, (layout.origin_y + m).max(0.0)],
            [
                -m,
                layout.origin_y + layout.board_h,
                sw + m * 2.0,
                (sh - (layout.origin_y + layout.board_h) + m).max(0.0),
            ],
            [
                -m,
                layout.origin_y,
                (layout.origin_x + m).max(0.0),
                layout.board_h,
            ],
            [
                layout.origin_x + layout.board_w,
                layout.origin_y,
                (sw - (layout.origin_x + layout.board_w) + m).max(0.0),
                layout.board_h,
            ],
        ];

        let bg_lin = color_to_linear(params.pal.bg);
        let acc1_lin = color_to_linear(params.pal.frame_portal_a);
        let acc2_lin = color_to_linear(params.pal.combo_accent);
        let warm_lin = color_to_linear(params.pal.lantern_warm);
        let reduced_f = if params.reduced_motion { 1.0 } else { 0.0 };

        for (i, &rect) in backdrop_rects.iter().enumerate() {
            let bu = BackdropUniform {
                rect,
                screen_time_biome: [sw, sh, params.time, params.biome.index() as f32],
                fx: [
                    params.combo_heat,
                    params.beat,
                    params.slowmo,
                    params.backdrop_brightness,
                ],
                flags: [reduced_f, 0.0, 0.0, 0.0],
                bg_col: bg_lin,
                accent1: acc1_lin,
                accent2: acc2_lin,
                warm_col: warm_lin,
            };
            self.queue
                .write_buffer(&self.backdrop_ubufs[i], 0, bytemuck::bytes_of(&bu));
        }

        self.lighting.update_uniform(
            &self.queue,
            layout,
            params.biome,
            params.pal,
            params.lights,
            params.lighting_enabled,
            params.combo_heat,
            params.reduced_motion,
            params.beat,
            params.time,
        );

        let shape_u = ShapeUniform {
            screen_time_beat: [sw, sh, params.time, params.beat],
            fx: [
                params.slowmo,
                params.combo_heat,
                params.biome.index() as f32,
                reduced_f,
            ],
            board_rect: [
                layout.origin_x,
                layout.origin_y,
                layout.board_w,
                layout.board_h,
            ],
        };
        self.queue
            .write_buffer(&self.shape_ubuf, 0, bytemuck::bytes_of(&shape_u));

        self.hdr_inst_buf.upload(
            &self.device,
            &self.queue,
            "hdr_shapes_vbo",
            hdr_shapes.as_slice(),
        );
        if !debug_shapes.is_empty() {
            self.debug_inst_buf.upload(
                &self.device,
                &self.queue,
                "debug_shapes_vbo",
                debug_shapes.as_slice(),
            );
        }

        let apply_srgb = if self.surface_format.has_srgb_suffix() {
            0.0
        } else {
            1.0
        };

        if let Some(dbg) = &params.debug_blit {
            let sdf_u = BlitUniform {
                rect: [
                    dbg.sdf_rect.x,
                    dbg.sdf_rect.y,
                    dbg.sdf_rect.w,
                    dbg.sdf_rect.h,
                ],
                screen_mode: [sw, sh, 1.0, apply_srgb],
            };
            self.queue
                .write_buffer(&self.blit_ubufs[0], 0, bytemuck::bytes_of(&sdf_u));
            if dbg.draw_mips {
                for (i, r) in dbg.mip_rects.iter().enumerate() {
                    let mu = BlitUniform {
                        rect: [r.x, r.y, r.w, r.h],
                        screen_mode: [sw, sh, 0.0, apply_srgb],
                    };
                    self.queue
                        .write_buffer(&self.blit_ubufs[i + 1], 0, bytemuck::bytes_of(&mu));
                }
            }
        }

        let mut encoder = self
            .device
            .create_command_encoder(&wgpu::CommandEncoderDescriptor {
                label: Some("serpent_sanctuary_frame"),
            });

        {
            let mut rpass = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
                label: Some("hdr_scene_pass"),
                color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                    view: scene_view,
                    depth_slice: None,
                    resolve_target: None,
                    ops: wgpu::Operations {
                        load: wgpu::LoadOp::Clear(wgpu::Color {
                            r: bg_lin[0] as f64,
                            g: bg_lin[1] as f64,
                            b: bg_lin[2] as f64,
                            a: 1.0,
                        }),
                        store: wgpu::StoreOp::Store,
                    },
                })],
                ..Default::default()
            });

            rpass.set_pipeline(&self.backdrop_pipe);
            rpass.set_bind_group(0, &self.backdrop_bgs[0], &[]);
            rpass.draw(0..6, 0..1);

            self.lighting.draw(&mut rpass);

            let total_hdr = hdr_shapes.len() as u32;
            let split = (params.world_split as u32).min(total_hdr);
            if split > 0 {
                rpass.set_pipeline(&self.shape_pipe_hdr);
                rpass.set_bind_group(0, &self.shape_bg, &[]);
                rpass.set_vertex_buffer(0, self.hdr_inst_buf.buf.slice(..));
                rpass.draw(0..6, 0..split);
            }

            rpass.set_pipeline(&self.backdrop_pipe);
            for i in 1..5 {
                if backdrop_rects[i][2] > 0.0 && backdrop_rects[i][3] > 0.0 {
                    rpass.set_bind_group(0, &self.backdrop_bgs[i], &[]);
                    rpass.draw(0..6, 0..1);
                }
            }

            if total_hdr > split {
                rpass.set_pipeline(&self.shape_pipe_hdr);
                rpass.set_bind_group(0, &self.shape_bg, &[]);
                rpass.set_vertex_buffer(0, self.hdr_inst_buf.buf.slice(..));
                rpass.draw(0..6, split..total_hdr);
            }
        }

        let heat_haze = if params.biome == BiomeId::ObsidianForge {
            0.45 + params.combo_heat * 0.55
        } else {
            0.0
        };

        self.postfx.execute_and_composite(
            &self.queue,
            &mut encoder,
            &swapchain_view,
            sw,
            sh,
            params.postfx_mode,
            params.time,
            params.shake,
            params.slowmo,
            params.bloom_intensity,
            heat_haze,
            params.reduced_motion,
            &params.refracts,
            params.refract_count,
        );

        if !debug_shapes.is_empty() || params.debug_blit.is_some() {
            let mut rpass = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
                label: Some("debug_overlay_pass"),
                color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                    view: &swapchain_view,
                    depth_slice: None,
                    resolve_target: None,
                    ops: wgpu::Operations {
                        load: wgpu::LoadOp::Load,
                        store: wgpu::StoreOp::Store,
                    },
                })],
                ..Default::default()
            });

            if !debug_shapes.is_empty() {
                rpass.set_pipeline(&self.shape_pipe_surface);
                rpass.set_bind_group(0, &self.shape_bg, &[]);
                rpass.set_vertex_buffer(0, self.debug_inst_buf.buf.slice(..));
                rpass.draw(0..6, 0..(debug_shapes.len() as u32));
            }

            if let Some(dbg) = &params.debug_blit {
                rpass.set_pipeline(&self.blit_pipe);
                rpass.set_bind_group(0, &self.blit_sdf_bg, &[]);
                rpass.draw(0..6, 0..1);
                if dbg.draw_mips
                    && let Some(mip_bgs) = &self.blit_mip_bgs
                {
                    for bg in mip_bgs {
                        rpass.set_bind_group(0, bg, &[]);
                        rpass.draw(0..6, 0..1);
                    }
                }
            }
        }

        let _ = self.queue.submit(std::iter::once(encoder.finish()));
        self.queue.present(frame);
    }
}

fn make_shape_pipeline(
    device: &wgpu::Device,
    shader: &wgpu::ShaderModule,
    layout: &wgpu::PipelineLayout,
    format: wgpu::TextureFormat,
    label: &str,
) -> wgpu::RenderPipeline {
    device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
        label: Some(label),
        layout: Some(layout),
        vertex: wgpu::VertexState {
            module: shader,
            entry_point: Some("vs_shape"),
            compilation_options: wgpu::PipelineCompilationOptions::default(),
            buffers: &[Some(ShapeInstance::desc())],
        },
        primitive: wgpu::PrimitiveState::default(),
        depth_stencil: None,
        multisample: wgpu::MultisampleState::default(),
        fragment: Some(wgpu::FragmentState {
            module: shader,
            entry_point: Some("fs_shape"),
            compilation_options: wgpu::PipelineCompilationOptions::default(),
            targets: &[Some(wgpu::ColorTargetState {
                format,
                blend: Some(wgpu::BlendState::ALPHA_BLENDING),
                write_mask: wgpu::ColorWrites::ALL,
            })],
        }),
        multiview_mask: None,
        cache: None,
    })
}

fn make_blit_bg(
    device: &wgpu::Device,
    layout: &wgpu::BindGroupLayout,
    sampler: &wgpu::Sampler,
    tex_view: &wgpu::TextureView,
    ubuf: &wgpu::Buffer,
    label: &str,
) -> wgpu::BindGroup {
    device.create_bind_group(&wgpu::BindGroupDescriptor {
        label: Some(label),
        layout,
        entries: &[
            wgpu::BindGroupEntry {
                binding: 3,
                resource: wgpu::BindingResource::Sampler(sampler),
            },
            wgpu::BindGroupEntry {
                binding: 6,
                resource: wgpu::BindingResource::TextureView(tex_view),
            },
            wgpu::BindGroupEntry {
                binding: 9,
                resource: ubuf.as_entire_binding(),
            },
        ],
    })
}
