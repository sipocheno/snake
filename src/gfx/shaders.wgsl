// ============================================================================
// Neon Snake Next-Gen WGSL Shader Suite (wgpu 31 / Metal / Vulkan / DX12 / WebGPU)
// Единый модуль:
//   1. Процедурный тематический фон (5 тем, Beat Sync 120 BPM, combo_heat, Slow-Mo)
//   2. 2D SDF-освещение пола с мягкими тенями (soft penumbra, 8 источников, AO)
//   3. GPU Instanced Analytic SDF-рендерер (капсулы с 3D-бликом и Digestive Pulse,
//      скошенные стены, вихревые порталы A/B, буст-плитки, стекло UI, шрифт, FX)
//   4. 5-уровневый Dual Kawase HDR Bloom (Karis Prefilter / Downsample / Upsample)
//   5. Финальный HDR Composite (AgX / ACES Filmic, CRT, хроматическая аберрация, Slow-Mo)
//   6. Debug Texture Blit (визуализация 80×80 SDF и миниатюр Bloom)
// ============================================================================

const PI: f32 = 3.14159265359;
const TAU: f32 = 6.28318530718;

const SHAPE_CIRCLE: u32 = 0u;
const SHAPE_CAPSULE: u32 = 1u;
const SHAPE_ROUND_RECT: u32 = 2u;
const SHAPE_PORTAL: u32 = 3u;
const SHAPE_BOOST_TILE: u32 = 4u;
const SHAPE_ARC: u32 = 5u;
const SHAPE_STAR: u32 = 6u;
const SHAPE_SHOCKWAVE: u32 = 7u;

// ----------------------------------------------------------------------------
// Уникальные привязки в @group(0) (без пересечений между пайплайнами)
// ----------------------------------------------------------------------------

struct BackdropUniform {
    // xy = origin (px), zw = size (px)
    rect: vec4<f32>,
    // xy = screen_size (px), z = time, w = theme_id (0..4)
    screen_time_theme: vec4<f32>,
    // x = combo_heat, y = beat_pulse, z = slowmo, w = reserved
    fx: vec4<f32>,
    bg_col: vec4<f32>,
    accent1: vec4<f32>,
    accent2: vec4<f32>,
};

struct LightingUniform {
    // xy = board origin (px), zw = board size (px)
    board_rect: vec4<f32>,
    // xy = screen_size (px), z = has_obstacles (0/1), w = lighting_enabled (0/1)
    screen_flags: vec4<f32>,
    // rgb = tile_a (linear), w = beat_pulse
    tile_a: vec4<f32>,
    // rgb = tile_b (linear), w = time
    tile_b: vec4<f32>,
    // rgb = ambient (linear), w = active_lights (0..8)
    ambient: vec4<f32>,
    // xy = grid pos (0..20), z = radius (cells), w = intensity
    light_geom: array<vec4<f32>, 8>,
    // rgb = linear HDR color, w = unused
    light_col: array<vec4<f32>, 8>,
};

struct ShapeUniform {
    // xy = screen_size (px), z = time, w = beat_pulse
    screen_time_beat: vec4<f32>,
    // x = slowmo, y = combo_heat, z = dpi_scale, w = unused
    fx: vec4<f32>,
};

struct BloomUniform {
    // prefilter: xy = texel_size, z = threshold, w = knee
    // downsample: xy = halfpixel, z = offset, w = 0
    // upsample: xy = halfpixel, z = offset, w = scatter
    params: vec4<f32>,
};

struct CompositeUniform {
    // xy = screen_size (px), z = time, w = bloom_intensity
    screen_time_bloom: vec4<f32>,
    // x = crt (0..1), y = aberration, z = slowmo (0..1), w = tonemap (0 = AgX, 1 = ACES)
    fx: vec4<f32>,
    // x = apply_srgb_encode (1 if swapchain is non-sRGB), y = exposure, zw = reserved
    output_cfg: vec4<f32>,
};

struct BlitUniform {
    // xy = rect origin (px), zw = rect size (px)
    rect: vec4<f32>,
    // xy = screen_size (px), z = mode (0 = color/bloom, 1 = SDF signed dist), w = apply_srgb_encode
    screen_mode: vec4<f32>,
};

@group(0) @binding(0) var<uniform> u_backdrop: BackdropUniform;
@group(0) @binding(1) var<uniform> u_light: LightingUniform;
@group(0) @binding(2) var t_sdf: texture_2d<f32>;
@group(0) @binding(3) var s_linear: sampler;
@group(0) @binding(4) var<uniform> u_shape: ShapeUniform;
@group(0) @binding(5) var<uniform> u_bloom: BloomUniform;
@group(0) @binding(6) var t_src: texture_2d<f32>;
@group(0) @binding(7) var t_base: texture_2d<f32>;
@group(0) @binding(8) var<uniform> u_comp: CompositeUniform;
@group(0) @binding(9) var<uniform> u_blit: BlitUniform;

// ----------------------------------------------------------------------------
// Вспомогательные функции
// ----------------------------------------------------------------------------

fn px_to_ndc(px: vec2<f32>, screen: vec2<f32>) -> vec2<f32> {
    let uv = px / max(screen, vec2<f32>(1.0, 1.0));
    return vec2<f32>(uv.x * 2.0 - 1.0, 1.0 - uv.y * 2.0);
}

fn quad_corner(vid: u32) -> vec2<f32> {
    var corners = array<vec2<f32>, 6>(
        vec2<f32>(0.0, 0.0),
        vec2<f32>(1.0, 0.0),
        vec2<f32>(0.0, 1.0),
        vec2<f32>(0.0, 1.0),
        vec2<f32>(1.0, 0.0),
        vec2<f32>(1.0, 1.0),
    );
    return corners[vid % 6u];
}

fn hash21(p_in: vec2<f32>) -> f32 {
    var p = fract(p_in * vec2<f32>(123.34, 456.21));
    p = p + dot(p, p + 45.32);
    return fract(p.x * p.y);
}

fn linear_to_srgb(c: vec3<f32>) -> vec3<f32> {
    let clamped = max(c, vec3<f32>(0.0));
    let lo = clamped * 12.92;
    let hi = 1.055 * pow(clamped, vec3<f32>(1.0 / 2.4)) - 0.055;
    return select(hi, lo, clamped <= vec3<f32>(0.0031308));
}

// ============================================================================
// 1. ПОЛНОЭКРАННЫЙ / ПРЯМОУГОЛЬНЫЙ ПРОЦЕДУРНЫЙ ФОН (5 ТЕМ)
// ============================================================================

struct BackdropOut {
    @builtin(position) clip_pos: vec4<f32>,
    @location(0) screen_uv: vec2<f32>,
};

@vertex
fn vs_backdrop(@builtin(vertex_index) vid: u32) -> BackdropOut {
    let t = quad_corner(vid);
    let px = u_backdrop.rect.xy + t * u_backdrop.rect.zw;
    let screen = max(u_backdrop.screen_time_theme.xy, vec2<f32>(1.0, 1.0));
    var out: BackdropOut;
    out.clip_pos = vec4<f32>(px_to_ndc(px, screen), 0.0, 1.0);
    out.screen_uv = px / screen;
    return out;
}

@fragment
fn fs_backdrop(in: BackdropOut) -> @location(0) vec4<f32> {
    let suv = in.screen_uv;
    let c = suv * 2.0 - 1.0;
    let time = u_backdrop.screen_time_theme.z;
    let theme = u_backdrop.screen_time_theme.w;
    let heat = u_backdrop.fx.x;
    let beat = u_backdrop.fx.y;
    let slowmo = u_backdrop.fx.z;

    let bg = u_backdrop.bg_col.rgb;
    let acc1 = u_backdrop.accent1.rgb;
    let acc2 = u_backdrop.accent2.rgb;

    let pulse = 0.09 + heat * 0.22 + beat * 0.18;
    var col = bg;

    if (theme < 0.5) {
        // CyberNeon: кибер-горизонт, перспективная HDR-сетка и бегущие энергоимпульсы
        let horizon = 0.50;
        let dy = abs(suv.y - horizon) + 0.052;
        let speed = 0.85 + heat * 0.95 - slowmo * 0.45;
        let gp = vec2<f32>((suv.x - 0.5) / dy * 1.65, 1.15 / dy + time * speed);
        let g = abs(fract(gp - 0.5) - 0.5);
        let line = smoothstep(0.075, 0.0, min(g.x, g.y));
        let glow = exp(-abs(suv.y - horizon) * 6.0);
        let scan_wave = 0.65 + 0.35 * sin(gp.y * 0.85 - time * 2.4);
        col += mix(acc1, acc2, suv.x) * line * scan_wave * (0.14 + pulse * 0.55) * smoothstep(0.02, 0.28, dy);
        col += acc2 * glow * (0.14 + beat * 0.16 + heat * 0.12);
    } else if (theme < 1.5) {
        // Synthwave: ретро-солнце с горизонтальными срезами и неоновые волны
        let wave = sin(suv.x * 12.0 + time * 1.35) * 0.024 + sin(suv.x * 26.0 - time * 2.1) * 0.011;
        let band = smoothstep(0.017, 0.0, abs(fract((suv.y + wave) * 9.0 - time * 0.18) - 0.5));
        let sun_d = length(vec2<f32>((suv.x - 0.5) * 1.18, suv.y - 0.28));
        let slice = smoothstep(-0.15, 0.45, sin(suv.y * 88.0 - time * 1.2));
        let sun = smoothstep(0.35, 0.11, sun_d) * mix(1.0, slice, smoothstep(0.18, 0.44, suv.y));
        col += acc1 * band * (0.11 + pulse * 0.44);
        col += mix(acc2, acc1, clamp((suv.y - 0.08) * 2.5, 0.0, 1.0)) * sun * (0.28 + beat * 0.22);
    } else if (theme < 2.5) {
        // Matrix: многослойный цифровой дождь с яркими HDR-головками
        let cols = 42.0;
        let col_id = floor(suv.x * cols);
        let speed = (0.35 + hash21(vec2<f32>(col_id, 1.0)) * 0.85 + heat * 0.35) * (1.0 - slowmo * 0.5);
        let drop = fract(suv.y * 1.55 - time * speed + hash21(vec2<f32>(col_id, 7.3)));
        let cell_y = floor((suv.y * 30.0) - time * speed * 15.0);
        let glyph = step(0.42, hash21(vec2<f32>(col_id, cell_y)));
        let trail = pow(max(1.0 - drop, 0.0), 4.2) * glyph;
        let head = smoothstep(0.055, 0.0, drop);
        let x_mask = smoothstep(0.48, 0.10, abs(fract(suv.x * cols) - 0.5));
        col += acc1 * trail * x_mask * (0.26 + pulse * 0.72);
        col += acc2 * head * x_mask * (0.42 + beat * 0.30);
    } else if (theme < 3.5) {
        // Gruvbox: тёплые топографические изолинии и радиальное свечение
        let v = sin(c.x * 5.0 + time * 0.52) * cos(c.y * 5.0 - time * 0.40);
        let contour = smoothstep(0.075, 0.0, abs(fract(v * 3.5 + heat * 0.8) - 0.5));
        let rad = exp(-dot(c, c) * 0.85);
        col += mix(acc1, acc2, 0.5 + 0.5 * v) * contour * (0.12 + pulse * 0.38);
        col += acc1 * rad * (0.08 + beat * 0.09);
    } else {
        // GameBoy: матричная ЖК-сетка с диагональной волной
        let px = fract(suv * vec2<f32>(74.0, 74.0));
        let dot_m = smoothstep(0.14, 0.0, min(px.x, px.y));
        let sweep = 0.5 + 0.5 * sin((suv.x + suv.y) * 14.0 - time * 2.0);
        col += acc1 * dot_m * (0.08 + sweep * 0.09 + beat * 0.08);
    }

    // Холодный сдвиг фона при активном Slow-Mo
    if (slowmo > 0.001) {
        let ice = vec3<f32>(0.05, 0.14, 0.24);
        col = mix(col, col * vec3<f32>(0.78, 0.98, 1.25) + ice * 0.22, slowmo * 0.55);
    }

    let vig = 1.0 - smoothstep(0.55, 1.40, length(c)) * 0.38;
    return vec4<f32>(col * vig, 1.0);
}

// ============================================================================
// 2. 2D SDF-ОСВЕЩЕНИЕ ПОЛА С МЯГКИМИ ТЕНЯМИ (SOFT PENUMBRA + AO)
// ============================================================================

struct LightVertOut {
    @builtin(position) clip_pos: vec4<f32>,
    @location(0) uv: vec2<f32>,
};

@vertex
fn vs_lighting(@builtin(vertex_index) vid: u32) -> LightVertOut {
    let t = quad_corner(vid);
    let px = u_light.board_rect.xy + t * u_light.board_rect.zw;
    let screen = max(u_light.screen_flags.xy, vec2<f32>(1.0, 1.0));
    var out: LightVertOut;
    out.clip_pos = vec4<f32>(px_to_ndc(px, screen), 0.0, 1.0);
    out.uv = t;
    return out;
}

fn sample_board_sdf(gp: vec2<f32>) -> f32 {
    // 80×80 R16Float: точный clamp по половине текселя (0.5 / 80.0 = 0.00625)
    let suv = clamp(gp / vec2<f32>(20.0, 20.0), vec2<f32>(0.00625), vec2<f32>(0.99375));
    return textureSampleLevel(t_sdf, s_linear, suv, 0.0).r;
}

fn cast_soft_shadow(ro: vec2<f32>, light_pos: vec2<f32>) -> f32 {
    let to_light = light_pos - ro;
    let max_dist = length(to_light);
    if (max_dist < 0.08) {
        return 1.0;
    }
    let rd = to_light / max_dist;
    var t = 0.14;
    var shadow = 1.0;

    for (var i = 0; i < 28; i = i + 1) {
        if (t >= max_dist - 0.14) {
            break;
        }
        let d = sample_board_sdf(ro + rd * t);
        if (d < 0.014) {
            return 0.06;
        }
        // Мягкая полутень (soft penumbra) пропорционально отношению расстояния к лучу
        shadow = min(shadow, clamp(6.0 * d / t, 0.06, 1.0));
        t += max(d * 0.85, 0.085);
    }
    return shadow;
}

@fragment
fn fs_lighting(in: LightVertOut) -> @location(0) vec4<f32> {
    let gp = in.uv * vec2<f32>(20.0, 20.0);
    let cell = floor(gp);
    let chk = (cell.x + cell.y) - 2.0 * floor((cell.x + cell.y) * 0.5);
    let albedo = mix(u_light.tile_a.rgb, u_light.tile_b.rgb, chk);

    let enabled = u_light.screen_flags.w > 0.5;
    if (!enabled) {
        return vec4<f32>(albedo, 1.0);
    }

    let has_obs = u_light.screen_flags.z > 0.5;
    let d_here = sample_board_sdf(gp);
    if (has_obs && d_here <= 0.0) {
        return vec4<f32>(albedo * 0.38, 1.0);
    }

    var ao = 1.0;
    if (has_obs) {
        ao = smoothstep(0.0, 0.82, d_here) * 0.44 + 0.56;
    }

    var light_accum = u_light.ambient.rgb * ao;
    let light_count = min(u32(u_light.ambient.w + 0.5), 8u);

    for (var i = 0u; i < 8u; i = i + 1u) {
        if (i >= light_count) {
            break;
        }
        let geom = u_light.light_geom[i];
        let intensity = geom.w;
        if (intensity <= 0.001) {
            continue;
        }
        let radius = max(geom.z, 0.001);
        let dist = length(geom.xy - gp);
        if (dist >= radius) {
            continue;
        }
        let norm = 1.0 - dist / radius;
        let atten = norm * norm;
        var shadow = 1.0;
        if (has_obs) {
            shadow = cast_soft_shadow(gp, geom.xy);
        }
        light_accum += u_light.light_col[i].rgb * (atten * intensity * shadow);
    }

    // Нежный суб-плиточный микрорельеф для глубины поля
    let sub = abs(fract(gp) - 0.5);
    let bevel = smoothstep(0.50, 0.42, max(sub.x, sub.y));
    let lit = albedo * (vec3<f32>(0.68) + light_accum * 1.15) * (0.94 + 0.06 * bevel)
        + light_accum * 0.22;

    return vec4<f32>(lit, 1.0);
}

// ============================================================================
// 3. GPU INSTANCED ANALYTIC SDF-РЕНДЕРЕР
// ============================================================================

struct ShapeInstanceIn {
    @location(0) p0: vec2<f32>,
    @location(1) p1: vec2<f32>,
    @location(2) params: vec4<f32>,
    @location(3) color: vec4<f32>,
    @location(4) color2: vec4<f32>,
    @location(5) kind_pad: vec4<u32>,
};

struct ShapeVertOut {
    @builtin(position) clip_pos: vec4<f32>,
    @location(0) frag_px: vec2<f32>,
    @location(1) @interpolate(flat) p0: vec2<f32>,
    @location(2) @interpolate(flat) p1: vec2<f32>,
    @location(3) @interpolate(flat) params: vec4<f32>,
    @location(4) @interpolate(flat) color: vec4<f32>,
    @location(5) @interpolate(flat) color2: vec4<f32>,
    @location(6) @interpolate(flat) kind: u32,
};

@vertex
fn vs_shape(
    @builtin(vertex_index) vid: u32,
    inst: ShapeInstanceIn,
) -> ShapeVertOut {
    let kind = inst.kind_pad.x;
    var bmin = inst.p0;
    var bmax = inst.p0;

    if (kind == SHAPE_CIRCLE) {
        let r = inst.p1.x + inst.p1.y * 0.5 + inst.params.x + 3.0;
        bmin = inst.p0 - vec2<f32>(r);
        bmax = inst.p0 + vec2<f32>(r);
    } else if (kind == SHAPE_CAPSULE) {
        let r = max(inst.params.x, inst.params.y) + inst.params.w + 3.0;
        bmin = min(inst.p0, inst.p1) - vec2<f32>(r);
        bmax = max(inst.p0, inst.p1) + vec2<f32>(r);
    } else if (kind == SHAPE_ROUND_RECT) {
        let pad = abs(inst.params.y) + 5.0;
        bmin = inst.p0 - inst.p1 - vec2<f32>(pad);
        bmax = inst.p0 + inst.p1 + vec2<f32>(pad);
    } else if (kind == SHAPE_PORTAL) {
        let r = inst.p1.x * 1.90 + 4.0;
        bmin = inst.p0 - vec2<f32>(r);
        bmax = inst.p0 + vec2<f32>(r);
    } else if (kind == SHAPE_BOOST_TILE) {
        let pad = 4.0;
        bmin = inst.p0 - inst.p1 - vec2<f32>(pad);
        bmax = inst.p0 + inst.p1 + vec2<f32>(pad);
    } else if (kind == SHAPE_ARC) {
        let r = inst.p1.x + inst.p1.y * 0.5 + inst.params.z + 4.0;
        bmin = inst.p0 - vec2<f32>(r);
        bmax = inst.p0 + vec2<f32>(r);
    } else if (kind == SHAPE_STAR) {
        let r = inst.p1.x * 1.45 + 4.0;
        bmin = inst.p0 - vec2<f32>(r);
        bmax = inst.p0 + vec2<f32>(r);
    } else {
        // SHAPE_SHOCKWAVE
        let r = inst.p1.x + inst.p1.y * 2.8 + 4.0;
        bmin = inst.p0 - vec2<f32>(r);
        bmax = inst.p0 + vec2<f32>(r);
    }

    let t = quad_corner(vid);
    let px = mix(bmin, bmax, t);
    let screen = max(u_shape.screen_time_beat.xy, vec2<f32>(1.0, 1.0));

    var out: ShapeVertOut;
    out.clip_pos = vec4<f32>(px_to_ndc(px, screen), 0.0, 1.0);
    out.frag_px = px;
    out.p0 = inst.p0;
    out.p1 = inst.p1;
    out.params = inst.params;
    out.color = inst.color;
    out.color2 = inst.color2;
    out.kind = kind;
    return out;
}

fn sd_round_box(p: vec2<f32>, b: vec2<f32>, r_in: f32) -> f32 {
    let r = min(r_in, min(b.x, b.y));
    let q = abs(p) - b + vec2<f32>(r);
    return min(max(q.x, q.y), 0.0) + length(max(q, vec2<f32>(0.0))) - r;
}

fn sd_segment(p: vec2<f32>, a: vec2<f32>, b: vec2<f32>) -> f32 {
    let pa = p - a;
    let ba = b - a;
    let h = clamp(dot(pa, ba) / max(dot(ba, ba), 1e-6), 0.0, 1.0);
    return length(pa - ba * h);
}

// Точный аналитический SDF сужающейся капсулы (Inigo Quilez), возвращает (sd, t_along_segment).
fn sd_uneven_capsule(p: vec2<f32>, pa: vec2<f32>, pb: vec2<f32>, ra: f32, rb: f32) -> vec2<f32> {
    let ba = pb - pa;
    let l2 = dot(ba, ba);
    if (l2 < 1e-4) {
        return vec2<f32>(length(p - pa) - max(ra, rb), 0.5);
    }
    let h = sqrt(l2);
    let dir = ba / h;
    let diff = ra - rb;
    if (abs(diff) >= h - 1e-3) {
        let da = length(p - pa) - ra;
        let db = length(p - pb) - rb;
        if (da < db) {
            return vec2<f32>(da, 0.0);
        }
        return vec2<f32>(db, 1.0);
    }

    let lp = p - pa;
    let py = dot(lp, dir);
    let px = abs(lp.x * dir.y - lp.y * dir.x);
    let t_proj = clamp(py / h, 0.0, 1.0);

    let b = diff / h;
    let a = sqrt(max(1.0 - b * b, 1e-6));
    let k = px * (-b) + py * a;
    var d: f32;
    if (k < 0.0) {
        d = length(vec2<f32>(px, py)) - ra;
    } else if (k > a * h) {
        d = length(vec2<f32>(px, py - h)) - rb;
    } else {
        d = px * a + py * b - ra;
    }
    return vec2<f32>(d, t_proj);
}

fn sd_star_4(p_in: vec2<f32>, r_outer: f32, inner_ratio: f32, rot: f32) -> f32 {
    let c = cos(rot);
    let s = sin(rot);
    let p = abs(vec2<f32>(p_in.x * c - p_in.y * s, p_in.x * s + p_in.y * c));
    // Симметрия по диагонали y = x для 4-конечной звезды
    let q = select(vec2<f32>(p.y, p.x), p, p.x >= p.y);
    let tip = vec2<f32>(r_outer, 0.0);
    let valley = vec2<f32>(r_outer * inner_ratio, r_outer * inner_ratio);
    let e = valley - tip;
    let w = q - tip;
    let proj = clamp(dot(w, e) / max(dot(e, e), 1e-5), 0.0, 1.0);
    let d_edge = length(w - e * proj);
    let cross_sign = w.x * e.y - w.y * e.x;
    return select(-d_edge, d_edge, cross_sign < 0.0);
}

@fragment
fn fs_shape(in: ShapeVertOut) -> @location(0) vec4<f32> {
    // Вычисляем fwidth строго в uniform control flow до любых ветвлений по in.kind!
    let aa = max(fwidth(in.frag_px.x), 0.5) * 1.15;
    let time = u_shape.screen_time_beat.z;
    let beat = u_shape.screen_time_beat.w;
    let p = in.frag_px;

    var out_col = vec4<f32>(0.0);

    if (in.kind == SHAPE_CIRCLE) {
        let dist = length(p - in.p0);
        let r = in.p1.x;
        let border = in.p1.y;
        let softness = in.params.x;
        let spec_amt = in.params.y;

        if (softness > 0.05) {
            // Мягкий радиальный ореол (glow orb)
            let norm = clamp(1.0 - dist / max(r + softness, 1.0), 0.0, 1.0);
            let a = norm * norm * in.color.a;
            out_col = vec4<f32>(in.color.rgb, a);
        } else if (border > 0.05) {
            let d = abs(dist - r) - border * 0.5;
            let cov = 1.0 - smoothstep(-aa, aa, d);
            out_col = vec4<f32>(in.color.rgb, in.color.a * cov);
        } else {
            let d = dist - r;
            let cov = 1.0 - smoothstep(-aa, aa, d);
            var rgb = in.color.rgb;
            if (spec_amt > 0.01) {
                let npos = (p - in.p0) / max(r, 1.0);
                let rim = smoothstep(0.35, 1.0, length(npos)) * 0.22;
                let spec = exp(-dot(npos + vec2<f32>(0.28, 0.30), npos + vec2<f32>(0.28, 0.30)) * 7.5);
                rgb = rgb * (1.0 - rim * 0.35) + vec3<f32>(1.35) * spec * spec_amt;
            }
            out_col = vec4<f32>(rgb, in.color.a * cov);
        }
    } else if (in.kind == SHAPE_CAPSULE) {
        let ra = in.params.x;
        let rb = in.params.y;
        let gloss = in.params.z;
        let glow_pad = in.params.w;

        let res = sd_uneven_capsule(p, in.p0, in.p1, ra, rb);
        let d = res.x;
        let t = res.y;
        let r_here = max(mix(ra, rb, t), 1.0);
        let base_rgb = mix(in.color.rgb, in.color2.rgb, t);

        if (glow_pad > 0.1) {
            // Мягкая HDR-аура вокруг капсулы/лазера
            let falloff = clamp(1.0 - max(d, 0.0) / glow_pad, 0.0, 1.0);
            let a = falloff * falloff * in.color.a;
            out_col = vec4<f32>(base_rgb, a);
        } else {
            let cov = 1.0 - smoothstep(-aa, aa, d);
            var rgb = base_rgb;
            if (gloss > 0.01) {
                // Объёмный цилиндрический блик + светящееся ядро Digestive Pulse
                let core = clamp(-d / r_here, 0.0, 1.0);
                let tube = sqrt(clamp(core * (2.0 - core), 0.0, 1.0));
                let shifted = sd_uneven_capsule(
                    p + vec2<f32>(r_here * 0.22, r_here * 0.26),
                    in.p0,
                    in.p1,
                    ra * 0.55,
                    rb * 0.55,
                ).x;
                let spec = (1.0 - smoothstep(-aa * 2.0, r_here * 0.32, shifted)) * 0.55;
                let pulse_boost = max(gloss - 0.5, 0.0) * 1.4;
                rgb = rgb * (0.72 + 0.42 * tube)
                    + vec3<f32>(1.15, 1.18, 1.25) * (spec * min(gloss, 1.0) + core * core * pulse_boost);
            }
            out_col = vec4<f32>(rgb, in.color.a * cov);
        }
    } else if (in.kind == SHAPE_ROUND_RECT) {
        let lp = p - in.p0;
        let half_ext = in.p1;
        let radius = in.params.x;
        let border = in.params.y;
        let style = in.params.z;
        let extra = in.params.w;

        let d = sd_round_box(lp, half_ext, radius);

        if (style > 1.5) {
            // Скошенный блок препятствия с неоновой окантовкой и внутренним X-узором
            let fill_cov = 1.0 - smoothstep(-aa, aa, d);
            let rim_w = max(abs(border), 1.8);
            let rim_cov = 1.0 - smoothstep(-aa, aa, abs(d + rim_w * 0.5) - rim_w * 0.5);

            // Внутренние скошенные грани (bevel) и тонкий крест
            let uv_n = lp / max(half_ext, vec2<f32>(1.0));
            let top_light = clamp((-uv_n.x * 0.45 - uv_n.y * 0.65) * 0.5 + 0.5, 0.0, 1.0);
            let inner_d = sd_round_box(lp, max(half_ext - vec2<f32>(rim_w + 1.5), vec2<f32>(1.0)), max(radius - 1.5, 0.0));
            let inner_mask = 1.0 - smoothstep(-aa, aa, inner_d);
            let diag_a = abs(uv_n.x - uv_n.y) * min(half_ext.x, half_ext.y) * 0.7071;
            let diag_b = abs(uv_n.x + uv_n.y) * min(half_ext.x, half_ext.y) * 0.7071;
            let hatch = (1.0 - smoothstep(0.4, 1.35 + aa, min(diag_a, diag_b))) * inner_mask;

            var rgb = in.color.rgb * (0.82 + 0.36 * top_light);
            rgb = mix(rgb, in.color2.rgb * 0.55, hatch * 0.45);
            rgb = mix(rgb, in.color2.rgb * (1.05 + extra * 0.35), rim_cov);
            out_col = vec4<f32>(rgb, in.color.a * fill_cov);
        } else if (style > 0.5) {
            // Стеклянная панель UI (glassmorphism + верхний блик + неоновая рамка)
            let fill_cov = 1.0 - smoothstep(-aa, aa, d);
            let rim_w = max(abs(border), 1.2);
            let rim_cov = 1.0 - smoothstep(-aa, aa, abs(d + rim_w * 0.5) - rim_w * 0.5);
            let ny = clamp((lp.y / max(half_ext.y, 1.0)) * 0.5 + 0.5, 0.0, 1.0);
            let top_sheen = pow(max(1.0 - ny, 0.0), 3.0) * (0.12 + extra * 0.14);
            let diag_glint = smoothstep(0.18, 0.0, abs((lp.x / max(half_ext.x, 1.0)) * 0.45 + ny - 0.32)) * 0.06;

            let body_rgb = in.color.rgb + in.color2.rgb * (top_sheen + diag_glint);
            let body_a = in.color.a * fill_cov;
            let rim_a = in.color2.a * rim_cov;
            let final_a = clamp(max(body_a, rim_a), 0.0, 1.0);
            let final_rgb = mix(body_rgb, in.color2.rgb, rim_cov * clamp(in.color2.a, 0.0, 1.0));
            out_col = vec4<f32>(final_rgb, final_a);
        } else if (border > 0.05) {
            let d_ring = abs(d) - border * 0.5;
            let cov = 1.0 - smoothstep(-aa, aa, d_ring);
            out_col = vec4<f32>(in.color.rgb, in.color.a * cov);
        } else {
            let cov = 1.0 - smoothstep(-aa, aa, d);
            out_col = vec4<f32>(in.color.rgb, in.color.a * cov);
        }
    } else if (in.kind == SHAPE_PORTAL) {
        // Парный вихревой портал с различимой формой (0 = круг A, 1 = ромб B)
        let lp = p - in.p0;
        let r = max(in.p1.x, 2.0);
        let spin = in.p1.y;
        let shape_id = in.params.z;

        let radial_circ = length(lp) / r;
        let radial_diam = (abs(lp.x) + abs(lp.y)) / (r * 1.24);
        let rn = select(radial_circ, radial_diam, shape_id > 0.5);

        let ang = atan2(lp.y, lp.x);
        let swirl = sin(ang * 3.0 - time * spin + rn * 9.0) * 0.5 + 0.5;
        let swirl2 = sin(ang * 2.0 + time * spin * 0.7 - rn * 7.0) * 0.5 + 0.5;

        let halo = exp(-max(rn - 0.82, 0.0) * 3.2) * (0.42 + 0.14 * beat);
        let ring = smoothstep(0.22, 0.0, abs(rn - 0.92));
        let core_dark = smoothstep(0.76, 0.34, rn);
        let vortex = smoothstep(0.95, 0.30, rn) * smoothstep(0.14, 0.48, rn) * (0.55 * swirl + 0.45 * swirl2);

        let col_ring = in.color.rgb * (ring * 1.55 + halo * 0.75) + in.color2.rgb * vortex * 1.35;
        let col_core = vec3<f32>(0.015, 0.022, 0.045) * core_dark;
        let rgb = mix(col_ring, col_core + in.color2.rgb * vortex * 0.85, core_dark * 0.80);
        let alpha = clamp(max(max(ring, core_dark * 0.95), halo * 0.85), 0.0, 1.0) * in.color.a;
        out_col = vec4<f32>(rgb, alpha);
    } else if (in.kind == SHAPE_BOOST_TILE) {
        // Односторонняя буст-плитка с бегущими неоновыми шевронами
        let lp = p - in.p0;
        let half_ext = in.p1;
        let dir = normalize(vec2<f32>(in.params.x, in.params.y) + vec2<f32>(1e-5, 0.0));
        let perp = vec2<f32>(-dir.y, dir.x);
        let radius = in.params.z;

        let d_box = sd_round_box(lp, half_ext, radius);
        let fill_cov = 1.0 - smoothstep(-aa, aa, d_box);
        let rim_cov = 1.0 - smoothstep(-aa, aa, abs(d_box + 1.0) - 1.0);

        let u = dot(lp, dir) / max(half_ext.x, 1.0);
        let v = abs(dot(lp, perp)) / max(half_ext.y, 1.0);
        // Бегущая волна шевронов по направлению dir
        let chevron_coord = fract((u - v * 0.82) * 1.15 - time * 2.4);
        let chevron = smoothstep(0.18, 0.0, abs(chevron_coord - 0.5))
            * smoothstep(0.88, 0.55, v)
            * smoothstep(0.92, 0.60, abs(u));

        let rgb = in.color.rgb * (0.22 + rim_cov * 0.95)
            + in.color2.rgb * chevron * (1.55 + 0.25 * beat);
        let a = fill_cov * clamp(0.24 + rim_cov * 0.65 + chevron * 0.88, 0.0, 1.0) * in.color.a;
        out_col = vec4<f32>(rgb, a);
    } else if (in.kind == SHAPE_ARC) {
        let lp = p - in.p0;
        let r = in.p1.x;
        let thick = in.p1.y;
        let start_a = in.params.x;
        let sweep = clamp(in.params.y, 0.0, TAU);
        let dist = length(lp);
        let d_ring = abs(dist - r) - thick * 0.5;
        let ring_cov = 1.0 - smoothstep(-aa, aa, d_ring);

        var rel = atan2(lp.y, lp.x) - start_a;
        rel = rel - TAU * floor(rel / TAU);
        let ang_cov = select(
            select(0.0, 1.0, rel <= sweep),
            1.0,
            sweep >= TAU - 0.001,
        );
        // Скруглённые концы дуги для аккуратного таймера
        let p_start = vec2<f32>(cos(start_a), sin(start_a)) * r;
        let p_end = vec2<f32>(cos(start_a + sweep), sin(start_a + sweep)) * r;
        let cap_d = min(length(lp - p_start), length(lp - p_end)) - thick * 0.5;
        let cap_cov = select(0.0, 1.0 - smoothstep(-aa, aa, cap_d), sweep > 0.02 && sweep < TAU - 0.02);
        let cov = max(ring_cov * ang_cov, cap_cov);
        out_col = vec4<f32>(in.color.rgb, in.color.a * cov);
    } else if (in.kind == SHAPE_STAR) {
        let lp = p - in.p0;
        let r_out = in.p1.x;
        let inner_ratio = clamp(in.p1.y, 0.18, 0.88);
        let rot = in.params.x;
        let border = in.params.z;

        let d = sd_star_4(lp, r_out, inner_ratio, rot);
        if (border > 0.05) {
            let cov = 1.0 - smoothstep(-aa, aa, abs(d) - border * 0.5);
            out_col = vec4<f32>(in.color.rgb, in.color.a * cov);
        } else {
            let cov = 1.0 - smoothstep(-aa, aa, d);
            let core = smoothstep(r_out * 0.65, 0.0, length(lp));
            let rgb = mix(in.color.rgb, in.color2.rgb, core * 0.72);
            out_col = vec4<f32>(rgb, in.color.a * cov);
        }
    } else {
        // SHAPE_SHOCKWAVE: расширяющееся энергетическое кольцо с хвостом
        let dist = length(p - in.p0);
        let r = in.p1.x;
        let w = max(in.p1.y, 1.5);
        let d = dist - r;
        let outer = 1.0 - smoothstep(-aa, aa, d);
        let inner_trail = smoothstep(-w * 2.4, 0.0, d);
        let crisp_rim = 1.0 - smoothstep(0.0, w * 0.65 + aa, abs(d));
        let intensity = outer * (inner_trail * inner_trail * 0.55 + crisp_rim * 0.85);
        out_col = vec4<f32>(in.color.rgb, in.color.a * intensity);
    }

    if (out_col.a <= 0.001) {
        discard;
    }
    return out_col;
}

// ============================================================================
// 4. 5-УРОВНЕВЫЙ DUAL KAWASE HDR BLOOM (KARIS PREFILTER / DOWN / UP)
// ============================================================================

struct FullscreenOut {
    @builtin(position) clip_pos: vec4<f32>,
    @location(0) uv: vec2<f32>,
};

@vertex
fn vs_fullscreen(@builtin(vertex_index) vid: u32) -> FullscreenOut {
    var pos = array<vec2<f32>, 3>(
        vec2<f32>(-1.0, -1.0),
        vec2<f32>(3.0, -1.0),
        vec2<f32>(-1.0, 3.0),
    );
    let p = pos[vid % 3u];
    var out: FullscreenOut;
    out.clip_pos = vec4<f32>(p, 0.0, 1.0);
    out.uv = vec2<f32>((p.x + 1.0) * 0.5, (1.0 - p.y) * 0.5);
    return out;
}

fn bright_pass(col_in: vec3<f32>, threshold: f32, knee: f32) -> vec3<f32> {
    let col = clamp(col_in, vec3<f32>(0.0), vec3<f32>(12.0));
    let br = max(col.r, max(col.g, col.b));
    let soft = clamp(br - threshold + knee, 0.0, 2.0 * knee);
    let soft_sq = (soft * soft) / (4.0 * knee + 1e-5);
    let contrib = max(soft_sq, br - threshold) / max(br, 1e-5);
    return col * max(contrib, 0.0);
}

fn karis_weight(col: vec3<f32>) -> f32 {
    let luma = dot(col, vec3<f32>(0.2126, 0.7152, 0.0722));
    return 1.0 / (1.0 + max(luma, 0.0));
}

@fragment
fn fs_bloom_prefilter(in: FullscreenOut) -> @location(0) vec4<f32> {
    let t = u_bloom.params.xy;
    let thr = u_bloom.params.z;
    let knee = u_bloom.params.w;

    let c0 = bright_pass(textureSampleLevel(t_src, s_linear, in.uv, 0.0).rgb, thr, knee);
    let c1 = bright_pass(textureSampleLevel(t_src, s_linear, in.uv + vec2<f32>(-t.x, -t.y), 0.0).rgb, thr, knee);
    let c2 = bright_pass(textureSampleLevel(t_src, s_linear, in.uv + vec2<f32>(t.x, -t.y), 0.0).rgb, thr, knee);
    let c3 = bright_pass(textureSampleLevel(t_src, s_linear, in.uv + vec2<f32>(-t.x, t.y), 0.0).rgb, thr, knee);
    let c4 = bright_pass(textureSampleLevel(t_src, s_linear, in.uv + vec2<f32>(t.x, t.y), 0.0).rgb, thr, knee);

    let w0 = karis_weight(c0) * 4.0;
    let w1 = karis_weight(c1);
    let w2 = karis_weight(c2);
    let w3 = karis_weight(c3);
    let w4 = karis_weight(c4);

    let sum = c0 * w0 + c1 * w1 + c2 * w2 + c3 * w3 + c4 * w4;
    let total_w = max(w0 + w1 + w2 + w3 + w4, 1e-5);
    return vec4<f32>(sum / total_w, 1.0);
}

@fragment
fn fs_bloom_downsample(in: FullscreenOut) -> @location(0) vec4<f32> {
    let hp = u_bloom.params.xy * u_bloom.params.z;
    var sum = textureSampleLevel(t_src, s_linear, in.uv, 0.0).rgb * 4.0;
    sum += textureSampleLevel(t_src, s_linear, in.uv - hp, 0.0).rgb;
    sum += textureSampleLevel(t_src, s_linear, in.uv + hp, 0.0).rgb;
    sum += textureSampleLevel(t_src, s_linear, in.uv + vec2<f32>(hp.x, -hp.y), 0.0).rgb;
    sum += textureSampleLevel(t_src, s_linear, in.uv - vec2<f32>(hp.x, -hp.y), 0.0).rgb;
    return vec4<f32>(sum / 8.0, 1.0);
}

@fragment
fn fs_bloom_upsample(in: FullscreenOut) -> @location(0) vec4<f32> {
    let hp = u_bloom.params.xy * u_bloom.params.z;
    let scatter = u_bloom.params.w;

    var sum = vec3<f32>(0.0);
    sum += textureSampleLevel(t_src, s_linear, in.uv + vec2<f32>(-hp.x * 2.0, 0.0), 0.0).rgb;
    sum += textureSampleLevel(t_src, s_linear, in.uv + vec2<f32>(-hp.x, hp.y), 0.0).rgb * 2.0;
    sum += textureSampleLevel(t_src, s_linear, in.uv + vec2<f32>(0.0, hp.y * 2.0), 0.0).rgb;
    sum += textureSampleLevel(t_src, s_linear, in.uv + vec2<f32>(hp.x, hp.y), 0.0).rgb * 2.0;
    sum += textureSampleLevel(t_src, s_linear, in.uv + vec2<f32>(hp.x * 2.0, 0.0), 0.0).rgb;
    sum += textureSampleLevel(t_src, s_linear, in.uv + vec2<f32>(hp.x, -hp.y), 0.0).rgb * 2.0;
    sum += textureSampleLevel(t_src, s_linear, in.uv + vec2<f32>(0.0, -hp.y * 2.0), 0.0).rgb;
    sum += textureSampleLevel(t_src, s_linear, in.uv + vec2<f32>(-hp.x, -hp.y), 0.0).rgb * 2.0;

    let blurred = sum / 12.0;
    let base = textureSampleLevel(t_base, s_linear, in.uv, 0.0).rgb;
    return vec4<f32>(base + blurred * scatter, 1.0);
}

// ============================================================================
// 5. ФИНАЛЬНЫЙ HDR COMPOSITE (AgX / ACES FILMIC + CRT + CA + SLOW-MO)
// ============================================================================

fn agx_default_contrast_approx(x: vec3<f32>) -> vec3<f32> {
    let x2 = x * x;
    let x4 = x2 * x2;
    return 15.5 * x4 * x2
        - 40.14 * x4 * x
        + 31.96 * x4
        - 6.868 * x2 * x
        + 0.4298 * x2
        + 0.1191 * x
        - 0.00232;
}

// AgX tone mapping: сохраняет сочность неоновых оттенков без грязного жёлто-белого выгорания.
fn tonemap_agx(val: vec3<f32>) -> vec3<f32> {
    let agx_mat = mat3x3<f32>(
        vec3<f32>(0.842479062253094, 0.0423282422610123, 0.0423756549057051),
        vec3<f32>(0.0784335999999992, 0.878468636469772, 0.0784336),
        vec3<f32>(0.0792237451477643, 0.0791661274605434, 0.879142973793104),
    );
    let agx_mat_inv = mat3x3<f32>(
        vec3<f32>(1.19687900512017, -0.0528968517574562, -0.0529716355144438),
        vec3<f32>(-0.0980208811401368, 1.15190312990417, -0.0980434501171241),
        vec3<f32>(-0.0990297440797205, -0.0989611768448433, 1.15107367264116),
    );
    let min_ev = -12.47393;
    let max_ev = 4.026069;

    var v = agx_mat * max(val, vec3<f32>(1e-6));
    v = clamp(log2(v), vec3<f32>(min_ev), vec3<f32>(max_ev));
    v = (v - min_ev) / (max_ev - min_ev);
    v = agx_default_contrast_approx(v);
    v = agx_mat_inv * v;
    // AgX punchy look для яркого неона
    let luma = dot(v, vec3<f32>(0.2126, 0.7152, 0.0722));
    v = mix(vec3<f32>(luma), v, 1.14);
    return clamp(pow(max(v, vec3<f32>(0.0)), vec3<f32>(2.2)), vec3<f32>(0.0), vec3<f32>(1.0));
}

// ACES Filmic (Narkowicz fit)
fn tonemap_aces(x_in: vec3<f32>) -> vec3<f32> {
    let x = max(x_in, vec3<f32>(0.0));
    let a = 2.51;
    let b = 0.03;
    let c = 2.43;
    let d = 0.59;
    let e = 0.14;
    return clamp((x * (a * x + b)) / (x * (c * x + d) + e), vec3<f32>(0.0), vec3<f32>(1.0));
}

fn curve_crt_uv(p: vec2<f32>) -> vec2<f32> {
    let c = p * 2.0 - 1.0;
    let offset = abs(c.yx) / vec2<f32>(6.6, 6.6);
    let curved = c + c * offset * offset;
    return curved * 0.5 + 0.5;
}

@fragment
fn fs_composite(in: FullscreenOut) -> @location(0) vec4<f32> {
    let screen = u_comp.screen_time_bloom.xy;
    let time = u_comp.screen_time_bloom.z;
    let bloom_int = u_comp.screen_time_bloom.w;
    let crt = u_comp.fx.x;
    let aberration = u_comp.fx.y;
    let slowmo = u_comp.fx.z;
    let tonemap_mode = u_comp.fx.w;
    let apply_srgb = u_comp.output_cfg.x;
    let exposure = max(u_comp.output_cfg.y, 0.1);

    let sample_uv = mix(in.uv, curve_crt_uv(in.uv), crt);
    let out_of_bounds = sample_uv.x < 0.0 || sample_uv.x > 1.0 || sample_uv.y < 0.0 || sample_uv.y > 1.0;

    let dir = sample_uv - vec2<f32>(0.5, 0.5);
    let ca = aberration + crt * 0.0014 + slowmo * 0.0016;

    let base_r = textureSampleLevel(t_src, s_linear, sample_uv + dir * ca, 0.0).r;
    let base_g = textureSampleLevel(t_src, s_linear, sample_uv, 0.0).g;
    let base_b = textureSampleLevel(t_src, s_linear, sample_uv - dir * ca, 0.0).b;
    let base = vec3<f32>(base_r, base_g, base_b);
    let bloom = textureSampleLevel(t_base, s_linear, sample_uv, 0.0).rgb;

    var hdr = (base + bloom * bloom_int) * exposure;

    var col: vec3<f32>;
    if (tonemap_mode > 0.5) {
        col = tonemap_aces(hdr);
    } else {
        col = tonemap_agx(hdr);
    }

    if (slowmo > 0.001) {
        let luma = dot(col, vec3<f32>(0.2126, 0.7152, 0.0722));
        let cool = mix(col, vec3<f32>(luma) * vec3<f32>(0.78, 1.03, 1.24), 0.36 * slowmo);
        col = cool;
    }

    if (crt > 0.001) {
        let scan = sin(sample_uv.y * screen.y * 2.1) * 0.5 + 0.5;
        let scan_mask = mix(1.0, 0.84 + 0.16 * scan, crt);
        let flicker = 1.0 + sin(time * 38.0) * 0.006 * crt;
        col *= scan_mask * flicker;
    }

    let dist = length(dir);
    let vig_strength = mix(0.20, 0.48, crt) + slowmo * 0.18;
    let vig = 1.0 - smoothstep(0.44, 1.08, dist) * vig_strength;
    col *= vig;

    if (out_of_bounds) {
        col = vec3<f32>(0.008, 0.012, 0.022);
    }

    if (apply_srgb > 0.5) {
        col = linear_to_srgb(col);
    }

    return vec4<f32>(col, 1.0);
}

// ============================================================================
// 6. DEBUG TEXTURE BLIT (80×80 SDF & BLOOM MIP THUMBNAILS)
// ============================================================================

struct BlitOut {
    @builtin(position) clip_pos: vec4<f32>,
    @location(0) uv: vec2<f32>,
};

@vertex
fn vs_blit(@builtin(vertex_index) vid: u32) -> BlitOut {
    let t = quad_corner(vid);
    let px = u_blit.rect.xy + t * u_blit.rect.zw;
    let screen = max(u_blit.screen_mode.xy, vec2<f32>(1.0, 1.0));
    var out: BlitOut;
    out.clip_pos = vec4<f32>(px_to_ndc(px, screen), 0.0, 1.0);
    out.uv = t;
    return out;
}

@fragment
fn fs_blit(in: BlitOut) -> @location(0) vec4<f32> {
    let mode = u_blit.screen_mode.z;
    let apply_srgb = u_blit.screen_mode.w;
    let samp = textureSampleLevel(t_src, s_linear, in.uv, 0.0);

    var col: vec3<f32>;
    if (mode > 0.5) {
        // Визуализация знакового поля расстояний (R16Float): стены красные, поле бирюзовое с изолиниями
        let sd = samp.r;
        if (sd <= 0.0) {
            col = vec3<f32>(0.85, 0.12, 0.25) * clamp(1.0 + sd * 0.6, 0.35, 1.0);
        } else {
            let norm = clamp(sd / 6.0, 0.0, 1.0);
            let contour = smoothstep(0.08, 0.0, abs(fract(sd * 1.5) - 0.5));
            col = mix(vec3<f32>(0.04, 0.26, 0.36), vec3<f32>(0.30, 0.85, 0.95), norm)
                + vec3<f32>(0.25) * contour;
        }
    } else {
        col = tonemap_aces(samp.rgb * 1.4);
    }

    if (apply_srgb > 0.5) {
        col = linear_to_srgb(col);
    }
    return vec4<f32>(col, 1.0);
}
