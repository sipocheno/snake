use bytemuck::{Pod, Zeroable};
use glam::{Vec2, vec2};

use crate::biomes::BiomePalette;
use crate::gfx::color_to_linear;
use crate::map::GameMap;
use crate::types::{BLACK, BiomeId, BoardLayout, Color, GRID_HEIGHT, GRID_WIDTH, TOTAL_CELLS};

pub const SDF_SCALE: usize = 4;
pub const SDF_W: u32 = (GRID_WIDTH as usize * SDF_SCALE) as u32;
pub const SDF_H: u32 = (GRID_HEIGHT as usize * SDF_SCALE) as u32;

pub const MAX_LIGHTS: usize = 8;

#[derive(Clone, Copy, Debug)]
pub struct Light2D {
    pub pos: Vec2,
    pub radius: f32,
    pub intensity: f32,
    pub color: Color,
}

impl Default for Light2D {
    fn default() -> Self {
        Self {
            pos: Vec2::ZERO,
            radius: 1.0,
            intensity: 0.0,
            color: BLACK,
        }
    }
}

#[repr(C)]
#[derive(Clone, Copy, Pod, Zeroable)]
pub struct LightingUniform {
    pub board_rect: [f32; 4],
    pub screen_flags: [f32; 4],
    pub biome_fx: [f32; 4],
    pub tile_a: [f32; 4],
    pub tile_b: [f32; 4],
    pub ambient: [f32; 4],
    pub accent: [f32; 4],
    pub light_geom: [[f32; 4]; MAX_LIGHTS],
    pub light_col: [[f32; 4]; MAX_LIGHTS],
}

pub struct LightingPass {
    pipeline: wgpu::RenderPipeline,
    uniform_buf: wgpu::Buffer,
    sdf_tex: wgpu::Texture,
    pub sdf_view: wgpu::TextureView,
    bind_group: wgpu::BindGroup,

    has_obstacles: bool,
    synced_version: u64,
    last_obstacles: [bool; TOTAL_CELLS],
    cpu_f16_buf: Vec<u16>,
}

impl LightingPass {
    pub fn new(
        device: &wgpu::Device,
        queue: &wgpu::Queue,
        shader: &wgpu::ShaderModule,
        sampler: &wgpu::Sampler,
        hdr_format: wgpu::TextureFormat,
        map: &GameMap,
        map_version: u64,
    ) -> Self {
        let sdf_tex = device.create_texture(&wgpu::TextureDescriptor {
            label: Some("board_sdf_r16f"),
            size: wgpu::Extent3d {
                width: SDF_W,
                height: SDF_H,
                depth_or_array_layers: 1,
            },
            mip_level_count: 1,
            sample_count: 1,
            dimension: wgpu::TextureDimension::D2,
            format: wgpu::TextureFormat::R16Float,
            usage: wgpu::TextureUsages::TEXTURE_BINDING | wgpu::TextureUsages::COPY_DST,
            view_formats: &[],
            texture_binding_view_dimension: None,
        });
        let sdf_view = sdf_tex.create_view(&wgpu::TextureViewDescriptor::default());

        let uniform_buf = device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("lighting_uniform"),
            size: std::mem::size_of::<LightingUniform>() as u64,
            usage: wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST,
            mapped_at_creation: false,
        });

        let bgl = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            label: Some("lighting_bgl"),
            entries: &[
                wgpu::BindGroupLayoutEntry {
                    binding: 1,
                    visibility: wgpu::ShaderStages::VERTEX_FRAGMENT,
                    ty: wgpu::BindingType::Buffer {
                        ty: wgpu::BufferBindingType::Uniform,
                        has_dynamic_offset: false,
                        min_binding_size: None,
                    },
                    count: None,
                },
                wgpu::BindGroupLayoutEntry {
                    binding: 2,
                    visibility: wgpu::ShaderStages::FRAGMENT,
                    ty: wgpu::BindingType::Texture {
                        sample_type: wgpu::TextureSampleType::Float { filterable: true },
                        view_dimension: wgpu::TextureViewDimension::D2,
                        multisampled: false,
                    },
                    count: None,
                },
                wgpu::BindGroupLayoutEntry {
                    binding: 3,
                    visibility: wgpu::ShaderStages::FRAGMENT,
                    ty: wgpu::BindingType::Sampler(wgpu::SamplerBindingType::Filtering),
                    count: None,
                },
            ],
        });

        let bind_group = device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: Some("lighting_bg"),
            layout: &bgl,
            entries: &[
                wgpu::BindGroupEntry {
                    binding: 1,
                    resource: uniform_buf.as_entire_binding(),
                },
                wgpu::BindGroupEntry {
                    binding: 2,
                    resource: wgpu::BindingResource::TextureView(&sdf_view),
                },
                wgpu::BindGroupEntry {
                    binding: 3,
                    resource: wgpu::BindingResource::Sampler(sampler),
                },
            ],
        });
        let layout = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
            label: Some("lighting_pl"),
            bind_group_layouts: &[Some(&bgl)],
            ..Default::default()
        });

        let pipeline = device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
            label: Some("lighting_pipeline"),
            layout: Some(&layout),
            vertex: wgpu::VertexState {
                module: shader,
                entry_point: Some("vs_lighting"),
                compilation_options: wgpu::PipelineCompilationOptions::default(),
                buffers: &[],
            },
            primitive: wgpu::PrimitiveState::default(),
            depth_stencil: None,
            multisample: wgpu::MultisampleState::default(),
            fragment: Some(wgpu::FragmentState {
                module: shader,
                entry_point: Some("fs_lighting"),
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

        let mut pass = Self {
            pipeline,
            uniform_buf,
            sdf_tex,
            sdf_view,
            bind_group,
            has_obstacles: false,
            synced_version: map_version.wrapping_sub(1),
            last_obstacles: [!map.obstacles[0]; TOTAL_CELLS],
            cpu_f16_buf: vec![0u16; (SDF_W * SDF_H) as usize],
        };
        pass.sync_map(queue, map, map_version);
        pass
    }

    /// Перепекает 80×80 R16Float SDF-карту строго при изменении твёрдых препятствий.
    pub fn sync_map(&mut self, queue: &wgpu::Queue, map: &GameMap, map_version: u64) {
        if map_version == self.synced_version {
            return;
        }
        self.synced_version = map_version;
        if map.obstacles == self.last_obstacles {
            return;
        }
        self.last_obstacles = map.obstacles;
        self.has_obstacles = bake_sdf_r16f(&map.obstacles, &mut self.cpu_f16_buf);

        queue.write_texture(
            wgpu::TexelCopyTextureInfo {
                texture: &self.sdf_tex,
                mip_level: 0,
                origin: wgpu::Origin3d::ZERO,
                aspect: wgpu::TextureAspect::All,
            },
            bytemuck::cast_slice(&self.cpu_f16_buf),
            wgpu::TexelCopyBufferLayout {
                offset: 0,
                bytes_per_row: Some(SDF_W * 2),
                rows_per_image: Some(SDF_H),
            },
            wgpu::Extent3d {
                width: SDF_W,
                height: SDF_H,
                depth_or_array_layers: 1,
            },
        );
    }

    #[allow(clippy::too_many_arguments)]
    pub fn update_uniform(
        &self,
        queue: &wgpu::Queue,
        layout: &BoardLayout,
        biome: BiomeId,
        pal: &BiomePalette,
        lights: &[Light2D; MAX_LIGHTS],
        enabled: bool,
        combo_heat: f32,
        reduced_motion: bool,
        beat: f32,
        time: f32,
    ) {
        let mut light_geom = [[0.0f32; 4]; MAX_LIGHTS];
        let mut light_col = [[0.0f32; 4]; MAX_LIGHTS];
        let mut active_count = 0usize;

        for l in lights {
            if l.intensity > 0.001 && active_count < MAX_LIGHTS {
                light_geom[active_count] = [l.pos.x, l.pos.y, l.radius.max(0.1), l.intensity];
                let lin = color_to_linear(l.color);
                light_col[active_count] = [lin[0], lin[1], lin[2], 1.0];
                active_count += 1;
            }
        }

        let ta = color_to_linear(pal.tile_a);
        let tb = color_to_linear(pal.tile_b);
        let amb = color_to_linear(pal.ambient_light);
        let acc = color_to_linear(pal.frame_portal_a);

        let u = LightingUniform {
            board_rect: [
                layout.origin_x,
                layout.origin_y,
                layout.board_w,
                layout.board_h,
            ],
            screen_flags: [
                layout.screen_w,
                layout.screen_h,
                if self.has_obstacles { 1.0 } else { 0.0 },
                if enabled { 1.0 } else { 0.0 },
            ],
            biome_fx: [
                biome.index() as f32,
                combo_heat,
                if reduced_motion { 1.0 } else { 0.0 },
                0.0,
            ],
            tile_a: [ta[0], ta[1], ta[2], beat],
            tile_b: [tb[0], tb[1], tb[2], time],
            ambient: [amb[0], amb[1], amb[2], active_count as f32],
            accent: [acc[0], acc[1], acc[2], 1.0],
            light_geom,
            light_col,
        };
        queue.write_buffer(&self.uniform_buf, 0, bytemuck::bytes_of(&u));
    }

    pub fn draw<'a>(&'a self, rpass: &mut wgpu::RenderPass<'a>) {
        rpass.set_pipeline(&self.pipeline);
        rpass.set_bind_group(0, &self.bind_group, &[]);
        rpass.draw(0..6, 0..1);
    }
}

fn bake_sdf_r16f(obstacles: &[bool; TOTAL_CELLS], out: &mut [u16]) -> bool {
    let mut obs_centers: Vec<(f32, f32)> = Vec::with_capacity(64);
    for y in 0..GRID_HEIGHT {
        for x in 0..GRID_WIDTH {
            let idx = (y * GRID_WIDTH + x) as usize;
            if obstacles[idx] {
                obs_centers.push((x as f32 + 0.5, y as f32 + 0.5));
            }
        }
    }

    if obs_centers.is_empty() {
        let far = f32_to_f16(20.0);
        out.fill(far);
        return false;
    }

    let inv_scale = 1.0 / SDF_SCALE as f32;
    let w = SDF_W as usize;
    let h = SDF_H as usize;

    for py in 0..h {
        let gy = (py as f32 + 0.5) * inv_scale;
        let row = py * w;
        for px in 0..w {
            let gx = (px as f32 + 0.5) * inv_scale;
            let mut min_sd = 30.0f32;

            for &(cx, cy) in &obs_centers {
                let dx = (gx - cx).abs() - 0.5;
                let dy = (gy - cy).abs() - 0.5;
                let outside = vec2(dx.max(0.0), dy.max(0.0)).length();
                let inside = dx.max(dy).min(0.0);
                let sd = outside + inside;
                if sd < min_sd {
                    min_sd = sd;
                }
            }

            out[row + px] = f32_to_f16(min_sd);
        }
    }

    true
}

fn f32_to_f16(val: f32) -> u16 {
    let bits = val.to_bits();
    let sign = ((bits >> 16) & 0x8000) as u16;
    let exp = ((bits >> 23) & 0xFF) as i32;
    let frac = bits & 0x007F_FFFF;

    if exp == 0xFF {
        return sign | 0x7BFF;
    }
    let new_exp = exp - 127 + 15;
    if new_exp >= 31 {
        return sign | 0x7BFF;
    }
    if new_exp <= 0 {
        if new_exp < -10 {
            return sign;
        }
        let mant = (frac | 0x0080_0000) >> (14 - new_exp);
        return sign | (mant as u16);
    }
    sign | ((new_exp as u16) << 10) | ((frac >> 13) as u16)
}
