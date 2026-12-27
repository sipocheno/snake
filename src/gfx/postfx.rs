use bytemuck::{Pod, Zeroable};

use crate::types::PostFxMode;

pub const BLOOM_LEVELS: usize = 5;
pub const HDR_FORMAT: wgpu::TextureFormat = wgpu::TextureFormat::Rgba16Float;

#[repr(C)]
#[derive(Clone, Copy, Pod, Zeroable)]
struct BloomUniform {
    params: [f32; 4],
}

#[repr(C)]
#[derive(Clone, Copy, Pod, Zeroable)]
struct CompositeUniform {
    screen_time_bloom: [f32; 4],
    fx: [f32; 4],
    output_cfg: [f32; 4],
}

struct MipLevel {
    _tex: wgpu::Texture,
    view: wgpu::TextureView,
    w: u32,
    h: u32,
}

impl MipLevel {
    fn new(device: &wgpu::Device, label: &str, w: u32, h: u32) -> Self {
        let w = w.max(2);
        let h = h.max(2);
        let tex = device.create_texture(&wgpu::TextureDescriptor {
            label: Some(label),
            size: wgpu::Extent3d {
                width: w,
                height: h,
                depth_or_array_layers: 1,
            },
            mip_level_count: 1,
            sample_count: 1,
            dimension: wgpu::TextureDimension::D2,
            format: HDR_FORMAT,
            usage: wgpu::TextureUsages::RENDER_ATTACHMENT | wgpu::TextureUsages::TEXTURE_BINDING,
            view_formats: &[],
            texture_binding_view_dimension: None,
        });
        let view = tex.create_view(&wgpu::TextureViewDescriptor::default());
        Self {
            _tex: tex,
            view,
            w,
            h,
        }
    }
}

struct PyramidResources {
    scene: MipLevel,
    down: [MipLevel; BLOOM_LEVELS],
    up: [MipLevel; BLOOM_LEVELS - 1],
    prefilter_bg: wgpu::BindGroup,
    down_bgs: [wgpu::BindGroup; BLOOM_LEVELS - 1],
    up_bgs: [wgpu::BindGroup; BLOOM_LEVELS - 1],
    composite_bg: wgpu::BindGroup,
}

pub struct PostFxPipeline {
    prefilter_pipe: wgpu::RenderPipeline,
    down_pipe: wgpu::RenderPipeline,
    up_pipe: wgpu::RenderPipeline,
    composite_pipe: wgpu::RenderPipeline,

    single_bgl: wgpu::BindGroupLayout,
    dual_bgl: wgpu::BindGroupLayout,
    composite_bgl: wgpu::BindGroupLayout,

    prefilter_ubuf: wgpu::Buffer,
    down_ubufs: [wgpu::Buffer; BLOOM_LEVELS - 1],
    up_ubufs: [wgpu::Buffer; BLOOM_LEVELS - 1],
    composite_ubuf: wgpu::Buffer,

    pyramid: PyramidResources,
    surface_is_srgb: bool,
    pub last_bloom_active: bool,
    /// Инкрементируется при пересоздании пирамиды, чтобы пересобрать debug blit bind groups.
    pub pyramid_version: u64,
}

impl PostFxPipeline {
    pub fn new(
        device: &wgpu::Device,
        shader: &wgpu::ShaderModule,
        sampler: &wgpu::Sampler,
        surface_format: wgpu::TextureFormat,
        width: u32,
        height: u32,
    ) -> Self {
        let single_bgl = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            label: Some("bloom_single_bgl"),
            entries: &[
                wgpu::BindGroupLayoutEntry {
                    binding: 3,
                    visibility: wgpu::ShaderStages::FRAGMENT,
                    ty: wgpu::BindingType::Sampler(wgpu::SamplerBindingType::Filtering),
                    count: None,
                },
                wgpu::BindGroupLayoutEntry {
                    binding: 5,
                    visibility: wgpu::ShaderStages::FRAGMENT,
                    ty: wgpu::BindingType::Buffer {
                        ty: wgpu::BufferBindingType::Uniform,
                        has_dynamic_offset: false,
                        min_binding_size: None,
                    },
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
            ],
        });

        let dual_bgl = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            label: Some("bloom_dual_bgl"),
            entries: &[
                wgpu::BindGroupLayoutEntry {
                    binding: 3,
                    visibility: wgpu::ShaderStages::FRAGMENT,
                    ty: wgpu::BindingType::Sampler(wgpu::SamplerBindingType::Filtering),
                    count: None,
                },
                wgpu::BindGroupLayoutEntry {
                    binding: 5,
                    visibility: wgpu::ShaderStages::FRAGMENT,
                    ty: wgpu::BindingType::Buffer {
                        ty: wgpu::BufferBindingType::Uniform,
                        has_dynamic_offset: false,
                        min_binding_size: None,
                    },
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
                    binding: 7,
                    visibility: wgpu::ShaderStages::FRAGMENT,
                    ty: wgpu::BindingType::Texture {
                        sample_type: wgpu::TextureSampleType::Float { filterable: true },
                        view_dimension: wgpu::TextureViewDimension::D2,
                        multisampled: false,
                    },
                    count: None,
                },
            ],
        });

        let composite_bgl = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            label: Some("composite_bgl"),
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
                    binding: 7,
                    visibility: wgpu::ShaderStages::FRAGMENT,
                    ty: wgpu::BindingType::Texture {
                        sample_type: wgpu::TextureSampleType::Float { filterable: true },
                        view_dimension: wgpu::TextureViewDimension::D2,
                        multisampled: false,
                    },
                    count: None,
                },
                wgpu::BindGroupLayoutEntry {
                    binding: 8,
                    visibility: wgpu::ShaderStages::FRAGMENT,
                    ty: wgpu::BindingType::Buffer {
                        ty: wgpu::BufferBindingType::Uniform,
                        has_dynamic_offset: false,
                        min_binding_size: None,
                    },
                    count: None,
                },
            ],
        });

        let prefilter_pipe = make_fs_pipeline(
            device,
            shader,
            "bloom_prefilter",
            "fs_bloom_prefilter",
            &single_bgl,
            HDR_FORMAT,
        );
        let down_pipe = make_fs_pipeline(
            device,
            shader,
            "bloom_down",
            "fs_bloom_downsample",
            &single_bgl,
            HDR_FORMAT,
        );
        let up_pipe = make_fs_pipeline(
            device,
            shader,
            "bloom_up",
            "fs_bloom_upsample",
            &dual_bgl,
            HDR_FORMAT,
        );
        let composite_pipe = make_fs_pipeline(
            device,
            shader,
            "composite",
            "fs_composite",
            &composite_bgl,
            surface_format,
        );

        let mk_ubuf = |label: &str, size: usize| {
            device.create_buffer(&wgpu::BufferDescriptor {
                label: Some(label),
                size: size as u64,
                usage: wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST,
                mapped_at_creation: false,
            })
        };

        let bloom_sz = std::mem::size_of::<BloomUniform>();
        let prefilter_ubuf = mk_ubuf("bloom_prefilter_u", bloom_sz);
        let down_ubufs = std::array::from_fn(|i| mk_ubuf(&format!("bloom_down_u_{i}"), bloom_sz));
        let up_ubufs = std::array::from_fn(|i| mk_ubuf(&format!("bloom_up_u_{i}"), bloom_sz));
        let composite_ubuf = mk_ubuf("composite_u", std::mem::size_of::<CompositeUniform>());

        let pyramid = build_pyramid(
            device,
            sampler,
            &single_bgl,
            &dual_bgl,
            &composite_bgl,
            &prefilter_ubuf,
            &down_ubufs,
            &up_ubufs,
            &composite_ubuf,
            width,
            height,
        );

        Self {
            prefilter_pipe,
            down_pipe,
            up_pipe,
            composite_pipe,
            single_bgl,
            dual_bgl,
            composite_bgl,
            prefilter_ubuf,
            down_ubufs,
            up_ubufs,
            composite_ubuf,
            pyramid,
            surface_is_srgb: surface_format.has_srgb_suffix(),
            last_bloom_active: true,
            pyramid_version: 1,
        }
    }

    pub fn resize(
        &mut self,
        device: &wgpu::Device,
        sampler: &wgpu::Sampler,
        width: u32,
        height: u32,
    ) {
        let w = width.max(2);
        let h = height.max(2);
        if w == self.pyramid.scene.w && h == self.pyramid.scene.h {
            return;
        }
        self.pyramid = build_pyramid(
            device,
            sampler,
            &self.single_bgl,
            &self.dual_bgl,
            &self.composite_bgl,
            &self.prefilter_ubuf,
            &self.down_ubufs,
            &self.up_ubufs,
            &self.composite_ubuf,
            w,
            h,
        );
        self.pyramid_version = self.pyramid_version.wrapping_add(1);
    }

    pub fn scene_view(&self) -> &wgpu::TextureView {
        &self.pyramid.scene.view
    }

    pub fn debug_mip_views(&self) -> [(&wgpu::TextureView, u32, u32); 4] {
        [
            (
                &self.pyramid.down[0].view,
                self.pyramid.down[0].w,
                self.pyramid.down[0].h,
            ),
            (
                &self.pyramid.down[1].view,
                self.pyramid.down[1].w,
                self.pyramid.down[1].h,
            ),
            (
                &self.pyramid.down[2].view,
                self.pyramid.down[2].w,
                self.pyramid.down[2].h,
            ),
            (
                &self.pyramid.down[3].view,
                self.pyramid.down[3].w,
                self.pyramid.down[3].h,
            ),
        ]
    }

    #[allow(clippy::too_many_arguments)]
    pub fn execute_and_composite(
        &mut self,
        queue: &wgpu::Queue,
        encoder: &mut wgpu::CommandEncoder,
        swapchain_view: &wgpu::TextureView,
        screen_w: f32,
        screen_h: f32,
        mode: PostFxMode,
        time: f32,
        shake: f32,
        slowmo: f32,
        bloom_scale: f32,
    ) {
        let (base_bloom, scatter, crt) = match mode {
            PostFxMode::Bloom => (0.58f32, 0.72f32, 0.0f32),
            PostFxMode::CrtBloom => (0.68f32, 0.76f32, 1.0f32),
            PostFxMode::Off => (0.0f32, 0.0f32, 0.0f32),
        };
        let bloom_intensity = (base_bloom * bloom_scale.clamp(0.0, 1.5)).max(0.0);
        let run_bloom = mode != PostFxMode::Off && bloom_intensity > 0.001;
        self.last_bloom_active = run_bloom;

        if run_bloom {
            // 1. Karis Prefilter (Scene -> Down[0])
            let pre_u = BloomUniform {
                params: [
                    1.0 / self.pyramid.scene.w as f32,
                    1.0 / self.pyramid.scene.h as f32,
                    0.82,
                    0.42,
                ],
            };
            queue.write_buffer(&self.prefilter_ubuf, 0, bytemuck::bytes_of(&pre_u));
            run_fullscreen_pass(
                encoder,
                "bloom_prefilter",
                &self.pyramid.down[0].view,
                &self.prefilter_pipe,
                &self.pyramid.prefilter_bg,
            );

            // 2. Dual Kawase Downsample (Down[i] -> Down[i+1])
            for i in 0..(BLOOM_LEVELS - 1) {
                let src = &self.pyramid.down[i];
                let du = BloomUniform {
                    params: [1.0 / src.w as f32, 1.0 / src.h as f32, 1.0, 0.0],
                };
                queue.write_buffer(&self.down_ubufs[i], 0, bytemuck::bytes_of(&du));
                run_fullscreen_pass(
                    encoder,
                    "bloom_downsample",
                    &self.pyramid.down[i + 1].view,
                    &self.down_pipe,
                    &self.pyramid.down_bgs[i],
                );
            }

            // 3. Dual Kawase Upsample (от самого мелкого мипа обратно к Up[0])
            for i in (0..(BLOOM_LEVELS - 1)).rev() {
                let src = if i == BLOOM_LEVELS - 2 {
                    &self.pyramid.down[BLOOM_LEVELS - 1]
                } else {
                    &self.pyramid.up[i + 1]
                };
                let uu = BloomUniform {
                    params: [0.5 / src.w as f32, 0.5 / src.h as f32, 1.15, scatter],
                };
                queue.write_buffer(&self.up_ubufs[i], 0, bytemuck::bytes_of(&uu));
                run_fullscreen_pass(
                    encoder,
                    "bloom_upsample",
                    &self.pyramid.up[i].view,
                    &self.up_pipe,
                    &self.pyramid.up_bgs[i],
                );
            }
        }

        // 4. Финальный HDR Composite (AgX tone mapping + CRT + CA + Slow-Mo -> Swapchain)
        let aberration = (shake * 0.0014).clamp(0.0, 0.018);
        let comp_u = CompositeUniform {
            screen_time_bloom: [
                screen_w.max(1.0),
                screen_h.max(1.0),
                time,
                if run_bloom { bloom_intensity } else { 0.0 },
            ],
            fx: [crt, aberration, slowmo.clamp(0.0, 1.0), 0.0], // 0.0 = AgX
            output_cfg: [if self.surface_is_srgb { 0.0 } else { 1.0 }, 1.18, 0.0, 0.0],
        };
        queue.write_buffer(&self.composite_ubuf, 0, bytemuck::bytes_of(&comp_u));

        run_fullscreen_pass(
            encoder,
            "hdr_composite",
            swapchain_view,
            &self.composite_pipe,
            &self.pyramid.composite_bg,
        );
    }
}

#[allow(clippy::too_many_arguments)]
fn build_pyramid(
    device: &wgpu::Device,
    sampler: &wgpu::Sampler,
    single_bgl: &wgpu::BindGroupLayout,
    dual_bgl: &wgpu::BindGroupLayout,
    composite_bgl: &wgpu::BindGroupLayout,
    prefilter_ubuf: &wgpu::Buffer,
    down_ubufs: &[wgpu::Buffer; BLOOM_LEVELS - 1],
    up_ubufs: &[wgpu::Buffer; BLOOM_LEVELS - 1],
    composite_ubuf: &wgpu::Buffer,
    width: u32,
    height: u32,
) -> PyramidResources {
    let scene = MipLevel::new(device, "hdr_scene", width, height);

    let mut mw = width.max(2);
    let mut mh = height.max(2);
    let mut down_dims = [(2u32, 2u32); BLOOM_LEVELS];
    for dim in &mut down_dims {
        mw = (mw / 2).max(2);
        mh = (mh / 2).max(2);
        *dim = (mw, mh);
    }

    let down: [MipLevel; BLOOM_LEVELS] = std::array::from_fn(|i| {
        let (w, h) = down_dims[i];
        MipLevel::new(device, &format!("bloom_down_{i}"), w, h)
    });
    let up: [MipLevel; BLOOM_LEVELS - 1] = std::array::from_fn(|i| {
        let (w, h) = down_dims[i];
        MipLevel::new(device, &format!("bloom_up_{i}"), w, h)
    });

    let prefilter_bg = device.create_bind_group(&wgpu::BindGroupDescriptor {
        label: Some("bloom_prefilter_bg"),
        layout: single_bgl,
        entries: &[
            wgpu::BindGroupEntry {
                binding: 3,
                resource: wgpu::BindingResource::Sampler(sampler),
            },
            wgpu::BindGroupEntry {
                binding: 5,
                resource: prefilter_ubuf.as_entire_binding(),
            },
            wgpu::BindGroupEntry {
                binding: 6,
                resource: wgpu::BindingResource::TextureView(&scene.view),
            },
        ],
    });

    let down_bgs: [wgpu::BindGroup; BLOOM_LEVELS - 1] = std::array::from_fn(|i| {
        device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: Some(&format!("bloom_down_bg_{i}")),
            layout: single_bgl,
            entries: &[
                wgpu::BindGroupEntry {
                    binding: 3,
                    resource: wgpu::BindingResource::Sampler(sampler),
                },
                wgpu::BindGroupEntry {
                    binding: 5,
                    resource: down_ubufs[i].as_entire_binding(),
                },
                wgpu::BindGroupEntry {
                    binding: 6,
                    resource: wgpu::BindingResource::TextureView(&down[i].view),
                },
            ],
        })
    });

    let up_bgs: [wgpu::BindGroup; BLOOM_LEVELS - 1] = std::array::from_fn(|i| {
        let src_view = if i == BLOOM_LEVELS - 2 {
            &down[BLOOM_LEVELS - 1].view
        } else {
            &up[i + 1].view
        };
        device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: Some(&format!("bloom_up_bg_{i}")),
            layout: dual_bgl,
            entries: &[
                wgpu::BindGroupEntry {
                    binding: 3,
                    resource: wgpu::BindingResource::Sampler(sampler),
                },
                wgpu::BindGroupEntry {
                    binding: 5,
                    resource: up_ubufs[i].as_entire_binding(),
                },
                wgpu::BindGroupEntry {
                    binding: 6,
                    resource: wgpu::BindingResource::TextureView(src_view),
                },
                wgpu::BindGroupEntry {
                    binding: 7,
                    resource: wgpu::BindingResource::TextureView(&down[i].view),
                },
            ],
        })
    });

    let composite_bg = device.create_bind_group(&wgpu::BindGroupDescriptor {
        label: Some("composite_bg"),
        layout: composite_bgl,
        entries: &[
            wgpu::BindGroupEntry {
                binding: 3,
                resource: wgpu::BindingResource::Sampler(sampler),
            },
            wgpu::BindGroupEntry {
                binding: 6,
                resource: wgpu::BindingResource::TextureView(&scene.view),
            },
            wgpu::BindGroupEntry {
                binding: 7,
                resource: wgpu::BindingResource::TextureView(&up[0].view),
            },
            wgpu::BindGroupEntry {
                binding: 8,
                resource: composite_ubuf.as_entire_binding(),
            },
        ],
    });

    PyramidResources {
        scene,
        down,
        up,
        prefilter_bg,
        down_bgs,
        up_bgs,
        composite_bg,
    }
}

fn make_fs_pipeline(
    device: &wgpu::Device,
    shader: &wgpu::ShaderModule,
    label: &str,
    fs_entry: &str,
    bgl: &wgpu::BindGroupLayout,
    target_format: wgpu::TextureFormat,
) -> wgpu::RenderPipeline {
    let layout = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
        label: Some(&format!("{label}_pl")),
        bind_group_layouts: &[Some(bgl)],
        ..Default::default()
    });

    device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
        label: Some(label),
        layout: Some(&layout),
        vertex: wgpu::VertexState {
            module: shader,
            entry_point: Some("vs_fullscreen"),
            compilation_options: wgpu::PipelineCompilationOptions::default(),
            buffers: &[],
        },
        primitive: wgpu::PrimitiveState::default(),
        depth_stencil: None,
        multisample: wgpu::MultisampleState::default(),
        fragment: Some(wgpu::FragmentState {
            module: shader,
            entry_point: Some(fs_entry),
            compilation_options: wgpu::PipelineCompilationOptions::default(),
            targets: &[Some(wgpu::ColorTargetState {
                format: target_format,
                blend: None,
                write_mask: wgpu::ColorWrites::ALL,
            })],
        }),
        multiview_mask: None,
        cache: None,
    })
}

fn run_fullscreen_pass(
    encoder: &mut wgpu::CommandEncoder,
    label: &str,
    target_view: &wgpu::TextureView,
    pipeline: &wgpu::RenderPipeline,
    bind_group: &wgpu::BindGroup,
) {
    let mut rpass = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
        label: Some(label),
        color_attachments: &[Some(wgpu::RenderPassColorAttachment {
            view: target_view,
            depth_slice: None,
            resolve_target: None,
            ops: wgpu::Operations {
                load: wgpu::LoadOp::DontCare(unsafe { wgpu::LoadOpDontCare::enabled() }),
                store: wgpu::StoreOp::Store,
            },
        })],
        ..Default::default()
    });
    rpass.set_pipeline(pipeline);
    rpass.set_bind_group(0, bind_group, &[]);
    rpass.draw(0..3, 0..1);
}
