// ============================================================================
// Serpent Sanctuary — 2.5D Material HDR WGSL Suite (wgpu 31 / Metal / Vulkan)
// Модуль 1: Общие структуры, процедурный шум, 5 живых биомов фона и 2D SDF-пол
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

struct BackdropUniform {
    rect: vec4<f32>,
    screen_time_biome: vec4<f32>,
    fx: vec4<f32>,
    flags: vec4<f32>,
    bg_col: vec4<f32>,
    accent1: vec4<f32>,
    accent2: vec4<f32>,
    warm_col: vec4<f32>,
};

struct LightingUniform {
    board_rect: vec4<f32>,
    screen_flags: vec4<f32>,
    biome_fx: vec4<f32>,
    tile_a: vec4<f32>,
    tile_b: vec4<f32>,
    ambient: vec4<f32>,
    accent: vec4<f32>,
    light_geom: array<vec4<f32>, 8>,
    light_col: array<vec4<f32>, 8>,
};

struct ShapeUniform {
    screen_time_beat: vec4<f32>,
    fx: vec4<f32>,
    board_rect: vec4<f32>,
};

struct BloomUniform {
    params: vec4<f32>,
};

struct CompositeUniform {
    screen_time_bloom: vec4<f32>,
    fx: vec4<f32>,
    output_cfg: vec4<f32>,
    refract: array<vec4<f32>, 6>,
};

struct BlitUniform {
    rect: vec4<f32>,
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

fn hash22(p_in: vec2<f32>) -> vec2<f32> {
    let n = vec2<f32>(dot(p_in, vec2<f32>(127.1, 311.7)), dot(p_in, vec2<f32>(269.5, 183.3)));
    return fract(sin(n) * 43758.5453);
}

fn vnoise(p: vec2<f32>) -> f32 {
    let i = floor(p);
    let f = fract(p);
    let u = f * f * (3.0 - 2.0 * f);
    let a = hash21(i);
    let b = hash21(i + vec2<f32>(1.0, 0.0));
    let c = hash21(i + vec2<f32>(0.0, 1.0));
    let d = hash21(i + vec2<f32>(1.0, 1.0));
    return mix(mix(a, b, u.x), mix(c, d, u.x), u.y);
}

fn fbm(p_in: vec2<f32>) -> f32 {
    var p = p_in;
    var v = 0.0;
    var a = 0.5;
    for (var i = 0; i < 3; i = i + 1) {
        v += a * vnoise(p);
        p = p * 2.03 + vec2<f32>(17.1, 31.7);
        a *= 0.5;
    }
    return v;
}

// Расстояние до границ ячеек Вороного (для трещин кинцуги и сколов базальта).
fn voronoi_edge(p: vec2<f32>) -> f32 {
    let n = floor(p);
    let f = fract(p);
    var md1 = 8.0;
    var md2 = 8.0;
    for (var j = -1; j <= 1; j = j + 1) {
        for (var i = -1; i <= 1; i = i + 1) {
            let g = vec2<f32>(f32(i), f32(j));
            let o = hash22(n + g);
            let r = g + o - f;
            let d = dot(r, r);
            if (d < md1) {
                md2 = md1;
                md1 = d;
            } else if (d < md2) {
                md2 = d;
            }
        }
    }
    return sqrt(md2) - sqrt(md1);
}

fn linear_to_srgb(c: vec3<f32>) -> vec3<f32> {
    let clamped = max(c, vec3<f32>(0.0));
    let lo = clamped * 12.92;
    let hi = 1.055 * pow(clamped, vec3<f32>(1.0 / 2.4)) - 0.055;
    return select(hi, lo, clamped <= vec3<f32>(0.0031308));
}

// ============================================================================
// 1. ПРОЦЕДУРНЫЙ АТМОСФЕРНЫЙ ФОН 5 БИОМОВ
// ============================================================================

struct BackdropOut {
    @builtin(position) clip_pos: vec4<f32>,
    @location(0) screen_uv: vec2<f32>,
};

@vertex
fn vs_backdrop(@builtin(vertex_index) vid: u32) -> BackdropOut {
    let t = quad_corner(vid);
    let px = u_backdrop.rect.xy + t * u_backdrop.rect.zw;
    let screen = max(u_backdrop.screen_time_biome.xy, vec2<f32>(1.0, 1.0));
    var out: BackdropOut;
    out.clip_pos = vec4<f32>(px_to_ndc(px, screen), 0.0, 1.0);
    out.screen_uv = px / screen;
    return out;
}

@fragment
fn fs_backdrop(in: BackdropOut) -> @location(0) vec4<f32> {
    let suv = in.screen_uv;
    let c = suv * 2.0 - 1.0;
    let reduced = u_backdrop.flags.x;
    let t_scale = mix(1.0, 0.25, reduced);
    let time = u_backdrop.screen_time_biome.z * t_scale;
    let biome = u_backdrop.screen_time_biome.w;
    let heat = u_backdrop.fx.x;
    let beat = u_backdrop.fx.y * mix(1.0, 0.25, reduced);
    let slowmo = u_backdrop.fx.z;
    let bright = u_backdrop.fx.w;

    let bg = u_backdrop.bg_col.rgb;
    let acc1 = u_backdrop.accent1.rgb;
    let acc2 = u_backdrop.accent2.rgb;
    let warm = u_backdrop.warm_col.rgb;

    var col = bg;

    if (biome < 0.5) {
        // Jade Sanctuary: водная рябь пруда, каменные плиты и мягкий свет бумажных фонарей
        let n = fbm(suv * 6.5 + vec2<f32>(time * 0.08, -time * 0.06));
        let ripple = sin(length(c * vec2<f32>(1.15, 0.95)) * 18.0 - time * 1.6 + n * 4.5) * 0.5 + 0.5;
        let lantern_tl = exp(-dot(suv - vec2<f32>(0.14, 0.16), suv - vec2<f32>(0.14, 0.16)) * 6.5);
        let lantern_br = exp(-dot(suv - vec2<f32>(0.86, 0.84), suv - vec2<f32>(0.86, 0.84)) * 6.5);
        col += acc1 * (0.055 * ripple * n + 0.04 * n);
        col += warm * (lantern_tl + lantern_br) * (0.20 + beat * 0.08 + heat * 0.06);
    } else if (biome < 1.5) {
        // Kintsugi Ink: текстура рисовой бумаги/керамики и золотые прожилки кинцуги
        let grain = fbm(suv * 18.0) * 0.065;
        let crack = voronoi_edge(suv * 4.2 + vec2<f32>(0.7, 1.3));
        let gold_seam = smoothstep(0.055, 0.008, crack);
        let ink_wash = fbm(suv * 3.4 - vec2<f32>(time * 0.03, time * 0.02));
        col += vec3<f32>(grain * 0.85, grain * 0.72, grain * 0.56);
        col *= 0.86 + 0.24 * ink_wash;
        col += acc1 * gold_seam * (0.22 + beat * 0.24 + heat * 0.18);
    } else if (biome < 2.5) {
        // Obsidian Forge: сколотые базальтовые пласты над раскалённой магмой
        let crack = voronoi_edge(suv * 5.2 + vec2<f32>(0.0, time * 0.03));
        let magma = smoothstep(0.11, 0.012, crack);
        let ember_glow = smoothstep(0.32, 0.02, crack) * fbm(suv * 8.0 + vec2<f32>(0.0, -time * 0.35));
        let breathe = 0.72 + 0.28 * sin(time * 2.2 + fbm(suv * 4.0) * 4.0);
        col += acc1 * ember_glow * (0.20 + heat * 0.22);
        col += mix(acc1, acc2, magma) * magma * breathe * (0.48 + heat * 0.42 + beat * 0.28);
    } else if (biome < 3.5) {
        // Abyssal Biolume: глубоководные каустики и мягкое биолюминесцентное течение
        let q1 = fbm(suv * 5.5 + vec2<f32>(time * 0.16, time * 0.10));
        let q2 = fbm(suv * 7.5 - vec2<f32>(time * 0.12, -time * 0.15) + vec2<f32>(q1 * 1.4));
        let caustic = pow(clamp(1.0 - abs(q1 - q2) * 3.4, 0.0, 1.0), 3.0);
        let depth_glow = exp(-dot(c, c) * 0.9);
        col += acc1 * caustic * (0.26 + beat * 0.16 + heat * 0.14);
        col += acc2 * depth_glow * 0.12;
    } else {
        // Astral Clockwork: вращающиеся латунные кольца астролябии и звёздная пыль
        let r = length(c * vec2<f32>(1.0, 1.05));
        let ang = atan2(c.y, c.x);
        let ring1 = smoothstep(0.014, 0.0, abs(r - 0.58)) * (0.65 + 0.35 * sin(ang * 24.0 + time * 0.6));
        let ring2 = smoothstep(0.012, 0.0, abs(r - 0.86)) * (0.65 + 0.35 * sin(ang * 36.0 - time * 0.4));
        let spokes = smoothstep(0.012, 0.0, abs(sin(ang * 6.0 + time * 0.12))) * smoothstep(0.92, 0.30, r) * smoothstep(0.18, 0.35, r);
        let star_cell = floor(suv * 96.0);
        let star_rnd = hash21(star_cell);
        let star = step(0.992, star_rnd) * (0.5 + 0.5 * sin(time * 2.5 + star_rnd * 50.0));
        col += acc1 * (ring1 + ring2 * 0.8 + spokes * 0.35) * (0.24 + beat * 0.14 + heat * 0.12);
        col += mix(acc2, warm, star_rnd) * star * 0.55;
    }

    if (slowmo > 0.001) {
        let ice = vec3<f32>(0.04, 0.12, 0.22);
        col = mix(col, col * vec3<f32>(0.78, 0.98, 1.22) + ice * 0.20, slowmo * 0.50);
    }

    let vig = 1.0 - smoothstep(0.54, 1.42, length(c)) * 0.36;
    return vec4<f32>(col * bright * vig, 1.0);
}

// ============================================================================
// 2. 2.5D ПРОЦЕДУРНЫЙ ПОЛ БИОМОВ + 2D SDF-ОСВЕЩЕНИЕ С МЯГКИМИ ТЕНЯМИ И AO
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
            return 0.08;
        }
        shadow = min(shadow, clamp(5.8 * d / t, 0.08, 1.0));
        t += max(d * 0.85, 0.085);
    }
    return shadow;
}

@fragment
fn fs_lighting(in: LightVertOut) -> @location(0) vec4<f32> {
    let gp = in.uv * vec2<f32>(20.0, 20.0);
    let cell = floor(gp);
    let local = fract(gp) - 0.5;
    let chk = (cell.x + cell.y) - 2.0 * floor((cell.x + cell.y) * 0.5);
    let biome = u_light.biome_fx.x;
    let heat = u_light.biome_fx.y;
    let reduced = u_light.biome_fx.z;
    let time = u_light.tile_b.w * mix(1.0, 0.25, reduced);
    let beat = u_light.tile_a.w * mix(1.0, 0.25, reduced);

    var albedo = mix(u_light.tile_a.rgb, u_light.tile_b.rgb, chk);
    var emissive = vec3<f32>(0.0);

    // Процедурный микроматериал плиток каждого из 5 биомов
    let edge_dist = 0.5 - max(abs(local.x), abs(local.y));
    let stone_bevel = smoothstep(0.0, 0.09, edge_dist);
    let tile_grain = (fbm(gp * 3.2) - 0.5) * 0.12;

    if (biome < 0.5) {
        // Jade Sanctuary: резные каменные плиты, влажный мох в швах и мягкая рябь воды снизу
        let moss = smoothstep(0.10, 0.01, edge_dist) * smoothstep(0.45, 0.72, vnoise(gp * 2.4));
        let water_wave = sin(gp.x * 1.1 + gp.y * 0.9 - time * 1.8) * 0.5 + 0.5;
        albedo = albedo * (0.90 + 0.14 * stone_bevel + tile_grain);
        albedo = mix(albedo, vec3<f32>(0.045, 0.13, 0.075), moss * 0.65);
        emissive += u_light.accent.rgb * (1.0 - stone_bevel) * water_wave * 0.06;
    } else if (biome < 1.5) {
        // Kintsugi Ink: керамические плитки и золотые швы кинцуги, пульсирующие в ритм
        let paper = (vnoise(gp * 6.5) - 0.5) * 0.09;
        let crack = voronoi_edge(gp * 0.42 + vec2<f32>(1.2, 0.5));
        let seam = smoothstep(0.048, 0.006, crack);
        albedo = albedo * (0.94 + 0.08 * stone_bevel + paper);
        emissive += u_light.accent.rgb * seam * (0.28 + beat * 0.34 + heat * 0.22);
    } else if (biome < 2.5) {
        // Obsidian Forge: тёмные базальтовые блоки и магма в разломах под плитами
        let crack = voronoi_edge(gp * 0.55 + vec2<f32>(0.0, time * 0.02));
        let fissure = smoothstep(0.085, 0.01, crack);
        let seam_lava = smoothstep(0.045, 0.0, edge_dist) * (0.35 + 0.65 * vnoise(gp * 1.8 + time * 0.2));
        albedo = albedo * (0.86 + 0.18 * stone_bevel + tile_grain * 1.3);
        let glow_pow = 0.30 + heat * 0.58 + beat * 0.24;
        emissive += u_light.accent.rgb * (fissure * 0.85 + seam_lava * 0.42) * glow_pow;
    } else if (biome < 3.5) {
        // Abyssal Biolume: глубоководное дно с переливающейся каустикой
        let n1 = fbm(gp * 0.48 + vec2<f32>(time * 0.22, time * 0.14));
        let n2 = fbm(gp * 0.62 - vec2<f32>(time * 0.16, -time * 0.20) + vec2<f32>(n1 * 1.2));
        let caustic = pow(clamp(1.0 - abs(n1 - n2) * 3.8, 0.0, 1.0), 2.8);
        albedo = albedo * (0.90 + 0.12 * stone_bevel);
        emissive += u_light.accent.rgb * caustic * (0.20 + beat * 0.12 + heat * 0.12);
    } else {
        // Astral Clockwork: стеклянный пол, под которым вращаются латунные кольца астролябии
        let centered = (gp - vec2<f32>(10.0, 10.0)) / 10.0;
        let r = length(centered);
        let a = atan2(centered.y, centered.x);
        let ring_a = smoothstep(0.028, 0.0, abs(r - 0.46)) * (0.65 + 0.35 * sin(a * 16.0 + time * 0.55));
        let ring_b = smoothstep(0.025, 0.0, abs(r - 0.78)) * (0.65 + 0.35 * sin(a * 24.0 - time * 0.38));
        let tick_m = smoothstep(0.018, 0.0, abs(sin(a * 12.0 + time * 0.2))) * smoothstep(0.84, 0.72, r) * smoothstep(0.42, 0.48, r);
        albedo = albedo * (0.92 + 0.10 * stone_bevel);
        emissive += u_light.accent.rgb * (ring_a + ring_b * 0.85 + tick_m * 0.55) * (0.24 + beat * 0.16 + heat * 0.14);
    }

    let enabled = u_light.screen_flags.w > 0.5;
    if (!enabled) {
        return vec4<f32>(albedo + emissive * 0.65, 1.0);
    }

    let has_obs = u_light.screen_flags.z > 0.5;
    let d_here = sample_board_sdf(gp);
    if (has_obs && d_here <= 0.0) {
        return vec4<f32>(albedo * 0.35, 1.0);
    }

    var ao = 1.0;
    if (has_obs) {
        ao = smoothstep(0.0, 0.85, d_here) * 0.48 + 0.52;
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

    let lit = albedo * (vec3<f32>(0.64) + light_accum * 1.18) + light_accum * 0.18 + emissive;
    return vec4<f32>(lit, 1.0);
}
