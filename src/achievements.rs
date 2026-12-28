use std::collections::BTreeSet;

use serde::{Deserialize, Serialize};

use crate::types::{GameMode, RunStats, SnakeSkin, SpeedPreset};

#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Debug, Serialize, Deserialize)]
pub enum AchievementId {
    FirstHarvest,
    ComboMaster,
    NearMissAce,
    LaserSurvivor,
    PortalDrifter,
    Perfectionist,
    ApexHunter,
    SynergyArchitect,
    BossSlayer,
    ChallengeSeeker,
    ChallengeMaster,
    DailyDevotee,
    SpeedDemon,
    ScoreLegend,
}

impl AchievementId {
    pub const ALL: [Self; 14] = [
        Self::FirstHarvest,
        Self::ComboMaster,
        Self::NearMissAce,
        Self::LaserSurvivor,
        Self::PortalDrifter,
        Self::Perfectionist,
        Self::ApexHunter,
        Self::SynergyArchitect,
        Self::BossSlayer,
        Self::ChallengeSeeker,
        Self::ChallengeMaster,
        Self::DailyDevotee,
        Self::SpeedDemon,
        Self::ScoreLegend,
    ];

    /// Возвращает скин змейки, который разблокируется этим достижением.
    pub const fn unlocks_skin(self) -> Option<SnakeSkin> {
        match self {
            Self::BossSlayer => Some(SnakeSkin::CinnabarKintsugi),
            Self::PortalDrifter => Some(SnakeSkin::CrystalGlass),
            Self::NearMissAce => Some(SnakeSkin::ForgedEmber),
            Self::Perfectionist => Some(SnakeSkin::HolographicPrism),
            _ => None,
        }
    }
}

pub const fn skin_unlock_requirement(skin: SnakeSkin) -> Option<AchievementId> {
    match skin {
        SnakeSkin::BiomeNative => None,
        SnakeSkin::CinnabarKintsugi => Some(AchievementId::BossSlayer),
        SnakeSkin::CrystalGlass => Some(AchievementId::PortalDrifter),
        SnakeSkin::ForgedEmber => Some(AchievementId::NearMissAce),
        SnakeSkin::HolographicPrism => Some(AchievementId::Perfectionist),
    }
}

pub fn is_skin_unlocked(skin: SnakeSkin, unlocked: &BTreeSet<AchievementId>) -> bool {
    match skin_unlock_requirement(skin) {
        None => true,
        Some(req) => unlocked.contains(&req),
    }
}

pub struct AchievementEvalCtx<'a> {
    pub stats: &'a RunStats,
    pub score: u32,
    pub game_mode: GameMode,
    pub speed_preset: SpeedPreset,
    pub ai_enabled: bool,
    pub synergies_count: usize,
    pub challenges_completed: usize,
    pub won_run: bool,
    pub full_board_clear: bool,
}

/// Проверяет условия всех 14 локальных достижений и возвращает список вновь открытых.
pub fn evaluate_achievements(
    ctx: &AchievementEvalCtx<'_>,
    unlocked: &mut BTreeSet<AchievementId>,
) -> Vec<AchievementId> {
    if ctx.game_mode.is_ai_spectator() {
        return Vec::new();
    }

    let mut newly = Vec::new();
    let mut grant = |id: AchievementId| {
        if unlocked.insert(id) {
            newly.push(id);
        }
    };

    if ctx.stats.apples_eaten >= 1 {
        grant(AchievementId::FirstHarvest);
    }
    if ctx.stats.max_combo >= 8 {
        grant(AchievementId::ComboMaster);
    }
    if !ctx.ai_enabled && ctx.stats.near_misses >= 10 {
        grant(AchievementId::NearMissAce);
    }
    if ctx.stats.laser_severs >= 1
        && ctx
            .stats
            .last_sever_elapsed
            .is_some_and(|t| ctx.stats.elapsed - t >= 10.0)
    {
        grant(AchievementId::LaserSurvivor);
    }
    if ctx.stats.portals_used >= 12 {
        grant(AchievementId::PortalDrifter);
    }
    if ctx.full_board_clear {
        grant(AchievementId::Perfectionist);
    }
    if !ctx.ai_enabled && ctx.game_mode == GameMode::VsAi && ctx.won_run {
        grant(AchievementId::ApexHunter);
    }
    if ctx.game_mode == GameMode::Roguelite && ctx.synergies_count >= 2 {
        grant(AchievementId::SynergyArchitect);
    }
    if ctx.stats.bosses_cleared >= 1 {
        grant(AchievementId::BossSlayer);
    }
    if ctx.challenges_completed >= 3 {
        grant(AchievementId::ChallengeSeeker);
    }
    if ctx.challenges_completed >= 10 {
        grant(AchievementId::ChallengeMaster);
    }
    if ctx.game_mode == GameMode::Daily && ctx.score >= 300 {
        grant(AchievementId::DailyDevotee);
    }
    if !ctx.ai_enabled && ctx.speed_preset == SpeedPreset::Turbo && ctx.score >= 500 {
        grant(AchievementId::SpeedDemon);
    }
    if !ctx.ai_enabled && ctx.score >= 2500 {
        grant(AchievementId::ScoreLegend);
    }

    newly
}
