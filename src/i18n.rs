use crate::achievements::AchievementId;
use crate::types::{
    BiomeId, GameMode, Lang, MapMode, MatchOutcome, PerkKind, PerkRarity, PowerUpKind, SnakeSkin,
    SpeedPreset, SynergyKind, WallMode,
};

pub const fn on_off(lang: Lang, val: bool) -> &'static str {
    match (lang, val) {
        (Lang::En, true) => "ON",
        (Lang::En, false) => "OFF",
        (Lang::Ru, true) => "ВКЛ",
        (Lang::Ru, false) => "ВЫКЛ",
    }
}

pub const fn biome_name(lang: Lang, b: BiomeId) -> &'static str {
    match (lang, b) {
        (Lang::En, BiomeId::JadeSanctuary) => "Jade Sanctuary",
        (Lang::En, BiomeId::KintsugiInk) => "Kintsugi Ink",
        (Lang::En, BiomeId::ObsidianForge) => "Obsidian Forge",
        (Lang::En, BiomeId::AbyssalBiolume) => "Abyssal Biolume",
        (Lang::En, BiomeId::AstralClockwork) => "Astral Clockwork",
        (Lang::Ru, BiomeId::JadeSanctuary) => "Нефритовый сад",
        (Lang::Ru, BiomeId::KintsugiInk) => "Тушь и Кинцуги",
        (Lang::Ru, BiomeId::ObsidianForge) => "Обсидиановая кузня",
        (Lang::Ru, BiomeId::AbyssalBiolume) => "Биолюминесцентная бездна",
        (Lang::Ru, BiomeId::AstralClockwork) => "Астральный механизм",
    }
}

pub const fn skin_name(lang: Lang, s: SnakeSkin) -> &'static str {
    match (lang, s) {
        (Lang::En, SnakeSkin::BiomeNative) => "Biome Native",
        (Lang::En, SnakeSkin::CinnabarKintsugi) => "Cinnabar Kintsugi",
        (Lang::En, SnakeSkin::CrystalGlass) => "Crystal Glass",
        (Lang::En, SnakeSkin::ForgedEmber) => "Forged Ember",
        (Lang::En, SnakeSkin::HolographicPrism) => "Holographic Prism",
        (Lang::Ru, SnakeSkin::BiomeNative) => "Стиль биома",
        (Lang::Ru, SnakeSkin::CinnabarKintsugi) => "Киноварь и Кинцуги",
        (Lang::Ru, SnakeSkin::CrystalGlass) => "Кристальное стекло",
        (Lang::Ru, SnakeSkin::ForgedEmber) => "Кованый жар",
        (Lang::Ru, SnakeSkin::HolographicPrism) => "Голографический призматик",
    }
}

pub const fn game_mode_label(lang: Lang, m: GameMode) -> &'static str {
    match (lang, m) {
        (Lang::En, GameMode::Solo) => "SOLO",
        (Lang::En, GameMode::Roguelite) => "ROGUELITE",
        (Lang::En, GameMode::VsAi) => "PLAYER VS AI",
        (Lang::En, GameMode::Local2P) => "2P LOCAL",
        (Lang::En, GameMode::Daily) => "DAILY",
        (Lang::En, GameMode::Challenge) => "CHALLENGE",
        (Lang::En, GameMode::AiSpectator) => "AI VS AI BENCHMARK",
        (Lang::Ru, GameMode::Solo) => "СОЛО",
        (Lang::Ru, GameMode::Roguelite) => "РОГАЛИК",
        (Lang::Ru, GameMode::VsAi) => "ИГРОК ПРОТИВ ИИ",
        (Lang::Ru, GameMode::Local2P) => "2 ИГРОКА",
        (Lang::Ru, GameMode::Daily) => "ВЫЗОВ ДНЯ",
        (Lang::Ru, GameMode::Challenge) => "ИСПЫТАНИЕ",
        (Lang::Ru, GameMode::AiSpectator) => "ИИ ПРОТИВ ИИ",
    }
}

pub const fn map_mode_label(lang: Lang, m: MapMode) -> &'static str {
    match (lang, m) {
        (Lang::En, MapMode::Open) => "Open Grid",
        (Lang::En, MapMode::Obstacles) => "2x2 Stone Labyrinth",
        (Lang::En, MapMode::WarpArena) => "Portals + Boost Pads",
        (Lang::Ru, MapMode::Open) => "Открытое поле",
        (Lang::Ru, MapMode::Obstacles) => "Каменный лабиринт 2x2",
        (Lang::Ru, MapMode::WarpArena) => "Порталы и буст-плиты",
    }
}

pub const fn wall_mode_label(lang: Lang, w: WallMode) -> &'static str {
    match (lang, w) {
        (Lang::En, WallMode::Portal) => "Wrap Borders",
        (Lang::En, WallMode::Solid) => "Solid Walls",
        (Lang::Ru, WallMode::Portal) => "Сквозные края",
        (Lang::Ru, WallMode::Solid) => "Твёрдые стены",
    }
}

pub const fn speed_label(lang: Lang, s: SpeedPreset) -> &'static str {
    match (lang, s) {
        (Lang::En, SpeedPreset::Chill) => "Chill",
        (Lang::En, SpeedPreset::Classic) => "Classic",
        (Lang::En, SpeedPreset::Turbo) => "Turbo",
        (Lang::Ru, SpeedPreset::Chill) => "Спокойно",
        (Lang::Ru, SpeedPreset::Classic) => "Классика",
        (Lang::Ru, SpeedPreset::Turbo) => "Турбо",
    }
}

pub const fn powerup_label(lang: Lang, p: PowerUpKind) -> &'static str {
    match (lang, p) {
        (Lang::En, PowerUpKind::SlowMo) => "SLOW-MO",
        (Lang::En, PowerUpKind::Phase) => "PHASE",
        (Lang::En, PowerUpKind::Scissors) => "SCISSORS",
        (Lang::En, PowerUpKind::Magnet) => "MAGNET",
        (Lang::Ru, PowerUpKind::SlowMo) => "ЗАМЕДЛЕНИЕ",
        (Lang::Ru, PowerUpKind::Phase) => "ФАЗА",
        (Lang::Ru, PowerUpKind::Scissors) => "НОЖНИЦЫ",
        (Lang::Ru, PowerUpKind::Magnet) => "МАГНИТ",
    }
}

pub const fn rarity_label(lang: Lang, r: PerkRarity) -> &'static str {
    match (lang, r) {
        (Lang::En, PerkRarity::Common) => "COMMON",
        (Lang::En, PerkRarity::Rare) => "RARE",
        (Lang::En, PerkRarity::Corrupted) => "CORRUPTED",
        (Lang::Ru, PerkRarity::Common) => "ОБЫЧНЫЙ",
        (Lang::Ru, PerkRarity::Rare) => "РЕДКИЙ",
        (Lang::Ru, PerkRarity::Corrupted) => "ИСКАЖЁННЫЙ",
    }
}

pub const fn perk_title(lang: Lang, p: PerkKind) -> &'static str {
    match (lang, p) {
        (Lang::En, PerkKind::Slipstream) => "Slipstream",
        (Lang::En, PerkKind::AdrenalineDrift) => "Adrenaline Drift",
        (Lang::En, PerkKind::TurboPads) => "Turbo Pads",
        (Lang::En, PerkKind::RazorEdge) => "Razor Edge",
        (Lang::En, PerkKind::SurgicalBlade) => "Surgical Blade",
        (Lang::En, PerkKind::CompactCoil) => "Compact Coil",
        (Lang::En, PerkKind::TailBounty) => "Tail Bounty",
        (Lang::En, PerkKind::GhostCore) => "Ghost Core",
        (Lang::En, PerkKind::LaserGrid) => "Laser Hazard",
        (Lang::En, PerkKind::PhaseReflex) => "Phase Reflex",
        (Lang::En, PerkKind::PrismShield) => "Prism Shield",
        (Lang::En, PerkKind::HyperFlow) => "Hyper Flow",
        (Lang::En, PerkKind::Overclock) => "Overclock",
        (Lang::En, PerkKind::MagnetPulse) => "Magnet Pulse",
        (Lang::En, PerkKind::GoldenHarvest) => "Golden Harvest",
        (Lang::En, PerkKind::ArenaCompression) => "Shrink Zone",
        (Lang::En, PerkKind::PowerSurge) => "Power Surge",
        (Lang::En, PerkKind::BloodContract) => "Blood Contract",

        (Lang::Ru, PerkKind::Slipstream) => "Воздушный поток",
        (Lang::Ru, PerkKind::AdrenalineDrift) => "Дрифт адреналина",
        (Lang::Ru, PerkKind::TurboPads) => "Турбо-плиты",
        (Lang::Ru, PerkKind::RazorEdge) => "На острие",
        (Lang::Ru, PerkKind::SurgicalBlade) => "Скальпель",
        (Lang::Ru, PerkKind::CompactCoil) => "Сжатая пружина",
        (Lang::Ru, PerkKind::TailBounty) => "Цена хвоста",
        (Lang::Ru, PerkKind::GhostCore) => "Ядро фазы",
        (Lang::Ru, PerkKind::LaserGrid) => "Лазерная сеть",
        (Lang::Ru, PerkKind::PhaseReflex) => "Рефлекс фазы",
        (Lang::Ru, PerkKind::PrismShield) => "Призменный щит",
        (Lang::Ru, PerkKind::HyperFlow) => "Гиперпоток",
        (Lang::Ru, PerkKind::Overclock) => "Разгон",
        (Lang::Ru, PerkKind::MagnetPulse) => "Магнитный пульс",
        (Lang::Ru, PerkKind::GoldenHarvest) => "Золотой урожай",
        (Lang::Ru, PerkKind::ArenaCompression) => "Сжатие арены",
        (Lang::Ru, PerkKind::PowerSurge) => "Всплеск бафов",
        (Lang::Ru, PerkKind::BloodContract) => "Контракт риска",
    }
}

pub const fn perk_reward(lang: Lang, p: PerkKind) -> &'static str {
    match (lang, p) {
        (Lang::En, PerkKind::Slipstream) => "2x Near-Miss +15% pts",
        (Lang::En, PerkKind::AdrenalineDrift) => "+30% Boost score & flow",
        (Lang::En, PerkKind::TurboPads) => "+2 Boost pads, 2.5x pts",
        (Lang::En, PerkKind::RazorEdge) => "Near-Miss +1.4s Phase",
        (Lang::En, PerkKind::SurgicalBlade) => "Trim -4 tail, +110 pts",
        (Lang::En, PerkKind::CompactCoil) => "+35% pts if len <= 16",
        (Lang::En, PerkKind::TailBounty) => "Scissors give +25/seg",
        (Lang::En, PerkKind::GhostCore) => "+25% buffs, +3s Phase",
        (Lang::En, PerkKind::LaserGrid) => "+30% pts, +130 bonus",
        (Lang::En, PerkKind::PhaseReflex) => "+2s Phase on buff/sever",
        (Lang::En, PerkKind::PrismShield) => "Block 2 laser cuts +20%",
        (Lang::En, PerkKind::HyperFlow) => "+2.2s combo, +15% pts",
        (Lang::En, PerkKind::Overclock) => "+45% combo score",
        (Lang::En, PerkKind::MagnetPulse) => "+3 Magnet range, +4s Mag",
        (Lang::En, PerkKind::GoldenHarvest) => "Gold fruit every 3 apples",
        (Lang::En, PerkKind::ArenaCompression) => "+50% pts, trim -3 tail",
        (Lang::En, PerkKind::PowerSurge) => "+45% buffs, +30% dur",
        (Lang::En, PerkKind::BloodContract) => "+75% pts, +200 bonus",

        (Lang::Ru, PerkKind::Slipstream) => "2x На волоске, +15% очк",
        (Lang::Ru, PerkKind::AdrenalineDrift) => "+30% очк в бусте",
        (Lang::Ru, PerkKind::TurboPads) => "+2 буст-плиты, 2.5x очк",
        (Lang::Ru, PerkKind::RazorEdge) => "На волоске даёт 1.4с Фазы",
        (Lang::Ru, PerkKind::SurgicalBlade) => "Срез -4 хвоста, +110 очк",
        (Lang::Ru, PerkKind::CompactCoil) => "+35% очк при длине <= 16",
        (Lang::Ru, PerkKind::TailBounty) => "Ножницы: +25 за сегмент",
        (Lang::Ru, PerkKind::GhostCore) => "+25% бафы, +3с Фазы",
        (Lang::Ru, PerkKind::LaserGrid) => "+30% очк, +130 бонус",
        (Lang::Ru, PerkKind::PhaseReflex) => "+2с Фазы при бафе/срезе",
        (Lang::Ru, PerkKind::PrismShield) => "Щит на 2 лазера, +20% очк",
        (Lang::Ru, PerkKind::HyperFlow) => "+2.2с комбо, +15% очк",
        (Lang::Ru, PerkKind::Overclock) => "+45% к очкам комбо",
        (Lang::Ru, PerkKind::MagnetPulse) => "+3 радиус и +4с Магнита",
        (Lang::Ru, PerkKind::GoldenHarvest) => "Золотой плод каждые 3 ябл",
        (Lang::Ru, PerkKind::ArenaCompression) => "+50% очк, срез -3 хвоста",
        (Lang::Ru, PerkKind::PowerSurge) => "+45% бафов, +30% длит",
        (Lang::Ru, PerkKind::BloodContract) => "+75% очк, +200 бонус",
    }
}

pub const fn perk_risk(lang: Lang, p: PerkKind) -> &'static str {
    match (lang, p) {
        (Lang::En, PerkKind::Slipstream) => "Risk: +6% speed",
        (Lang::En, PerkKind::AdrenalineDrift) => "Risk: +10% speed",
        (Lang::En, PerkKind::TurboPads) => "Risk: faster flow lanes",
        (Lang::En, PerkKind::RazorEdge) => "Risk: +1 laser barrier",
        (Lang::En, PerkKind::SurgicalBlade) => "Risk: -15% bonus TTL",
        (Lang::En, PerkKind::CompactCoil) => "Risk: +5% speed",
        (Lang::En, PerkKind::TailBounty) => "Risk: +2 stone blocks",
        (Lang::En, PerkKind::GhostCore) => "Risk: +6% speed, -TTL",
        (Lang::En, PerkKind::LaserGrid) => "Risk: +1 laser barrier",
        (Lang::En, PerkKind::PhaseReflex) => "Risk: +8% speed",
        (Lang::En, PerkKind::PrismShield) => "Risk: +1 laser, +8% spd",
        (Lang::En, PerkKind::HyperFlow) => "Risk: +8% speed",
        (Lang::En, PerkKind::Overclock) => "Risk: +14% speed",
        (Lang::En, PerkKind::MagnetPulse) => "Risk: +2 stone blocks",
        (Lang::En, PerkKind::GoldenHarvest) => "Risk: -18% bonus TTL",
        (Lang::En, PerkKind::ArenaCompression) => "Risk: arena shrinks",
        (Lang::En, PerkKind::PowerSurge) => "Risk: +2 stone blocks",
        (Lang::En, PerkKind::BloodContract) => "Risk: +18% spd, +1 laser",

        (Lang::Ru, PerkKind::Slipstream) => "Риск: +6% скорость",
        (Lang::Ru, PerkKind::AdrenalineDrift) => "Риск: +10% скорость",
        (Lang::Ru, PerkKind::TurboPads) => "Риск: быстрые коридоры",
        (Lang::Ru, PerkKind::RazorEdge) => "Риск: +1 лазерный луч",
        (Lang::Ru, PerkKind::SurgicalBlade) => "Риск: -15% время бонуса",
        (Lang::Ru, PerkKind::CompactCoil) => "Риск: +5% скорость",
        (Lang::Ru, PerkKind::TailBounty) => "Риск: +2 блока стен",
        (Lang::Ru, PerkKind::GhostCore) => "Риск: +6% скор, -время",
        (Lang::Ru, PerkKind::LaserGrid) => "Риск: +1 лазерный луч",
        (Lang::Ru, PerkKind::PhaseReflex) => "Риск: +8% скорость",
        (Lang::Ru, PerkKind::PrismShield) => "Риск: +1 лазер, +8% скор",
        (Lang::Ru, PerkKind::HyperFlow) => "Риск: +8% скорость",
        (Lang::Ru, PerkKind::Overclock) => "Риск: +14% скорость",
        (Lang::Ru, PerkKind::MagnetPulse) => "Риск: +2 блока стен",
        (Lang::Ru, PerkKind::GoldenHarvest) => "Риск: -18% время бонуса",
        (Lang::Ru, PerkKind::ArenaCompression) => "Риск: сужение арены",
        (Lang::Ru, PerkKind::PowerSurge) => "Риск: +2 блока стен",
        (Lang::Ru, PerkKind::BloodContract) => "Риск: +18% скор, +лазер",
    }
}

pub const fn synergy_title(lang: Lang, s: SynergyKind) -> &'static str {
    match (lang, s) {
        (Lang::En, SynergyKind::Overdrive) => "SYNERGY: OVERDRIVE!",
        (Lang::En, SynergyKind::PrismPhase) => "SYNERGY: PRISM PHASE!",
        (Lang::En, SynergyKind::Singularity) => "SYNERGY: SINGULARITY!",
        (Lang::En, SynergyKind::SpectralChain) => "SYNERGY: SPECTRAL CHAIN!",
        (Lang::En, SynergyKind::VelocityVortex) => "SYNERGY: VELOCITY VORTEX!",
        (Lang::En, SynergyKind::RazorHarvest) => "SYNERGY: RAZOR HARVEST!",
        (Lang::En, SynergyKind::MagneticGreed) => "SYNERGY: MAGNETIC GREED!",
        (Lang::Ru, SynergyKind::Overdrive) => "СИНЕРГИЯ: ОВЕРДРАЙВ!",
        (Lang::Ru, SynergyKind::PrismPhase) => "СИНЕРГИЯ: ПРИЗМА ФАЗЫ!",
        (Lang::Ru, SynergyKind::Singularity) => "СИНЕРГИЯ: СИНГУЛЯРНОСТЬ!",
        (Lang::Ru, SynergyKind::SpectralChain) => "СИНЕРГИЯ: СПЕКТР-ЦЕПЬ!",
        (Lang::Ru, SynergyKind::VelocityVortex) => "СИНЕРГИЯ: ВИХРЬ СКОРОСТИ!",
        (Lang::Ru, SynergyKind::RazorHarvest) => "СИНЕРГИЯ: ЖАТВА КЛИНКА!",
        (Lang::Ru, SynergyKind::MagneticGreed) => "СИНЕРГИЯ: МАГНИТ АЛЧНОСТИ!",
    }
}

pub const fn challenge_info(lang: Lang, id: u8) -> (&'static str, &'static str) {
    match (lang, id) {
        (Lang::En, 0) => ("Jade Sprint", "Eat 15 apples within 42s"),
        (Lang::En, 1) => ("Stone Labyrinth", "Eat 16 apples in 2x2 solid walls"),
        (Lang::En, 2) => ("Forge Crucible", "Survive 45s & eat 12 apples in lasers"),
        (Lang::En, 3) => ("Edge Dancer", "Perform 8 Near-Misses on Turbo"),
        (Lang::En, 4) => ("Abyssal Drift", "Eat 20 apples in Portal Warp Arena"),
        (Lang::En, 5) => ("Clockwork Rush", "Reach 650 score on Turbo Warp"),
        (Lang::En, 6) => ("Golden Brush", "Reach 900 score with Solid Walls"),
        (Lang::En, 7) => ("Laser Surgeon", "Survive 45s (lose <= 15 tail segs)"),
        (Lang::En, 8) => ("Mirror Duel", "Defeat the adaptive AI in Warp Arena"),
        (Lang::En, 9) => ("Astral Ascent", "Roguelite: Wave 3 & 1200 score"),

        (Lang::Ru, 0) => ("Нефритовый спринт", "Соберите 15 плодов за 42с"),
        (Lang::Ru, 1) => ("Каменный лабиринт", "16 плодов среди стен 2x2"),
        (Lang::Ru, 2) => ("Горнило кузни", "Выжить 45с и съесть 12 плодов в лазерах"),
        (Lang::Ru, 3) => ("Танец на грани", "8 приёмов На волоске на Турбо"),
        (Lang::Ru, 4) => ("Дрейф бездны", "20 плодов на арене с порталами"),
        (Lang::Ru, 5) => ("Часовой рывок", "Набрать 650 очков на Турбо-порталах"),
        (Lang::Ru, 6) => ("Золотой штрих", "Набрать 900 очков с твёрдыми стенами"),
        (Lang::Ru, 7) => ("Хирург лазеров", "Выжить 45с (потеря <= 15 сегментов)"),
        (Lang::Ru, 8) => ("Зеркальная дуэль", "Победить адаптивный ИИ на порталах"),
        (Lang::Ru, 9) => ("Астральный подъём", "Рогалик: 3 волна и 1200 очков"),
        _ => ("Challenge", "Complete objective"),
    }
}

pub const fn achievement_info(lang: Lang, id: AchievementId) -> (&'static str, &'static str) {
    match (lang, id) {
        (Lang::En, AchievementId::FirstHarvest) => ("First Harvest", "Eat your first fruit"),
        (Lang::En, AchievementId::ComboMaster) => ("Combo Virtuoso", "Reach an X8 combo chain"),
        (Lang::En, AchievementId::NearMissAce) => {
            ("Razor Ace", "10 Near-Misses in one run (Unlocks Ember)")
        }
        (Lang::En, AchievementId::LaserSurvivor) => {
            ("Tail Reborn", "Survive 10s after a laser tail cut")
        }
        (Lang::En, AchievementId::PortalDrifter) => (
            "Portal Drifter",
            "Use 12 portals in one run (Unlocks Glass)",
        ),
        (Lang::En, AchievementId::Perfectionist) => (
            "Sanctuary Complete",
            "Fill 100% of the arena (Unlocks Prism)",
        ),
        (Lang::En, AchievementId::ApexHunter) => ("Apex Hunter", "Beat the adaptive AI in VS AI"),
        (Lang::En, AchievementId::SynergyArchitect) => {
            ("Synergy Architect", "Trigger 2 synergies in Roguelite")
        }
        (Lang::En, AchievementId::BossSlayer) => {
            ("Guardian Breaker", "Survive Wave 5 Boss (Unlocks Kintsugi)")
        }
        (Lang::En, AchievementId::ChallengeSeeker) => ("Trial Seeker", "Complete 3 Challenges"),
        (Lang::En, AchievementId::ChallengeMaster) => {
            ("Grand Master", "Complete all 10 Challenges")
        }
        (Lang::En, AchievementId::DailyDevotee) => ("Daily Ritual", "Score 300+ in Daily Run"),
        (Lang::En, AchievementId::SpeedDemon) => ("Velocity Sage", "Score 500+ on Turbo speed"),
        (Lang::En, AchievementId::ScoreLegend) => ("Living Legend", "Reach 2500 score manually"),

        (Lang::Ru, AchievementId::FirstHarvest) => ("Первый плод", "Съешьте свой первый плод"),
        (Lang::Ru, AchievementId::ComboMaster) => ("Виртуоз комбо", "Достигните серии X8"),
        (Lang::Ru, AchievementId::NearMissAce) => {
            ("Мастер грани", "10 На волоске за забег (Открывает Жар)")
        }
        (Lang::Ru, AchievementId::LaserSurvivor) => {
            ("Хвост отброшен", "Выживите 10с после лазерного среза")
        }
        (Lang::Ru, AchievementId::PortalDrifter) => (
            "Странник порталов",
            "12 порталов за забег (Открывает Стекло)",
        ),
        (Lang::Ru, AchievementId::Perfectionist) => {
            ("Абсолют арены", "Заполните 100% поля (Открывает Призму)")
        }
        (Lang::Ru, AchievementId::ApexHunter) => ("Охотник на ИИ", "Обыграйте ИИ в дуэли"),
        (Lang::Ru, AchievementId::SynergyArchitect) => {
            ("Архитектор билда", "Соберите 2 синергии в Рогалике")
        }
        (Lang::Ru, AchievementId::BossSlayer) => {
            ("Победитель Стража", "Пройдите босса 5-й волны (Кинцуги)")
        }
        (Lang::Ru, AchievementId::ChallengeSeeker) => ("Испытатель", "Пройдите 3 испытания"),
        (Lang::Ru, AchievementId::ChallengeMaster) => ("Грандмастер", "Пройдите все 10 испытаний"),
        (Lang::Ru, AchievementId::DailyDevotee) => ("Ритуал дня", "300+ очков в Вызове дня"),
        (Lang::Ru, AchievementId::SpeedDemon) => ("Повелитель скорости", "500+ очков на Турбо"),
        (Lang::Ru, AchievementId::ScoreLegend) => ("Легенда", "2500+ очков без автопилота"),
    }
}

pub const fn outcome_title(
    lang: Lang,
    outcome: Option<MatchOutcome>,
    spectator: bool,
) -> &'static str {
    if spectator {
        return match (lang, outcome) {
            (Lang::En, Some(MatchOutcome::PlayerWinRivalCrash | MatchOutcome::ScoreWinPlayer)) => {
                "AI-1 WINS"
            }
            (Lang::En, Some(MatchOutcome::AiWinPlayerCrash | MatchOutcome::ScoreWinAi)) => {
                "AI-2 WINS"
            }
            (Lang::En, Some(MatchOutcome::DrawHeadOn | MatchOutcome::ScoreDraw)) => "AI DRAW",
            (Lang::Ru, Some(MatchOutcome::PlayerWinRivalCrash | MatchOutcome::ScoreWinPlayer)) => {
                "ПОБЕДА ИИ-1"
            }
            (Lang::Ru, Some(MatchOutcome::AiWinPlayerCrash | MatchOutcome::ScoreWinAi)) => {
                "ПОБЕДА ИИ-2"
            }
            (Lang::Ru, Some(MatchOutcome::DrawHeadOn | MatchOutcome::ScoreDraw)) => "НИЧЬЯ ИИ",
            (Lang::En, _) => "BENCHMARK DONE",
            (Lang::Ru, _) => "МАТЧ ЗАВЕРШЁН",
        };
    }
    match (lang, outcome) {
        (Lang::En, Some(MatchOutcome::SoloWin)) => "PERFECT SANCTUARY",
        (Lang::En, Some(MatchOutcome::ChallengeWin)) => "CHALLENGE CLEARED",
        (Lang::En, Some(MatchOutcome::ChallengeFail)) => "CHALLENGE FAILED",
        (Lang::En, Some(MatchOutcome::PlayerWinRivalCrash)) => "VICTORY",
        (Lang::En, Some(MatchOutcome::P1WinP2Crash | MatchOutcome::ScoreWinP1)) => "P1 WINS",
        (Lang::En, Some(MatchOutcome::P2WinP1Crash | MatchOutcome::ScoreWinP2)) => "P2 WINS",
        (Lang::En, Some(MatchOutcome::ScoreWinPlayer)) => "WIN BY SCORE",
        (Lang::En, Some(MatchOutcome::AiWinPlayerCrash | MatchOutcome::ScoreWinAi)) => "AI WINS",
        (Lang::En, Some(MatchOutcome::DrawHeadOn | MatchOutcome::ScoreDraw)) => "DRAW",
        (Lang::En, _) => "RUN ENDED",

        (Lang::Ru, Some(MatchOutcome::SoloWin)) => "ИДЕАЛЬНАЯ ПОБЕДА",
        (Lang::Ru, Some(MatchOutcome::ChallengeWin)) => "ИСПЫТАНИЕ ПРОЙДЕНО",
        (Lang::Ru, Some(MatchOutcome::ChallengeFail)) => "ИСПЫТАНИЕ ПРОВАЛЕНО",
        (Lang::Ru, Some(MatchOutcome::PlayerWinRivalCrash)) => "ПОБЕДА",
        (Lang::Ru, Some(MatchOutcome::P1WinP2Crash | MatchOutcome::ScoreWinP1)) => {
            "ИГРОК 1 ПОБЕДИЛ"
        }
        (Lang::Ru, Some(MatchOutcome::P2WinP1Crash | MatchOutcome::ScoreWinP2)) => {
            "ИГРОК 2 ПОБЕДИЛ"
        }
        (Lang::Ru, Some(MatchOutcome::ScoreWinPlayer)) => "ПОБЕДА ПО ОЧКАМ",
        (Lang::Ru, Some(MatchOutcome::AiWinPlayerCrash | MatchOutcome::ScoreWinAi)) => "ИИ ПОБЕДИЛ",
        (Lang::Ru, Some(MatchOutcome::DrawHeadOn | MatchOutcome::ScoreDraw)) => "НИЧЬЯ",
        (Lang::Ru, _) => "ЗАБЕГ ОКОНЧЕН",
    }
}

pub const fn help_sections(lang: Lang) -> &'static [(&'static str, &'static str)] {
    match lang {
        Lang::En => &[
            (
                "CONTROLS",
                "WASD / Arrows Move | Shift Boost | P Pause | F11 Fullscreen",
            ),
            (
                "2P LOCAL",
                "P1: WASD + Left Shift  |  P2: Arrows + Right Shift",
            ),
            (
                "BUFFS",
                "Slow-Mo (Time) | Phase (Ghost) | Scissors (-5) | Magnet",
            ),
            (
                "BOOST PADS",
                "Ride with chevron flow for +10 score & burst speed",
            ),
            (
                "NEAR-MISS",
                "Boost past walls/lasers/rivals: +6 pts & extend combo",
            ),
            (
                "LASER CUT",
                "Head hit is lethal; body hit severs tail instead of unfair death",
            ),
            (
                "PORTALS",
                "Paired A / B vortices teleport seamlessly across the arena",
            ),
            (
                "ROGUELITE",
                "18 perks, 7 synergies, Reroll, Wave 3 events & Wave 5 Bosses",
            ),
        ],
        Lang::Ru => &[
            (
                "УПРАВЛЕНИЕ",
                "WASD / Стрелки ход | Shift буст | P пауза | F11 экран",
            ),
            ("2 ИГРОКА", "P1: WASD + LShift  |  P2: Стрелки + RShift"),
            ("БАФЫ", "Замедление | Фаза (сквозь) | Ножницы (-5) | Магнит"),
            (
                "БУСТ-ПЛИТЫ",
                "Въезд по шевронам даёт +10 очков и рывок скорости",
            ),
            (
                "НА ВОЛОСКЕ",
                "Буст вплотную к стене/лазеру: +6 очков и продление комбо",
            ),
            (
                "ЛАЗЕРНЫЙ СРЕЗ",
                "Удар головой смертелен; удар по хвосту лишь отсекает его",
            ),
            (
                "ПОРТАЛЫ",
                "Парные вихри A / B мгновенно переносят сквозь арену",
            ),
            (
                "РОГАЛИК",
                "18 перков, 7 синергий, Reroll, ивенты (3в) и Боссы (5в)",
            ),
        ],
    }
}

pub fn t(lang: Lang, key: &str) -> &'static str {
    match (lang, key) {
        (Lang::En, "title") => "SERPENT SANCTUARY",
        (Lang::Ru, "title") => "СВЯТИЛИЩЕ ЗМЕИ",
        (Lang::En, "subtitle") => "TACTILE 2.5D ARCADE",
        (Lang::Ru, "subtitle") => "ТАКТИЛЬНАЯ 2.5D АРКАДА",
        (Lang::En, "play") => "PLAY",
        (Lang::Ru, "play") => "ИГРАТЬ",
        (Lang::En, "daily") => "DAILY",
        (Lang::Ru, "daily") => "ВЫЗОВ ДНЯ",
        (Lang::En, "challenges") => "CHALLENGES",
        (Lang::Ru, "challenges") => "ИСПЫТАНИЯ",
        (Lang::En, "custom_run") => "CUSTOM RUN",
        (Lang::Ru, "custom_run") => "СВОЙ ЗАБЕГ",
        (Lang::En, "records") => "RECORDS",
        (Lang::Ru, "records") => "РЕКОРДЫ",
        (Lang::En, "how_to_play") => "HOW TO PLAY",
        (Lang::Ru, "how_to_play") => "СПРАВКА",
        (Lang::En, "settings") => "SETTINGS",
        (Lang::Ru, "settings") => "НАСТРОЙКИ",
        (Lang::En, "quit") => "QUIT",
        (Lang::Ru, "quit") => "ВЫХОД",
        (Lang::En, "start_run") => "START RUN",
        (Lang::Ru, "start_run") => "НАЧАТЬ ЗАБЕГ",
        (Lang::En, "watch_replay") => "WATCH REPLAY",
        (Lang::Ru, "watch_replay") => "СМОТР РЕПЛЕЯ",
        (Lang::En, "copy_code") => "COPY CODE",
        (Lang::Ru, "copy_code") => "КОД РЕПЛЕЯ",
        (Lang::En, "paste_code") => "PASTE CODE",
        (Lang::Ru, "paste_code") => "ВСТАВИТЬ КОД",
        (Lang::En, "paused") => "PAUSED",
        (Lang::Ru, "paused") => "ПАУЗА",
        (Lang::En, "ready") => "READY",
        (Lang::Ru, "ready") => "СТАРТ",
        (Lang::En, "resume") => "RESUME",
        (Lang::Ru, "resume") => "ПРОДОЛЖИТЬ",
        (Lang::En, "restart") => "RESTART",
        (Lang::Ru, "restart") => "ЗАНОВО",
        (Lang::En, "menu") => "MAIN MENU",
        (Lang::Ru, "menu") => "ГЛАВНОЕ МЕНЮ",
        (Lang::En, "retry") => "PLAY AGAIN",
        (Lang::Ru, "retry") => "ЕЩЁ РАЗ",
        (Lang::En, "back") => "BACK",
        (Lang::Ru, "back") => "НАЗАД",
        (Lang::En, "score") => "SCORE",
        (Lang::Ru, "score") => "СЧЁТ",
        (Lang::En, "best") => "BEST",
        (Lang::Ru, "best") => "РЕК",
        (Lang::En, "reroll") => "REROLL [R] (-2 TAIL / -15%)",
        (Lang::Ru, "reroll") => "ОБНОВИТЬ [R] (-2 ХВОСТ / -15%)",
        (Lang::En, "pick_perk_hint") => "ARROWS / 1-3 TO PICK | [R] REROLL",
        (Lang::Ru, "pick_perk_hint") => "СТРЕЛКИ / 1-3 ВЫБОР | [R] ОБНОВИТЬ",
        (Lang::En, "synergy_hint") => "+ SYNERGY",
        (Lang::Ru, "synergy_hint") => "+ СИНЕРГИЯ",
        (Lang::En, "watch") => "WATCH",
        (Lang::Ru, "watch") => "СМОТР",
        (Lang::En, "race") => "GHOST",
        (Lang::Ru, "race") => "ГОНКА",
        (Lang::En, "tab_scores") => "SCORES",
        (Lang::Ru, "tab_scores") => "РЕКОРДЫ",
        (Lang::En, "tab_achievements") => "ACHIEVEMENTS",
        (Lang::Ru, "tab_achievements") => "ДОСТИЖЕНИЯ",
        (Lang::En, "tab_skins") => "SKINS",
        (Lang::Ru, "tab_skins") => "СКИНЫ",
        (Lang::En, "no_records") => "No saved runs yet",
        (Lang::Ru, "no_records") => "Пока нет сохранённых забегов",
        (Lang::En, "equipped") => "EQUIPPED",
        (Lang::Ru, "equipped") => "ВЫБРАНО",
        (Lang::En, "equip") => "EQUIP",
        (Lang::Ru, "equip") => "НАДЕТЬ",
        (Lang::En, "locked") => "LOCKED",
        (Lang::Ru, "locked") => "ЗАКРЫТО",
        (Lang::En, "done") => "CLEARED",
        (Lang::Ru, "done") => "ПРОЙДЕНО",
        (Lang::En, "code_copied") => "Replay code copied to clipboard!",
        (Lang::Ru, "code_copied") => "Код реплея скопирован в буфер!",
        (Lang::En, "code_pasted") => "Replay loaded!",
        (Lang::Ru, "code_pasted") => "Реплей загружен!",
        (Lang::En, "code_fail") => "No valid replay code in clipboard",
        (Lang::Ru, "code_fail") => "В буфере нет корректного кода реплея",
        (Lang::En, "no_replay") => "No replay available",
        (Lang::Ru, "no_replay") => "Нет доступного реплея",
        (Lang::En, "auto_paused") => "Paused (Window unfocused)",
        (Lang::Ru, "auto_paused") => "Пауза (окно неактивно)",
        (Lang::En, "tail_severed") => "TAIL SEVERED!",
        (Lang::Ru, "tail_severed") => "ХВОСТ ОТСЕЧЁН!",
        (Lang::En, "shield_blocked") => "PRISM SHIELD!",
        (Lang::Ru, "shield_blocked") => "ЩИТ ПРИЗМЫ!",
        (Lang::En, "boss_sweep") => "BOSS: LASER SWEEP!",
        (Lang::Ru, "boss_sweep") => "БОСС: ЛАЗЕРНАЯ МЕТЛА!",
        (Lang::En, "boss_guardian") => "BOSS: ARENA GUARDIAN!",
        (Lang::Ru, "boss_guardian") => "БОСС: СТРАЖ АРЕНЫ!",
        (Lang::En, "boss_cleared") => "BOSS CLEARED! +RELIC",
        (Lang::Ru, "boss_cleared") => "БОСС ПОВЕРЖЕН! +РЕЛИКВИЯ",
        (Lang::En, "event_pulse") => "EVENT: PULSE STRIKE",
        (Lang::Ru, "event_pulse") => "ИВЕНТ: ИМПУЛЬС АРЕНЫ",
        (Lang::En, "event_drone") => "EVENT: HUNTER DRONE",
        (Lang::Ru, "event_drone") => "ИВЕНТ: ДРОН-ОХОТНИК",
        (Lang::En, "near_miss") => "NEAR MISS",
        (Lang::Ru, "near_miss") => "НА ВОЛОСКЕ",
        (Lang::En, "boost_pad") => "BOOST",
        (Lang::Ru, "boost_pad") => "РЫВОК",
        (Lang::En, "ach_unlocked") => "ACHIEVEMENT:",
        (Lang::Ru, "ach_unlocked") => "ДОСТИЖЕНИЕ:",
        (Lang::En, "chart_title") => "Score (Emerald) / Speed (Amber)",
        (Lang::Ru, "chart_title") => "Очки (Изумруд) / Скорость (Янтарь)",
        (Lang::En, "not_enough") => "Not enough data",
        (Lang::Ru, "not_enough") => "Мало данных",

        // Settings labels
        (Lang::En, "sfx_vol") => "SFX Volume",
        (Lang::Ru, "sfx_vol") => "Громкость SFX",
        (Lang::En, "mus_vol") => "Music Volume",
        (Lang::Ru, "mus_vol") => "Громкость музыки",
        (Lang::En, "bloom_int") => "Bloom Intensity",
        (Lang::Ru, "bloom_int") => "Сила Bloom",
        (Lang::En, "shake_int") => "Screen Shake",
        (Lang::Ru, "shake_int") => "Тряска экрана",
        (Lang::En, "bg_bright") => "Backdrop Light",
        (Lang::Ru, "bg_bright") => "Яркость фона",
        (Lang::En, "grid_alpha") => "Grid Opacity",
        (Lang::Ru, "grid_alpha") => "Яркость сетки",
        (Lang::En, "lighting_opt") => "2D SDF Lighting",
        (Lang::Ru, "lighting_opt") => "2D SDF Свет",
        (Lang::En, "postfx_opt") => "Post-Processing",
        (Lang::Ru, "postfx_opt") => "Постпроцесс",
        (Lang::En, "reduced_motion") => "Reduced Motion",
        (Lang::Ru, "reduced_motion") => "Мягкое движение",
        (Lang::En, "ghost_opt") => "Record Ghost",
        (Lang::Ru, "ghost_opt") => "Призрак рекорда",
        (Lang::En, "ghost_seed") => "Same Ghost Map",
        (Lang::Ru, "ghost_seed") => "Карта призрака",
        (Lang::En, "lang_opt") => "Language",
        (Lang::Ru, "lang_opt") => "Язык",

        // Custom Run labels
        (Lang::En, "opt_mode") => "Mode",
        (Lang::Ru, "opt_mode") => "Режим",
        (Lang::En, "opt_biome") => "World / Biome",
        (Lang::Ru, "opt_biome") => "Мир / Биом",
        (Lang::En, "opt_map") => "Arena Layout",
        (Lang::Ru, "opt_map") => "Карта арены",
        (Lang::En, "opt_walls") => "Borders",
        (Lang::Ru, "opt_walls") => "Границы",
        (Lang::En, "opt_speed") => "Speed",
        (Lang::Ru, "opt_speed") => "Скорость",
        (Lang::En, "opt_lasers") => "Laser Barriers",
        (Lang::Ru, "opt_lasers") => "Лазерные лучи",
        (Lang::En, "opt_ai") => "Autopilot (Adaptive)",
        (Lang::Ru, "opt_ai") => "Автопилот (Адаптивный)",
        (Lang::En, "opt_skin") => "Serpent Skin",
        (Lang::Ru, "opt_skin") => "Скин змейки",
        _ => "",
    }
}
