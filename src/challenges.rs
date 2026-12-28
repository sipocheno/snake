use crate::types::{BiomeId, GameMode, MapMode, RunStats, SpeedPreset, WallMode};

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum ChallengeGoal {
    ApplesInTime { apples: u32, max_secs: u32 },
    ApplesTarget { apples: u32 },
    SurviveAndApples { secs: u32, apples: u32 },
    NearMissCount { count: u32 },
    ReachScore { score: u32 },
    SurviveLasersMaxLoss { secs: u32, max_lost: u32 },
    WinVsAi,
    RogueliteWaveScore { wave: u32, score: u32 },
}

#[derive(Clone, Copy, Debug)]
pub struct ChallengeDef {
    pub id: u8,
    pub seed: u64,
    pub biome: BiomeId,
    pub base_mode: GameMode,
    pub map_mode: MapMode,
    pub wall_mode: WallMode,
    pub speed: SpeedPreset,
    pub lasers: bool,
    pub extra_lasers: u8,
    pub goal: ChallengeGoal,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum ChallengeStatus {
    InProgress,
    Completed,
    Failed,
}

pub const CHALLENGES: [ChallengeDef; 10] = [
    ChallengeDef {
        id: 0,
        seed: 0x1A01_5EED_0001,
        biome: BiomeId::JadeSanctuary,
        base_mode: GameMode::Solo,
        map_mode: MapMode::Open,
        wall_mode: WallMode::Portal,
        speed: SpeedPreset::Classic,
        lasers: false,
        extra_lasers: 0,
        goal: ChallengeGoal::ApplesInTime {
            apples: 15,
            max_secs: 42,
        },
    },
    ChallengeDef {
        id: 1,
        seed: 0x2B02_5EED_0002,
        biome: BiomeId::KintsugiInk,
        base_mode: GameMode::Solo,
        map_mode: MapMode::Obstacles,
        wall_mode: WallMode::Solid,
        speed: SpeedPreset::Classic,
        lasers: false,
        extra_lasers: 0,
        goal: ChallengeGoal::ApplesTarget { apples: 16 },
    },
    ChallengeDef {
        id: 2,
        seed: 0x3C03_5EED_0003,
        biome: BiomeId::ObsidianForge,
        base_mode: GameMode::Solo,
        map_mode: MapMode::Obstacles,
        wall_mode: WallMode::Portal,
        speed: SpeedPreset::Classic,
        lasers: true,
        extra_lasers: 1,
        goal: ChallengeGoal::SurviveAndApples {
            secs: 45,
            apples: 12,
        },
    },
    ChallengeDef {
        id: 3,
        seed: 0x4D04_5EED_0004,
        biome: BiomeId::ObsidianForge,
        base_mode: GameMode::Solo,
        map_mode: MapMode::Obstacles,
        wall_mode: WallMode::Solid,
        speed: SpeedPreset::Turbo,
        lasers: false,
        extra_lasers: 0,
        goal: ChallengeGoal::NearMissCount { count: 8 },
    },
    ChallengeDef {
        id: 4,
        seed: 0x5E05_5EED_0005,
        biome: BiomeId::AbyssalBiolume,
        base_mode: GameMode::Solo,
        map_mode: MapMode::WarpArena,
        wall_mode: WallMode::Portal,
        speed: SpeedPreset::Classic,
        lasers: false,
        extra_lasers: 0,
        goal: ChallengeGoal::ApplesTarget { apples: 20 },
    },
    ChallengeDef {
        id: 5,
        seed: 0x6F06_5EED_0006,
        biome: BiomeId::AstralClockwork,
        base_mode: GameMode::Solo,
        map_mode: MapMode::WarpArena,
        wall_mode: WallMode::Portal,
        speed: SpeedPreset::Turbo,
        lasers: true,
        extra_lasers: 0,
        goal: ChallengeGoal::ReachScore { score: 650 },
    },
    ChallengeDef {
        id: 6,
        seed: 0x7007_5EED_0007,
        biome: BiomeId::KintsugiInk,
        base_mode: GameMode::Solo,
        map_mode: MapMode::Open,
        wall_mode: WallMode::Solid,
        speed: SpeedPreset::Turbo,
        lasers: false,
        extra_lasers: 0,
        goal: ChallengeGoal::ReachScore { score: 900 },
    },
    ChallengeDef {
        id: 7,
        seed: 0x8108_5EED_0008,
        biome: BiomeId::ObsidianForge,
        base_mode: GameMode::Solo,
        map_mode: MapMode::Open,
        wall_mode: WallMode::Portal,
        speed: SpeedPreset::Classic,
        lasers: true,
        extra_lasers: 2,
        goal: ChallengeGoal::SurviveLasersMaxLoss {
            secs: 45,
            max_lost: 15,
        },
    },
    ChallengeDef {
        id: 8,
        seed: 0x9209_5EED_0009,
        biome: BiomeId::AbyssalBiolume,
        base_mode: GameMode::VsAi,
        map_mode: MapMode::WarpArena,
        wall_mode: WallMode::Portal,
        speed: SpeedPreset::Classic,
        lasers: false,
        extra_lasers: 0,
        goal: ChallengeGoal::WinVsAi,
    },
    ChallengeDef {
        id: 9,
        seed: 0xA30A_5EED_000A,
        biome: BiomeId::AstralClockwork,
        base_mode: GameMode::Roguelite,
        map_mode: MapMode::Obstacles,
        wall_mode: WallMode::Portal,
        speed: SpeedPreset::Classic,
        lasers: true,
        extra_lasers: 0,
        goal: ChallengeGoal::RogueliteWaveScore {
            wave: 3,
            score: 1200,
        },
    },
];

pub fn challenge_by_id(id: u8) -> &'static ChallengeDef {
    CHALLENGES.get(id as usize).unwrap_or(&CHALLENGES[0])
}

pub fn evaluate_challenge(
    def: &ChallengeDef,
    stats: &RunStats,
    score: u32,
    wave: u32,
    won_duel: bool,
) -> ChallengeStatus {
    match def.goal {
        ChallengeGoal::ApplesInTime { apples, max_secs } => {
            if stats.apples_eaten >= apples {
                ChallengeStatus::Completed
            } else if stats.elapsed > max_secs as f32 {
                ChallengeStatus::Failed
            } else {
                ChallengeStatus::InProgress
            }
        }
        ChallengeGoal::ApplesTarget { apples } => {
            if stats.apples_eaten >= apples {
                ChallengeStatus::Completed
            } else {
                ChallengeStatus::InProgress
            }
        }
        ChallengeGoal::SurviveAndApples { secs, apples } => {
            if stats.elapsed >= secs as f32 && stats.apples_eaten >= apples {
                ChallengeStatus::Completed
            } else {
                ChallengeStatus::InProgress
            }
        }
        ChallengeGoal::NearMissCount { count } => {
            if stats.near_misses >= count {
                ChallengeStatus::Completed
            } else {
                ChallengeStatus::InProgress
            }
        }
        ChallengeGoal::ReachScore { score: target } => {
            if score >= target {
                ChallengeStatus::Completed
            } else {
                ChallengeStatus::InProgress
            }
        }
        ChallengeGoal::SurviveLasersMaxLoss { secs, max_lost } => {
            if stats.segments_severed > max_lost {
                ChallengeStatus::Failed
            } else if stats.elapsed >= secs as f32 {
                ChallengeStatus::Completed
            } else {
                ChallengeStatus::InProgress
            }
        }
        ChallengeGoal::WinVsAi => {
            if won_duel {
                ChallengeStatus::Completed
            } else {
                ChallengeStatus::InProgress
            }
        }
        ChallengeGoal::RogueliteWaveScore {
            wave: target_wave,
            score: target_score,
        } => {
            if wave >= target_wave && score >= target_score {
                ChallengeStatus::Completed
            } else {
                ChallengeStatus::InProgress
            }
        }
    }
}

pub fn challenge_progress_hud(
    def: &ChallengeDef,
    stats: &RunStats,
    score: u32,
    wave: u32,
) -> String {
    match def.goal {
        ChallengeGoal::ApplesInTime { apples, max_secs } => {
            let rem = (max_secs as f32 - stats.elapsed).max(0.0);
            format!("{}/{apples} | {rem:.1}S", stats.apples_eaten)
        }
        ChallengeGoal::ApplesTarget { apples } => format!("APPLES {}/{apples}", stats.apples_eaten),
        ChallengeGoal::SurviveAndApples { secs, apples } => {
            format!(
                "{:.0}/{secs}S | {}/{apples}",
                stats.elapsed.min(secs as f32),
                stats.apples_eaten
            )
        }
        ChallengeGoal::NearMissCount { count } => format!("NEAR {}/{count}", stats.near_misses),
        ChallengeGoal::ReachScore { score: target } => format!("SCORE {score}/{target}"),
        ChallengeGoal::SurviveLasersMaxLoss { secs, max_lost } => {
            format!(
                "{:.0}/{secs}S | LOSS {}/{max_lost}",
                stats.elapsed.min(secs as f32),
                stats.segments_severed
            )
        }
        ChallengeGoal::WinVsAi => "DEFEAT AI".to_owned(),
        ChallengeGoal::RogueliteWaveScore {
            wave: tw,
            score: ts,
        } => format!("W{wave}/{tw} | {score}/{ts}"),
    }
}
