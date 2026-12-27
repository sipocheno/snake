mod ai;
mod audio;
mod backdrop;
mod fx;
mod game;
mod game_input;
mod grid;
mod i18n;
mod input;
mod lighting;
mod map;
mod postfx;
mod render;
mod replay;
mod rng;
mod roguelite;
mod storage;
mod theme;
mod types;
mod ui;
mod vector_font;

use macroquad::prelude::*;

use crate::audio::AudioBank;
use crate::backdrop::Backdrop;
use crate::game::Game;
use crate::input::InputManager;
use crate::lighting::Lighting2D;
use crate::postfx::PostFx;
use crate::render::{draw_debug_overlay, draw_game};
use crate::storage::SaveData;

fn window_conf() -> Conf {
    Conf {
        window_title: "Neon Snake".to_owned(),
        window_width: 780,
        window_height: 860,
        high_dpi: true,
        sample_count: 4,
        ..Default::default()
    }
}

#[macroquad::main(window_conf)]
async fn main() {
    let save = SaveData::load();
    let mut audio = AudioBank::init(
        save.muted,
        save.music_enabled,
        save.settings.sfx_volume,
        save.settings.music_volume,
    )
    .await;
    let mut input = InputManager::new();
    let mut game = Game::from_save(save);
    let mut postfx = PostFx::new();
    let mut lighting = Lighting2D::new(&game.map, game.map_version);
    let backdrop = Backdrop::new();

    loop {
        let pad = input.poll_gamepad();
        game.handle_input(&mut audio, &pad);
        game.update(get_frame_time(), &mut audio);
        lighting.sync_map(&game.map, game.map_version);

        postfx.begin_scene(game.postfx_mode, game.theme.dynamic_bg());
        draw_game(&game, &audio, &lighting, &backdrop);
        postfx.end_and_present(
            game.postfx_mode,
            get_time() as f32,
            game.fx.shake,
            game.slowmo_factor(),
            game.save.settings.bloom_intensity,
        );

        // Debug-оверлей рисуется поверх композита, чтобы SDF и миниатюры Bloom были без искажений
        draw_debug_overlay(&game, &lighting, &postfx);

        next_frame().await;
    }
}
