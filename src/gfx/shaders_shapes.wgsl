// ============================================================================
// Модуль 2: GPU Instanced 2.5D Analytic SDF-рендерер
// - 3D-цилиндрические сегменты змейки с 6 процедурными материалами (чешуя,
//   лак кинцуги, кованый жар, биолюм/стекло, латунный механизм, призматик)
// - Мягкие отбрасываемые тени (drop shadows) прямо на освещённый пол
// - Объёмные скошенные 3D-препятствия с фасками и биомной отделкой
// - Парные вихревые порталы A/B, буст-плиты, тактильные UI-панели, шрифт и FX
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
    @location(6) @interpolate(flat) kind_pad: vec4<u32>,
};

@vertex
fn vs_shape(
    @builtin(vertex_index) vid: u32,
    inst: ShapeInstanceIn,
) -> ShapeVertOut {
    let kind = inst.kind_pad.x;
    let subtype = inst.kind_pad.y;
    var bmin = inst.p0;
    var bmax = inst.p0;

    if (kind == SHAPE_CIRCLE) {
        let r = inst.p1.x + inst.p1.y * 0.5 + inst.params.x + 3.0;
        bmin = inst.p0 - vec2<f32>(r);
        bmax = inst.p0 + vec2<f32>(r);
    } else if (kind == SHAPE_CAPSULE) {
        let extra_pad = select(inst.params.w, 2.5, subtype == 2u);
        let r = max(inst.params.x, inst.params.y) + extra_pad + 3.0;
        bmin = min(inst.p0, inst.p1) - vec2<f32>(r);
        bmax = max(inst.p0, inst.p1) + vec2<f32>(r);
    } else if (kind == SHAPE_ROUND_RECT) {
        let pad = abs(inst.params.y) + select(5.0, 14.0, subtype == 1u);
        bmin = inst.p0 - inst.p1 - vec2<f32>(pad);
        bmax = inst.p0 + inst.p1 + vec2<f32>(pad);
    } else if (kind == SHAPE_PORTAL) {
        let r = inst.p1.x * 1.95 + 4.0;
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
    out.kind_pad = inst.kind_pad;
    return out;
}

fn sd_round_box(p: vec2<f32>, b: vec2<f32>, r_in: f32) -> f32 {
    let r = min(r_in, min(b.x, b.y));
    let q = abs(p) - b + vec2<f32>(r);
    return min(max(q.x, q.y), 0.0) + length(max(q, vec2<f32>(0.0))) - r;
}

// Возвращает vec4(signed_dist, t_along, u_perp_signed, radius_at_t)
fn sd_uneven_capsule_ex(p: vec2<f32>, pa: vec2<f32>, pb: vec2<f32>, ra: f32, rb: f32) -> vec4<f32> {
    let ba = pb - pa;
    let l2 = dot(ba, ba);
    if (l2 < 1e-4) {
        let r = max(ra, rb);
        let d_vec = p - pa;
        let len = length(d_vec);
        return vec4<f32>(len - r, 0.5, clamp(d_vec.x / max(r, 1.0), -1.0, 1.0), r);
    }
    let h = sqrt(l2);
    let dir = ba / h;
    let lp = p - pa;
    let py = dot(lp, dir);
    let signed_px = lp.x * (-dir.y) + lp.y * dir.x;
    let px = abs(signed_px);
    let t_proj = clamp(py / h, 0.0, 1.0);
    let r_here = max(mix(ra, rb, t_proj), 0.5);

    let diff = ra - rb;
    var d: f32;
    if (abs(diff) >= h - 1e-3) {
        d = min(length(p - pa) - ra, length(p - pb) - rb);
    } else {
        let b = diff / h;
        let a = sqrt(max(1.0 - b * b, 1e-6));
        let k = px * (-b) + py * a;
        if (k < 0.0) {
            d = length(vec2<f32>(px, py)) - ra;
        } else if (k > a * h) {
            d = length(vec2<f32>(px, py - h)) - rb;
        } else {
            d = px * a + py * b - ra;
        }
    }
    let u_perp = clamp(signed_px / r_here, -1.0, 1.0);
    return vec4<f32>(d, t_proj, u_perp, r_here);
}

fn sd_star_4(p_in: vec2<f32>, r_outer: f32, inner_ratio: f32, rot: f32) -> f32 {
    let c = cos(rot);
    let s = sin(rot);
    let p = abs(vec2<f32>(p_in.x * c - p_in.y * s, p_in.x * s + p_in.y * c));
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

fn shade_serpent_material(
    base_rgb: vec3<f32>,
    p_px: vec2<f32>,
    dir2: vec2<f32>,
    u_perp: f32,
    t_body: f32,
    pulse_val: f32,
    skin_mat: u32,
    time: f32,
    heat: f32,
) -> vec3<f32> {
    let perp2 = vec2<f32>(-dir2.y, dir2.x);
    let nz = sqrt(max(1.0 - u_perp * u_perp, 0.02));
    let n3 = normalize(vec3<f32>(perp2.x * u_perp, perp2.y * u_perp, nz));

    // Направленный ключевой свет сверху-слева + мягкий тёплый заполняющий + Rim Light
    let key_l = normalize(vec3<f32>(-0.46, -0.58, 0.67));
    let half_v = normalize(key_l + vec3<f32>(0.0, 0.0, 1.0));
    let ndl = clamp(dot(n3, key_l), 0.0, 1.0);
    let ndh = clamp(dot(n3, half_v), 0.0, 1.0);
    let rim = pow(clamp(1.0 - nz, 0.0, 1.0), 2.5);

    var albedo = base_rgb;
    var spec_pow = 24.0;
    var spec_col = vec3<f32>(1.1, 1.12, 1.15);
    var spec_strength = 0.42;
    var emissive = vec3<f32>(0.0);

    // Координаты вдоль тела для бесшовной процедурной чешуи и сегментации
    let seg_u = t_body * 18.0;
    let seg_v = u_perp * 2.2;

    if (skin_mat == 0u) {
        // Jade Sanctuary: нефритовые перекрывающиеся чешуйки + анизотропный блик
        let row = floor(seg_u);
        let shift = (row - 2.0 * floor(row * 0.5)) * 0.5;
        let cell = fract(vec2<f32>(seg_u, seg_v + shift)) - 0.5;
        let scale_d = length(vec2<f32>(cell.x * 1.15, cell.y * 0.92));
        let scale_ridge = smoothstep(0.52, 0.34, scale_d);
        let scale_edge = smoothstep(0.42, 0.50, scale_d) * smoothstep(0.58, 0.48, scale_d);
        let aniso = pow(clamp(1.0 - abs(u_perp + 0.28), 0.0, 1.0), 5.0);
        albedo = albedo * (0.78 + 0.34 * scale_ridge) + vec3<f32>(0.04, 0.14, 0.09) * scale_edge;
        spec_strength = 0.55 + 0.25 * aniso;
        spec_col = vec3<f32>(1.05, 1.28, 1.12);
    } else if (skin_mat == 1u) {
        // Kintsugi Ink: глянцевый лак цвета киновари с золотой кромкой и трещинами кинцуги
        let gold = vec3<f32>(1.35, 0.92, 0.24);
        let crack = voronoi_edge(vec2<f32>(seg_u * 0.45, seg_v * 0.85));
        let gold_line = smoothstep(0.11, 0.02, crack);
        let gold_rim = smoothstep(0.68, 0.92, abs(u_perp));
        albedo = mix(albedo, gold * 0.85, clamp(gold_line * 0.85 + gold_rim * 0.55, 0.0, 1.0));
        spec_pow = 42.0;
        spec_strength = 0.72;
        spec_col = mix(vec3<f32>(1.3, 1.22, 1.12), gold * 1.3, gold_rim);
        emissive += gold * gold_line * (0.28 + heat * 0.35);
    } else if (skin_mat == 2u) {
        // Obsidian Forge: кованые металлические пластины с раскалённым магмовым нутром
        let plate = smoothstep(0.08, 0.22, abs(fract(seg_u * 0.85) - 0.5));
        let spine_crack = smoothstep(0.32, 0.04, abs(u_perp)) * (1.0 - plate * 0.65);
        let metal_dark = albedo * 0.42 + vec3<f32>(0.04, 0.035, 0.04);
        let magma_col = vec3<f32>(1.85, 0.52, 0.10);
        albedo = mix(albedo * 0.75, metal_dark, plate * 0.65);
        spec_pow = 30.0;
        spec_strength = 0.62;
        spec_col = vec3<f32>(1.35, 0.95, 0.72);
        emissive += magma_col * (spine_crack * (0.65 + heat * 0.75) + (1.0 - plate) * 0.35);
    } else if (skin_mat == 3u) {
        // Abyssal Biolume / Crystal Glass: полупрозрачное преломляющее тело с внутренним ядром
        let inner_core = exp(-u_perp * u_perp * 6.5);
        let wave = 0.75 + 0.25 * sin(seg_u * 1.4 - time * 4.2);
        albedo = albedo * (0.55 + 0.55 * rim);
        spec_pow = 54.0;
        spec_strength = 0.85;
        spec_col = vec3<f32>(1.15, 1.40, 1.50);
        emissive += (albedo * 1.15 + vec3<f32>(0.25, 0.75, 0.95)) * inner_core * wave * (0.55 + heat * 0.45);
    } else if (skin_mat == 4u) {
        // Astral Clockwork: латунные и сапфировые механические звенья с клёпками
        let link = abs(fract(seg_u * 0.72) - 0.5);
        let groove = smoothstep(0.08, 0.02, abs(link - 0.44));
        let jewel = smoothstep(0.28, 0.08, length(vec2<f32>((fract(seg_u * 0.72) - 0.5) * 1.6, u_perp * 1.2)));
        let brass = vec3<f32>(1.18, 0.86, 0.34);
        let sapphire = vec3<f32>(0.18, 0.56, 1.55);
        albedo = mix(albedo, brass * 0.75, 0.35);
        albedo *= 1.0 - groove * 0.45;
        albedo = mix(albedo, sapphire, jewel * 0.85);
        spec_pow = 40.0;
        spec_strength = 0.76;
        spec_col = mix(brass * 1.25, vec3<f32>(0.95, 1.25, 1.65), jewel);
        emissive += sapphire * jewel * 0.48;
    } else {
        // Holographic Prism (unlockable skin): тонкоплёночная радужная интерференция
        let phase = (1.0 - nz) * 4.2 + t_body * 5.0 - time * 1.8 + dot(p_px, vec2<f32>(0.008, 0.006));
        let irid = 0.55 + 0.45 * cos(phase + vec3<f32>(0.0, 2.094, 4.188));
        albedo = mix(albedo, irid * 1.15, 0.65);
        spec_pow = 48.0;
        spec_strength = 0.82;
        spec_col = irid * 1.45;
        emissive += irid * rim * 0.42;
    }

    let diffuse = albedo * (0.44 + 0.76 * ndl);
    let spec = spec_col * pow(ndh, spec_pow) * spec_strength;
    let rim_light = mix(albedo, spec_col, 0.5) * rim * 0.48;

    // Выразительный Digestive Pulse: тёплая внутренняя волна свечения по центру тела
    let pulse_core = exp(-u_perp * u_perp * 3.2) * pulse_val;
    let pulse_glow = mix(albedo * 1.45, vec3<f32>(1.65, 1.52, 1.25), 0.55) * pulse_core * 1.15;

    return diffuse + spec + rim_light + emissive + pulse_glow;
}

@fragment
fn fs_shape(in: ShapeVertOut) -> @location(0) vec4<f32> {
    // Вычисляем производные строго в uniform control flow
    let aa = max(fwidth(in.frag_px.x), 0.5) * 1.15;
    let time = u_shape.screen_time_beat.z;
    let beat = u_shape.screen_time_beat.w;
    let heat = u_shape.fx.y;
    let biome = u_shape.fx.z;
    let kind = in.kind_pad.x;
    let subtype = in.kind_pad.y;
    let skin_mat = in.kind_pad.z;
    let p = in.frag_px;

    var out_col = vec4<f32>(0.0);

    if (kind == SHAPE_CIRCLE) {
        let dist = length(p - in.p0);
        let r = in.p1.x;
        let border = in.p1.y;
        let softness = in.params.x;
        let spec_amt = in.params.y;

        if (softness > 0.05) {
            let norm = clamp(1.0 - dist / max(r + softness, 1.0), 0.0, 1.0);
            let falloff = select(norm * norm, norm * norm * (3.0 - 2.0 * norm), subtype == 1u);
            out_col = vec4<f32>(in.color.rgb, falloff * in.color.a);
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
                let r2 = dot(npos, npos);
                let nz = sqrt(max(1.0 - r2, 0.02));
                let n3 = normalize(vec3<f32>(npos.x, npos.y, nz));
                let key_l = normalize(vec3<f32>(-0.45, -0.58, 0.68));
                let ndl = clamp(dot(n3, key_l), 0.0, 1.0);
                let rim = pow(clamp(1.0 - nz, 0.0, 1.0), 2.4);
                let spec = exp(-dot(npos + vec2<f32>(0.28, 0.30), npos + vec2<f32>(0.28, 0.30)) * 8.5);
                rgb = rgb * (0.52 + 0.68 * ndl) + vec3<f32>(1.25) * spec * spec_amt + rgb * rim * 0.35;
            }
            out_col = vec4<f32>(rgb, in.color.a * cov);
        }
    } else if (kind == SHAPE_CAPSULE) {
        let ra = in.params.x;
        let rb = in.params.y;
        let res = sd_uneven_capsule_ex(p, in.p0, in.p1, ra, rb);
        let d = res.x;
        let t = res.y;
        let u_perp = res.z;
        let r_here = res.w;
        let base_rgb = mix(in.color.rgb, in.color2.rgb, t);

        if (subtype == 2u) {
            // 2.5D процедурный сегмент змейки с цилиндрическим освещением и материалом биома/скина
            let cov = 1.0 - smoothstep(-aa, aa, d);
            let ba = in.p1 - in.p0;
            let dir2 = select(vec2<f32>(1.0, 0.0), normalize(ba), dot(ba, ba) > 1e-4);
            let pulse_val = in.params.z;
            let t_body = in.params.w + t * 0.04;
            let shaded = shade_serpent_material(
                base_rgb, p, dir2, u_perp, t_body, pulse_val, skin_mat, time, heat,
            );
            out_col = vec4<f32>(shaded, in.color.a * cov);
        } else if (subtype == 1u) {
            // Мягкая отбрасываемая тень (drop shadow) под змейкой
            let pad = max(in.params.w, 3.0);
            let cov = 1.0 - smoothstep(-r_here * 0.25, pad, d);
            out_col = vec4<f32>(in.color.rgb, in.color.a * cov * cov);
        } else {
            let gloss = in.params.z;
            let glow_pad = in.params.w;
            if (glow_pad > 0.1) {
                let falloff = clamp(1.0 - max(d, 0.0) / glow_pad, 0.0, 1.0);
                out_col = vec4<f32>(base_rgb, falloff * falloff * in.color.a);
            } else {
                let cov = 1.0 - smoothstep(-aa, aa, d);
                var rgb = base_rgb;
                if (gloss > 0.01) {
                    let nz = sqrt(max(1.0 - u_perp * u_perp, 0.02));
                    let hi = pow(clamp(1.0 - abs(u_perp + 0.30), 0.0, 1.0), 6.0) * 0.45 * gloss;
                    rgb = rgb * (0.76 + 0.34 * nz) + vec3<f32>(1.15) * hi;
                }
                out_col = vec4<f32>(rgb, in.color.a * cov);
            }
        }
    } else if (kind == SHAPE_ROUND_RECT) {
        let lp = p - in.p0;
        let half_ext = in.p1;
        let radius = in.params.x;
        let border = in.params.y;
        let style = in.params.z;
        let extra = in.params.w;

        let d = sd_round_box(lp, half_ext, radius);

        if (subtype == 1u) {
            // Мягкая тень под блоками препятствий и карточками UI
            let blur = max(border, 5.0);
            let cov = 1.0 - smoothstep(-2.0, blur, d);
            out_col = vec4<f32>(in.color.rgb, in.color.a * cov * cov);
        } else if (style > 1.5) {
            // Объёмное 3D-препятствие со скошенными фасками, верхним светом и биомной фактурой
            let fill_cov = 1.0 - smoothstep(-aa, aa, d);
            let bevel_w = clamp(min(half_ext.x, half_ext.y) * 0.24, 3.0, 7.5);
            let inner_d = sd_round_box(lp, max(half_ext - vec2<f32>(bevel_w), vec2<f32>(1.0)), max(radius - 2.0, 0.0));
            let top_cap = 1.0 - smoothstep(-aa, aa, inner_d);
            let uv_n = lp / max(half_ext, vec2<f32>(1.0));

            // Светотень четырёх скошенных граней (свет сверху-слева)
            let face_shade = clamp((-uv_n.x * 0.55 - uv_n.y * 0.72) * 0.5 + 0.5, 0.0, 1.0);
            let bevel_shade = mix(0.46, 1.32, face_shade);
            let stone_tex = (fbm(p * 0.08) - 0.5) * 0.16;

            var rgb = in.color.rgb * mix(bevel_shade, 1.04 + stone_tex, top_cap);

            // Тонкая внутренняя фаска-кромка
            let ridge = 1.0 - smoothstep(0.0, 1.6 + aa, abs(inner_d));
            let outer_rim = 1.0 - smoothstep(0.0, 1.5 + aa, abs(d + 0.75));
            rgb += in.color2.rgb * ridge * (0.28 + 0.25 * face_shade);

            // Биомная инкрустация камня
            if (biome > 0.5 && biome < 1.5) {
                let crack = voronoi_edge(p * 0.045);
                let kintsugi = smoothstep(0.08, 0.015, crack) * top_cap;
                rgb = mix(rgb, in.color2.rgb * (1.25 + extra * 0.35), kintsugi * 0.85);
            } else if (biome >= 1.5 && biome < 2.5) {
                let crack = voronoi_edge(p * 0.055);
                let lava = smoothstep(0.09, 0.015, crack) * (1.0 - top_cap * 0.35);
                rgb += in.color2.rgb * lava * (0.65 + heat * 0.55);
            } else {
                rgb = mix(rgb, in.color2.rgb * (0.95 + extra * 0.22), outer_rim * 0.65);
            }

            out_col = vec4<f32>(rgb, in.color.a * fill_cov);
        } else if (style > 0.5) {
            // Тактильная матовая панель UI с мягкой верхней кромкой и фокусом
            let fill_cov = 1.0 - smoothstep(-aa, aa, d);
            let rim_w = max(abs(border), 1.2);
            let rim_cov = 1.0 - smoothstep(-aa, aa, abs(d + rim_w * 0.5) - rim_w * 0.5);
            let ny = clamp((lp.y / max(half_ext.y, 1.0)) * 0.5 + 0.5, 0.0, 1.0);
            let top_sheen = pow(max(1.0 - ny, 0.0), 2.8) * (0.09 + extra * 0.14);
            let bottom_depth = pow(ny, 2.2) * 0.16;

            let body_rgb = in.color.rgb * (1.0 - bottom_depth) + in.color2.rgb * top_sheen;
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
    } else if (kind == SHAPE_PORTAL) {
        // Парные порталы: A (0) = круговой спиральный вихрь, B (1) = гранёный ромб-вихрь
        let lp = p - in.p0;
        let r = max(in.p1.x, 2.0);
        let spin = in.p1.y;
        let shape_id = in.params.z;

        let radial_circ = length(lp) / r;
        let radial_diam = (abs(lp.x) + abs(lp.y)) / (r * 1.24);
        let rn = select(radial_circ, radial_diam, shape_id > 0.5);

        let ang = atan2(lp.y, lp.x);
        let arms = select(3.0, 4.0, shape_id > 0.5);
        let swirl = sin(ang * arms - time * spin + rn * 9.5) * 0.5 + 0.5;
        let swirl2 = sin(ang * 2.0 + time * spin * 0.7 - rn * 7.0) * 0.5 + 0.5;

        let halo = exp(-max(rn - 0.80, 0.0) * 3.2) * (0.44 + 0.14 * beat);
        let ring = smoothstep(0.20, 0.0, abs(rn - 0.92));
        let core_dark = smoothstep(0.75, 0.32, rn);
        let vortex = smoothstep(0.95, 0.28, rn) * smoothstep(0.14, 0.48, rn) * (0.58 * swirl + 0.42 * swirl2);

        let col_ring = in.color.rgb * (ring * 1.50 + halo * 0.72) + in.color2.rgb * vortex * 1.30;
        let col_core = vec3<f32>(0.015, 0.022, 0.038) * core_dark;
        let rgb = mix(col_ring, col_core + in.color2.rgb * vortex * 0.85, core_dark * 0.78);
        let alpha = clamp(max(max(ring, core_dark * 0.95), halo * 0.85), 0.0, 1.0) * in.color.a;
        out_col = vec4<f32>(rgb, alpha);
    } else if (kind == SHAPE_BOOST_TILE) {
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
        let chevron_coord = fract((u - v * 0.82) * 1.15 - time * 2.4);
        let chevron = smoothstep(0.18, 0.0, abs(chevron_coord - 0.5))
            * smoothstep(0.88, 0.55, v)
            * smoothstep(0.92, 0.60, abs(u));

        let rgb = in.color.rgb * (0.24 + rim_cov * 0.90)
            + in.color2.rgb * chevron * (1.48 + 0.22 * beat);
        let a = fill_cov * clamp(0.24 + rim_cov * 0.62 + chevron * 0.86, 0.0, 1.0) * in.color.a;
        out_col = vec4<f32>(rgb, a);
    } else if (kind == SHAPE_ARC) {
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
        let p_start = vec2<f32>(cos(start_a), sin(start_a)) * r;
        let p_end = vec2<f32>(cos(start_a + sweep), sin(start_a + sweep)) * r;
        let cap_d = min(length(lp - p_start), length(lp - p_end)) - thick * 0.5;
        let cap_cov = select(0.0, 1.0 - smoothstep(-aa, aa, cap_d), sweep > 0.02 && sweep < TAU - 0.02);
        let cov = max(ring_cov * ang_cov, cap_cov);
        out_col = vec4<f32>(in.color.rgb, in.color.a * cov);
    } else if (kind == SHAPE_STAR) {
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
            let core = smoothstep(r_out * 0.68, 0.0, length(lp));
            let facet = 0.85 + 0.25 * clamp((-lp.x - lp.y) / max(r_out, 1.0), -0.5, 0.8);
            let rgb = mix(in.color.rgb * facet, in.color2.rgb, core * 0.72);
            out_col = vec4<f32>(rgb, in.color.a * cov);
        }
    } else {
        // SHAPE_SHOCKWAVE
        let dist = length(p - in.p0);
        let r = in.p1.x;
        let w = max(in.p1.y, 1.5);
        let d = dist - r;
        let outer = 1.0 - smoothstep(-aa, aa, d);
        let inner_trail = smoothstep(-w * 2.4, 0.0, d);
        let crisp_rim = 1.0 - smoothstep(0.0, w * 0.65 + aa, abs(d));
        let intensity = outer * (inner_trail * inner_trail * 0.52 + crisp_rim * 0.85);
        out_col = vec4<f32>(in.color.rgb, in.color.a * intensity);
    }

    if (out_col.a <= 0.001) {
        discard;
    }
    return out_col;
}
