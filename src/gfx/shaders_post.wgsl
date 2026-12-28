// ============================================================================
// Модуль 3: 5-уровневый Dual Kawase HDR Bloom, рефракция порталов/ударных волн,
// heat-haze для Obsidian Forge, AgX tone mapping и Debug Texture Blit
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

// AgX tone mapping: богатые, чистые цвета без пластикового пересвета.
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
    let luma = dot(v, vec3<f32>(0.2126, 0.7152, 0.0722));
    v = mix(vec3<f32>(luma), v, 1.12);
    return clamp(pow(max(v, vec3<f32>(0.0)), vec3<f32>(2.2)), vec3<f32>(0.0), vec3<f32>(1.0));
}

fn tonemap_aces(x_in: vec3<f32>) -> vec3<f32> {
    let x = max(x_in, vec3<f32>(0.0));
    let a = 2.51;
    let b = 0.03;
    let c = 2.43;
    let d = 0.59;
    let e = 0.14;
    return clamp((x * (a * x + b)) / (x * (c * x + d) + e), vec3<f32>(0.0), vec3<f32>(1.0));
}

@fragment
fn fs_composite(in: FullscreenOut) -> @location(0) vec4<f32> {
    let screen = max(u_comp.screen_time_bloom.xy, vec2<f32>(1.0, 1.0));
    let time = u_comp.screen_time_bloom.z;
    let bloom_int = u_comp.screen_time_bloom.w;
    let filmic = u_comp.fx.x;
    let aberration = u_comp.fx.y;
    let slowmo = u_comp.fx.z;
    let heat_haze = u_comp.fx.w;
    let apply_srgb = u_comp.output_cfg.x;
    let exposure = max(u_comp.output_cfg.y, 0.1);
    let reduced = u_comp.output_cfg.z;
    let refract_count = min(u32(u_comp.output_cfg.w + 0.5), 6u);

    let aspect = screen.x / screen.y;
    var sample_uv = in.uv;

    // 1. Локальная рефракция/искажение вокруг порталов и ударных волн
    if (reduced < 0.5 && refract_count > 0u) {
        for (var i = 0u; i < 6u; i = i + 1u) {
            if (i >= refract_count) {
                break;
            }
            let rf = u_comp.refract[i];
            let delta = sample_uv - rf.xy;
            let delta_iso = vec2<f32>(delta.x * aspect, delta.y);
            let dist = length(delta_iso);
            let radius = max(rf.z, 0.002);
            let strength = rf.w;

            if (strength > 0.0) {
                // Кольцевая рефракция ударной волны
                let ring = exp(-pow((dist - radius) / max(radius * 0.28, 0.008), 2.0));
                let dir = select(vec2<f32>(0.0), delta / max(dist, 1e-4), dist > 1e-4);
                sample_uv -= dir * ring * strength;
            } else if (strength < 0.0 && dist < radius) {
                // Вихревая линза портала
                let norm = 1.0 - dist / radius;
                let swirl_ang = norm * norm * (-strength) * 18.0;
                let c = cos(swirl_ang);
                let s = sin(swirl_ang);
                let rot = vec2<f32>(delta_iso.x * c - delta_iso.y * s, delta_iso.x * s + delta_iso.y * c);
                sample_uv = rf.xy + vec2<f32>(rot.x / aspect, rot.y);
            }
        }
    }

    // 2. Лёгкое тепловое искажение (heat-haze) в биоме Obsidian Forge
    if (reduced < 0.5 && heat_haze > 0.001) {
        let wave_x = sin(sample_uv.y * 42.0 - time * 5.2 + sample_uv.x * 12.0);
        let wave_y = cos(sample_uv.x * 36.0 - time * 4.4);
        let edge_fade = smoothstep(0.0, 0.15, sample_uv.y) * smoothstep(1.0, 0.85, sample_uv.y);
        sample_uv += vec2<f32>(wave_x, wave_y) * (0.0014 * heat_haze * edge_fade);
    }

    sample_uv = clamp(sample_uv, vec2<f32>(0.0005), vec2<f32>(0.9995));
    let dir = sample_uv - vec2<f32>(0.5, 0.5);
    let ca = select(aberration + slowmo * 0.0014, 0.0, reduced > 0.5);

    let base_r = textureSampleLevel(t_src, s_linear, clamp(sample_uv + dir * ca, vec2<f32>(0.0), vec2<f32>(1.0)), 0.0).r;
    let base_g = textureSampleLevel(t_src, s_linear, sample_uv, 0.0).g;
    let base_b = textureSampleLevel(t_src, s_linear, clamp(sample_uv - dir * ca, vec2<f32>(0.0), vec2<f32>(1.0)), 0.0).b;
    let base = vec3<f32>(base_r, base_g, base_b);
    let bloom = textureSampleLevel(t_base, s_linear, sample_uv, 0.0).rgb;

    let hdr = (base + bloom * bloom_int) * exposure;
    var col = tonemap_agx(hdr);

    // Холодный кинематографичный цветокор в Slow-Mo
    if (slowmo > 0.001) {
        let luma = dot(col, vec3<f32>(0.2126, 0.7152, 0.0722));
        let cool = mix(col, vec3<f32>(luma) * vec3<f32>(0.76, 1.02, 1.24), 0.34 * slowmo);
        col = cool;
    }

    // Опциональный деликатный плёночный постпроцесс (зерно + мягкая виньетка)
    let dist = length(dir);
    let vig_strength = mix(0.14, 0.32, filmic) + slowmo * 0.16;
    let vig = 1.0 - smoothstep(0.46, 1.12, dist) * vig_strength;
    col *= vig;

    if (filmic > 0.5 && reduced < 0.5) {
        let grain = (hash21(floor(in.uv * screen) + fract(time * 24.0) * 19.3) - 0.5) * 0.018;
        col = clamp(col + vec3<f32>(grain), vec3<f32>(0.0), vec3<f32>(1.0));
    }

    if (apply_srgb > 0.5) {
        col = linear_to_srgb(col);
    }

    return vec4<f32>(col, 1.0);
}

// ============================================================================
// DEBUG TEXTURE BLIT (80×80 SDF & BLOOM MIP THUMBNAILS)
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
        let sd = samp.r;
        if (sd <= 0.0) {
            col = vec3<f32>(0.85, 0.16, 0.24) * clamp(1.0 + sd * 0.6, 0.35, 1.0);
        } else {
            let norm = clamp(sd / 6.0, 0.0, 1.0);
            let contour = smoothstep(0.08, 0.0, abs(fract(sd * 1.5) - 0.5));
            col = mix(vec3<f32>(0.05, 0.25, 0.32), vec3<f32>(0.32, 0.84, 0.88), norm)
                + vec3<f32>(0.24) * contour;
        }
    } else {
        col = tonemap_aces(samp.rgb * 1.4);
    }

    if (apply_srgb > 0.5) {
        col = linear_to_srgb(col);
    }
    return vec4<f32>(col, 1.0);
}
