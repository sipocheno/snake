use crate::types::{
    GameMode, Lang, MapMode, MatchOutcome, PerkKind, PerkRarity, PowerUpKind, SpeedPreset,
    SynergyKind, WallMode,
};

pub const fn on_off(lang: Lang, val: bool) -> &'static str {
    match (lang, val) {
        (Lang::En, true) => "ON",
        (Lang::En, false) => "OFF",
        (Lang::Ru, true) => "ВКЛ",
        (Lang::Ru, false) => "ВЫКЛ",
    }
}

pub const fn game_mode_label(lang: Lang, m: GameMode) -> &'static str {
    match (lang, m) {
        (Lang::En, GameMode::Solo) => "SOLO",
        (Lang::En, GameMode::VsAi) => "PLAYER VS AI",
        (Lang::En, GameMode::Local2P) => "2P LOCAL",
        (Lang::En, GameMode::Roguelite) => "ROGUELITE",
        (Lang::En, GameMode::Daily) => "DAILY CHALLENGE",
        (Lang::En, GameMode::AiSpectator) => "AI VS AI BENCHMARK",
        (Lang::Ru, GameMode::Solo) => "СОЛО",
        (Lang::Ru, GameMode::VsAi) => "ИГРОК ПРОТИВ ИИ",
        (Lang::Ru, GameMode::Local2P) => "2 ИГРОКА",
        (Lang::Ru, GameMode::Roguelite) => "РОГАЛИК",
        (Lang::Ru, GameMode::Daily) => "ВЫЗОВ ДНЯ",
        (Lang::Ru, GameMode::AiSpectator) => "ИИ ПРОТИВ ИИ",
    }
}

pub const fn map_mode_label(lang: Lang, m: MapMode) -> &'static str {
    match (lang, m) {
        (Lang::En, MapMode::Open) => "OPEN GRID",
        (Lang::En, MapMode::Obstacles) => "PROCEDURAL WALLS",
        (Lang::En, MapMode::WarpArena) => "WALLS + PORTALS",
        (Lang::Ru, MapMode::Open) => "ОТКРЫТОЕ ПОЛЕ",
        (Lang::Ru, MapMode::Obstacles) => "СТЕНЫ-ЛАБИРИНТ",
        (Lang::Ru, MapMode::WarpArena) => "СТЕНЫ + ПОРТАЛЫ",
    }
}

pub const fn wall_mode_label(lang: Lang, w: WallMode) -> &'static str {
    match (lang, w) {
        (Lang::En, WallMode::Portal) => "PORTAL (WRAP)",
        (Lang::En, WallMode::Solid) => "SOLID WALLS",
        (Lang::Ru, WallMode::Portal) => "ПОРТАЛ (СКВОЗЬ)",
        (Lang::Ru, WallMode::Solid) => "ТВЕРДЫЕ СТЕНЫ",
    }
}

pub const fn speed_label(lang: Lang, s: SpeedPreset) -> &'static str {
    match (lang, s) {
        (Lang::En, SpeedPreset::Chill) => "CHILL",
        (Lang::En, SpeedPreset::Classic) => "CLASSIC",
        (Lang::En, SpeedPreset::Turbo) => "TURBO",
        (Lang::Ru, SpeedPreset::Chill) => "СПОКОЙНО",
        (Lang::Ru, SpeedPreset::Classic) => "КЛАССИКА",
        (Lang::Ru, SpeedPreset::Turbo) => "ТУРБО",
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
        (Lang::Ru, PerkRarity::Corrupted) => "ИСКАЖЕННЫЙ",
    }
}

pub const fn perk_title(lang: Lang, p: PerkKind) -> &'static str {
    match (lang, p) {
        (Lang::En, PerkKind::ComboExtender) => "HYPER FLOW",
        (Lang::En, PerkKind::OverclockScore) => "OVERCLOCK",
        (Lang::En, PerkKind::PowerSurge) => "POWER SURGE",
        (Lang::En, PerkKind::LaserGrid) => "LASER HAZARD",
        (Lang::En, PerkKind::ArenaCompression) => "SHRINK ZONE",
        (Lang::En, PerkKind::PhaseMaster) => "GHOST CORE",
        (Lang::Ru, PerkKind::ComboExtender) => "ГИПЕРПОТОК",
        (Lang::Ru, PerkKind::OverclockScore) => "РАЗГОН",
        (Lang::Ru, PerkKind::PowerSurge) => "ВСПЛЕСК БАФОВ",
        (Lang::Ru, PerkKind::LaserGrid) => "ЛАЗЕРНАЯ СЕТЬ",
        (Lang::Ru, PerkKind::ArenaCompression) => "СЖАТИЕ АРЕНЫ",
        (Lang::Ru, PerkKind::PhaseMaster) => "ЯДРО ФАЗЫ",
    }
}

pub const fn perk_reward(lang: Lang, p: PerkKind) -> &'static str {
    match (lang, p) {
        (Lang::En, PerkKind::ComboExtender) => "+2.2S COMBO +15% PTS",
        (Lang::En, PerkKind::OverclockScore) => "+45% COMBO POINTS",
        (Lang::En, PerkKind::PowerSurge) => "+45% BUFFS +30% DUR",
        (Lang::En, PerkKind::LaserGrid) => "+30% PTS +120 BONUS",
        (Lang::En, PerkKind::ArenaCompression) => "+50% PTS TRIM -3",
        (Lang::En, PerkKind::PhaseMaster) => "+25% BUFFS +3S PHASE",
        (Lang::Ru, PerkKind::ComboExtender) => "+2.2С КОМБО +15% ОЧК",
        (Lang::Ru, PerkKind::OverclockScore) => "+45% К ОЧКАМ КОМБО",
        (Lang::Ru, PerkKind::PowerSurge) => "+45% БАФОВ +30% ДЛИТ",
        (Lang::Ru, PerkKind::LaserGrid) => "+30% ОЧК +120 БОНУС",
        (Lang::Ru, PerkKind::ArenaCompression) => "+50% ОЧК СРЕЗ -3",
        (Lang::Ru, PerkKind::PhaseMaster) => "+25% БАФЫ +3С ФАЗЫ",
    }
}

pub const fn perk_risk(lang: Lang, p: PerkKind) -> &'static str {
    match (lang, p) {
        (Lang::En, PerkKind::ComboExtender) => "RISK: +8% SPEED",
        (Lang::En, PerkKind::OverclockScore) => "RISK: +14% SPEED",
        (Lang::En, PerkKind::PowerSurge) => "RISK: +2 WALL BLOCKS",
        (Lang::En, PerkKind::LaserGrid) => "RISK: +LASER BARRIER",
        (Lang::En, PerkKind::ArenaCompression) => "RISK: ARENA SHRINKS",
        (Lang::En, PerkKind::PhaseMaster) => "RISK: +6% SPD -TTL",
        (Lang::Ru, PerkKind::ComboExtender) => "РИСК: +8% СКОРОСТЬ",
        (Lang::Ru, PerkKind::OverclockScore) => "РИСК: +14% СКОРОСТЬ",
        (Lang::Ru, PerkKind::PowerSurge) => "РИСК: +2 БЛОКА СТЕН",
        (Lang::Ru, PerkKind::LaserGrid) => "РИСК: +ЛАЗЕРНЫЙ ЛУЧ",
        (Lang::Ru, PerkKind::ArenaCompression) => "РИСК: СУЖЕНИЕ АРЕНЫ",
        (Lang::Ru, PerkKind::PhaseMaster) => "РИСК: +6% СКОР -ВРЕМЯ",
    }
}

pub const fn synergy_title(lang: Lang, s: SynergyKind) -> &'static str {
    match (lang, s) {
        (Lang::En, SynergyKind::Overdrive) => "SYNERGY: OVERDRIVE!",
        (Lang::En, SynergyKind::PrismPhase) => "SYNERGY: PRISM PHASE!",
        (Lang::En, SynergyKind::Singularity) => "SYNERGY: SINGULARITY!",
        (Lang::En, SynergyKind::SpectralChain) => "SYNERGY: SPECTRAL!",
        (Lang::Ru, SynergyKind::Overdrive) => "СИНЕРГИЯ: ОВЕРДРАЙВ!",
        (Lang::Ru, SynergyKind::PrismPhase) => "СИНЕРГИЯ: ПРИЗМА ФАЗЫ!",
        (Lang::Ru, SynergyKind::Singularity) => "СИНЕРГИЯ: СИНГУЛЯРНОСТЬ!",
        (Lang::Ru, SynergyKind::SpectralChain) => "СИНЕРГИЯ: СПЕКТР-ЦЕПЬ!",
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
                "AI-1 WINS!"
            }
            (Lang::En, Some(MatchOutcome::AiWinPlayerCrash | MatchOutcome::ScoreWinAi)) => {
                "AI-2 WINS!"
            }
            (Lang::En, Some(MatchOutcome::DrawHeadOn | MatchOutcome::ScoreDraw)) => "AI DRAW!",
            (Lang::Ru, Some(MatchOutcome::PlayerWinRivalCrash | MatchOutcome::ScoreWinPlayer)) => {
                "ПОБЕДА ИИ-1!"
            }
            (Lang::Ru, Some(MatchOutcome::AiWinPlayerCrash | MatchOutcome::ScoreWinAi)) => {
                "ПОБЕДА ИИ-2!"
            }
            (Lang::Ru, Some(MatchOutcome::DrawHeadOn | MatchOutcome::ScoreDraw)) => "НИЧЬЯ ИИ!",
            (Lang::En, _) => "BENCHMARK DONE",
            (Lang::Ru, _) => "МАТЧ ЗАВЕРШЕН",
        };
    }
    match (lang, outcome) {
        (Lang::En, Some(MatchOutcome::SoloWin)) => "PERFECT VICTORY!",
        (Lang::En, Some(MatchOutcome::PlayerWinRivalCrash)) => "YOU WIN!",
        (Lang::En, Some(MatchOutcome::P1WinP2Crash | MatchOutcome::ScoreWinP1)) => "P1 WINS!",
        (Lang::En, Some(MatchOutcome::P2WinP1Crash | MatchOutcome::ScoreWinP2)) => "P2 WINS!",
        (Lang::En, Some(MatchOutcome::ScoreWinPlayer)) => "WIN BY SCORE!",
        (Lang::En, Some(MatchOutcome::AiWinPlayerCrash | MatchOutcome::ScoreWinAi)) => "AI WINS!",
        (Lang::En, Some(MatchOutcome::DrawHeadOn | MatchOutcome::ScoreDraw)) => "DRAW!",
        (Lang::En, _) => "GAME OVER",
        (Lang::Ru, Some(MatchOutcome::SoloWin)) => "ИДЕАЛЬНАЯ ПОБЕДА!",
        (Lang::Ru, Some(MatchOutcome::PlayerWinRivalCrash)) => "ПОБЕДА!",
        (Lang::Ru, Some(MatchOutcome::P1WinP2Crash | MatchOutcome::ScoreWinP1)) => {
            "ИГРОК 1 ПОБЕДИЛ!"
        }
        (Lang::Ru, Some(MatchOutcome::P2WinP1Crash | MatchOutcome::ScoreWinP2)) => {
            "ИГРОК 2 ПОБЕДИЛ!"
        }
        (Lang::Ru, Some(MatchOutcome::ScoreWinPlayer)) => "ПОБЕДА ПО ОЧКАМ!",
        (Lang::Ru, Some(MatchOutcome::AiWinPlayerCrash | MatchOutcome::ScoreWinAi)) => {
            "ИИ ПОБЕДИЛ!"
        }
        (Lang::Ru, Some(MatchOutcome::DrawHeadOn | MatchOutcome::ScoreDraw)) => "НИЧЬЯ!",
        (Lang::Ru, _) => "КОНЕЦ ИГРЫ",
    }
}

pub const fn near_miss_popup(lang: Lang) -> &'static str {
    match lang {
        Lang::En => "NEAR MISS +5",
        Lang::Ru => "НА ВОЛОСКЕ +5",
    }
}

pub const fn boost_pad_popup(lang: Lang) -> &'static str {
    match lang {
        Lang::En => "BOOST +10",
        Lang::Ru => "УСКОРЕНИЕ +10",
    }
}

pub const fn event_pulse_label(lang: Lang) -> &'static str {
    match lang {
        Lang::En => "EVENT: PULSE STRIKE!",
        Lang::Ru => "ИВЕНТ: ИМПУЛЬС АРЕНЫ!",
    }
}

pub const fn event_drone_label(lang: Lang) -> &'static str {
    match lang {
        Lang::En => "EVENT: HUNTER DRONE!",
        Lang::Ru => "ИВЕНТ: ДРОН-ОХОТНИК!",
    }
}

/// Строки встроенной справки `HOW TO PLAY`.
pub const fn help_sections(lang: Lang) -> &'static [(&'static str, &'static str)] {
    match lang {
        Lang::En => &[
            (
                "CONTROLS",
                "WASD/ARROWS MOVE | SHIFT BOOST | P PAUSE | F11 FULL",
            ),
            ("2P LOCAL", "P1: WASD + LSHIFT  |  P2: ARROWS + RSHIFT"),
            (
                "BUFFS",
                "SLOW-MO (TIME) | PHASE (GHOST) | SCISSORS (-5) | MAGNET",
            ),
            (
                "BOOST PADS",
                "ONE-WAY ARROWS: RIDE WITH FLOW FOR +10 AND SPEED",
            ),
            (
                "NEAR-MISS",
                "BOOST PAST WALLS/LASERS/RIVALS: +5 AND COMBO EXTEND",
            ),
            ("PORTALS", "MATCHING A/B VORTEX PAIRS TELEPORT INSTANTLY"),
            (
                "ROGUELITE",
                "PERKS EVERY 6 APPLES | PAIR SYNERGIES | WAVE 3 EVENTS",
            ),
            ("SYNERGIES", "FLW+OVC | LSR+PHS | SRG+SHK | FLW+PHS"),
        ],
        Lang::Ru => &[
            (
                "УПРАВЛЕНИЕ",
                "WASD/СТРЕЛКИ ХОД | SHIFT БУСТ | P ПАУЗА | F11 ЭКРАН",
            ),
            ("2 ИГРОКА", "P1: WASD + LSHIFT  |  P2: СТРЕЛКИ + RSHIFT"),
            ("БАФЫ", "ЗАМЕДЛ | ФАЗА (СКВОЗЬ) | НОЖНИЦЫ (-5) | МАГНИТ"),
            ("БУСТ-ПЛИТЫ", "ВЪЕЗД ПО СТРЕЛКЕ ДАЕТ +10 И РЫВОК СКОРОСТИ"),
            (
                "НА ВОЛОСКЕ",
                "БУСТ ВПЛОТНУЮ К СТЕНЕ/ЛАЗЕРУ: +5 И ПРОДЛЕНИЕ КОМБО",
            ),
            ("ПОРТАЛЫ", "ПАРНЫЕ ВИХРИ A/B ТЕЛЕПОРТИРУЮТ МЕЖДУ СОБОЙ"),
            (
                "РОГАЛИК",
                "ПЕРК КАЖДЫЕ 6 ЯБЛОК | СИНЕРГИИ | ИВЕНТЫ НА 3 ВОЛНЕ",
            ),
            ("СИНЕРГИИ", "FLW+OVC | LSR+PHS | SRG+SHK | FLW+PHS"),
        ],
    }
}

pub fn t(lang: Lang, key: &str) -> &'static str {
    match (lang, key) {
        (Lang::En, "title") => "NEON SNAKE",
        (Lang::Ru, "title") => "НЕОН ЗМЕЙКА",
        (Lang::En, "mode_rec") => "MODE RECORD",
        (Lang::Ru, "mode_rec") => "РЕКОРД РЕЖИМА",
        (Lang::En, "daily_rec") => "DAILY RECORD",
        (Lang::Ru, "daily_rec") => "РЕКОРД ДНЯ",
        (Lang::En, "play") => "PLAY [SPACE]",
        (Lang::Ru, "play") => "ИГРАТЬ [SPACE]",
        (Lang::En, "replay") => "[W] REPLAY",
        (Lang::Ru, "replay") => "[W] РЕПЛЕЙ",
        (Lang::En, "leaderboard") => "RECORDS",
        (Lang::Ru, "leaderboard") => "РЕКОРДЫ",
        (Lang::En, "settings") => "SETTINGS",
        (Lang::Ru, "settings") => "НАСТРОЙКИ",
        (Lang::En, "how_to_play") => "HOW TO PLAY",
        (Lang::Ru, "how_to_play") => "СПРАВКА",
        (Lang::En, "help_short") => "HELP",
        (Lang::Ru, "help_short") => "СПРАВКА",
        (Lang::En, "paused") => "PAUSED",
        (Lang::Ru, "paused") => "ПАУЗА",
        (Lang::En, "ready") => "READY",
        (Lang::Ru, "ready") => "СТАРТ",
        (Lang::En, "resume") => "RESUME [SPACE]",
        (Lang::Ru, "resume") => "ПРОДОЛЖИТЬ",
        (Lang::En, "restart") => "RESTART [R]",
        (Lang::Ru, "restart") => "ЗАНОВО [R]",
        (Lang::En, "menu") => "MENU [TAB]",
        (Lang::Ru, "menu") => "МЕНЮ [TAB]",
        (Lang::En, "retry") => "RETRY [SPACE]",
        (Lang::Ru, "retry") => "ЕЩЕ РАЗ [SPACE]",
        (Lang::En, "back") => "BACK [ESC]",
        (Lang::Ru, "back") => "НАЗАД [ESC]",
        (Lang::En, "score") => "SCORE",
        (Lang::Ru, "score") => "СЧЕТ",
        (Lang::En, "best") => "BEST",
        (Lang::Ru, "best") => "РЕК",
        (Lang::En, "pick_perk_hint") => "CLICK OR PRESS [1 / 2 / 3]",
        (Lang::Ru, "pick_perk_hint") => "КЛИК ИЛИ КЛАВИШИ [1 / 2 / 3]",
        (Lang::En, "synergy_hint") => "+SYNERGY!",
        (Lang::Ru, "synergy_hint") => "+СИНЕРГИЯ!",
        (Lang::En, "export") => "EXPORT",
        (Lang::Ru, "export") => "ЭКСПОРТ",
        (Lang::En, "import") => "IMPORT",
        (Lang::Ru, "import") => "ИМПОРТ",
        (Lang::En, "watch") => "WATCH",
        (Lang::Ru, "watch") => "СМОТР",
        (Lang::En, "race") => "GHOST",
        (Lang::Ru, "race") => "ГОНКА",
        (Lang::En, "no_records") => "NO SAVED RECORDS YET",
        (Lang::Ru, "no_records") => "ПОКА НЕТ РЕКОРДОВ",
        (Lang::En, "sfx_vol") => "SFX VOLUME",
        (Lang::Ru, "sfx_vol") => "ГРОМКОСТЬ SFX",
        (Lang::En, "mus_vol") => "MUSIC VOLUME",
        (Lang::Ru, "mus_vol") => "ГРОМКОСТЬ МУЗЫКИ",
        (Lang::En, "bloom_int") => "BLOOM INTENSITY",
        (Lang::Ru, "bloom_int") => "СИЛА BLOOM",
        (Lang::En, "shake_int") => "SCREEN SHAKE",
        (Lang::Ru, "shake_int") => "ТРЯСКА ЭКРАНА",
        (Lang::En, "ghost_opt") => "GHOST RUN",
        (Lang::Ru, "ghost_opt") => "ПРИЗРАК РЕКОРДА",
        (Lang::En, "ghost_seed") => "RACE ON GHOST MAP",
        (Lang::Ru, "ghost_seed") => "КАРТА ПРИЗРАКА",
        (Lang::En, "lang_opt") => "LANGUAGE",
        (Lang::Ru, "lang_opt") => "ЯЗЫК",
        (Lang::En, "exported_ok") => "REPLAY EXPORTED!",
        (Lang::Ru, "exported_ok") => "РЕПЛЕЙ ЭКСПОРТИРОВАН!",
        (Lang::En, "imported_ok") => "REPLAY LOADED!",
        (Lang::Ru, "imported_ok") => "РЕПЛЕЙ ЗАГРУЖЕН!",
        (Lang::En, "import_fail") => "NO EXPORTED REPLAY FOUND",
        (Lang::Ru, "import_fail") => "ФАЙЛ РЕПЛЕЯ НЕ НАЙДЕН",
        (Lang::En, "export_fail") => "EXPORT FAILED",
        (Lang::Ru, "export_fail") => "ОШИБКА ЭКСПОРТА",
        (Lang::En, "no_replay") => "NO REPLAY TO EXPORT",
        (Lang::Ru, "no_replay") => "НЕТ РЕПЛЕЯ ДЛЯ ЭКСПОРТА",
        (Lang::En, "chart_title") => "SCORE (GREEN) / SPEED (CYAN)",
        (Lang::Ru, "chart_title") => "ОЧКИ (ЗЕЛЕН) / СКОРОСТЬ (ГОЛУБ)",
        (Lang::En, "not_enough") => "NOT ENOUGH DATA",
        (Lang::Ru, "not_enough") => "МАЛО ДАННЫХ",
        (Lang::En, "auto_paused") => "PAUSED (WINDOW UNFOCUSED)",
        (Lang::Ru, "auto_paused") => "ПАУЗА (ОКНО НЕАКТИВНО)",
        _ => "",
    }
}
