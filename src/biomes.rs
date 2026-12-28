use crate::types::{BiomeId, Color, SnakeSkin, lerp_color};

#[derive(Clone, Copy, Debug)]
pub struct BiomePalette {
    pub bg: Color,
    pub tile_a: Color,
    pub tile_b: Color,
    pub ambient_light: Color,
    pub shadow_tint: Color,

    pub grid_line: Color,
    pub grid_hot: Color,

    pub obstacle_fill: Color,
    pub obstacle_edge: Color,
    pub obstacle_inner: Color,

    pub player_head: Color,
    pub player_tail: Color,
    pub player_glow: Color,

    pub p2_head: Color,
    pub p2_tail: Color,
    pub p2_glow: Color,

    pub boost_head: Color,
    pub boost_tail: Color,
    pub boost_glow: Color,

    pub ai_head: Color,
    pub ai_tail: Color,
    pub ai_glow: Color,

    pub rival_head: Color,
    pub rival_tail: Color,
    pub rival_glow: Color,

    pub apple: Color,
    pub apple_leaf: Color,
    pub bonus: Color,
    pub bonus_core: Color,
    pub laser: Color,

    pub frame_portal_a: Color,
    pub frame_portal_b: Color,
    pub frame_solid: Color,
    pub combo_accent: Color,
    pub lantern_warm: Color,

    pub hud_main: Color,
    pub hud_muted: Color,
    pub panel_bg: Color,
    pub overlay_bg: Color,
}

impl BiomePalette {
    pub fn from_id(id: BiomeId) -> Self {
        match id {
            // 1. Jade Sanctuary: тёмный резной камень, влажный мох, вода, нефритовая чешуя, алый лотос
            BiomeId::JadeSanctuary => Self {
                bg: Color::from_rgba(12, 19, 17, 255),
                tile_a: Color::from_rgba(20, 31, 27, 255),
                tile_b: Color::from_rgba(25, 39, 34, 255),
                ambient_light: Color::from_rgba(74, 102, 90, 255),
                shadow_tint: Color::from_rgba(4, 9, 8, 255),

                grid_line: Color::from_rgba(116, 178, 146, 54),
                grid_hot: Color::from_rgba(232, 196, 114, 220),

                obstacle_fill: Color::from_rgba(36, 48, 44, 255),
                obstacle_edge: Color::from_rgba(126, 172, 146, 235),
                obstacle_inner: Color::from_rgba(68, 128, 98, 110),

                player_head: Color::from_rgba(78, 214, 152, 255),
                player_tail: Color::from_rgba(24, 126, 98, 255),
                player_glow: Color::from_rgba(66, 196, 142, 46),

                p2_head: Color::from_rgba(118, 206, 236, 255),
                p2_tail: Color::from_rgba(44, 124, 158, 255),
                p2_glow: Color::from_rgba(92, 186, 224, 46),

                boost_head: Color::from_rgba(246, 218, 128, 255),
                boost_tail: Color::from_rgba(96, 214, 168, 255),
                boost_glow: Color::from_rgba(240, 206, 114, 54),

                ai_head: Color::from_rgba(154, 226, 196, 255),
                ai_tail: Color::from_rgba(48, 154, 142, 255),
                ai_glow: Color::from_rgba(124, 210, 182, 48),

                rival_head: Color::from_rgba(236, 144, 92, 255),
                rival_tail: Color::from_rgba(166, 62, 54, 255),
                rival_glow: Color::from_rgba(226, 122, 74, 48),

                apple: Color::from_rgba(234, 68, 78, 255),
                apple_leaf: Color::from_rgba(118, 204, 116, 255),
                bonus: Color::from_rgba(246, 204, 96, 255),
                bonus_core: Color::from_rgba(255, 248, 224, 250),
                laser: Color::from_rgba(246, 94, 72, 255),

                frame_portal_a: Color::from_rgba(84, 196, 154, 235),
                frame_portal_b: Color::from_rgba(236, 194, 108, 235),
                frame_solid: Color::from_rgba(218, 92, 82, 235),
                combo_accent: Color::from_rgba(244, 198, 98, 255),
                lantern_warm: Color::from_rgba(252, 198, 118, 255),

                hud_main: Color::from_rgba(236, 242, 234, 255),
                hud_muted: Color::from_rgba(148, 174, 160, 255),
                panel_bg: Color::from_rgba(14, 22, 19, 222),
                overlay_bg: Color::from_rgba(8, 14, 12, 204),
            },

            // 2. Kintsugi Ink: фактурная тёплая керамика/бумага, золотые трещины кинцуги, киноварная лаковая змейка
            BiomeId::KintsugiInk => Self {
                bg: Color::from_rgba(24, 20, 18, 255),
                tile_a: Color::from_rgba(36, 31, 27, 255),
                tile_b: Color::from_rgba(44, 38, 33, 255),
                ambient_light: Color::from_rgba(116, 102, 84, 255),
                shadow_tint: Color::from_rgba(9, 7, 6, 255),

                grid_line: Color::from_rgba(222, 182, 92, 52),
                grid_hot: Color::from_rgba(255, 220, 118, 235),

                obstacle_fill: Color::from_rgba(52, 44, 38, 255),
                obstacle_edge: Color::from_rgba(228, 186, 92, 242),
                obstacle_inner: Color::from_rgba(196, 144, 58, 96),

                player_head: Color::from_rgba(226, 74, 58, 255),
                player_tail: Color::from_rgba(138, 34, 32, 255),
                player_glow: Color::from_rgba(236, 172, 74, 48),

                p2_head: Color::from_rgba(242, 204, 108, 255),
                p2_tail: Color::from_rgba(162, 118, 46, 255),
                p2_glow: Color::from_rgba(236, 192, 96, 48),

                boost_head: Color::from_rgba(255, 222, 124, 255),
                boost_tail: Color::from_rgba(226, 86, 56, 255),
                boost_glow: Color::from_rgba(252, 204, 104, 56),

                ai_head: Color::from_rgba(196, 166, 232, 255),
                ai_tail: Color::from_rgba(112, 86, 152, 255),
                ai_glow: Color::from_rgba(182, 150, 218, 48),

                rival_head: Color::from_rgba(98, 168, 186, 255),
                rival_tail: Color::from_rgba(44, 92, 116, 255),
                rival_glow: Color::from_rgba(92, 158, 176, 46),

                apple: Color::from_rgba(248, 212, 104, 255),
                apple_leaf: Color::from_rgba(224, 88, 66, 255),
                bonus: Color::from_rgba(255, 232, 146, 255),
                bonus_core: Color::from_rgba(255, 252, 238, 250),
                laser: Color::from_rgba(248, 86, 62, 255),

                frame_portal_a: Color::from_rgba(232, 188, 88, 240),
                frame_portal_b: Color::from_rgba(228, 92, 72, 240),
                frame_solid: Color::from_rgba(218, 72, 58, 235),
                combo_accent: Color::from_rgba(252, 212, 104, 255),
                lantern_warm: Color::from_rgba(248, 196, 112, 255),

                hud_main: Color::from_rgba(246, 238, 224, 255),
                hud_muted: Color::from_rgba(184, 168, 144, 255),
                panel_bg: Color::from_rgba(28, 22, 19, 226),
                overlay_bg: Color::from_rgba(16, 12, 10, 206),
            },

            // 3. Obsidian Forge: сколотый базальт, дышащая магма, кованый металл с раскалённым ядром
            BiomeId::ObsidianForge => Self {
                bg: Color::from_rgba(17, 12, 13, 255),
                tile_a: Color::from_rgba(26, 20, 22, 255),
                tile_b: Color::from_rgba(33, 25, 27, 255),
                ambient_light: Color::from_rgba(104, 58, 46, 255),
                shadow_tint: Color::from_rgba(6, 4, 5, 255),

                grid_line: Color::from_rgba(234, 102, 48, 56),
                grid_hot: Color::from_rgba(255, 196, 84, 240),

                obstacle_fill: Color::from_rgba(40, 32, 34, 255),
                obstacle_edge: Color::from_rgba(236, 118, 56, 238),
                obstacle_inner: Color::from_rgba(212, 76, 36, 118),

                player_head: Color::from_rgba(246, 152, 68, 255),
                player_tail: Color::from_rgba(154, 56, 44, 255),
                player_glow: Color::from_rgba(246, 118, 48, 52),

                p2_head: Color::from_rgba(116, 196, 232, 255),
                p2_tail: Color::from_rgba(52, 102, 146, 255),
                p2_glow: Color::from_rgba(102, 182, 226, 48),

                boost_head: Color::from_rgba(255, 224, 126, 255),
                boost_tail: Color::from_rgba(244, 104, 44, 255),
                boost_glow: Color::from_rgba(255, 184, 76, 58),

                ai_head: Color::from_rgba(232, 182, 118, 255),
                ai_tail: Color::from_rgba(148, 86, 62, 255),
                ai_glow: Color::from_rgba(224, 154, 88, 48),

                rival_head: Color::from_rgba(118, 214, 196, 255),
                rival_tail: Color::from_rgba(38, 124, 128, 255),
                rival_glow: Color::from_rgba(88, 198, 182, 48),

                apple: Color::from_rgba(114, 232, 216, 255),
                apple_leaf: Color::from_rgba(255, 192, 86, 255),
                bonus: Color::from_rgba(255, 216, 102, 255),
                bonus_core: Color::from_rgba(255, 248, 222, 250),
                laser: Color::from_rgba(255, 76, 44, 255),

                frame_portal_a: Color::from_rgba(244, 118, 52, 240),
                frame_portal_b: Color::from_rgba(255, 198, 86, 240),
                frame_solid: Color::from_rgba(244, 68, 48, 238),
                combo_accent: Color::from_rgba(255, 206, 92, 255),
                lantern_warm: Color::from_rgba(255, 134, 62, 255),

                hud_main: Color::from_rgba(246, 234, 224, 255),
                hud_muted: Color::from_rgba(182, 146, 132, 255),
                panel_bg: Color::from_rgba(24, 16, 18, 226),
                overlay_bg: Color::from_rgba(12, 8, 9, 210),
            },

            // 4. Abyssal Biolume: глубоководная каустика, планктон, преломляющее полупрозрачное тело
            BiomeId::AbyssalBiolume => Self {
                bg: Color::from_rgba(6, 16, 26, 255),
                tile_a: Color::from_rgba(10, 26, 42, 255),
                tile_b: Color::from_rgba(14, 34, 54, 255),
                ambient_light: Color::from_rgba(44, 102, 138, 255),
                shadow_tint: Color::from_rgba(3, 8, 16, 255),

                grid_line: Color::from_rgba(68, 196, 224, 52),
                grid_hot: Color::from_rgba(148, 246, 255, 235),

                obstacle_fill: Color::from_rgba(18, 42, 66, 255),
                obstacle_edge: Color::from_rgba(88, 204, 232, 235),
                obstacle_inner: Color::from_rgba(58, 162, 198, 98),

                player_head: Color::from_rgba(86, 236, 224, 255),
                player_tail: Color::from_rgba(46, 118, 214, 255),
                player_glow: Color::from_rgba(72, 218, 232, 52),

                p2_head: Color::from_rgba(196, 148, 255, 255),
                p2_tail: Color::from_rgba(112, 74, 204, 255),
                p2_glow: Color::from_rgba(182, 132, 246, 50),

                boost_head: Color::from_rgba(198, 252, 255, 255),
                boost_tail: Color::from_rgba(68, 202, 244, 255),
                boost_glow: Color::from_rgba(154, 244, 255, 58),

                ai_head: Color::from_rgba(142, 236, 188, 255),
                ai_tail: Color::from_rgba(44, 152, 164, 255),
                ai_glow: Color::from_rgba(104, 224, 186, 48),

                rival_head: Color::from_rgba(248, 132, 114, 255),
                rival_tail: Color::from_rgba(184, 54, 102, 255),
                rival_glow: Color::from_rgba(242, 108, 108, 48),

                apple: Color::from_rgba(255, 118, 138, 255),
                apple_leaf: Color::from_rgba(112, 244, 212, 255),
                bonus: Color::from_rgba(252, 224, 116, 255),
                bonus_core: Color::from_rgba(255, 252, 236, 250),
                laser: Color::from_rgba(255, 92, 136, 255),

                frame_portal_a: Color::from_rgba(78, 228, 216, 238),
                frame_portal_b: Color::from_rgba(128, 168, 255, 238),
                frame_solid: Color::from_rgba(248, 98, 128, 235),
                combo_accent: Color::from_rgba(138, 246, 255, 255),
                lantern_warm: Color::from_rgba(92, 228, 232, 255),

                hud_main: Color::from_rgba(232, 246, 252, 255),
                hud_muted: Color::from_rgba(134, 178, 202, 255),
                panel_bg: Color::from_rgba(9, 20, 34, 224),
                overlay_bg: Color::from_rgba(5, 12, 22, 206),
            },

            // 5. Astral Clockwork: стеклянный пол над латунной астролябией, латунь/слоновая кость/сапфир
            BiomeId::AstralClockwork => Self {
                bg: Color::from_rgba(14, 16, 28, 255),
                tile_a: Color::from_rgba(22, 26, 44, 255),
                tile_b: Color::from_rgba(28, 33, 54, 255),
                ambient_light: Color::from_rgba(96, 98, 136, 255),
                shadow_tint: Color::from_rgba(6, 8, 16, 255),

                grid_line: Color::from_rgba(218, 184, 108, 52),
                grid_hot: Color::from_rgba(250, 224, 152, 238),

                obstacle_fill: Color::from_rgba(38, 42, 66, 255),
                obstacle_edge: Color::from_rgba(224, 188, 108, 240),
                obstacle_inner: Color::from_rgba(116, 156, 238, 104),

                player_head: Color::from_rgba(236, 202, 122, 255),
                player_tail: Color::from_rgba(88, 132, 218, 255),
                player_glow: Color::from_rgba(228, 192, 114, 50),

                p2_head: Color::from_rgba(132, 194, 250, 255),
                p2_tail: Color::from_rgba(74, 108, 208, 255),
                p2_glow: Color::from_rgba(122, 182, 244, 48),

                boost_head: Color::from_rgba(255, 242, 194, 255),
                boost_tail: Color::from_rgba(114, 172, 248, 255),
                boost_glow: Color::from_rgba(246, 222, 148, 56),

                ai_head: Color::from_rgba(176, 208, 250, 255),
                ai_tail: Color::from_rgba(92, 126, 204, 255),
                ai_glow: Color::from_rgba(154, 192, 244, 48),

                rival_head: Color::from_rgba(234, 124, 104, 255),
                rival_tail: Color::from_rgba(164, 64, 96, 255),
                rival_glow: Color::from_rgba(226, 108, 98, 48),

                apple: Color::from_rgba(118, 186, 255, 255),
                apple_leaf: Color::from_rgba(242, 208, 118, 255),
                bonus: Color::from_rgba(252, 224, 126, 255),
                bonus_core: Color::from_rgba(255, 252, 242, 252),
                laser: Color::from_rgba(244, 92, 126, 255),

                frame_portal_a: Color::from_rgba(228, 194, 112, 240),
                frame_portal_b: Color::from_rgba(116, 174, 248, 240),
                frame_solid: Color::from_rgba(232, 92, 118, 236),
                combo_accent: Color::from_rgba(248, 214, 126, 255),
                lantern_warm: Color::from_rgba(242, 206, 134, 255),

                hud_main: Color::from_rgba(244, 240, 228, 255),
                hud_muted: Color::from_rgba(164, 172, 198, 255),
                panel_bg: Color::from_rgba(18, 22, 38, 226),
                overlay_bg: Color::from_rgba(10, 12, 24, 208),
            },
        }
    }

    pub fn lerp(&self, other: &Self, t: f32) -> Self {
        Self {
            bg: lerp_color(self.bg, other.bg, t),
            tile_a: lerp_color(self.tile_a, other.tile_a, t),
            tile_b: lerp_color(self.tile_b, other.tile_b, t),
            ambient_light: lerp_color(self.ambient_light, other.ambient_light, t),
            shadow_tint: lerp_color(self.shadow_tint, other.shadow_tint, t),
            grid_line: lerp_color(self.grid_line, other.grid_line, t),
            grid_hot: lerp_color(self.grid_hot, other.grid_hot, t),
            obstacle_fill: lerp_color(self.obstacle_fill, other.obstacle_fill, t),
            obstacle_edge: lerp_color(self.obstacle_edge, other.obstacle_edge, t),
            obstacle_inner: lerp_color(self.obstacle_inner, other.obstacle_inner, t),
            player_head: lerp_color(self.player_head, other.player_head, t),
            player_tail: lerp_color(self.player_tail, other.player_tail, t),
            player_glow: lerp_color(self.player_glow, other.player_glow, t),
            p2_head: lerp_color(self.p2_head, other.p2_head, t),
            p2_tail: lerp_color(self.p2_tail, other.p2_tail, t),
            p2_glow: lerp_color(self.p2_glow, other.p2_glow, t),
            boost_head: lerp_color(self.boost_head, other.boost_head, t),
            boost_tail: lerp_color(self.boost_tail, other.boost_tail, t),
            boost_glow: lerp_color(self.boost_glow, other.boost_glow, t),
            ai_head: lerp_color(self.ai_head, other.ai_head, t),
            ai_tail: lerp_color(self.ai_tail, other.ai_tail, t),
            ai_glow: lerp_color(self.ai_glow, other.ai_glow, t),
            rival_head: lerp_color(self.rival_head, other.rival_head, t),
            rival_tail: lerp_color(self.rival_tail, other.rival_tail, t),
            rival_glow: lerp_color(self.rival_glow, other.rival_glow, t),
            apple: lerp_color(self.apple, other.apple, t),
            apple_leaf: lerp_color(self.apple_leaf, other.apple_leaf, t),
            bonus: lerp_color(self.bonus, other.bonus, t),
            bonus_core: lerp_color(self.bonus_core, other.bonus_core, t),
            laser: lerp_color(self.laser, other.laser, t),
            frame_portal_a: lerp_color(self.frame_portal_a, other.frame_portal_a, t),
            frame_portal_b: lerp_color(self.frame_portal_b, other.frame_portal_b, t),
            frame_solid: lerp_color(self.frame_solid, other.frame_solid, t),
            combo_accent: lerp_color(self.combo_accent, other.combo_accent, t),
            lantern_warm: lerp_color(self.lantern_warm, other.lantern_warm, t),
            hud_main: lerp_color(self.hud_main, other.hud_main, t),
            hud_muted: lerp_color(self.hud_muted, other.hud_muted, t),
            panel_bg: lerp_color(self.panel_bg, other.panel_bg, t),
            overlay_bg: lerp_color(self.overlay_bg, other.overlay_bg, t),
        }
    }
}

/// Возвращает переопределение цветов змейки (head, tail, glow) для разблокируемых скинов.
pub fn skin_colors(skin: SnakeSkin, pal: &BiomePalette) -> (Color, Color, Color) {
    match skin {
        SnakeSkin::BiomeNative => (pal.player_head, pal.player_tail, pal.player_glow),
        SnakeSkin::CinnabarKintsugi => (
            Color::from_rgba(232, 74, 58, 255),
            Color::from_rgba(228, 186, 92, 255),
            Color::from_rgba(242, 184, 86, 50),
        ),
        SnakeSkin::CrystalGlass => (
            Color::from_rgba(176, 242, 255, 255),
            Color::from_rgba(86, 168, 236, 255),
            Color::from_rgba(144, 228, 255, 56),
        ),
        SnakeSkin::ForgedEmber => (
            Color::from_rgba(255, 168, 72, 255),
            Color::from_rgba(92, 46, 44, 255),
            Color::from_rgba(255, 118, 48, 56),
        ),
        SnakeSkin::HolographicPrism => (
            Color::from_rgba(128, 246, 224, 255),
            Color::from_rgba(218, 142, 255, 255),
            Color::from_rgba(172, 212, 255, 58),
        ),
    }
}

#[derive(Clone, Debug)]
pub struct BiomeController {
    pub id: BiomeId,
    pub active: BiomePalette,
    target: BiomePalette,
    pub combo_heat: f32,
}

impl BiomeController {
    pub fn new(id: BiomeId) -> Self {
        let pal = BiomePalette::from_id(id);
        Self {
            id,
            active: pal,
            target: pal,
            combo_heat: 0.0,
        }
    }

    pub fn set_biome(&mut self, id: BiomeId) {
        self.id = id;
        self.target = BiomePalette::from_id(id);
    }

    pub fn update(&mut self, dt: f32, target_combo_heat: f32) {
        let blend = 1.0 - (-dt * 7.5).exp();
        self.active = self.active.lerp(&self.target, blend);

        let heat_blend = 1.0 - (-dt * 4.2).exp();
        self.combo_heat += (target_combo_heat.clamp(0.0, 1.0) - self.combo_heat) * heat_blend;
    }
}
