use macroquad::prelude::*;

use crate::types::{ThemeId, lerp_color};

#[derive(Clone, Copy, Debug)]
pub struct ThemePalette {
    pub bg: Color,
    pub tile_a: Color,
    pub tile_b: Color,
    pub ambient_light: Color,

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

    pub hud_main: Color,
    pub hud_muted: Color,
    pub overlay_bg: Color,
}

impl ThemePalette {
    pub fn from_id(id: ThemeId) -> Self {
        match id {
            ThemeId::CyberNeon => Self {
                bg: Color::from_rgba(12, 16, 24, 255),
                tile_a: Color::from_rgba(17, 23, 35, 255),
                tile_b: Color::from_rgba(22, 29, 43, 255),
                ambient_light: Color::from_rgba(58, 74, 108, 255),

                grid_line: Color::from_rgba(56, 189, 248, 56),
                grid_hot: Color::from_rgba(125, 211, 252, 235),

                obstacle_fill: Color::from_rgba(30, 40, 60, 255),
                obstacle_edge: Color::from_rgba(99, 125, 175, 230),
                obstacle_inner: Color::from_rgba(56, 189, 248, 72),

                player_head: Color::from_rgba(52, 211, 153, 255),
                player_tail: Color::from_rgba(13, 148, 136, 255),
                player_glow: Color::from_rgba(16, 185, 129, 34),

                p2_head: Color::from_rgba(56, 189, 248, 255),
                p2_tail: Color::from_rgba(99, 102, 241, 255),
                p2_glow: Color::from_rgba(56, 189, 248, 38),

                boost_head: Color::from_rgba(56, 189, 248, 255),
                boost_tail: Color::from_rgba(14, 116, 144, 255),
                boost_glow: Color::from_rgba(56, 189, 248, 44),

                ai_head: Color::from_rgba(192, 132, 252, 255),
                ai_tail: Color::from_rgba(56, 189, 248, 255),
                ai_glow: Color::from_rgba(167, 139, 250, 42),

                rival_head: Color::from_rgba(251, 146, 60, 255),
                rival_tail: Color::from_rgba(225, 29, 72, 255),
                rival_glow: Color::from_rgba(251, 146, 60, 38),

                apple: Color::from_rgba(244, 63, 94, 255),
                apple_leaf: Color::from_rgba(74, 222, 128, 255),
                bonus: Color::from_rgba(251, 191, 36, 255),
                bonus_core: Color::from_rgba(255, 251, 235, 245),
                laser: Color::from_rgba(255, 45, 85, 255),

                frame_portal_a: Color::from_rgba(45, 212, 191, 230),
                frame_portal_b: Color::from_rgba(56, 189, 248, 230),
                frame_solid: Color::from_rgba(244, 63, 94, 225),
                combo_accent: Color::from_rgba(251, 191, 36, 255),

                hud_main: Color::from_rgba(241, 245, 249, 255),
                hud_muted: Color::from_rgba(148, 163, 184, 255),
                overlay_bg: Color::from_rgba(10, 14, 22, 212),
            },
            ThemeId::Synthwave => Self {
                bg: Color::from_rgba(17, 10, 30, 255),
                tile_a: Color::from_rgba(24, 14, 42, 255),
                tile_b: Color::from_rgba(31, 18, 54, 255),
                ambient_light: Color::from_rgba(92, 48, 130, 255),

                grid_line: Color::from_rgba(232, 121, 249, 64),
                grid_hot: Color::from_rgba(34, 211, 238, 240),

                obstacle_fill: Color::from_rgba(44, 22, 74, 255),
                obstacle_edge: Color::from_rgba(244, 114, 182, 230),
                obstacle_inner: Color::from_rgba(34, 211, 238, 80),

                player_head: Color::from_rgba(34, 211, 238, 255),
                player_tail: Color::from_rgba(217, 70, 239, 255),
                player_glow: Color::from_rgba(217, 70, 239, 40),

                p2_head: Color::from_rgba(253, 224, 71, 255),
                p2_tail: Color::from_rgba(249, 115, 22, 255),
                p2_glow: Color::from_rgba(253, 224, 71, 42),

                boost_head: Color::from_rgba(253, 224, 71, 255),
                boost_tail: Color::from_rgba(244, 114, 182, 255),
                boost_glow: Color::from_rgba(253, 224, 71, 44),

                ai_head: Color::from_rgba(244, 114, 182, 255),
                ai_tail: Color::from_rgba(129, 140, 248, 255),
                ai_glow: Color::from_rgba(244, 114, 182, 42),

                rival_head: Color::from_rgba(253, 186, 116, 255),
                rival_tail: Color::from_rgba(244, 63, 94, 255),
                rival_glow: Color::from_rgba(251, 113, 133, 42),

                apple: Color::from_rgba(255, 86, 146, 255),
                apple_leaf: Color::from_rgba(34, 211, 238, 255),
                bonus: Color::from_rgba(253, 224, 71, 255),
                bonus_core: Color::from_rgba(255, 250, 230, 245),
                laser: Color::from_rgba(255, 62, 165, 255),

                frame_portal_a: Color::from_rgba(244, 114, 182, 235),
                frame_portal_b: Color::from_rgba(34, 211, 238, 235),
                frame_solid: Color::from_rgba(251, 113, 133, 230),
                combo_accent: Color::from_rgba(253, 224, 71, 255),

                hud_main: Color::from_rgba(252, 231, 243, 255),
                hud_muted: Color::from_rgba(196, 152, 218, 255),
                overlay_bg: Color::from_rgba(15, 8, 28, 216),
            },
            ThemeId::Matrix => Self {
                bg: Color::from_rgba(5, 13, 8, 255),
                tile_a: Color::from_rgba(8, 20, 12, 255),
                tile_b: Color::from_rgba(11, 26, 16, 255),
                ambient_light: Color::from_rgba(24, 88, 44, 255),

                grid_line: Color::from_rgba(34, 197, 94, 62),
                grid_hot: Color::from_rgba(187, 247, 208, 240),

                obstacle_fill: Color::from_rgba(14, 38, 22, 255),
                obstacle_edge: Color::from_rgba(74, 222, 128, 225),
                obstacle_inner: Color::from_rgba(34, 197, 94, 82),

                player_head: Color::from_rgba(134, 239, 172, 255),
                player_tail: Color::from_rgba(21, 128, 61, 255),
                player_glow: Color::from_rgba(34, 197, 94, 42),

                p2_head: Color::from_rgba(56, 189, 248, 255),
                p2_tail: Color::from_rgba(14, 116, 144, 255),
                p2_glow: Color::from_rgba(56, 189, 248, 42),

                boost_head: Color::from_rgba(220, 252, 231, 255),
                boost_tail: Color::from_rgba(34, 197, 94, 255),
                boost_glow: Color::from_rgba(134, 239, 172, 48),

                ai_head: Color::from_rgba(163, 230, 53, 255),
                ai_tail: Color::from_rgba(22, 163, 74, 255),
                ai_glow: Color::from_rgba(163, 230, 53, 42),

                rival_head: Color::from_rgba(250, 204, 21, 255),
                rival_tail: Color::from_rgba(101, 163, 13, 255),
                rival_glow: Color::from_rgba(250, 204, 21, 40),

                apple: Color::from_rgba(220, 252, 231, 255),
                apple_leaf: Color::from_rgba(74, 222, 128, 255),
                bonus: Color::from_rgba(190, 242, 100, 255),
                bonus_core: Color::from_rgba(247, 254, 231, 245),
                laser: Color::from_rgba(239, 68, 68, 255),

                frame_portal_a: Color::from_rgba(74, 222, 128, 230),
                frame_portal_b: Color::from_rgba(16, 185, 129, 230),
                frame_solid: Color::from_rgba(239, 68, 68, 225),
                combo_accent: Color::from_rgba(190, 242, 100, 255),

                hud_main: Color::from_rgba(220, 252, 231, 255),
                hud_muted: Color::from_rgba(110, 180, 130, 255),
                overlay_bg: Color::from_rgba(4, 11, 6, 218),
            },
            ThemeId::Gruvbox => Self {
                bg: Color::from_rgba(29, 32, 33, 255),
                tile_a: Color::from_rgba(38, 40, 39, 255),
                tile_b: Color::from_rgba(45, 47, 45, 255),
                ambient_light: Color::from_rgba(115, 102, 86, 255),

                grid_line: Color::from_rgba(215, 153, 33, 54),
                grid_hot: Color::from_rgba(250, 189, 47, 230),

                obstacle_fill: Color::from_rgba(60, 56, 54, 255),
                obstacle_edge: Color::from_rgba(168, 153, 132, 225),
                obstacle_inner: Color::from_rgba(215, 153, 33, 74),

                player_head: Color::from_rgba(184, 187, 38, 255),
                player_tail: Color::from_rgba(104, 157, 106, 255),
                player_glow: Color::from_rgba(142, 192, 124, 34),

                p2_head: Color::from_rgba(131, 165, 152, 255),
                p2_tail: Color::from_rgba(69, 133, 136, 255),
                p2_glow: Color::from_rgba(131, 165, 152, 42),

                boost_head: Color::from_rgba(131, 165, 152, 255),
                boost_tail: Color::from_rgba(69, 133, 136, 255),
                boost_glow: Color::from_rgba(131, 165, 152, 42),

                ai_head: Color::from_rgba(211, 134, 155, 255),
                ai_tail: Color::from_rgba(177, 98, 134, 255),
                ai_glow: Color::from_rgba(211, 134, 155, 40),

                rival_head: Color::from_rgba(254, 128, 25, 255),
                rival_tail: Color::from_rgba(204, 36, 29, 255),
                rival_glow: Color::from_rgba(254, 128, 25, 40),

                apple: Color::from_rgba(251, 73, 52, 255),
                apple_leaf: Color::from_rgba(184, 187, 38, 255),
                bonus: Color::from_rgba(250, 189, 47, 255),
                bonus_core: Color::from_rgba(251, 241, 199, 245),
                laser: Color::from_rgba(251, 73, 52, 255),

                frame_portal_a: Color::from_rgba(142, 192, 124, 230),
                frame_portal_b: Color::from_rgba(131, 165, 152, 230),
                frame_solid: Color::from_rgba(251, 73, 52, 230),
                combo_accent: Color::from_rgba(250, 189, 47, 255),

                hud_main: Color::from_rgba(235, 219, 178, 255),
                hud_muted: Color::from_rgba(168, 153, 132, 255),
                overlay_bg: Color::from_rgba(24, 26, 27, 218),
            },
            ThemeId::GameBoy => Self {
                bg: Color::from_rgba(12, 34, 14, 255),
                tile_a: Color::from_rgba(18, 48, 20, 255),
                tile_b: Color::from_rgba(24, 58, 26, 255),
                ambient_light: Color::from_rgba(88, 124, 48, 255),

                grid_line: Color::from_rgba(139, 172, 15, 62),
                grid_hot: Color::from_rgba(188, 214, 62, 235),

                obstacle_fill: Color::from_rgba(38, 78, 36, 255),
                obstacle_edge: Color::from_rgba(139, 172, 15, 235),
                obstacle_inner: Color::from_rgba(155, 188, 15, 84),

                player_head: Color::from_rgba(174, 206, 36, 255),
                player_tail: Color::from_rgba(104, 140, 24, 255),
                player_glow: Color::from_rgba(155, 188, 15, 38),

                p2_head: Color::from_rgba(232, 250, 148, 255),
                p2_tail: Color::from_rgba(139, 172, 15, 255),
                p2_glow: Color::from_rgba(232, 250, 148, 42),

                boost_head: Color::from_rgba(208, 232, 92, 255),
                boost_tail: Color::from_rgba(139, 172, 15, 255),
                boost_glow: Color::from_rgba(208, 232, 92, 42),

                ai_head: Color::from_rgba(196, 224, 72, 255),
                ai_tail: Color::from_rgba(84, 124, 34, 255),
                ai_glow: Color::from_rgba(155, 188, 15, 38),

                rival_head: Color::from_rgba(139, 172, 15, 255),
                rival_tail: Color::from_rgba(48, 98, 48, 255),
                rival_glow: Color::from_rgba(139, 172, 15, 34),

                apple: Color::from_rgba(216, 240, 112, 255),
                apple_leaf: Color::from_rgba(139, 172, 15, 255),
                bonus: Color::from_rgba(232, 250, 148, 255),
                bonus_core: Color::from_rgba(244, 255, 196, 245),
                laser: Color::from_rgba(244, 255, 196, 255),

                frame_portal_a: Color::from_rgba(155, 188, 15, 235),
                frame_portal_b: Color::from_rgba(188, 214, 62, 235),
                frame_solid: Color::from_rgba(139, 172, 15, 235),
                combo_accent: Color::from_rgba(224, 246, 128, 255),

                hud_main: Color::from_rgba(196, 224, 72, 255),
                hud_muted: Color::from_rgba(124, 160, 44, 255),
                overlay_bg: Color::from_rgba(10, 28, 12, 218),
            },
        }
    }

    pub fn lerp(&self, other: &Self, t: f32) -> Self {
        Self {
            bg: lerp_color(self.bg, other.bg, t),
            tile_a: lerp_color(self.tile_a, other.tile_a, t),
            tile_b: lerp_color(self.tile_b, other.tile_b, t),
            ambient_light: lerp_color(self.ambient_light, other.ambient_light, t),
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
            hud_main: lerp_color(self.hud_main, other.hud_main, t),
            hud_muted: lerp_color(self.hud_muted, other.hud_muted, t),
            overlay_bg: lerp_color(self.overlay_bg, other.overlay_bg, t),
        }
    }
}

#[derive(Clone, Debug)]
pub struct ThemeController {
    pub id: ThemeId,
    pub active: ThemePalette,
    target: ThemePalette,
    pub combo_heat: f32,
}

impl ThemeController {
    pub fn new(id: ThemeId) -> Self {
        let pal = ThemePalette::from_id(id);
        Self {
            id,
            active: pal,
            target: pal,
            combo_heat: 0.0,
        }
    }

    pub fn set_theme(&mut self, id: ThemeId) {
        self.id = id;
        self.target = ThemePalette::from_id(id);
    }

    pub fn update(&mut self, dt: f32, target_combo_heat: f32) {
        let blend = 1.0 - (-dt * 8.5).exp();
        self.active = self.active.lerp(&self.target, blend);

        let heat_blend = 1.0 - (-dt * 4.5).exp();
        self.combo_heat += (target_combo_heat.clamp(0.0, 1.0) - self.combo_heat) * heat_blend;
    }

    pub fn dynamic_bg(&self) -> Color {
        lerp_color(
            self.active.bg,
            self.active.combo_accent,
            self.combo_heat * 0.05,
        )
    }
}
