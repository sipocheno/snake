use macroquad::prelude::*;

use crate::types::PostFxMode;

const BLOOM_LEVELS: usize = 5;

const VERTEX_SHADER: &str = r#"#version 100
precision highp float;

attribute vec3 position;
attribute vec2 texcoord;

varying vec2 uv;

uniform mat4 Model;
uniform mat4 Projection;

void main() {
    gl_Position = Projection * Model * vec4(position, 1.0);
    uv = texcoord;
}
"#;

const PREFILTER_FRAGMENT: &str = r#"#version 100
precision highp float;

varying vec2 uv;

uniform sampler2D Texture;
uniform vec2 u_texel_size;
uniform float u_threshold;
uniform float u_knee;

vec3 bright_pass(vec3 col) {
    float br = max(col.r, max(col.g, col.b));
    float soft = clamp(br - u_threshold + u_knee, 0.0, 2.0 * u_knee);
    soft = (soft * soft) / (4.0 * u_knee + 0.00001);
    float contrib = max(soft, br - u_threshold) / max(br, 0.00001);
    return col * max(contrib, 0.0);
}

float karis_weight(vec3 col) {
    float luma = dot(col, vec3(0.2126, 0.7152, 0.0722));
    return 1.0 / (1.0 + luma);
}

void main() {
    vec2 t = u_texel_size;

    vec3 c0 = bright_pass(texture2D(Texture, uv).rgb);
    vec3 c1 = bright_pass(texture2D(Texture, uv + vec2(-t.x, -t.y)).rgb);
    vec3 c2 = bright_pass(texture2D(Texture, uv + vec2( t.x, -t.y)).rgb);
    vec3 c3 = bright_pass(texture2D(Texture, uv + vec2(-t.x,  t.y)).rgb);
    vec3 c4 = bright_pass(texture2D(Texture, uv + vec2( t.x,  t.y)).rgb);

    float w0 = karis_weight(c0) * 4.0;
    float w1 = karis_weight(c1);
    float w2 = karis_weight(c2);
    float w3 = karis_weight(c3);
    float w4 = karis_weight(c4);

    vec3 sum = c0 * w0 + c1 * w1 + c2 * w2 + c3 * w3 + c4 * w4;
    float total_w = max(w0 + w1 + w2 + w3 + w4, 0.00001);

    gl_FragColor = vec4(sum / total_w, 1.0);
}
"#;

const DOWNSAMPLE_FRAGMENT: &str = r#"#version 100
precision highp float;

varying vec2 uv;

uniform sampler2D Texture;
uniform vec2 u_halfpixel;
uniform float u_offset;

void main() {
    vec2 hp = u_halfpixel * u_offset;

    vec3 sum = texture2D(Texture, uv).rgb * 4.0;
    sum += texture2D(Texture, uv - hp).rgb;
    sum += texture2D(Texture, uv + hp).rgb;
    sum += texture2D(Texture, uv + vec2(hp.x, -hp.y)).rgb;
    sum += texture2D(Texture, uv - vec2(hp.x, -hp.y)).rgb;

    gl_FragColor = vec4(sum / 8.0, 1.0);
}
"#;

const UPSAMPLE_FRAGMENT: &str = r#"#version 100
precision highp float;

varying vec2 uv;

uniform sampler2D Texture;
uniform sampler2D u_base_tex;
uniform vec2 u_halfpixel;
uniform float u_offset;
uniform float u_scatter;

void main() {
    vec2 hp = u_halfpixel * u_offset;

    vec3 sum = vec3(0.0);
    sum += texture2D(Texture, uv + vec2(-hp.x * 2.0,  0.0)).rgb;
    sum += texture2D(Texture, uv + vec2(-hp.x,        hp.y)).rgb * 2.0;
    sum += texture2D(Texture, uv + vec2( 0.0,         hp.y * 2.0)).rgb;
    sum += texture2D(Texture, uv + vec2( hp.x,        hp.y)).rgb * 2.0;
    sum += texture2D(Texture, uv + vec2( hp.x * 2.0,  0.0)).rgb;
    sum += texture2D(Texture, uv + vec2( hp.x,       -hp.y)).rgb * 2.0;
    sum += texture2D(Texture, uv + vec2( 0.0,        -hp.y * 2.0)).rgb;
    sum += texture2D(Texture, uv + vec2(-hp.x,       -hp.y)).rgb * 2.0;

    vec3 blurred = sum / 12.0;
    vec3 base = texture2D(u_base_tex, uv).rgb;
    vec3 combined = mix(base, blurred, u_scatter);

    gl_FragColor = vec4(combined, 1.0);
}
"#;

const COMPOSITE_FRAGMENT: &str = r#"#version 100
precision highp float;

varying vec2 uv;

uniform sampler2D Texture;
uniform sampler2D u_bloom_tex;
uniform float u_time;
uniform vec2 u_screen_size;
uniform float u_bloom_intensity;
uniform float u_crt;
uniform float u_aberration;
uniform float u_slowmo;

vec2 curve_uv(vec2 p) {
    vec2 c = p * 2.0 - 1.0;
    vec2 offset = abs(c.yx) / vec2(6.8, 6.8);
    c = c + c * offset * offset;
    return c * 0.5 + 0.5;
}

void main() {
    vec2 sample_uv = mix(uv, curve_uv(uv), u_crt);

    if (sample_uv.x < 0.0 || sample_uv.x > 1.0 || sample_uv.y < 0.0 || sample_uv.y > 1.0) {
        gl_FragColor = vec4(0.02, 0.03, 0.05, 1.0);
        return;
    }

    vec2 dir = sample_uv - vec2(0.5, 0.5);
    float ca = u_aberration + u_crt * 0.0014 + u_slowmo * 0.0012;

    vec3 base;
    base.r = texture2D(Texture, sample_uv + dir * ca).r;
    base.g = texture2D(Texture, sample_uv).g;
    base.b = texture2D(Texture, sample_uv - dir * ca).b;

    vec3 bloom = texture2D(u_bloom_tex, sample_uv).rgb;

    vec3 hdr = base + bloom * u_bloom_intensity;
    vec3 col = hdr / (vec3(1.0) + max(hdr - vec3(0.85), vec3(0.0)) * 0.55);

    if (u_slowmo > 0.001) {
        float luma = dot(col, vec3(0.2126, 0.7152, 0.0722));
        vec3 cool = mix(col, vec3(luma) * vec3(0.84, 1.04, 1.18), 0.34 * u_slowmo);
        col = cool;
    }

    if (u_crt > 0.001) {
        float scan = sin(sample_uv.y * u_screen_size.y * 2.1) * 0.5 + 0.5;
        float scan_mask = mix(1.0, 0.85 + 0.15 * scan, u_crt);
        float flicker = 1.0 + sin(u_time * 38.0) * 0.007 * u_crt;
        col *= scan_mask * flicker;
    }

    float dist = length(dir);
    float vig_strength = mix(0.24, 0.48, u_crt) + u_slowmo * 0.16;
    float vig = 1.0 - smoothstep(0.42, 1.05, dist) * vig_strength;
    col *= vig;

    gl_FragColor = vec4(col, 1.0);
}
"#;

struct MipTarget {
    rt: RenderTarget,
    w: u32,
    h: u32,
}

impl MipTarget {
    fn new(w: u32, h: u32) -> Self {
        let w = w.max(2);
        let h = h.max(2);
        let rt = render_target(w, h);
        rt.texture.set_filter(FilterMode::Linear);
        Self { rt, w, h }
    }
}

struct BloomShaders {
    prefilter: Material,
    downsample: Material,
    upsample: Material,
    composite: Material,
}

impl BloomShaders {
    fn compile() -> Option<Self> {
        let prefilter = load_material(
            ShaderSource::Glsl {
                vertex: VERTEX_SHADER,
                fragment: PREFILTER_FRAGMENT,
            },
            MaterialParams {
                uniforms: vec![
                    UniformDesc::new("u_texel_size", UniformType::Float2),
                    UniformDesc::new("u_threshold", UniformType::Float1),
                    UniformDesc::new("u_knee", UniformType::Float1),
                ],
                ..Default::default()
            },
        )
        .ok()?;

        let downsample = load_material(
            ShaderSource::Glsl {
                vertex: VERTEX_SHADER,
                fragment: DOWNSAMPLE_FRAGMENT,
            },
            MaterialParams {
                uniforms: vec![
                    UniformDesc::new("u_halfpixel", UniformType::Float2),
                    UniformDesc::new("u_offset", UniformType::Float1),
                ],
                ..Default::default()
            },
        )
        .ok()?;

        let upsample = load_material(
            ShaderSource::Glsl {
                vertex: VERTEX_SHADER,
                fragment: UPSAMPLE_FRAGMENT,
            },
            MaterialParams {
                uniforms: vec![
                    UniformDesc::new("u_halfpixel", UniformType::Float2),
                    UniformDesc::new("u_offset", UniformType::Float1),
                    UniformDesc::new("u_scatter", UniformType::Float1),
                ],
                textures: vec!["u_base_tex".to_owned()],
                ..Default::default()
            },
        )
        .ok()?;

        let composite = load_material(
            ShaderSource::Glsl {
                vertex: VERTEX_SHADER,
                fragment: COMPOSITE_FRAGMENT,
            },
            MaterialParams {
                uniforms: vec![
                    UniformDesc::new("u_time", UniformType::Float1),
                    UniformDesc::new("u_screen_size", UniformType::Float2),
                    UniformDesc::new("u_bloom_intensity", UniformType::Float1),
                    UniformDesc::new("u_crt", UniformType::Float1),
                    UniformDesc::new("u_aberration", UniformType::Float1),
                    UniformDesc::new("u_slowmo", UniformType::Float1),
                ],
                textures: vec!["u_bloom_tex".to_owned()],
                ..Default::default()
            },
        )
        .ok()?;

        Some(Self {
            prefilter,
            downsample,
            upsample,
            composite,
        })
    }
}

pub struct PostFx {
    scene: MipTarget,
    down_mips: Vec<MipTarget>,
    up_mips: Vec<MipTarget>,
    shaders: Option<BloomShaders>,
    last_mode_active: bool,
}

impl Default for PostFx {
    fn default() -> Self {
        Self::new()
    }
}

impl PostFx {
    pub fn new() -> Self {
        let (w, h) = physical_size();
        let (scene, down_mips, up_mips) = build_pyramid(w, h);
        let shaders = BloomShaders::compile();
        Self {
            scene,
            down_mips,
            up_mips,
            shaders,
            last_mode_active: false,
        }
    }

    fn ensure_targets(&mut self) {
        let (w, h) = physical_size();
        if w != self.scene.w || h != self.scene.h {
            let (scene, down_mips, up_mips) = build_pyramid(w, h);
            self.scene = scene;
            self.down_mips = down_mips;
            self.up_mips = up_mips;
        }
    }

    pub fn begin_scene(&mut self, mode: PostFxMode, bg: Color) {
        if mode == PostFxMode::Off || self.shaders.is_none() {
            self.last_mode_active = false;
            set_default_camera();
            clear_background(bg);
            return;
        }

        self.last_mode_active = true;
        self.ensure_targets();
        let sw = screen_width().max(1.0);
        let sh = screen_height().max(1.0);
        let mut cam = Camera2D::from_display_rect(Rect::new(0.0, 0.0, sw, sh));
        cam.zoom.y = -cam.zoom.y;
        cam.render_target = Some(self.scene.rt.clone());
        set_camera(&cam);
        clear_background(bg);
    }

    pub fn end_and_present(
        &self,
        mode: PostFxMode,
        time: f32,
        shake: f32,
        slowmo: f32,
        bloom_scale: f32,
    ) {
        let Some(shaders) = &self.shaders else {
            return;
        };
        if !self.last_mode_active || mode == PostFxMode::Off {
            return;
        }

        let (base_bloom, scatter, crt) = match mode {
            PostFxMode::Bloom => (1.05f32, 0.68f32, 0.0f32),
            PostFxMode::CrtBloom => (1.25f32, 0.72f32, 1.0f32),
            PostFxMode::Off => return,
        };
        let bloom_intensity = (base_bloom * bloom_scale.clamp(0.0, 1.6)).max(0.0);

        shaders.prefilter.set_uniform(
            "u_texel_size",
            vec2(1.0 / self.scene.w as f32, 1.0 / self.scene.h as f32),
        );
        shaders.prefilter.set_uniform("u_threshold", 0.48f32);
        shaders.prefilter.set_uniform("u_knee", 0.24f32);
        render_mip_pass(
            &self.down_mips[0],
            &self.scene.rt.texture,
            &shaders.prefilter,
        );

        for i in 0..BLOOM_LEVELS - 1 {
            let src = &self.down_mips[i];
            let dst = &self.down_mips[i + 1];
            shaders
                .downsample
                .set_uniform("u_halfpixel", vec2(1.0 / src.w as f32, 1.0 / src.h as f32));
            shaders.downsample.set_uniform("u_offset", 1.0f32);
            render_mip_pass(dst, &src.rt.texture, &shaders.downsample);
        }

        for i in (0..BLOOM_LEVELS - 1).rev() {
            let src = if i == BLOOM_LEVELS - 2 {
                &self.down_mips[BLOOM_LEVELS - 1]
            } else {
                &self.up_mips[i + 1]
            };
            let base = &self.down_mips[i];
            let dst = &self.up_mips[i];

            shaders
                .upsample
                .set_uniform("u_halfpixel", vec2(0.5 / src.w as f32, 0.5 / src.h as f32));
            shaders.upsample.set_uniform("u_offset", 1.15f32);
            shaders.upsample.set_uniform("u_scatter", scatter);
            shaders
                .upsample
                .set_texture("u_base_tex", base.rt.texture.clone());

            render_mip_pass(dst, &src.rt.texture, &shaders.upsample);
        }

        set_default_camera();
        clear_background(Color::from_rgba(6, 9, 14, 255));

        let sw = screen_width().max(1.0);
        let sh = screen_height().max(1.0);
        let aberration = (shake * 0.0014).clamp(0.0, 0.018);

        shaders.composite.set_uniform("u_time", time);
        shaders.composite.set_uniform("u_screen_size", vec2(sw, sh));
        shaders
            .composite
            .set_uniform("u_bloom_intensity", bloom_intensity);
        shaders.composite.set_uniform("u_crt", crt);
        shaders.composite.set_uniform("u_aberration", aberration);
        shaders.composite.set_uniform("u_slowmo", slowmo);
        shaders
            .composite
            .set_texture("u_bloom_tex", self.up_mips[0].rt.texture.clone());

        gl_use_material(&shaders.composite);
        draw_texture_ex(
            &self.scene.rt.texture,
            0.0,
            0.0,
            WHITE,
            DrawTextureParams {
                dest_size: Some(vec2(sw, sh)),
                ..Default::default()
            },
        );
        gl_use_default_material();
    }

    pub fn is_bloom_active(&self) -> bool {
        self.last_mode_active && self.shaders.is_some()
    }

    pub fn debug_mip_textures(&self) -> Vec<(&Texture2D, u32, u32)> {
        self.down_mips
            .iter()
            .map(|m| (&m.rt.texture, m.w, m.h))
            .collect()
    }
}

fn build_pyramid(w: u32, h: u32) -> (MipTarget, Vec<MipTarget>, Vec<MipTarget>) {
    let scene = MipTarget::new(w, h);
    let mut down_mips = Vec::with_capacity(BLOOM_LEVELS);
    let mut up_mips = Vec::with_capacity(BLOOM_LEVELS - 1);

    let mut mw = w;
    let mut mh = h;
    for level in 0..BLOOM_LEVELS {
        mw = (mw / 2).max(2);
        mh = (mh / 2).max(2);
        down_mips.push(MipTarget::new(mw, mh));
        if level < BLOOM_LEVELS - 1 {
            up_mips.push(MipTarget::new(mw, mh));
        }
    }

    (scene, down_mips, up_mips)
}

fn render_mip_pass(dst: &MipTarget, src_tex: &Texture2D, material: &Material) {
    let fw = dst.w as f32;
    let fh = dst.h as f32;

    let mut cam = Camera2D::from_display_rect(Rect::new(0.0, 0.0, fw, fh));
    cam.zoom.y = -cam.zoom.y;
    cam.render_target = Some(dst.rt.clone());
    set_camera(&cam);
    clear_background(BLACK);

    gl_use_material(material);
    draw_texture_ex(
        src_tex,
        0.0,
        0.0,
        WHITE,
        DrawTextureParams {
            dest_size: Some(vec2(fw, fh)),
            ..Default::default()
        },
    );
    gl_use_default_material();
}

fn physical_size() -> (u32, u32) {
    let dpi = screen_dpi_scale().max(1.0);
    let w = (screen_width() * dpi).round().max(2.0) as u32;
    let h = (screen_height() * dpi).round().max(2.0) as u32;
    (w, h)
}
